//! The screen of any desktop. There are two ways to it, wayland/ and x11/, with the same names, and this file
//! finds out which one works here. All of it belongs to the main thread.

use super::paint::Picture;
use super::{desk, wayland, x11};
use crate::drawing::Drawing;
use crate::event::Event;
use crate::geometry::{Output, Rect};
use crate::platform::Main;
use crate::Fallible;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::cell::RefCell;
use std::os::fd::{BorrowedFd, RawFd};
use std::time::{Duration, Instant};

/// What each of the ways to the screen does. There is a single pet and, at most, a single menu. Nothing has
/// to be seen before `flush`, which comes before every rest: what belongs together goes out together.
pub(super) trait Way {
    // ── Talking to it ────────────────────────────────────────────────────────

    /// What to wait for.
    fn fd(&self) -> RawFd;

    /// Sends everything that has been asked for. Says whether some of it did not fit, and it has to be called
    /// again when there is room.
    fn flush(&mut self) -> Fallible<bool>;

    /// Takes in what has come, without waiting for more, and leaves it in the queue: see `desk::tell`.
    fn hear(&mut self) -> Fallible;

    /// Whether the display is still busy with the last picture of the pet, and is going to say when it is not.
    fn is_waiting_for_frame(&self) -> bool;

    // ── Monitors ─────────────────────────────────────────────────────────────

    fn outputs(&self) -> Vec<Output>;

    /// The one with the pointer, as far as it is known: also while you drag the pet from one to another.
    fn output_at_hand(&self) -> Option<Output>;

    /// Whether the corners of the monitors are in pixels at 100 %, the same for all of them, or in real ones.
    fn counts_in_points(&self) -> bool;

    /// Whether something in fullscreen covers a monitor and the pet would be over it. Where fullscreen
    /// windows go over the pet by themselves, never.
    fn is_covered(&mut self, output: &Output) -> bool;

    // ── The pet: what `Puppet` does, see below ───────────────────────────────

    fn enter(&mut self, on: &Output, picture: (f64, f64), patch: (f64, f64)) -> Fallible;
    fn leave(&mut self);
    fn paint(&mut self, drawing: &Drawing);
    fn place(&mut self, picture: (f64, f64), patch: (f64, f64), is_held: bool);
    fn show(&mut self, is_shown: bool);
    fn rise(&mut self, is_above_all: bool);
    fn raise(&mut self);
    fn on_the_patch(&self, x: f64, y: f64) -> (f64, f64);
    fn body(&self) -> Rect;

    // ── The menu: what `Flyout` does ─────────────────────────────────────────

    /// `area` is in the same terms as `Output::work`.
    fn open_menu(&mut self, on: &Output, area: Rect) -> Fallible;
    fn show_menu(&mut self);
    fn send_menu(&mut self, picture: &Picture) -> Fallible;
    fn close_menu(&mut self);

    // ── The rest ─────────────────────────────────────────────────────────────

    /// Ctrl + Alt + Shift + M, where a program may ask for a shortcut.
    fn claim_hotkey(&mut self) {}

    /// For how long nobody has touched the computer, where the screen knows.
    fn idle(&mut self) -> Option<Duration>;
}

struct Here {
    way: Box<dyn Way>,
    /// How many puppets and how many menus there have been. The last one of each is the one on the screen.
    puppets: u32,
    menus: u32,
    is_lost: bool,
}

thread_local! {
    static HERE: RefCell<Option<Here>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Here) -> T) -> Option<T> {
    HERE.with_borrow_mut(|here| here.as_mut().map(act))
}

fn try_with(act: impl FnOnce(&mut Here) -> Fallible) -> Fallible {
    with(act).unwrap_or_else(|| Err("there is no screen".into()))
}

/// Finds the screen. Without one there is nothing to do. DESK_BUDDY_SCREEN=x11 goes straight to the second way.
pub(super) fn open() -> Fallible {
    let is_plain = std::env::var("DESK_BUDDY_SCREEN").is_ok_and(|it| it == "x11");
    let first = if is_plain { Err("not wanted".into()) } else { wayland::open() };
    let way = first.or_else(|error| {
        // GNOME, for instance, does not let a program put anything loose on the screen but through X11.
        crate::log(&format!("not straight through Wayland: {error}"));
        x11::open()
    })?;
    HERE.set(Some(Here { way, puppets: 0, menus: 0, is_lost: false }));
    Ok(())
}

