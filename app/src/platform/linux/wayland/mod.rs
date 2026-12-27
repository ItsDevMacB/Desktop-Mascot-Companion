//! Straight through Wayland: a transparent layer as large as what the panels leave free, for each monitor where
//! the pet is, with its picture on a surface of its own. See wlr-layer-shell.

use super::screen::Way;
use crate::Fallible;

/// Connects to it. It fails where it is of no use, so that another way is tried.
pub(super) fn open() -> Fallible<Box<dyn Way>> {
    Err("not written yet".into())
}
