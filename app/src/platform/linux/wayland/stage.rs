//! A see-through surface that takes up what the panels leave free of a monitor, with a picture somewhere on
//! it.
//!
//! A program cannot move its windows on Wayland. What moves is the picture, which has a surface of its own on
//! top of one that never does. Moving the layer itself, with its margins, makes some compositors animate it
//! and all of them lay the desktop out again, and painting on one as large as the monitor takes tens of
//! megabytes. The pointer is told to the surface that stays still, so its coordinates mean the same thing all
//! along, however fast the pet is dragged.

use super::grid::{is_empty, Grid};
use super::kit::Kit;
use super::monitors::Monitor;
use super::State;
use crate::geometry::Rect;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer,
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

/// What tells one stage from another, also from those that are gone.
pub(super) type Number = u32;

/// What there is of the pet on a stage: which drawing, how much of it and at what scale.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Shown {
    pub number: u64,
    pub seen: Rect,
    pub scale: u32,
}

pub(super) struct Stage {
    pub number: Number,
    /// What there is for it, once the compositor has said so. Until then nothing can be put on it.
    pub size: Option<(i32, i32)>,
    pub waits_for_frame: bool,
    pub shown: Option<Shown>,
    surface: WlSurface,
    shell: ZwlrLayerSurfaceV1,
    view: WpViewport,
    fraction: Option<WpFractionalScaleV1>,
    picture: WlSurface,
    spot: WlSubsurface,
    picture_view: WpViewport,
    layer: Layer,
    /// How large it is on the screen. Before that, nobody sees it and it takes nothing.
    laid: Option<(i32, i32)>,
    at: Option<(i32, i32)>,
    open_to_pointer: Rect,
    /// There is something to send.
    is_changed: bool,
}

/// What sets a stage apart from the others.
pub(super) struct Role {
    /// For whoever writes rules for it in the settings of the compositor.
    pub name: &'static str,
    pub layer: Layer,
    pub keyboard: KeyboardInteractivity,
    /// All of it, or nothing until it is told what.
    pub takes_pointer: bool,
}

impl Stage {
    pub fn new(kit: &Kit, monitor: &Monitor, number: Number, role: &Role) -> Self {
        let handle = &kit.handle;
        let surface = kit.compositor.create_surface(handle, ());
        let (on, name) = (Some(&monitor.output), role.name.into());
        let shell = kit.shell.get_layer_surface(&surface, on, role.layer, name, handle, number);
        shell.set_anchor(Anchor::all());
        shell.set_exclusive_zone(0);
        shell.set_keyboard_interactivity(role.keyboard);
        let view = kit.viewporter.get_viewport(&surface, handle, ());
        let fractions = kit.fractions.as_ref();
        let fraction = fractions.map(|it| it.get_fractional_scale(&surface, handle, number));
        let picture = kit.compositor.create_surface(handle, ());
        let spot = kit.subcompositor.get_subsurface(&picture, &surface, handle, ());
        let picture_view = kit.viewporter.get_viewport(&picture, handle, ());
        kit.let_pointer_in(&picture, None);
        if !role.takes_pointer {
            kit.let_pointer_in(&surface, None);
        }
        // With nothing on it yet: first the compositor has to say how large it is.
        surface.commit();
        Self {
            number,
            size: None,
            waits_for_frame: false,
            shown: None,
            surface,
            shell,
            view,
            fraction,
            picture,
            spot,
            picture_view,
            layer: role.layer,
            laid: None,
            at: None,
            open_to_pointer: Rect::default(),
            is_changed: false,
        }
    }

    pub fn is(&self, surface: &WlSurface) -> bool {
        self.surface == *surface
    }

    pub fn is_laid(&self) -> bool {
        self.laid.is_some()
    }

