//! The connection with the X server, and what every window here needs from it.

use crate::Fallible;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::cursor::Handle as Cursors;
use x11rb::errors::ReplyError;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::shape::ConnectionExt as _;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xproto::*;
use x11rb::protocol::ErrorKind;
use x11rb::resource_manager;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// What the windows are told apart by: the instance and the class.
const CLASS: &[u8] = b"desk-buddy\0desk-buddy\0";
const TITLE: &[u8] = b"Desk Buddy";
/// The masks of red, green and blue in 0xRRGGBB.
const RGB: (u32, u32, u32) = (0xFF_0000, 0xFF00, 0xFF);
/// How much of a property is read, in groups of four bytes.
const LONGEST: u32 = 1024;

x11rb::atom_manager! {
    pub(super) Atoms: AtomsCookie {
        UTF8_STRING,
        WM_DELETE_WINDOW,
        WM_PROTOCOLS,
        _MOTIF_WM_HINTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_CURRENT_DESKTOP,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_DND,
        _NET_WORKAREA,
    }
}

pub(super) struct Link {
    pub conn: RustConnection,
    pub root: Window,
    pub atoms: Atoms,
    pub look: Look,
    /// To paint with, on anything that looks like that.
    pub gc: Gcontext,
    /// The hand that says that something can be grabbed.
    pub hand: Cursor,
    /// The server is a part of a Wayland compositor, and it only knows about its own windows.
    pub is_nested: bool,
    /// Whoever owns this one puts the windows together, with what is see-through in them.
    compositing: Atom,
    pub is_see_through: bool,
    /// When you last did something, as the server counts it.
    pub time: Timestamp,
}

/// The kind of window: see-through, if there is one.
pub(super) struct Look {
    visual: Visualid,
    pub depth: u8,
    colors: Colormap,
    has_alpha: bool,
}

impl Look {
    fn find(conn: &RustConnection, screen: &Screen) -> Fallible<Self> {
        let all =
            || screen.allowed_depths.iter().flat_map(|it| it.visuals.iter().map(|v| (it.depth, v)));
        let is_plain = |it: &Visualtype| {
            it.class == VisualClass::TRUE_COLOR && (it.red_mask, it.green_mask, it.blue_mask) == RGB
        };
        let (depth, visual) = all()
            .find(|(depth, visual)| *depth == 32 && is_plain(visual))
            .or_else(|| all().find(|(depth, visual)| *depth == 24 && is_plain(visual)))
            .ok_or("this screen has too few colours")?;
        let formats = &conn.setup().pixmap_formats;
        let is_whole = formats.iter().any(|it| it.depth == depth && it.bits_per_pixel == 32);
        let is_same_order = (conn.setup().image_byte_order == ImageOrder::LSB_FIRST)
            == cfg!(target_endian = "little");
        if !is_whole || !is_same_order {
            return Err("the pixels of this screen are of another kind".into());
        }
        let colors = conn.generate_id()?;
        conn.create_colormap(ColormapAlloc::NONE, colors, screen.root, visual.visual_id)?;
        Ok(Self { visual: visual.visual_id, depth, colors, has_alpha: depth == 32 })
    }
}

impl Link {
    pub fn open() -> Fallible<Self> {
        let (conn, number) = RustConnection::connect(None)?;
        let screen = conn.setup().roots.get(number).ok_or("there is no such screen")?.clone();
        let root = screen.root;
        conn.shape_query_version()?.reply()?;
        conn.xfixes_query_version(5, 0)?.reply()?;
        let atoms = Atoms::new(&conn)?.reply()?;
        let name = format!("_NET_WM_CM_S{number}");
        let compositing = conn.intern_atom(false, name.as_bytes())?.reply()?.atom;
        let look = Look::find(&conn, &screen)?;
        let about = resource_manager::new_from_default(&conn)?;
        let hand = Cursors::new(&conn, number, &about)?.reply()?.load_cursor(&conn, "pointer")?;
        let gc = new_brush(&conn, root, look.depth)?;
        let is_nested = is_nested(&conn, root)?;
        let mut link = Self {
            conn,
            root,
            atoms,
            look,
            gc,
            hand,
            is_nested,
            compositing,
            is_see_through: false,
            time: x11rb::CURRENT_TIME,
        };
        link.listen()?;
        link.is_see_through = link.has_compositing()?;
        Ok(link)
    }

    /// What it wants to be told of the desktop. Of its windows, each one says it.
    fn listen(&self) -> Fallible {
        let aux = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        self.conn.change_window_attributes(self.root, &aux)?;
        if self.conn.extension_information(randr::X11_EXTENSION_NAME)?.is_some() {
            let wanted = randr::NotifyMask::SCREEN_CHANGE | randr::NotifyMask::CRTC_CHANGE;
            self.conn.randr_select_input(self.root, wanted)?;
        }
        let wanted = SelectionEventMask::SET_SELECTION_OWNER
            | SelectionEventMask::SELECTION_WINDOW_DESTROY
            | SelectionEventMask::SELECTION_CLIENT_CLOSE;
        self.conn.xfixes_select_selection_input(self.root, self.compositing, wanted)?;
        Ok(())
    }

