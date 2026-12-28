//! Through X11, also where it runs inside of Wayland: a small window with the picture of the pet and another
//! one, invisible, over its body.

mod keys;
mod link;
mod menu;
mod monitors;
mod pane;
mod pet;
mod shapes;

use super::desk;
use super::paint::Picture;
use super::screen::Way;
use crate::drawing::Drawing;
use crate::event::{Event, PanelEvent};
use crate::geometry::{Output, Rect};
use crate::Fallible;
use keys::Keyboard;
use link::{is_about_time, or_log, Link};
use menu::Menu;
use pet::Pet;
use std::os::fd::{AsRawFd, RawFd};
use std::time::Duration;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::errors::ConnectionError;
use x11rb::protocol::screensaver::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event as News;

const LEFT_BUTTON: u8 = 1;
const RIGHT_BUTTON: u8 = 3;
/// The wheel is one more button for each way.
const WHEEL_UP: u8 = 4;
const WHEEL_DOWN: u8 = 5;

struct X11 {
    link: Link,
    keyboard: Keyboard,
    outputs: Vec<Output>,
    pet: Option<Pet>,
    menu: Option<Menu>,
    knows_idle: bool,
    /// Something has been left in the queue since the last time this was looked at.
    has_told: bool,
}

/// Connects to it. It fails where it is of no use, so that another way is tried.
pub(super) fn open() -> Fallible<Box<dyn Way>> {
    let link = Link::open()?;
    let outputs = monitors::count(&link)?;
    let has_saver = link.conn.extension_information(screensaver::X11_EXTENSION_NAME)?.is_some();
    // Inside of Wayland it only counts what its own windows are told.
    let knows_idle = has_saver && !link.is_nested;
    let keyboard = Keyboard::load(&link)?;
    let (pet, menu, has_told) = (None, None, false);
    Ok(Box::new(X11 { link, keyboard, outputs, pet, menu, knows_idle, has_told }))
}

impl Way for X11 {
    fn fd(&self) -> RawFd {
        self.link.conn.stream().as_raw_fd()
    }

    /// Waiting for an answer takes in whatever comes before it, and nobody would be woken up for that. So it
    /// is looked at here as well and, if there was something, it says that there is more to do.
    fn flush(&mut self) -> Fallible<bool> {
        self.has_told = false;
        self.link.conn.flush()?;
        while self.take_in()? {
            self.link.conn.flush()?;
        }
        Ok(self.has_told)
    }

    fn hear(&mut self) -> Fallible {
        self.take_in().map(|_| ())
    }

    /// There is no telling: the loop has a pace of its own.
    fn is_waiting_for_frame(&self) -> bool {
        false
    }

    // ── Monitors ─────────────────────────────────────────────────────────────

    fn outputs(&self) -> Vec<Output> {
        self.outputs.clone()
    }

    fn output_at_hand(&self) -> Option<Output> {
        monitors::at_hand(&self.link, &self.outputs).ok().flatten()
    }

    fn counts_in_points(&self) -> bool {
        false
    }

    fn is_covered(&mut self, output: &Output) -> bool {
        // If it cannot be known, it is because that window has just gone away.
        monitors::is_covered(&self.link, &output.bounds).unwrap_or(false)
    }

    // ── The pet ──────────────────────────────────────────────────────────────

    fn enter(&mut self, on: &Output, picture: (f64, f64), patch: (f64, f64)) -> Fallible {
        self.leave();
        self.pet = Some(Pet::new(&self.link, on, picture, patch)?);
        self.mind_menu();
        Ok(())
    }

    fn leave(&mut self) {
        let Some(pet) = self.pet.take() else { return };
        or_log("the pet does not leave", pet.discard(&self.link));
        if pet.is_pressed {
            self.tell(Event::Release);
        }
    }

    fn paint(&mut self, drawing: &Drawing) {
        if let Some(pet) = &mut self.pet {
            or_log("the pet cannot be painted", pet.paint(&self.link, drawing));
        }
    }

    fn place(&mut self, picture: (f64, f64), patch: (f64, f64), is_held: bool) {
        if let Some(pet) = &mut self.pet {
            pet.place(picture, patch, is_held);
        }
        self.settle();
    }

    fn show(&mut self, is_shown: bool) {
        if let Some(pet) = &mut self.pet {
            pet.show(is_shown);
        }
        self.settle();
    }

    /// Here it is over everything, and `is_covered` says when it has to make way.
    fn rise(&mut self, _is_above_all: bool) {}

    fn raise(&mut self) {
        if let Some(pet) = &self.pet {
            or_log("the pet stays below", pet.raise(&self.link));
        }
    }

    fn on_the_patch(&self, x: f64, y: f64) -> (f64, f64) {
        self.pet.as_ref().map_or((x, y), |pet| pet.on_the_patch(x, y))
    }

    fn body(&self) -> Rect {
        self.pet.as_ref().map(Pet::body).unwrap_or_default()
    }

    // ── The menu ─────────────────────────────────────────────────────────────

