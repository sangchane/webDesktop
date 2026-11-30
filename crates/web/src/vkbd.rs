//! 자체 가상 키보드 — 화면 아래에 붙는 PC 자판(글자·기호·Fn 3층, 한글 두벌식). 보내기는 `remote` 가 맡는다(`Act`).
//! 시스템 자판에 없는 Esc·F키·방향키를 주고, 한글은 웹앱이 조합해 호스트 IME 와 상관없이 같은 글을 보낸다.
use crate::input::{HID_BACKSPACE, HID_ENTER};
use leptos::prelude::*;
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
    /// 단축키(앞 키들 = 수정키, 마지막 = 그 키)를 n 번 — AI 층.
    Chord(&'static [u16], u8),
    Backspace,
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
    Ai,
}

const CTRL: u16 = 0xE0;
const SHIFT: u16 = 0xE1;
const ALT: u16 = 0xE2;
const ESC: u16 = 0x29;

/// AI 층 — Claude Code·Codex CLI 에서 자주 쓰는 키 + 터미널 탭·창 이동. (그림, 뜻, 키 이름, 키들, 횟수).
/// 근거: code.claude.com/docs/en/interactive-mode, learn.chatgpt.com/codex/developer-commands (2026-11-30). 탭 키는 Windows Terminal 기본.
/// 뜻은 Claude Code 기준. Codex 에서 다른 것: Ctrl+O = 마지막 답 복사, Ctrl+C = 끝내기, Esc 두 번 = 앞 메시지 고치기.
/// 그림은 iOS·Android 기본 글꼴에 있는 글자만(그림 글자 아님). 뜻을 크게, 키는 작게 — 사용자 2026-11-30 「직관적으로 내가 보면 알 수 있게」.
type AiKey = (&'static str, &'static str, &'static str, &'static [u16], u8);
const TAB: u16 = 0x2B;
const AI_KEYS: [[AiKey; 4]; 5] = [
    [
        ("‹", "이전 탭", "Ctrl+Shift+Tab", &[CTRL, SHIFT, TAB], 1),
        ("›", "다음 탭", "Ctrl+Tab", &[CTRL, TAB], 1),
        ("+", "새 탭", "Ctrl+Shift+T", &[CTRL, SHIFT, 0x17], 1),
        ("❐", "창 바꾸기", "Alt+Tab", &[ALT, TAB], 1),
    ],
    [
        ("■", "중단", "Esc", &[ESC], 1),
        ("↶", "되감기", "Esc 두 번", &[ESC], 2),
        ("⇆", "모드", "Shift+Tab", &[SHIFT, TAB], 1),
        ("✕", "취소", "Ctrl+C", &[CTRL, 0x06], 1),
    ],
    [
        ("↵", "줄바꿈", "Ctrl+J", &[CTRL, 0x0D], 1),
        ("↺", "기록 찾기", "Ctrl+R", &[CTRL, 0x15], 1),
        ("☰", "대화 보기", "Ctrl+O", &[CTRL, 0x12], 1),
        ("▢", "화면 정리", "Ctrl+L", &[CTRL, 0x0F], 1),
    ],
    [
        ("⇣", "뒤로 돌리기", "Ctrl+B", &[CTRL, 0x05], 1),
        ("✓", "할 일", "Ctrl+T", &[CTRL, 0x17], 1),
        ("✎", "편집기", "Ctrl+G", &[CTRL, 0x0A], 1),
        ("▣", "이미지", "Ctrl+V", &[CTRL, 0x19], 1),
    ],
    [
        ("◆", "모델", "Alt+P", &[ALT, 0x13], 1),
        ("✱", "생각 모드", "Alt+T", &[ALT, 0x17], 1),
        ("↑", "앞 입력", "↑", &[0x52], 1),
        ("↓", "뒤 입력", "↓", &[0x51], 1),
    ],
];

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
    /// 마지막에 쓴 탭 — 키보드를 닫았다 열어도 그 탭으로(터미널에서 단축키 탭을 계속 쓸 때).
    static LAST: std::cell::Cell<Layer> = const { std::cell::Cell::new(Layer::Letters) };
}

/// 맨 위 탭 — (보이는 이름, 읽어 줄 이름, 층). 사용자 2026-11-30 「특수문자나 숫자 쓰기 불편하고 단축 버튼 찾기 힘들더라」.
const TABS: [(&str, &str, Layer); 4] = [
    ("가·A", "글자", Layer::Letters),
    ("123·#", "숫자·기호", Layer::Symbols),
    ("F1·→", "기능키", Layer::Fn),
    ("단축키", "AI 단축키", Layer::Ai),
];

#[component]
pub fn VKbd(on: Callback<Act>) -> impl IntoView {
    let layer = RwSignal::new(LAST.with(|l| l.get()));
    Effect::new(move || LAST.with(|l| l.set(layer.get())));
    let shift = RwSignal::new(false);
    let ko = RwSignal::new(false);
    on_cleanup(stop_repeat);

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
    // 그림·뜻 위, 키 이름 아래 두 줄. 읽어 줄 이름은 「뜻 (키)」.
    let ai = move || {
        let rows = AI_KEYS
            .iter()
            .map(|row| {
                let keys = row
                    .iter()
                    .map(|&(icon, what, name, keys, times)| {
                        view! {
                            <button class="vk mod ai" aria-label=format!("{what} ({name})")
                                on:pointerdown=move |e: PointerEvent| { e.prevent_default(); on.run(Act::Chord(keys, times)); }>
                                <span><b aria-hidden="true">{icon}</b>" "{what}</span><small>{name}</small>
                            </button>
                        }
                    })
                    .collect_view();
                view! { <div class="vrow">{keys}</div> }
            })
            .collect_view();
        let ch = |c: char, hid: u16, shift: bool| {
            key(
                Signal::stored(c.to_string()),
                None,
                "",
                Act::Char { ch: c, hid, shift },
            )
        };
        view! {
            {rows}
            <div class="vrow">
                {ch('/', 0x38, false)}
                {ch('@', 0x1F, true)}
                {ch('!', 0x1E, true)}
                {key(txt("space"), Some("띄어쓰기"), "space", Act::Char { ch: ' ', hid: 0x2C, shift: false })}
                {key(txt("Enter"), None, "mod wide", Act::Key(HID_ENTER))}
            </div>
        }
    };

    view! {
        <div class="vkbd" role="group" aria-label="가상 키보드" on:touchstart=|_| ()>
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
                Layer::Ai => ai().into_any(),
            }}
        </div>
    }
}
