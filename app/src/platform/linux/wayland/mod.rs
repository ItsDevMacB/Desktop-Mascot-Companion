//! Straight through Wayland: a transparent layer as large as what the panels leave free, for each monitor where
//! the pet is, with its picture on a surface of its own. See wlr-layer-shell.

mod grid;
mod kit;
mod memory;
mod menu;
mod monitors;
mod pet;
mod rest;
mod seats;
mod sheets;
mod stage;

use super::desk;
use super::paint::Picture;
use super::screen::Way;
use crate::drawing::Drawing;
use crate::event::Event;
use crate::geometry::{Output, Rect};
use crate::Fallible;
use kit::Kit;
use menu::Menu;
use monitors::Monitor;
use pet::Pet;
use rest::Rest;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use seats::Seat;
use stage::{Number, Stage};
use std::io::ErrorKind;
use std::os::fd::{AsRawFd, RawFd};
use std::time::{Duration, Instant};
use wayland_client::backend::WaylandError;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, EventQueue, Proxy};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;

/// How long a compositor has to say how much room there is on each monitor, when it starts.
const PATIENCE: Duration = Duration::from_secs(1);

struct Wayland {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
}

struct State {
    kit: Kit,
    monitors: Vec<Monitor>,
    /// The same ones, as the others know them.
    outputs: Vec<Output>,
    seats: Vec<Seat>,
    pet: Pet,
    menu: Option<Menu>,
    rest: Option<Rest>,
    /// The one of the next stage.
    next_number: Number,
    /// The stage that holds the pointer while the button is down.
    grabbed: Option<Number>,
    /// The monitor where the pointer was, the last time that anybody knew.
    hand_on: Option<u32>,
    /// The last movement of the pointer, which is told when there are no more, or before anything else.
    moved: Option<Event>,
}

impl State {
    fn new(kit: Kit) -> Self {
        Self {
            kit,
            monitors: Vec::new(),
            outputs: Vec::new(),
            seats: Vec::new(),
            pet: Pet::new(),
            menu: None,
            rest: None,
            next_number: 0,
            grabbed: None,
            hand_on: None,
            moved: None,
        }
    }

    fn tell(&mut self, event: Event) {
        self.tell_movement();
        desk::tell(event);
    }

    fn tell_movement(&mut self) {
        self.moved.take().into_iter().for_each(desk::tell);
    }

    /// Something of the compositor that is there from now on.
    fn greet(&mut self, registry: &WlRegistry, id: u32, interface: &str, version: u32) {
        // An older output does not say when it is done.
        if interface == WlOutput::interface().name && version >= 2 {
            self.greet_monitor(registry, id, version);
        } else if interface == WlSeat::interface().name {
            self.greet_seat(registry, id, version);
        }
    }

    /// The number of the stage with that surface, if it is one of them.
    fn number_of(&self, surface: &WlSurface) -> Option<Number> {
        let of_pet = self.monitors.iter().filter_map(|it| it.stage.as_ref());
        let of_menu = self.menu.iter().flat_map(Menu::stages);
        of_pet.chain(of_menu).find(|it: &&Stage| it.is(surface)).map(|it| it.number)
    }
}

/// Connects to it. It fails where it is of no use, so that another way is tried.
pub(super) fn open() -> Fallible<Box<dyn Way>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<State>(&connection)?;
    let state = State::new(Kit::new(&globals, &queue.handle())?);
    let mut wayland = Wayland { connection, queue, state };
    for it in globals.contents().clone_list() {
        wayland.state.greet(globals.registry(), it.name, &it.interface, it.version);
    }
    wayland.settle()?;
    // Everything is new to whoever has just opened it.
    while desk::next_event().is_some() {}
    Ok(Box::new(wayland))
}

impl Wayland {
    /// Waits until it is known how much room there is on each monitor.
    fn settle(&mut self) -> Fallible {
        // Once for them to say what they are, and once more for where they are.
        self.queue.roundtrip(&mut self.state)?;
        self.queue.roundtrip(&mut self.state)?;
        if self.state.outputs.is_empty() {
            return Err("there is no monitor".into());
        }
        let end = Instant::now() + PATIENCE;
        while !self.state.monitors.iter().all(|it| it.has_room() || !it.is_ready()) {
            let rest = end.saturating_duration_since(Instant::now());
            if rest.is_zero() {
                break;
            }
            self.state.make_stages();
            self.send()?;
            let rest = Timespec { tv_sec: rest.as_secs() as _, tv_nsec: rest.subsec_nanos() as _ };
            let fd = self.connection.backend();
            // Interrupted or not, what comes next is to look at what there is.
            let _ = poll(&mut [PollFd::from_borrowed_fd(fd.poll_fd(), PollFlags::IN)], Some(&rest));
            self.hear()?;
        }
        Ok(())
    }

