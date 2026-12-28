//! For how long nobody has touched the computer, and whether it has been asleep.

use super::bus::{session, Kind, Message};
use super::desk::tell;
use super::screen;
use crate::event::Event;
use rustix::time::{clock_gettime, ClockId};
use std::cell::Cell;
use std::time::{Duration, Instant};

/// Who may know, where the screen does not: its name, its path, its interface and what to ask.
type Source = (&'static str, &'static str, &'static str, &'static str);

/// GNOME, and KDE on X11. Both of them answer in milliseconds.
const SOURCES: [Source; 2] = [
    (
        "org.gnome.Mutter.IdleMonitor",
        "/org/gnome/Mutter/IdleMonitor/Core",
        "org.gnome.Mutter.IdleMonitor",
        "GetIdletime",
    ),
    (
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
        "GetSessionIdleTime",
    ),
];
/// When none of them knows, they are asked again after this long.
const PAUSE: Duration = Duration::from_secs(60);
/// Someone that takes longer than this to answer is not going to.
const PATIENCE: Duration = Duration::from_secs(10);
/// Shorter than this, it has not been a sleep.
const NAP: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
struct Asking {
    /// The one that it asks, by its place in `SOURCES`.
    source: usize,
    /// The question without an answer yet.
    asked: Option<(u32, Instant)>,
    /// Not before this.
    due: Option<Instant>,
    answer: Duration,
}

impl Asking {
    const NEW: Self = Self { source: 0, asked: None, due: None, answer: Duration::ZERO };

    /// This one does not know: the next one may.
    fn passed_on(self) -> Self {
        let source = (self.source + 1) % SOURCES.len();
        let due = (source == 0).then(|| Instant::now() + PAUSE);
        Self { source, due, ..Self::NEW }
    }
}

thread_local! {
    static ASKING: Cell<Asking> = const { Cell::new(Asking::NEW) };
    /// How long the computer had been asleep, all in all, the last time that it was looked at.
    static ASLEEP: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// There is a new connection to the bus.
pub(super) fn begin() {
    ASKING.set(Asking::NEW);
}

fn ask(now: Instant) {
    let state = ASKING.get();
    if state.due.is_some_and(|due| now < due) {
        return;
    }
    if let Some((_, since)) = state.asked {
        if now.duration_since(since) > PATIENCE {
            ASKING.set(state.passed_on());
        }
        return;
    }
    let (to, path, interface, member) = SOURCES[state.source];
    let mut question = Message::call(to, path, interface, member, vec![]);
    question.wakes_nobody = true;
    let asked = session::send(&question).map(|number| (number, now));
    // Connecting for the first time leaves it as new.
    ASKING.set(Asking { asked, ..ASKING.get() });
}

/// Takes the answer. Says whether it was.
pub(super) fn hear(message: &Message) -> bool {
    let state = ASKING.get();
    let is_answer = matches!(message.kind, Kind::Reply | Kind::Error);
    if !is_answer || state.asked.is_none_or(|(number, _)| number != message.reply_to) {
        return false;
    }
    let told = message.arg(0).number().filter(|_| message.kind == Kind::Reply);
    ASKING.set(match told.and_then(|it| u64::try_from(it).ok()) {
        Some(answer) => Asking { asked: None, answer: Duration::from_millis(answer), ..state },
        None => state.passed_on(),
    });
    true
}

/// The screen knows on most desktops, and on others somebody in the bus: that is the last answer, and the next
/// one is on its way. Without anybody to ask, it is as if somebody were always there.
pub fn idle() -> Duration {
    screen::idle().unwrap_or_else(|| {
        ask(Instant::now());
        ASKING.get().answer
    })
}

/// How long it has been asleep since it was turned on: one of the two clocks stops meanwhile, and the other
/// does not.
fn asleep() -> Duration {
    let read = |clock| {
        let time = clock_gettime(clock);
        Duration::new(time.tv_sec.max(0) as u64, time.tv_nsec.clamp(0, 999_999_999) as u32)
    };
    let awake = read(ClockId::Monotonic);
    read(ClockId::Boottime).saturating_sub(awake)
}

fn has_slept(before: Option<Duration>, now: Duration) -> bool {
    before.is_some_and(|before| now > before + NAP)
}

/// Looks at whether it has just woken up. The clocks know on any computer, with or without anybody to ask.
pub(super) fn mind() {
    let now = asleep();
    if has_slept(ASLEEP.replace(Some(now)), now) {
        tell(Event::Resumed);
    }
}

#[cfg(test)]
mod tests {
    use super::super::bus::testing::{comes_to_be, Daemon};
    use super::super::bus::Value;
    use super::*;

    #[test]
    fn without_anybody_to_ask_there_is_always_somebody() {
        assert_eq!(idle(), Duration::ZERO);
    }

    #[test]
    fn asks_the_first_one_that_knows() {
        for (name, _, _, member) in SOURCES {
            let Some(daemon) = Daemon::start() else { return };
            daemon.share();
            let _source = daemon.serve(name, move |message| {
                assert_eq!(message.member, member);
                vec![message.reply(vec![Value::U64(90_000)])]
            });
            assert!(comes_to_be(|| idle() == Duration::from_secs(90)), "{name}");
        }
    }

    #[test]
    fn forgets_an_answer_when_the_one_that_gave_it_goes() {
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let source =
            daemon.serve(SOURCES[0].0, |message| vec![message.reply(vec![Value::U64(90_000)])]);
        assert!(comes_to_be(|| !idle().is_zero()));
        drop(source);
        assert!(comes_to_be(|| idle().is_zero()));
    }

    #[test]
    fn a_long_gap_between_the_clocks_is_a_sleep() {
        let after = |seconds: u64| Duration::from_secs(1000 + seconds);
        assert!(has_slept(Some(after(0)), after(60)));
        assert!(!has_slept(Some(after(0)), after(1)));
        assert!(!has_slept(None, after(60)), "it was not there to see it");
    }
}
