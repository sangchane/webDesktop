//! macOS OS 호출 — 키 파일·자동 시작(LaunchAgent)·권한 요청 (SPEC 03). 캡처·입력은 하위 모듈.
pub mod capture;
pub mod hook;
pub mod inject;
pub mod panel;

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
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
    pub fn orphaned() -> bool {
        false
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

fn plist(label: &str, exe: &Path, arg: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{label}</string>
  <key>ProgramArguments</key><array><string>{}</string><string>{arg}</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
        xml_escape(&exe.to_string_lossy())
    )
}

/// 시스템 설정의 로그인 항목에 보이는 이름. 맥은 서명된 실행 파일이면 서명한 개발자 이름으로 묶고,
/// 서명이 없는 스크립트면 그 파일 이름을 보인다 — 그래서 이 이름의 스크립트를 거쳐 켠다(DL-35).
const LOGIN_ITEM: &str = "webDesktop";

/// `exec` 라 프로세스는 실행 파일 하나로 남고, 화면 기록·손쉬운 사용 권한도 그 실행 파일 것을 쓴다(2027-01-02 확인).
fn login_script(exe: &Path) -> String {
    let exe = exe.to_string_lossy().replace('\'', r"'\''");
    format!("#!/bin/bash\nexec '{exe}' \"$@\"\n")
}

fn write_login_script(dir: &Path, exe: &Path) -> std::io::Result<PathBuf> {
    let path = dir.join(LOGIN_ITEM);
    let text = login_script(exe);
    if std::fs::read_to_string(&path).is_ok_and(|old| old == text) {
        return Ok(path);
    }
    // 쓰다 끊겨도 다음 로그인 때 반쪽 스크립트가 켜지지 않게 바꿔 끼운다.
    let tmp = dir.join(format!("{LOGIN_ITEM}.tmp"));
    write_private(&tmp, text.as_bytes())?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o700))?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// 로그인 때 저절로 켜지는 자리(LaunchAgent). 값 = 지금 실행 파일을 켜는 스크립트 + `--autostart`.
pub fn set_autostart() -> std::io::Result<()> {
    let home = crate::resident::Home::from_env();
    let script = write_login_script(&home.0, &std::env::current_exe()?)?;
    let plist = plist(AGENT_LABEL, &script, "--autostart");
    let path = launch_agent()?;
    if std::fs::read_to_string(&path).is_ok_and(|old| old == plist) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, plist)
}

extern "C" {
    fn getuid() -> u32;
}

fn launchctl(args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("launchctl")
        .args(args)
        .output()
        .map_err(|e| format!("launchctl: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let why = String::from_utf8_lossy(&out.stderr);
        Err(format!("launchctl {}: {}", args[0], why.trim()))
    }
}

/// `launchctl list` 의 우리 일 — (이름, 돌고 있나). 줄 꼴: 「PID 또는 -」 탭 「끝난 값」 탭 「이름」.
fn jobs(list: &str) -> Vec<(&str, bool)> {
    list.lines()
        .filter_map(|l| {
            let mut c = l.split('\t');
            let (pid, name) = (c.next()?, c.nth(1)?);
            let ours = name.strip_prefix(AGENT_LABEL)?;
            (ours.is_empty() || ours.starts_with('.')).then_some((name, pid != "-"))
        })
        .collect()
}

/// 새 판이 물러나는지 보는 시간 — 권한 확인과 화면 목록 받기보다 넉넉히.
const UPDATE_WATCH: std::time::Duration = std::time::Duration::from_secs(15);

/// `--update` — 이 실행 파일을 옛 판 옆에 launchd 의 다른 이름으로 켠다. 옛 판을 내리지 않는다(bootout 은 열린 화면을 끊는다).
/// 다음 로그인부터는 LaunchAgent 의 원래 이름으로 켜진다(`set_autostart` 가 적어 둔 같은 경로).
/// shortcut: 바꾸는 순간 옛 판의 허브 연결이 마침 끊겨 있었으면 옛 판이 다시 붙어 새 판을 밀어낸다 — 그러면 다시 `--update`.
pub fn update() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // SAFETY: 인자 없는 조회, 실패하지 않는다.
    let domain = format!("gui/{}", unsafe { getuid() });
    for (name, running) in jobs(&launchctl(&["list"])?) {
        // 앞선 바꾸기가 남긴, 이미 끝난 일.
        if !running && name != AGENT_LABEL {
            let _ = launchctl(&["bootout", &format!("{domain}/{name}")]);
        }
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let label = format!("{AGENT_LABEL}.{now}");
    let file = std::env::temp_dir().join(format!("{label}.plist"));
    let mut job = plist(&label, &exe, "--handover");
    // launchd 는 이 셸의 환경을 물려주지 않는다 — 시험 폴더면 새 판도 그 폴더로.
    if let Some(home) = std::env::var_os("WEBDESKTOP_HOME") {
        let home = xml_escape(&home.to_string_lossy());
        job = job.replace(
            "</dict>",
            &format!("  <key>EnvironmentVariables</key><dict><key>WEBDESKTOP_HOME</key><string>{home}</string></dict>\n</dict>"),
        );
    }
    std::fs::write(&file, job).map_err(|e| e.to_string())?;
    let r = launchctl(&["bootstrap", &domain, &file.to_string_lossy()]);
    let _ = std::fs::remove_file(&file);
    r?;
    let until = std::time::Instant::now() + UPDATE_WATCH;
    while std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_secs(1));
        if !jobs(&launchctl(&["list"])?).contains(&(label.as_str(), true)) {
            let _ = launchctl(&["bootout", &format!("{domain}/{label}")]);
            return Err("새 판이 물러났습니다 — 까닭은 logs/fatal.log 의 `--handover` 줄".into());
        }
    }
    Ok(())
}

