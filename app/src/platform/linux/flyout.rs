//! The window of the menu.

use super::paint::Picture;
use crate::geometry::{Output, Rect};
use crate::platform::Main;
use crate::Fallible;

pub struct Flyout {
    pub picture: Picture,
}

impl Flyout {
    /// There, but not to be seen until it is shown.
    pub fn open(_on: &Output, area: Rect) -> Fallible<Self> {
        Ok(Self { picture: Picture::new(area.width(), area.height()) })
    }

    /// Light or dark. Here the whole window is painted by hand, so there is nothing else to dress.
    pub fn dress(&self, _is_dark: bool) {}

    /// Puts it in front, with the keyboard.
    pub fn show(&self) {}

    /// Puts the picture on the screen.
    pub fn send(&self) -> Fallible {
        Ok(())
    }

    /// There is no dialog for colours that every desktop has: the menu has its own.
    pub fn ask_color(&self, _main: Main, _current: &str) -> bool {
        false
    }
}
