//! 원격 화면 — 영상·입력 변환 연결·확대·특수키 막대·가상 키보드(FR-006·007). 연결과 계측은 `session`.
use crate::hangul::{self, Hangul};
use crate::input::{self, Converter, Geo};
use crate::keys::Keys;
use crate::panel::Panel;
use crate::session::{self, Phase, Ui};
use crate::ui::{ic, icon, os_class, tile};
use crate::vkbd::{Act, VKbd};
use crate::zoom::Zoom;
use crate::{ask, errors, AppState, Screen};
use leptos::{html, prelude::*};
use proto::{Device, Input, MouseButton, NetPath, Os};
use std::cell::RefCell;
use web_sys::{FocusOptions, MouseEvent, TouchEvent, WheelEvent};

/// 입력칸을 비우는 길이 — 비교할 글을 짧게 둔다.
const TEXT_KEEP: usize = 64;
/// 03 상수 표 — 화면 짧은 변이 이 이상이면 태블릿(기본 직접 터치).
const TABLET_MIN_PX: f64 = 600.0;
const MODE_KEY: &str = "webdesktop.touch";

#[derive(Default)]
struct Kbd {
    conv: Converter,
    composing: bool,
    /// 키로 보낸 뒤 아직 안 뗀 키 — keyup 을 짝 맞춰 보낸다.
    down: Vec<u16>,
    /// 누른 채인 마우스 버튼 — 화면 밖에서 떼도 원격에 눌린 채 남지 않게.
    buttons: Vec<MouseButton>,
    /// 가상 키보드로 친 글(한글 조합 포함).
    han: Hangul,
}

impl Kbd {
    /// 글 비교를 새로 시작한다(원격 커서를 옮긴 뒤 자동 고침·조합이 엉뚱한 글자를 지우지 않게).
    fn reset_text(&mut self, kb: &web_sys::HtmlTextAreaElement) {
        if !self.composing {
            kb.set_value("");
            self.conv.text_reset();
            self.han.clear();
        }
    }

    /// 가상 키보드 글을 버리고 비교를 새로 시작한다(시스템 자판·실제 키보드로 넘어갈 때).
    fn leave_vk(&mut self) {
        if !self.han.buf.is_empty() {
            self.han.clear();
            self.conv.text_reset();
        }
    }

    /// 가상 키보드 키 하나.
    fn vkey(&mut self, a: Act) -> Vec<Input> {
        match a {
            // Ctrl 을 잡은 채 지우기 = Ctrl+Backspace 한 번(조합 중 글을 비교로 고치지 않는다).
            Act::Backspace if !self.conv.latched().is_empty() => {
                self.han.clear();
                self.conv.text_reset();
                self.conv.tap_key(input::HID_BACKSPACE)
            }
            Act::Commit => {
                self.han.commit();
                vec![]
            }
            Act::Mod(h) => self.conv.toggle_mod(h),
            // Ctrl·Alt·Win 을 잡았으면 글자 대신 그 자리 키로(Ctrl+C).
            Act::Char { hid, shift, .. } if !self.conv.latched().is_empty() => {
                self.han.clear();
                self.conv.text_reset();
                let mut out = vec![];
                if shift && !self.conv.latched().contains(&input::HID_SHIFT) {
                    out.extend(self.conv.toggle_mod(input::HID_SHIFT));
                }
                out.extend(self.conv.tap_key(hid));
                out
            }
            Act::Char { ch, .. } => {
                if hangul::is_jamo(ch) {
                    self.han.push_jamo(ch);
                } else {
                    self.han.push_char(ch);
                }
                let out = self.conv.text(&self.han.buf);
                if ch == ' ' && self.han.buf.chars().count() > TEXT_KEEP {
                    self.han.clear();
                    self.conv.text_reset();
                }
                out
            }
            Act::Backspace if self.han.backspace() => self.conv.text(&self.han.buf),
            Act::Backspace => self.conv.tap_key(input::HID_BACKSPACE),
            Act::Chord(keys, times) => {
                self.han.clear();
                self.conv.text_reset();
                (0..times).flat_map(|_| self.conv.chord(keys)).collect()
            }
            Act::Key(h) => {
                self.han.clear();
                self.conv.text_reset();
                self.conv.tap_key(h)
            }
        }
    }
}

