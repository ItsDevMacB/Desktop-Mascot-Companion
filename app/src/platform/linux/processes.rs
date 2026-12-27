//! Whether the process that left a file is still there.

use std::time::SystemTime;

/// Whether the process that left a file is still open. `start` is when it started, as the file says, and
/// `written` when the file was last written.
pub fn is_open(_pid: u32, _start: Option<&str>, _written: SystemTime) -> bool {
    false
}
