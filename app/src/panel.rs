//! The menu: a small window painted by hand. It takes no memory while it is closed. Everything in it applies
//! at the first click.

use crate::event::Key;
use crate::geometry::{Output, Rect};
use crate::page::{Action, Page, Placed, Sight, Target, Thumbs, HEIGHT, TABS, WIDTH};
use crate::platform::{self, Brushes, Flyout, Main};
use crate::theme::{contains, rect, Theme};
use crate::Fallible;

/// How far it stays from the pet and from the edges, in pixels at 100 %.
const MARGIN: f32 = 12.0;
/// How far a notch of the wheel goes.
const NOTCH: f32 = 72.0;
/// How many notches a whole page is.
const PAGE: f32 = 4.0;

pub struct Panel {
    flyout: Flyout,
    /// Something of its own is open over it, so losing the focus does not close it.
    pub is_busy: bool,
    /// The grid of colours is open.
    shows_colors: bool,
    brushes: Brushes,
    theme: Theme,
    scale: f32,
    tab: usize,
    scroll: f32,
    longest: f32,
    frame: u32,
    acted: String,
    pointer: Option<(f32, f32)>,
    focus: Option<usize>,
    shows_focus: bool,
    targets: Vec<Target>,
    thumbs: Thumbs,
}

/// Where a menu of that size goes: beside `anchor`, or by the corner of the taskbar, and always inside of
/// `work`.
fn corner(
    work: Rect,
    (width, height): (i32, i32),
    margin: i32,
    anchor: Option<Rect>,
) -> (i32, i32) {
    let last = (work.right - width - margin, work.bottom - height - margin);
    let (x, y) = anchor.map_or(last, |pet| {
        // Beside it and not over it: it shows what you choose.
        let is_right = pet.left + pet.right > work.left + work.right;
        let x = if is_right { pet.left - width - margin } else { pet.right + margin };
        (x, pet.bottom - height)
    });
    let first = (work.left + margin, work.top + margin);
    (x.clamp(first.0, last.0.max(first.0)), y.clamp(first.1, last.1.max(first.1)))
}

impl Panel {
    /// Opens beside `anchor`, which is the pet, or by the corner of the taskbar.
    pub fn open(output: &Output, anchor: Option<Rect>) -> Fallible<Self> {
        let (scale, work) = (output.scale as f32, output.work);
        let margin = (MARGIN * scale) as i32;
        let width = (WIDTH * scale).round() as i32;
        let height = ((HEIGHT * scale).round() as i32).min(work.height() - margin * 2);
        let (x, y) = corner(work, (width, height), margin, anchor);
        let area = Rect { left: x, top: y, right: x + width, bottom: y + height };
        let mut panel = Self {
            flyout: Flyout::open(output, area)?,
            is_busy: false,
            shows_colors: false,
            brushes: Brushes::new()?,
            theme: Theme::new(platform::look()),
            scale,
            tab: 0,
            scroll: 0.0,
            longest: 0.0,
            frame: 0,
            acted: String::new(),
            pointer: None,
            focus: None,
            shows_focus: false,
            targets: Vec::new(),
            thumbs: Thumbs::new(),
        };
        panel.dress();
        Ok(panel)
    }

    /// Takes the colours of the system, which may have changed.
    pub fn dress(&mut self) {
        self.theme = Theme::new(platform::look());
        self.flyout.dress(self.theme.is_dark);
    }

    pub fn show(&self) {
        self.flyout.show();
    }

    /// Opens the colour dialog over it, and does not go away meanwhile. Where there is none, it opens a grid of
    /// its own, or closes it.
    pub fn ask_color(&mut self, main: Main, current: &str) {
        self.is_busy = self.flyout.ask_color(main, current);
        self.shows_colors = !self.is_busy && !self.shows_colors;
    }

    // ── Painting ─────────────────────────────────────────────────────────────

    pub fn paint(&mut self, sight: &Sight, is_new_frame: bool) -> Fallible {
        if self.acted != sight.doing {
            (self.acted, self.frame) = (sight.doing.to_string(), 0);
        } else if is_new_frame {
            self.frame += 1;
        }
        self.brushes.begin(&self.flyout.picture, self.scale, self.theme.back)?;
        let (targets, placed, longest) = self.lay_out(sight);
        self.brushes.end(&mut self.flyout.picture)?;
        (self.targets, self.longest) = (targets, longest);
        self.place(placed);
        self.flyout.send()?;
        Ok(())
    }

