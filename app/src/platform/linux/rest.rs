//! For how long nobody has touched the computer.

use super::screen;
use std::time::Duration;

/// The screen knows on most desktops. Without anybody to ask, it is as if somebody were always there.
pub fn idle() -> Duration {
    screen::idle().unwrap_or(Duration::ZERO)
}
