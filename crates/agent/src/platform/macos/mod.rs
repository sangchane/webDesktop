//! macOS OS 호출 — 키 파일·자동 시작(LaunchAgent)·권한 요청 (SPEC 03). 캡처·입력은 하위 모듈.
pub mod capture;
pub mod inject;

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// 잠긴 화면·UAC 바탕 화면이 없다 — 늘 지금 화면(Windows `desktop::follow_input` 과 같은 이름).
pub mod desktop {
    pub fn follow_input() -> std::io::Result<Option<String>> {
        Ok(None)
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
