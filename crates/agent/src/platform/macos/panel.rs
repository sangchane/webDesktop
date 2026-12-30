//! 패널 동작(FR-024) macOS — Windows panel.rs 와 같은 이름·뜻. 에이전트가 로그인한 사용자로 돌아 앱은 그대로 띄운다.
use super::inject::{chord, post_event};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use objc2_foundation::NSPoint;
use proto::{PanelAction, PanelError};
use std::io::Write;
use std::process::{Command, Stdio};

// USB HID 자리(inject::key 가 맥 키 코드로 바꾼다).
const CTRL: u16 = 0xE0;
const SHIFT: u16 = 0xE1;
const CMD: u16 = 0xE3;
const SPACE: u16 = 0x2C;
const TAB: u16 = 0x2B;
const UP: u16 = 0x52;
const DIGIT_3: u16 = 0x20;
const Q: u16 = 0x14;
const V: u16 = 0x19;
// 미디어 키 번호(IOKit ev_keymap.h NX_KEYTYPE_*).
const NX_PLAY: isize = 16;
const NX_NEXT: isize = 17;
const NX_PREVIOUS: isize = 18;
/// NX_SUBTYPE_AUX_CONTROL_BUTTONS.
const AUX_BUTTONS: i16 = 8;
const BROWSER_HOME: &str = "https://www.google.com/";

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn CGSessionCopyCurrentDictionary() -> *mut CFDictionary;
}

pub fn locked() -> bool {
    // SAFETY: Copy 규칙 — 받은 사전은 CFRetained 가 놓는다. 키·값 꼴은 CGSession 문서(CFString → CF 값).
    let Some(d) = std::ptr::NonNull::new(unsafe { CGSessionCopyCurrentDictionary() }) else {
        return true; // 화면 세션이 없다(로그인 창).
    };
    let d: CFRetained<CFDictionary<CFString, CFType>> =
        unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(d)) };
    d.get(&CFString::from_static_str("CGSSessionScreenIsLocked"))
        .and_then(|v| v.downcast::<CFBoolean>().ok())
        .is_some_and(|b| b.as_bool())
}

pub fn run(action: PanelAction, text: Option<&str>) -> Result<Option<String>, PanelError> {
    use PanelAction::*;
    if locked() {
        // 이미 잠겼으면 잠그기는 된 것이다.
        return if action == Lock {
            Ok(None)
        } else {
            Err(PanelError::Locked)
        };
    }
    match action {
        Start => keys(&[CMD, SPACE]),
        Overview => keys(&[CTRL, UP]),
        Switch => keys(&[CMD, TAB]),
        Capture => keys(&[CMD, SHIFT, DIGIT_3]),
        Lock => {
            keys(&[CTRL, CMD, Q])?;
            // 키가 먹었는지 보고 답한다 — 안 잠겼는데 「잠갔습니다」가 뜨지 않게.
            let done = (0..30).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                locked()
            });
            done.then_some(()).ok_or(PanelError::Failed)
        }
        Terminal => open(&["-a", "Terminal"]),
        Vscode => open(&["-a", "Visual Studio Code"]),
        Browser => open(&[BROWSER_HOME]),
        Files => open(&["-a", "Finder"]),
        PrevTrack => media(NX_PREVIOUS),
        PlayPause => media(NX_PLAY),
        NextTrack => media(NX_NEXT),
        VolDown => volume("output volume ((output volume of (get volume settings)) - 6)"),
        VolUp => volume("output volume ((output volume of (get volume settings)) + 6)"),
        Mute => volume("output muted (not (output muted of (get volume settings)))"),
        Paste => {
            pbcopy(text.ok_or(PanelError::Failed)?)?;
            keys(&[CMD, V])
        }
        // 읽기만 — 복사 키를 대신 누르지 않는다(Windows 와 같은 뜻).
        Copy => return pbpaste().map(Some),
    }
    .map(|()| None)
}

/// 손쉬운 사용 권한이 없으면 OS 가 키를 조용히 버린다 — 됐다고 답하지 않게 먼저 본다.
fn trusted() -> Result<(), PanelError> {
    // SAFETY: 인자 없는 조회.
    unsafe { AXIsProcessTrusted() }
        .then_some(())
        .ok_or(PanelError::NoPermission)
}

fn keys(hid: &[u16]) -> Result<(), PanelError> {
    trusted()?;
    chord(hid).then_some(()).ok_or(PanelError::Failed)
}

fn media(key: isize) -> Result<(), PanelError> {
    trusted()?;
    for state in [0xA_isize, 0xB] {
        let ev = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::SystemDefined,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags((state as usize) << 8),
            0.0,
            0,
            None,
            AUX_BUTTONS,
            (key << 16) | (state << 8),
            -1,
        )
        .and_then(|e| e.CGEvent())
        .ok_or(PanelError::Failed)?;
        post_event(&ev);
    }
    Ok(())
}

fn volume(what: &str) -> Result<(), PanelError> {
    ok(
        Command::new("/usr/bin/osascript").args(["-e", &format!("set volume {what}")]),
        PanelError::Failed,
    )
}

fn open(args: &[&str]) -> Result<(), PanelError> {
    ok(
        Command::new("/usr/bin/open").args(args),
        PanelError::NotInstalled,
    )
}

fn ok(c: &mut Command, otherwise: PanelError) -> Result<(), PanelError> {
    match c.stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err(otherwise),
        Err(_) => Err(PanelError::Failed),
    }
}

/// LaunchAgent 는 언어 환경이 비어 있어 한글이 깨진다 — UTF-8 로 정해 준다.
fn pb(cmd: &str) -> Command {
    let mut c = Command::new(cmd);
    c.env("LC_CTYPE", "UTF-8").stderr(Stdio::null());
    c
}

fn pbpaste() -> Result<String, PanelError> {
    let out = pb("/usr/bin/pbpaste")
        .args(["-Prefer", "txt"])
        .output()
        .map_err(|_| PanelError::Failed)?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn pbcopy(text: &str) -> Result<(), PanelError> {
    let mut p = pb("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|_| PanelError::Failed)?;
    let wrote = p
        .stdin
        .take()
        .is_some_and(|mut i| i.write_all(text.as_bytes()).is_ok());
    match p.wait() {
        Ok(s) if s.success() && wrote => Ok(()),
        _ => Err(PanelError::Failed),
    }
}
