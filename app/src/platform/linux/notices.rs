//! What is said where the desktop says things, and the session bus, which this and the icon share.

use crate::event::Notice;
use crate::platform::Main;
use crate::Fallible;
use std::os::fd::RawFd;

/// What to wait for, once there is a bus.
pub(super) fn fd() -> Option<RawFd> {
    None
}

/// Takes in whatever the bus has said.
pub(super) fn mind() {}

/// Shows a notice. What you answer comes back as an order.
pub fn notify(_main: Main, _notice: &Notice) -> Fallible {
    Ok(())
}

/// Opens a page in the browser of the user.
pub fn open(_address: &str) {}
