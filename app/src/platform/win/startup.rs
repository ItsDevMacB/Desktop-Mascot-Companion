//! Starting: with Windows, one at a time, and in the place of an older version.

use super::others::{process_of, program_of};
use super::wide;
use std::path::Path;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, HANDLE, HWND, WAIT_OBJECT_0};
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
    line().is_some() && !is_turned_off()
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

/// The line that Windows runs, which starts this very program.
fn own_line() -> std::io::Result<String> {
    Ok(format!("\"{}\" start", std::env::current_exe()?.display()))
}

/// The line that Windows has.
fn line() -> Option<String> {
    let (mut text, mut size) = ([0u16; 1024], 2048);
    let (kind, room) = (RRF_RT_REG_SZ, Some(text.as_mut_ptr() as _));
    // SAFETY: `size` is the room there is in `text`, in bytes.
    let found = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, kind, None, room, Some(&mut size))
    };
    // With the zero that it ends in.
    let length = (size as usize / 2).saturating_sub(1).min(text.len());
    found.is_ok().then(|| String::from_utf16_lossy(&text[..length]))
}

/// The program of a line like those.
fn program_in(line: &str) -> Option<&Path> {
    line.strip_prefix('"')?.split_once('"').map(|(program, _)| Path::new(program))
}

/// At every start: throws away what an update left, and if what Windows starts is no longer there, it was
/// this one before being moved.
pub fn keep_up() {
    super::install::clean_up();
    let is_lost = line().is_some_and(|line| program_in(&line).is_none_or(|it| !it.exists()));
    if is_lost && !is_turned_off() {
        start_up(true);
    }
}

/// Starts with Windows, as part of the session of the user. Not as a service: those live in a session
/// with no screen, where nobody would see it. Says whether it could.
pub fn start_up(is_on: bool) -> bool {
    let line = match own_line() {
        Ok(line) => line,
        Err(error) => {
            crate::log(&format!("it does not know where it is: {error}"));
            return false;
        }
    };
    let text = wide(&line);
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
    // Turned off, it is fine that there was nothing to delete.
    let is_done = done.is_ok() || (!is_on && done == ERROR_FILE_NOT_FOUND);
    if !is_done {
        crate::log(&format!("starting up with Windows could not be changed: {done:?}"));
    }
    is_done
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

/// The version of the one that runs that program. After an update, Windows may know it by the name of this
/// one, which is the new file: the old one is then the one that the installer moved aside.
fn version_running(program: &Path) -> Option<Version> {
    let is_this_one = std::env::current_exe().is_ok_and(|own| own == program);
    let moved = super::install::old_one(program);
    let file = if is_this_one && moved.is_file() { &moved } else { program };
    version_of(file)
}

/// If the one that is running, to which that window belongs, is an older version, sends it away and says
/// that its place is free. Otherwise you would open the new one and keep seeing the old one.
pub fn takes_over(window: HWND) -> bool {
    let process = process_of(window);
    let theirs = program_of(process).and_then(|program| version_running(&program));
    if !theirs.is_some_and(|version| version < own_version()) {
        return false;
    }
    // SAFETY: the handle is closed after its only use.
    let has_left = unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) else { return false };
        super::shell::pass_on(window, "quit");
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
    fn finds_the_program_in_the_line_that_windows_runs() {
        let line = own_line().unwrap();
        assert_eq!(program_in(&line), std::env::current_exe().ok().as_deref());
        assert_eq!(program_in("desk-buddy.exe start"), None);
        assert_eq!(version_of(Path::new("nothing.exe")), None);
    }
}
