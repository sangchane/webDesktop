//! 입력 주입(CGEvent) — D-01·D-02·D-03, Windows inject.rs 와 같은 이름·뜻. 키는 맥 가상 키 코드(물리 자리)로 보낸다.
//! 손쉬운 사용 권한이 없으면 OS 가 조용히 버린다 — 권한은 시작할 때 요청한다(`request_permissions`).
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGDisplayBounds, CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID,
    CGEventTapLocation, CGEventType, CGMainDisplayID, CGMouseButton, CGScrollEventUnit,
};
use proto::{Input, MouseButton};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// USB HID 키보드 페이지(0x07) → 맥 가상 키 코드(Carbon kVK_*). 웹앱 `input::hid_usage` 가 보내는 키를 모두 덮는다.
/// PrintScreen·ScrollLock·Pause 는 맥에 없어 F13~F15, Insert 는 Help 자리.
pub fn key(hid: u16) -> Option<u16> {
    const LETTERS: [u16; 26] = [
        0x00, 0x0B, 0x08, 0x02, 0x0E, 0x03, 0x05, 0x04, 0x22, 0x26, 0x28, 0x25, 0x2E, 0x2D, 0x1F,
        0x23, 0x0C, 0x0F, 0x01, 0x11, 0x20, 0x09, 0x0D, 0x07, 0x10, 0x06,
    ];
    const DIGITS: [u16; 10] = [0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1A, 0x1C, 0x19, 0x1D];
    const F1_12: [u16; 12] = [
        0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F,
    ];
    Some(match hid {
        0x04..=0x1D => LETTERS[(hid - 0x04) as usize],
        0x1E..=0x27 => DIGITS[(hid - 0x1E) as usize],
        0x28 => 0x24,        // Return
        0x29 => 0x35,        // Escape
        0x2A => 0x33,        // Backspace
        0x2B => 0x30,        // Tab
        0x2C => 0x31,        // Space
        0x2D => 0x1B,        // -
        0x2E => 0x18,        // =
        0x2F => 0x21,        // [
        0x30 => 0x1E,        // ]
        0x31 | 0x32 => 0x2A, // \
        0x33 => 0x29,        // ;
        0x34 => 0x27,        // '
        0x35 => 0x32,        // `
        0x36 => 0x2B,        // ,
        0x37 => 0x2F,        // .
        0x38 => 0x2C,        // /
        0x39 => 0x39,        // CapsLock
        0x3A..=0x45 => F1_12[(hid - 0x3A) as usize],
        0x46 => 0x69, // PrintScreen → F13
        0x47 => 0x6B, // ScrollLock → F14
        0x48 => 0x71, // Pause → F15
        0x49 => 0x72, // Insert → Help
        0x4A => 0x73, // Home
        0x4B => 0x74, // PageUp
        0x4C => 0x75, // Delete(앞 지우기)
        0x4D => 0x77, // End
        0x4E => 0x79, // PageDown
        0x4F => 0x7C, // →
        0x50 => 0x7B, // ←
        0x51 => 0x7D, // ↓
        0x52 => 0x7E, // ↑
        // 숫자패드(실제 자판 — FR-026).
        0x53 => 0x47,
        0x54 => 0x4B,
        0x55 => 0x43,
        0x56 => 0x4E,
        0x57 => 0x45,
        0x58 => 0x4C,
        0x59..=0x61 => {
            const PAD: [u16; 9] = [0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5B, 0x5C];
            PAD[(hid - 0x59) as usize]
        }
        0x62 => 0x52,
        0x63 => 0x41,
        0x64 => 0x0A, // ISO § 자리
        0x65 => 0x6E, // 메뉴 키
        0xE0 => 0x3B, // 왼 Control
        0xE1 => 0x38, // 왼 Shift
        0xE2 => 0x3A, // 왼 Option(Alt)
        0xE3 => 0x37, // 왼 Command(Win)
        0xE4 => 0x3E, // 오른 Control
        0xE5 => 0x3C, // 오른 Shift
        0xE6 => 0x3D, // 오른 Option
        0xE7 => 0x36, // 오른 Command
        _ => return None,
    })
}

