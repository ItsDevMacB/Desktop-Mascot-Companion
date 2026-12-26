//! Dealings with Windows: messages, the icon by the clock, the colour picker, starting up by itself.

use crate::panel::wide;
use crate::screen::{new_window, CLASS};
use crate::senses;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Controls::Dialogs::{ChooseColorW, CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Event {
    Press(f64, f64),
    Move(f64, f64),
    Release,
    AskMenu,
    TrayClick,
    TrayMenu,
    TrayGone,
    Hotkey,
    Screens,
    Theme,
    Resumed,
    Order(String),
    Media,
    PanelMove(Option<(i32, i32)>),
    PanelClick,
    PanelWheel(f32),
    PanelKey(u16),
    PanelPaint,
    PanelLeft,
    Quit,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    Main = 1,
    Grip = 2,
    Panel = 3,
}

pub const TRAY_MESSAGE: u32 = WM_APP + 1;
pub const MEDIA_MESSAGE: u32 = WM_APP + 2;
const ORDER_MARK: usize = 0xDE5C;
const HOTKEY: i32 = 1;

thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub fn next_event() -> Option<Event> {
    EVENTS.with_borrow_mut(VecDeque::pop_front)
}

fn tell(event: Event) -> LRESULT {
    EVENTS.with_borrow_mut(|events| events.push_back(event));
    LRESULT(0)
}

pub fn give_role(window: HWND, role: Role) {
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, role as isize) };
}

fn point(at: LPARAM) -> (i32, i32) {
    ((at.0 & 0xFFFF) as i16 as i32, (at.0 >> 16 & 0xFFFF) as i16 as i32)
}

/// Only takes note: whatever has to be done is done later, by the loop, when nothing else is going on.
extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let role = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) };
    let news = match role {
        1 => main_message(message, w, l),
        2 => grip_message(window, message, l),
        3 => panel_message(window, message, w, l),
        _ => None,
    };
    news.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, w, l) })
}

fn main_message(message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    Some(match message {
        WM_INPUT => {
            senses::hear_key(l.0);
            return None;
        }
        WM_HOTKEY => tell(Event::Hotkey),
        WM_DISPLAYCHANGE | WM_DPICHANGED => tell(Event::Screens),
        WM_SETTINGCHANGE => {
            tell(Event::Screens);
            tell(Event::Theme)
        }
        WM_POWERBROADCAST if w.0 as u32 == PBT_APMRESUMEAUTOMATIC => tell(Event::Resumed),
        TRAY_MESSAGE => match l.0 as u32 & 0xFFFF {
            NIN_SELECT => tell(Event::TrayClick),
            WM_CONTEXTMENU => tell(Event::TrayMenu),
            _ => LRESULT(0),
        },
        MEDIA_MESSAGE => tell(Event::Media),
        WM_COPYDATA => {
            let data = unsafe { &*(l.0 as *const COPYDATASTRUCT) };
            // Anybody can send one: short and with the right mark, or nothing.
            if data.dwData == ORDER_MARK && data.cbData <= 200 && !data.lpData.is_null() {
                let bytes = unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
                tell(Event::Order(String::from_utf8_lossy(bytes).into_owned()));
            }
            LRESULT(1)
        }
        WM_CLOSE | WM_ENDSESSION => tell(Event::Quit),
        _ if message != 0 && message == TASKBAR_CREATED.get() => tell(Event::TrayGone),
        _ => return None,
    })
}

fn grip_message(window: HWND, message: u32, l: LPARAM) -> Option<LRESULT> {
    let (x, y) = point(l);
    Some(match message {
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(window) };
            tell(Event::Press(x as f64, y as f64))
        }
        WM_MOUSEMOVE => tell(Event::Move(x as f64, y as f64)),
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            LRESULT(0)
        }
        // However it lost it: letting go of the button, or because of another window.
        WM_CAPTURECHANGED => tell(Event::Release),
        WM_RBUTTONUP => tell(Event::AskMenu),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()) };
            LRESULT(1)
        }
        _ => return None,
    })
}

fn panel_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    Some(match message {
        WM_PAINT => {
            let _ = unsafe { ValidateRect(Some(window), None) };
            tell(Event::PanelPaint)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut track) };
            tell(Event::PanelMove(Some(point(l))))
        }
        // WM_MOUSELEAVE
        0x02A3 => tell(Event::PanelMove(None)),
        WM_LBUTTONDOWN => {
            tell(Event::PanelMove(Some(point(l))));
            tell(Event::PanelClick)
        }
        WM_MOUSEWHEEL => tell(Event::PanelWheel((w.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32)),
        WM_KEYDOWN => tell(Event::PanelKey(w.0 as u16)),
        WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => tell(Event::PanelLeft),
        WM_CLOSE => tell(Event::PanelLeft),
        _ => return None,
    })
}

pub fn register() -> Result<()> {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
    }
    Ok(())
}

const MAIN_TITLE: PCWSTR = w!("Desk Buddy senses");

/// The window that nobody sees and gets everything that is not for the others.
pub fn main_window() -> Result<HWND> {
    let window = new_window(WS_POPUP, WS_EX_TOOLWINDOW)?;
    unsafe {
        SetWindowTextW(window, MAIN_TITLE)?;
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    }
    give_role(window, Role::Main);
    Ok(window)
}

