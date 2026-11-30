//! Windows 서비스(SPEC 05) — 세션 0 의 감시자. 활성 콘솔 세션에 SYSTEM 자식(`--session`)을 띄우고 지킨다.
//! 자식이 상주 에이전트 전체(허브·세션·권한 요청)를 맡는다 — 서비스와 자식 사이 통신은 없다.
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tracing::{info, warn};
use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceControl, ServiceControlAccept,
    ServiceErrorControl, ServiceExitCode, ServiceFailureActions, ServiceFailureResetPeriod,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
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
    let status = service_control_handler::register(NAME, move |c| match c {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = tx.send(());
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
    loop {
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
        if rx
            .recv_timeout(Duration::from_secs(SERVICE_WATCH_SEC))
            .is_ok()
        {
            break;
        }
    }
    drop(child);
    info!(event = "service.stop");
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

/// `--install`(관리자) — 실행 파일을 Program Files 로 복사하고 서비스를 만들거나 바꿔 시작한다. 이미 있으면 새 판으로 바꾼다.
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
        | ServiceAccess::CHANGE_CONFIG;
    let old = mgr.open_service(NAME, access).ok();
    if let Some(s) = &old {
        stop_and_wait(s).map_err(e("앞 서비스 멈추기"))?;
    }
    // 실패하면 앞 판을 다시 켠다 — 멈춘 채 두면 재부팅 전까지 원격으로 못 연다.
    let restore = |why: String| {
        if let Some(s) = &old {
            let _ = s.start(&[] as &[&OsStr]);
        }
        why
    };
    let target = install_path().map_err(restore)?;
    let me = std::env::current_exe().map_err(|x| restore(x.to_string()))?;
    if me != target {
        if let Some(d) = target.parent() {
            std::fs::create_dir_all(d)
                .map_err(|x| restore(format!("{} 만들기: {x}", d.display())))?;
        }
        // 멈춘 서비스 프로세스가 아직 파일을 쥐고 있을 수 있다 — 0.5초씩 10번.
        let mut tries = 0;
        while let Err(x) = std::fs::copy(&me, &target) {
            tries += 1;
            if tries >= 10 {
                return Err(restore(format!("{} 복사: {x}", target.display())));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    lock_home(&crate::resident::Home::from_env().0).map_err(restore)?;
    let info = ServiceInfo {
        name: NAME.into(),
        display_name: "WebDesktop 에이전트".into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: target,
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
    svc.start(&[] as &[&OsStr]).map_err(e("서비스 시작"))?;
    // 사용자 권한 자동 시작은 이제 필요 없다(서비스 자식이 같은 기기로 붙는다).
    super::windows::clear_autostart();
    Ok(())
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
