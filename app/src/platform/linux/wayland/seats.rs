//! The pointer and the keyboard, whoever they belong to.

use super::stage::{Number, Stage};
use super::State;
use crate::event::{Event, Key, PanelEvent};
use wayland_client::protocol::wl_keyboard::{self, KeyState, WlKeyboard};
use wayland_client::protocol::wl_pointer::{self, Axis, ButtonState, WlPointer};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};

const LEFT_BUTTON: u32 = 0x110;
const RIGHT_BUTTON: u32 = 0x111;
/// A notch of the wheel, in the units of its newest event and in those of the oldest one.
const NOTCH: f32 = 120.0;
const OLD_NOTCH: f32 = 15.0;
/// Since this version what the pointer does comes in groups, with an end.
const HAS_FRAMES: u32 = 5;
/// The bit of Shift among those that are down: it is always the first one.
const SHIFT: u32 = 1;

pub(super) struct Seat {
    id: u32,
    pub seat: WlSeat,
    pointer: Option<Pointer>,
    keyboard: Option<WlKeyboard>,
    /// The stage under the pointer, and where on it, in points.
    over: Option<Number>,
    at: (f64, f64),
    /// The stage where the right button went down.
    asked_on: Option<Number>,
    wheel: Wheel,
    has_shift: bool,
}

struct Pointer {
    pointer: WlPointer,
    shapes: Option<WpCursorShapeDeviceV1>,
}

/// What the wheel has turned since the last group of events, down being positive. The same turn may be told
/// in more than one way.
#[derive(Default)]
struct Wheel {
    fine: f32,
    steps: f32,
    length: f32,
}

impl Wheel {
    /// In notches, up being positive.
    fn notches(&self) -> f32 {
        let ways = [self.fine / NOTCH, self.steps, self.length / OLD_NOTCH];
        -ways.into_iter().find(|it| *it != 0.0).unwrap_or(0.0)
    }
}

/// What the menu understands by a key, if anything. They are known by their place on the keyboard: these ones
/// are the same on all of them.
fn key_of(code: u32, has_shift: bool) -> Option<Key> {
    const ESCAPE: u32 = 1;
    const TAB: u32 = 15;
    const ENTER: u32 = 28;
    const SPACE: u32 = 57;
    const PAD_ENTER: u32 = 96;
    const UP: u32 = 103;
    const PAGE_UP: u32 = 104;
    const LEFT: u32 = 105;
    const RIGHT: u32 = 106;
    const DOWN: u32 = 108;
    const PAGE_DOWN: u32 = 109;
    Some(match code {
        ESCAPE => Key::Escape,
        TAB if has_shift => Key::Previous,
        LEFT | UP => Key::Previous,
        TAB | RIGHT | DOWN => Key::Next,
        PAGE_UP => Key::PageUp,
        PAGE_DOWN => Key::PageDown,
        ENTER | PAD_ENTER | SPACE => Key::Choose,
        _ => return None,
    })
}

impl Drop for Pointer {
    fn drop(&mut self) {
        if let Some(shapes) = &self.shapes {
            shapes.destroy();
        }
        if self.pointer.version() >= 3 {
            self.pointer.release();
        }
    }
}

fn let_go_of(keyboard: &WlKeyboard) {
    if keyboard.version() >= 3 {
        keyboard.release();
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.pointer = None;
        self.keyboard.iter().for_each(let_go_of);
        if self.seat.version() >= 5 {
            self.seat.release();
        }
    }
}

impl State {
    pub(super) fn greet_seat(&mut self, registry: &WlRegistry, id: u32, version: u32) {
        self.seats.push(Seat {
            id,
            seat: registry.bind(id, version.min(8), &self.kit.handle, id),
            pointer: None,
            keyboard: None,
            over: None,
            at: (0.0, 0.0),
            asked_on: None,
            wheel: Wheel::default(),
            has_shift: false,
        });
        self.watch_rest();
    }

    pub(super) fn dismiss_seat(&mut self, id: u32) {
        let Some(index) = self.seats.iter().position(|it| it.id == id) else { return };
        let seat = self.seats.remove(index);
        if let Some(over) = seat.over {
            self.lose_grip(over);
        }
        self.rest = None;
        self.watch_rest();
    }

