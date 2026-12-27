//! Whether the process that left a file is still there.

use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

const STILL_ACTIVE: u32 = 259;
/// From 1601, where Windows starts counting, to 1970, in tenths of a microsecond.
const TO_1970: u64 = 116_444_736_000_000_000;
/// The times of Windows from 2020 to 2100, more or less.
const SENSIBLE: std::ops::Range<u64> = 132_000_000_000_000_000..157_000_000_000_000_000;
/// A millisecond, in the same units.
const MILLISECOND: u64 = 10_000;

/// When a process started, in the time of Windows, if it is still there. One that cannot be asked belongs
/// to somebody else, so it is not the one that left a file here.
fn born(pid: u32) -> Option<u64> {
    let (mut born, mut code) = (FILETIME::default(), 0);
    let mut unused = [FILETIME::default(); 3];
    let [ended, kernel, user] = &mut unused;
    // SAFETY: the handle is closed before leaving, and everything else is written to variables of ours.
    let is_known = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let is_known = GetExitCodeProcess(process, &mut code).is_ok()
            && GetProcessTimes(process, &mut born, ended, kernel, user).is_ok();
        let _ = CloseHandle(process);
        is_known
    };
    (is_known && code == STILL_ACTIVE)
        .then_some((born.dwHighDateTime as u64) << 32 | born.dwLowDateTime as u64)
}

/// Whether the process that left a file is still open. Closing its window leaves the file behind, and
/// process numbers get reused: it is the same one if it started when the file says. Failing that, one that
/// started after the file was last written is some other.
pub fn is_open(pid: u32, start: Option<&str>, written: SystemTime) -> bool {
    // Were it ever written in some other way, it is as if it was not there.
    let start = start.and_then(|it| it.parse().ok()).filter(|it| SENSIBLE.contains(it));
    match (born(pid), start) {
        (None, _) => false,
        (Some(born), Some(start)) => born.abs_diff(start) < MILLISECOND,
        (Some(born), None) => {
            let written =
                written.duration_since(UNIX_EPOCH).unwrap_or_default() + Duration::from_secs(2);
            born.saturating_sub(TO_1970) / 10 <= written.as_micros() as u64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_open_and_another_with_its_number_is_not() {
        let pid = std::process::id();
        let start = born(pid).expect("it finds itself");
        assert!(is_open(pid, Some(&start.to_string()), UNIX_EPOCH));
        assert!(!is_open(pid, Some(&(start - 50 * MILLISECOND).to_string()), SystemTime::now()));
        assert!(is_open(pid, None, SystemTime::now()));
        assert!(!is_open(pid, None, UNIX_EPOCH), "it started after the file was written");
        assert!(is_open(pid, Some("1798262929430"), SystemTime::now()), "some other kind of time");
    }

    #[test]
    fn a_closed_one_is_closed() {
        // Process numbers are multiples of four.
        assert!(!is_open(3, None, SystemTime::now()));
    }
}