    /// Says whether some of it did not fit.
    fn send(&self) -> Fallible<bool> {
        match self.queue.flush() {
            Ok(()) => Ok(false),
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => Ok(true),
            Err(error) => Err(error.into()),
        }
    }
}

impl Way for Wayland {
    fn fd(&self) -> RawFd {
        self.connection.backend().poll_fd().as_raw_fd()
    }

    fn flush(&mut self) -> Fallible<bool> {
        // One picture less is no reason to go.
        if let Err(error) = self.state.put_pet() {
            crate::log(&format!("the pet cannot be put on the screen: {error}"));
        }
        self.state.put_menu();
        self.send()
    }

    fn hear(&mut self) -> Fallible {
        self.queue.dispatch_pending(&mut self.state)?;
        if let Some(news) = self.queue.prepare_read() {
            match news.read() {
                Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                read => drop(read?),
            }
        }
        self.queue.dispatch_pending(&mut self.state)?;
        self.state.tell_movement();
        Ok(())
    }

    fn is_waiting_for_frame(&self) -> bool {
        let stage = self.state.home().and_then(|it| it.stage.as_ref());
        stage.is_some_and(|it| it.waits_for_frame)
    }

    fn outputs(&self) -> Vec<Output> {
        self.state.outputs.clone()
    }

    fn output_at_hand(&self) -> Option<Output> {
        let monitor = self.state.monitors.iter().find(|it| Some(it.id) == self.state.hand_on)?;
        self.state.outputs.iter().find(|it| it.name == monitor.name).cloned()
    }

    fn counts_in_points(&self) -> bool {
        true
    }

    /// What is in fullscreen goes over the pet by itself, unless it has been told to rise.
    fn is_covered(&mut self, _output: &Output) -> bool {
        false
    }

    fn enter(&mut self, on: &Output, picture: (f64, f64), patch: (f64, f64)) -> Fallible {
        self.state.pet.enter(&on.name, picture, patch);
        self.state.home().map(drop).ok_or_else(|| "its monitor is gone".into())
    }

    fn leave(&mut self) {
        self.state.pet.leave();
    }

    fn paint(&mut self, drawing: &Drawing) {
        self.state.pet.paint(drawing);
    }

    fn place(&mut self, picture: (f64, f64), patch: (f64, f64), is_held: bool) {
        self.state.pet.place(picture, patch, is_held);
    }

    fn show(&mut self, is_shown: bool) {
        self.state.pet.is_shown = is_shown;
    }

    fn rise(&mut self, is_above_all: bool) {
        self.state.pet.layer = if is_above_all { Layer::Overlay } else { Layer::Top };
    }

    /// No window goes over a layer.
    fn raise(&mut self) {}

    fn on_the_patch(&self, x: f64, y: f64) -> (f64, f64) {
        let ((left, top), _) = self.state.pet.patch();
        (x - left, y - top)
    }

    fn body(&self) -> Rect {
        let Some(home) = self.state.home().map(Monitor::about) else { return Rect::default() };
        let (corner, size) = self.state.pet.patch();
        let whole = |points: f64| (points * home.scale).round() as i32;
        let left = home.bounds.left + whole(corner.0);
        let top = home.bounds.top + whole(corner.1);
        Rect { left, top, right: left + whole(size.0), bottom: top + whole(size.1) }
    }

    fn open_menu(&mut self, on: &Output, area: Rect) -> Fallible {
        self.state.open_menu(on, area)
    }

    fn show_menu(&mut self) {
        if let Some(menu) = &mut self.state.menu {
            menu.is_shown = true;
        }
    }

    fn send_menu(&mut self, picture: &Picture) -> Fallible {
        self.state.send_menu(picture)
    }

    fn close_menu(&mut self) {
        self.state.menu = None;
    }

    fn idle(&mut self) -> Option<Duration> {
        self.state.rest.as_ref().map(Rest::length)
    }
}
