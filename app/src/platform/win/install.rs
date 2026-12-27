//! Putting a new version in the place of this one: the same installer, without questions.

use crate::Fallible;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Without a window, without asking anything and without restarting the computer. It waits for this one to
/// leave, and starts the new one.
const QUIETLY: &str = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /UPDATE";

/// What the file of this system is called in latest.json.
pub fn parcel() -> Option<&'static str> {
    Some("windows-x64")
}

/// %LOCALAPPDATA%\DeskBuddy\updates
pub fn download_folder() -> PathBuf {
    let home = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    home.join("DeskBuddy").join("updates")
}

/// Starts putting it in its place. From then on, this one has to leave.
pub fn install(file: &Path) -> Fallible {
    Command::new(file).raw_arg(QUIETLY).spawn()?;
    Ok(())
}

/// The new one never came. The installer has already left everything as it was.
pub fn take_back() {}
