//! The pet: what it looks like and where it should be, and bringing every monitor up to date with it.

use super::grid::{area, bounds, is_empty, meet, resized, resized_drawing, Grid};
use super::monitors::Monitor;
use super::sheets::Sheets;
use super::stage::{Role, Shown};
use super::State;
use crate::drawing::Drawing;
use crate::geometry::Rect;
use crate::Fallible;
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer, zwlr_layer_surface_v1::KeyboardInteractivity,
};

pub(super) struct Pet {
    /// The name of the monitor where it lives, if it is out. If the monitor goes away and comes back, there
    /// it still is.
    pub home: Option<String>,
    pub is_shown: bool,
    pub layer: Layer,
    is_held: bool,
    drawing: Drawing,
    /// Changes with each drawing.
    number: u64,
    /// How large its picture and its patch are, in points.
    picture: (f64, f64),
    patch: (f64, f64),
    /// Where their corners are, in points from the one of its monitor, once it has been put somewhere.
    spots: Option<((f64, f64), (f64, f64))>,
    sheets: Sheets,
}

/// Where the drawing goes on a monitor, how much of it is inside, in its pixels, and how much larger it is
/// there than at home.
struct Part {
    at: (i32, i32),
    seen: Rect,
    by: f64,
    is_home: bool,
}

fn whole((x, y): (f64, f64)) -> (i32, i32) {
    (x.round() as i32, y.round() as i32)
}

impl Pet {
    pub fn new() -> Self {
        Self {
            home: None,
            is_shown: false,
            layer: Layer::Top,
            is_held: false,
            drawing: Drawing::new(),
            number: 0,
            picture: (0.0, 0.0),
            patch: (0.0, 0.0),
            spots: None,
            sheets: Sheets::default(),
        }
    }

    /// Comes out on that monitor, still with nothing to be seen.
    pub fn enter(&mut self, home: &str, picture: (f64, f64), patch: (f64, f64)) {
        self.leave();
        (self.home, self.picture, self.patch) = (Some(home.into()), picture, patch);
    }

    /// It may be back at once, on the same stage: what there is on it stays until the next flush.
    pub fn leave(&mut self) {
        (self.home, self.is_shown, self.spots) = (None, false, None);
        self.paint(&Drawing::new());
    }

    pub fn paint(&mut self, drawing: &Drawing) {
        self.drawing.clone_from(drawing);
        self.number += 1;
    }

    pub fn place(&mut self, picture: (f64, f64), patch: (f64, f64), is_held: bool) {
        (self.spots, self.is_held) = (Some((picture, patch)), is_held);
    }

    /// Where its patch is, in points from the corner of its monitor, and how large.
    pub fn patch(&self) -> ((f64, f64), (f64, f64)) {
        (self.spots.map_or((0.0, 0.0), |(_, patch)| patch), self.patch)
    }

    /// The part of its stage that takes the pointer.
    fn grip(&self) -> Rect {
        let (at, size) = self.patch();
        let ((left, top), (width, height)) = (whole(at), whole(size));
        area(left, top, width, height)
    }

    pub fn role(&self) -> Role {
        Role {
            name: "desk-buddy",
            layer: self.layer,
            keyboard: KeyboardInteractivity::None,
            takes_pointer: false,
        }
    }

    /// What there is to see on a monitor, if it is out: at home, and while you hold it on all of them.
    fn part_on(&self, monitor: &Monitor, home: &Monitor) -> Option<Part> {
        let (picture, _) = self.spots.filter(|_| self.is_shown)?;
        let is_home = monitor.id == home.id;
        if !is_home && !self.is_held {
            return None;
        }
        let (x, y) = whole(picture);
        let at = (x + home.at.0 - monitor.at.0, y + home.at.1 - monitor.at.1);
        let (here, there) = (Grid::new(monitor.scale()), Grid::new(home.scale()));
        let sheet = whole(self.picture);
        let sheet = area(0, 0, there.to_pixels(sheet.0), there.to_pixels(sheet.1));
        let by = here.scale as f64 / there.scale as f64;
        let drawn = resized(meet(bounds(&self.drawing), sheet), by);
        let (left, top) = (here.to_pixels(at.0), here.to_pixels(at.1));
        let (width, height) = monitor.room();
        let room = area(-left, -top, here.to_pixels(width), here.to_pixels(height));
        Some(Part { at, seen: meet(drawn, room), by, is_home })
    }
}