    /// If that stage was the one with the pointer and the button was down, it no longer is.
    pub(super) fn lose_grip(&mut self, number: Number) {
        if self.grabbed.take_if(|it| *it == number).is_some() {
            self.tell(Event::Release);
        }
    }

    fn has_menu_on(&self, number: Number) -> bool {
        self.menu.as_ref().is_some_and(|it| it.has(number))
    }

    // ── The pointer ──────────────────────────────────────────────────────────

    /// It is there now. Of several movements in a row only the last one matters.
    fn point(&mut self, seat: usize, at: (f64, f64)) {
        self.seats[seat].at = at;
        let Some(over) = self.seats[seat].over else { return };
        if let Some(menu) = self.menu.as_ref().filter(|it| it.has(over)) {
            self.moved = Some(Event::Panel(PanelEvent::Move(menu.pixel_at(over, at))));
            return;
        }
        // One where it lived until now has nothing to say.
        let is_it = |stage: &Stage| stage.number == over;
        let home = self.home().filter(|it| it.stage.as_ref().is_some_and(is_it));
        if let Some(home) = home {
            let global = (home.at.0 as f64 + at.0, home.at.1 as f64 + at.1);
            let hand_on = self.monitor_at(global).unwrap_or(home).id;
            self.hand_on = Some(hand_on);
            self.moved = Some(Event::Move(at.0, at.1));
        }
    }

    fn press(&mut self, seat: usize, button: u32, is_down: bool) {
        let Some(over) = self.seats[seat].over else { return };
        if self.has_menu_on(over) {
            if is_down {
                self.press_on_menu(seat, over, button);
            }
            return;
        }
        match (button, is_down) {
            (LEFT_BUTTON, true) => {
                self.grabbed = Some(over);
                let (x, y) = self.seats[seat].at;
                self.tell(Event::Press(x, y));
            }
            (LEFT_BUTTON, false) => self.lose_grip(over),
            (RIGHT_BUTTON, true) => self.seats[seat].asked_on = Some(over),
            // It may have gone down over the menu, to close it.
            (RIGHT_BUTTON, false) if self.seats[seat].asked_on.take() == Some(over) => {
                self.tell(Event::AskMenu);
            }
            _ => {}
        }
    }

    fn press_on_menu(&mut self, seat: usize, over: Number, button: u32) {
        let at = self.seats[seat].at;
        let pixel = self.menu.as_ref().and_then(|it| it.pixel_at(over, at));
        if pixel.is_none() {
            self.tell(Event::Panel(PanelEvent::Left));
        } else if button == LEFT_BUTTON {
            self.tell(Event::Panel(PanelEvent::Move(pixel)));
            self.tell(Event::Panel(PanelEvent::Click));
        }
    }
}

// ── What the compositor tells ────────────────────────────────────────────────

impl Dispatch<WlSeat, u32> for State {
    fn event(
        state: &mut Self,
        it: &WlSeat,
        event: wl_seat::Event,
        id: &u32,
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(has) } = event else {
            return;
        };
        let Some(seat) = state.seats.iter_mut().find(|it| it.id == *id) else { return };
        if !has.contains(Capability::Keyboard) {
            seat.keyboard.take().iter().for_each(let_go_of);
        } else if seat.keyboard.is_none() {
            seat.keyboard = Some(it.get_keyboard(handle, *id));
        }
        if !has.contains(Capability::Pointer) {
            seat.pointer = None;
            if let Some(over) = seat.over.take() {
                state.lose_grip(over);
            }
        } else if seat.pointer.is_none() {
            let pointer = it.get_pointer(handle, *id);
            let cursors = state.kit.cursors.as_ref();
            let shapes = cursors.map(|it| it.get_pointer(&pointer, handle, ()));
            seat.pointer = Some(Pointer { pointer, shapes });
        }
    }
}