/// HID 수정키 → 이벤트에 붙일 플래그. 합성 이벤트는 OS 가 수정키 상태를 붙여 주지 않아 매번 직접 붙인다.
fn mod_flag(hid: u16) -> CGEventFlags {
    match hid {
        0xE0 | 0xE4 => CGEventFlags::MaskControl,
        0xE1 | 0xE5 => CGEventFlags::MaskShift,
        0xE2 | 0xE6 => CGEventFlags::MaskAlternate,
        0xE3 | 0xE7 => CGEventFlags::MaskCommand,
        _ => CGEventFlags::empty(),
    }
}

/// 0~1 → 기본 모니터의 전역 좌표(점) — 캡처하는 모니터와 같다.
pub fn point(x: f32, y: f32) -> CGPoint {
    let b = CGDisplayBounds(CGMainDisplayID());
    CGPoint {
        x: b.origin.x + x.clamp(0.0, 1.0) as f64 * (b.size.width - 1.0).max(0.0),
        y: b.origin.y + y.clamp(0.0, 1.0) as f64 * (b.size.height - 1.0).max(0.0),
    }
}

/// 뷰어 휠(px, 아래·오른쪽이 +) → 맥 휠(픽셀 단위, 위·왼쪽이 +).
pub fn wheel(d_px: f32) -> i32 {
    (-d_px).round() as i32
}

/// 맥 기본 두 번 누르기 간격과 허용 거리(점).
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
const DOUBLE_CLICK_SLOP: f64 = 4.0;
/// 한 이벤트에 실을 수 있는 UTF-16 글자 수(CGEventKeyboardSetUnicodeString 한도 20).
const TEXT_CHUNK: usize = 20;

fn post(ev: Option<CFRetained<CGEvent>>, flags: CGEventFlags) -> bool {
    let Some(ev) = ev else {
        tracing::warn!(event = "input.blocked", why = "CGEvent 만들기 실패");
        return false;
    };
    CGEvent::set_flags(Some(&ev), flags);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
    true
}

/// 이미 만들어진 이벤트(미디어 키)를 보낸다.
pub fn post_event(ev: &CGEvent) {
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(ev));
}

/// 키 조합 한 번(FR-024) — HID 자리로 차례로 누르고 거꾸로 놓는다. 하나라도 못 보내면 false(놓기는 끝까지 한다).
pub fn chord(hids: &[u16]) -> bool {
    // 화살표는 실제 키보드처럼 Fn·숫자판 표시가 있어야 Mission Control 단축키로 안다.
    let arrow = if hids.iter().any(|h| matches!(h, 0x4F..=0x52)) {
        CGEventFlags::MaskSecondaryFn | CGEventFlags::MaskNumericPad
    } else {
        CGEventFlags::empty()
    };
    let mut held = CGEventFlags::empty();
    let mut ok = true;
    let steps = hids
        .iter()
        .map(|&h| (h, true))
        .chain(hids.iter().rev().map(|&h| (h, false)));
    for (h, down) in steps {
        let f = mod_flag(h);
        held = if down { held | f } else { held - f };
        let extra = if f.is_empty() {
            arrow
        } else {
            CGEventFlags::empty()
        };
        ok &=
            key(h).is_some_and(|c| post(CGEvent::new_keyboard_event(None, c, down), held | extra));
    }
    ok
}

fn cg_button(b: MouseButton) -> CGMouseButton {
    match b {
        MouseButton::Left => CGMouseButton::Left,
        MouseButton::Right => CGMouseButton::Right,
        MouseButton::Middle => CGMouseButton::Center,
    }
}

