//! Dealings with Windows: its messages, the icon by the clock, its menu and the colour picker.

use super::others::process_of;
use super::screen::{icon, new_window, CLASS};
use super::{senses, toast};
use crate::drawing::Drawing;
use crate::event::{Event, Key, Notice, PanelEvent, TrayItem};
use crate::platform::Wake;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;
use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{
    ChooseColorW, CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The main window: whoever has it can wake the loop up.
pub type Main = HWND;

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    Main = 1,
    Grip = 2,
    Panel = 3,
}

const TRAY_MESSAGE: u32 = WM_APP + 1;
const MEDIA_MESSAGE: u32 = WM_APP + 2;
const BEAT_MESSAGE: u32 = WM_APP + 3;
const CHOICE_MESSAGE: u32 = WM_APP + 4;
const COLOR_MESSAGE: u32 = WM_APP + 5;
const UPDATE_MESSAGE: u32 = WM_APP + 6;
const CHAT_MESSAGE: u32 = WM_APP + 7;
/// Goes along with a colour, to tell black from nothing.
const IS_CHOSEN: usize = 1 << 24;
const ORDER_MARK: usize = 0xDE5C;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const HOTKEY: i32 = 1;

thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    /// The orders of the menu of the icon that is open, from top to bottom.
    static CHOICES: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

pub fn next_event() -> Option<Event> {
    EVENTS.with_borrow_mut(VecDeque::pop_front)
}

fn tell(event: Event) -> LRESULT {
    EVENTS.with_borrow_mut(|events| events.push_back(event));
    LRESULT(0)
}

pub fn give_role(window: HWND, role: Role) {
    // SAFETY: the window is ours. What is kept there is a number, and it is never taken for a pointer.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, role as isize) };
}

fn point(at: LPARAM) -> (i32, i32) {
    ((at.0 & 0xFFFF) as i16 as i32, (at.0 >> 16 & 0xFFFF) as i16 as i32)
}

/// Only takes note: whatever has to be done is done later, by the loop, when nothing else is going on.
extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: it is the number of above, or a zero until there is one.
    let role = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) };
    let news = match role {
        1 => main_message(message, w, l),
        2 => grip_message(window, message, l),
        3 => panel_message(window, message, w, l),
        _ => None,
    };
    // SAFETY: they are the ones that Windows has just given.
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
            NIN_KEYSELECT => tell(Event::TrayKey),
            WM_CONTEXTMENU => {
                let (x, y) = point(LPARAM(w.0 as isize));
                tell(Event::TrayMenu(x, y))
            }
            // A click on something that it has said.
            NIN_BALLOONUSERCLICK => tell(Event::Order("open".into())),
            _ => LRESULT(0),
        },
        MEDIA_MESSAGE => tell(Event::Media),
        BEAT_MESSAGE => tell(Event::Beat),
        UPDATE_MESSAGE => tell(Event::Update),
        CHAT_MESSAGE => tell(Event::Chat),
        // From one on, or zero if it was none of them.
        CHOICE_MESSAGE => {
            let order =
                CHOICES.with_borrow(|them| w.0.checked_sub(1).and_then(|i| them.get(i)).copied());
            tell(Event::TrayChoice(order))
        }
        COLOR_MESSAGE => {
            let color = (w.0 & IS_CHOSEN != 0).then(|| format!("#{:06x}", w.0 & 0xFF_FFFF));
            tell(Event::Color(color))
        }
        WM_COPYDATA => {
            // SAFETY: with this message, Windows gives a copy of what was sent, which is good until it is
            // answered.
            let data = unsafe { (l.0 as *const COPYDATASTRUCT).as_ref() }?;
            // Anybody can send one: short and with the right mark, or nothing.
            if data.dwData == ORDER_MARK && data.cbData <= 200 && !data.lpData.is_null() {
                let (start, length) = (data.lpData as *const u8, data.cbData as usize);
                // SAFETY: the bytes are part of that copy, and are as many as it says.
                let bytes = unsafe { std::slice::from_raw_parts(start, length) };
                tell(Event::Order(String::from_utf8_lossy(bytes).into_owned()));
            }
            LRESULT(1)
        }
        WM_CLOSE => tell(Event::Quit),
        // With a zero, somebody has called the shutdown off.
        WM_ENDSESSION if w.0 != 0 => tell(Event::Quit),
        _ if message != 0 && message == TASKBAR_CREATED.get() => tell(Event::TrayGone),
        _ => return None,
    })
}