    /// Paints everything but the drawings, which go last. Says as well how far down the list goes.
    fn lay_out(&mut self, sight: &Sight) -> (Vec<Target>, Vec<Placed>, f32) {
        let tall = self.flyout.picture.height as f32 / self.scale;
        let mut page = Page {
            on: &self.brushes,
            theme: &self.theme,
            sight,
            scale: self.scale,
            pointer: self.pointer,
            focus: self.focus.filter(|_| self.shows_focus),
            y: 12.0,
            view: rect(0.0, 0.0, WIDTH, tall),
            is_scrolled: false,
            targets: Vec::new(),
            placed: Vec::new(),
        };
        page.title();
        page.stage(self.frame);
        page.tabs(self.tab);
        page.view = rect(0.0, page.y + 2.0, WIDTH, tall - page.y - 2.0);
        let top = page.view.top + 4.0;
        (page.is_scrolled, page.y) = (true, top - self.scroll);
        self.brushes.clip(&page.view);
        page.news();
        match self.tab {
            0 => page.play(&mut self.thumbs),
            1 => page.look(&mut self.thumbs, self.shows_colors),
            _ => page.habits(),
        }
        let room = page.view.bottom - top;
        let length = page.y + self.scroll - top + 10.0;
        let longest = (length - room).max(0.0);
        if longest > 0.0 {
            let bar = (room * room / length).max(24.0);
            let at = page.view.top + (room - bar) * self.scroll / longest;
            self.brushes.fill(rect(WIDTH - 7.0, at, 3.0, bar), 1.5, self.theme.faint);
        }
        self.brushes.unclip();
        (page.targets, page.placed, longest)
    }

    fn place(&mut self, drawings: Vec<Placed>) {
        let scale = self.scale;
        let whole = |it: f32| (it * scale).round() as i32;
        let mut canvas = self.flyout.picture.canvas();
        for it in drawings {
            let clip = Rect {
                left: whole(it.clip.left),
                top: whole(it.clip.top),
                right: whole(it.clip.right),
                bottom: whole(it.clip.bottom),
            };
            canvas.draw(&it.drawing, it.x, it.y, clip, it.dim);
        }
    }

    // ── Pointer and keyboard ─────────────────────────────────────────────────

    pub fn point(&mut self, at: Option<(i32, i32)>) {
        self.pointer = at.map(|(x, y)| (x as f32 / self.scale, y as f32 / self.scale));
    }

    /// Where the list begins: right under what does not move.
    fn list_top(&self) -> f32 {
        let fixed = self.targets.iter().filter(|it| !it.is_scrolled);
        fixed.map(|it| it.area.bottom).fold(0.0, f32::max)
    }

    pub fn click(&mut self) -> Option<Action> {
        self.shows_focus = false;
        let at = self.pointer?;
        // Those of the list slide under the header, which came first.
        let hit = self.targets.iter().find(|it| contains(&it.area, at))?;
        (!hit.is_scrolled || at.1 > self.list_top()).then(|| hit.action.clone())
    }

    pub fn wheel(&mut self, notches: f32) {
        self.scroll = (self.scroll - notches * NOTCH).clamp(0.0, self.longest);
    }

    pub fn go_to(&mut self, tab: usize) {
        (self.tab, self.scroll) = (tab.min(TABS.len() - 1), 0.0);
    }

    /// Forgets the drawings: it wears something else now.
    pub fn redraw(&mut self) {
        self.thumbs.clear();
    }

    /// Moves with Tab and the arrows, and chooses with Enter or the space bar.
    pub fn key(&mut self, key: Key) -> Option<Action> {
        match key {
            Key::Previous => self.move_focus(-1),
            Key::Next => self.move_focus(1),
            Key::PageUp => self.wheel(PAGE),
            Key::PageDown => self.wheel(-PAGE),
            Key::Choose => {
                return self.focus.and_then(|i| self.targets.get(i)).map(|it| it.action.clone())
            }
            Key::Escape => {}
        }
        None
    }

    /// To the next one or the one before, going around, and brings it into view.
    fn move_focus(&mut self, by: i32) {
        let count = self.targets.len() as i32;
        if count == 0 {
            return;
        }
        let start = if by > 0 { -1 } else { count };
        let next = (self.focus.map_or(start, |i| i as i32) + by).rem_euclid(count) as usize;
        (self.focus, self.shows_focus) = (Some(next), true);
        let it = &self.targets[next];
        if it.is_scrolled {
            let tall = self.flyout.picture.height as f32 / self.scale;
            let below = (it.area.bottom + MARGIN - tall).max(0.0);
            let above = (self.list_top() + MARGIN - it.area.top).max(0.0);
            self.scroll = (self.scroll + below - above).clamp(0.0, self.longest);
        }
    }

    pub fn save_picture(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        self.flyout.picture.canvas().save(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1032 };

    #[test]
    fn opens_beside_the_pet_and_not_over_it() {
        let pet = |x| Some(Rect { left: x, top: 960, right: x + 108, bottom: 1032 });
        assert_eq!(corner(WORK, (384, 640), 12, pet(1500)), (1104, 380));
        assert_eq!(corner(WORK, (384, 640), 12, pet(100)), (220, 380));
        assert_eq!(corner(WORK, (384, 640), 12, None), (1524, 380), "by the clock");
    }

    #[test]
    fn stays_inside_of_a_monitor_it_barely_fits_in() {
        let small = Rect { left: 1280, top: 0, right: 1600, bottom: 400 };
        let pet = Some(Rect { left: 1300, top: 328, right: 1408, bottom: 400 });
        assert_eq!(corner(small, (384, 376), 12, pet), (1292, 12));
    }
}
