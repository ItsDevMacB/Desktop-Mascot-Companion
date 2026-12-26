//! The menu: a flyout in the style of Windows 11, painted by hand. It takes no memory while it is closed.
//! Everything in it applies at the first click.

use crate::page::{Action, Page, Placed, Sight, Target, Thumbs, HEIGHT, TABS, WIDTH};
use crate::paint::{contains, rect, Brushes, Theme};
use crate::screen::{new_window, Output, Picture};
use windows::core::{Result, BOOL};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{BitBlt, GetDC, ReleaseDC, SRCCOPY};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How far it stays from the pet and from the edges, in pixels at 100 %.
const MARGIN: f32 = 12.0;
/// How far a notch of the wheel goes.
const NOTCH: f32 = 72.0;
/// How many notches a whole page is.
const PAGE: f32 = 4.0;

pub struct Panel {
    pub window: HWND,
    /// Something of its own is open over it, so losing the focus does not close it.
    pub is_busy: bool,
    brushes: Brushes,
    theme: Theme,
    picture: Picture,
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
    work: RECT,
    (width, height): (i32, i32),
    margin: i32,
    anchor: Option<RECT>,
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
    pub fn open(output: &Output, anchor: Option<RECT>) -> Result<Self> {
        let (scale, work) = (output.scale as f32, output.work);
        let margin = (MARGIN * scale) as i32;
        let width = (WIDTH * scale).round() as i32;
        let height = ((HEIGHT * scale).round() as i32).min(work.bottom - work.top - margin * 2);
        let (x, y) = corner(work, (width, height), margin, anchor);
        let (theme, brushes) = (Theme::current(), Brushes::new()?);
        let picture = Picture::new(width, height)?;
        let window = new_window(WS_POPUP, WS_EX_TOOLWINDOW | WS_EX_TOPMOST)?;
        let mut panel = Self {
            window,
            is_busy: false,
            brushes,
            theme,
            picture,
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
        let how = SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: the window is ours.
        unsafe { SetWindowPos(window, None, x, y, width, height, how)? };
        panel.dress();
        Ok(panel)
    }

    /// Takes the colours of Windows, which may have changed, and its rounded corners.
    pub fn dress(&mut self) {
        self.theme = Theme::current();
        let (is_dark, corners) = (BOOL::from(self.theme.is_dark), DWMWCP_ROUND);
        // SAFETY: both values are four bytes long and outlive the calls. A Windows that does not know about
        // them leaves the window as it is.
        unsafe {
            let is_dark = &is_dark as *const _ as _;
            let _ = DwmSetWindowAttribute(self.window, DWMWA_USE_IMMERSIVE_DARK_MODE, is_dark, 4);
            let corners = &corners as *const _ as _;
            let kind = DWMWA_WINDOW_CORNER_PREFERENCE;
            let _ = DwmSetWindowAttribute(self.window, kind, corners, 4);
        }
    }

    pub fn show(&self) {
        // SAFETY: the window is ours.
        unsafe {
            let _ = ShowWindow(self.window, SW_SHOW);
            let _ = SetForegroundWindow(self.window);
        }
    }

    // ── Painting ─────────────────────────────────────────────────────────────

    pub fn paint(&mut self, sight: &Sight, is_new_frame: bool) -> Result<()> {
        if self.acted != sight.doing {
            (self.acted, self.frame) = (sight.doing.to_string(), 0);
        } else if is_new_frame {
            self.frame += 1;
        }
        self.brushes.begin(&self.picture, self.scale, self.theme.back)?;
        let (targets, placed, longest) = self.lay_out(sight);
        self.brushes.end()?;
        (self.targets, self.longest) = (targets, longest);
        self.place(placed);
        self.send()
    }

    /// Paints everything but the drawings, which go last. Says as well how far down the list goes.
    fn lay_out(&mut self, sight: &Sight) -> (Vec<Target>, Vec<Placed>, f32) {
        let tall = self.picture.height as f32 / self.scale;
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
        match self.tab {
            0 => page.play(&mut self.thumbs),
            1 => page.look(&mut self.thumbs),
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
        let whole = |it: f32| (it * self.scale).round() as i32;
        for it in drawings {
            let clip = RECT {
                left: whole(it.clip.left),
                top: whole(it.clip.top),
                right: whole(it.clip.right),
                bottom: whole(it.clip.bottom),
            };
            self.picture.draw(&it.drawing, it.x, it.y, clip, it.dim);
        }
    }

    /// Puts the picture on the screen.
    fn send(&self) -> Result<()> {
        let (width, height) = (self.picture.width, self.picture.height);
        // SAFETY: the window and the picture are ours, and what is asked for is given back.
        unsafe {
            let screen = GetDC(Some(self.window));
            let sent = BitBlt(screen, 0, 0, width, height, Some(self.picture.dc), 0, 0, SRCCOPY);
            ReleaseDC(Some(self.window), screen);
            sent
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
    pub fn key(&mut self, key: u16, is_shifted: bool) -> Option<Action> {
        match VIRTUAL_KEY(key) {
            VK_TAB if is_shifted => self.move_focus(-1),
            VK_LEFT | VK_UP => self.move_focus(-1),
            VK_TAB | VK_RIGHT | VK_DOWN => self.move_focus(1),
            VK_PRIOR => self.wheel(PAGE),
            VK_NEXT => self.wheel(-PAGE),
            VK_RETURN | VK_SPACE => {
                return self.focus.and_then(|i| self.targets.get(i)).map(|it| it.action.clone())
            }
            _ => {}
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
            let tall = self.picture.height as f32 / self.scale;
            let below = (it.area.bottom + MARGIN - tall).max(0.0);
            let above = (self.list_top() + MARGIN - it.area.top).max(0.0);
            self.scroll = (self.scroll + below - above).clamp(0.0, self.longest);
        }
    }

    pub fn save_picture(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        self.picture.save(path)
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        // SAFETY: the window is ours, and nobody uses it any more.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };

    #[test]
    fn opens_beside_the_pet_and_not_over_it() {
        let pet = |x| Some(RECT { left: x, top: 960, right: x + 108, bottom: 1032 });
        assert_eq!(corner(WORK, (384, 640), 12, pet(1500)), (1104, 380));
        assert_eq!(corner(WORK, (384, 640), 12, pet(100)), (220, 380));
        assert_eq!(corner(WORK, (384, 640), 12, None), (1524, 380), "by the clock");
    }

    #[test]
    fn stays_inside_of_a_monitor_it_barely_fits_in() {
        let small = RECT { left: 1280, top: 0, right: 1600, bottom: 400 };
        let pet = Some(RECT { left: 1300, top: 328, right: 1408, bottom: 400 });
        assert_eq!(corner(small, (384, 376), 12, pet), (1292, 12));
    }
}
