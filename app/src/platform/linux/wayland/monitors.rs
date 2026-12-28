//! The monitors: where they are, how much of them the panels leave free, and at what scale.
//!
//! What is free is only told to a surface that wants to take it up, so each monitor has a stage, also while
//! there is nothing to see on it: such a one is never put on the screen, and costs nothing.

use super::grid::WHOLE;
use super::kit::Kit;
use super::stage::{Number, Stage};
use super::State;
use crate::event::Event;
use crate::geometry::{Output, Rect};
use std::time::{Duration, Instant};
use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_v1::{self, ZxdgOutputV1};

/// A compositor that throws a stage out does not get another one for a while.
const SULK: Duration = Duration::from_secs(5);

pub(super) struct Monitor {
    pub id: u32,
    pub output: WlOutput,
    pub name: String,
    /// Where it is among the others, and how large, in points.
    pub at: (i32, i32),
    pub size: (i32, i32),
    /// How much of it the panels leave, once it has been told.
    room: Option<(i32, i32)>,
    pub stage: Option<Stage>,
    /// When the compositor has thrown its stage out.
    refused: Option<Instant>,
    place: Option<ZxdgOutputV1>,
    /// In pixels, before turning it.
    mode: (i32, i32),
    /// The whole one, for the compositors that know no other.
    whole_scale: u32,
    /// The real one, in 120ths, once it has been told.
    told_scale: Option<u32>,
}

/// The scale of a monitor in 120ths, out of what is known of it: its largest side in pixels and in points,
/// what the compositor has told, and the whole one. What it has told may be old, or not have come yet, and
/// what comes out of the sizes is not exact, as points are whole.
fn scale_of(pixels: i32, points: i32, told: Option<u32>, whole: u32) -> u32 {
    if pixels <= 0 || points <= 0 {
        return told.unwrap_or(whole * WHOLE).max(1);
    }
    let guess = pixels as f64 * WHOLE as f64 / points as f64;
    // As far as it can be off because of a point and a half.
    let slack = guess * 1.5 / points as f64 + 0.5;
    let is_right = |told: &u32| (*told as f64 - guess).abs() <= slack;
    told.filter(is_right).unwrap_or(guess.round() as u32).max(1)
}

impl Monitor {
    /// In 120ths.
    pub fn scale(&self) -> u32 {
        let (pixels, points) = (self.mode.0.max(self.mode.1), self.size.0.max(self.size.1));
        scale_of(pixels, points, self.told_scale, self.whole_scale)
    }

    /// The size of what is free, in points.
    pub fn room(&self) -> (i32, i32) {
        self.room.unwrap_or(self.size)
    }

    pub fn has_room(&self) -> bool {
        self.room.is_some()
    }

    pub fn is_ready(&self) -> bool {
        self.size.0 > 0 && self.size.1 > 0
    }

    fn holds(&self, (x, y): (f64, f64)) -> bool {
        let (left, top) = (self.at.0 as f64, self.at.1 as f64);
        let (right, bottom) = (left + self.size.0 as f64, top + self.size.1 as f64);
        (left..right).contains(&x) && (top..bottom).contains(&y)
    }

    /// As the others know it: what the panels leave free is all that there is.
    pub fn about(&self) -> Output {
        let (scale, room) = (self.scale() as f64 / WHOLE as f64, self.room());
        let whole = |points: i32| (points as f64 * scale).round() as i32;
        let (left, top) = self.at;
        let bounds = Rect { left, top, right: left + whole(room.0), bottom: top + whole(room.1) };
        Output {
            name: self.name.clone(),
            width: room.0 as f64,
            height: room.1 as f64,
            scale,
            taskbar: 0.0,
            bounds,
            work: bounds,
        }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stage = None;
        if let Some(place) = &self.place {
            place.destroy();
        }
        if self.output.version() >= 3 {
            self.output.release();
        }
    }
}

impl State {
    pub(super) fn greet_monitor(&mut self, registry: &WlRegistry, id: u32, version: u32) {
        let Kit { handle, places, .. } = &self.kit;
        let output: WlOutput = registry.bind(id, version.min(4), handle, id);
        let place = places.as_ref().map(|it| it.get_xdg_output(&output, handle, id));
        self.monitors.push(Monitor {
            id,
            output,
            // Until it says its own.
            name: format!("monitor-{id}"),
            at: (0, 0),
            size: (0, 0),
            room: None,
            stage: None,
            refused: None,
            place,
            mode: (0, 0),
            whole_scale: 1,
            told_scale: None,
        });
    }

    pub(super) fn dismiss_monitor(&mut self, id: u32) {
        let Some(index) = self.monitors.iter().position(|it| it.id == id) else { return };
        let monitor = self.monitors.remove(index);
        if let Some(stage) = &monitor.stage {
            self.lose_grip(stage.number);
        }
        self.count_outputs();
    }