/// 새 판이 화면을 찍고 입력을 넣을 권한이 있나 — 확인 창을 띄우지 않고 본다.
/// 화면 목록은 받아 보지 않는다: 옛 판이 살아 있는 동안 녹화에 말을 걸면 둘 중 하나가 거절에 묶인다(`capture::stuck`).
/// 서명이 바뀌어 권한이 끊기는 것은 `scripts/update-mac.sh` 가 바꾸기 전에 본다.
pub fn can_take_over() -> Result<(), String> {
    // SAFETY: 인자 없는 조회 — None 이면 창을 띄우지 않는다.
    if !unsafe { AXIsProcessTrustedWithOptions(std::ptr::null()) } {
        return Err("손쉬운 사용 권한이 없습니다".into());
    }
    if !objc2_core_graphics::CGPreflightScreenCaptureAccess() {
        return Err("화면 기록 권한이 없습니다".into());
    }
    Ok(())
}

/// 같은 프로세스 번호로 처음부터 다시 시작한다 — launchd 는 그대로 도는 것으로 안다. 돌아오면 실패.
pub fn restart() -> std::io::Error {
    use std::os::unix::process::CommandExt;
    match std::env::current_exe() {
        Ok(exe) => std::process::Command::new(exe).arg("--autostart").exec(),
        Err(e) => e,
    }
}

/// 화면을 못 여는 까닭 — 뷰어에 보인다(D-09).
pub fn no_picture() -> proto::NoPicture {
    if !objc2_core_graphics::CGPreflightScreenCaptureAccess() {
        proto::NoPicture::NoPermission
    } else if lid_closed() == Some(true) {
        proto::NoPicture::LidClosed
    } else {
        proto::NoPicture::Other
    }
}

/// 덮개가 닫혔나. 덮개가 없는 맥은 이 값이 없어 None.
fn lid_closed() -> Option<bool> {
    use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CFType};
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IORegistryEntryFromPath(port: u32, path: *const std::ffi::c_char) -> u32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: &CFString,
            alloc: *const std::ffi::c_void,
            options: u32,
        ) -> *mut CFType;
        fn IOObjectRelease(object: u32) -> i32;
    }
    let path = c"IOPower:/IOPowerConnection/IOPMrootDomain";
    // SAFETY: 경로와 열쇠는 호출 동안 살아 있다. 받은 값은 Create 규칙이라 CFRetained 가 놓고, 항목은 여기서 놓는다.
    let value = unsafe {
        let root = IORegistryEntryFromPath(0, path.as_ptr());
        if root == 0 {
            return None;
        }
        let key = CFString::from_static_str("AppleClamshellState");
        let v = IORegistryEntryCreateCFProperty(root, &key, std::ptr::null(), 0);
        IOObjectRelease(root);
        std::ptr::NonNull::new(v).map(|v| CFRetained::from_raw(v))
    };
    Some(value?.downcast::<CFBoolean>().ok()?.as_bool())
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

    /// 경로에 빈칸·따옴표가 있어도 그 실행 파일을 인자 그대로 켠다.
    #[test]
    fn login_script_runs_the_exe() {
        let d = std::env::temp_dir().join(format!("wd's login {}", std::process::id()));
        create_private_dir(&d).unwrap();
        let exe = d.join("echo it");
        std::os::unix::fs::symlink("/bin/echo", &exe).unwrap();
        let script = write_login_script(&d, &exe).unwrap();
        assert_eq!(script.file_name().unwrap(), LOGIN_ITEM);
        let out = std::process::Command::new(&script)
            .args(["--autostart", "a b"])
            .output()
            .unwrap();
        assert_eq!(out.stdout, b"--autostart a b\n");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// 이 맥의 실제 값과 견준다.
    #[test]
    fn lid_state_matches_ioreg() {
        let out = std::process::Command::new("/usr/sbin/ioreg")
            .args(["-r", "-k", "AppleClamshellState", "-d1"])
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&out.stdout);
        let want = out
            .lines()
            .find_map(|l| l.split_once("\"AppleClamshellState\" = "))
            .map(|(_, v)| v.trim() == "Yes");
        assert_eq!(lid_closed(), want);
    }

    /// 비슷한 이름의 남의 일은 건드리지 않는다.
    #[test]
    fn jobs_are_only_ours() {
        let list = "PID\tStatus\tLabel\n2076\t0\tcom.webdesktop.agent\n-\t0\tcom.webdesktop.agent.17\n9\t0\tcom.webdesktop.agents\n-\t0\tcom.apple.x\n";
        assert_eq!(
            jobs(list),
            [
                ("com.webdesktop.agent", true),
                ("com.webdesktop.agent.17", false)
            ]
        );
    }

    #[test]
    fn plist_path_is_escaped() {
        assert_eq!(xml_escape("/a&b/<c>"), "/a&amp;b/&lt;c&gt;");
    }
}
