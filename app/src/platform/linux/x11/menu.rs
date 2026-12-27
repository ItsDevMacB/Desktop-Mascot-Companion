//! The window of the menu. Unlike those of the pet, it belongs to the window manager, which is who gives the
//! keyboard. It has no frame, and it says where it goes.

use super::super::paint::Picture;
use super::link::Link;
use super::pane::Sheet;
use super::shapes::rectangle;
use crate::geometry::Rect;
use crate::Fallible;
use std::time::{Duration, Instant};
use x11rb::properties::{WmHints, WmSizeHints, WmSizeHintsSpecification};
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;

/// Where the keyboard goes along with the pointer, the way from the pet to the menu crosses other windows:
/// losing it before getting there is not leaving, for as long as this.
const ON_THE_WAY: Duration = Duration::from_secs(2);
/// In the hints of Motif: what is said is whether it has decorations, and it has none.
const NO_FRAME: [u32; 5] = [1 << 1, 0, 0, 0, 0];
/// What window managers call asking because you have, and not because a program feels like it.
const BY_HAND: u32 = 2;

pub(super) struct Menu {
    pub window: Window,
    sheet: Sheet,
    size: (i32, i32),
    /// What the server has got.
    sent: Vec<u32>,
    shown: Option<Instant>,
    is_viewable: bool,
    has_keyboard: bool,
    was_reached: bool,
}

/// The rows that are different, from the first one to the last one.
fn changed(before: &[u32], now: &[u32], width: usize) -> Option<(usize, usize)> {
    if before.len() != now.len() {
        return Some((0, now.len() / width));
    }
    let rows = || before.chunks(width).zip(now.chunks(width));
    let first = rows().position(|(before, now)| before != now)?;
    let last = rows().rposition(|(before, now)| before != now)?;
    Some((first, last + 1))
}

impl Menu {
    pub fn new(link: &Link, area: Rect) -> Fallible<Self> {
        let wanted = EventMask::BUTTON_PRESS
            | EventMask::POINTER_MOTION
            | EventMask::ENTER_WINDOW
            | EventMask::LEAVE_WINDOW
            | EventMask::KEY_PRESS
            | EventMask::FOCUS_CHANGE
            | EventMask::VISIBILITY_CHANGE
            | EventMask::STRUCTURE_NOTIFY;
        let window =
            link.new_window(&rectangle(&area), CreateWindowAux::new().event_mask(wanted))?;
        describe(link, window, area)?;
        let size = (area.width(), area.height());
        Ok(Self {
            window,
            sheet: Sheet::new(link, window, size)?,
            size,
            sent: Vec::new(),
            shown: None,
            is_viewable: false,
            has_keyboard: false,
            was_reached: false,
        })
    }

    pub fn discard(&self, link: &Link) -> Fallible {
        self.sheet.discard(link)?;
        link.conn.destroy_window(self.window)?;
        Ok(())
    }

    /// Only what is not as it was. The server paints it again by itself when it comes into view.
    pub fn send(&mut self, link: &Link, picture: &Picture) -> Fallible {
        if (picture.width, picture.height) != self.size {
            return Err("the picture of the menu is of another size".into());
        }
        let (width, pixels) = (self.size.0 as usize, picture.pixels());
        let Some((first, last)) = changed(&self.sent, pixels, width) else { return Ok(()) };
        let area = Rect { left: 0, top: first as i32, right: self.size.0, bottom: last as i32 };
        self.sheet.put(link, &area, &pixels[first * width..last * width])?;
        self.sheet.show(link, &area)?;
        self.sent.clear();
        self.sent.extend_from_slice(pixels);
        Ok(())
    }

    /// Where it is, once it has been put somewhere.
    pub fn place(&self, link: &Link) -> Option<Rect> {
        self.shown?;
        let (left, top) = link.corner(self.window).ok()?;
        Some(Rect { left, top, right: left + self.size.0, bottom: top + self.size.1 })
    }

    // ── The keyboard ─────────────────────────────────────────────────────────

