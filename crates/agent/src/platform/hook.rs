//! 이 PC 의 마우스·키보드 가로채기(FR-026) — 저수준 훅(WH_MOUSE_LL·WH_KEYBOARD_LL). 이어진 동안에만 건다.
//! 훅은 실행 파일이 죽으면 Windows 가 거두고, 멈추면(LowLevelHooksTimeout) 건너뛴다 — 입력이 영영 갇히지 않는다.
use super::inject::{key, Key};
use crate::kvm::core::{Grab, Raw, Rect};
use crate::kvm::Shared;
use proto::MouseButton;
use std::cell::RefCell;
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_HANGUL, VK_HANJA, VK_PAUSE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    /// 훅은 건 실에서 불린다.
    static SHARED: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
}

pub struct Hook {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Hook {
    pub fn start(shared: Arc<Shared>) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let join = std::thread::spawn(move || {
            physical_pixels();
            SHARED.with(|s| *s.borrow_mut() = Some(shared));
            // SAFETY: 콜백은 이 실의 메시지 고리에서만 불리고, 실이 끝나기 전에 푼다.
            unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                let m = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0);
                let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0);
                let ok = !m.is_null() && !k.is_null();
                let _ = tx.send(if ok {
                    Ok(GetCurrentThreadId())
                } else {
                    Err(std::io::Error::last_os_error())
                });
                let mut msg: MSG = std::mem::zeroed();
                while ok && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
                for h in [m, k] {
                    if !h.is_null() {
                        UnhookWindowsHookEx(h);
                    }
                }
            }
        });
        let thread = rx
            .recv()
            .map_err(|_| std::io::Error::other("훅 실이 끝남"))??;
        Ok(Self {
            thread,
            join: Some(join),
        })
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: 메시지 고리가 도는 실 번호(훅을 건 뒤에 받았다).
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// 좌표를 훅이 주는 것과 같은 실제 화소로 — 배율이 다른 모니터에서 어긋나지 않게.
fn physical_pixels() {
    // SAFETY: 이 실의 설정만 바꾼다.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn screen() -> (Rect, (f64, f64)) {
    physical_pixels();
    // SAFETY: 읽기 전용 호출.
    let m = |i| unsafe { GetSystemMetrics(i) } as f64;
    let (left, top) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN));
    let r = Rect {
        left,
        top,
        right: left + m(SM_CXVIRTUALSCREEN),
        bottom: top + m(SM_CYVIRTUALSCREEN),
    };
    (r, (m(SM_CXSCREEN).max(1.0), m(SM_CYSCREEN).max(1.0)))
}

/// 넘어가 있는 동안 커서는 끝에 멈춰 있다(훅이 움직임을 삼킨다) — 돌아올 때만 옮긴다.
pub fn grab(g: Grab) {
    if let Grab::Home(x, y) = g {
        physical_pixels();
        // SAFETY: 값만 넘긴다.
        unsafe { SetCursorPos(x as i32, y as i32) };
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
    }
    swallow
}

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: HC_ACTION 이면 l 은 이 구조체를 가리킨다.
        let m = unsafe { &*(l as *const MSLLHOOKSTRUCT) };
        // 다른 프로그램(우리 에이전트 포함)이 만든 입력은 그대로 보낸다 — 서로 되돌려 보내지 않게.
        if m.flags & (LLMHF_INJECTED | LLMHF_LOWER_IL_INJECTED) == 0 {
            let notch = (m.mouseData >> 16) as i16 as f32 / 1.2; // inject::wheel 의 거꾸로
            let raw = match w as u32 {
                WM_MOUSEMOVE => {
                    let mut p = POINT { x: 0, y: 0 };
                    // SAFETY: 지역 변수에 쓴다. 훅 안에서는 이번 움직임 전의 자리다.
                    unsafe { GetCursorPos(&mut p) };
                    Raw::Move {
                        x: p.x as f64,
                        y: p.y as f64,
                        dx: (m.pt.x - p.x) as f64,
                        dy: (m.pt.y - p.y) as f64,
                    }
                }
                WM_LBUTTONDOWN => Raw::Button(MouseButton::Left, true),
                WM_LBUTTONUP => Raw::Button(MouseButton::Left, false),
                WM_RBUTTONDOWN => Raw::Button(MouseButton::Right, true),
                WM_RBUTTONUP => Raw::Button(MouseButton::Right, false),
                WM_MBUTTONDOWN => Raw::Button(MouseButton::Middle, true),
                WM_MBUTTONUP => Raw::Button(MouseButton::Middle, false),
                WM_MOUSEWHEEL => Raw::Wheel {
                    dx: 0.0,
                    dy: -notch,
                },
                WM_MOUSEHWHEEL => Raw::Wheel { dx: notch, dy: 0.0 },
                WM_XBUTTONDOWN | WM_XBUTTONUP => {
                    Raw::OtherButton((m.mouseData >> 16) as u8, w as u32 == WM_XBUTTONDOWN)
                }
                // SAFETY: 받은 인자를 그대로 넘긴다.
                _ => return unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) },
            };
            if feed(raw) {
                return 1;
            }
        }
    }
    // SAFETY: 받은 인자를 그대로 넘긴다.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: HC_ACTION 이면 l 은 이 구조체를 가리킨다.
        let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if k.flags & (LLKHF_INJECTED | LLKHF_LOWER_IL_INJECTED) == 0 {
            let ext = k.flags & LLKHF_EXTENDED != 0;
            // Shift+숫자패드에 Windows 가 끼워 넣는 가짜 Shift — 넘어가 있을 때 새면 눌린 채 남는다.
            if matches!(k.scanCode, 0x22A | 0x236)
                && SHARED.with(|s| s.borrow().as_ref().is_some_and(|s| s.away()))
            {
                return 1;
            }
            // 모르는 키(소리·밝기)는 이 PC 에 둔다.
            if let Some(hid) = hid(k.vkCode as u16, k.scanCode as u16, ext) {
                let down = matches!(w as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                if feed(Raw::Key { hid, down }) {
                    return 1;
                }
            }
        }
    }
    // SAFETY: 받은 인자를 그대로 넘긴다.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

/// 훅이 준 키 → USB HID 번호. 넣을 때 쓰는 표(inject::key)를 거꾸로 찾는다.
fn hid(vk: u16, scan: u16, ext: bool) -> Option<u16> {
    match vk {
        // 한/영은 오른쪽 Alt 자리의 스캔 코드로 온다 — 글쇠 뜻으로 먼저.
        VK_HANGUL => return Some(0x90),
        VK_HANJA => return Some(0x91),
        VK_PAUSE => return Some(0x48),
        _ => {}
    }
    (0x04..=0x65)
        .chain(0xE0..=0xE7)
        .find(|&h| key(h) == Some(Key::Scan(scan, ext)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_back_to_hid() {
        for h in (0x04..=0x65).chain(0xE0..=0xE7).filter(|h| *h != 0x32) {
            if let Some(Key::Scan(c, e)) = key(h) {
                assert_eq!(hid(0, c, e), Some(h), "HID {h:#x}");
            }
        }
        assert_eq!(hid(VK_HANGUL, 0x38, true), Some(0x90));
        assert_eq!(hid(0xA5, 0x38, true), Some(0xE6), "오른쪽 Alt");
        assert_eq!(hid(0xAF, 0x30, true), None, "소리 키");
    }

    #[test]
    fn screen_is_real() {
        let (r, (w, h)) = screen();
        assert!(
            r.right - r.left >= w && r.bottom - r.top >= h,
            "{r:?} {w}x{h}"
        );
    }
}
