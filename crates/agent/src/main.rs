//! WebDesktop 에이전트(Windows·macOS). 맥은 로그인한 동안 상주하고 LaunchAgent 로 로그인 때 켜진다(SPEC 03).
//! Windows: 두 번 눌러 켜면 등록 뒤 서비스로 설치(SPEC 05) — 서비스(`--service`)가 콘솔 세션에 자식(`--session`)을 띄운다.
//! 등록 코드를 한 번 입력하면 그 뒤로는 저장한 키로 허브에 붙어 있다.
mod ask;
mod helper;
mod kvm;
mod panel;
mod platform;
mod resident;

use resident::{Home, Stop};
use std::process::ExitCode;

/// 콘솔에 알리고 로그·`logs\fatal.log` 에도 남긴다 — 서비스 자식은 콘솔이 없어 끝나는 이유가 사라졌다(SPEC 05).
fn say_err_str(msg: String) {
    eprintln!("{msg}");
    tracing::error!(event = "agent.exit", why = %msg);
    let line = format!(
        "{:?} {:?} {msg}
",
        std::time::SystemTime::now(),
        std::env::args().nth(1)
    );
    let _ = std::fs::create_dir_all(Home::from_env().logs()).and_then(|_| {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(Home::from_env().logs().join("fatal.log"))
            .and_then(|mut f| f.write_all(line.as_bytes()))
    });
}

macro_rules! say_err {
    ($($t:tt)*) => { say_err_str(format!($($t)*)) };
}

/// 03 상수 표 — 로그 하루 1파일, 이만큼 보관.
const AGENT_LOG_FILES: usize = 7;

fn init_log(home: &Home, prefix: &str) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    // 폴더가 없으면 회전 도구가 옛 파일 정리에서 오류 줄을 콘솔에 찍는다.
    let _ = std::fs::create_dir_all(home.logs());
    let file = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix(prefix)
        .filename_suffix("log")
        .max_log_files(AGENT_LOG_FILES)
        .build(home.logs())
        .map_err(|e| say_err!("로그 파일을 열지 못했습니다: {e}"))
        .ok()?;
    let (w, guard) = tracing_appender::non_blocking(file);
    tracing_subscriber::fmt().json().with_writer(w).init();
    Some(guard)
}

