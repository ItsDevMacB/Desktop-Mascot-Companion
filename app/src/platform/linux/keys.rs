//! How many presses wrote something, never which ones.

use crate::platform::Main;
use std::os::fd::RawFd;

/// What to wait for, while it is listening.
pub(super) fn fds() -> Vec<RawFd> {
    Vec::new()
}

/// Takes in the presses that there have been.
pub(super) fn mind() {}

/// Starts or stops hearing the keyboard.
pub fn listen_to_keys(_main: Main, _is_on: bool) {}

pub fn has_keys() -> bool {
    false
}

pub fn take_keys() -> u32 {
    0
}