fn button_type(b: MouseButton, down: bool) -> CGEventType {
    match (b, down) {
        (MouseButton::Left, true) => CGEventType::LeftMouseDown,
        (MouseButton::Left, false) => CGEventType::LeftMouseUp,
        (MouseButton::Right, true) => CGEventType::RightMouseDown,
        (MouseButton::Right, false) => CGEventType::RightMouseUp,
        (MouseButton::Middle, true) => CGEventType::OtherMouseDown,
        (MouseButton::Middle, false) => CGEventType::OtherMouseUp,
    }
}

/// 눌린 키·버튼을 기억해 채널이 닫히면 모두 놓는다(DL-17 — 뷰어가 사라져도 호스트에 눌린 채 남지 않게).
#[derive(Default)]
pub struct Injector {
    keys: HashSet<u16>,
    buttons: Vec<MouseButton>,
    pos: Option<CGPoint>,
    /// 앞 누름(버튼·시각·자리)과 연속 횟수 — 맥은 이벤트에 「몇 번째 누름」을 적어야 두 번 누르기로 안다.
    last_down: Option<(MouseButton, Instant, CGPoint)>,
    clicks: i64,
}

impl Injector {
    fn flags(&self) -> CGEventFlags {
        self.keys
            .iter()
            .fold(CGEventFlags::empty(), |f, &h| f | mod_flag(h))
    }

    /// 이 세션에서 아직 옮긴 적이 없으면 지금 커서 자리(Windows 와 같이 그 자리에서 누른다).
    fn here(&self) -> CGPoint {
        self.pos
            .unwrap_or_else(|| CGEvent::location(CGEvent::new(None).as_deref()))
    }

    fn mouse(&self, t: CGEventType, b: MouseButton, clicks: i64) -> bool {
        let ev = CGEvent::new_mouse_event(None, t, self.here(), cg_button(b));
        if let Some(e) = &ev {
            CGEvent::set_integer_value_field(Some(e), CGEventField::MouseEventClickState, clicks);
        }
        post(ev, self.flags())
    }

    pub fn apply(&mut self, i: &Input) {
        match i {
            Input::MouseMove { x, y, .. } => {
                let p = point(*x, *y);
                self.pos = Some(p);
                // 누른 채 움직이면 끌기 이벤트여야 창·선택이 따라온다.
                let (t, b) = match self.buttons.last() {
                    Some(MouseButton::Left) => (CGEventType::LeftMouseDragged, MouseButton::Left),
                    Some(MouseButton::Right) => {
                        (CGEventType::RightMouseDragged, MouseButton::Right)
                    }
                    Some(MouseButton::Middle) => {
                        (CGEventType::OtherMouseDragged, MouseButton::Middle)
                    }
                    None => (CGEventType::MouseMoved, MouseButton::Left),
                };
                self.mouse(t, b, 0);
            }
            Input::MouseButton { button, down, .. } => {
                let here = self.here();
                if *down {
                    let now = Instant::now();
                    let again = self.last_down.is_some_and(|(b, t, p)| {
                        b == *button
                            && now - t <= DOUBLE_CLICK
                            && (p.x - here.x).abs() <= DOUBLE_CLICK_SLOP
                            && (p.y - here.y).abs() <= DOUBLE_CLICK_SLOP
                    });
                    self.clicks = if again { self.clicks + 1 } else { 1 };
                    self.last_down = Some((*button, now, here));
                }
                self.mouse(button_type(*button, *down), *button, self.clicks.max(1));
                self.buttons.retain(|b| b != button);
                if *down {
                    self.buttons.push(*button);
                }
            }
            Input::Wheel { dx, dy, .. } => {
                let ev = CGEvent::new_scroll_wheel_event2(
                    None,
                    CGScrollEventUnit::Pixel,
                    2,
                    wheel(*dy),
                    wheel(*dx),
                    0,
                );
                post(ev, self.flags());
            }
            Input::Key {
                hid_usage, down, ..
            } => {
                // 한/영(FR-026) — 맥의 기본 「이전 입력 소스」 단축키 Ctrl+Space 로.
                if *hid_usage == 0x90 {
                    if *down {
                        chord(&[0xE0, 0x2C]);
                    }
                    return;
                }
                let Some(code) = key(*hid_usage) else {
                    tracing::warn!(event = "input.unknown_key", hid = hid_usage);
                    return;
                };
                // 수정키 자신의 플래그는 누를 때 켜지고 놓을 때 꺼진다 — 장부를 먼저 고친다.
                if *down {
                    self.keys.insert(*hid_usage);
                } else {
                    self.keys.remove(hid_usage);
                }
                post(CGEvent::new_keyboard_event(None, code, *down), self.flags());
            }
            Input::Text { text, .. } => {
                for chunk in text_chunks(text) {
                    let chunk = &chunk[..];
                    for down in [true, false] {
                        let ev = CGEvent::new_keyboard_event(None, 0, down);
                        if let Some(e) = &ev {
                            // SAFETY: chunk 는 이 호출 동안 살아 있고 길이를 함께 넘긴다.
                            unsafe {
                                CGEvent::keyboard_set_unicode_string(
                                    Some(e),
                                    chunk.len() as _,
                                    chunk.as_ptr(),
                                )
                            };
                        }
                        post(ev, CGEventFlags::empty());
                    }
                }
            }
        }
    }

