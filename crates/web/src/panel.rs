//! 패널(FR-024) — 화면을 열지 않고 PC 를 다루는 단추. 폰은 동작 이름만 보내고 에이전트가 결과를 돌려준다.
use crate::ui::{ic, icon, os_word, toast};
use crate::{api, hub, AppState};
use leptos::prelude::*;
use leptos::task::spawn_local;
use proto::{Device, Os, PanelAction, PanelError, WsMsg, PANEL_TEXT_MAX, PANEL_WAIT_SEC};
use std::time::Duration;
use wasm_bindgen_futures::JsFuture;

/// 됨 표시를 단추에 남겨 두는 시간.
const DONE_MS: u64 = 1200;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mark {
    Sending,
    Done,
}

/// 누른 단추 하나 — 답이 올 때까지, 온 뒤엔 잠깐 「됨」.
#[derive(Clone, PartialEq, Debug)]
pub struct Press {
    req: String,
    device_id: String,
    action: PanelAction,
    mark: Mark,
}

/// 글을 직접 다뤄야 할 때 뜨는 상자 — 브라우저가 클립보드를 막았을 때.
#[derive(Clone, PartialEq)]
pub enum Clip {
    /// 폰 글을 여기 붙여 넣어 보낸다.
    Send(Device),
    /// PC 에서 온 글.
    Got(String),
}

/// 문구 끝 조사 문제를 피해 이름 뒤에는 쌍점을 쓴다.
pub fn error_text(e: PanelError, os: Os) -> &'static str {
    match (e, os) {
        (PanelError::Offline, _) => "꺼져 있거나 허브와 끊겨 있습니다",
        (PanelError::Locked, _) => "잠겨 있거나 관리자 확인 창이 떠 있습니다. 화면을 여세요",
        (PanelError::NoPermission, _) => "맥에서 손쉬운 사용 권한을 허용하세요",
        (PanelError::NotInstalled, _) => "이 앱이 설치되어 있지 않습니다",
        (PanelError::Empty, _) => "클립보드에 글이 없습니다",
        (PanelError::TooLong, _) => "글이 너무 깁니다. 1만 글자까지 보냅니다",
        (PanelError::Busy, _) => "앞에 누른 동작이 밀려 있습니다. 잠시 뒤 누르세요",
        (PanelError::Failed, _) => "하지 못했습니다. 화면을 열어 확인하세요",
    }
}

/// 됐다는 것을 글로도 알릴 동작 — 결과가 폰에서 안 보이는 것만.
fn done_text(a: PanelAction, os: Os) -> Option<&'static str> {
    match (a, os) {
        (PanelAction::Capture, Os::Windows) => Some("사진 폴더의 스크린샷에 저장했습니다"),
        (PanelAction::Capture, Os::Macos) => Some("맥 바탕 화면에 저장했습니다"),
        (PanelAction::Paste, _) => Some("붙여넣었습니다"),
        (PanelAction::Lock, _) => Some("잠갔습니다"),
        _ => None,
    }
}

fn say(st: AppState, d: &Device, bad: bool, text: &str) {
    toast(st.toast, bad, format!("{}: {text}", d.name));
}

/// 허브로 넘겼으면 true.
pub fn send(st: AppState, d: &Device, action: PanelAction, text: Option<String>) -> bool {
    let req = api::window().crypto().expect("crypto").random_uuid();
    let sent = hub::send(&WsMsg::PanelDo {
        req_id: req.clone(),
        device_id: d.id.clone(),
        viewer_id: api::viewer_id(),
        action,
        text,
        at: js_sys::Date::now() as i64,
    });
    if !sent {
        say(st, d, true, "허브와 끊겨 보내지 못했습니다");
        return false;
    }
    st.presses.update(|v| {
        v.retain(|p| !(p.device_id == d.id && p.action == action && p.mark == Mark::Done));
        v.push(Press {
            req: req.clone(),
            device_id: d.id.clone(),
            action,
            mark: Mark::Sending,
        });
    });
    let d = d.clone();
    set_timeout(
        move || {
            if take(st, &req).is_some() {
                say(
                    st,
                    &d,
                    true,
                    "답이 없습니다. 에이전트가 옛 판이면 설치 파일을 다시 받아 실행하세요",
                );
            }
        },
        Duration::from_secs(PANEL_WAIT_SEC as u64),
    );
    true
}

