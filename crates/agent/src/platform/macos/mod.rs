//! macOS OS 호출 — 키 파일·자동 시작(LaunchAgent)·권한 요청 (SPEC 03). 캡처·입력은 하위 모듈.
pub mod capture;
pub mod hook;
pub mod inject;
pub mod panel;

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Windows `desktop::follow_input` 자리 — 맥은 바탕 화면을 옮길 일은 없고, 세션 동안 화면을 깨워 둔다.
/// 화면이 꺼지면 켜진 모니터가 0개라 캡처가 안 열리고, 잠금 화면은 화면 유지 요청을 무시하고 곧 끈다(2026-12-01 실측).
pub mod desktop {
    use objc2_core_foundation::CFString;
    use objc2_core_graphics::{CGDisplayIsAsleep, CGMainDisplayID};
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    pub fn unlocked() -> bool {
        !super::panel::locked()
    }

    /// 사용자 활동을 이 간격마다 알린다 — 잠금 화면이 화면을 끄는 시간보다 짧게.
    const WAKE_EVERY: Duration = Duration::from_secs(5);

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPMAssertionDeclareUserActivity(name: &CFString, kind: u32, id: *mut u32) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    /// 세션 실이 끝나면(실 지역 값 해제) 활동 알림을 거둔다 — 맥이 평소대로 잠잔다.
    struct Activity(Cell<u32>, Cell<Option<Instant>>);
    impl Drop for Activity {
        fn drop(&mut self) {
            if self.0.get() != 0 {
                // SAFETY: 이 실이 받은 알림 번호.
                unsafe { IOPMAssertionRelease(self.0.get()) };
            }
        }
    }
    thread_local! {
        static ACTIVITY: Activity = const { Activity(Cell::new(0), Cell::new(None)) };
    }

    /// 화면이 꺼져 있었으면 깨우고 Some — helper 가 캡처를 바로 다시 연다.
    pub fn follow_input() -> std::io::Result<Option<String>> {
        ACTIVITY.with(|a| {
            let now = Instant::now();
            if a.1.get().is_some_and(|t| now - t < WAKE_EVERY) {
                return Ok(None);
            }
            a.1.set(Some(now));
            let asleep = CGDisplayIsAsleep(CGMainDisplayID());
            let mut id = a.0.get();
            let name = CFString::from_static_str("WebDesktop remote session");
            // SAFETY: name 은 호출 동안 살아 있고 id 는 지역 변수. kIOPMUserActiveLocal = 0.
            let r = unsafe { IOPMAssertionDeclareUserActivity(&name, 0, &mut id) };
            if r != 0 {
                return Err(std::io::Error::other(format!(
                    "사용자 활동 알림 실패 {r:#x}"
                )));
            }
            a.0.set(id);
            Ok(asleep.then(|| "display-wake".to_owned()))
        })
    }
}

/// 맥은 아직 서비스(LaunchDaemon, 로그인 창 접속 FR-014)가 없다 — 로그인한 동안만 붙는다.
pub mod service {
    pub fn installed() -> bool {
        false
    }
    pub fn install() -> Result<(), String> {
        Err("macOS 는 서비스 설치를 아직 지원하지 않습니다".into())
    }
    pub fn uninstall() -> Result<(), String> {
        install()
    }
    pub fn run() -> Result<(), String> {
        install()
    }
}

/// shortcut: 키를 따로 잠그지 않고 0600 파일(주인만 읽기)에 둔다 — 로그인 창 접속(root 데몬)을 넣을 때 키체인으로.
pub fn protect(plain: &[u8]) -> std::io::Result<Vec<u8>> {
    Ok(plain.to_vec())
}

pub fn unprotect(sealed: &[u8]) -> std::io::Result<Vec<u8>> {
    Ok(sealed.to_vec())
}

/// 자료 폴더를 주인만(0700) 쓰게 만든다. 이미 있으면 그대로 둔다.
pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    std::fs::DirBuilder::new().mode(0o700).create(path)
}

/// 앞 파일을 지우고 0600 으로 새로 만든다 — 남이 미리 만든 느슨한 파일을 이어 쓰지 않는다.
pub fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(data)?;
    f.sync_all()
}

const AGENT_LABEL: &str = "com.webdesktop.agent";

fn launch_agent() -> std::io::Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or(std::io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(home).join(format!("Library/LaunchAgents/{AGENT_LABEL}.plist")))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// 로그인 때 저절로 켜지는 자리(LaunchAgent). 값 = 지금 실행 파일 + `--autostart`.
pub fn set_autostart() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{AGENT_LABEL}</string>
  <key>ProgramArguments</key><array><string>{}</string><string>--autostart</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
        xml_escape(&exe.to_string_lossy())
    );
    let path = launch_agent()?;
    if std::fs::read_to_string(&path).is_ok_and(|old| old == plist) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, plist)
}

/// 맥은 관리자 설치(UAC)가 없다.
pub fn elevate_install() -> bool {
    false
}

/// launchd 가 창 없이 켠다 — 다시 띄울 일이 없다.
pub fn respawn_hidden() -> bool {
    false
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> bool;
}

/// 화면 기록·손쉬운 사용(입력 보내기) 권한이 없으면 OS 가 확인 창을 띄우게 한다(목표 1 MAC_OS_PROMPTS).
/// 권한은 이 실행 파일(터미널에서 켜면 터미널 앱)에 붙는다. 이미 있으면 창은 안 뜬다.
pub fn request_permissions() {
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
    use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
    let screen = CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess();
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let opts = CFDictionary::from_slices(&[&*key], &[CFBoolean::new(true)]);
    // SAFETY: opts 는 이 호출 동안 살아 있는 CFDictionary.
    let input =
        unsafe { AXIsProcessTrustedWithOptions((&*opts as *const CFDictionary<_, _>).cast()) };
    tracing::info!(event = "macos.permissions", screen, input);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn private_dir_and_file_modes() {
        let d = std::env::temp_dir().join(format!("wd-dir-{}", std::process::id()));
        create_private_dir(&d).unwrap();
        create_private_dir(&d).unwrap();
        write_private(&d.join("k"), b"one").unwrap();
        write_private(&d.join("k"), b"two").unwrap();
        assert_eq!(std::fs::read(d.join("k")).unwrap(), b"two");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&d), 0o700);
        assert_eq!(mode(&d.join("k")), 0o600);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn protect_round_trip() {
        assert_eq!(unprotect(&protect(b"seed").unwrap()).unwrap(), b"seed");
    }

    #[test]
    fn plist_path_is_escaped() {
        assert_eq!(xml_escape("/a&b/<c>"), "/a&amp;b/&lt;c&gt;");
    }
}
