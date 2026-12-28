//! The two windows of the pet. The patch holds still while the button is down: it is what the pointer is
//! measured against.

use super::link::Link;
use super::pane::{Pane, Sheet};
use super::shapes::{is_empty, join, meet, moved, parts, solid, without};
use crate::drawing::{Canvas, Drawing};
use crate::geometry::{Output, Rect};
use crate::Fallible;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::*;

pub(super) struct Pet {
    output: Output,
    picture: Pane,
    patch: Pane,
    sheet: Sheet,
    /// How large its picture is, and its patch, in real pixels.
    size: (i32, i32),
    patch_size: (i32, i32),
    /// As it came, and as it is shown: without anybody to mix what is half seen, only what is solid.
    drawing: Drawing,
    shown: Drawing,
    /// Where there is something painted, and where it is not yet as it is seen.
    painted: Rect,
    stale: Rect,
    goal: Option<Goal>,
    is_wanted: bool,
    pub is_pressed: bool,
    /// Where the menu is, if it is open: it does not walk over it.
    pub hole: Rect,
}

/// Where everything goes, on the desktop.
#[derive(Clone, Copy)]
struct Goal {
    picture: Rect,
    patch: Rect,
    is_held: bool,
}

fn whole((width, height): (f64, f64), scale: f64) -> (i32, i32) {
    let side = |long: f64| ((long * scale).round() as i32).max(1);
    (side(width), side(height))
}

impl Goal {
    /// Nothing of it is seen beyond its monitor, unless you have it in your hand.
    fn seen(&self, it: Rect, bounds: Rect) -> Rect {
        if self.is_held {
            it
        } else {
            meet(it, bounds)
        }
    }
}

impl Pet {
    pub fn new(
        link: &Link,
        output: &Output,
        picture: (f64, f64),
        patch: (f64, f64),
    ) -> Fallible<Self> {
        let (size, patch_size) = (whole(picture, output.scale), whole(patch, output.scale));
        let (picture, patch) = (new_picture(link, size)?, new_patch(link)?);
        Ok(Self {
            output: output.clone(),
            sheet: Sheet::new(link, picture, size)?,
            picture: Pane::new(picture),
            patch: Pane::new(patch),
            size,
            patch_size,
            drawing: Drawing::new(),
            shown: Drawing::new(),
            painted: Rect::default(),
            stale: Rect::default(),
            goal: None,
            is_wanted: false,
            is_pressed: false,
            hole: Rect::default(),
        })
    }

    pub fn discard(&self, link: &Link) -> Fallible {
        self.sheet.discard(link)?;
        link.conn.destroy_window(self.picture.window)?;
        link.conn.destroy_window(self.patch.window)?;
        Ok(())
    }

    pub fn is_patch(&self, window: Window) -> bool {
        self.patch.window == window
    }

    // ── Its picture ──────────────────────────────────────────────────────────

    pub fn paint(&mut self, link: &Link, drawing: &Drawing) -> Fallible {
        self.drawing.clone_from(drawing);
        self.repaint(link)
    }

    /// Leaves its picture ready, only where there was something or there is now. It is seen when it is put in
    /// its place.
    pub fn repaint(&mut self, link: &Link) -> Fallible {
        self.shown = if link.is_see_through { self.drawing.clone() } else { solid(&self.drawing) };
        let all = Rect { left: 0, top: 0, right: self.size.0, bottom: self.size.1 };
        let now = parts(&self.shown).fold(Rect::default(), |sum, it| join(sum, meet(it, all)));
        let area = join(std::mem::replace(&mut self.painted, now), now);
        if is_empty(&area) {
            return Ok(());
        }
        let (width, height) = (area.width(), area.height());
        let mut pixels = vec![0; (width * height) as usize];
        let mut canvas = Canvas { pixels: &mut pixels, width, height };
        let clip = canvas.all();
        canvas.draw(&self.shown, -area.left, -area.top, clip, 1.0);
        self.stale = join(self.stale, area);
        self.sheet.put(link, &area, &pixels)
    }

    // ── Its place ────────────────────────────────────────────────────────────