    /// Whether what is see-through in a window is seen as such.
    pub fn has_compositing(&self) -> Fallible<bool> {
        let owner = self.conn.get_selection_owner(self.compositing)?.reply()?.owner;
        Ok(self.look.has_alpha && (self.is_nested || owner != x11rb::NONE))
    }

    // ── Windows ──────────────────────────────────────────────────────────────

    /// One to paint on. `aux` may already have something in it.
    pub fn new_window(&self, at: &Rectangle, aux: CreateWindowAux) -> Fallible<Window> {
        let window = self.conn.generate_id()?;
        let aux = aux.background_pixel(0).border_pixel(0).colormap(self.look.colors);
        self.conn.create_window(
            self.look.depth,
            window,
            self.root,
            at.x,
            at.y,
            at.width.max(1),
            at.height.max(1),
            0,
            WindowClass::INPUT_OUTPUT,
            self.look.visual,
            &aux,
        )?;
        self.introduce(window)?;
        Ok(window)
    }

    /// One that only takes the pointer. It cannot even be painted, so it is never seen.
    pub fn new_glass(&self, aux: &CreateWindowAux) -> Fallible<Window> {
        let window = self.conn.generate_id()?;
        let class = WindowClass::INPUT_ONLY;
        self.conn.create_window(0, window, self.root, 0, 0, 1, 1, 0, class, 0, aux)?;
        self.introduce(window)?;
        Ok(window)
    }

    /// Says whose it is to whoever may care.
    fn introduce(&self, window: Window) -> Fallible {
        let (conn, atoms, mode) = (&self.conn, &self.atoms, PropMode::REPLACE);
        conn.change_property8(mode, window, atoms._NET_WM_NAME, atoms.UTF8_STRING, TITLE)?;
        conn.change_property8(mode, window, AtomEnum::WM_NAME, AtomEnum::STRING, TITLE)?;
        conn.change_property8(mode, window, AtomEnum::WM_CLASS, AtomEnum::STRING, CLASS)?;
        Ok(())
    }

    pub fn set_atoms(&self, window: Window, property: Atom, atoms: &[Atom]) -> Fallible {
        self.conn.change_property32(PropMode::REPLACE, window, property, AtomEnum::ATOM, atoms)?;
        Ok(())
    }

    // ── What others say ──────────────────────────────────────────────────────

    /// The numbers of a property. None of them, if it has not got it or it is of another kind.
    pub fn numbers(&self, window: Window, name: Atom, kind: AtomEnum) -> Fallible<Vec<u32>> {
        let asked = self.conn.get_property(false, window, name, kind, 0, LONGEST)?;
        Ok(asked.reply()?.value32().map(Iterator::collect).unwrap_or_default())
    }

    /// Where its corner is on the desktop.
    pub fn corner(&self, window: Window) -> Fallible<(i32, i32)> {
        let it = self.conn.translate_coordinates(window, self.root, 0, 0)?.reply()?;
        Ok((it.dst_x.into(), it.dst_y.into()))
    }
}

fn new_brush(conn: &RustConnection, root: Window, depth: u8) -> Fallible<Gcontext> {
    let (gc, model) = (conn.generate_id()?, conn.generate_id()?);
    conn.create_pixmap(depth, model, root, 1, 1)?;
    conn.create_gc(gc, model, &CreateGCAux::new().foreground(0).graphics_exposures(0))?;
    conn.free_pixmap(model)?;
    Ok(gc)
}

/// The older ones only give themselves away by the names of their monitors.
fn is_nested(conn: &RustConnection, root: Window) -> Fallible<bool> {
    if conn.query_extension(b"XWAYLAND")?.reply()?.present {
        return Ok(true);
    }
    if conn.extension_information(randr::X11_EXTENSION_NAME)?.is_none() {
        return Ok(false);
    }
    let Ok(all) = conn.randr_get_screen_resources_current(root)?.reply() else {
        return Ok(false);
    };
    let Some(first) = all.outputs.first() else { return Ok(false) };
    let about = conn.randr_get_output_info(*first, all.config_timestamp)?.reply();
    Ok(about.is_ok_and(|it| it.name.starts_with(b"XWAYLAND")))
}

/// Whether an error is only that a window is not there any more, or not yet: those of others come and go.
pub(super) fn is_about_time(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::Window | ErrorKind::Drawable | ErrorKind::Match)
}

/// Whatever goes wrong with a window is not the end of anything. If it is the connection that is gone, the
/// next one to use it will say so.
pub(super) fn or_log(what: &str, done: Fallible) {
    let Err(error) = done else { return };
    let is_known = matches!(error.downcast_ref::<ReplyError>(),
        Some(ReplyError::X11Error(it)) if is_about_time(it.error_kind));
    if !is_known {
        crate::log(&format!("{what}: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_vanishes_is_no_news() {
        assert!(is_about_time(ErrorKind::Window) && is_about_time(ErrorKind::Match));
        assert!(!is_about_time(ErrorKind::Access) && !is_about_time(ErrorKind::Value));
    }
}