    pub fn release_all(&mut self) {
        let keys: Vec<u16> = self.keys.drain().collect();
        for h in keys {
            if let Some(code) = key(h) {
                post(CGEvent::new_keyboard_event(None, code, false), self.flags());
            }
        }
        for b in std::mem::take(&mut self.buttons) {
            self.mouse(button_type(b, false), b, 1);
        }
    }
}

/// 글자를 UTF-16 TEXT_CHUNK 단위 이하로 나눈다 — 글자(char) 경계에서만 끊어 이모지 짝이 갈리지 않게.
fn text_chunks(text: &str) -> Vec<Vec<u16>> {
    let mut out: Vec<Vec<u16>> = vec![];
    let mut buf = [0u16; 2];
    for c in text.chars() {
        let u = c.encode_utf16(&mut buf);
        match out.last_mut() {
            Some(last) if last.len() + u.len() <= TEXT_CHUNK => last.extend_from_slice(u),
            _ => out.push(u.to_vec()),
        }
    }
    out
}

/// 맥이 눌렸다고 보는 수정키를 놓는다. 세션 시작에만 부른다(Windows 와 같은 이유 — 끝에 부르면 맥 앞 사람의 키까지 놓는다).
pub fn release_stuck_mods() {
    let held: Vec<u16> = (0xE0..=0xE7u16)
        .filter(|&h| {
            key(h)
                .is_some_and(|c| CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, c))
        })
        .collect();
    if held.is_empty() {
        return;
    }
    for &h in &held {
        if let Some(c) = key(h) {
            post(
                CGEvent::new_keyboard_event(None, c, false),
                CGEventFlags::empty(),
            );
        }
    }
    tracing::warn!(event = "input.stuck_mods", hid = ?held, released = true);
}

