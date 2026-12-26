//! What goes wrong, in %APPDATA%\DeskBuddy\log.txt: without a console, nobody would know otherwise.

use std::collections::VecDeque;
use std::fs::{create_dir_all, metadata, rename, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// How long it gets, in bytes, before it starts another one. Only the one before is kept.
const LONGEST: u64 = 64 * 1024;

/// The last few things that it said. What goes wrong may do so many times a second, and two of them may
/// take turns: once is enough.
#[derive(Default)]
struct Said(VecDeque<String>);

impl Said {
    const MEMORY: usize = 8;

    fn is_news(&mut self, text: &str) -> bool {
        let is_news = !self.0.iter().any(|it| it == text);
        if is_news {
            self.0.push_back(text.into());
            self.0.drain(..self.0.len().saturating_sub(Self::MEMORY));
        }
        is_news
    }
}

fn write(line: &str) {
    let Some(home) = std::env::var_os("APPDATA") else { return };
    let folder = PathBuf::from(home).join("DeskBuddy");
    let path = folder.join("log.txt");
    if metadata(&path).is_ok_and(|it| it.len() > LONGEST) {
        let _ = rename(&path, folder.join("log.old.txt"));
    }
    let _ = create_dir_all(&folder);
    // There is nobody else to tell, if this goes wrong.
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// Leaves a note, with the time.
pub fn log(text: &str) {
    static SAID: LazyLock<Mutex<Said>> = LazyLock::new(Mutex::default);
    if SAID.lock().unwrap_or_else(PoisonError::into_inner).is_news(text) {
        // SAFETY: it only gives the time.
        let now = unsafe { GetLocalTime() };
        let day = format!("{}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay);
        let time = format!("{:02}:{:02}:{:02}", now.wHour, now.wMinute, now.wSecond);
        write(&format!("{day} {time}  {text}"));
    }
}

/// What it notices and does, in the same file, for tests/live.ps1. Only with DESK_BUDDY_TRACE=1, because it
/// includes what you are listening to. Of the keyboard, only when it takes out its laptop.
pub fn trace(text: impl FnOnce() -> String) {
    static START: LazyLock<Option<Instant>> = LazyLock::new(|| {
        std::env::var("DESK_BUDDY_TRACE").is_ok_and(|it| it == "1").then(Instant::now)
    });
    if let Some(start) = *START {
        write(&format!("{:.3} {}", start.elapsed().as_secs_f64(), text()));
    }
}

/// From now on, not even a panic goes without a note.
pub fn mind_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let thread = std::thread::current();
        log(&format!("panic in {}: {panic}", thread.name().unwrap_or("some thread")));
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_each_thing_once_even_if_they_take_turns() {
        let mut said = Said::default();
        assert!(said.is_news("no sound") && said.is_news("no icon"));
        assert!(!said.is_news("no sound") && !said.is_news("no icon"));
    }

    #[test]
    fn says_it_again_after_plenty_of_other_things() {
        let mut said = Said::default();
        assert!(said.is_news("no sound"));
        (0..20).for_each(|i| assert!(said.is_news(&format!("something else, number {i}"))));
        assert!(said.is_news("no sound"));
        assert!(said.0.len() < 20, "it does not remember it all");
    }
}
