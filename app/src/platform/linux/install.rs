//! Putting a new version in the place of this one.

use crate::Fallible;
use std::path::{Path, PathBuf};

/// What the file of this system is called in latest.json. Nothing if somebody else keeps it up to date.
pub fn parcel() -> Option<&'static str> {
    None
}

/// ~/.cache/desk-buddy/updates
pub fn download_folder() -> PathBuf {
    std::env::temp_dir()
}

/// Puts it in its place and starts it. From then on, this one has to leave.
pub fn install(_file: &Path) -> Fallible {
    Err("it cannot be put in its place yet".into())
}

/// The new one never came: this one goes back to where it was.
pub fn take_back() {}
