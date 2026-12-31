//! Windows 서비스(SPEC 05) — 세션 0 의 감시자. 활성 콘솔 세션에 SYSTEM 자식(`--session`)을 띄우고 지킨다.
//! 자식이 상주 에이전트 전체(허브·세션·권한 요청)를 맡는다 — 서비스와 자식 사이 통신은 없다.
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tracing::{info, warn};
use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceControl, ServiceControlAccept,
    ServiceErrorControl, ServiceExitCode, ServiceFailureActions, ServiceFailureResetPeriod,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType, UserEventCode,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, SecurityImpersonation, SetTokenInformation, TokenPrimary, TokenSessionId,
    TOKEN_ALL_ACCESS,
};
use windows_sys::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows_sys::Win32::System::Threading::{
    CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess, OpenProcessToken,
    TerminateProcess, WaitForSingleObject, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
};

pub const NAME: &str = "WebDesktopAgent";
/// 03 상수 표.
const SERVICE_WATCH_SEC: u64 = 2;
/// 새 판 설치가 멈추기 직전에 보내는 신호(사용자 정의 128~255) — 곧 오는 멈추기는 자식을 살려 둔다(DL-32).
/// 이 신호는 일반 사용자도 보낼 수 있어 그것만으로는 끝내지 않는다. 멈추기는 관리자만 된다.
const HANDOVER: u32 = 130;
/// 신호 뒤 이만큼 안의 멈추기만 바꾸기로 본다.
const HANDOVER_SEC: u64 = 10;
/// 콘솔 세션이 바뀌는 중(WTSGetActiveConsoleSessionId 가 돌려주는 「없음」).
const NO_SESSION: u32 = 0xFFFF_FFFF;
/// 03 상수 표 AGENT_RECONNECT_MAX_SEC — 자식이 곧바로 끝나기를 되풀이하면(판 다름·미등록) 다시 띄우기를 이만큼까지 늦춘다.
const AGENT_RECONNECT_MAX_SEC: u64 = 60;
/// 자식이 이만큼 넘게 돌았으면 정상으로 보고 늦춤을 처음으로.
const CHILD_HEALTHY_SEC: u64 = 30;

define_windows_service!(ffi_main, service_main);

/// `--service` — SCM 이 부른다. 콘솔에서 직접 켜면 Err.
pub fn run() -> windows_service::Result<()> {
    service_dispatcher::start(NAME, ffi_main)
}

fn service_main(_args: Vec<OsString>) {
    if let Err(e) = serve() {
        warn!(event = "service.failed", why = %e);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// 치워 둔 옛 실행 파일 이름의 앞부분.
const OLD_EXE: &str = "webdesktop-agent.old-";

/// 돌고 있는 자식 — (세션 번호, 프로세스 핸들, 띄운 시각).
struct Child(u32, HANDLE, Instant);

impl Child {
    fn exited(&self) -> Option<u32> {
        // SAFETY: 살아 있는 프로세스 핸들.
        unsafe {
            if WaitForSingleObject(self.1, 0) != WAIT_OBJECT_0 {
                return None;
            }
            let mut code = 0;
            GetExitCodeProcess(self.1, &mut code);
            Some(code)
        }
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        // SAFETY: 이 구조가 가진 핸들. 이미 끝났으면 TerminateProcess 는 실패만 한다. 끝날 때까지 기다려 실행 파일을 푼다.
        unsafe {
            TerminateProcess(self.1, 0);
            WaitForSingleObject(self.1, 5000);
            CloseHandle(self.1);
        }
    }
}

/// 이 서비스의 SYSTEM 토큰을 복제해 세션 번호만 바꾸고, 그 세션의 winsta0\default 에 `--session` 자식을 띄운다.
fn spawn(session: u32) -> std::io::Result<Child> {
    let err = std::io::Error::last_os_error;
    let exe = std::env::current_exe()?;
    let mut cmd = wide(&format!("\"{}\" --session", exe.display()));
    let mut desk = wide(r"winsta0\default");
    // SAFETY: 모든 출력은 지역 변수, 핸들은 이 함수에서 닫거나 Child 에 넘긴다.
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut tok) == 0 {
            return Err(err());
        }
        let mut dup: HANDLE = std::ptr::null_mut();
        let ok = DuplicateTokenEx(
            tok,
            TOKEN_ALL_ACCESS,
            std::ptr::null(),
            SecurityImpersonation,
            TokenPrimary,
            &mut dup,
        );
        CloseHandle(tok);
        if ok == 0 {
            return Err(err());
        }
        let r = (|| {
            if SetTokenInformation(dup, TokenSessionId, (&session as *const u32).cast(), 4) == 0 {
                return Err(err());
            }
            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = size_of::<STARTUPINFOW>() as u32;
            si.lpDesktop = desk.as_mut_ptr();
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            if CreateProcessAsUserW(
                dup,
                std::ptr::null(),
                cmd.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                CREATE_NO_WINDOW,
                std::ptr::null(),
                std::ptr::null(),
                &si,
                &mut pi,
            ) == 0
            {
                return Err(err());
            }
            CloseHandle(pi.hThread);
            Ok(Child(session, pi.hProcess, Instant::now()))
        })();
        CloseHandle(dup);
        r
    }
}

