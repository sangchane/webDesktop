//! 화면 공통 조각 — 선 아이콘 한 벌, OS 표시(색·그림·부르는 말), 짧은 알림. 색 값은 index.html 토큰.
use leptos::prelude::*;
use proto::Os;
use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

/// 24 격자 선 아이콘. 이름이 없으면 컴파일이 안 되게 상수로 둔다.
pub mod icon {
    pub const WIN: &str = r#"<path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z" fill="currentColor" stroke="none"/>"#;
    pub const MAC: &str = r#"<path d="M9 9V6.5A2.5 2.5 0 1 0 6.5 9H17.5A2.5 2.5 0 1 0 15 6.5V17.5A2.5 2.5 0 1 0 17.5 15H6.5A2.5 2.5 0 1 0 9 17.5Z"/>"#;
    pub const PLUS: &str = r#"<path d="M12 5v14M5 12h14"/>"#;
    pub const VOL_DOWN: &str = r#"<path d="M3 10v4h3l5 4V6l-5 4zM15 12h6"/>"#;
    pub const VOL_UP: &str = r#"<path d="M3 10v4h3l5 4V6l-5 4zM15 12h6M18 9v6"/>"#;
    pub const BAN: &str = r#"<circle cx="12" cy="12" r="8"/><path d="M6.5 6.5l11 11"/>"#;
    pub const BACK: &str = r#"<path d="M15 5l-7 7 7 7"/>"#;
    pub const X: &str = r#"<path d="M6 6l12 12M18 6L6 18"/>"#;
    pub const GRID: &str = r#"<rect x="4" y="4" width="6" height="6" rx="1.5"/><rect x="14" y="4" width="6" height="6" rx="1.5"/><rect x="4" y="14" width="6" height="6" rx="1.5"/><rect x="14" y="14" width="6" height="6" rx="1.5"/>"#;
    pub const KBD: &str = r#"<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.01M11 10h.01M15 10h.01M8 14h8"/>"#;
    pub const BOLT: &str = r#"<path d="M13 3L5 14h6l-1 7 8-11h-6z"/>"#;
    pub const DOTS: &str = r#"<path d="M5 12h.01M12 12h.01M19 12h.01" stroke-width="3"/>"#;
    pub const STOP: &str = r#"<rect x="6" y="6" width="12" height="12" rx="2"/>"#;
    pub const UNDO: &str = r#"<path d="M8 5L4 9l4 4M4 9h10a5 5 0 0 1 0 10H9"/>"#;
    pub const SWAP: &str = r#"<path d="M4 8h15l-4-4M20 16H5l4 4"/>"#;
    pub const DOWN: &str = r#"<path d="M12 4v12M7 11l5 5 5-5M5 20h14"/>"#;
    pub const UP: &str = r#"<path d="M12 16V4M7 9l5-5 5 5M5 20h14"/>"#;
    pub const LEFT: &str = r#"<path d="M19 12H5M11 6l-6 6 6 6"/>"#;
    pub const RIGHT: &str = r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#;
    pub const WINDOWS: &str =
        r#"<rect x="4" y="8" width="11" height="11" rx="2"/><path d="M9 5h9a2 2 0 0 1 2 2v9"/>"#;
    pub const CLOCK: &str = r#"<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>"#;
    pub const CHAT: &str = r#"<path d="M5 5h14v10H10l-5 4z"/>"#;
    pub const WIPE: &str = r#"<path d="M4 20h16M7 16l9-11 4 3-8 9H8z"/>"#;
    pub const CHECK: &str = r#"<path d="M5 12l5 5 9-10"/>"#;
    pub const PEN: &str = r#"<path d="M5 19l1-4L16 5l3 3L9 18z"/>"#;
    pub const IMG: &str =
        r#"<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 16l5-5 4 4 2-2 5 4"/>"#;
    pub const CUBE: &str =
        r#"<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9"/>"#;
    pub const BULB: &str =
        r#"<path d="M9 18h6M10 21h4M12 3a6 6 0 0 0-3 11v1h6v-1a6 6 0 0 0-3-11z"/>"#;
    pub const TERM: &str =
        r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 10l3 2.5L7 15M13 15h4"/>"#;
    pub const CODE: &str = r#"<path d="M9 7l-5 5 5 5M15 7l5 5-5 5"/>"#;
    pub const GLOBE: &str = r#"<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c5 5 5 12 0 17M12 3.5c-5 5-5 12 0 17"/>"#;
    pub const FOLDER: &str = r#"<path d="M3 6h7l2 3h9v10H3z"/>"#;
    pub const DESK: &str =
        r#"<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/>"#;
    pub const CROP: &str = r#"<path d="M7 3v14h14M3 7h14v14"/>"#;
    pub const FIND: &str = r#"<circle cx="11" cy="11" r="6"/><path d="M16 16l4 4"/>"#;
    pub const TILES: &str = r#"<rect x="3" y="5" width="8" height="6" rx="1"/><rect x="13" y="5" width="8" height="6" rx="1"/><rect x="8" y="14" width="8" height="6" rx="1"/>"#;
    pub const MUTE: &str = r#"<path d="M4 10v4h3l5 4V6L7 10zM16 10l4 4M20 10l-4 4"/>"#;
    pub const PREV: &str = r#"<path d="M18 6l-8 6 8 6zM6 6v12"/>"#;
    pub const PLAY: &str = r#"<path d="M7 5l12 7-12 7z"/>"#;
    pub const NEXT: &str = r#"<path d="M6 6l8 6-8 6zM18 6v12"/>"#;
    pub const PASTE: &str = r#"<path d="M9 5H7a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2"/><rect x="9" y="3" width="6" height="4" rx="1"/><path d="M9 12h6M9 16h4"/>"#;
    pub const COPY: &str = r#"<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>"#;
    pub const LOCK: &str =
        r#"<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>"#;
    pub const WARN: &str = r#"<path d="M12 4l9 16H3zM12 10v4M12 17h.01"/>"#;
    pub const MOVE: &str = r#"<circle cx="12" cy="12" r="3" fill="currentColor"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3"/>"#;
    pub const DRAG: &str =
        r#"<circle cx="6" cy="12" r="3" fill="currentColor"/><path d="M12 12h9M17 8l4 4-4 4"/>"#;
    pub const TAP: &str =
        r#"<circle cx="12" cy="12" r="3" fill="currentColor"/><circle cx="12" cy="12" r="8"/>"#;
    pub const TAP2: &str = r#"<circle cx="8" cy="12" r="3" fill="currentColor"/><circle cx="16" cy="12" r="3" fill="currentColor"/>"#;
    pub const SCROLL: &str = r#"<path d="M8 6v12M5 9l3-3 3 3M16 6v12M13 15l3 3 3-3"/>"#;
    pub const FILTER: &str = r#"<path d="M4 7h16M7 12h10M10 17h4"/>"#;
    pub const CHEV: &str = r#"<path d="M6 9l6 6 6-6"/>"#;
    pub const TRASH: &str = r#"<path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"/>"#;
    pub const BOX: &str = r#"<path d="M4 5h16v4H4zM5 9v10h14V9M10 13h4"/>"#;
    pub const INBOX: &str = r#"<path d="M4 13l3-8h10l3 8v6H4zM4 13h5l1 2h4l1-2h5"/>"#;
    pub const NODES: &str = r#"<circle cx="6" cy="6" r="2.5"/><circle cx="18" cy="9" r="2.5"/><circle cx="9" cy="18" r="2.5"/><path d="M8.4 6.6l7.2 1.8M6.6 8.4l1.8 7.2M16.4 11l-5.6 5.2"/>"#;
    pub const DOC: &str = r#"<path d="M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6"/>"#;
    pub const PHONE: &str =
        r#"<rect x="7" y="3" width="10" height="18" rx="2"/><path d="M11 18h2"/>"#;
    pub const HOME: &str = r#"<path d="M4 11l8-7 8 7v9H4zM10 20v-6h4v6"/>"#;
    pub const HALF: &str =
        r#"<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 1 0 16z" fill="currentColor"/>"#;
    pub const RING: &str = r#"<circle cx="12" cy="12" r="8"/>"#;
    pub const RING_OK: &str = r#"<circle cx="12" cy="12" r="8"/><path d="M8.5 12l2.5 2.5 4.5-5"/>"#;
    pub const RING_NO: &str = r#"<circle cx="12" cy="12" r="8"/><path d="M8.5 12h7"/>"#;
    pub const PINCH: &str = r#"<path d="M14 10l6-6M15 4h5v5M10 14l-6 6M4 15v5h5"/>"#;
}