thread_local! {
    static KBD: RefCell<Kbd> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut Kbd) -> R) -> R {
    KBD.with(|k| f(&mut k.borrow_mut()))
}

fn send(v: Vec<Input>) {
    session::send(v);
}

/// `with` 안에서 만든 입력을 보내고 나머지 값을 돌려준다.
fn send_and<R>(f: impl FnOnce(&mut Kbd) -> (Vec<Input>, R)) -> R {
    let (v, r) = with(f);
    send(v);
    r
}

/// 저장한 조작 방식. 없으면 태블릿은 직접 터치, 폰은 트랙패드(research/touch-control.md).
fn direct_default() -> bool {
    let w = crate::api::window();
    let saved = w
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(MODE_KEY).ok().flatten());
    match saved.as_deref() {
        Some("direct") => true,
        Some("trackpad") => false,
        _ => {
            let px = |v: Result<wasm_bindgen::JsValue, _>| {
                v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0)
            };
            px(w.inner_width()).min(px(w.inner_height())) >= TABLET_MIN_PX
        }
    }
}

/// 손짓 안내를 본 적이 있나 — 처음 한 번만 보인다(「더 보기」에서 다시).
const HINT_KEY: &str = "webdesktop.hint";
/// 그림 아래 빈 곳이 이만큼 있어야 안내를 거기 둔다. 없으면(가로 화면) 그림 위에.
const GUIDE_MIN_PX: f64 = 240.0;

fn hint_default() -> bool {
    let w = crate::api::window();
    let seen = w
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(HINT_KEY).ok().flatten());
    w.navigator().max_touch_points() > 0 && seen.is_none()
}

/// 아래에서 올라오는 판 — 한 번에 하나.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sheet {
    Board,
    Keys,
    Panel,
}

/// (그림 글자, 이름, HID, 잡아 두는 키인가).
pub type Mod = (&'static str, &'static str, u16, bool);

/// 특수키 줄 — 이름은 그 기기 자판에 적힌 대로. 맥의 delete 는 앞 글자 지우기(Backspace 자리)다.
pub fn mods(os: Os) -> [Mod; 6] {
    match os {
        Os::Windows => [
            ("", "Esc", input::HID_ESC, false),
            ("", "Tab", input::HID_TAB, false),
            ("", "Ctrl", input::HID_CTRL, true),
            ("", "Alt", input::HID_ALT, true),
            ("", "Win", input::HID_WIN, true),
            ("", "Del", input::HID_DELETE, false),
        ],
        Os::Macos => [
            ("", "esc", input::HID_ESC, false),
            ("", "tab", input::HID_TAB, false),
            ("⌃", "control", input::HID_CTRL, true),
            ("⌥", "option", input::HID_ALT, true),
            ("⌘", "command", input::HID_WIN, true),
            ("", "delete", input::HID_BACKSPACE, false),
        ],
    }
}

/// 여는 중·실패 화면의 단계 막대. `step` 은 session::Ui.
fn steps(step: RwSignal<u8>) -> impl IntoView {
    view! {
        <ol class="steps">
            {["찾음", "연결", "화면"].into_iter().enumerate().map(|(i, t)| view! {
                <li class:on=move || (i as u8) < step.get()>{t}</li>
            }).collect_view()}
        </ol>
    }
}

