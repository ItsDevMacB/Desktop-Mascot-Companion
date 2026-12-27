//! Through X11, also where it runs inside of Wayland: a small window with the picture of the pet and another
//! one, invisible, over its body.

use super::screen::Way;
use crate::Fallible;

/// Connects to it. It fails where it is of no use, so that another way is tried.
pub(super) fn open() -> Fallible<Box<dyn Way>> {
    Err("not written yet".into())
}
