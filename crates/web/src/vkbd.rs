//! 자체 가상 키보드 — 화면 아래에 붙는 PC 자판(글자·기호·기능키 3층, 한글 두벌식). 단축키는 `keys`. 보내기는 `remote` 가 맡는다(`Act`).
//! 눕힌 폰은 배치가 다르다(`Wide`) — 탭·보조 키 줄 없이 다섯 줄에 다 넣어 PC 화면을 절반 넘게 남긴다(DL-31).
//! 시스템 자판에 없는 Esc·F키·방향키를 주고, 한글은 웹앱이 조합해 호스트 IME 와 상관없이 같은 글을 보낸다.
use crate::input::{HID_BACKSPACE, HID_CTRL, HID_DELETE, HID_ENTER, HID_ESC, HID_SHIFT, HID_TAB};
use crate::remote::mods;
use leptos::prelude::*;
use proto::Os;
use std::cell::RefCell;
use wasm_bindgen::{closure::Closure, JsCast};
use web_sys::PointerEvent;

#[derive(Clone, Copy, Debug)]
pub enum Act {
    /// 글자. `hid` = 같은 자리 실제 키(Ctrl 등을 잡았을 때 단축키로), `shift` = Shift 를 눌러야 나오는 글자인가.
    Char {
        ch: char,
        hid: u16,
        shift: bool,
    },
    Key(u16),
    /// 단축키(앞 키들 = 수정키, 마지막 = 그 키)를 n 번 — 단축키 판.
    Chord(&'static [u16], u8),
    Backspace,
    /// 수정키를 잡거나 놓는다 — 다음 키 하나 뒤에 저절로 놓인다.
    Mod(u16),
    /// 한글·영문을 바꿀 때 — 조합을 끝낸다(다음 자모가 앞 글자에 붙지 않게).
    Commit,
}

/// 키보드 안 상태 키가 바꾸는 것 — (층, Shift, 한글).
type Flip = fn(RwSignal<Layer>, RwSignal<bool>, RwSignal<bool>);

#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Letters,
    Symbols,
    Fn,
}

/// 두벌식 = QWERTY 자리. (영문, 한글, Shift 한글)
const LETTERS: [(&str, &str, &str); 3] = [
    ("qwertyuiop", "ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔ", "ㅃㅉㄸㄲㅆㅛㅕㅑㅒㅖ"),
    ("asdfghjkl", "ㅁㄴㅇㄹㅎㅗㅓㅏㅣ", "ㅁㄴㅇㄹㅎㅗㅓㅏㅣ"),
    ("zxcvbnm", "ㅋㅌㅊㅍㅠㅜㅡ", "ㅋㅌㅊㅍㅠㅜㅡ"),
];

/// (글자, HID, Shift 글자인가) — USB HID 키보드 페이지 0x07.
const SYMBOLS: [&[(char, u16, bool)]; 4] = [
    &[
        ('1', 0x1E, false),
        ('2', 0x1F, false),
        ('3', 0x20, false),
        ('4', 0x21, false),
        ('5', 0x22, false),
        ('6', 0x23, false),
        ('7', 0x24, false),
        ('8', 0x25, false),
        ('9', 0x26, false),
        ('0', 0x27, false),
    ],
    &[
        ('!', 0x1E, true),
        ('@', 0x1F, true),
        ('#', 0x20, true),
        ('$', 0x21, true),
        ('%', 0x22, true),
        ('^', 0x23, true),
        ('&', 0x24, true),
        ('*', 0x25, true),
        ('(', 0x26, true),
        (')', 0x27, true),
    ],
    &[
        ('-', 0x2D, false),
        ('_', 0x2D, true),
        ('=', 0x2E, false),
        ('+', 0x2E, true),
        ('[', 0x2F, false),
        (']', 0x30, false),
        ('{', 0x2F, true),
        ('}', 0x30, true),
        ('\\', 0x31, false),
        ('|', 0x31, true),
    ],
    &[
        (';', 0x33, false),
        (':', 0x33, true),
        ('\'', 0x34, false),
        ('"', 0x34, true),
        (',', 0x36, false),
        ('<', 0x36, true),
        ('>', 0x37, true),
        ('/', 0x38, false),
        ('?', 0x38, true),
    ],
];