fn main() -> ExitCode {
    // FR-023 — Claude Code 권한 요청 훅을 이 사용자 설정에 넣고 끝난다.
    if std::env::args().nth(1).as_deref() == Some("--claude-hook") {
        return match ask::install_hook() {
            Ok(m) => {
                println!("Claude Code 권한 요청 훅 — {m}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                say_err!("훅을 넣지 못했습니다: {e}");
                ExitCode::FAILURE
            }
        };
    }
    // DL-32 — 열린 화면을 끊지 않고 이 실행 파일로 바꾼다. Windows 는 `--install` 이 같은 일을 한다.
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() == Some("--update") {
        return match platform::update() {
            Ok(()) => {
                println!("새 판이 켜졌습니다. 옛 판은 열린 화면이 끝나면 스스로 끝납니다.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                say_err!("바꾸지 않았습니다. 옛 판이 그대로 일합니다: {e}");
                ExitCode::FAILURE
            }
        };
    }
    // 로그인 때 시작 프로그램이 콘솔로 켠 것 — 창 없는 자신에게 넘기고 끝난다.
    if std::env::args().nth(1).as_deref() == Some("--autostart") && platform::respawn_hidden() {
        return ExitCode::SUCCESS;
    }
    // SPEC 05 — 관리자 창에서 서비스 설치·제거. 결과를 읽을 수 있게 잠시 둔다.
    for (flag, f, done) in [
        (
            "--install",
            platform::service::install as fn() -> Result<(), String>,
            "서비스로 설치했습니다.",
        ),
        (
            "--uninstall",
            platform::service::uninstall,
            "서비스를 지웠습니다.",
        ),
    ] {
        if std::env::args().nth(1).as_deref() == Some(flag) {
            let r = f();
            match &r {
                Ok(()) => println!("{done}"),
                Err(e) => say_err!("실패했습니다: {e}"),
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
            return if r.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    }
    // WebRTC DTLS·SRTP 는 OS 것(Windows CNG wincrypto·맥 apple-crypto) — OpenSSL·aws-lc 빌드 없음.
    str0m::crypto::from_feature_flags().install_process_default();
    let home = Home::from_env();
    // 부모(ProgramData)는 그대로, 우리 폴더는 보호 ACL 로 — 다른 로컬 사용자가 파일을 끼워 넣지 못하게.
    if let Err(e) = home
        .0
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| platform::create_private_dir(&home.0))
    {
        say_err!("{} 폴더를 만들지 못했습니다: {e}", home.0.display());
        return ExitCode::FAILURE;
    }
    let arg = std::env::args().nth(1);
    // SPEC 05 — 서비스(세션 0 감시자)는 로그 파일을 따로 쓴다.
    if arg.as_deref() == Some("--service") {
        let _guard = init_log(&home, "service");
        return match platform::service::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                say_err!("서비스로만 켜집니다(SCM): {e}");
                ExitCode::FAILURE
            }
        };
    }
    let _guard = init_log(&home, "agent");
    // 넘겨받을 새 판 — 화면을 못 찍거나 입력을 못 넣으면 허브에 붙기 전에 물러난다(붙으면 옛 판이 자리를 내준다).
    #[cfg(target_os = "macos")]
    if arg.as_deref() == Some("--handover") {
        if let Err(e) = platform::can_take_over() {
            say_err!("새 판이 물러납니다: {e}");
            return ExitCode::FAILURE;
        }
    }
    // 화면 기록·손쉬운 사용 권한이 없으면 OS 확인 창을 띄운다(SPEC 03).
    #[cfg(target_os = "macos")]
    platform::request_permissions();
    // 서비스가 띄운 자식(SYSTEM, 콘솔 세션) — 등록을 묻지 않고, 사용자 시작 프로그램을 쓰지 않는다.
    let session = arg.as_deref() == Some("--session");
    // 두 번 눌러 켠 것(인자 없음) — 등록 뒤 서비스 설치를 권한다. 시험(WEBDESKTOP_HOME)은 건드리지 않는다.
    // 맥은 서비스 설치가 아직 없다(SPEC 03) — 등록만 하고 그대로 상주한다.
    let interactive =
        cfg!(windows) && arg.is_none() && std::env::var_os("WEBDESKTOP_HOME").is_none();
    // 이미 서비스면 자료 폴더는 관리자만 읽는다 — 설정을 읽지 않고 이 파일로 새 판 설치만.
    if interactive && platform::service::installed() {
        println!("이미 서비스로 설치돼 있습니다. 이 파일로 바꿉니다. 관리자 권한 창에서 「예」를 누르세요.");
        return if platform::elevate_install() {
            println!("바꿨습니다. 이 창을 닫아도 됩니다.");
            ExitCode::SUCCESS
        } else {
            say_err!("바꾸지 않았습니다.");
            ExitCode::FAILURE
        };
    }
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            say_err!("실행 준비 실패: {e}");
            return ExitCode::FAILURE;
        }
    };
    loop {
        let (cfg, key) = match resident::load(&home) {
            Ok(Some(x)) => x,
            Ok(None) if session => {
                say_err!("등록되지 않았습니다 — 웹앱 「기기 추가」로 받은 실행 파일을 두 번 눌러 등록하세요.");
                return ExitCode::FAILURE;
            }
            Ok(None) => {
                match resident::enroll(&home, &resident::hub_url(), &mut std::io::stdin().lock()) {
                    Ok(x) => x,
                    Err(e) => {
                        say_err!("등록하지 못했습니다: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            Err(e) => {
                tracing::error!(event = "config.invalid", why = %e);
                say_err!(
                    "설정이 깨졌습니다({e}). {} 폴더를 지우고 다시 실행해 등록하세요.",
                    home.0.display()
                );
                return ExitCode::FAILURE;
            }
        };
        // 서비스로 설치하면 잠긴 화면·로그인 전에도 붙는다(UAC 1회). 이미 있으면 이 파일로 새 판 설치.
        if interactive {
            println!("잠긴 화면에서도 열 수 있게 서비스로 설치합니다. 관리자 권한 창에서 「예」를 누르세요.");
            if platform::elevate_install() {
                println!("서비스로 설치했습니다. 이 창을 닫아도 됩니다.");
                return ExitCode::SUCCESS;
            }
            println!("서비스로 설치하지 않았습니다. 이 PC 가 잠기면 열 수 없고, 로그인한 동안만 붙습니다.");
        }
        // 서비스가 없으면 로그인 때 저절로 켜진다(사용자 권한). 시험(WEBDESKTOP_HOME)·서비스 자식은 건드리지 않는다.
        if !session
            && std::env::var_os("WEBDESKTOP_HOME").is_none()
            && !platform::service::installed()
        {
            if let Err(e) = platform::set_autostart() {
                tracing::warn!(event = "autostart.failed", why = %e);
            }
        }
        match rt.block_on(resident::run(&cfg, &key)) {
            Stop::Reenroll if session => {
                let _ = resident::forget(&home);
                say_err!("허브가 이 PC 를 모릅니다. 실행 파일을 두 번 눌러 다시 등록하세요.");
                return ExitCode::FAILURE;
            }
            Stop::Reenroll => {
                if let Err(e) = resident::forget(&home) {
                    say_err!("다시 등록하려 했지만 {e}");
                    return ExitCode::FAILURE;
                }
                println!("허브가 이 PC 를 모릅니다(지웠거나 폐기함). 웹앱에서 새 코드를 받아 다시 등록하세요.");
            }
            #[cfg(target_os = "macos")]
            Stop::Restart => {
                tracing::warn!(event = "agent.restart");
                drop(_guard);
                say_err!("다시 시작하지 못했습니다: {}", platform::restart());
                return ExitCode::FAILURE;
            }
            Stop::Upgrade => {
                say_err!("허브와 판이 다릅니다. 에이전트를 새 판으로 바꾸세요.");
                return ExitCode::from(3);
            }
            Stop::Replaced => {
                say_err!("같은 PC 의 다른 에이전트가 허브에 붙어 이 에이전트를 끝냅니다.");
                return ExitCode::SUCCESS;
            }
        }
    }
}
