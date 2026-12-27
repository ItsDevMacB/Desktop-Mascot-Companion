//! The connection that the main thread has to the bus of the session. The icon, the notices, the look and
//! the rest share it, and this knows all four: it tells them when there is a new one, and hands them what
//! comes. Only the bus itself is ever waited for, never another program: what they answer comes to `mind`.

use super::{Bus, Error, Kind, Message, Result};
use crate::platform::linux::{look, notices, rest, tray};
use std::cell::RefCell;
use std::io;
use std::os::fd::RawFd;
use std::time::{Duration, Instant};

/// The longest that the pet may stand still because of the bus.
#[cfg(not(test))]
const PATIENCE: Duration = Duration::from_millis(400);
/// Without a bus, or having lost it, it tries again after this long.
const PAUSE: Duration = Duration::from_secs(30);
/// How many messages are taken in before it is the turn of something else.
const MOST: usize = 256;

struct Line {
    bus: Option<Bus>,
    /// Before this there is no point in trying again.
    due: Option<Instant>,
}

thread_local! {
    static LINE: RefCell<Line> = const { RefCell::new(Line { bus: None, due: None }) };
}

#[cfg(not(test))]
fn open() -> Result<Bus> {
    Bus::session(PATIENCE)
}

/// The tests have a bus of their own or none at all: never the one of whoever runs them.
#[cfg(test)]
fn open() -> Result<Bus> {
    super::testing::shared()
}

fn gone() -> Error {
    io::Error::from(io::ErrorKind::NotConnected).into()
}

/// Connects, if it is not connected and it is time to try.
fn connect() -> Result<()> {
    let is_new = LINE.with_borrow_mut(|line| {
        if line.bus.is_some() {
            return Ok(false);
        }
        let now = Instant::now();
        if line.due.is_some_and(|due| now < due) {
            return Err(gone());
        }
        line.due = Some(now + PAUSE);
        let opened = open();
        if let Err(error) = &opened {
            crate::log(&format!("there is no session bus: {error}"));
        }
        line.bus = Some(opened?);
        Ok(true)
    })?;
    if is_new {
        notices::begin();
        look::begin();
        rest::begin();
        tray::begin();
    }
    Ok(())
}

fn lose(error: &Error) {
    crate::log(&format!("lost the session bus: {error}"));
    LINE.set(Line { bus: None, due: Some(Instant::now() + PAUSE) });
}

/// Does something with the bus, if there is one. A bus that does not answer in time is as good as none.
pub fn with<T>(act: impl FnOnce(&mut Bus) -> Result<T>) -> Result<T> {
    connect()?;
    let outcome = LINE.with_borrow_mut(|line| act(line.bus.as_mut().ok_or_else(gone)?));
    if let Err(error @ (Error::Broken(_) | Error::Silent)) = &outcome {
        lose(error);
    }
    outcome
}

/// Sends it without waiting for anything. Says its number, which the answer will bring.
pub fn send(message: &Message) -> Option<u32> {
    with(|bus| bus.send(message)).ok()
}

/// What to wait for. Whatever had come along with an answer has its turn first: nothing else would tell.
pub fn fd() -> Option<RawFd> {
    if LINE.with_borrow(|line| line.bus.as_ref().is_some_and(Bus::has_more)) {
        mind();
    }
    with(|bus| Ok(bus.fd())).ok()
}

/// Takes in whatever the bus has said.
pub fn mind() {
    for _ in 0..MOST {
        // Without a bus there is nothing to hear, and it is `fd` that looks for one.
        if LINE.with_borrow(|line| line.bus.is_none()) {
            return;
        }
        let Ok(Some(message)) = with(Bus::next) else { return };
        deliver(&message);
    }
}

fn deliver(message: &Message) {
    let is_taken =
        tray::hear(message) || notices::hear(message) || look::hear(message) || rest::hear(message);
    if is_taken || message.kind != Kind::Call || message.wants_no_reply {
        return;
    }
    send(&if message.is("org.freedesktop.DBus.Peer", "Ping") {
        message.reply(vec![])
    } else {
        message.refuse("org.freedesktop.DBus.Error.UnknownMethod")
    });
}

/// As if it had never been connected.
#[cfg(test)]
pub fn hang_up() {
    LINE.set(Line { bus: None, due: None });
}

#[cfg(test)]
mod tests {
    use super::super::testing::{comes_to_be, Daemon};
    use super::super::{text, variant};
    use super::*;

    #[test]
    fn goes_on_without_a_bus_and_finds_the_next_one() {
        let Some(first) = Daemon::start() else { return };
        first.share();
        assert!(fd().is_some());
        drop(first);
        assert!(comes_to_be(|| fd().is_none()));
        assert!(send(&Message::signal("/", "a.b", "C", vec![])).is_none());
        let Some(second) = Daemon::start() else { return };
        assert!(fd().is_none(), "it does not try every time");
        second.share();
        assert!(fd().is_some());
    }

    #[test]
    fn nonsense_from_others_does_not_bring_it_down() {
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let own = with(|bus| Ok(bus.name.clone())).unwrap();
        let mut other = daemon.connect();
        for (interface, member) in [
            ("org.freedesktop.Notifications", "ActionInvoked"),
            ("org.freedesktop.portal.Settings", "SettingChanged"),
            ("org.freedesktop.portal.Request", "Response"),
            ("com.canonical.dbusmenu", "Event"),
        ] {
            for body in [vec![], vec![text("x"), variant(text("y"))]] {
                let mut signal = Message::signal("/MenuBar", interface, member, body);
                signal.destination = own.clone();
                other.send(&signal).unwrap();
            }
        }
        let thread = std::thread::spawn(move || {
            other.ask(&Message::call(&own, "/", "org.freedesktop.DBus.Peer", "Ping", vec![]))
        });
        assert!(comes_to_be(|| thread.is_finished()));
        assert!(thread.join().unwrap().is_ok());
    }
}
