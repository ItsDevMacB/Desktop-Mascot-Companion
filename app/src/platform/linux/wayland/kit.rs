//! What the compositor offers, and everything of it that never answers.

use super::sheets::pixel;
use super::State;
use crate::Fallible;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_region::WlRegion, wl_shm::WlShm,
    wl_shm_pool::WlShmPool, wl_subcompositor::WlSubcompositor, wl_subsurface::WlSubsurface,
    wl_surface::WlSurface,
};
use wayland_client::{delegate_noop, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::WpCursorShapeDeviceV1,
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;

/// What everything on the screen is made with.
pub(super) struct Kit {
    pub handle: QueueHandle<State>,
    pub compositor: WlCompositor,
    pub subcompositor: WlSubcompositor,
    pub shm: WlShm,
    pub shell: ZwlrLayerShellV1,
    pub viewporter: WpViewporter,
    pub fractions: Option<WpFractionalScaleManagerV1>,
    pub cursors: Option<WpCursorShapeManagerV1>,
    pub places: Option<ZxdgOutputManagerV1>,
    pub idleness: Option<ExtIdleNotifierV1>,
    /// A see-through one, to be stretched.
    pub pixel: WlBuffer,
}

impl Kit {
    /// It fails without the first ones, which are what the pet cannot do without.
    pub fn new(globals: &GlobalList, handle: &QueueHandle<State>) -> Fallible<Self> {
        let shell =
            globals.bind(handle, 1..=5, ()).map_err(|error| format!("layer-shell: {error}"))?;
        let viewporter =
            globals.bind(handle, 1..=1, ()).map_err(|error| format!("viewporter: {error}"))?;
        let shm: WlShm = globals.bind(handle, 1..=1, ())?;
        Ok(Self {
            shell,
            viewporter,
            compositor: globals.bind(handle, 4..=6, ())?,
            subcompositor: globals.bind(handle, 1..=1, ())?,
            pixel: pixel(&shm, handle)?,
            shm,
            fractions: globals.bind(handle, 1..=1, ()).ok(),
            cursors: globals.bind(handle, 1..=1, ()).ok(),
            places: globals.bind(handle, 2..=3, ()).ok(),
            idleness: globals.bind(handle, 1..=2, ()).ok(),
            handle: handle.clone(),
        })
    }

    /// Lets the pointer in only there. Without an area, nowhere.
    pub fn let_pointer_in(&self, surface: &WlSurface, only: Option<crate::geometry::Rect>) {
        let region = self.compositor.create_region(&self.handle, ());
        if let Some(it) = only {
            region.add(it.left, it.top, it.width(), it.height());
        }
        surface.set_input_region(Some(&region));
        region.destroy();
    }
}

delegate_noop!(State: WlCompositor);
delegate_noop!(State: WlSubcompositor);
delegate_noop!(State: WlSubsurface);
delegate_noop!(State: WlRegion);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: ignore WlShm);
// Which monitors it is on, and at what scale, comes in better ways.
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: WpViewporter);
delegate_noop!(State: WpViewport);
delegate_noop!(State: WpFractionalScaleManagerV1);
delegate_noop!(State: WpCursorShapeManagerV1);
delegate_noop!(State: WpCursorShapeDeviceV1);
delegate_noop!(State: ZxdgOutputManagerV1);
delegate_noop!(State: ZwlrLayerShellV1);
delegate_noop!(State: ExtIdleNotifierV1);