/// (글자, 읽어 줄 이름, HID). 빈 이름 = 글자 그대로.
const FN_KEYS: [[(&str, &str, u16); 6]; 4] = [
    [
        ("F1", "", 0x3A),
        ("F2", "", 0x3B),
        ("F3", "", 0x3C),
        ("F4", "", 0x3D),
        ("F5", "", 0x3E),
        ("F6", "", 0x3F),
    ],
    [
        ("F7", "", 0x40),
        ("F8", "", 0x41),
        ("F9", "", 0x42),
        ("F10", "", 0x43),
        ("F11", "", 0x44),
        ("F12", "", 0x45),
    ],
    [
        ("Ins", "Insert", 0x49),
        ("Home", "", 0x4A),
        ("PgUp", "Page Up", 0x4B),
        ("PrtSc", "Print Screen", 0x46),
        ("↑", "위 화살표", 0x52),
        ("⌫", "지우기", HID_BACKSPACE),
    ],
    [
        ("Del", "Delete", 0x4C),
        ("End", "", 0x4D),
        ("PgDn", "Page Down", 0x4E),
        ("←", "왼쪽 화살표", 0x50),
        ("↓", "아래 화살표", 0x51),
        ("→", "오른쪽 화살표", 0x4F),
    ],
];

/// 길게 누르면 되풀이하는 키 — 지우기·방향키.
fn repeats(a: Act) -> bool {
    matches!(a, Act::Backspace | Act::Key(0x4F..=0x52))
}

/// 되풀이 첫 지연과 간격(ms) — iOS·Windows 자판 기본(약 0.5초 뒤 초당 약 15번)에 맞춤.
const REPEAT_TICK_MS: i32 = 60;
const REPEAT_AFTER_TICKS: u32 = 7;

/// 도는 되풀이 — (setInterval 번호, 그 콜백). 콜백은 멈출 때 버린다.
type Repeat = (i32, Closure<dyn FnMut()>);

thread_local! {
    static REPEAT: RefCell<Option<Repeat>> = const { RefCell::new(None) };
}

fn stop_repeat() {
    if let Some((id, _)) = REPEAT.with(|r| r.borrow_mut().take()) {
        crate::api::window().clear_interval_with_handle(id);
    }
}

fn start_repeat(on: Callback<Act>, a: Act) {
    stop_repeat();
    let mut n = 0u32;
    let tick = Closure::<dyn FnMut()>::new(move || {
        n += 1;
        if n > REPEAT_AFTER_TICKS {
            on.run(a);
        }
    });
    if let Ok(id) = crate::api::window().set_interval_with_callback_and_timeout_and_arguments_0(
        tick.as_ref().unchecked_ref(),
        REPEAT_TICK_MS,
    ) {
        REPEAT.with(|r| *r.borrow_mut() = Some((id, tick)));
    }
}

