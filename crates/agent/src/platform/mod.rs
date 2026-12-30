//! OS 호출 계층. OS 마다 같은 이름(capture·inject·desktop·service + 키 보호·자동 시작)을 내보낸다.
#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod encode;
#[cfg(windows)]
pub mod hook;
#[cfg(windows)]
pub mod inject;
#[cfg(windows)]
pub mod panel;
#[cfg(windows)]
pub mod service;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use self::macos::*;
