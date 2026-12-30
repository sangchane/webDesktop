//! 이 맥의 마우스·키보드 가로채기(FR-026) — CGEventTap. 이어진 동안에만 건다. 손쉬운 사용 권한이 있어야 열린다.
use super::inject::key;
use crate::kvm::core::{Grab, Raw, Rect};
use crate::kvm::Shared;
use objc2_core_foundation::{
    kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFMachPort, CFRetained, CFRunLoop, CGPoint,
};
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGDirectDisplayID, CGDisplayBounds, CGEvent,
    CGEventField, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType, CGGetActiveDisplayList, CGMainDisplayID, CGWarpMouseCursorPosition,
};
use proto::MouseButton;
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

thread_local! {
    /// 탭 콜백은 만든 실의 run loop 에서 불린다.
    static SHARED: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
    static TAP: RefCell<Option<CFRetained<CFMachPort>>> = const { RefCell::new(None) };
}

/// 글쇠 수정키의 좌우 비트(IOLLEvent.h NX_DEVICE*KEYMASK) — 키 코드는 눌림·놓임을 말해 주지 않는다.
const MOD_BITS: [(u16, u64); 8] = [
    (0xE0, 0x1),
    (0xE1, 0x2),
    (0xE2, 0x20),
    (0xE3, 0x8),
    (0xE4, 0x2000),
    (0xE5, 0x4),
    (0xE6, 0x40),
    (0xE7, 0x10),
];
const CAPS_LOCK: u16 = 0x39;
const LANG1: u16 = 0x90;
const DISPLAYS_MAX: usize = 16;