/// Passes an order on to the one that is already running. False if there is none.
pub fn tell_running(order: &str) -> bool {
    let Ok(window) = (unsafe { FindWindowW(CLASS, MAIN_TITLE) }) else { return false };
    let order = if order.is_empty() { "menu" } else { order };
    let data = COPYDATASTRUCT { dwData: ORDER_MARK, cbData: order.len() as u32, lpData: order.as_ptr() as _ };
    let mut answer = 0;
    unsafe {
        let data = LPARAM(&data as *const _ as isize);
        SendMessageTimeoutW(window, WM_COPYDATA, WPARAM(0), data, SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
    }
    true
}

/// Ctrl + Alt + Shift + M hides it and brings it back.
pub fn claim_hotkey(window: HWND) {
    let keys = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
    if let Err(error) = unsafe { RegisterHotKey(Some(window), HOTKEY, keys, 'M' as u32) } {
        crate::log(&format!("the shortcut is taken: {error}"));
    }
}

// ── The icon by the clock ────────────────────────────────────────────────────

pub struct Tray {
    window: HWND,
    icon: HICON,
    tip: String,
}

fn copy_into(target: &mut [u16], text: &str) {
    let room = target.len() - 1;
    for (place, unit) in target.iter_mut().zip(text.encode_utf16().take(room)) {
        *place = unit;
    }
}

impl Tray {
    pub fn new(window: HWND, icon: HICON, tip: &str) -> Self {
        let tray = Self { window, icon, tip: tip.into() };
        tray.appear();
        tray
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: TRAY_MESSAGE,
            hIcon: self.icon,
            ..Default::default()
        };
        copy_into(&mut data.szTip, &self.tip);
        data
    }

    /// Also after the taskbar has been restarted, which forgets everybody.
    pub fn appear(&self) {
        let mut data = self.data();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    pub fn change(&mut self, icon: HICON) {
        let old = std::mem::replace(&mut self.icon, icon);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data());
            let _ = DestroyIcon(old);
        }
    }

    /// The menu of the right button. `items` are texts with a mark; gives the one that was chosen.
    pub fn menu(&self, items: &[(&str, bool)]) -> Option<usize> {
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (i, (text, is_on)) in items.iter().enumerate() {
                let mark = if *is_on { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(menu, MF_STRING | mark, i + 1, &wide(text));
            }
            let at = crate::screen::pointer();
            // Otherwise it would stay there when clicking elsewhere.
            let _ = SetForegroundWindow(self.window);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, at.x, at.y, None, self.window, None);
            let _ = DestroyMenu(menu);
            (chosen.0 as usize).checked_sub(1)
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.icon);
        }
    }
}

// ── Odds and ends ────────────────────────────────────────────────────────────

/// Asks for a colour with the dialog of Windows. Both are "#rrggbb".
pub fn pick_color(owner: HWND, current: &str) -> Option<String> {
    let rgb = u32::from_str_radix(current.trim_start_matches('#'), 16).unwrap_or(0xD97757);
    // Windows has them the other way around.
    let turned = |it: u32| (it & 0xFF) << 16 | it & 0xFF00 | it >> 16 & 0xFF;
    let mut customs = [COLORREF(0xFFFFFF); 16];
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: COLORREF(turned(rgb)),
        lpCustColors: customs.as_mut_ptr(),
        Flags: CC_ANYCOLOR | CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    let is_chosen = unsafe { ChooseColorW(&mut dialog) }.as_bool();
    is_chosen.then(|| format!("#{:06x}", turned(dialog.rgbResult.0)))
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("DeskBuddy");

pub fn starts_up() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

/// A copy of the program in a place of its own, %LOCALAPPDATA%\DeskBuddy, so that it still starts with
/// Windows after the download is moved or deleted.
fn settle() -> std::io::Result<std::path::PathBuf> {
    let current = std::env::current_exe()?;
    let home = std::env::var_os("LOCALAPPDATA").ok_or(std::io::ErrorKind::NotFound)?;
    let folder = std::path::Path::new(&home).join("DeskBuddy");
    let own = folder.join("desk-buddy.exe");
    std::fs::create_dir_all(&folder)?;
    let is_same = |a: &std::path::Path, b: &std::path::Path| {
        matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
    };
    if !is_same(&current, &own) {
        std::fs::copy(&current, &own)?;
    }
    Ok(own)
}

/// Starts with Windows, as part of the session of the user. Not as a service: those live in a session
/// with no screen, where nobody would see it.
pub fn start_up(is_on: bool) {
    let path = match if is_on { settle() } else { Ok(Default::default()) } {
        Ok(path) => path.display().to_string(),
        Err(error) => return crate::log(&format!("starting up with Windows could not be set: {error}")),
    };
    let done = unsafe {
        if is_on {
            let text: Vec<u16> = format!("\"{path}\" start").encode_utf16().chain([0]).collect();
            let size = (text.len() * 2) as u32;
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, REG_SZ.0, Some(text.as_ptr() as _), size)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME)
        }
    };
    if done.is_err() {
        crate::log(&format!("starting up with Windows could not be changed: {done:?}"));
    }
}
