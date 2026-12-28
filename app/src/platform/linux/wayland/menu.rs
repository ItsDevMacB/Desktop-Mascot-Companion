//! The menu: a stage of its own over the one of the pet, which takes the pointer and the keyboard for as long
//! as it is open. The other monitors have one as well, with nothing on it, for a click there to close it too.

use super::grid::{area, Grid};
use super::sheets::Sheets;
use super::stage::{Number, Role, Stage};
use super::State;
use crate::event::{Event, PanelEvent};
use crate::geometry::{Output, Rect};
use crate::platform::linux::paint::Picture;
use crate::Fallible;
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer, zwlr_layer_surface_v1::KeyboardInteractivity,
};

pub(super) struct Menu {
    /// Only when it is shown does it go to the screen.
    pub is_shown: bool,
    pub stage: Stage,
    pub around: Vec<Stage>,
    sheets: Sheets,
    grid: Grid,
    scale: f64,
    /// Its corner, in points from the one of its stage, and its size in pixels.
    at: (i32, i32),
    size: (i32, i32),
}

/// From a point of the stage to a pixel of a menu with its corner at `at`, if it is inside.
fn pixel_in(
    at: (i32, i32),
    size: (i32, i32),
    scale: f64,
    (x, y): (f64, f64),
) -> Option<(i32, i32)> {
    let to = |point: f64, corner: i32| ((point - corner as f64) * scale).floor() as i32;
    let (x, y) = (to(x, at.0), to(y, at.1));
    ((0..size.0).contains(&x) && (0..size.1).contains(&y)).then_some((x, y))
}

impl Menu {
    pub fn stages(&self) -> impl Iterator<Item = &Stage> {
        std::iter::once(&self.stage).chain(&self.around)
    }

    pub fn stages_mut(&mut self) -> impl Iterator<Item = &mut Stage> {
        std::iter::once(&mut self.stage).chain(&mut self.around)
    }

    pub fn has(&self, number: Number) -> bool {
        self.stages().any(|it| it.number == number)
    }

    /// The pixel of the menu under a point of one of its stages, if there is any.
    pub fn pixel_at(&self, number: Number, point: (f64, f64)) -> Option<(i32, i32)> {
        let is_there = self.stage.number == number;
        is_there.then(|| pixel_in(self.at, self.size, self.scale, point)).flatten()
    }
}

impl State {
    /// `place` is in the terms of `Output::bounds`: its corner in points, and what is from there on in pixels.
    pub(super) fn open_menu(&mut self, on: &Output, place: Rect) -> Fallible {
        let monitor = self.monitors.iter().find(|it| it.name == on.name);
        let monitor = monitor.ok_or("the monitor of the menu is gone")?;
        let role = |keyboard| Role {
            name: "desk-buddy-menu",
            layer: Layer::Overlay,
            keyboard,
            takes_pointer: true,
        };
        let mut numbers = self.next_number..;
        let mut stage = |monitor, keyboard| {
            let number = numbers.next().unwrap_or_default();
            Stage::new(&self.kit, monitor, number, &role(keyboard))
        };
        let grid = Grid::new(monitor.scale());
        let to = |pixels: i32| grid.off_halves((pixels as f64 / on.scale).round() as i32);
        let menu = Menu {
            is_shown: false,
            stage: stage(monitor, KeyboardInteractivity::Exclusive),
            around: {
                let others = self.monitors.iter().filter(|it| it.id != monitor.id && it.is_ready());
                others.map(|it| stage(it, KeyboardInteractivity::None)).collect()
            },
            sheets: Sheets::default(),
            grid,
            scale: on.scale,
            at: (to(place.left - on.bounds.left), to(place.top - on.bounds.top)),
            size: (place.width(), place.height()),
        };
        self.next_number = numbers.start;
        self.menu = Some(menu);
        Ok(())
    }

    pub(super) fn send_menu(&mut self, picture: &Picture) -> Fallible {
        let Self { menu: Some(menu), kit, .. } = self else { return Ok(()) };
        let wide = menu.grid.widen(area(0, 0, picture.width, picture.height));
        let size = (wide.width(), wide.height());
        let buffer = menu.sheets.paint((&kit.shm, &kit.handle), size, |canvas| {
            let across = picture.width as usize;
            let lines = canvas.pixels.chunks_exact_mut(size.0 as usize);
            for (line, from) in lines.zip(picture.pixels().chunks_exact(across)) {
                line[..across].copy_from_slice(from);
            }
        })?;
        menu.stage.send(Some((&buffer, size)), menu.grid);
        menu.stage.place(menu.at);
        Ok(())
    }

    /// Brings the screen up to date with it.
    pub(super) fn put_menu(&mut self) {
        let Self { menu: Some(menu), kit, .. } = self else { return };
        if !menu.is_shown {
            return;
        }
        for stage in menu.stages_mut() {
            if stage.lay(&kit.pixel) {
                stage.finish(false, &kit.handle);
            }
        }
    }

    /// The compositor has taken one of its stages away. Without the main one there is no menu.
    pub(super) fn lose_menu(&mut self, number: Number) {
        if self.menu.take_if(|it| it.stage.number == number).is_some() {
            self.tell(Event::Panel(PanelEvent::Left));
        }
        if let Some(menu) = &mut self.menu {
            menu.around.retain(|it| it.number != number);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_is_told_in_pixels_of_the_menu() {
        let at = |point| pixel_in((100, 50), (480, 800), 1.25, point);
        assert_eq!(at((100.0, 50.0)), Some((0, 0)));
        assert_eq!(at((180.0, 90.0)), Some((100, 50)));
        assert_eq!(at((483.9, 689.9)), Some((479, 799)));
        assert_eq!(at((484.0, 60.0)), None);
        assert_eq!(at((99.9, 60.0)), None, "just before it begins");
    }
}
