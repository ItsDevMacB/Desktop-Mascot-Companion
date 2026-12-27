//! Starting with the session.

/// Whether it does: it has asked for it, and you have not turned it off outside of here.
pub fn starts_up() -> bool {
    false
}

/// Whether you have turned it off in the settings of the desktop.
pub fn is_turned_off() -> bool {
    false
}

/// If what the desktop starts is no longer there, it was this one before being moved.
pub fn keep_up() {}

/// Starts with the session, or stops doing so. Says whether it could.
pub fn start_up(_is_on: bool) -> bool {
    false
}