    /// Puts it on the screen, or makes it as large as there is room for by now. Says whether it is there.
    pub fn lay(&mut self, pixel: &WlBuffer) -> bool {
        let Some((width, height)) = self.size else { return false };
        if self.laid != self.size {
            if self.laid.is_none() {
                self.surface.attach(Some(pixel), 0, 0);
                self.surface.damage_buffer(0, 0, 1, 1);
            }
            self.view.set_destination(width, height);
            (self.laid, self.is_changed) = (self.size, true);
        }
        true
    }

    /// Changes what is on it: a picture of so many pixels, or nothing.
    pub fn send(&mut self, picture: Option<(&WlBuffer, (i32, i32))>, grid: Grid) {
        match picture {
            Some((buffer, (width, height))) => {
                self.picture.attach(Some(buffer), 0, 0);
                self.picture.damage_buffer(0, 0, width, height);
                self.picture_view.set_destination(grid.to_points(width), grid.to_points(height));
            }
            None => self.picture.attach(None, 0, 0),
        }
        // It waits for the surface under it, and both come out at the same time.
        self.picture.commit();
        self.is_changed = true;
    }

    /// Where its picture goes, in points.
    pub fn place(&mut self, at: (i32, i32)) {
        if self.at.replace(at) != Some(at) {
            self.spot.set_position(at.0, at.1);
            self.is_changed = true;
        }
    }

    /// Takes the pointer only there.
    pub fn open_to(&mut self, area: Rect, kit: &Kit) {
        if self.open_to_pointer != area {
            self.open_to_pointer = area;
            kit.let_pointer_in(&self.surface, Some(area).filter(|it| !is_empty(*it)));
            self.is_changed = true;
        }
    }

    pub fn rise(&mut self, layer: Layer) {
        if self.layer != layer && self.shell.version() >= 2 {
            self.layer = layer;
            self.shell.set_layer(layer);
            self.is_changed = true;
        }
    }

    /// Sends whatever has changed, all at once. It may ask to be told when the display is done with it.
    pub fn finish(&mut self, wants_frame: bool, handle: &QueueHandle<State>) {
        if !std::mem::replace(&mut self.is_changed, false) {
            return;
        }
        if wants_frame && !self.waits_for_frame {
            self.waits_for_frame = true;
            self.surface.frame(handle, self.number);
        }
        self.surface.commit();
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.picture_view.destroy();
        self.spot.destroy();
        self.picture.destroy();
        if let Some(fraction) = &self.fraction {
            fraction.destroy();
        }
        self.view.destroy();
        self.shell.destroy();
        self.surface.destroy();
    }
}

// ── What the compositor tells ────────────────────────────────────────────────

impl State {
    /// One of all of those that there are, those of the menu included.
    fn stage(&mut self, number: Number) -> Option<&mut Stage> {
        let of_pet = self.monitors.iter_mut().filter_map(|it| it.stage.as_mut());
        let of_menu = self.menu.iter_mut().flat_map(|it| it.stages_mut());
        of_pet.chain(of_menu).find(|it| it.number == number)
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, Number> for State {
    fn event(
        state: &mut Self,
        shell: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        number: &Number,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                shell.ack_configure(serial);
                // A zero is for it to choose, which should not happen with both edges taken.
                let size = (i32::try_from(width).unwrap_or(0), i32::try_from(height).unwrap_or(0));
                if size.0 > 0 && size.1 > 0 {
                    if let Some(stage) = state.stage(*number) {
                        stage.size = Some(size);
                    }
                    state.hear_room(*number, size);
                }
            }
            // Its monitor is gone, or somebody wants it out of there.
            zwlr_layer_surface_v1::Event::Closed => state.lose_stage(*number),
            _ => {}
        }
    }
}

impl Dispatch<WpFractionalScaleV1, Number> for State {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        number: &Number,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            state.hear_scale(*number, scale);
        }
    }
}

impl Dispatch<WlCallback, Number> for State {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        number: &Number,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            if let Some(stage) = state.stage(*number) {
                stage.waits_for_frame = false;
            }
        }
    }
}