    fn open_menu(&mut self, _on: &Output, area: Rect) -> Fallible {
        self.close_menu();
        self.menu = Some(Menu::new(&self.link, area)?);
        Ok(())
    }

    fn show_menu(&mut self) {
        if let Some(menu) = &mut self.menu {
            or_log("the menu does not open", menu.show(&self.link));
        }
    }

    fn send_menu(&mut self, picture: &Picture) -> Fallible {
        self.menu.as_mut().map_or(Ok(()), |menu| menu.send(&self.link, picture))
    }

    fn close_menu(&mut self) {
        if let Some(menu) = self.menu.take() {
            or_log("the menu does not close", menu.discard(&self.link));
            self.mind_menu();
        }
    }

    // ── The rest ─────────────────────────────────────────────────────────────

    fn claim_hotkey(&mut self) {
        or_log("there is no shortcut", self.keyboard.claim(&self.link));
    }

    fn idle(&mut self) -> Option<Duration> {
        if !self.knows_idle {
            return None;
        }
        let asked = self.link.conn.screensaver_query_info(self.link.root).ok()?;
        Some(Duration::from_millis(asked.reply().ok()?.ms_since_user_input.into()))
    }
}

// ── What the server tells ────────────────────────────────────────────────────

impl X11 {
    fn tell(&mut self, event: Event) {
        self.has_told = true;
        desk::tell(event);
    }

    fn tell_menu(&mut self, event: PanelEvent) {
        self.tell(Event::Panel(event));
    }

    /// Takes in what has come, and says whether there was anything.
    fn take_in(&mut self) -> Fallible<bool> {
        let mut has_come = false;
        loop {
            match self.link.conn.poll_for_event() {
                Ok(None) => return Ok(has_come),
                Ok(Some(news)) => or_log("the screen", self.take(news)),
                // Any program can send nonsense to a window.
                Err(ConnectionError::ParseError(_)) => {}
                Err(error) => return Err(error.into()),
            }
            has_come = true;
        }
    }

    fn take(&mut self, news: News) -> Fallible {
        match news {
            News::Error(error) if !is_about_time(error.error_kind) => {
                crate::log(&format!("the screen says: {error:?}"));
                Ok(())
            }
            News::PropertyNotify(it) if it.window == self.link.root => self.take_property(it.atom),
            News::RandrScreenChangeNotify(_) | News::RandrNotify(_) => self.look_around(),
            News::XfixesSelectionNotify(_) => self.mind_compositing(),
            News::MappingNotify(_) => self.keyboard.reload(&self.link),
            News::KeyRelease(it) => {
                self.keyboard.release(&it);
                Ok(())
            }
            News::KeyPress(it) if it.event == self.link.root => {
                self.link.time = it.time;
                if self.keyboard.is_hotkey(&it) {
                    self.tell(Event::Hotkey);
                }
                Ok(())
            }
            news => {
                self.take_from_pet(&news);
                self.take_from_menu(&news)
            }
        }
    }

    fn take_property(&mut self, name: Atom) -> Fallible {
        let atoms = &self.link.atoms;
        let is_about_monitors =
            [atoms._NET_WORKAREA, atoms._NET_CURRENT_DESKTOP, AtomEnum::RESOURCE_MANAGER.into()]
                .contains(&name);
        if name == atoms._NET_CLIENT_LIST_STACKING {
            // Some other window has come to the front.
            self.raise();
        }
        if is_about_monitors {
            self.look_around()?;
        }
        Ok(())
    }

    fn look_around(&mut self) -> Fallible {
        let outputs = monitors::count(&self.link)?;
        if self.outputs != outputs {
            self.outputs = outputs;
            self.tell(Event::Screens);
        }
        Ok(())
    }

    /// What puts the windows together has started or stopped.
    fn mind_compositing(&mut self) -> Fallible {
        let is_see_through = self.link.has_compositing()?;
        if std::mem::replace(&mut self.link.is_see_through, is_see_through) != is_see_through {
            if let Some(pet) = &mut self.pet {
                pet.repaint(&self.link)?;
            }
            self.settle();
        }
        Ok(())
    }

    // ── The pet ──────────────────────────────────────────────────────────────

    /// Leaves its windows as they have to be.
    fn settle(&mut self) {
        let Some(pet) = &mut self.pet else { return };
        match pet.settle(&self.link) {
            Ok(true) => self.tell(Event::Release),
            Ok(false) => {}
            Err(error) => or_log("the pet cannot be put on the screen", Err(error)),
        }
    }

    fn take_from_pet(&mut self, news: &News) {
        let Some(pet) = &self.pet else { return };
        let is_pressed = pet.is_pressed;
        match news {
            News::ButtonPress(it) if pet.is_patch(it.event) && it.detail == LEFT_BUTTON => {
                self.link.time = it.time;
                self.press(true);
                self.tell(Event::Press(it.event_x.into(), it.event_y.into()));
            }
            News::ButtonRelease(it) if pet.is_patch(it.event) => {
                self.link.time = it.time;
                match it.detail {
                    LEFT_BUTTON if is_pressed => self.let_go(),
                    RIGHT_BUTTON => self.tell(Event::AskMenu),
                    _ => {}
                }
            }
            News::MotionNotify(it) if pet.is_patch(it.event) => {
                self.point(it.state, (it.event_x, it.event_y));
            }
            News::EnterNotify(it) if pet.is_patch(it.event) => {
                self.point(it.state, (it.event_x, it.event_y));
            }
            _ => {}
        }
    }

