//! Where things are kept, the time it is and the language that you speak.

use std::path::PathBuf;

/// ~/.config/desk-buddy
pub fn settings_folder() -> Option<PathBuf> {
    None
}

/// ~/.local/state/desk-buddy
pub fn log_folder() -> Option<PathBuf> {
    None
}

/// The date and the time, for the log.
pub fn now() -> String {
    String::new()
}

/// "es" or "en".
pub fn language() -> &'static str {
    "en"
}