thread_local! {
    /// 마지막에 쓴 탭 — 키보드를 닫았다 열어도 그 탭으로.
    static LAST: std::cell::Cell<Layer> = const { std::cell::Cell::new(Layer::Letters) };
    /// 마지막 한글·영문 — 열 때마다 「한글」을 다시 누르지 않게.
    static KO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 맨 위 탭 — (보이는 이름, 읽어 줄 이름, 층). 사용자 2026-11-30 「특수문자나 숫자 쓰기 불편하고 단축 버튼 찾기 힘들더라」.
const TABS: [(&str, &str, Layer); 3] = [
    ("가·A", "글자", Layer::Letters),
    ("123·#", "숫자·기호", Layer::Symbols),
    ("F1·→", "기능키", Layer::Fn),
];

/// index.html 의 「눕힌 폰」 조건과 같아야 한다.
fn lying() -> bool {
    crate::api::window()
        .match_media("(orientation: landscape) and (max-height: 560px)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

#[component]
pub fn VKbd(os: Os, latched: RwSignal<Vec<u16>>, on: Callback<Act>) -> impl IntoView {
    let layer = RwSignal::new(LAST.with(|l| l.get()));
    Effect::new(move || LAST.with(|l| l.set(layer.get())));
    let shift = RwSignal::new(false);
    let ko = RwSignal::new(KO.with(|k| k.get()));
    Effect::new(move || KO.with(|k| k.set(ko.get())));
    on_cleanup(stop_repeat);
    let wide = RwSignal::new(lying());
    let resized = window_event_listener(leptos::ev::resize, move |_| {
        if wide.get_untracked() != lying() {
            stop_repeat();
            wide.update(|w| *w = !*w);
        }
    });
    on_cleanup(move || resized.remove());

    // 누르는 순간 보낸다(떼기를 기다리지 않음). 포커스를 옮기지 않아 시스템 자판이 뜨지 않는다.
    let key =
        move |label: Signal<String>, aria: Option<&'static str>, class: &'static str, act: Act| {
            let down = move |e: PointerEvent| {
                e.prevent_default();
                on.run(act);
                if matches!(act, Act::Char { .. }) && layer.get_untracked() == Layer::Letters {
                    shift.set(false);
                }
                if repeats(act) {
                    start_repeat(on, act);
                }
            };
            view! {
                <button class=format!("vk {class}") aria-label=aria
                    on:pointerdown=down on:pointerup=move |_| stop_repeat()
                    on:pointercancel=move |_| stop_repeat() on:pointerleave=move |_| stop_repeat()>
                    {label}
                </button>
            }
        };
    // 층·Shift·한글 같은 키보드 안 상태 키.
    let toggle = move |label: Signal<String>, aria: &'static str, on_: Signal<bool>, f: Flip| {
        view! {
            <button class="vk mod" class:on=on_ aria-label=aria aria-pressed=move || on_.get().to_string()
                on:pointerdown=move |e: PointerEvent| { e.prevent_default(); f(layer, shift, ko); if aria == "한글" { on.run(Act::Commit); } }>
                {label}
            </button>
        }
    };
    let txt = |s: &'static str| Signal::stored(s.to_string());

    let letters = move || {
        let rows = LETTERS.iter().enumerate().map(|(r, &(en, k, ks))| {
            let keys = en.chars().zip(k.chars().zip(ks.chars())).map(|(e, (j, js))| {
                let hid = 0x04 + (e as u16 - 'a' as u16);
                let ch = move || match (ko.get(), shift.get()) {
                    (true, false) => j,
                    (true, true) => js,
                    (false, s) => if s { e.to_ascii_uppercase() } else { e },
                };
                let label = Signal::derive(move || ch().to_string());
                // 글자는 누를 때의 한글·Shift 상태로 정해야 해서 Act 를 그 자리에서 만든다.
                view! {
                    <button class="vk" on:pointerdown=move |ev: PointerEvent| {
                        ev.prevent_default();
                        let c = ch();
                        on.run(Act::Char { ch: c, hid, shift: c != if ko.get_untracked() { j } else { e } });
                        shift.set(false);
                    }>{label}</button>
                }
            }).collect_view();
            match r {
                2 => view! {
                    <div class="vrow">
                        {toggle(txt("Shift"), "Shift", shift.into(), |_, s, _| s.update(|v| *v = !*v))}
                        {keys}
                        {key(txt("⌫"), Some("지우기"), "mod", Act::Backspace)}
                    </div>
                }.into_any(),
                1 => view! { <div class="vrow inset">{keys}</div> }.into_any(),
                _ => view! { <div class="vrow">{keys}</div> }.into_any(),
            }
        }).collect_view();
        // 숫자는 글자 화면에도 늘 둔다.
        let digits = SYMBOLS[0]
            .iter()
            .map(|&(ch, hid, shift)| {
                key(
                    Signal::stored(ch.to_string()),
                    None,
                    "",
                    Act::Char { ch, hid, shift },
                )
            })
            .collect_view();
        view! {
            <div class="vrow">{digits}</div>
            {rows}
            <div class="vrow">
                {toggle(txt("한글"), "한글", ko.into(), |_, _, k| k.update(|v| *v = !*v))}
                {key(txt("space"), Some("띄어쓰기"), "space", Act::Char { ch: ' ', hid: 0x2C, shift: false })}
                {key(txt("."), None, "", Act::Char { ch: '.', hid: 0x37, shift: false })}
                {key(txt("Enter"), None, "mod wide", Act::Key(HID_ENTER))}
            </div>
        }
    };
    let symbols = move || {
        let rows = SYMBOLS
            .iter()
            .enumerate()
            .map(|(r, row)| {
                let keys = row
                    .iter()
                    .map(|&(ch, hid, shift)| {
                        key(
                            Signal::stored(ch.to_string()),
                            None,
                            "",
                            Act::Char { ch, hid, shift },
                        )
                    })
                    .collect_view();
                let back = (r == 3).then(|| key(txt("⌫"), Some("지우기"), "mod", Act::Backspace));
                view! { <div class="vrow">{keys}{back}</div> }
            })
            .collect_view();
        view! {
            {rows}
            <div class="vrow">
                {key(txt("`"), None, "", Act::Char { ch: '`', hid: 0x35, shift: false })}
                {key(txt("space"), Some("띄어쓰기"), "space", Act::Char { ch: ' ', hid: 0x2C, shift: false })}
                {key(txt("~"), None, "", Act::Char { ch: '~', hid: 0x35, shift: true })}
                {key(txt("Enter"), None, "mod wide", Act::Key(HID_ENTER))}
            </div>
        }
    };
    let fns = move || {
        let rows = FN_KEYS
            .iter()
            .map(|row| {
                let keys = row
                    .iter()
                    .map(|&(label, aria, hid)| {
                        let act = if hid == HID_BACKSPACE {
                            Act::Backspace
                        } else {
                            Act::Key(hid)
                        };
                        key(txt(label), (!aria.is_empty()).then_some(aria), "mod", act)
                    })
                    .collect_view();
                view! { <div class="vrow">{keys}</div> }
            })
            .collect_view();
        view! {
            {rows}
            <div class="vrow">
                {key(txt("space"), Some("띄어쓰기"), "space", Act::Char { ch: ' ', hid: 0x2C, shift: false })}
                {key(txt("Enter"), None, "mod wide", Act::Key(HID_ENTER))}
            </div>
        }
    };
    let tall = move || {
        view! {
            <div class="vtabs">
                {TABS.map(|(label, aria, l)| view! {
                    <button class="vtab" class:on=move || layer.get() == l aria-label=aria
                        aria-pressed=move || (layer.get() == l).to_string()
                        on:pointerdown=move |e: PointerEvent| { e.prevent_default(); layer.set(l); }>
                        {label}
                    </button>
                }).collect_view()}
            </div>
            {move || match layer.get() {
                Layer::Letters => letters().into_any(),
                Layer::Symbols => symbols().into_any(),
                Layer::Fn => fns().into_any(),
            }}
        }
    };
    view! {
        <div class="vkbd" class:wide=wide role="group" aria-label="가상 키보드" on:touchstart=|_| ()>
            {move || if wide.get() {
                view! { <Wide os latched layer shift ko on/> }.into_any()
            } else {
                tall().into_any()
            }}
        </div>
    }
}

/// (글자, Shift 글자, HID) — 눕힌 자판에서 Shift 로 바뀌는 기호 키.
type Pair = (char, char, u16);
const MINUS: Pair = ('-', '_', 0x2D);
const SLASH: Pair = ('/', '?', 0x38);
const SEMI: Pair = (';', ':', 0x33);
const QUOTE: Pair = ('\'', '"', 0x34);
const COMMA: Pair = (',', '<', 0x36);
const DOT: Pair = ('.', '>', 0x37);

/// 눕힌 폰 자판 — 한 줄이 12칸, 다섯 줄. 글자 자리의 엇갈림은 iPhone 가로 자판과 거의 같다(둘째 줄 반 칸, 셋째 줄 한 칸 남짓).
/// Esc·Tab·Ctrl·Shift 는 실제 자판처럼 왼쪽, 지우기·Enter 는 휴대폰 자판처럼 오른쪽 아래. 기호와 F키는 한 판에 모은다.
#[component]
fn Wide(
    os: Os,
    latched: RwSignal<Vec<u16>>,
    layer: RwSignal<Layer>,
    shift: RwSignal<bool>,
    ko: RwSignal<bool>,
    on: Callback<Act>,
) -> impl IntoView {
    // `w` = 칸 수. 키 사이를 띄우지 않고 테두리로만 나눠, 어디를 눌러도 가까운 키가 눌린다(index.html `.wide .vk`).
    let key = move |w: f32,
                    class: &'static str,
                    aria: &'static str,
                    label: Signal<String>,
                    act: Signal<Act>| {
        let down = move |e: PointerEvent| {
            e.prevent_default();
            let a = act.get_untracked();
            let shifted = shift.get_untracked();
            // Shift 뒤의 Tab·방향키·F키는 Shift 를 누른 채 보낸다(Shift+Tab, 줄 고르기).
            if shifted && matches!(a, Act::Key(_)) {
                on.run(Act::Mod(HID_SHIFT));
            }
            on.run(a);
            if !matches!(a, Act::Mod(_)) {
                shift.set(false);
            }
            if repeats(a) && !shifted {
                start_repeat(on, a);
            }
        };
        let held = move || matches!(act.get(), Act::Mod(h) if latched.get().contains(&h));
        view! {
            <button class=format!("vk {class}") style=format!("flex-grow: {w}")
                class:on=held aria-pressed=move || matches!(act.get(), Act::Mod(_)).then(|| held().to_string())
                aria-label=(!aria.is_empty()).then_some(aria)
                on:pointerdown=down on:pointerup=move |_| stop_repeat()
                on:pointercancel=move |_| stop_repeat() on:pointerleave=move |_| stop_repeat()>
                {label}
            </button>
        }
    };
    let tap =
        move |w: f32, class: &'static str, aria: &'static str, label: &'static str, a: Act| {
            key(
                w,
                class,
                aria,
                Signal::stored(label.to_string()),
                Signal::stored(a),
            )
        };
    let pair = move |w: f32, (base, up, hid): Pair| {
        let ch = move || if shift.get() { up } else { base };
        key(
            w,
            "",
            "",
            Signal::derive(move || ch().to_string()),
            Signal::derive(move || Act::Char {
                ch: ch(),
                hid,
                shift: shift.get(),
            }),
        )
    };
    let sym = move |(ch, hid, shift): (char, u16, bool)| {
        key(
            1.0,
            "",
            "",
            Signal::stored(ch.to_string()),
            Signal::stored(Act::Char { ch, hid, shift }),
        )
    };
    // 보조 키의 이름·표시는 특수키 줄과 같은 표에서.
    let special = move |w: f32, hid: u16| {
        mods(os)
            .into_iter()
            .find(|m| m.2 == hid)
            .map(|(mark, name, _, hold)| {
                // 좁은 키에는 맥 표시(⌥·⌘)만 크게, 넓은 키에는 이름을.
                let (class, label) = if mark.is_empty() || w > 1.0 {
                    ("mod", name)
                } else {
                    ("mod mark", mark)
                };
                let act = if hold { Act::Mod(hid) } else { Act::Key(hid) };
                tap(w, class, name, label, act)
            })
    };
    let state = move |w: f32,
                      aria: &'static str,
                      label: &'static str,
                      is: Signal<bool>,
                      flip: Flip,
                      commit: bool| {
        view! {
            <button class="vk mod" style=format!("flex-grow: {w}") class:on=is aria-label=aria
                aria-pressed=move || is.get().to_string()
                on:pointerdown=move |e: PointerEvent| {
                    e.prevent_default();
                    flip(layer, shift, ko);
                    if commit {
                        on.run(Act::Commit);
                    }
                }>{label}</button>
        }
    };
    let letter_row = move |r: usize| {
        let (en, k, ks) = LETTERS[r];
        en.chars()
            .zip(k.chars().zip(ks.chars()))
            .map(|(e, (j, js))| {
                let ch = move || match (ko.get(), shift.get()) {
                    (true, false) => j,
                    (true, true) => js,
                    (false, false) => e,
                    (false, true) => e.to_ascii_uppercase(),
                };
                let hid = 0x04 + (e as u16 - 'a' as u16);
                key(
                    1.0,
                    "",
                    "",
                    Signal::derive(move || ch().to_string()),
                    Signal::derive(move || Act::Char {
                        ch: ch(),
                        hid,
                        shift: ch() != if ko.get() { j } else { e },
                    }),
                )
            })
            .collect_view()
    };
    let bksp = move |w: f32| tap(w, "mod", "지우기", "⌫", Act::Backspace);
    let letters = move || {
        let digits = SYMBOLS[0]
            .iter()
            .zip(SYMBOLS[1])
            .map(|(d, up)| pair(1.0, (d.0, up.0, d.1)))
            .collect_view();
        view! {
            <div class="vrow">{special(1.0, HID_ESC)}{digits}{pair(1.0, MINUS)}</div>
            <div class="vrow">{special(1.0, HID_TAB)}{letter_row(0)}{pair(1.0, SLASH)}</div>
            <div class="vrow">{special(1.5, HID_CTRL)}{letter_row(1)}{pair(0.75, SEMI)}{pair(0.75, QUOTE)}</div>
            <div class="vrow">
                {state(2.2, "Shift", "Shift", shift.into(), |_, s, _| s.update(|v| *v = !*v), false)}
                {letter_row(2)}{pair(0.8, COMMA)}{pair(0.8, DOT)}{bksp(1.2)}
            </div>
        }
    };
    let symbols = move || {
        let f = FN_KEYS[..2]
            .iter()
            .flatten()
            .map(|&(label, _, hid)| tap(1.0, "mod", "", label, Act::Key(hid)))
            .collect_view();
        let row = |r: usize| SYMBOLS[r].iter().map(|&k| sym(k)).collect_view();
        view! {
            <div class="vrow">{f}</div>
            <div class="vrow">{row(1)}{sym(('`', 0x35, false))}{sym(('~', 0x35, true))}</div>
            <div class="vrow">
                {row(2)}{tap(1.0, "mod", "Delete", "Del", Act::Key(HID_DELETE))}
                {tap(1.0, "mod", "Print Screen", "PrtSc", Act::Key(0x46))}
            </div>
            <div class="vrow">
                {row(3)}{sym(('.', 0x37, false))}{tap(0.8, "mod", "Insert", "Ins", Act::Key(0x49))}{bksp(1.2)}
            </div>
        }
    };
    // 기호 판에서는 방향키 자리가 Home·PgUp·PgDn·End 다(맥북의 fn+방향키와 같은 짝).
    let arrows = move || {
        let keys: [(&str, &str, u16); 4] = if layer.get() == Layer::Letters {
            [
                ("←", "왼쪽 화살표", 0x50),
                ("↑", "위 화살표", 0x52),
                ("↓", "아래 화살표", 0x51),
                ("→", "오른쪽 화살표", 0x4F),
            ]
        } else {
            [
                ("Home", "Home", 0x4A),
                ("PgUp", "Page Up", 0x4B),
                ("PgDn", "Page Down", 0x4E),
                ("End", "End", 0x4D),
            ]
        };
        keys.map(|(label, aria, hid)| tap(0.8, "mod", aria, label, Act::Key(hid)))
            .collect_view()
    };
    let more = Signal::derive(move || layer.get() != Layer::Letters);
    view! {
        {move || if more.get() { symbols().into_any() } else { letters().into_any() }}
        <div class="vrow">
            {state(1.0, "기호·기능키", "F1·#", more, |l, _, _| {
                l.update(|l| *l = if *l == Layer::Letters { Layer::Symbols } else { Layer::Letters })
            }, false)}
            {state(1.0, "한글", "한글", ko.into(), |_, _, k| k.update(|v| *v = !*v), true)}
            {special(0.9, crate::input::HID_ALT)}
            {special(0.9, crate::input::HID_WIN)}
            {tap(3.3, "space", "띄어쓰기", "space", Act::Char { ch: ' ', hid: 0x2C, shift: false })}
            {arrows}
            {tap(1.7, "mod", "", "Enter", Act::Key(HID_ENTER))}
        </div>
    }
}