fn grip_message(window: HWND, message: u32, l: LPARAM) -> Option<LRESULT> {
    let (x, y) = point(l);
    Some(match message {
        WM_LBUTTONDOWN => {
            // SAFETY: the window is ours.
            unsafe { SetCapture(window) };
            tell(Event::Press(x as f64, y as f64))
        }
        WM_MOUSEMOVE => tell(Event::Move(x as f64, y as f64)),
        WM_LBUTTONUP => {
            // SAFETY: without the capture, it does nothing.
            let _ = unsafe { ReleaseCapture() };
            LRESULT(0)
        }
        // However it lost it: letting go of the button, or because of another window.
        WM_CAPTURECHANGED => tell(Event::Release),
        WM_RBUTTONUP => tell(Event::AskMenu),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            // SAFETY: that cursor belongs to Windows and is always there.
            unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()) };
            LRESULT(1)
        }
        _ => return None,
    })
}

fn panel_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    Some(match message {
        WM_PAINT => {
            // SAFETY: the window is ours.
            let _ = unsafe { ValidateRect(Some(window), None) };
            tell(Event::Panel(PanelEvent::Paint))
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            // SAFETY: the size of `track` is in `track`, and the window is ours.
            let _ = unsafe { TrackMouseEvent(&mut track) };
            tell(Event::Panel(PanelEvent::Move(Some(point(l)))))
        }
        // WM_MOUSELEAVE
        0x02A3 => tell(Event::Panel(PanelEvent::Move(None))),
        WM_LBUTTONDOWN => {
            tell(Event::Panel(PanelEvent::Move(Some(point(l)))));
            tell(Event::Panel(PanelEvent::Click))
        }
        WM_MOUSEWHEEL => {
            let notches = (w.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32;
            tell(Event::Panel(PanelEvent::Wheel(notches)))
        }
        WM_KEYDOWN => tell(Event::Panel(PanelEvent::Key(key_of(w.0 as u16)?))),
        WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => tell(Event::Panel(PanelEvent::Left)),
        WM_CLOSE => tell(Event::Panel(PanelEvent::Left)),
        _ => return None,
    })
}

/// What the menu understands by that key, if anything.
fn key_of(key: u16) -> Option<Key> {
    Some(match VIRTUAL_KEY(key) {
        VK_ESCAPE => Key::Escape,
        VK_TAB if is_shift_down() => Key::Previous,
        VK_LEFT | VK_UP => Key::Previous,
        VK_TAB | VK_RIGHT | VK_DOWN => Key::Next,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_RETURN | VK_SPACE => Key::Choose,
        _ => return None,
    })
}

// ── The main window ──────────────────────────────────────────────────────────

/// Whatever has to be done before anything else. Gives the main window.
pub fn prepare() -> Result<Main> {
    // SAFETY: it is done once, on the main thread and before there is any window.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    toast::introduce();
    register()?;
    main_window()
}

fn register() -> Result<()> {
    // SAFETY: `procedure` is there for as long as the program, and Windows copies the rest.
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
/// How long another one gets to take an order, in milliseconds.
const PATIENCE: u32 = 2000;

/// The window that nobody sees and gets everything that is not for the others.
fn main_window() -> Result<HWND> {
    let window = new_window(WS_POPUP, WS_EX_TOOLWINDOW)?;
    // SAFETY: the window is ours, and both texts are constants.
    unsafe {
        SetWindowTextW(window, MAIN_TITLE)?;
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    }
    give_role(window, Role::Main);
    Ok(window)
}

/// The main window of the one that is already running, if there is one.
pub fn running() -> Option<HWND> {
    // SAFETY: both texts are constants.
    unsafe { FindWindowW(CLASS, MAIN_TITLE) }.ok()
}

/// Passes an order on to the one that is already running. Says whether it has got it.
pub fn pass_on(window: HWND, order: &str) -> bool {
    let order = if order.is_empty() { "menu" } else { order };
    let data = COPYDATASTRUCT {
        dwData: ORDER_MARK,
        cbData: order.len() as u32,
        lpData: order.as_ptr() as _,
    };
    let data = LPARAM(&data as *const _ as isize);
    // SAFETY: Windows copies the order before this returns.
    unsafe {
        // Whoever opens a program is allowed to put a window in front of you, and it is the other one that
        // will. Otherwise its menu would open with no keyboard, and would not close by clicking elsewhere.
        let _ = AllowSetForegroundWindow(process_of(window));
        let (how, nothing) = (SMTO_ABORTIFHUNG, WPARAM(0));
        SendMessageTimeoutW(window, WM_COPYDATA, nothing, data, how, PATIENCE, None).0 != 0
    }
}

fn post(window: isize, message: u32, number: usize) {
    // SAFETY: with a window that is no longer there, it only fails.
    let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(number), LPARAM(0)) };
}

