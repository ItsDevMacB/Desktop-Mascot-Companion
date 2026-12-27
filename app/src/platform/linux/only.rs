//! One at a time: finds the one that is already running, passes orders on to it, and takes its place if it is
//! older.

use std::os::fd::RawFd;

/// The one that is already running.
#[derive(Clone, Copy)]
pub struct Other;

/// Held by the one that is starting, until the next one can find it.
pub struct Turn;

impl Turn {
    pub fn wait() -> Option<Self> {
        None
    }
}

/// From now on the next one finds this one.
pub(super) fn answer() {}

/// What to wait for.
pub(super) fn fds() -> Vec<RawFd> {
    Vec::new()
}

/// Takes in the orders that others have passed on.
pub(super) fn mind() {}

/// The one that is already running, if there is one.
pub fn running() -> Option<Other> {
    None
}

/// Passes an order on to the one that is already running. Says whether it has got it.
pub fn pass_on(_other: Other, _order: &str) -> bool {
    false
}

/// If the one that is running is an older version, sends it away and says that its place is free.
pub fn takes_over(_other: Other) -> bool {
    false
}