fn serve() -> windows_service::Result<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let armed = std::sync::Mutex::new(None::<Instant>);
    let status = service_control_handler::register(NAME, move |c| match c {
        ServiceControl::Stop => {
            let at = *armed.lock().unwrap_or_else(|e| e.into_inner());
            let _ = tx.send(at.is_some_and(|t| t.elapsed() < Duration::from_secs(HANDOVER_SEC)));
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Shutdown => {
            let _ = tx.send(false);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::UserEvent(c) if c.to_raw() == HANDOVER => {
            *armed.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;
    let set = |state, accept| {
        status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: accept,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::ZERO,
            process_id: None,
        })
    };
    set(
        ServiceState::Running,
        ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
    )?;
    info!(event = "service.start");
    let mut child: Option<Child> = None;
    let mut last_err = String::new();
    let mut next_spawn = Instant::now();
    let mut backoff = SERVICE_WATCH_SEC;
    let keep_child = loop {
        // SAFETY: 인자 없는 조회.
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        if let Some(c) = &child {
            if let Some(code) = c.exited() {
                // 곧바로 끝났으면 다시 띄우기를 두 배씩 늦춘다(허브를 두드리지 않게).
                backoff = if c.2.elapsed() >= Duration::from_secs(CHILD_HEALTHY_SEC) {
                    SERVICE_WATCH_SEC
                } else {
                    (backoff * 2).min(AGENT_RECONNECT_MAX_SEC)
                };
                next_spawn = Instant::now() + Duration::from_secs(backoff);
                info!(
                    event = "service.child_exit",
                    session = c.0,
                    code,
                    retry_sec = backoff
                );
                child = None;
            } else if c.0 != session {
                info!(event = "service.session_changed", from = c.0, to = session);
                child = None; // Drop 이 끝낸다
            }
        }
        if child.is_none() && session != NO_SESSION && Instant::now() >= next_spawn {
            match spawn(session) {
                Ok(c) => {
                    info!(event = "service.spawn", session);
                    last_err.clear();
                    child = Some(c);
                }
                Err(e) => {
                    // 같은 오류는 한 번만 — SERVICE_WATCH_SEC 마다 로그가 쌓이지 않게.
                    let e = e.to_string();
                    if e != last_err {
                        warn!(event = "service.spawn_failed", session, why = %e);
                        last_err = e;
                    }
                }
            }
        }
        if let Ok(keep) = rx.recv_timeout(Duration::from_secs(SERVICE_WATCH_SEC)) {
            break keep;
        }
    };
    if keep_child {
        // 새 서비스의 자식이 허브에 붙으면 이 자식은 열린 화면만 붙들다 스스로 끝난다. 핸들은 이 프로세스가 끝나며 닫힌다.
        std::mem::forget(child);
    } else {
        drop(child);
    }
    info!(event = "service.stop", keep_child);
    set(ServiceState::Stopped, ServiceControlAccept::empty())
}

/// 설치한 실행 파일 자리 — 관리자만 쓸 수 있는 Program Files(사용자가 바꿀 수 있는 Downloads 의 파일을 SYSTEM 으로 돌리지 않는다).
/// 환경 변수가 아니라 OS 가 아는 자리로 — 사용자가 환경 변수로 설치 자리를 바꾸지 못하게.
fn install_path() -> Result<PathBuf, String> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath};
    let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: OS 가 할당한 문자열을 읽고 CoTaskMemFree 로 돌려준다.
    let dir = unsafe {
        let r = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut p);
        let out = (r == 0).then(|| {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        });
        CoTaskMemFree(p.cast());
        out.ok_or("Program Files 자리를 모릅니다")?
    };
    Ok(PathBuf::from(dir)
        .join("WebDesktop")
        .join("webdesktop-agent.exe"))
}

