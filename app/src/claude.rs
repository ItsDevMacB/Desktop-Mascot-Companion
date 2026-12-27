//! What Claude is up to. Claude Code keeps a little file for every session, whatever terminal it runs in, as
//! lib/sessions.luau knows as well. The chat keeps none: the platform looks at it.

use crate::platform;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Work shorter than this is not worth a celebration.
const WORTH_IT: Duration = Duration::from_secs(10);
/// A session takes a few hundred bytes. Something this large is not one.
const LARGEST: u64 = 64 * 1024;

pub struct News {
    pub state: &'static str,
    pub seconds: Option<u64>,
}

/// Sums up all the sessions, and the chat as one more, and says when something changes.
pub struct Claude {
    folder: PathBuf,
    /// Whether it is answering in its chat. Nothing without a chat in sight.
    chat: Option<bool>,
    current: &'static str,
    since: Instant,
    count: usize,
}

/// The two things that are read of a session: what it is doing and when its process started, in the time of
/// the system.
fn read(text: &str) -> Option<(&'static str, Option<String>)> {
    let session: Value = serde_json::from_str(text).ok()?;
    let state = match session["status"].as_str()? {
        "busy" => "working",
        "waiting" => "waiting",
        // "shell": it is done, and something it started is still running.
        "idle" | "shell" => "idle",
        _ => return None,
    };
    let start = match &session["procStart"] {
        Value::String(start) => Some(start.clone()),
        Value::Number(start) => Some(start.to_string()),
        _ => None,
    };
    Some((state, start))
}

impl Claude {
    pub fn new() -> Self {
        let home = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".claude"));
        let (folder, since) = (home.join("sessions"), Instant::now());
        Self { folder, chat: None, current: "idle", since, count: 0 }
    }

    pub fn state(&self) -> &'static str {
        self.current
    }

    pub fn forget(&mut self) {
        (self.current, self.count) = ("idle", 0);
    }

    pub fn hear_chat(&mut self, is_answering: Option<bool>) {
        self.chat = is_answering;
    }

    /// Sums up the chat and, if it may, the sessions.
    pub fn look(&mut self, may_read: bool) -> Option<News> {
        let mut states = if may_read { self.sessions() } else { Vec::new() };
        states.extend(self.chat.map(|is_answering| if is_answering { "working" } else { "idle" }));
        self.sum_up(&states, Instant::now())
    }

    /// Reads only the `<pid>.json` files.
    fn sessions(&self) -> Vec<&'static str> {
        let files = std::fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let states = files.filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let pid = name.strip_suffix(".json")?.parse().ok()?;
            let about = file.metadata().ok().filter(|it| it.len() <= LARGEST)?;
            let (state, start) = read(&std::fs::read_to_string(file.path()).ok()?)?;
            platform::is_open(pid, start.as_deref(), about.modified().ok()?).then_some(state)
        });
        states.collect()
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

    // As Claude Code 2.1.358 writes it.
    const SESSION: &str = r#"{"pid":4324,"sessionId":"x","cwd":"C:\\work","procStart":"134427365294307486",
        "kind":"interactive","entrypoint":"cli","pidDomain":"win32:pc","status":"busy","statusUpdatedAt":1}"#;

    #[test]
    fn reads_what_it_is_doing_and_since_when() {
        assert_eq!(read(SESSION), Some(("working", Some("134427365294307486".into()))));
        assert_eq!(
            read(r#"{"status":"waiting","waitingFor":"permission prompt"}"#),
            Some(("waiting", None))
        );
        let other = r#"{"status":"idle","procStart":1798262}"#;
        assert_eq!(read(other), Some(("idle", Some("1798262".into()))));
        assert_eq!(read(r#"{"pid":4324}"#), None, "it has just opened and says nothing yet");
        assert_eq!(read(r#"{"status":"bu"#), None, "half written");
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
    fn the_chat_counts_as_one_more_session() {
        let mut claude = Claude::new();
        claude.hear_chat(Some(false));
        assert!(claude.look(false).is_none(), "it is only open");
        claude.hear_chat(Some(true));
        assert_eq!(claude.look(false).unwrap().state, "working");
        claude.since -= Duration::from_secs(20);
        claude.hear_chat(Some(false));
        assert_eq!(claude.look(false).unwrap().state, "done");
        claude.hear_chat(Some(true));
        claude.look(false);
        claude.since -= Duration::from_secs(20);
        claude.hear_chat(None);
        assert_eq!(claude.look(false).unwrap().state, "idle", "closed half way");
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