pub fn ic(path: &'static str, size: u32) -> impl IntoView {
    let svg = format!(
        r#"<svg viewBox="0 0 24 24" width="{size}" height="{size}" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#
    );
    view! { <span class="ic" aria-hidden="true" inner_html=svg></span> }
}

/// 기기 색을 정하는 class — index.html `.win`·`.mac`·`.off`.
pub fn os_class(os: Os, on: bool) -> &'static str {
    match (on, os) {
        (false, _) => "off",
        (true, Os::Windows) => "win",
        (true, Os::Macos) => "mac",
    }
}

pub fn os_name(os: Os) -> &'static str {
    match os {
        Os::Windows => "Windows",
        Os::Macos => "Mac",
    }
}

/// 단추에 쓰는 짧은 말 — 「PC에 붙여넣기」·「맥에 붙여넣기」.
pub fn os_word(os: Os) -> &'static str {
    match os {
        Os::Windows => "PC",
        Os::Macos => "맥",
    }
}

/// OS 표시 — 켜짐이면 기기 색, 꺼짐이면 회색. 모양이 달라 색 없이도 구별된다.
pub fn tile(os: Os, on: bool, size: u32) -> impl IntoView {
    let path = match os {
        Os::Windows => icon::WIN,
        Os::Macos => icon::MAC,
    };
    view! {
        <span class=format!("tile {}", os_class(os, on)) style=format!("width: {size}px; height: {size}px; border-radius: {}px", size * 26 / 100)>
            {ic(path, size * 6 / 10)}
        </span>
    }
}

