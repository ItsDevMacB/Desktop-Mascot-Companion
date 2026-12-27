//! The queue of what happens, and sleeping until there is more. Everything that there is to hear comes
//! through a file descriptor, so all of them are waited for at once, on the main thread. What other
//! threads find out, the media and the music, rings a bell that is one more of them.

use super::{keys, notices, only, screen};
use crate::event::Event;
use crate::platform::Wake;
use crate::Fallible;
use rustix::event::{eventfd, EventfdFlags};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

/// Whoever has it can wake the loop up. There is only one loop, so there is nothing in it.
#[derive(Clone, Copy)]
pub struct Main;

/// The loop never sleeps for longer than this.
const LONGEST: Duration = Duration::from_secs(1);

thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}

/// What the other threads have to say, a bit for each kind of news.
static NEWS: AtomicU8 = AtomicU8::new(0);
static BELL: OnceLock<OwnedFd> = OnceLock::new();

/// Leaves something in the queue. Only the main thread has one.
pub(super) fn tell(event: Event) {
    EVENTS.with_borrow_mut(|events| events.push_back(event));
}

pub fn next_event() -> Option<Event> {
    EVENTS.with_borrow_mut(VecDeque::pop_front)
}

/// Whatever has to be done before anything else.
pub fn prepare() -> Fallible<Main> {
    let bell = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
    let _ = BELL.set(bell);
    screen::open()?;
    only::answer();
    Ok(Main)
}

fn bit(wake: Wake) -> u8 {
    match wake {
        Wake::Media => 1,
        Wake::Beat => 2,
        Wake::Update => 4,
        Wake::Chat => 8,
    }
}

/// Lets another thread wake the loop up.
pub fn waker(_main: Main, wake: Wake) -> impl Fn() + Send + Sync + 'static {
    move || {
        NEWS.fetch_or(bit(wake), Ordering::Release);
        if let Some(bell) = BELL.get() {
            // It can only fail if it has rung four thousand million times without being heard.
            let _ = rustix::io::write(bell, &1u64.to_ne_bytes());
        }
    }
}

fn hear_the_bell() {
    if let Some(bell) = BELL.get() {
        let _ = rustix::io::read(bell, &mut [0u8; 8]);
    }
    let news = NEWS.swap(0, Ordering::Acquire);
    for (wake, event) in [
        (Wake::Media, Event::Media),
        (Wake::Beat, Event::Beat),
        (Wake::Update, Event::Update),
        (Wake::Chat, Event::Chat),
    ] {
        if news & bit(wake) != 0 {
            tell(event);
        }
    }
}

/// Sleeps for as long as that, or until there is news, and takes note of it.
pub fn sleep(rest: Duration) {
    let bell = BELL.get().map(|it| it.as_raw_fd());
    let fds: Vec<RawFd> =
        bell.into_iter().chain(notices::fd()).chain(only::fds()).chain(keys::fds()).collect();
    // What came while it waited for the display is not going to come again.
    let has_events = EVENTS.with_borrow(|events| !events.is_empty());
    screen::sleep(if has_events { Duration::ZERO } else { rest.min(LONGEST) }, &fds);
    hear_the_bell();
    notices::mind();
    only::mind();
    keys::mind();
}

/// Waits until the display is done with the picture before, so that things move smoothly.
pub fn wait_for_display() {
    screen::wait_for_frame();
}