#[component]
pub fn Remote(device: Device, t0: f64) -> impl IntoView {
    let st = expect_context::<AppState>();
    let ui = Ui {
        phase: RwSignal::new(Phase::Connecting),
        path: RwSignal::new(None),
        step: RwSignal::new(0),
        no_picture: RwSignal::new(None),
    };
    let os = device.os;
    let sheet_ref = NodeRef::<html::Div>::new();
    let video = NodeRef::<html::Video>::new();
    let stage = NodeRef::<html::Div>::new();
    let kb = NodeRef::<html::Textarea>::new();
    let cursor = RwSignal::new(None::<(f64, f64)>);
    let latched = RwSignal::new(Vec::<u16>::new());
    let zoom = RwSignal::new(Zoom::default());
    let direct = RwSignal::new(direct_default());
    let sheet = RwSignal::new(None::<Sheet>);
    // 터치 기기에서 처음 한 번, 첫 터치 전까지 손짓 안내를 보인다.
    let hint = RwSignal::new(hint_default());
    // 무대 안에서 그림이 끝나는 높이와 무대 높이(px) — 안내를 그 아래 빈 곳에 둔다.
    let fit = RwSignal::new((0.0, 0.0));
    KBD.with(|k| {
        let mut conv = Converter::new();
        conv.direct = direct.get_untracked();
        *k.borrow_mut() = Kbd {
            conv,
            ..Default::default()
        }
    });

    // iOS 자동 고침은 autocorrect 로만 꺼진다.
    kb.on_load(|k| {
        let _ = k.set_attribute("autocorrect", "off");
        // 「다시 연결」은 같은 입력칸을 다시 쓴다 — 남은 글이 새 세션에 또 가지 않게.
        k.set_value("");
    });
    let id = device.id.clone();
    video.on_load(move |v| {
        v.set_muted(true);
        v.set_autoplay(true);
        let _ = v.set_attribute("playsinline", "");
        leptos::task::spawn_local(session::open(id, t0, v, ui));
    });
    // 화면을 떠날 때 끌던 버튼·잡은 수정키를 놓고 닫는다.
    // shortcut: 채널이 이미 끊겼으면 이 놓기가 안 간다 — 에이전트가 채널 닫힘에 모두 놓아야 한다(T9).
    on_cleanup(|| {
        send(with(|k| {
            let mut v = k.conv.release_all();
            for b in std::mem::take(&mut k.buttons) {
                v.extend(k.conv.mouse_button(b, false));
            }
            v
        }));
        session::close();
    });

    // 무대의 화면 위치·크기. 확대는 영상에만 걸려 무대는 그대로다.
    let stage_box = move || {
        let r = stage.get_untracked()?.get_bounding_client_rect();
        Some((r.left(), r.top(), r.width(), r.height()))
    };
    // 확대 셈에 쓰는 크기 — 보이는 높이는 판(자판·단축키·패널)이 덮은 만큼 뺀다. 그림은 무대 위쪽에 붙는다.
    let view_size = move || {
        let (_, top, w, h) = stage_box()?;
        let v = video.get_untracked()?;
        let (vw, vh) = (v.video_width() as f64, v.video_height() as f64);
        let ch = if vw > 0.0 { h.min(w * vh / vw) } else { h };
        let cover = sheet_ref
            .get_untracked()
            .map(|s| s.get_bounding_client_rect())
            // 마우스 PC 는 판이 위에서 내려온다 — 아래를 덮지 않으니 보이는 높이가 그대로다.
            .filter(|s| s.height() > 0.0 && s.top() - top > 16.0)
            // 눕힌 폰은 판 아래 보조 키도 무대를 덮는다 — 판 위 끝부터 센다.
            .map_or(0.0, |s| top + h - s.top());
        Some((w, (h - cover).max(1.0), ch))
    };
    // 무대 안 영상 자리(확대 반영). 무대가 줄었으면(판 열림·화면 돌림) 확대를 다시 가둔다.
    let geo = move || {
        let size = view_size()?;
        let v = video.get_untracked()?;
        let mut z = zoom.get_untracked();
        if z.clamp(size) {
            zoom.set(z);
        }
        Some(Geo {
            x0: z.tx,
            y0: z.ty,
            ew: size.0 * z.s,
            eh: size.2 * z.s,
            vw: v.video_width() as f64,
            vh: v.video_height() as f64,
        })
    };
    let local = move |cx: f64, cy: f64| stage_box().map(|(l, t, ..)| (cx - l, cy - t));
    let unit = move |cx: i32, cy: i32| geo()?.unit(local(cx as f64, cy as f64)?);
    let focus_kb = move || {
        if let Some(k) = kb.get() {
            let o = FocusOptions::new();
            o.set_prevent_scroll(true);
            let _ = k.focus_with_options(&o);
        }
    };
    // 뒤로·앞으로(3·4)는 보내지 않는다.
    let button = |e: &MouseEvent| match e.button() {
        0 => Some(MouseButton::Left),
        1 => Some(MouseButton::Middle),
        2 => Some(MouseButton::Right),
        _ => None,
    };
    let on_move = move |e: MouseEvent| {
        if let Some((x, y)) = unit(e.client_x(), e.client_y()) {
            send(vec![with(|k| k.conv.mouse_move(x, y))]);
        }
    };
    let on_down = move |e: MouseEvent| {
        e.prevent_default();
        focus_kb();
        if let (Some((x, y)), Some(b)) = (unit(e.client_x(), e.client_y()), button(&e)) {
            send(with(|k| {
                if let Some(kb) = kb.get() {
                    k.reset_text(&kb);
                }
                k.buttons.push(b);
                let mut v = vec![k.conv.mouse_move(x, y)];
                v.extend(k.conv.mouse_button(b, true));
                v
            }));
        }
    };
    let release = move |b: MouseButton| {
        send(with(|k| match k.buttons.iter().position(|&h| h == b) {
            Some(i) => {
                k.buttons.remove(i);
                k.conv.mouse_button(b, false)
            }
            None => vec![],
        }));
        latched.set(with(|k| k.conv.latched().to_vec()));
    };
    let on_up = move |e: MouseEvent| {
        if let Some(b) = button(&e) {
            release(b);
        }
    };
    let on_leave = move |_| {
        for b in with(|k| k.buttons.clone()) {
            release(b);
        }
    };
    let on_wheel = move |e: WheelEvent| {
        e.prevent_default();
        // deltaMode 1 = 줄, 2 = 쪽 → px.
        let k = match e.delta_mode() {
            1 => 16.0,
            2 => stage_box().map_or(800.0, |b| b.3),
            _ => 1.0,
        };
        send(vec![with(|c| {
            c.conv
                .wheel((e.delta_x() * k) as f32, (e.delta_y() * k) as f32)
        })]);
    };

    // 터치 — 트랙패드(커서는 뷰어가 그림) 또는 직접 터치. 좌표는 무대 px.
    let points = move |list: web_sys::TouchList| {
        (0..list.length())
            .filter_map(|i| list.item(i))
            .filter_map(|p| local(p.client_x() as f64, p.client_y() as f64))
            .collect::<Vec<_>>()
    };
    let show_cursor = move || {
        let c = with(|k| k.conv.cursor);
        cursor.set(
            (!direct.get_untracked())
                .then(geo)
                .flatten()
                .and_then(|g| g.stage(c)),
        );
    };
    // 트랙패드: 확대 중이면 커서를 따라 화면을 민다.
    let follow = move || {
        if direct.get_untracked() {
            return;
        }
        let c = with(|k| k.conv.cursor);
        if let (Some(p), Some(size)) = (geo().and_then(|g| g.stage(c)), view_size()) {
            zoom.update(|z| z.follow(p, size));
        }
        show_cursor();
    };
    let on_tstart = move |e: TouchEvent| {
        e.prevent_default();
        if hint.get_untracked() {
            hint.set(false);
            if let Ok(Some(s)) = crate::api::window().local_storage() {
                let _ = s.set_item(HINT_KEY, "1");
            }
        }
        let pts = points(e.target_touches());
        with(|k| k.conv.touch_start(&pts, e.time_stamp()));
        show_cursor();
    };
    let on_tmove = move |e: TouchEvent| {
        e.prevent_default();
        let pts = points(e.target_touches());
        let g = geo().unwrap_or_default();
        let (out, pinch) = with(|k| k.conv.touch_move(&pts, &g, e.time_stamp()));
        let moved = out.iter().any(|i| matches!(i, Input::MouseMove { .. }));
        send(out);
        if let (Some(p), Some(size)) = (pinch, view_size()) {
            zoom.update(|z| z.pinch(p.factor, p.center, p.pan, size));
        }
        // 커서가 움직였을 때만 따라간다 — 집기로 다른 곳을 보는 것을 되돌리지 않게.
        if moved {
            follow();
        } else {
            show_cursor();
        }
    };
    let on_tend = move |e: TouchEvent| {
        e.prevent_default();
        let pts = points(e.target_touches());
        let g = geo().unwrap_or_default();
        send(with(|k| {
            let out = k.conv.touch_end(&pts, &g, e.time_stamp());
            if let (true, Some(kb)) = (!out.is_empty(), kb.get()) {
                k.reset_text(&kb);
            }
            out
        }));
        latched.set(with(|k| k.conv.latched().to_vec()));
    };

    // 숨은 입력칸 — 실제 키보드와 휴대폰 자판(한글 조합 포함)을 받는다.
    let on_keydown = move |e: web_sys::KeyboardEvent| {
        let Some(k) = kb.get() else { return };
        let modded = e.ctrl_key() || e.alt_key() || e.meta_key();
        let composing = with(|s| s.composing) || e.is_composing();
        let Some(hid) =
            input::key_to_send(&e.key(), &e.code(), modded, composing, k.value().is_empty())
        else {
            return;
        };
        e.prevent_default();
        send(with(|s| {
            s.leave_vk();
            // 길게 눌러 반복되는 keydown 은 한 번만 적는다(keyup 짝이 하나라서).
            if !e.repeat() || !s.down.contains(&hid) {
                s.down.push(hid);
            }
            s.conv.key(hid, true)
        }));
        if hid == input::HID_ENTER {
            k.set_value("");
            with(|s| s.conv.text_reset());
        }
    };
    let on_keyup = move |e: web_sys::KeyboardEvent| {
        let Some(hid) = input::event_hid(&e.key(), &e.code()) else {
            return;
        };
        send(with(|s| match s.down.iter().position(|&h| h == hid) {
            Some(i) => {
                s.down.remove(i);
                s.conv.key(hid, false)
            }
            None => vec![],
        }));
        latched.set(with(|k| k.conv.latched().to_vec()));
    };
    let sync_text = move || {
        let Some(k) = kb.get() else { return };
        let value = k.value();
        let shortcut = send_and(|s| {
            s.leave_vk();
            let shortcut = !s.conv.latched().is_empty();
            (s.conv.text(&value), shortcut)
        });
        // 잡은 수정키로 보낸 글자는 호스트 글이 아니다 — 비교를 새로 시작한다.
        if shortcut || value.contains('\n') || value.chars().count() > TEXT_KEEP {
            k.set_value("");
            with(|s| s.conv.text_reset());
        }
        latched.set(with(|s| s.conv.latched().to_vec()));
    };

    // 가상 키보드 — 시스템 자판 입력칸에 남은 글이 있으면 비교를 새로 시작한다.
    let on_vkey = Callback::new(move |a: Act| {
        send(with(|s| {
            if let Some(k) = kb.get_untracked().filter(|k| !k.value().is_empty()) {
                k.set_value("");
                s.conv.text_reset();
            }
            s.vkey(a)
        }));
        latched.set(with(|k| k.conv.latched().to_vec()));
    });
    // 판이 열리고 닫히거나 폰을 돌리면 보이는 크기가 바뀐다 — 그려진 뒤 확대를 가두고 커서를 따라간다.
    let refit = move || {
        request_animation_frame(move || {
            let (Some(size), Some((.., h))) = (view_size(), stage_box()) else {
                return;
            };
            fit.set((size.2, h));
            zoom.update(|z| {
                z.clamp(size);
            });
            if sheet.get_untracked().is_none() {
                return follow();
            }
            // 판이 덮고 남은 곳에 글 치는 자리를 보인다 — 마지막으로 누른 곳. 직접 터치도 같다.
            // 아직 아무 데도 안 눌렀으면 맨 아래(터미널·대화창의 입력 줄).
            let c = with(|k| k.conv.cursor);
            let fresh = c == Converter::new().cursor;
            let at = geo().and_then(|g| g.stage(if fresh { (c.0, 1.0) } else { c }));
            if let Some((x, y)) = at {
                let x = if fresh { size.0 / 2.0 } else { x };
                zoom.update(|z| z.follow((x, y), size));
            }
            show_cursor();
        })
    };
    let resized = window_event_listener(leptos::ev::resize, move |_| refit());
    on_cleanup(move || resized.remove());
    let toggle = move |s: Sheet| {
        let open = sheet.get_untracked() != Some(s);
        sheet.set(open.then_some(s));
        if open {
            // 시스템 자판을 닫는다.
            if let Some(k) = kb.get_untracked() {
                let _ = k.blur();
            }
        }
        refit();
    };
    let set_mode = move |d: bool| {
        direct.set(d);
        with(|k| k.conv.direct = d);
        if let Ok(Some(s)) = crate::api::window().local_storage() {
            let _ = s.set_item(MODE_KEY, if d { "direct" } else { "trackpad" });
        }
        show_cursor();
    };

    let bar = mods(os)
        .into_iter()
        .map(|(mark, label, hid, is_mod)| {
            let act = move || {
                send(with(|k| {
                    if is_mod {
                        k.conv.toggle_mod(hid)
                    } else {
                        k.han.clear();
                        k.conv.text_reset();
                        k.conv.tap_key(hid)
                    }
                }));
                latched.set(with(|k| k.conv.latched().to_vec()));
            };
            // 누를 때 입력칸 포커스를 뺏지 않는다(휴대폰 자판이 닫히지 않게).
            view! {
                <button
                    class="key"
                    class:on=move || latched.get().contains(&hid)
                    aria-pressed=move || is_mod.then(|| latched.get().contains(&hid).to_string())
                    on:mousedown=move |e: MouseEvent| { e.prevent_default(); act(); }
                    on:touchstart=move |e: TouchEvent| { e.prevent_default(); act(); }
                >
                    {(!mark.is_empty()).then(|| view! { <span class="mk" aria-hidden="true">{mark}</span> })}
                    {(label == "Win").then(|| ic(icon::WIN, 14))}
                    <span>{label}</span>
                </button>
            }
        })
        .collect_view();

    // ?bench=N — 남은 횟수가 있으면 첫 화면(또는 실패) 3초 뒤 닫고 목록으로. 마지막 번은 열어 둔다.
    // 같은 열기(t0)일 때만 닫는다 — 끊김 뒤 다시 Live 가 와도 다음 열기를 닫지 않게.
    // shortcut: 「여는 중」에서 안 끝나면(잠긴 화면) 시험이 멈춘다 — SC-004 안내가 생기면 Ended 로 잡힌다.
    Effect::new(move |_| {
        let done = matches!(ui.phase.get(), Phase::Live | Phase::Ended(_));
        if done && crate::BENCH.with(|b| b.get()) > 0 {
            set_timeout(
                move || {
                    if matches!(st.screen.get_untracked(), Screen::Remote { t0: x, .. } if x == t0)
                    {
                        session::close();
                        st.screen.set(Screen::List);
                    }
                },
                std::time::Duration::from_secs(3),
            );
        }
    });

    let leave = move || {
        session::close();
        st.screen.set(Screen::List);
    };
    let dev = StoredValue::new(device.clone());
    // 같은 기기를 새 세션으로. DOM 은 다시 쓰이므로 요소에 남는 값은 on_load 에서 지운다.
    let again = move |_| {
        session::close();
        crate::list::open(st, dev.get_value());
    };
    let cover = move || {
        match ui.phase.get() {
        Phase::Live | Phase::Lost => None,
        Phase::Connecting => Some(
            view! {
                <div class="status">
                    <div class="mid">{tile(os, true, 96)}<h1>{dev.with_value(|d| d.name.clone())}</h1>{steps(ui.step)}
                        {move || ui.no_picture.get().map(|w| view! { <p class="why" role="status">{errors::no_picture(w)}</p> })}</div>
                    <button class="secondary" on:click=move |_| leave()>"취소"</button>
                </div>
            }
            .into_any(),
        ),
        Phase::Ended(m) => {
            let name = dev.with_value(|d| d.name.clone());
            let told = ui.no_picture.get_untracked().map(errors::no_picture);
            let blank = m == errors::NO_FRAME || told == Some(m);
            let title = if blank {
                format!("{name} 화면이 오지 않습니다")
            } else {
                "연결이 끝났습니다".into()
            };
            Some(
                view! {
                    <div class="status">
                        <div class="mid">
                            <span class="badge-at">{tile(os, true, 96)}<span class="badge">{ic(icon::WARN, 24)}</span></span>
                            <h1>{title}</h1>
                            <p class="why">{m}</p>
                            {blank.then(|| steps(ui.step))}
                        </div>
                        <div class="two">
                            <button class="secondary" on:click=move |_| leave()>"목록"</button>
                            <button class="primary" on:click=again>"다시 연결"</button>
                        </div>
                    </div>
                }
                .into_any(),
            )
        }
    }
    };
    let guide = move || {
        let g: [(&str, &str, &str); 6] = if direct.get() {
            [
                (icon::TAP, "클릭", "그 자리 톡"),
                (icon::MOVE, "오른쪽 클릭", "길게 누르기"),
                (icon::SCROLL, "스크롤", "한 손가락 끌기"),
                (icon::PINCH, "확대", "벌리기"),
                (icon::TAP2, "화면 옮기기", "두 손가락 끌기"),
                (icon::DRAG, "끌어 옮기기", "길게 누른 뒤 끌기"),
            ]
        } else {
            [
                (icon::MOVE, "커서", "한 손가락 끌기"),
                (icon::TAP, "클릭", "톡"),
                (icon::TAP2, "오른쪽 클릭", "두 손가락 톡"),
                (icon::SCROLL, "스크롤", "두 손가락 끌기"),
                (icon::PINCH, "확대", "벌리기"),
                (icon::DRAG, "끌어 옮기기", "톡 하고 끌기"),
            ]
        };
        let (ch, h) = fit.get();
        let top = if h - ch >= GUIDE_MIN_PX {
            ch + 8.0
        } else {
            8.0
        };
        let title = if direct.get() {
            "화면을 손가락으로 바로 누르세요"
        } else {
            "여기를 터치패드로 쓰세요"
        };
        view! {
            <div class="hint" style=format!("top: {top}px")>
                <p>{title}</p>
                <small>"손을 대면 이 안내가 사라집니다"</small>
                <ul>{g.map(|(p, what, how)| view! { <li>{ic(p, 32)}<span>{what}</span><small>{how}</small></li> }).collect_view()}</ul>
            </div>
        }
    };
    let dock_btn = move |s: Sheet, path: &'static str, label: &'static str| {
        view! {
            <button class="dk" class:on=move || sheet.get() == Some(s) aria-pressed=move || (sheet.get() == Some(s)).to_string()
                on:click=move |_| toggle(s)>{ic(path, 24)}<span>{label}</span></button>
        }
    };
    let mode_btn = move |d: bool, label: &'static str| {
        view! {
            <button class="item" class:on=move || direct.get() == d aria-pressed=move || (direct.get() == d).to_string()
                popovertarget="more" popovertargetaction="hide" on:click=move |_| set_mode(d)>
                {label}
            </button>
        }
    };

    view! {
        <main class=format!("remote {}", os_class(os, true)) class:sheet-open=move || sheet.get().is_some()
            class:board-open=move || sheet.get() == Some(Sheet::Board)>
            <header class="top">
                <div class="who">
                    {tile(os, true, 36)}
                    <div>
                        <b>{device.name.clone()}</b>
                        {move || ui.path.get().map(|p| view! {
                            <span class="path" data-path=format!("{p:?}").to_lowercase()>
                                {match p { NetPath::Relay => "중계 연결", NetPath::Direct => "직접 연결" }}
                            </span>
                        })}
                    </div>
                </div>
                <button class="end" on:click=move |_| leave()>{ic(icon::X, 20)}<span>"끊기"</span></button>
            </header>
            <div
                class="stage"
                node_ref=stage
                on:mousemove=on_move
                on:mousedown=on_down
                on:mouseup=on_up
                on:mouseleave=on_leave
                on:wheel=on_wheel
                on:contextmenu=|e: MouseEvent| e.prevent_default()
                on:touchstart=on_tstart
                on:touchmove=on_tmove
                on:touchend=on_tend
                on:touchcancel=move |e: TouchEvent| {
                    e.prevent_default();
                    send(with(|k| k.conv.touch_cancel()));
                    latched.set(with(|k| k.conv.latched().to_vec()));
                }
            >
                <video node_ref=video style=move || zoom.get().css()
                    on:loadedmetadata=move |_| refit() on:resize=move |_| refit()></video>
                {move || cursor.get().map(|(x, y)| view! {
                    <span class="cursor" style=format!("transform: translate({x}px, {y}px)")></span>
                })}
                {move || (hint.get() && sheet.get().is_none() && ui.phase.get() == Phase::Live).then(guide)}
            </div>
            // 무대 밖에 둔다 — 무대의 터치 처리가 누름을 막지 않게.
            <div class="over">
                {move || (ui.phase.get() == Phase::Lost).then(|| view! {
                    <p class="lost" role="status">"연결이 잠깐 끊겼습니다. 다시 잇는 중"</p>
                })}
                {move || ui.no_picture.get().filter(|_| ui.phase.get() == Phase::Live).map(|w| view! {
                    <p class="lost" role="status">{errors::no_picture(w)}</p>
                })}
                <ask::Band/>
                {move || zoom.get().zoomed().then(|| view! {
                    <button class="zoom" on:click=move |_| { zoom.set(Zoom::default()); show_cursor(); }>
                        {format!("{:.1}배 · 원래대로", zoom.get().s)}
                    </button>
                })}
            </div>
            <textarea
                class="kb"
                node_ref=kb
                aria-label="원격 입력"
                autocapitalize="off"
                autocomplete="off"
                spellcheck="false"
                on:keydown=on_keydown
                on:keyup=on_keyup
                on:blur=move |_| {
                    // Alt+Tab 처럼 뗀 키가 다른 창으로 가면 원격에 눌린 채 남는다 — 포커스를 잃으면 모두 뗀다.
                    // 잡아 둔 Ctrl 도 — 폰에서 다른 앱으로 갔다 오면 Ctrl 이 눌린 채 남던 원인 후보(Codex 리뷰 2026-11-30).
                    send(with(|s| { let mut v: Vec<_> = std::mem::take(&mut s.down).into_iter().flat_map(|h| s.conv.key(h, false)).collect(); v.extend(s.conv.release()); v }));
                    latched.set(with(|k| k.conv.latched().to_vec()));
                }
                on:compositionstart=move |_| with(|s| s.composing = true)
                on:compositionend=move |_| { with(|s| s.composing = false); sync_text(); }
                on:input=move |_| if !with(|s| s.composing) { sync_text() }
            ></textarea>
            {move || sheet.get().map(|s| view! {
                <div class="sheet" node_ref=sheet_ref>
                    {match s {
                        Sheet::Board => view! { <VKbd os latched on=on_vkey/> }.into_any(),
                        Sheet::Keys => view! { <Keys os on=on_vkey/> }.into_any(),
                        Sheet::Panel => view! { <Panel device=dev.get_value()/> }.into_any(),
                    }}
                </div>
            })}
            <nav class="mods" aria-label="특수키">{bar}</nav>
            <nav class="dock" aria-label="도구">
                {dock_btn(Sheet::Board, icon::KBD, "자판")}
                {dock_btn(Sheet::Keys, icon::BOLT, "단축키")}
                {dock_btn(Sheet::Panel, icon::GRID, "패널")}
                <button class="dk" popovertarget="more">{ic(icon::DOTS, 24)}<span>"더 보기"</span></button>
            </nav>
            <div id="more" class="menu" popover="auto">
                <p class="muted">"조작 방식"</p>
                <div class="two">{mode_btn(false, "터치패드")}{mode_btn(true, "직접 터치")}</div>
                <button class="item" popovertarget="more" popovertargetaction="hide" on:click=move |_| {
                    sheet.set(None);
                    refit();
                    focus_kb();
                }>"폰 자판 열기(받아쓰기·밀어 쓰기)"</button>
                <button class="item" popovertarget="more" popovertargetaction="hide" on:click=move |_| {
                    sheet.set(None);
                    refit();
                    hint.set(true);
                }>"손짓 보기"</button>
            </div>
            {cover}
        </main>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 맥 자판의 delete 는 앞 글자를 지운다. Windows 의 Del 은 뒤 글자.
    #[test]
    fn mods_match_each_keyboard() {
        assert_eq!(mods(Os::Macos)[5].2, input::HID_BACKSPACE);
        assert_eq!(mods(Os::Windows)[5].2, input::HID_DELETE);
        for i in 0..5 {
            assert_eq!(mods(Os::Macos)[i].2, mods(Os::Windows)[i].2);
        }
    }
}
