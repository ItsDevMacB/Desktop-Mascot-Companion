//! What can be known of the windows of other programs without disturbing them: whose they are, what their
//! title says and whether they take up a whole monitor.

use super::screen::describe;
use crate::geometry::{Output, Rect};
use std::path::PathBuf;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::*;

// ── Which ones there are ─────────────────────────────────────────────────────

/// One in sight, with a title.
pub struct Window {
    pub handle: HWND,
    pub class: String,
    pub title: String,
}

fn text_of(read: impl Fn(&mut [u16]) -> i32) -> String {
    let mut text = [0u16; 512];
    let length = read(&mut text).max(0) as usize;
    String::from_utf16_lossy(&text[..length.min(text.len())])
}

fn class_of(window: HWND) -> String {
    // SAFETY: it writes no more than there is room for.
    text_of(|text| unsafe { GetClassNameW(window, text) })
}

fn title_of(window: HWND) -> String {
    // SAFETY: it writes no more than there is room for. Windows keeps the titles of other programs, so
    // it does not have to wait for them. For one of our own it would.
    text_of(|text| unsafe { GetWindowTextW(window, text) })
}

fn is_visible(window: HWND) -> bool {
    // SAFETY: it only says yes or no, even if the window has just been closed.
    unsafe { IsWindowVisible(window) }.as_bool()
}

/// All but our own.
pub fn windows_in_sight() -> Vec<Window> {
    extern "system" fn add(handle: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which outlives the enumeration and nobody else uses.
        let list = unsafe { &mut *(list.0 as *mut Vec<Window>) };
        let is_other = is_visible(handle) && process_of(handle) != std::process::id();
        let title = if is_other { title_of(handle) } else { String::new() };
        if !title.is_empty() {
            list.push(Window { handle, class: class_of(handle), title });
        }
        true.into()
    }
    let mut list: Vec<Window> = Vec::new();
    let to = LPARAM(&mut list as *mut _ as isize);
    // SAFETY: `add` gets the pointer that it expects, and only until this returns.
    let _ = unsafe { EnumWindows(Some(add), to) };
    list
}

/// Whether a window has another one inside whose class starts like that.
pub fn has_inside(window: HWND, class: &'static str) -> bool {
    extern "system" fn look(child: HWND, wanted: LPARAM) -> BOOL {
        // SAFETY: `wanted` is the pair below, which outlives the enumeration and nobody else uses.
        let (class, is_found) = unsafe { &mut *(wanted.0 as *mut (&'static str, bool)) };
        *is_found = class_of(child).starts_with(*class);
        (!*is_found).into()
    }
    let mut wanted = (class, false);
    let to = LPARAM(&mut wanted as *mut _ as isize);
    // SAFETY: `look` gets the pointer that it expects, and only until this returns.
    let _ = unsafe { EnumChildWindows(Some(window), Some(look), to) };
    wanted.1
}

// ── Whose they are ───────────────────────────────────────────────────────────

/// The number of its process, or zero if it has just been closed.
pub fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: the answer is a variable of ours.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

/// The program that a process runs.
pub fn program_of(process: u32) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    let room = PWSTR(path.as_mut_ptr());
    // SAFETY: the handle is closed on every way out, and `length` is the room there is in `path`.
    let known = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let known = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, room, &mut length);
        let _ = CloseHandle(handle);
        known
    };
    known.ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(&path[..length as usize])))
}

// ── Whether they cover the pet ───────────────────────────────────────────────

/// The desktop itself.
const DESKTOP: &[&str] = &["Progman", "WorkerW"];
/// Windows of Windows as large as a monitor: the start menu, the list of windows. And our own.
const NOT_FILMS: &[&str] = &[
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "DeskBuddy",
];

/// Whether a window is in another virtual desktop: it says that it is visible, but it is not.
fn is_elsewhere(window: HWND) -> bool {
    let mut why = 0u32;
    // SAFETY: the answer is a number of four bytes.
    let known = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut why as *mut _ as _, 4) };
    known.is_ok() && why != 0
}

/// In fullscreen, a window loses its title bar. One that is only maximized may be just as large where
/// there is no taskbar in sight, but it keeps it.
fn is_only_maximized(window: HWND) -> bool {
    // SAFETY: both only read what Windows knows of the window, even if it has just been closed.
    let (is_zoomed, style) =
        unsafe { (IsZoomed(window).as_bool(), GetWindowLongW(window, GWL_STYLE) as u32) };
    is_zoomed && style & WS_CAPTION.0 == WS_CAPTION.0
}

fn is_minimized(window: HWND) -> bool {
    // SAFETY: it only says yes or no, even if the window has just been closed.
    unsafe { IsIconic(window) }.as_bool()
}

fn is_as_large_as(window: HWND, bounds: Rect) -> bool {
    let mut rect = RECT::default();
    // SAFETY: the answer is a variable of ours.
    let is_known = unsafe { GetWindowRect(window, &mut rect) }.is_ok();
    is_known
        && rect.left <= bounds.left
        && rect.top <= bounds.top
        && rect.right >= bounds.right
        && rect.bottom >= bounds.bottom
}

/// Whether a window takes up that monitor whole, as games and films do.
fn fills(window: HWND, output: &Output) -> bool {
    // From the quickest to know to the slowest: it is asked every second.
    is_as_large_as(window, output.bounds)
        && is_visible(window)
        && !is_minimized(window)
        && !is_only_maximized(window)
        && !is_elsewhere(window)
        && ![DESKTOP, NOT_FILMS].concat().contains(&class_of(window).as_str())
}

fn is_on(window: HWND, output: &Output) -> bool {
    // SAFETY: it always answers with a monitor, even if the window has just been closed.
    let monitor = describe(unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY) });
    // The desktop is on all of them at once.
    monitor.is_some_and(|it| it.name == output.name)
        && !DESKTOP.contains(&class_of(window).as_str())
}

/// Whether something in fullscreen, a game or a film, covers a monitor.
#[derive(Default)]
pub struct Cover {
    /// The last window in front of the others there. It still is while you work on another monitor.
    window: HWND,
}

impl Cover {
    pub fn is_over(&mut self, output: &Output) -> bool {
        // SAFETY: it only gives a handle, or none.
        let front = unsafe { GetForegroundWindow() };
        if !front.is_invalid() && (fills(front, output) || is_on(front, output)) {
            self.window = front;
        }
        !self.window.is_invalid() && fills(self.window, output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_its_own_program() {
        let own = program_of(std::process::id()).expect("it finds itself");
        let real = std::env::current_exe().expect("it has a path");
        assert_eq!(own.file_name(), real.file_name());
    }

    #[test]
    fn a_window_that_is_not_there_is_nobodys() {
        let nothing = HWND::default();
        assert_eq!(process_of(nothing), 0);
        assert_eq!(class_of(nothing), "");
        assert!(!is_visible(nothing) && !has_inside(nothing, "nonsense"));
    }
}