    pub fn place(&mut self, picture: (f64, f64), patch: (f64, f64), is_held: bool) {
        let (scale, bounds) = (self.output.scale, self.output.bounds);
        let place = |(x, y): (f64, f64), (width, height): (i32, i32)| {
            let to = |at: f64, origin: i32| (at * scale).round() as i32 + origin;
            let (left, top) = (to(x, bounds.left), to(y, bounds.top));
            Rect { left, top, right: left + width, bottom: top + height }
        };
        let (picture, patch) = (place(picture, self.size), place(patch, self.patch_size));
        self.goal = Some(Goal { picture, patch, is_held });
    }

    pub fn show(&mut self, is_shown: bool) {
        self.is_wanted = is_shown;
    }

    /// Leaves both windows as they have to be. Says whether that has taken it out of your hand.
    pub fn settle(&mut self, link: &Link) -> Fallible<bool> {
        let Some(goal) = self.goal else { return Ok(false) };
        let stale = std::mem::take(&mut self.stale);
        if !is_empty(&stale) {
            self.sheet.show(link, &stale)?;
        }
        let bounds = self.output.bounds;
        let (at, seen) = (goal.picture, goal.seen(goal.picture, bounds));
        let outline = self.outline(link, moved(seen, -at.left, -at.top), at);
        self.picture.put(link, at, outline, self.is_wanted)?;
        if self.is_pressed && self.is_wanted {
            return Ok(false);
        }
        let at = goal.seen(goal.patch, bounds);
        let outline = without(at, self.hole).map(|it| moved(it, -at.left, -at.top)).collect();
        self.patch.put(link, at, outline, self.is_wanted)?;
        Ok(std::mem::take(&mut self.is_pressed))
    }

    /// What is seen of the picture, from its corner. Where nobody takes care of what is see-through, only
    /// what is painted.
    fn outline(&self, link: &Link, seen: Rect, at: Rect) -> Vec<Rect> {
        let hole = moved(self.hole, -at.left, -at.top);
        if link.is_see_through {
            return without(seen, hole).collect();
        }
        let painted = parts(&self.shown).map(|it| meet(it, seen)).filter(|it| !is_empty(it));
        painted.flat_map(|it| without(it, hole)).collect()
    }

    pub fn raise(&self, link: &Link) -> Fallible {
        self.picture.raise(link)?;
        self.patch.raise(link)
    }

    // ── Where things are ─────────────────────────────────────────────────────

    pub fn body(&self) -> Rect {
        self.goal.map(|goal| goal.patch).unwrap_or_default()
    }

    /// The window of the patch may be only a part of it.
    pub fn on_the_patch(&self, x: f64, y: f64) -> (f64, f64) {
        let (body, window, scale) = (self.body(), self.patch.at, self.output.scale);
        let (left, top) = (window.left - body.left, window.top - body.top);
        ((x + left as f64) / scale, (y + top as f64) / scale)
    }
}

/// The pointer goes through it, and window managers leave it alone.
fn new_picture(link: &Link, (width, height): (i32, i32)) -> Fallible<Window> {
    let at = Rectangle { x: 0, y: 0, width: width as u16, height: height as u16 };
    let window = link.new_window(&at, CreateWindowAux::new().override_redirect(1))?;
    let (how, which, order) = (SO::SET, SK::INPUT, ClipOrdering::UNSORTED);
    link.conn.shape_rectangles(how, which, order, window, 0, 0, &[])?;
    mark(link, window)?;
    Ok(window)
}

fn new_patch(link: &Link) -> Fallible<Window> {
    let wanted = EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION
        | EventMask::ENTER_WINDOW;
    let aux = CreateWindowAux::new().override_redirect(1).event_mask(wanted).cursor(link.hand);
    // A Wayland compositor does not know of windows that cannot be painted. This one is, with nothing.
    let window = if link.is_nested {
        link.new_window(&Rectangle::default(), aux)?
    } else {
        link.new_glass(&aux)?
    };
    mark(link, window)?;
    Ok(window)
}

/// Something on its way across the screen: that is the kind that gets no shadow.
fn mark(link: &Link, window: Window) -> Fallible {
    let atoms = &link.atoms;
    link.set_atoms(window, atoms._NET_WM_WINDOW_TYPE, &[atoms._NET_WM_WINDOW_TYPE_DND])
}
