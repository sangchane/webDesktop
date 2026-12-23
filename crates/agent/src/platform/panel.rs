//! 패널 동작(FR-024) Windows — 키 조합·소리·클립보드·앱 실행·잠그기.
//! 서비스 자식은 SYSTEM 이라, 앱은 반드시 로그인한 사용자의 토큰으로 띄운다(SYSTEM 권한 창을 만들지 않는다).
use super::desktop;
use super::inject::{chord, Key};
use proto::{PanelAction, PanelError};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE};
use windows_sys::Win32::Security::{
    GetTokenInformation, IsWellKnownSid, TokenUser, WinLocalSystemSid, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::RemoteDesktop::{ProcessIdToSessionId, WTSQueryUserToken};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::Threading::{
    CreateProcessAsUserW, CreateProcessW, GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
    CREATE_NEW_CONSOLE, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MENU,
    VK_SNAPSHOT, VK_TAB, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};

const CF_UNICODETEXT: u32 = 13;
const VK_D: u16 = b'D' as u16;
const VK_V: u16 = b'V' as u16;
/// 기본 브라우저를 여는 첫 화면 — 주소 없이 「기본 브라우저」만 여는 방법이 Windows 에 없다.
const BROWSER_HOME: &str = "https://www.google.com/";

pub fn run(action: PanelAction, text: Option<&str>) -> Result<Option<String>, PanelError> {
    use PanelAction::*;
    if action == Lock {
        return lock().map(|()| None);
    }
    // 잠금·UAC 화면에서는 아무것도 하지 않는다 — 키가 암호 칸에 들어가거나 잠긴 PC 의 클립보드를 읽지 않게.
    if !desktop::unlocked() {
        return Err(PanelError::Locked);
    }
    match action {
        Start => keys(&[VK_LWIN]),
        Overview => keys(&[VK_LWIN, VK_D]),
        Switch => keys(&[VK_MENU, VK_TAB]),
        Capture => keys(&[VK_LWIN, VK_SNAPSHOT]),
        PrevTrack => keys(&[VK_MEDIA_PREV_TRACK]),
        PlayPause => keys(&[VK_MEDIA_PLAY_PAUSE]),
        NextTrack => keys(&[VK_MEDIA_NEXT_TRACK]),
        VolDown => keys(&[VK_VOLUME_DOWN]),
        Mute => keys(&[VK_VOLUME_MUTE]),
        VolUp => keys(&[VK_VOLUME_UP]),
        Paste => {
            set_clipboard(text.ok_or(PanelError::Failed)?)?;
            keys(&[VK_CONTROL, VK_V])
        }
        // 읽기만 — Ctrl+C 를 보내면 터미널의 Claude Code 가 중단된다.
        Copy => return get_clipboard().map(Some),
        Terminal | Vscode | Browser | Files => launch(action),
        Lock => unreachable!("위에서 처리"),
    }
    .map(|()| None)
}

fn keys(vk: &[u16]) -> Result<(), PanelError> {
    let k: Vec<Key> = vk.iter().map(|&v| Key::Vk(v)).collect();
    chord(&k).then_some(()).ok_or(PanelError::Failed)
}

fn lock() -> Result<(), PanelError> {
    // SAFETY: 인자 없는 호출.
    if unsafe { LockWorkStation() } != 0 {
        return Ok(());
    }
    let why = std::io::Error::last_os_error();
    if !desktop::unlocked() {
        return Ok(());
    }
    tracing::warn!(event = "panel.lock_refused", why = %why);
    let u = User::current()?;
    u.spawn(
        &u.dir("SystemRoot")?.join(r"System32\rundll32.exe"),
        "user32.dll,LockWorkStation",
    )
}

// ---- 클립보드 ----

struct Clipboard;

impl Clipboard {
    /// 다른 프로그램이 쥐고 있으면 잠시 기다린다(20ms 씩 25번).
    fn open() -> Result<Self, PanelError> {
        for _ in 0..25 {
            // SAFETY: 창 없이 연다. 닫기는 Drop.
            if unsafe { OpenClipboard(null_mut()) } != 0 {
                return Ok(Self);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(PanelError::Failed)
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: open 이 연 클립보드.
        unsafe { CloseClipboard() };
    }
}

fn get_clipboard() -> Result<String, PanelError> {
    let _c = Clipboard::open()?;
    // SAFETY: 핸들은 클립보드 것이라 해제하지 않는다. 읽는 길이는 GlobalSize 안.
    unsafe {
        let h = GetClipboardData(CF_UNICODETEXT);
        if h.is_null() {
            return Err(PanelError::Empty);
        }
        let p = GlobalLock(h).cast::<u16>();
        if p.is_null() {
            return Err(PanelError::Failed);
        }
        let all = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
        let n = all.iter().position(|&c| c == 0).unwrap_or(all.len());
        let s = String::from_utf16_lossy(&all[..n]);
        GlobalUnlock(h);
        Ok(s)
    }
}

/// 폰의 LF → Windows CRLF, 널 끝 UTF-16.
fn clip_units(text: &str) -> Vec<u16> {
    text.replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .encode_utf16()
        .filter(|&u| u != 0)
        .chain(Some(0))
        .collect()
}

fn set_clipboard(text: &str) -> Result<(), PanelError> {
    let v = clip_units(text);
    let _c = Clipboard::open()?;
    // SAFETY: 할당한 크기만큼만 쓴다. SetClipboardData 가 되면 OS 가 주인, 안 되면 여기서 푼다.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, v.len() * 2);
        if h.is_null() {
            return Err(PanelError::Failed);
        }
        let p = GlobalLock(h).cast::<u16>();
        if p.is_null() {
            GlobalFree(h);
            return Err(PanelError::Failed);
        }
        p.copy_from_nonoverlapping(v.as_ptr(), v.len());
        GlobalUnlock(h);
        if EmptyClipboard() == 0 || SetClipboardData(CF_UNICODETEXT, h).is_null() {
            GlobalFree(h);
            return Err(PanelError::Failed);
        }
    }
    Ok(())
}

// ---- 앱 실행 ----

/// 앱을 띄울 사용자. SYSTEM 이면 이 세션에 로그인한 사람의 토큰·환경, 아니면 지금 프로세스 그대로.
struct User {
    token: HANDLE,
    env: *mut core::ffi::c_void,
}

impl Drop for User {
    fn drop(&mut self) {
        // SAFETY: current 가 받은 것만 돌려준다.
        unsafe {
            if !self.env.is_null() {
                DestroyEnvironmentBlock(self.env);
            }
            if !self.token.is_null() {
                CloseHandle(self.token);
            }
        }
    }
}

/// 알 수 없으면 true — SYSTEM 창을 띄우는 쪽으로 틀리지 않게.
fn is_system() -> bool {
    // SAFETY: 버퍼는 TOKEN_USER 정렬(u64)이고 크기를 바이트로 넘긴다.
    unsafe {
        let mut tok: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return true;
        }
        let mut buf = [0u64; 32];
        let mut need = 0;
        let ok = GetTokenInformation(
            tok,
            TokenUser,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as u32,
            &mut need,
        );
        CloseHandle(tok);
        ok == 0
            || IsWellKnownSid(
                (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid,
                WinLocalSystemSid,
            ) != 0
    }
}

/// 환경 묶음(「이름=값」 널로 구분, 빈 줄로 끝)에서 값 하나.
fn env_find(vars: impl Iterator<Item = String>, name: &str) -> Option<String> {
    vars.filter_map(|l| {
        let (k, v) = l.split_once('=')?;
        k.eq_ignore_ascii_case(name).then(|| v.to_owned())
    })
    .next()
}

impl User {
    fn current() -> Result<Self, PanelError> {
        let mut u = Self {
            token: null_mut(),
            env: null_mut(),
        };
        if !is_system() {
            return Ok(u);
        }
        // SAFETY: 받은 토큰·환경은 Drop 이 돌려준다.
        unsafe {
            let mut session = 0;
            if ProcessIdToSessionId(GetCurrentProcessId(), &mut session) == 0
                || WTSQueryUserToken(session, &mut u.token) == 0
                || CreateEnvironmentBlock(&mut u.env, u.token, 0) == 0
            {
                tracing::warn!(event = "panel.no_user", why = %std::io::Error::last_os_error());
                return Err(PanelError::Failed);
            }
        }
        Ok(u)
    }

    fn var(&self, name: &str) -> Option<String> {
        if self.env.is_null() {
            return std::env::var(name).ok();
        }
        let mut p = self.env.cast::<u16>().cast_const();
        // SAFETY: OS 가 만든 환경 묶음 — 빈 줄(널 하나)에서 멈춘다.
        let vars = std::iter::from_fn(move || unsafe {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            p = p.add(n + 1);
            (n > 0).then_some(s)
        });
        env_find(vars.fuse(), name)
    }

    fn dir(&self, name: &str) -> Result<PathBuf, PanelError> {
        self.var(name).map(PathBuf::from).ok_or(PanelError::Failed)
    }

    fn spawn(&self, exe: &std::path::Path, args: &str) -> Result<(), PanelError> {
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
        let app = wide(&exe.to_string_lossy());
        let mut cmd = wide(format!("\"{}\" {args}", exe.display()).trim_end());
        let mut desk = wide(r"winsta0\default");
        let home = self.var("USERPROFILE").map(|h| wide(&h));
        let cwd = home.as_ref().map_or(null(), |h| h.as_ptr());
        // 새 콘솔 — 창 없는 에이전트의 콘솔을 물려받으면 PowerShell 창이 안 보인다.
        let flags = CREATE_NEW_CONSOLE | CREATE_UNICODE_ENVIRONMENT;
        // SAFETY: 문자열은 모두 널 끝이고 호출 동안 살아 있다. 받은 핸들은 바로 닫는다.
        unsafe {
            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = size_of::<STARTUPINFOW>() as u32;
            si.lpDesktop = desk.as_mut_ptr();
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let (app, cmd) = (app.as_ptr(), cmd.as_mut_ptr());
            let ok = if self.token.is_null() {
                CreateProcessW(
                    app,
                    cmd,
                    null(),
                    null(),
                    0,
                    flags,
                    null(),
                    cwd,
                    &si,
                    &mut pi,
                )
            } else {
                CreateProcessAsUserW(
                    self.token,
                    app,
                    cmd,
                    null(),
                    null(),
                    0,
                    flags,
                    self.env,
                    cwd,
                    &si,
                    &mut pi,
                )
            };
            if ok == 0 {
                tracing::warn!(event = "panel.launch_failed", exe = %exe.display(), why = %std::io::Error::last_os_error());
                return Err(PanelError::Failed);
            }
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
        Ok(())
    }
}

fn launch(action: PanelAction) -> Result<(), PanelError> {
    let u = User::current()?;
    let under = |var: &str, path: &str| u.dir(var).map(|d| d.join(path));
    // 앞에서부터 있는 것을 띄우고, 못 띄우면 다음 것.
    let (candidates, args) = match action {
        PanelAction::Terminal => (
            vec![
                under("LOCALAPPDATA", r"Microsoft\WindowsApps\wt.exe"),
                under(
                    "SystemRoot",
                    r"System32\WindowsPowerShell\v1.0\powershell.exe",
                ),
            ],
            "",
        ),
        PanelAction::Vscode => (
            vec![
                under("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"),
                under("ProgramFiles", r"Microsoft VS Code\Code.exe"),
            ],
            "",
        ),
        PanelAction::Browser => (vec![under("SystemRoot", "explorer.exe")], BROWSER_HOME),
        PanelAction::Files => (vec![under("SystemRoot", "explorer.exe")], ""),
        _ => return Err(PanelError::Failed),
    };
    let mut r = Err(PanelError::NotInstalled);
    // wt.exe 는 앱 별칭이라 exists() 가 거짓 — 링크를 따라가지 않고 본다.
    for exe in candidates
        .into_iter()
        .flatten()
        .filter(|p| p.symlink_metadata().is_ok())
    {
        r = u.spawn(&exe, args);
        if r.is_ok() {
            break;
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_units_use_crlf_and_one_nul() {
        let s: Vec<u16> = "가\r\nb\r\n\0".encode_utf16().collect();
        assert_eq!(clip_units("가\nb\r\n"), s);
        assert_eq!(clip_units("a\0b"), [97, 98, 0]);
    }

    #[test]
    fn env_lookup_ignores_case() {
        let v = || {
            ["=C:=C:\\x", "LocalAppData=C:\\U\\a=b"]
                .map(String::from)
                .into_iter()
        };
        assert_eq!(env_find(v(), "LOCALAPPDATA").as_deref(), Some("C:\\U\\a=b"));
        assert_eq!(env_find(v(), "NOPE"), None);
    }

    #[test]
    fn test_runner_is_not_system_and_finds_explorer() {
        assert!(!is_system());
        let u = User::current().unwrap();
        assert!(u.dir("SystemRoot").unwrap().join("explorer.exe").exists());
    }
}
