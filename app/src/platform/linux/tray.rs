//! The icon by the clock, for the desktops that have a place for them: StatusNotifierItem, with its menu.

use crate::drawing::Drawing;
use crate::event::TrayItem;
use crate::platform::Main;
use crate::Fallible;

pub struct Tray;

impl Tray {
    /// How large its icon is, in pixels.
    pub fn side() -> i32 {
        48
    }

    /// `drawing` is `side` pixels wide and tall.
    pub fn new(_main: Main, _drawing: &Drawing, _tip: &str) -> Fallible<Self> {
        Err("there is no icon yet".into())
    }

    /// Also after the panel has been restarted, which forgets everybody.
    pub fn appear(&mut self) {}

    /// Right after signing in, there may be no panel yet: it is asked again.
    pub fn insist(&mut self) {}

    pub fn change(&mut self, _drawing: &Drawing) -> Fallible {
        Ok(())
    }

    /// What there will be in its menu.
    pub fn offer(&mut self, _items: Vec<TrayItem>) {}

    /// Here it is the panel that opens its menu, so there is nothing to open.
    pub fn ask(&self, _at: (i32, i32)) -> bool {
        false
    }
}
