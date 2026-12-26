//! What the pet notices of the computer: typing, whether you are away, how busy the processor is and the
//! battery.

use std::cell::RefCell;
use std::time::Duration;
use windows::Win32::Foundation::{FILETIME, HWND};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY, VK_CONTROL, VK_LMENU, VK_LWIN,
    VK_RMENU, VK_RWIN,
};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT,
};

// ── Keyboard: how many presses wrote something, never which ones ─────────────

const RELEASED: u16 = 1;
const EXTENDED: u16 = 2;

/// Tells writing from shortcuts. The only keys it remembers are the ones being held right now.
#[derive(Default)]
struct Keys {
    ctrl: bool,
    alt: bool,
    alt_gr: bool,
    win: bool,
    held: u16,
    count: u32,
}

impl Keys {
    /// `is_held` says whether a key is really down.
    fn hear(&mut self, key: u16, flags: u16, is_held: impl Fn(VIRTUAL_KEY) -> bool) {
        let is_down = flags & RELEASED == 0;
        match key {
            0x11 => self.ctrl = is_down,
            0x12 if flags & EXTENDED != 0 => self.alt_gr = is_down,
            0x12 => self.alt = is_down,
            0x5B | 0x5C => self.win = is_down,
            _ if !is_down => {
                if self.held == key {
                    self.held = 0;
                }
            }
            // The same key again without letting go: it is only repeating.
            _ if self.held == key => {}
            _ => {
                self.held = key;
                self.forget_the_loose(is_held);
                let is_shortcut = self.win || self.alt || (self.ctrl && !self.alt_gr);
                if !is_shortcut && writes(key) {
                    self.count += 1;
                }
            }
        }
    }
}

impl Keys {
    /// After locking Windows, or answering to one of its warnings, nobody tells that they were let go: from
    /// then on everything would seem a shortcut.
    fn forget_the_loose(&mut self, is_held: impl Fn(VIRTUAL_KEY) -> bool) {
        self.ctrl &= is_held(VK_CONTROL);
        self.alt &= is_held(VK_LMENU);
        self.alt_gr &= is_held(VK_RMENU);
        self.win &= is_held(VK_LWIN) || is_held(VK_RWIN);
    }
}

