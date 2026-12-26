//! Starting: with Windows, one at a time, and in the place of an older version.

use crate::others::{process_of, program_of};
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, ReleaseMutex, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Windows keeps what you say about it in the Task Manager and in its settings.
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const RUN_NAME: PCWSTR = w!("DeskBuddy");

// ── Starting up with Windows ─────────────────────────────────────────────────

/// Whether it does: it has asked for it, and you have not turned it off outside of here.
pub fn starts_up() -> bool {
    has_asked() && !is_turned_off()
}

/// Whether it has asked for it, whatever you have said about it outside of here.
fn has_asked() -> bool {
    let kind = RRF_RT_REG_SZ;
    // SAFETY: it only asks whether it is there: there is nothing to write on.
    let asked = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, kind, None, None, None) };
    asked.is_ok()
}

/// Whether you have turned it off in the Task Manager or in the settings of Windows.
pub fn is_turned_off() -> bool {
    let (mut mark, mut size) = ([0u8; 12], 12);
    let (kind, room) = (RRF_RT_REG_BINARY, Some(mark.as_mut_ptr() as _));
    // SAFETY: `size` is the room there is in `mark`.
    let known = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, APPROVED, RUN_NAME, kind, None, room, Some(&mut size))
    };
    // Two is on and three is off.
    known.is_ok() && mark[0] & 1 == 1
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// A copy of the program in a place of its own, %LOCALAPPDATA%\DeskBuddy, so that it still starts with
/// Windows after the download is moved or deleted.
fn settle() -> std::io::Result<PathBuf> {
    let current = std::env::current_exe()?;
    let home = std::env::var_os("LOCALAPPDATA").ok_or(std::io::ErrorKind::NotFound)?;
    let folder = Path::new(&home).join("DeskBuddy");
    let own = folder.join("desk-buddy.exe");
    std::fs::create_dir_all(&folder)?;
    if is_same_file(&current, &own) {
        return Ok(own);
    }
    if is_outdated(version_of(&own), own_version()) {
        return Ok(own);
    }
    let program = std::fs::read(current)?;
    if std::fs::read(&own).is_ok_and(|before| before == program) {
        return Ok(own);
    }
    // A new file, as an installer would, and not a copy, which would keep the "downloaded from the
    // Internet" that Windows asks about: it would ask at every start what you have answered already.
    // Aside first, so that a power cut does not leave half a program.
    let aside = own.with_extension("new");
    std::fs::write(&aside, program)?;
    std::fs::rename(aside, &own)?;
    Ok(own)
}

/// The path of that copy, up to date.
fn settled() -> Option<PathBuf> {
    let own = settle();
    if let Err(error) = &own {
        crate::log(&format!("starting up with Windows could not be set: {error}"));
    }
    own.ok()
}

/// Keeps the copy up to date and changes nothing else. Turned off outside of here, it can be turned on there
/// as well, and it should not be an old one that comes back. Says whether it could.
pub fn keep_up() -> bool {
    !has_asked() || settled().is_some()
}

/// Starts with Windows, as part of the session of the user. Not as a service: those live in a session
/// with no screen, where nobody would see it. Says whether it could.
pub fn start_up(is_on: bool) -> bool {
    let own = if is_on { settled() } else { Some(PathBuf::new()) };
    let Some(own) = own else { return false };
    let line = format!("\"{}\" start", own.display());
    let text: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let (value, size) = (Some(text.as_ptr() as _), (text.len() * 2) as u32);
    // SAFETY: `text` is that long and outlives the calls.
    let done = unsafe {
        if is_on {
            // What you say here goes before what you said there.
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, RUN_NAME);
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, REG_SZ.0, value, size)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME)
        }
    };
    if done.is_err() {
        crate::log(&format!("starting up with Windows could not be changed: {done:?}"));
    }
    done.is_ok()
}

// ── One at a time ────────────────────────────────────────────────────────────