/// 오류·panic 으로 세션이 끝나도 눌린 키·버튼을 놓는다.
impl Drop for Injector {
    fn drop(&mut self) {
        self.release_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_table_covers_web_keys() {
        assert_eq!(key(0x04), Some(0x00)); // A
        assert_eq!(key(0x1D), Some(0x06)); // Z
        assert_eq!(key(0x1E), Some(0x12)); // 1
        assert_eq!(key(0x27), Some(0x1D)); // 0
        assert_eq!(key(0x3A), Some(0x7A)); // F1
        assert_eq!(key(0x3E), Some(0x60)); // F5
        assert_eq!(key(0x45), Some(0x6F)); // F12
        assert_eq!(key(0x2A), Some(0x33)); // Backspace
        assert_eq!(key(0x4C), Some(0x75)); // 앞 지우기
        assert_eq!(key(0x52), Some(0x7E)); // 위
        assert_eq!(key(0xE3), Some(0x37)); // 왼 Command
                                           // 웹앱 hid_usage 가 내는 범위와 실제 자판의 숫자패드 전부.
        for h in (0x04..=0x65).chain(0xE0..=0xE7) {
            assert!(key(h).is_some(), "HID {h:#x}");
        }
        assert_eq!(key(0x90), None);
        // 글자·숫자 자리는 겹치지 않는다.
        let mut seen = HashSet::new();
        for h in 0x04..=0x27 {
            assert!(seen.insert(key(h).unwrap()), "HID {h:#x} 겹침");
        }
    }

    fn cursor() -> CGPoint {
        CGEvent::location(CGEvent::new(None).as_deref())
    }

    /// 실제 커서를 옮겼다가 되돌린다. 손쉬운 사용 권한이 없으면 OS 가 버린다 — 실패가 아니라 건너뜀.
    #[test]
    fn mouse_move_reaches_macos() {
        let before = cursor();
        let mut inj = Injector::default();
        inj.apply(&Input::MouseMove {
            seq: 1,
            x: 0.25,
            y: 0.25,
        });
        std::thread::sleep(Duration::from_millis(100));
        let (got, want) = (cursor(), point(0.25, 0.25));
        CGEvent::post(
            CGEventTapLocation::HIDEventTap,
            CGEvent::new_mouse_event(None, CGEventType::MouseMoved, before, CGMouseButton::Left)
                .as_deref(),
        );
        if (got.x - before.x).abs() < 1.0 && (got.y - before.y).abs() < 1.0 {
            eprintln!("커서가 안 움직임(손쉬운 사용 권한 없음) — 건너뜀");
            return;
        }
        assert!(
            (got.x - want.x).abs() <= 1.0 && (got.y - want.y).abs() <= 1.0,
            "{got:?} != {want:?}"
        );
    }

    /// 장부 밖에서 눌린 Ctrl(앞 세션의 놓기가 사라짐)을 맥 상태로 찾아 놓는다. 실제 키 상태를 바꾼다.
    #[test]
    fn stuck_ctrl_is_released_from_macos_state() {
        let ctrl = || CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, 0x3B);
        post(
            CGEvent::new_keyboard_event(None, 0x3B, true),
            CGEventFlags::MaskControl,
        );
        std::thread::sleep(Duration::from_millis(50));
        if !ctrl() {
            eprintln!("Ctrl 누르기가 안 감(손쉬운 사용 권한 없음) — 건너뜀");
            return;
        }
        release_stuck_mods();
        std::thread::sleep(Duration::from_millis(50));
        assert!(!ctrl(), "Ctrl 이 눌린 채 남음");
    }

    #[test]
    fn text_chunks_keep_surrogate_pairs() {
        let s = format!("{}😀끝", "가".repeat(19)); // 19 + 2(짝) — 짝은 다음 조각으로
        let c = text_chunks(&s);
        assert_eq!(c.iter().map(Vec::len).collect::<Vec<_>>(), vec![19, 3]);
        assert_eq!(String::from_utf16(&c.concat()).unwrap(), s);
        assert!(text_chunks("").is_empty());
    }

    #[test]
    fn modifier_flags_and_wheel() {
        let mut inj = Injector::default();
        inj.keys.extend([0xE0, 0xE1, 0x04]); // Ctrl·Shift·A
        assert_eq!(
            inj.flags(),
            CGEventFlags::MaskControl | CGEventFlags::MaskShift
        );
        inj.keys.clear(); // Drop 이 실제 키를 놓지 않게
        assert_eq!(wheel(100.0), -100); // 아래로
        assert_eq!(wheel(-40.4), 40);
    }
}