impl State {
    fn come_in(&mut self, seat: usize, over: Option<Number>, serial: u32) {
        let is_menu = over.is_some_and(|it| self.has_menu_on(it));
        // The hand says that it can be grabbed.
        let shape = if is_menu { Shape::Default } else { Shape::Pointer };
        let seat = &mut self.seats[seat];
        seat.over = over;
        if let Some(shapes) = seat.pointer.as_ref().and_then(|it| it.shapes.as_ref()) {
            shapes.set_shape(serial, shape);
        }
    }

    fn go_out(&mut self, seat: usize) {
        let Some(over) = self.seats[seat].over.take() else { return };
        self.seats[seat].asked_on = None;
        if self.has_menu_on(over) {
            self.moved = Some(Event::Panel(PanelEvent::Move(None)));
        }
        // It does not go out with the button down, unless something has taken it away.
        self.lose_grip(over);
    }

    fn turn_wheel(&mut self, seat: usize) {
        let notches = std::mem::take(&mut self.seats[seat].wheel).notches();
        let is_menu = self.seats[seat].over.is_some_and(|it| self.has_menu_on(it));
        if is_menu && notches != 0.0 {
            self.tell(Event::Panel(PanelEvent::Wheel(notches)));
        }
    }
}

impl Dispatch<WlPointer, u32> for State {
    fn event(
        state: &mut Self,
        pointer: &WlPointer,
        event: wl_pointer::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(seat) = state.seats.iter().position(|it| it.id == *id) else { return };
        let wheel = &mut state.seats[seat].wheel;
        const DOWN: WEnum<Axis> = WEnum::Value(Axis::VerticalScroll);
        match event {
            wl_pointer::Event::Enter { serial, surface, surface_x, surface_y } => {
                let over = state.number_of(&surface);
                state.come_in(seat, over, serial);
                state.point(seat, (surface_x, surface_y));
            }
            wl_pointer::Event::Leave { .. } => state.go_out(seat),
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                state.point(seat, (surface_x, surface_y));
            }
            wl_pointer::Event::Button { button, state: WEnum::Value(how), .. } => {
                state.press(seat, button, how == ButtonState::Pressed);
            }
            wl_pointer::Event::AxisValue120 { axis: DOWN, value120 } => {
                wheel.fine += value120 as f32;
            }
            wl_pointer::Event::AxisDiscrete { axis: DOWN, discrete } => {
                wheel.steps += discrete as f32;
            }
            wl_pointer::Event::Axis { axis: DOWN, value, .. } => {
                wheel.length += value as f32;
                if pointer.version() < HAS_FRAMES {
                    state.turn_wheel(seat);
                }
            }
            wl_pointer::Event::Frame => state.turn_wheel(seat),
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, u32> for State {
    fn event(
        state: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Only the menu takes the keyboard.
        let Some(seat) = state.seats.iter_mut().find(|it| it.id == *id) else { return };
        match event {
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => {
                seat.has_shift = mods_depressed & SHIFT != 0;
            }
            wl_keyboard::Event::Key { key, state: WEnum::Value(KeyState::Pressed), .. } => {
                if let Some(key) = key_of(key, seat.has_shift) {
                    state.tell(Event::Panel(PanelEvent::Key(key)));
                }
            }
            wl_keyboard::Event::Leave { surface, .. } => {
                if state.number_of(&surface).is_some_and(|it| state.has_menu_on(it)) {
                    state.tell(Event::Panel(PanelEvent::Left));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_goes_back_with_shift() {
        assert_eq!(key_of(15, false), Some(Key::Next));
        assert_eq!(key_of(15, true), Some(Key::Previous));
        assert_eq!(key_of(108, true), Some(Key::Next), "an arrow goes its way");
        assert_eq!(key_of(30, false), None);
    }

    #[test]
    fn a_turn_of_the_wheel_counts_once_however_it_is_told() {
        let of = |fine, steps, length| Wheel { fine, steps, length }.notches();
        assert_eq!(of(120.0, 0.0, 15.0), -1.0);
        assert_eq!(of(0.0, -2.0, -30.0), 2.0);
        assert_eq!(of(0.0, 0.0, 7.5), -0.5, "a touchpad knows no notches");
        assert_eq!(of(-60.0, 0.0, -7.5), 0.5, "half a notch of a fine wheel");
        assert_eq!(of(0.0, 0.0, 0.0), 0.0);
    }
}
