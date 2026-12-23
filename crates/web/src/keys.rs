//! 단축키 판 — Claude Code 를 다루는 키를 뜻으로 보인다. 자주 쓰는 5개는 크게, 멈추는 것은 빨강. 키 이름은 읽어 주는 이름에만.
//! 사용자 2026-11-30 「직관적으로 내가 보면 알 수 있게」, 2026-12-23 「읽어야할 정보가 너무 많은 구조」.
use crate::input::{HID_ALT, HID_CTRL, HID_ENTER, HID_ESC, HID_SHIFT, HID_TAB, HID_WIN};
use crate::ui::{ic, icon};
use crate::vkbd::Act;
use leptos::prelude::*;
use proto::Os;
use web_sys::PointerEvent;

/// (그림, 뜻, 키 이름, 키들 — 앞은 수정키, 횟수).
type Hot = (&'static str, &'static str, &'static str, &'static [u16], u8);

/// 근거: code.claude.com/docs/en/interactive-mode (2026-11-30). Claude Code 키는 맥 터미널에서도 Ctrl.
const BIG: [Hot; 5] = [
    (icon::STOP, "중단", "Esc", &[HID_ESC], 1),
    (icon::BAN, "취소", "Ctrl+C", &[HID_CTRL, 0x06], 1),
    (icon::UNDO, "되감기", "Esc 두 번", &[HID_ESC], 2),
    (icon::SWAP, "모드", "Shift+Tab", &[HID_SHIFT, HID_TAB], 1),
    (icon::DOWN, "뒤로 보냄", "Ctrl+B", &[HID_CTRL, 0x05], 1),
];

const CTRL_TAB: Hot = (icon::RIGHT, "다음 탭", "Ctrl+Tab", &[HID_CTRL, HID_TAB], 1);
const CTRL_SHIFT_TAB: Hot = (
    icon::LEFT,
    "이전 탭",
    "Ctrl+Shift+Tab",
    &[HID_CTRL, HID_SHIFT, HID_TAB],
    1,
);

/// 터미널 탭·창 — OS 마다 키가 다르다(Windows Terminal·맥 터미널 기본값).
fn tabs(os: Os) -> [Hot; 4] {
    match os {
        Os::Windows => [
            CTRL_SHIFT_TAB,
            CTRL_TAB,
            (
                icon::PLUS,
                "새 탭",
                "Ctrl+Shift+T",
                &[HID_CTRL, HID_SHIFT, 0x17],
                1,
            ),
            (
                icon::WINDOWS,
                "창 바꾸기",
                "Alt+Tab",
                &[HID_ALT, HID_TAB],
                1,
            ),
        ],
        Os::Macos => [
            CTRL_SHIFT_TAB,
            CTRL_TAB,
            (icon::PLUS, "새 탭", "Command+T", &[HID_WIN, 0x17], 1),
            (
                icon::WINDOWS,
                "앱 바꾸기",
                "Command+Tab",
                &[HID_WIN, HID_TAB],
                1,
            ),
        ],
    }
}

/// 맥에서 Alt 두 개(모델·생각 모드)는 터미널의 「Option 을 Meta 로」 설정이 켜져 있어야 듣는다.
const MORE: [Hot; 8] = [
    (icon::CLOCK, "기록 찾기", "Ctrl+R", &[HID_CTRL, 0x15], 1),
    (icon::CHAT, "대화 보기", "Ctrl+O", &[HID_CTRL, 0x12], 1),
    (icon::CHECK, "할 일", "Ctrl+T", &[HID_CTRL, 0x17], 1),
    (icon::WIPE, "화면 정리", "Ctrl+L", &[HID_CTRL, 0x0F], 1),
    (icon::IMG, "이미지", "Ctrl+V", &[HID_CTRL, 0x19], 1),
    (icon::PEN, "편집기", "Ctrl+G", &[HID_CTRL, 0x0A], 1),
    (icon::CUBE, "모델", "Alt+P", &[HID_ALT, 0x13], 1),
    (icon::BULB, "생각 모드", "Alt+T", &[HID_ALT, 0x17], 1),
];

#[component]
pub fn Keys(os: Os, on: Callback<Act>) -> impl IntoView {
    let hot = move |(path, what, name, keys, times): Hot, class: String| {
        view! {
            <button class=class aria-label=format!("{what} ({name})")
                on:pointerdown=move |e: PointerEvent| { e.prevent_default(); on.run(Act::Chord(keys, times)); }>
                {ic(path, 22)}<span>{what}</span>
            </button>
        }
    };
    let plain = move |label: &'static str, aria: &'static str, class: &'static str, act: Act| {
        view! {
            <button class=format!("hk line {class}") aria-label=aria
                on:pointerdown=move |e: PointerEvent| { e.prevent_default(); on.run(act); }>{label}</button>
        }
    };
    let ch = |ch: char, hid: u16, shift: bool| Act::Char { ch, hid, shift };
    let big = BIG
        .into_iter()
        .enumerate()
        .map(|(i, k)| hot(k, format!("hk big b{i}")))
        .collect_view();
    view! {
        <div class="hot" role="group" aria-label="단축키">
            <h2>"Claude Code"</h2>
            <div class="hrow r-big">{big}</div>
            <div class="hrow r-tab">{tabs(os).map(|k| hot(k, "hk tab".into())).collect_view()}</div>
            <div class="hrow r-more">{MORE.map(|k| hot(k, "hk more".into())).collect_view()}</div>
            <div class="hrow r-ch">
                {plain("/", "명령 (/)", "", ch('/', 0x38, false))}
                {plain("@", "파일 (@)", "", ch('@', 0x1F, true))}
                {plain("!", "셸 (!)", "", ch('!', 0x1E, true))}
                {plain("↑", "앞 입력", "", Act::Key(0x52))}
                {plain("↓", "뒤 입력", "", Act::Key(0x51))}
            </div>
            <div class="hrow r-end">
                {plain("줄바꿈", "줄바꿈 (Ctrl+J)", "", Act::Chord(&[HID_CTRL, 0x0D], 1))}
                {plain("띄어쓰기", "띄어쓰기", "space", ch(' ', 0x2C, false))}
                {plain("Enter", "Enter", "enter", Act::Key(HID_ENTER))}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 맥에서는 Win 자리가 Command 다 — 창·탭 키만 바뀌고 Claude Code 키는 같다.
    #[test]
    fn mac_uses_command_for_tabs_only() {
        assert_eq!(tabs(Os::Macos)[2].3, &[HID_WIN, 0x17]);
        assert_eq!(tabs(Os::Macos)[3].3, &[HID_WIN, HID_TAB]);
        assert_eq!(tabs(Os::Windows)[3].3, &[HID_ALT, HID_TAB]);
        assert!(BIG.iter().chain(&MORE).all(|k| !k.3.contains(&HID_WIN)));
    }
}