/// Without a screen there is no pet: the session is over, or its compositor has gone away.
fn lose(here: &mut Here, error: &dyn std::error::Error) {
    if !std::mem::replace(&mut here.is_lost, true) {
        crate::log(&format!("the screen is gone: {error}"));
        desk::tell(Event::Quit);
    }
}

/// Sleeps for as long as that, or until the screen or any of `others` has something to say, and takes in what
/// the screen says.
pub(super) fn sleep(rest: Duration, others: &[RawFd]) {
    let known = with(|here| match here.way.flush() {
        Ok(is_full) => (here.way.fd(), is_full),
        Err(error) => {
            lose(here, error.as_ref());
            (here.way.fd(), false)
        }
    });
    let Some((fd, is_full)) = known else { return std::thread::sleep(rest) };
    let wanted = if is_full { PollFlags::IN | PollFlags::OUT } else { PollFlags::IN };
    let asked = std::iter::once((fd, wanted)).chain(others.iter().map(|fd| (*fd, PollFlags::IN)));
    let mut polled: Vec<PollFd> = asked
        .map(|(fd, wanted)| {
            // SAFETY: whoever gave it keeps it open, and nothing else runs on this thread until this is over.
            PollFd::from_borrowed_fd(unsafe { BorrowedFd::borrow_raw(fd) }, wanted)
        })
        .collect();
    let rest = Timespec { tv_sec: rest.as_secs() as _, tv_nsec: rest.subsec_nanos() as _ };
    // Interrupted or not, what comes next is to look at what there is.
    let _ = poll(&mut polled, Some(&rest));
    with(|here| {
        if let Err(error) = here.way.hear() {
            lose(here, error.as_ref());
        }
    });
}

/// Waits until the display is ready for the next picture, if it is going to say so, and never for long: it says
/// nothing of what is not seen.
pub(super) fn wait_for_frame() {
    const LONGEST: Duration = Duration::from_millis(50);
    let end = Instant::now() + LONGEST;
    // The first time it only sends the last picture.
    sleep(Duration::ZERO, &[]);
    while with(|here| here.way.is_waiting_for_frame() && !here.is_lost).unwrap_or(false) {
        let rest = end.saturating_duration_since(Instant::now());
        if rest.is_zero() {
            break;
        }
        sleep(rest, &[]);
    }
}

/// Ctrl + Alt + Shift + M hides it and brings it back, where a program may ask for a shortcut: only on X11.
pub fn claim_hotkey(_main: Main) {
    with(|here| here.way.claim_hotkey());
}

pub(super) fn idle() -> Option<Duration> {
    with(|here| here.way.idle()).flatten()
}

// ── Monitors ─────────────────────────────────────────────────────────────────

pub fn outputs() -> Vec<Output> {
    with(|here| here.way.outputs()).unwrap_or_default()
}

/// The first of those monitors that is there, or else the one with the pointer.
pub fn choose_output(names: &[&str]) -> Option<Output> {
    let list = outputs();
    let named = |name: &&str| list.iter().find(|output| output.name == **name).cloned();
    names.iter().find_map(named).or_else(output_at_hand)
}

/// The monitor with the pointer, as far as it is known, or else the first one.
pub fn output_at_hand() -> Option<Output> {
    with(|here| here.way.output_at_hand()).flatten().or_else(|| outputs().into_iter().next())
}

/// Where the corner of a monitor is from the corner of another one, in pixels at 100 % of the latter.
pub fn way(from: &Output, to: &Output) -> (f64, f64) {
    let unit = if counts_in_points() { 1.0 } else { from.scale };
    let far = |here: i32, there: i32| (there - here) as f64 / unit;
    (far(from.bounds.left, to.bounds.left), far(from.bounds.top, to.bounds.top))
}

