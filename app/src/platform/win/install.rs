//! Putting a new version in the place of this one: the same installer, without questions.

use crate::Fallible;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

/// Without a window, without asking anything and without restarting the computer. It puts the new one where
/// this one is while this one goes on, and starts it: the new one sends this one away.
const QUIETLY: &str = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /UPDATE";
/// What Inno Setup leaves beside the program that it installs.
const UNINSTALLER: &str = "unins000.exe";
/// What the installer calls the program that was there, until the new one has taken its place.
const OLD: &str = "desk-buddy.old.exe";

/// Where the installer leaves the one that was there, beside that program.
pub(super) fn old_one(program: &Path) -> PathBuf {
    program.with_file_name(OLD)
}

fn is_installed(program: &Path) -> bool {
    program.with_file_name(UNINSTALLER).is_file()
}

/// What the file of this system is called in latest.json. A loose program has nobody to update it.
pub fn parcel() -> Option<&'static str> {
    let program = std::env::current_exe().ok()?;
    is_installed(&program).then_some("windows-x64")
}

/// %LOCALAPPDATA%\DeskBuddy\updates
pub fn download_folder() -> PathBuf {
    let home = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    home.join("DeskBuddy").join("updates")
}

/// Starts putting it in its place. The installer says what it did in update.log, beside the settings.
pub fn install(file: &Path) -> Fallible {
    let mut installer = Command::new(file);
    installer.raw_arg(QUIETLY);
    // Where this one is, whatever Windows remembers of where it was installed.
    if let Some(folder) = std::env::current_exe()?.parent() {
        installer.raw_arg(format!("/DIR=\"{}\"", folder.display()));
    }
    if let Some(folder) = super::log_folder() {
        installer.raw_arg(format!("/LOG=\"{}\"", folder.join("update.log").display()));
    }
    installer.spawn()?;
    Ok(())
}

/// Puts the one that was there back, if the installer had already moved it aside. Says whether it had.
fn put_back(program: &Path) -> io::Result<bool> {
    let old = old_one(program);
    if !old.is_file() {
        return Ok(false);
    }
    // A new one that is stuck cannot be deleted, but it can be moved.
    if program.exists() && fs::remove_file(program).is_err() {
        fs::rename(program, program.with_extension("failed.exe"))?;
    }
    fs::rename(old, program)?;
    Ok(true)
}

/// The new one never came. If the installer got to the end, this puts this one back in its place.
pub fn take_back() {
    // Windows still says the name that it was started with, whatever has been renamed since.
    if let Err(error) = std::env::current_exe().and_then(|program| put_back(&program)) {
        crate::log(&format!("the one that was there cannot be put back: {error}"));
    }
}

/// Throws away what an update left behind, now that this one is running.
pub(super) fn clean_up() {
    let Ok(program) = std::env::current_exe() else { return };
    // If it were this one that is running from there, there would be nothing to throw away.
    for left in [old_one(&program), program.with_extension("failed.exe")] {
        match fs::remove_file(&left) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                // Still in use: the next time will do.
                crate::log(&format!("an old version is still there: {error}"));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own with a program in it, which goes away with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("desk buddy ñ {}-{name}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn program(&self) -> PathBuf {
            self.0.join("desk-buddy.exe")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_an_installed_program_brings_its_own_updates() {
        let folder = Folder::new("parcel");
        assert!(!is_installed(&folder.program()));
        fs::write(folder.0.join(UNINSTALLER), "").unwrap();
        assert!(is_installed(&folder.program()));
    }

    #[test]
    fn puts_the_old_one_back_when_the_new_one_never_came() {
        let folder = Folder::new("back");
        let program = folder.program();
        fs::write(&program, "new").unwrap();
        fs::write(old_one(&program), "old").unwrap();
        assert!(put_back(&program).unwrap());
        assert_eq!(fs::read_to_string(&program).unwrap(), "old");
        assert!(!old_one(&program).exists());
    }

    #[test]
    fn leaves_things_alone_when_the_installer_moved_nothing() {
        let folder = Folder::new("alone");
        let program = folder.program();
        fs::write(&program, "old").unwrap();
        assert!(!put_back(&program).unwrap());
        assert_eq!(fs::read_to_string(&program).unwrap(), "old");
    }
}