/// 기다리던 누름을 꺼낸다 — 이미 답했거나 시간이 지났으면 None.
fn take(st: AppState, req: &str) -> Option<Press> {
    let p = st.presses.with_untracked(|v| {
        v.iter()
            .find(|p| p.req == req && p.mark == Mark::Sending)
            .cloned()
    })?;
    st.presses.update(|v| v.retain(|x| x.req != req));
    Some(p)
}

/// 허브 글 중 패널 결과면 반영하고 true.
pub fn on_hub(st: AppState, m: &WsMsg) -> bool {
    let WsMsg::PanelDone {
        req_id,
        error,
        text,
        ..
    } = m
    else {
        return false;
    };
    let Some(p) = take(st, req_id) else {
        return true;
    };
    let Some(d) = st
        .devices
        .with_untracked(|v| v.iter().find(|d| d.id == p.device_id).cloned())
    else {
        return true;
    };
    if let Some(e) = error {
        say(st, &d, true, error_text(*e, d.os));
        return true;
    }
    let req = p.req.clone();
    st.presses.update(|v| {
        v.push(Press {
            mark: Mark::Done,
            ..p.clone()
        })
    });
    set_timeout(
        move || st.presses.update(|v| v.retain(|x| x.req != req)),
        Duration::from_millis(DONE_MS),
    );
    if let (PanelAction::Copy, Some(t)) = (p.action, text) {
        got_text(st, d, t.clone());
    } else if let Some(t) = done_text(p.action, d.os) {
        say(st, &d, false, t);
    }
    true
}

fn write_clip(t: &str) -> js_sys::Promise {
    api::window().navigator().clipboard().write_text(t)
}

/// 폰 클립보드에 넣는다. iOS 는 누른 순간이 지나면 막으므로 글을 보이고 한 번 더 누르게 한다.
fn got_text(st: AppState, d: Device, t: String) {
    let p = write_clip(&t);
    spawn_local(async move {
        match JsFuture::from(p).await {
            Ok(_) => say(st, &d, false, "글을 여기로 복사했습니다"),
            Err(_) => st.clip.set(Some(Clip::Got(t))),
        }
    });
}

fn paste(st: AppState, d: &Device, t: String) -> bool {
    if t.is_empty() {
        toast(st.toast, true, "이 기기의 클립보드에 글이 없습니다".into());
    } else if t.chars().count() > PANEL_TEXT_MAX {
        say(st, d, true, error_text(PanelError::TooLong, d.os));
    } else {
        return send(st, d, PanelAction::Paste, Some(t));
    }
    false
}

fn press(st: AppState, d: &Device, a: PanelAction) {
    if a != PanelAction::Paste {
        send(st, d, a, None);
        return;
    }
    let p = api::window().navigator().clipboard().read_text();
    let d = d.clone();
    spawn_local(async move {
        match JsFuture::from(p).await {
            Ok(t) => {
                paste(st, &d, t.as_string().unwrap_or_default());
            }
            Err(_) => st.clip.set(Some(Clip::Send(d))),
        }
    });
}

type Btn = (PanelAction, &'static str, &'static str);

fn windows_row(os: Os) -> [Btn; 4] {
    use PanelAction::*;
    match os {
        Os::Windows => [
            (Start, icon::WIN, "시작"),
            (Overview, icon::DESK, "바탕 화면"),
            (Switch, icon::WINDOWS, "창 바꾸기"),
            (Capture, icon::CROP, "캡처"),
        ],
        Os::Macos => [
            (Start, icon::FIND, "찾기"),
            (Overview, icon::TILES, "모든 창"),
            (Switch, icon::WINDOWS, "앱 바꾸기"),
            (Capture, icon::CROP, "캡처"),
        ],
    }
}

fn apps_row(os: Os) -> [Btn; 4] {
    use PanelAction::*;
    let files = match os {
        Os::Windows => "탐색기",
        Os::Macos => "Finder",
    };
    [
        (Terminal, icon::TERM, "터미널"),
        (Vscode, icon::CODE, "VS Code"),
        (Browser, icon::GLOBE, "브라우저"),
        (Files, icon::FOLDER, files),
    ]
}