/// Lets another thread wake the loop up.
pub fn waker(main: Main, wake: Wake) -> impl Fn() + Send + 'static {
    let window = main.0 as isize;
    let message = match wake {
        Wake::Media => MEDIA_MESSAGE,
        Wake::Beat => BEAT_MESSAGE,
        Wake::Update => UPDATE_MESSAGE,
        Wake::Chat => CHAT_MESSAGE,
    };
    move || post(window, message, 0)
}

/// Sleeps for as long as that, or until there is news, and takes note of it.
pub fn sleep(rest: Duration) {
    let rest = rest.as_millis().min(1000) as u32;
    let mut message = MSG::default();
    // SAFETY: the messages are for the windows of this thread, and `procedure` is the one that gets them.
    unsafe {
        MsgWaitForMultipleObjectsEx(None, rest, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// Waits until the display is done with the picture before, so that things move smoothly.
pub fn wait_for_display() {
    // SAFETY: it only waits.
    let _ = unsafe { DwmFlush() };
}

fn is_shift_down() -> bool {
    // SAFETY: it only gives a number.
    unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 }
}

/// Ctrl + Alt + Shift + M hides it and brings it back.
pub fn claim_hotkey(main: Main) {
    let keys = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
    // SAFETY: the window is ours.
    if let Err(error) = unsafe { RegisterHotKey(Some(main), HOTKEY, keys, 'M' as u32) } {
        crate::log(&format!("the shortcut is taken: {error}"));
    }
}

// ── The icon by the clock ────────────────────────────────────────────────────

pub struct Tray {
    window: Main,
    icon: HICON,
    tip: String,
    is_there: bool,
    items: Vec<TrayItem>,
}

/// Says something where Windows says things, with its buttons if it has been installed. Otherwise, or if
/// that does not work, by the icon and without them.
pub fn notify(window: Main, notice: &Notice) -> Result<()> {
    if !toast::is_known() {
        return notify_by_icon(window, notice);
    }
    toast::show(notice).or_else(|error| {
        crate::log(&format!("Windows does not take its notice: {error}"));
        notify_by_icon(window, notice)
    })
}

fn notify_by_icon(window: Main, notice: &Notice) -> Result<()> {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_USER | NIIF_RESPECT_QUIET_TIME,
        ..Default::default()
    };
    copy_into(&mut data.szInfoTitle, &notice.title);
    copy_into(&mut data.szInfo, &notice.body);
    // SAFETY: the window is ours, and Windows copies the rest.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.ok()
}

/// Opens a page in the browser of the user.
pub fn open(address: &str) {
    let address = HSTRING::from(address);
    // SAFETY: the texts outlive the call.
    let how = unsafe {
        ShellExecuteW(None, w!("open"), &address, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    // Anything up to there is an error.
    if how.0 as usize <= 32 {
        crate::log(&format!("the page does not open: {}", how.0 as usize));
    }
}

fn copy_into(target: &mut [u16], text: &str) {
    let room = target.len() - 1;
    for (place, unit) in target.iter_mut().zip(text.encode_utf16().take(room)) {
        *place = unit;
    }
}

impl Tray {
    /// How large its icon is, in pixels.
    pub fn side() -> i32 {
        // SAFETY: it only gives a number.
        unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16)
    }

    /// `drawing` is `side` pixels wide and tall.
    pub fn new(window: Main, drawing: &Drawing, tip: &str) -> Result<Self> {
        let icon = icon(drawing, Self::side())?;
        let (tip, items) = (tip.into(), Vec::new());
        let mut tray = Self { window, icon, tip, is_there: false, items };
        tray.appear();
        Ok(tray)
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
    pub fn appear(&mut self) {
        let mut data = self.data();
        // SAFETY: the window and the icon are ours, and Windows copies the rest.
        unsafe {
            // It cannot be added if it was there all along.
            self.is_there = Shell_NotifyIconW(NIM_ADD, &data).as_bool()
                || Shell_NotifyIconW(NIM_MODIFY, &data).as_bool();
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    /// Right after signing in, the taskbar may be too busy to take it: it is asked again.
    pub fn insist(&mut self) {
        if !self.is_there {
            self.appear();
            let how =
                if self.is_there { "has the icon at last" } else { "does not take the icon yet" };
            crate::log(&format!("the taskbar {how}"));
        }
    }

    pub fn change(&mut self, drawing: &Drawing) -> Result<()> {
        let old = std::mem::replace(&mut self.icon, icon(drawing, Self::side())?);
        // SAFETY: both icons are ours, and by then nobody uses the old one.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data());
            let _ = DestroyIcon(old);
        }
        Ok(())
    }

    /// What there will be in its menu.
    pub fn offer(&mut self, items: Vec<TrayItem>) {
        self.items = items;
    }

    /// Opens its menu there. The one that is chosen comes as an event, or none. Says whether it has opened.
    pub fn ask(&self, at: (i32, i32)) -> bool {
        CHOICES.with_borrow_mut(|them| *them = self.items.iter().map(|it| it.order).collect());
        let items: Vec<_> = self.items.iter().map(|it| (it.text.clone(), it.is_on)).collect();
        aside(self.window, CHOICE_MESSAGE, move || {
            show_menu(at, &items).unwrap_or_else(|error| {
                crate::log(&format!("the menu of the icon does not open: {error}"));
                0
            })
        })
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: the icon is ours, and nobody uses it any more.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.icon);
        }
    }
}

// ── What keeps you busy for a while ──────────────────────────────────────────

/// Shows something that does not return until you are done with it, on a thread of its own: the pet goes on
/// with its life meanwhile. The number that comes out of it gets to the main window with that message. Says
/// whether it could.
fn aside(main: HWND, message: u32, show: impl FnOnce() -> usize + Send + 'static) -> bool {
    let main = main.0 as isize;
    let show = move || {
        // Whatever happens in there, there is somebody waiting for an answer.
        let number = catch_unwind(AssertUnwindSafe(show)).unwrap_or_default();
        post(main, message, number);
    };
    let started = std::thread::Builder::new().name("aside".into()).spawn(show);
    if let Err(error) = &started {
        crate::log(&format!("no room for anything else: {error}"));
    }
    started.is_ok()
}

fn show_menu((x, y): (i32, i32), items: &[(String, bool)]) -> Result<usize> {
    // SAFETY: the window and the menu are ours, and both are given back here. If there is no menu, Windows
    // does it with the window as soon as the thread is over.
    unsafe {
        let window = new_window(WS_POPUP, WS_EX_TOOLWINDOW)?;
        let menu = CreatePopupMenu()?;
        let filled = items.iter().enumerate().try_for_each(|(i, (text, is_on))| {
            let mark = if *is_on { MF_CHECKED } else { MF_UNCHECKED };
            AppendMenuW(menu, MF_STRING | mark, i + 1, &HSTRING::from(text))
        });
        let chosen = filled.map(|()| {
            // Otherwise it would stay there when clicking elsewhere.
            let _ = SetForegroundWindow(window);
            let how = TPM_RETURNCMD | TPM_NONOTIFY;
            TrackPopupMenu(menu, how, x, y, None, window, None).0 as usize
        });
        let _ = DestroyMenu(menu);
        let _ = DestroyWindow(window);
        chosen
    }
}

/// Opens the colour dialog of Windows over a window. The one that is chosen comes as an event, or none.
/// Says whether it has opened.
pub fn ask_color(main: HWND, owner: HWND, current: &str) -> bool {
    let current = u32::from_str_radix(current.trim_start_matches('#'), 16).unwrap_or(0xD97757);
    let owner = owner.0 as isize;
    aside(main, COLOR_MESSAGE, move || {
        choose_color(HWND(owner as _), current).map_or(0, |color| color as usize | IS_CHOSEN)
    })
}

fn choose_color(owner: HWND, current: u32) -> Option<u32> {
    // Windows has them the other way around.
    let turned = |it: u32| (it & 0xFF) << 16 | it & 0xFF00 | it >> 16 & 0xFF;
    let mut customs = [COLORREF(0xFFFFFF); 16];
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: COLORREF(turned(current)),
        lpCustColors: customs.as_mut_ptr(),
        Flags: CC_ANYCOLOR | CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    // SAFETY: the sixteen colours outlive the dialog, which is over when this returns.
    let is_chosen = unsafe { ChooseColorW(&mut dialog) }.as_bool();
    is_chosen.then(|| turned(dialog.rgbResult.0))
}