/// 자료 폴더(%ProgramData%\WebDesktop)를 SYSTEM·Administrators 만 쓰게 다시 잠근다. 주인도 Administrators 로.
/// 사용자 권한으로 등록할 때 만든 폴더는 그 사용자가 주인이라, 그 사용자 권한의 악성 코드가 config 의 허브 주소를 바꿔
/// SYSTEM 자식을 가짜 허브에 붙일 수 있다(SPEC 05 리뷰). icacls 는 Windows 기본 — 번역에 상관없게 SID 로.
fn lock_home(home: &std::path::Path) -> Result<(), String> {
    let run = |target: &std::path::Path, args: &[&str]| {
        let out = std::process::Command::new("icacls")
            .arg(target)
            .args(args)
            .output()
            .map_err(|x| format!("icacls: {x}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "icacls {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stdout)
            ))
        }
    };
    // 주인을 Administrators 로(폴더·파일 모두).
    run(home, &["/setowner", "*S-1-5-32-544", "/T", "/C", "/Q"])?;
    // 폴더만: 상속 끊고 SYSTEM·Administrators 전체, 앞 사용자·주인(OW) 권한 지움. 파일에 (OI)(CI) 를 주면 icacls 가 실패해 파일 권한이 비었다(2026-11-30).
    run(
        home,
        &[
            "/inheritance:r",
            "/grant:r",
            "*S-1-5-18:(OI)(CI)F",
            "*S-1-5-32-544:(OI)(CI)F",
            "/Q",
        ],
    )?;
    run(home, &["/remove:g", "*S-1-3-4", "/Q"])?;
    // 안쪽 파일·폴더는 따로 준 권한을 버리고 폴더 것을 물려받는다.
    run(&home.join("*"), &["/reset", "/T", "/C", "/Q"])
}

pub fn installed() -> bool {
    ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .and_then(|m| m.open_service(NAME, ServiceAccess::QUERY_STATUS))
        .is_ok()
}

/// 멈추고 멈출 때까지 기다린다(자식이 끝나 실행 파일이 풀린다).
fn stop_and_wait(svc: &windows_service::service::Service) -> windows_service::Result<()> {
    if svc.query_status()?.current_state != ServiceState::Stopped {
        let _ = svc.stop();
    }
    let until = Instant::now() + Duration::from_secs(20);
    while svc.query_status()?.current_state != ServiceState::Stopped && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// 넘긴 뒤에는 서비스가 지켜보지 않는다 — 콘솔이 다른 세션으로 옮겨 갔거나 서비스가 지워졌으면 스스로 끝나야 한다.
pub fn orphaned() -> bool {
    use windows_sys::Win32::Foundation::ERROR_SERVICE_DOES_NOT_EXIST;
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    if std::env::args().nth(1).as_deref() != Some("--session") {
        return false;
    }
    let mut mine = 0;
    // SAFETY: 출력은 지역 변수.
    let (ok, now) = unsafe {
        (
            ProcessIdToSessionId(std::process::id(), &mut mine),
            WTSGetActiveConsoleSessionId(),
        )
    };
    if ok != 0 && now != NO_SESSION && now != mine {
        return true;
    }
    let svc = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .and_then(|m| m.open_service(NAME, ServiceAccess::QUERY_STATUS));
    matches!(svc, Err(windows_service::Error::Winapi(e)) if e.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST as i32))
}

