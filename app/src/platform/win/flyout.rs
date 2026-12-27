//! The window of the menu, in the style of the ones that Windows 11 opens by the clock.

use super::screen::{new_window, Picture};
use super::shell::{self, Main, Role};
use crate::geometry::{Output, Rect};
use windows::core::{Result, BOOL};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{BitBlt, GetDC, ReleaseDC, SRCCOPY};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Flyout {
    window: HWND,
    pub picture: Picture,
}

impl Flyout {
    /// There, but not to be seen until it is shown.
    pub fn open(_on: &Output, area: Rect) -> Result<Self> {
        let picture = Picture::new(area.width(), area.height())?;
        let window = new_window(WS_POPUP, WS_EX_TOOLWINDOW | WS_EX_TOPMOST)?;
        let flyout = Self { window, picture };
        let (width, height, how) = (area.width(), area.height(), SWP_NOZORDER | SWP_NOACTIVATE);
        // SAFETY: the window is ours.
        unsafe { SetWindowPos(window, None, area.left, area.top, width, height, how)? };
        shell::give_role(window, Role::Panel);
        Ok(flyout)
    }

    /// Light or dark, and with the rounded corners of the rest.
    pub fn dress(&self, is_dark: bool) {
        let (is_dark, corners) = (BOOL::from(is_dark), DWMWCP_ROUND);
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

    /// Puts the picture on the screen.
    pub fn send(&self) -> Result<()> {
        let (width, height) = (self.picture.width, self.picture.height);
        // SAFETY: the window and the picture are ours, and what is asked for is given back.
        unsafe {
            let screen = GetDC(Some(self.window));
            let sent = BitBlt(screen, 0, 0, width, height, Some(self.picture.dc), 0, 0, SRCCOPY);
            ReleaseDC(Some(self.window), screen);
            sent
        }
    }

    /// Opens the colour dialog of the system over it. The one that is chosen comes as an event, or none.
    /// Says whether it has opened.
    pub fn ask_color(&self, main: Main, current: &str) -> bool {
        shell::ask_color(main, self.window, current)
    }
}

impl Drop for Flyout {
    fn drop(&mut self) {
        // SAFETY: the window is ours, and nobody uses it any more.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}
