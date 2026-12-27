//! Where Windows keeps things, the time it is and the language it speaks.

use std::path::PathBuf;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// %APPDATA%\DeskBuddy
pub fn settings_folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|home| PathBuf::from(home).join("DeskBuddy"))
}

pub fn log_folder() -> Option<PathBuf> {
    settings_folder()
}

/// The date and the time, for the log.
pub fn now() -> String {
    // SAFETY: it only gives the time.
    let now = unsafe { GetLocalTime() };
    let day = format!("{}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay);
    format!("{day} {:02}:{:02}:{:02}", now.wHour, now.wMinute, now.wSecond)
}

/// "es" or "en".
pub fn language() -> &'static str {
    const SPANISH: u16 = 0x0A;
    // The lower bits are the language and the rest, the country.
    // SAFETY: it only gives a number.
    if unsafe { GetUserDefaultUILanguage() } & 0x3FF == SPANISH {
        "es"
    } else {
        "en"
    }
}