/// 도는 실행 파일은 덮어쓸 수 없지만 이름은 바꿀 수 있다 — 옛 것을 옆으로 치우고 새 것을 그 자리에.
/// 치운 자리를 돌려준다(처음 설치면 None).
fn swap_exe(me: &Path, target: &Path) -> Result<Option<PathBuf>, String> {
    let e = |x: std::io::Error| format!("{} 바꾸기: {x}", target.display());
    let dir = target.parent().ok_or("설치 자리가 틀림")?;
    std::fs::create_dir_all(dir).map_err(e)?;
    // 앞선 바꾸기가 치워 둔 것 — 아직 도는 것은 안 지워지고 다음 설치 때 지운다.
    for f in std::fs::read_dir(dir).map_err(e)?.flatten() {
        if f.file_name().to_string_lossy().starts_with(OLD_EXE) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let aside = dir.join(format!("{OLD_EXE}{}.exe", std::process::id()));
    let had = target.exists();
    if had {
        std::fs::rename(target, &aside).map_err(e)?;
    }
    let aside = had.then_some(aside);
    match std::fs::copy(me, target) {
        Ok(_) => Ok(aside),
        Err(x) => {
            put_back(aside.as_deref(), target);
            Err(e(x))
        }
    }
}

/// 새 판을 못 켰다 — 치워 둔 옛 실행 파일을 제자리로.
fn put_back(aside: Option<&Path>, target: &Path) {
    if let Some(a) = aside {
        let _ = std::fs::remove_file(target);
        let _ = std::fs::rename(a, target);
    }
}

/// `--install`(관리자) — 실행 파일을 Program Files 로 복사하고 서비스를 만들거나 바꿔 시작한다. 이미 있으면 새 판으로 바꾸고, 열린 화면은 끊지 않는다(DL-32).
pub fn install() -> Result<(), String> {
    let e = |what: &'static str| move |x: windows_service::Error| format!("{what}: {x}");
    let mgr = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(e("서비스 관리자 열기(관리자 권한 필요)"))?;
    let access = ServiceAccess::QUERY_STATUS
        | ServiceAccess::START
        | ServiceAccess::STOP
        | ServiceAccess::USER_DEFINED_CONTROL
        | ServiceAccess::CHANGE_CONFIG;
    let old = mgr.open_service(NAME, access).ok();
    let target = install_path()?;
    let me = std::env::current_exe().map_err(|x| x.to_string())?;
    // 파일부터 바꾼다 — 실패하면 옛 판은 멈추지도 않는다.
    let aside = if me != target {
        swap_exe(&me, &target)?
    } else {
        None
    };
    let had_old = old.is_some();
    start_new(&mgr, old, access, &target).inspect_err(|_| {
        // 실패하면 앞 판을 다시 켠다 — 멈춘 채 두면 재부팅 전까지 원격으로 못 연다.
        if had_old {
            put_back(aside.as_deref(), &target);
            if let Ok(s) = mgr.open_service(NAME, access) {
                let _ = s.start(&[] as &[&OsStr]);
            }
        }
    })?;
    // 사용자 권한 자동 시작은 이제 필요 없다(서비스 자식이 같은 기기로 붙는다).
    super::windows::clear_autostart();
    Ok(())
}

/// 옛 서비스를 멈추고(열린 화면은 두고) 새 실행 파일로 켠다.
fn start_new(
    mgr: &ServiceManager,
    old: Option<windows_service::service::Service>,
    access: ServiceAccess,
    target: &Path,
) -> Result<(), String> {
    let e = |what: &'static str| move |x: windows_service::Error| format!("{what}: {x}");
    if let Some(s) = &old {
        // 신호를 모르는 옛 서비스(이 판 전)는 자식도 끝낸다 — 이때 한 번만 열린 화면이 끊긴다.
        if let Ok(c) = UserEventCode::from_raw(HANDOVER) {
            let _ = s.notify(c);
        }
        stop_and_wait(s).map_err(e("앞 서비스 멈추기"))?;
    }
    lock_home(&crate::resident::Home::from_env().0)?;
    let info = ServiceInfo {
        name: NAME.into(),
        display_name: "WebDesktop 에이전트".into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: target.to_owned(),
        launch_arguments: vec!["--service".into()],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    };
    let svc = match old {
        Some(s) => {
            s.change_config(&info).map_err(e("서비스 설정 바꾸기"))?;
            s
        }
        None => mgr
            .create_service(&info, access)
            .map_err(e("서비스 만들기"))?,
    };
    let _ =
        svc.set_description("잠긴 화면에서도 폰으로 이 PC 를 열 수 있게 하는 WebDesktop 에이전트");
    let restart = ServiceAction {
        action_type: ServiceActionType::Restart,
        delay: Duration::from_secs(5),
    };
    let _ = svc.update_failure_actions(ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(86_400)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![restart.clone(), restart.clone(), restart]),
    });
    svc.start(&[] as &[&OsStr]).map_err(e("서비스 시작"))
}

/// `--uninstall`(관리자) — 멈추고 지운다. 설치 파일·설정(ProgramData)은 남긴다.
pub fn uninstall() -> Result<(), String> {
    let mgr = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(|x| format!("서비스 관리자 열기(관리자 권한 필요): {x}"))?;
    let svc = mgr
        .open_service(
            NAME,
            ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
        )
        .map_err(|x| format!("서비스 열기: {x}"))?;
    stop_and_wait(&svc).map_err(|x| format!("멈추기: {x}"))?;
    svc.delete().map_err(|x| format!("지우기: {x}"))
}