const SOUND: [Btn; 6] = [
    (PanelAction::PrevTrack, icon::PREV, "이전 곡"),
    (PanelAction::PlayPause, icon::PLAY, "재생·멈춤"),
    (PanelAction::NextTrack, icon::NEXT, "다음 곡"),
    (PanelAction::VolDown, icon::VOL_DOWN, "소리 작게"),
    (PanelAction::Mute, icon::MUTE, "음소거"),
    (PanelAction::VolUp, icon::VOL_UP, "소리 크게"),
];

#[component]
pub fn Panel(device: Device) -> impl IntoView {
    let st = expect_context::<AppState>();
    let os = device.os;
    let id = device.id.clone();
    let online = Memo::new(move |_| {
        st.devices
            .with(|v| v.iter().any(|d| d.id == id && d.online))
    });
    let dev = StoredValue::new(device);
    let btn = move |(a, path, label): Btn, class: &'static str, text: bool| {
        let mark = Memo::new(move |_| {
            dev.with_value(|d| {
                st.presses.with(|v| {
                    v.iter()
                        .rev()
                        .find(|p| p.device_id == d.id && p.action == a)
                        .map(|p| p.mark)
                })
            })
        });
        view! {
            <button class=format!("pk {class}") data-act=format!("{a:?}").to_lowercase()
                class:busy=move || mark.get() == Some(Mark::Sending)
                class:done=move || mark.get() == Some(Mark::Done)
                disabled=move || !online.get()
                aria-label=(!text).then_some(label)
                on:click=move |_| dev.with_value(|d| press(st, d, a))>
                {move || if mark.get() == Some(Mark::Done) { ic(icon::CHECK, 24).into_any() } else { ic(path, 24).into_any() }}
                {text.then(|| view! { <span>{label}</span> })}
            </button>
        }
    };
    let w = os_word(os);
    let paste_label = if w == "PC" {
        "PC에 붙여넣기"
    } else {
        "맥에 붙여넣기"
    };
    let copy_label = if w == "PC" {
        "PC에서 복사"
    } else {
        "맥에서 복사"
    };
    view! {
        <div class="panel" role="group" aria-label="패널">
            <div class="g4">
                {windows_row(os).map(|b| btn(b, "nav", true)).collect_view()}
                {apps_row(os).map(|b| btn(b, "app", true)).collect_view()}
            </div>
            <div class="sound">{SOUND.map(|b| btn(b, "snd", false)).collect_view()}</div>
            <div class="clip-row">
                {btn((PanelAction::Paste, icon::PASTE, paste_label), "wide", true)}
                {btn((PanelAction::Copy, icon::COPY, copy_label), "wide", true)}
                {btn((PanelAction::Lock, icon::LOCK, "잠그기"), "wide danger", true)}
            </div>
        </div>
    }
}

/// 클립보드를 브라우저가 막았을 때 뜨는 상자.
#[component]
pub fn ClipBox() -> impl IntoView {
    let st = expect_context::<AppState>();
    let text = RwSignal::new(String::new());
    let close = move || {
        st.clip.set(None);
        text.set(String::new());
    };
    move || {
        st.clip.get().map(|c| {
            let (title, body, go) = match c {
                Clip::Send(d) => (
                    "보낼 글을 여기에 붙여 넣으세요",
                    view! {
                        <textarea class="clip-text" aria-label="보낼 글" autofocus
                            on:input=move |e| text.set(event_target_value(&e))></textarea>
                    }
                    .into_any(),
                    view! {
                        <button class="primary" on:click=move |_| if paste(st, &d, text.get_untracked()) { close() }>"보내기"</button>
                    }
                    .into_any(),
                ),
                Clip::Got(t) => (
                    "가져온 글",
                    view! { <pre class="clip-text">{t.clone()}</pre> }.into_any(),
                    view! {
                        <button class="primary" on:click=move |_| {
                            let p = write_clip(&t);
                            spawn_local(async move {
                                if JsFuture::from(p).await.is_ok() {
                                    toast(st.toast, false, "복사했습니다".into());
                                    close();
                                } else {
                                    toast(st.toast, true, "복사가 막혔습니다. 글을 길게 눌러 복사하세요".into());
                                }
                            });
                        }>"복사"</button>
                    }
                    .into_any(),
                ),
            };
            view! {
                <section class="card" role="dialog" aria-labelledby="clip-title">
                    <h2 id="clip-title">{title}</h2>
                    {body}
                    <div class="two"><button class="secondary" on:click=move |_| close()>"닫기"</button>{go}</div>
                </section>
            }
        })
    }
}
