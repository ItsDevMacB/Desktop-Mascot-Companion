//! Light or dark, and the accent, as chosen in the settings of the desktop.

use crate::theme::Look;

pub fn look() -> Look {
    Look { is_dark: true, accent: None }
}
