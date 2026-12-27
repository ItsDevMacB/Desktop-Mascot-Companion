//! The screen of any desktop. There are two ways to it, wayland.rs and x11.rs, and this file finds out which
//! one works here.

use crate::drawing::Drawing;
use crate::geometry::{Output, Rect};
use crate::platform::Main;
use crate::Fallible;
use std::os::fd::RawFd;
use std::time::Duration;

/// Finds the screen. Without one there is nothing to do.
pub(super) fn open() -> Fallible {
    Err("there is no screen yet".into())
}

/// Sleeps for as long as that, or until the screen or any of those has something to say. What the screen
/// says, it takes note of.
pub(super) fn sleep(rest: Duration, _others: &[RawFd]) {
    std::thread::sleep(rest);
}

/// Waits until the display is ready for the next picture, if it is going to say so, and never for long.
pub(super) fn wait_for_frame() {}

/// Ctrl + Alt + Shift + M hides it and brings it back, where a program may ask for a shortcut: on X11.
pub fn claim_hotkey(_main: Main) {}

pub fn outputs() -> Vec<Output> {
    Vec::new()
}

/// The first of those monitors that is there, or else the one with the pointer.
pub fn choose_output(names: &[&str]) -> Option<Output> {
    let list = outputs();
    let named = |name: &&str| list.iter().find(|output| output.name == **name).cloned();
    names.iter().find_map(named).or_else(output_at_hand)
}

/// The monitor with the pointer, as far as it is known, or else the main one.
pub fn output_at_hand() -> Option<Output> {
    None
}

/// Where the corner of a monitor is from the corner of another one, in pixels at 100 % of the latter.
pub fn way(_from: &Output, _to: &Output) -> (f64, f64) {
    (0.0, 0.0)
}

/// How much larger the numbers of a monitor are, at 100 %, than those of another one for the same place.
pub fn ratio(_from: &Output, _to: &Output) -> f64 {
    1.0
}

/// Whether something in fullscreen covers a monitor, where it does not go over the pet by itself.
#[derive(Default)]
pub struct Cover;

impl Cover {
    pub fn is_over(&mut self, _output: &Output) -> bool {
        false
    }
}

/// The pet on the screen: its picture, and the patch over its body, which is what you grab.
pub struct Puppet;

impl Puppet {
    /// For a monitor, with a picture and a patch of so many pixels at 100 %.
    pub fn new(_output: &Output, _picture: (f64, f64), _patch: (f64, f64)) -> Fallible<Self> {
        Ok(Self)
    }

    pub fn paint(&mut self, _drawing: &Drawing) {}

    /// Where both go, in pixels at 100 % from the corner of its monitor. Only while you hold it is it seen
    /// on the others as well.
    pub fn place(&mut self, _picture: (f64, f64), _patch: (f64, f64), _is_held: bool) {}

    pub fn show(&mut self, _is_shown: bool) {}

    /// Whether it goes over what is in fullscreen as well.
    pub fn rise(&mut self, _is_above_all: bool) {}

    /// Above everything again, where others may have got over it.
    pub fn raise(&mut self) {}

    /// From where its events say that the pointer is to where that is from the corner of the patch, in pixels
    /// at 100 %.
    pub fn on_the_patch(&self, x: f64, y: f64) -> (f64, f64) {
        (x, y)
    }

    /// Where its body is.
    pub fn body(&self) -> Rect {
        Rect::default()
    }
}