/// How much larger the numbers of a monitor are, at 100 %, than those of another one for the same place.
pub fn ratio(from: &Output, to: &Output) -> f64 {
    if counts_in_points() {
        1.0
    } else {
        from.scale / to.scale
    }
}

fn counts_in_points() -> bool {
    with(|here| here.way.counts_in_points()).unwrap_or(false)
}

/// Whether something in fullscreen covers a monitor, where it does not go over the pet by itself.
#[derive(Default)]
pub struct Cover;

impl Cover {
    pub fn is_over(&mut self, output: &Output) -> bool {
        with(|here| here.way.is_covered(output)).unwrap_or(false)
    }
}

// ── The pet ──────────────────────────────────────────────────────────────────

/// The pet on the screen: its picture, and the patch over its body, which is what you grab.
pub struct Puppet {
    number: u32,
}

impl Puppet {
    /// For a monitor, with a picture and a patch of so many pixels at 100 %.
    pub fn new(output: &Output, picture: (f64, f64), patch: (f64, f64)) -> Fallible<Self> {
        try_with(|here| {
            here.puppets += 1;
            here.way.enter(output, picture, patch)
        })?;
        Ok(Self { number: with(|here| here.puppets).unwrap_or(0) })
    }

    /// The drawing is in real pixels, from the corner of the picture.
    pub fn paint(&mut self, drawing: &Drawing) {
        with(|here| here.way.paint(drawing));
    }

    /// Where both go, in pixels at 100 % from the corner of its monitor. Only while you hold it is it seen
    /// on the others as well.
    pub fn place(&mut self, picture: (f64, f64), patch: (f64, f64), is_held: bool) {
        with(|here| here.way.place(picture, patch, is_held));
    }

    pub fn show(&mut self, is_shown: bool) {
        with(|here| here.way.show(is_shown));
    }

    /// Whether it goes over what is in fullscreen as well.
    pub fn rise(&mut self, is_above_all: bool) {
        with(|here| here.way.rise(is_above_all));
    }

    /// Above everything again, where others may have got over it.
    pub fn raise(&mut self) {
        with(|here| here.way.raise());
    }

    /// From where its events say that the pointer is to where that is from the corner of the patch, in pixels
    /// at 100 %.
    pub fn on_the_patch(&self, x: f64, y: f64) -> (f64, f64) {
        with(|here| here.way.on_the_patch(x, y)).unwrap_or((x, y))
    }

    /// Where its body is, in the same terms as `Output::bounds`: its corner, and a size in real pixels.
    pub fn body(&self) -> Rect {
        with(|here| here.way.body()).unwrap_or_default()
    }
}

impl Drop for Puppet {
    fn drop(&mut self) {
        // The next one may already be there.
        with(|here| {
            if here.puppets == self.number {
                here.way.leave();
            }
        });
    }
}

// ── The menu ─────────────────────────────────────────────────────────────────

/// The window of the menu.
pub struct Flyout {
    pub picture: Picture,
    number: u32,
}

impl Flyout {
    /// There, but not to be seen until it is shown. Without a screen, as when rehearsing, only its picture is.
    pub fn open(on: &Output, area: Rect) -> Fallible<Self> {
        let opened = with(|here| {
            here.menus += 1;
            here.way.open_menu(on, area).map(|()| here.menus)
        });
        let number = opened.transpose()?.unwrap_or(0);
        Ok(Self { picture: Picture::new(area.width(), area.height()), number })
    }

    /// Light or dark. Here the whole window is painted by hand, so there is nothing else to dress.
    pub fn dress(&self, _is_dark: bool) {}

    /// Puts it in front, with the keyboard.
    pub fn show(&self) {
        with(|here| here.way.show_menu());
    }

    /// Puts the picture on the screen.
    pub fn send(&self) -> Fallible {
        with(|here| here.way.send_menu(&self.picture)).unwrap_or(Ok(()))
    }

    /// There is no dialog for colours that every desktop has: the menu has its own.
    pub fn ask_color(&self, _main: Main, _current: &str) -> bool {
        false
    }
}

impl Drop for Flyout {
    fn drop(&mut self) {
        with(|here| {
            if here.menus == self.number {
                here.way.close_menu();
            }
        });
    }
}