    fn press(&mut self, is_pressed: bool) {
        if let Some(pet) = &mut self.pet {
            pet.is_pressed = is_pressed;
        }
    }

    fn let_go(&mut self) {
        self.press(false);
        self.tell(Event::Release);
        self.settle();
    }

    /// A Wayland compositor may take the pointer away with the button down, and it never says that it is up.
    fn point(&mut self, state: KeyButMask, (x, y): (i16, i16)) {
        let is_pressed = self.pet.as_ref().is_some_and(|pet| pet.is_pressed);
        if is_pressed && !state.contains(KeyButMask::BUTTON1) {
            self.let_go();
        }
        self.tell(Event::Move(x.into(), y.into()));
    }

    // ── The menu ─────────────────────────────────────────────────────────────

    /// The pet does not walk over the menu, wherever the window manager has put each of them: that part of its
    /// windows is cut out.
    fn mind_menu(&mut self) {
        let hole = self.menu.as_ref().and_then(|menu| menu.place(&self.link)).unwrap_or_default();
        if let Some(pet) = &mut self.pet {
            pet.hole = hole;
        }
        self.settle();
    }

    fn take_from_menu(&mut self, news: &News) -> Fallible {
        let Some(menu) = &mut self.menu else { return Ok(()) };
        let window = menu.window;
        match news {
            News::VisibilityNotify(it) if it.window == window => menu.appear(&self.link)?,
            News::MapNotify(MapNotifyEvent { window: it, .. })
            | News::ReparentNotify(ReparentNotifyEvent { window: it, .. })
            | News::ConfigureNotify(ConfigureNotifyEvent { window: it, .. })
                if *it == window =>
            {
                self.mind_menu();
            }
            News::FocusIn(it) if it.event == window && is_for_good(it) => menu.gain(),
            News::FocusOut(it) if it.event == window && is_for_good(it) => {
                if menu.lose(&self.link)? {
                    self.tell_menu(PanelEvent::Left);
                }
            }
            News::ClientMessage(it)
                if it.window == window
                    && it.format == 32
                    && it.data.as_data32()[0] == self.link.atoms.WM_DELETE_WINDOW =>
            {
                self.tell_menu(PanelEvent::Left);
            }
            News::KeyPress(it) if it.event == window => {
                self.link.time = it.time;
                if let Some(key) = self.keyboard.key(it) {
                    self.tell_menu(PanelEvent::Key(key));
                }
            }
            News::ButtonPress(it) if it.event == window => self.click_menu(it),
            News::MotionNotify(it) if it.event == window => {
                self.tell_menu(PanelEvent::Move(Some((it.event_x.into(), it.event_y.into()))));
            }
            News::EnterNotify(it) if it.event == window => {
                menu.reach();
                self.tell_menu(PanelEvent::Move(Some((it.event_x.into(), it.event_y.into()))));
            }
            News::LeaveNotify(it) if it.event == window && it.mode == NotifyMode::NORMAL => {
                self.tell_menu(PanelEvent::Move(None));
            }
            _ => {}
        }
        Ok(())
    }

    fn click_menu(&mut self, it: &ButtonPressEvent) {
        self.link.time = it.time;
        match it.detail {
            LEFT_BUTTON => {
                self.tell_menu(PanelEvent::Move(Some((it.event_x.into(), it.event_y.into()))));
                self.tell_menu(PanelEvent::Click);
            }
            WHEEL_UP => self.tell_menu(PanelEvent::Wheel(1.0)),
            WHEEL_DOWN => self.tell_menu(PanelEvent::Wheel(-1.0)),
            _ => {}
        }
    }
}

/// Whether the keyboard really goes from one window to another. It also comes and goes while a window manager
/// has it for a shortcut of its own, or with the pointer over a window when nobody has it.
fn is_for_good(it: &FocusInEvent) -> bool {
    let is_borrowed = [NotifyMode::GRAB, NotifyMode::UNGRAB].contains(&it.mode);
    let is_by_pointer = [NotifyDetail::POINTER, NotifyDetail::INFERIOR].contains(&it.detail);
    !is_borrowed && !is_by_pointer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_of_the_window_manager_does_not_take_the_keyboard_away() {
        let focus = |mode, detail| FocusInEvent { mode, detail, ..FocusInEvent::default() };
        assert!(is_for_good(&focus(NotifyMode::NORMAL, NotifyDetail::NONLINEAR)));
        assert!(is_for_good(&focus(NotifyMode::WHILE_GRABBED, NotifyDetail::NONLINEAR)));
        assert!(!is_for_good(&focus(NotifyMode::GRAB, NotifyDetail::NONLINEAR)));
        assert!(!is_for_good(&focus(NotifyMode::NORMAL, NotifyDetail::POINTER)));
    }
}
