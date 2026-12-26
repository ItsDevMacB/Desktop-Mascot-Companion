//! What Claude Code is up to, from the little file that it keeps for every session, in PowerShell, in cmd
//! or wherever it runs. Like lib/sessions.luau.

use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Work shorter than this is not worth a celebration.
const WORTH_IT: Duration = Duration::from_secs(10);
const STILL_ACTIVE: u32 = 259;
/// From 1601, where Windows starts counting, to 1970, in tenths of a microsecond.
const TO_1970: u64 = 116_444_736_000_000_000;
/// The times of Windows from 2020 to 2100, more or less.
const SENSIBLE: std::ops::Range<u64> = 132_000_000_000_000_000..157_000_000_000_000_000;
/// A millisecond, in the same units.
const MILLISECOND: u64 = 10_000;
/// A session takes a few hundred bytes. Something this large is not one.
const LARGEST: u64 = 64 * 1024;

pub struct News {
    pub state: &'static str,
    pub seconds: Option<u64>,
}

/// Sums up all the sessions and says when something changes.
pub struct Claude {
    folder: PathBuf,
    current: &'static str,
    since: Instant,
    count: usize,
}

/// The two things that are read of a session: what it is doing and when its process started.
fn read(text: &str) -> Option<(&'static str, Option<u64>)> {
    let session: Value = serde_json::from_str(text).ok()?;
    let state = match session["status"].as_str()? {
        "busy" => "working",
        "waiting" => "waiting",
        // "shell": it is done, and something it started is still running.
        "idle" | "shell" => "idle",
        _ => return None,
    };
    let start = session["procStart"].as_str().and_then(|start| start.parse().ok());
    // Were it ever written in some other way, it is as if it was not there.
    Some((state, start.filter(|start| SENSIBLE.contains(start))))
}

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

/// Whether the session that left a file is still open. Closing its window leaves the file behind, and
/// process numbers get reused: it is the same one if it started when the file says. Failing that, one that
/// started after the file was last written is some other.
fn is_open(pid: u32, start: Option<u64>, written: SystemTime) -> bool {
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

impl Claude {
    pub fn new() -> Self {
        let home = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude")
        });
        Self { folder: home.join("sessions"), current: "idle", since: Instant::now(), count: 0 }
    }

    pub fn state(&self) -> &'static str {
        self.current
    }

    pub fn forget(&mut self) {
        (self.current, self.count) = ("idle", 0);
    }

    /// Reads only the `<pid>.json` files.
    pub fn look(&mut self) -> Option<News> {
        let files = std::fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let states = files.filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let pid = name.strip_suffix(".json")?.parse().ok()?;
            let about = file.metadata().ok().filter(|it| it.len() <= LARGEST)?;
            let (state, start) = read(&std::fs::read_to_string(file.path()).ok()?)?;
            is_open(pid, start, about.modified().ok()?).then_some(state)
        });
        let states: Vec<_> = states.collect();
        self.sum_up(&states, Instant::now())
    }

    fn sum_up(&mut self, states: &[&'static str], now: Instant) -> Option<News> {
        let state = ["waiting", "working"]
            .into_iter()
            .find(|state| states.contains(state))
            .unwrap_or("idle");
        let was_closed = states.len() < self.count;
        self.count = states.len();
        let before = std::mem::replace(&mut self.current, state);
        if state == before {
            return None;
        }
        if state != "idle" {
            // Stopping to ask is part of the same job.
            if before == "idle" {
                self.since = now;
            }
            return Some(News { state, seconds: None });
        }
        let took = now - self.since;
        if was_closed || took < WORTH_IT {
            return Some(News { state: "idle", seconds: None });
        }
        Some(News { state: "done", seconds: Some(took.as_secs_f64().round() as u64) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // As Claude Code 2.1.358 writes it in Windows.
    const SESSION: &str = r#"{"pid":4324,"sessionId":"x","cwd":"C:\\work","procStart":"134427365294307486",
        "kind":"interactive","entrypoint":"cli","pidDomain":"win32:pc","status":"busy","statusUpdatedAt":1}"#;

    #[test]
    fn reads_what_it_is_doing_and_since_when() {
        assert_eq!(read(SESSION), Some(("working", Some(134_427_365_294_307_486))));
        assert_eq!(
            read(r#"{"status":"waiting","waitingFor":"permission prompt"}"#),
            Some(("waiting", None))
        );
        let other = r#"{"status":"idle","procStart":"1798262929430"}"#;
        assert_eq!(read(other), Some(("idle", None)), "some other kind of time");
        assert_eq!(read(r#"{"pid":4324}"#), None, "it has just opened and says nothing yet");
        assert_eq!(read(r#"{"status":"bu"#), None, "half written");
    }

    #[test]
    fn this_process_is_open_and_another_with_its_number_is_not() {
        let pid = std::process::id();
        let start = born(pid).expect("it finds itself");
        assert!(is_open(pid, Some(start), UNIX_EPOCH));
        assert!(!is_open(pid, Some(start - 50 * MILLISECOND), SystemTime::now()));
        assert!(is_open(pid, None, SystemTime::now()));
        assert!(!is_open(pid, None, UNIX_EPOCH), "it started after the file was written");
    }

    #[test]
    fn a_closed_one_is_closed() {
        // Process numbers are multiples of four.
        assert!(!is_open(3, None, SystemTime::now()));
    }

    #[test]
    fn a_long_job_ends_in_a_celebration_and_a_short_one_does_not() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut claude = Claude::new();
        assert_eq!(claude.sum_up(&["working"], start).unwrap().state, "working");
        assert_eq!(claude.sum_up(&["waiting"], at(8)).unwrap().state, "waiting");
        assert!(claude.sum_up(&["waiting"], at(9)).is_none());
        let news = claude.sum_up(&["idle"], at(20)).unwrap();
        assert_eq!((news.state, news.seconds), ("done", Some(20)));
        claude.sum_up(&["working"], at(30));
        assert_eq!(claude.sum_up(&["idle"], at(33)).unwrap().state, "idle");
        claude.sum_up(&["working"], at(40));
        assert_eq!(claude.sum_up(&[], at(90)).unwrap().state, "idle", "closed half way");
    }

    #[test]
    fn one_that_waits_for_you_goes_before_those_that_work() {
        let mut claude = Claude::new();
        assert_eq!(
            claude.sum_up(&["idle", "working", "waiting"], Instant::now()).unwrap().state,
            "waiting"
        );
    }
}
