//! 실을 지금 입력 바탕 화면(Default ↔ Winlogon)으로 옮긴다 — 잠금 화면·로그인 화면·UAC 창을 찍고 누르려면(SPEC 05).
//! SYSTEM 으로 돌 때만 Winlogon 을 열 수 있다. 사용자 권한이면 Err 이고 지금처럼 Default 에 머문다.
use std::cell::Cell;
use windows_sys::Win32::Foundation::GENERIC_ALL;
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetThreadDesktop, GetUserObjectInformationW, OpenInputDesktop, SetThreadDesktop,
    HDESK, UOI_NAME,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

thread_local! {
    /// 이 실이 연 바탕 화면 — 다음에 옮길 때 닫는다.
    static OPENED: Cell<HDESK> = const { Cell::new(std::ptr::null_mut()) };
}

fn name(h: HDESK) -> String {
    let mut buf = [0u16; 64];
    let mut need = 0;
    // SAFETY: buf 크기를 바이트로 넘기고, OS 가 널 끝 이름을 쓴다.
    let ok = unsafe {
        GetUserObjectInformationW(
            h,
            UOI_NAME,
            buf.as_mut_ptr().cast(),
            (buf.len() * 2) as u32,
            &mut need,
        )
    };
    if ok == 0 {
        return String::new();
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// 지금 입력이 가는 곳이 사용자 바탕 화면인가 — 잠금·로그인·UAC 화면이면 false. 실을 옮기지 않는다(패널 FR-024).
pub fn unlocked() -> bool {
    // SAFETY: 여기서 열고 여기서 닫는다.
    unsafe {
        let h = OpenInputDesktop(0, 0, GENERIC_ALL);
        if h.is_null() {
            return false;
        }
        let ok = name(h).eq_ignore_ascii_case("Default");
        CloseDesktop(h);
        ok
    }
}

/// 입력 바탕 화면이 이 실의 것과 다르면 옮긴다. 옮겼으면 새 이름(캡처는 복제를 다시 만들어야 한다).
pub fn follow_input() -> std::io::Result<Option<String>> {
    // SAFETY: 돌려받은 핸들은 아래에서 닫거나 OPENED 에 맡긴다.
    let h = unsafe { OpenInputDesktop(0, 0, GENERIC_ALL) };
    if h.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: 이 실의 바탕 화면 — 닫지 않는 핸들.
    let cur = unsafe { GetThreadDesktop(GetCurrentThreadId()) };
    let want = name(h);
    if want == name(cur) {
        // SAFETY: 위에서 연 핸들.
        unsafe { CloseDesktop(h) };
        return Ok(None);
    }
    // SAFETY: 창·훅이 없는 세션 실에서만 부른다(있으면 OS 가 거절하고 Err).
    if unsafe { SetThreadDesktop(h) } == 0 {
        let e = std::io::Error::last_os_error();
        // SAFETY: 위에서 연 핸들.
        unsafe { CloseDesktop(h) };
        return Err(e);
    }
    let old = OPENED.with(|o| o.replace(h));
    if !old.is_null() {
        // SAFETY: 앞에서 이 실이 연 핸들 — 이제 쓰지 않는다.
        unsafe { CloseDesktop(old) };
    }
    Ok(Some(want))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 시험 실은 이미 입력 바탕 화면(Default)에 있다 — 옮기지 않는다. 사용자 권한·잠긴 화면이면 Err 도 맞다.
    #[test]
    fn same_desktop_is_not_switched() {
        match std::thread::spawn(follow_input).join().unwrap() {
            Ok(r) => assert_eq!(r, None),
            Err(e) => eprintln!("입력 바탕 화면을 못 엶(잠김·권한): {e}"),
        }
    }
}