/// Held by the one that is starting, until the next one can find it. Windows may keep two clicks waiting
/// while it checks a program that it does not know, and then let both of them in at once.
pub struct Turn(HANDLE);

impl Turn {
    /// How long the one before gets, in milliseconds. It may be waiting for an older version to leave.
    const PATIENCE: u32 = 2 * GOODBYE;

    pub fn wait() -> Option<Self> {
        // SAFETY: the handle is closed when the turn is over.
        unsafe {
            let turn = CreateMutexW(None, false, w!("DeskBuddy.start")).ok()?;
            WaitForSingleObject(turn, Self::PATIENCE);
            Some(Self(turn))
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        // SAFETY: the handle is ours, and nobody else has it.
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

// ── Making way for a newer version ───────────────────────────────────────────

/// How long the older one gets to say goodbye, in milliseconds.
const GOODBYE: u32 = 5000;

type Version = [u16; 4];

fn own_version() -> Version {
    let mut version = [0; 4];
    for (place, part) in version.iter_mut().zip(env!("CARGO_PKG_VERSION").split('.')) {
        *place = part.parse().unwrap_or(0);
    }
    version
}

/// The one that Windows shows in the properties of the file.
fn version_of(program: &Path) -> Option<Version> {
    let program = HSTRING::from(program.as_os_str());
    let (mut found, mut length) = (std::ptr::null_mut(), 0);
    // SAFETY: `info` is as large as Windows asked for, and what it finds points inside of it.
    let version = unsafe {
        let mut info = vec![0u8; GetFileVersionInfoSizeW(&program, None) as usize];
        GetFileVersionInfoW(&program, None, info.len() as u32, info.as_mut_ptr() as _).ok()?;
        let is_found =
            VerQueryValueW(info.as_ptr() as _, w!("\\"), &mut found, &mut length).as_bool();
        if !is_found || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        (found as *const VS_FIXEDFILEINFO).read_unaligned()
    };
    let (high, low) = (version.dwFileVersionMS, version.dwFileVersionLS);
    Some([(high >> 16) as u16, high as u16, (low >> 16) as u16, low as u16])
}

/// An older one, opened by mistake, does not take the place of a newer one.
fn is_outdated(there: Option<Version>, own: Version) -> bool {
    there.is_some_and(|there| there > own)
}

/// If the one that is running, to which that window belongs, is an older version, sends it away and says
/// that its place is free. Otherwise you would open the new one and keep seeing the old one.
pub fn takes_over(window: HWND) -> bool {
    let process = process_of(window);
    let theirs = program_of(process).and_then(|program| version_of(&program));
    if !theirs.is_some_and(|version| version < own_version()) {
        return false;
    }
    // SAFETY: the handle is closed after its only use.
    let has_left = unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) else { return false };
        crate::shell::pass_on(window, "quit");
        let has_left = WaitForSingleObject(handle, GOODBYE) == WAIT_OBJECT_0;
        let _ = CloseHandle(handle);
        has_left
    };
    if !has_left {
        crate::log("an older version is running and does not leave");
    }
    has_left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_version_goes_before_an_older_one() {
        assert!(own_version() > [1, 1, 0, 0], "the first one that was published");
        assert!([1, 10, 0, 0] > [1, 9, 9, 0]);
    }

    #[test]
    fn an_older_one_does_not_take_the_place_of_a_newer_one() {
        assert!(is_outdated(Some([1, 3, 0, 0]), [1, 2, 0, 0]));
        assert!(
            !is_outdated(Some([1, 2, 0, 0]), [1, 2, 0, 0]),
            "another build of the same one does"
        );
        assert!(!is_outdated(None, [1, 2, 0, 0]), "the first time");
    }

    #[test]
    fn a_file_is_the_same_as_itself_and_not_as_another() {
        let own = std::env::current_exe().expect("it has a path");
        assert!(is_same_file(&own, &own));
        assert!(!is_same_file(&own, Path::new("nothing.exe")));
        assert_eq!(version_of(Path::new("nothing.exe")), None);
    }
}