/// Letters, digits, signs, space, Enter and Backspace.
fn writes(key: u16) -> bool {
    matches!(key, 0x08 | 0x0D | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

fn is_held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: it only gives a number.
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

thread_local! {
    static KEYS: RefCell<Keys> = RefCell::default();
}

/// Starts or stops hearing the keyboard. Windows sends the presses to `window` as WM_INPUT; there is no
/// hook, so nothing here can slow down or alter what you type.
pub fn listen_to_keys(window: HWND, is_on: bool) {
    KEYS.with_borrow_mut(|keys| *keys = Keys::default());
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: if is_on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if is_on { window } else { HWND::default() },
    };
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    // SAFETY: it is one device, of the size it says, and the window lasts as long as the program.
    if let Err(error) = unsafe { RegisterRawInputDevices(&[device], size) } {
        if is_on {
            crate::log(&format!("cannot hear the keyboard: {error}"));
        }
    }
}

/// Takes the news of a WM_INPUT.
pub fn hear_key(handle: isize) {
    let mut input = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let (input_at, handle) = (&mut input as *mut _ as _, HRAWINPUT(handle as _));
    // SAFETY: `size` is the room there is in `input`. With a handle that is not good, it only fails.
    let got = unsafe { GetRawInputData(handle, RID_INPUT, Some(input_at), &mut size, header) };
    // 1: a keyboard.
    if got != u32::MAX && input.header.dwType == 1 {
        // SAFETY: that is the part of it that keyboards fill in.
        let key = unsafe { input.data.keyboard };
        KEYS.with_borrow_mut(|keys| keys.hear(key.VKey, key.Flags, is_held));
    }
}

pub fn has_keys() -> bool {
    KEYS.with_borrow(|keys| keys.count > 0)
}

pub fn take_keys() -> u32 {
    KEYS.with_borrow_mut(|keys| std::mem::take(&mut keys.count))
}

// ── The computer ─────────────────────────────────────────────────────────────

pub fn idle() -> Duration {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: the size of `info` is in `info`.
    let is_known = unsafe { GetLastInputInfo(&mut info) }.as_bool();
    // SAFETY: it only gives a number.
    let now = unsafe { GetTickCount() };
    Duration::from_millis(if is_known { between(info.dwTime, now) } else { 0 })
}

/// Milliseconds from one moment to a later one, by a clock that starts over every 49 days. If they come in
/// the wrong order, because you have touched something just now, none: not 49 days.
fn between(before: u32, now: u32) -> u64 {
    (now.wrapping_sub(before) as i32).max(0) as u64
}

fn ticks(time: FILETIME) -> u64 {
    (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64
}

/// How busy the processor has been since the last time, from 0 to 1.
#[derive(Default)]
pub struct Processor {
    idle: u64,
    total: u64,
}

impl Processor {
    pub fn load(&mut self) -> f64 {
        let (mut idle, mut kernel, mut user) =
            (FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: the three answers are variables of ours.
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0.0;
        }
        // The kernel time counts the idle one in.
        let (idle, total) = (ticks(idle), ticks(kernel) + ticks(user));
        let (rested, passed) = (idle - self.idle, total - self.total);
        let is_first = self.total == 0;
        (self.idle, self.total) = (idle, total);
        if is_first || passed == 0 {
            0.0
        } else {
            1.0 - rested as f64 / passed as f64
        }
    }
}

/// (is running out, is on battery), or None without one.
pub fn battery() -> Option<(bool, bool)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the answer is a variable of ours.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    // 128: no battery. 255: unknown.
    if status.BatteryFlag >= 128 || status.BatteryLifePercent > 100 {
        return None;
    }
    let drains = status.ACLineStatus == 0;
    Some((drains && status.BatteryLifePercent <= 15, drains))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(presses: &[(u16, u16)]) -> u32 {
        let mut keys = Keys::default();
        for (key, flags) in presses {
            keys.hear(*key, *flags, |_| true);
        }
        keys.count
    }

    #[test]
    fn writing_counts_and_shortcuts_do_not() {
        assert_eq!(typed(&[(0x41, 0), (0x41, 1), (0x42, 0), (0x42, 1)]), 2);
        assert_eq!(typed(&[(0x11, 0), (0x31, 0), (0x31, 1), (0x11, 1)]), 0, "Ctrl+1");
        assert_eq!(typed(&[(0x12, 0), (0x41, 0)]), 0, "Alt+A");
        assert_eq!(typed(&[(0x5B, 0), (0x41, 0)]), 0, "Win+A");
        assert_eq!(typed(&[(0x25, 0), (0x74, 0)]), 0, "an arrow and F5");
    }

    #[test]
    fn alt_gr_writes_though_windows_calls_it_ctrl_alt() {
        assert_eq!(typed(&[(0x11, 0), (0x12, EXTENDED), (0x51, 0)]), 1);
    }

    #[test]
    fn a_key_pressed_right_now_is_not_49_days_away() {
        assert_eq!(between(1000, 61_000), 60_000);
        assert_eq!(between(1016, 1000), 0, "it came in between the two questions");
        assert_eq!(between(u32::MAX - 99, 900), 1000, "the clock has just started over");
    }

    #[test]
    fn a_modifier_let_go_where_it_could_not_hear_it_is_forgotten() {
        // Win + L locks Windows, and nobody tells that they were let go.
        let mut keys = Keys::default();
        keys.hear(0x5B, 0, |_| true);
        keys.hear(0x4C, 0, |key| key == VK_LWIN);
        assert_eq!(keys.count, 0);
        keys.hear(0x41, 0, |_| false);
        keys.hear(0x42, 0, |_| false);
        assert_eq!(keys.count, 2);
    }

    #[test]
    fn a_key_held_down_counts_once() {
        assert_eq!(typed(&[(0x41, 0), (0x41, 0), (0x41, 0), (0x41, 1), (0x41, 0)]), 2);
    }
}
