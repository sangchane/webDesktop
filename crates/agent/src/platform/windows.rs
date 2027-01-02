//! Windows OS 호출 — 키 보호(DPAPI)·제한된 파일 쓰기 (04 「코드 구조」 platform/windows).
use std::{fs::File, io::Write, os::windows::io::FromRawHandle, path::Path, ptr};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree, INVALID_HANDLE_VALUE},
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_LOCAL_MACHINE,
            CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
        PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::{
        CreateDirectoryW, CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE,
    },
    System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
};

/// 자료 폴더·키 파일 ACL — 상속 끊고 SYSTEM·Administrators·주인만, 폴더 안 파일도 물려받음(OICI).
/// 기계 범위 DPAPI 라 첫 작업 2 의 SYSTEM 서비스도 같은 키를 읽는다(재등록 없음 — 목표 1).
const PRIVATE_SDDL: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;OW)";

/// PRIVATE_SDDL 보안 속성을 만들어 f 에 빌려주고 돌려받는다.
fn with_private<R>(f: impl FnOnce(&SECURITY_ATTRIBUTES) -> R) -> std::io::Result<R> {
    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: 문자열은 널 끝, sd 는 OS 가 할당하고 f 가 끝난 뒤 LocalFree.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide(PRIVATE_SDDL).as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            ptr::null_mut(),
        ) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let r = f(&sa);
        LocalFree(sd as _);
        Ok(r)
    }
}

/// 자료 폴더를 보호 ACL 로 만든다. 이미 있으면 그대로 둔다.
/// shortcut: 남이 미리 만든 폴더(느슨한 ACL)를 거부하지 않음 — 설치 프로그램이 관리자로 폴더를 만드는 첫 작업 2 에서 주인 확인을 더한다.
pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    // SAFETY: 경로는 널 끝, sa 는 호출 동안 살아 있다.
    // 오류 번호는 LocalFree 전에 읽는다.
    with_private(|sa| unsafe {
        if CreateDirectoryW(wide(&path.to_string_lossy()).as_ptr(), sa) == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    })?
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: b.len() as u32,
        pbData: b.as_ptr() as *mut u8,
    }
}

/// DPAPI 결과를 복사하고 OS 버퍼를 돌려준다.
unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    LocalFree(out.pbData as _);
    v
}

pub fn protect(plain: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: 입력 blob 은 plain 을 빌려 이 호출 동안만 쓰고, out 은 OS 가 채운다.
    unsafe {
        if CryptProtectData(
            &blob(plain),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        ) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(take(out))
    }
}

pub fn unprotect(sealed: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: protect 와 같다.
    unsafe {
        if CryptUnprotectData(
            &blob(sealed),
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        ) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(take(out))
    }
}

/// 앞 파일을 지우고 PRIVATE_SDDL 로 새로 만든다 — 남이 미리 만든 느슨한 파일을 이어 쓰지 않는다.
pub fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    // SAFETY: 경로는 널 끝, sa 는 호출 동안 살아 있다.
    let h = with_private(|sa| unsafe {
        let h = CreateFileW(
            wide(&path.to_string_lossy()).as_ptr(),
            FILE_GENERIC_WRITE,
            0,
            sa,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        );
        // 오류 번호는 LocalFree 전에 읽는다.
        if h == INVALID_HANDLE_VALUE {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(h)
        }
    })??;
    // SAFETY: 방금 연 유효한 핸들 — File 이 소유하고 닫는다.
    unsafe {
        let mut f = File::from_raw_handle(h as _);
        f.write_all(data)?;
        f.sync_all()
    }
}

/// 로그인 때 저절로 켜지는 자리(이 사용자 시작 프로그램). 값 = 지금 실행 파일 + `--autostart`.
/// shortcut: 잠긴 화면·로그인 전에는 안 켜진다 — 첫 작업 2 의 SYSTEM 서비스가 들어오면 이 값을 지운다.
pub fn set_autostart() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let data = wide(&format!("\"{}\" --autostart", exe.display()));
    // SAFETY: 문자열은 널 끝, 길이는 바이트 수(널 포함).
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide("WebDesktop").as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    if r != 0 {
        return Err(std::io::Error::from_raw_os_error(r as i32));
    }
    Ok(())
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// 시작 프로그램 값을 지운다(서비스로 설치한 뒤). 없으면 그대로.
pub fn clear_autostart() {
    // SAFETY: 널 끝 문자열.
    unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide("WebDesktop").as_ptr(),
        );
    }
}

/// 화면을 못 여는 까닭(D-09) — Windows 는 아직 가르지 않는다.
pub fn no_picture() -> proto::NoPicture {
    proto::NoPicture::Other
}

/// 자기 자신을 관리자 권한(UAC)으로 `--install` 해 끝날 때까지 기다린다. 설치됐으면 true, 거절·실패면 false.
pub fn elevate_install() -> bool {
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, WaitForSingleObject, INFINITE,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let (verb, file, args) = (
        wide("runas"),
        wide(&exe.to_string_lossy()),
        wide("--install"),
    );
    // SAFETY: 문자열은 이 함수 동안 살아 있고, 돌려받은 프로세스 핸들은 닫는다.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = 1; // SW_SHOWNORMAL — 설치 결과 창을 보인다
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return false;
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        code == 0
    }
}

/// `--autostart` 로 켜졌으면 창 없는 자기 자신을 띄우고 끝난다(로그인 때 콘솔 창이 남지 않게). 띄웠으면 true.
pub fn respawn_hidden() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::env::current_exe()
        .and_then(|exe| {
            std::process::Command::new(exe)
                .arg("--hidden")
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
        })
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protect_round_trip() {
        let sealed = protect(b"seed-32-bytes").unwrap();
        assert_ne!(sealed, b"seed-32-bytes");
        assert_eq!(unprotect(&sealed).unwrap(), b"seed-32-bytes");
    }

    #[test]
    fn private_dir_twice() {
        let d = std::env::temp_dir().join(format!("wd-dir-{}", std::process::id()));
        create_private_dir(&d).unwrap();
        create_private_dir(&d).unwrap();
        write_private(&d.join("k"), b"x").unwrap();
        assert_eq!(std::fs::read(d.join("k")).unwrap(), b"x");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn private_file_overwrites() {
        let p = std::env::temp_dir().join(format!("wd-key-{}", std::process::id()));
        write_private(&p, b"one").unwrap();
        write_private(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        std::fs::remove_file(p).unwrap();
    }
}