impl State {
    /// The monitor where the pet lives, if it is there.
    pub(super) fn home(&self) -> Option<&Monitor> {
        let name = self.pet.home.as_deref()?;
        self.monitors.iter().find(|it| it.name == name && it.is_ready())
    }

    /// Brings every monitor up to date with the pet.
    pub(super) fn put_pet(&mut self) -> Fallible {
        for index in 0..self.monitors.len() {
            let monitor = &self.monitors[index];
            let part = self.home().and_then(|home| self.pet.part_on(monitor, home));
            match part.filter(|it| it.is_home || !is_empty(it.seen)) {
                Some(part) => self.put_on(index, &part)?,
                None if self.has_to_stay(index) => {
                    let (at, seen) = ((0, 0), Rect::default());
                    self.put_on(index, &Part { at, seen, by: 1.0, is_home: false })?;
                }
                // Another one takes its place, out of sight, to know how much room there is.
                None => drop(self.monitors[index].stage.take_if(|it| it.is_laid())),
            }
        }
        if self.pet.home.is_none() {
            self.pet.sheets = Sheets::default();
        }
        self.make_stages();
        Ok(())
    }

    /// Whether a stage has to go on being there, although nothing is seen on it: the one with the pointer for
    /// as long as the button is down, and all of them while the menu is over them, as a new one would go over
    /// the menu.
    fn has_to_stay(&self, index: usize) -> bool {
        let stage = self.monitors[index].stage.as_ref().filter(|it| it.is_laid());
        stage.is_some_and(|it| self.menu.is_some() || self.grabbed == Some(it.number))
    }

    /// Brings one monitor up to date.
    fn put_on(&mut self, index: usize, part: &Part) -> Fallible {
        let grid = Grid::new(self.monitors[index].scale());
        let is_under_menu = self.menu.is_some();
        let Self { monitors, kit, pet, .. } = self;
        let Some(stage) = &mut monitors[index].stage else { return Ok(()) };
        if !stage.lay(&kit.pixel) {
            return Ok(());
        }
        // On its way up it would go over the menu as well.
        if !is_under_menu {
            stage.rise(pet.layer);
        }
        let seen = part.seen;
        let wide = grid.widen(seen);
        let shown = Some(Shown { number: pet.number, seen, scale: grid.scale });
        if stage.shown != shown && is_empty(seen) {
            stage.send(None, grid);
        } else if stage.shown != shown {
            let size = (wide.width(), wide.height());
            let clip =
                area(seen.left - wide.left, seen.top - wide.top, seen.width(), seen.height());
            let other = (part.by != 1.0).then(|| resized_drawing(&pet.drawing, part.by));
            let drawing = other.as_ref().unwrap_or(&pet.drawing);
            let picture = pet.sheets.paint((&kit.shm, &kit.handle), size, |mut canvas| {
                canvas.draw(drawing, -wide.left, -wide.top, clip, 1.0);
            })?;
            stage.send(Some((&picture, size)), grid);
        }
        stage.shown = shown;
        let to = |at: i32, edge: i32| grid.off_halves(at + grid.to_points(edge));
        stage.place((to(part.at.0, wide.left), to(part.at.1, wide.top)));
        stage.open_to(if part.is_home { pet.grip() } else { Rect::default() }, kit);
        stage.finish(part.is_home, &kit.handle);
        Ok(())
    }
}