type Act = (&'static str, Arc<dyn Fn() + Send + Sync>);

#[derive(Clone)]
pub struct Toast {
    pub bad: bool,
    pub text: String,
    /// 알림 안의 단추(되돌리기).
    pub act: Option<Act>,
}

const TOAST_MS: u64 = 5000;

/// 짧은 알림 하나 — 새 것이 앞 것을 덮고, 늦은 타이머가 새 것을 지우지 않는다.
pub fn toast(sig: RwSignal<Option<Toast>>, bad: bool, text: String) {
    show(
        sig,
        Toast {
            bad,
            text,
            act: None,
        },
    );
}

/// 단추가 붙은 알림 — 누르면 알림을 닫고 `f` 를 부른다.
pub fn toast_act(
    sig: RwSignal<Option<Toast>>,
    text: String,
    name: &'static str,
    f: impl Fn() + Send + Sync + 'static,
) {
    let act: Option<Act> = Some((name, Arc::new(f)));
    show(
        sig,
        Toast {
            bad: false,
            text,
            act,
        },
    );
}

fn show(sig: RwSignal<Option<Toast>>, t: Toast) {
    thread_local!(static GEN: Cell<u32> = const { Cell::new(0) });
    let gen = GEN.with(|g| {
        g.set(g.get().wrapping_add(1));
        g.get()
    });
    sig.set(Some(t));
    set_timeout(
        move || {
            if GEN.with(Cell::get) == gen {
                sig.set(None);
            }
        },
        Duration::from_millis(TOAST_MS),
    );
}