    /// In front, and with the keyboard.
    pub fn show(&mut self, link: &Link) -> Fallible {
        self.shown = Some(Instant::now());
        self.was_reached = false;
        link.conn.map_window(self.window)?;
        let aux = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        link.conn.configure_window(self.window, &aux)?;
        // Before it is on the screen it cannot have it.
        if self.is_viewable {
            self.ask(link)?;
        }
        Ok(())
    }

    /// It is on the screen at last.
    pub fn appear(&mut self, link: &Link) -> Fallible {
        if !std::mem::replace(&mut self.is_viewable, true) && !self.has_keyboard {
            self.ask(link)?;
        }
        Ok(())
    }

    /// Not every window manager gives the keyboard to what has just opened.
    fn ask(&self, link: &Link) -> Fallible {
        let (window, time) = (self.window, link.time);
        let what = link.atoms._NET_ACTIVE_WINDOW;
        let event = ClientMessageEvent::new(32, window, what, [BY_HAND, time, 0, 0, 0]);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        link.conn.send_event(false, link.root, to, event)?;
        link.conn.set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)?;
        Ok(())
    }

    pub fn reach(&mut self) {
        self.was_reached = true;
    }

    pub fn gain(&mut self) {
        self.has_keyboard = true;
    }

    /// Something else has the keyboard now. Says whether that is leaving the menu.
    pub fn lose(&mut self, link: &Link) -> Fallible<bool> {
        if !std::mem::take(&mut self.has_keyboard) {
            return Ok(false);
        }
        let is_recent = self.shown.is_some_and(|at| at.elapsed() < ON_THE_WAY);
        if !is_recent || self.was_reached || is_clicking(link)? {
            return Ok(true);
        }
        self.ask(link)?;
        Ok(false)
    }
}

fn is_clicking(link: &Link) -> Fallible<bool> {
    let any = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3;
    let mask = link.conn.query_pointer(link.root)?.reply()?.mask;
    Ok(u16::from(mask) & u16::from(any) != 0)
}

/// Tells the window manager what it is and where it goes.
fn describe(link: &Link, window: Window, area: Rect) -> Fallible {
    let (conn, atoms, mode) = (&link.conn, &link.atoms, PropMode::REPLACE);
    let size = (area.width(), area.height());
    WmSizeHints {
        position: Some((WmSizeHintsSpecification::UserSpecified, area.left, area.top)),
        size: Some((WmSizeHintsSpecification::UserSpecified, size.0, size.1)),
        // As large as it is, and no other way.
        min_size: Some(size),
        max_size: Some(size),
        win_gravity: Some(Gravity::STATIC),
        ..WmSizeHints::new()
    }
    .set_normal_hints(conn, window)?;
    WmHints { input: Some(true), ..WmHints::new() }.set(conn, window)?;
    let hints = atoms._MOTIF_WM_HINTS;
    conn.change_property32(mode, window, hints, hints, &NO_FRAME)?;
    link.set_atoms(window, atoms._NET_WM_WINDOW_TYPE, &[atoms._NET_WM_WINDOW_TYPE_DIALOG])?;
    let state = [
        atoms._NET_WM_STATE_ABOVE,
        atoms._NET_WM_STATE_SKIP_TASKBAR,
        atoms._NET_WM_STATE_SKIP_PAGER,
    ];
    link.set_atoms(window, atoms._NET_WM_STATE, &state)?;
    link.set_atoms(window, atoms.WM_PROTOCOLS, &[atoms.WM_DELETE_WINDOW])?;
    // The number of a process means nothing without the name of its computer.
    if let Ok(name) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        let (name, kind) = (name.trim_end().as_bytes(), AtomEnum::STRING);
        conn.change_property8(mode, window, AtomEnum::WM_CLIENT_MACHINE, kind, name)?;
        let pid = [std::process::id()];
        conn.change_property32(mode, window, atoms._NET_WM_PID, AtomEnum::CARDINAL, &pid)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_only_the_rows_that_have_changed() {
        let before = [0u32; 12];
        let mut now = before;
        assert_eq!(changed(&before, &now, 3), None);
        now[4] = 1;
        now[8] = 1;
        assert_eq!(changed(&before, &now, 3), Some((1, 3)));
        assert_eq!(changed(&[], &now, 3), Some((0, 4)), "the first time, all of it");
    }
}