    fn monitor(&mut self, id: u32) -> Option<&mut Monitor> {
        self.monitors.iter_mut().find(|it| it.id == id)
    }

    fn monitor_of(&mut self, number: Number) -> Option<&mut Monitor> {
        let is_it = |it: &&mut Monitor| it.stage.as_ref().is_some_and(|it| it.number == number);
        self.monitors.iter_mut().find(is_it)
    }

    /// The one where a point of the desktop is, in points.
    pub(super) fn monitor_at(&self, point: (f64, f64)) -> Option<&Monitor> {
        self.monitors.iter().find(|it| it.holds(point))
    }

    /// Takes note of the monitors as they are now, and tells if they were not like that.
    pub(super) fn count_outputs(&mut self) {
        let ready = self.monitors.iter().filter(|it| it.is_ready());
        let outputs: Vec<Output> = ready.map(Monitor::about).collect();
        if outputs != self.outputs {
            self.outputs = outputs;
            self.tell(Event::Screens);
        }
    }

    /// How much of its monitor a stage may take up.
    pub(super) fn hear_room(&mut self, number: Number, room: (i32, i32)) {
        if let Some(monitor) = self.monitor_of(number) {
            monitor.room = Some(room);
            self.count_outputs();
        }
    }

    pub(super) fn hear_scale(&mut self, number: Number, scale: u32) {
        if let Some(monitor) = self.monitor_of(number) {
            monitor.told_scale = Some(scale);
            self.count_outputs();
        }
    }

    /// The compositor has taken a stage away.
    pub(super) fn lose_stage(&mut self, number: Number) {
        if let Some(monitor) = self.monitor_of(number) {
            (monitor.stage, monitor.refused) = (None, Some(Instant::now()));
        }
        self.lose_grip(number);
        self.lose_menu(number);
    }

    /// Sees that every monitor has a stage, if only to know how much room there is.
    pub(super) fn make_stages(&mut self) {
        for index in 0..self.monitors.len() {
            let monitor = &self.monitors[index];
            let is_refused = monitor.refused.is_some_and(|at| at.elapsed() < SULK);
            if monitor.is_ready() && monitor.stage.is_none() && !is_refused {
                let stage = Stage::new(&self.kit, monitor, self.next_number, &self.pet.role());
                self.next_number += 1;
                self.monitors[index].stage = Some(stage);
            }
        }
    }
}

// ── What the compositor tells ────────────────────────────────────────────────

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global { name, interface, version } => {
                state.greet(registry, name, &interface, version);
            }
            wl_registry::Event::GlobalRemove { name } => {
                state.dismiss_monitor(name);
                state.dismiss_seat(name);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, u32> for State {
    fn event(
        state: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let has_places = state.kit.places.is_some();
        let Some(monitor) = state.monitor(*id) else { return };
        match event {
            wl_output::Event::Geometry { x, y, .. } if !has_places => monitor.at = (x, y),
            wl_output::Event::Mode { flags: WEnum::Value(flags), width, height, .. }
                if flags.contains(wl_output::Mode::Current) =>
            {
                monitor.mode = (width, height);
            }
            wl_output::Event::Scale { factor } => monitor.whole_scale = factor.max(1) as u32,
            wl_output::Event::Name { name } => monitor.name = name,
            wl_output::Event::Done => {
                if !has_places {
                    let scale = monitor.whole_scale as i32;
                    monitor.size = (monitor.mode.0 / scale, monitor.mode.1 / scale);
                }
                state.count_outputs();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZxdgOutputV1, u32> for State {
    fn event(
        state: &mut Self,
        place: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(monitor) = state.monitor(*id) else { return };
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => monitor.at = (x, y),
            zxdg_output_v1::Event::LogicalSize { width, height } => monitor.size = (width, height),
            // From the fourth version on, it is the output itself that says it.
            zxdg_output_v1::Event::Name { name } if monitor.output.version() < 4 => {
                monitor.name = name;
            }
            // From the third version on, it is the output itself that says when it is done.
            zxdg_output_v1::Event::Done if place.version() < 3 => state.count_outputs(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_is_the_one_that_was_told_if_it_makes_sense() {
        assert_eq!(scale_of(1920, 1536, Some(150), 2), 150);
        assert_eq!(scale_of(1366, 1093, Some(150), 2), 150, "points are whole");
        assert_eq!(scale_of(2560, 1707, Some(180), 2), 180);
        assert_eq!(scale_of(3840, 1920, Some(150), 2), 240, "it was at 125 % before");
    }

    #[test]
    fn without_being_told_the_scale_comes_out_of_the_sizes() {
        assert_eq!(scale_of(1920, 1536, None, 2), 150);
        assert_eq!(scale_of(0, 0, None, 2), 240);
        assert_eq!(scale_of(0, 1536, Some(150), 2), 150);
    }
}