pub struct Hook {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Hook {
    pub fn start(shared: Arc<Shared>) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let stopped = stop.clone();
        let join = std::thread::spawn(move || {
            SHARED.with(|s| *s.borrow_mut() = Some(shared));
            let mask = [
                CGEventType::MouseMoved,
                CGEventType::LeftMouseDragged,
                CGEventType::RightMouseDragged,
                CGEventType::OtherMouseDragged,
                CGEventType::LeftMouseDown,
                CGEventType::LeftMouseUp,
                CGEventType::RightMouseDown,
                CGEventType::RightMouseUp,
                CGEventType::OtherMouseDown,
                CGEventType::OtherMouseUp,
                CGEventType::ScrollWheel,
                CGEventType::KeyDown,
                CGEventType::KeyUp,
                CGEventType::FlagsChanged,
            ]
            .iter()
            .fold(0u64, |m, t| m | 1 << t.0);
            // SAFETY: 콜백은 이 실의 run loop 에서만 불리고, 실이 끝나기 전에 탭을 끈다.
            let tap = unsafe {
                CGEvent::tap_create(
                    CGEventTapLocation::HIDEventTap,
                    CGEventTapPlacement::HeadInsertEventTap,
                    CGEventTapOptions::Default,
                    mask,
                    Some(on_event),
                    std::ptr::null_mut(),
                )
            };
            let source = tap
                .as_ref()
                .and_then(|t| CFMachPort::new_run_loop_source(None, Some(t), 0));
            let (Some(tap), Some(source), Some(rl)) = (tap, source, CFRunLoop::current()) else {
                let _ = tx.send(Err(std::io::Error::other(
                    "이벤트 탭을 못 엶(손쉬운 사용 권한)",
                )));
                return;
            };
            // SAFETY: 프레임워크가 주는 상수.
            rl.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
            TAP.with(|t| *t.borrow_mut() = Some(tap.clone()));
            let _ = tx.send(Ok(()));
            while !stopped.load(Ordering::Relaxed) {
                // SAFETY: 프레임워크가 주는 상수.
                CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.2, false);
            }
            CGEvent::tap_enable(&tap, false);
        });
        rx.recv()
            .map_err(|_| std::io::Error::other("탭 실이 끝남"))??;
        Ok(Self {
            stop,
            join: Some(join),
        })
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

pub fn screen() -> (Rect, (f64, f64)) {
    let mut ids = [0 as CGDirectDisplayID; DISPLAYS_MAX];
    let mut n = 0u32;
    // SAFETY: 배열 길이를 함께 넘기고 개수는 지역 변수에 받는다.
    unsafe { CGGetActiveDisplayList(DISPLAYS_MAX as u32, ids.as_mut_ptr(), &mut n) };
    let main = CGDisplayBounds(CGMainDisplayID());
    let mut r = Rect {
        left: main.origin.x,
        top: main.origin.y,
        right: main.origin.x + main.size.width,
        bottom: main.origin.y + main.size.height,
    };
    for &id in &ids[..(n as usize).min(DISPLAYS_MAX)] {
        let b = CGDisplayBounds(id);
        r.left = r.left.min(b.origin.x);
        r.top = r.top.min(b.origin.y);
        r.right = r.right.max(b.origin.x + b.size.width);
        r.bottom = r.bottom.max(b.origin.y + b.size.height);
    }
    (r, (main.size.width.max(1.0), main.size.height.max(1.0)))
}

/// 맥은 이벤트를 삼켜도 커서가 움직인다 — 넘어가 있는 동안 마우스와 커서를 떼어 놓는다.
pub fn grab(g: Grab) {
    match g {
        Grab::Away => {
            CGAssociateMouseAndMouseCursorPosition(false);
        }
        Grab::Home(x, y) => {
            CGWarpMouseCursorPosition(CGPoint { x, y });
            CGAssociateMouseAndMouseCursorPosition(true);
        }
    }
}

/// true = 삼킨다.
fn feed(raw: Raw) -> bool {
    let Some(s) = SHARED.with(|s| s.borrow().clone()) else {
        return false;
    };
    let (swallow, g) = s.feed(raw);
    if let Some(g) = g {
        grab(g);
        // 그 틈에 연결 실이 먼저 거뒀으면 커서가 붙잡힌 채 남는다 — 다시 놓는다.
        if g == Grab::Away && !s.away() {
            CGAssociateMouseAndMouseCursorPosition(true);
        }
    }
    swallow
}

unsafe extern "C-unwind" fn on_event(
    _: CGEventTapProxy,
    t: CGEventType,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    // 콜백이 늦어 OS 가 탭을 껐다 — 커서를 거두고 다시 켠다.
    if t == CGEventType::TapDisabledByTimeout || t == CGEventType::TapDisabledByUserInput {
        if let Some(g) = SHARED.with(|s| s.borrow().clone()).and_then(|s| s.recall()) {
            grab(g);
        }
        TAP.with(|p| {
            if let Some(p) = &*p.borrow() {
                CGEvent::tap_enable(p, true);
            }
        });
        return event.as_ptr();
    }
    // SAFETY: OS 가 콜백 동안 살려 두는 이벤트.
    let e = Some(unsafe { event.as_ref() });
    let field = |f| CGEvent::integer_value_field(e, f);
    // 다른 프로그램(우리 에이전트 포함)이 만든 입력은 그대로 보낸다.
    if field(CGEventField::EventSourceUnixProcessID) != 0 {
        return event.as_ptr();
    }
    let swallow = match t {
        CGEventType::MouseMoved
        | CGEventType::LeftMouseDragged
        | CGEventType::RightMouseDragged
        | CGEventType::OtherMouseDragged => {
            let p = CGEvent::location(e);
            feed(Raw::Move {
                x: p.x,
                y: p.y,
                dx: field(CGEventField::MouseEventDeltaX) as f64,
                dy: field(CGEventField::MouseEventDeltaY) as f64,
            })
        }
        CGEventType::LeftMouseDown => feed(Raw::Button(MouseButton::Left, true)),
        CGEventType::LeftMouseUp => feed(Raw::Button(MouseButton::Left, false)),
        CGEventType::RightMouseDown => feed(Raw::Button(MouseButton::Right, true)),
        CGEventType::RightMouseUp => feed(Raw::Button(MouseButton::Right, false)),
        CGEventType::OtherMouseDown | CGEventType::OtherMouseUp => {
            if field(CGEventField::MouseEventButtonNumber) == 2 {
                feed(Raw::Button(
                    MouseButton::Middle,
                    t == CGEventType::OtherMouseDown,
                ))
            } else {
                feed(Raw::OtherButton(
                    field(CGEventField::MouseEventButtonNumber) as u8,
                    t == CGEventType::OtherMouseDown,
                ))
            }
        }
        CGEventType::ScrollWheel => feed(Raw::Wheel {
            dx: -field(CGEventField::ScrollWheelEventPointDeltaAxis2) as f32,
            dy: -field(CGEventField::ScrollWheelEventPointDeltaAxis1) as f32,
        }),
        CGEventType::KeyDown | CGEventType::KeyUp | CGEventType::FlagsChanged => {
            let code = field(CGEventField::KeyboardEventKeycode) as u16;
            match hid(code) {
                // 맥은 Caps Lock 을 바뀔 때 한 번만 알린다. 한국어 맥에서는 한/영 키라 상대에도 한/영으로 보낸다.
                Some(CAPS_LOCK) => {
                    let hid = LANG1;
                    let down = feed(Raw::Key { hid, down: true });
                    feed(Raw::Key { hid, down: false }) && down
                }
                Some(hid) => {
                    let down = match MOD_BITS.iter().find(|m| m.0 == hid) {
                        Some((_, bit)) => CGEvent::flags(e).0 & bit != 0,
                        None => t == CGEventType::KeyDown,
                    };
                    feed(Raw::Key { hid, down })
                }
                None => false,
            }
        }
        _ => false,
    };
    if swallow {
        std::ptr::null_mut()
    } else {
        event.as_ptr()
    }
}

/// 맥 가상 키 코드 → USB HID 번호. 넣을 때 쓰는 표(inject::key)를 거꾸로 찾는다.
fn hid(code: u16) -> Option<u16> {
    (0x04..=0x65)
        .chain(0xE0..=0xE7)
        .find(|&h| key(h) == Some(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_back_to_hid() {
        for h in (0x04..=0x65).chain(0xE0..=0xE7).filter(|h| *h != 0x32) {
            if let Some(c) = key(h) {
                assert_eq!(hid(c), Some(h), "HID {h:#x}");
            }
        }
    }
}
