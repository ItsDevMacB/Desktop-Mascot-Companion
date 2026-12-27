//! Monitors, pictures and the two windows of the pet: the drawing, which the pointer goes through, and
//! an invisible patch over its body, which is what you grab.

use super::shell::{self, Role};
use crate::drawing::{Canvas, Drawing};
use crate::geometry::{Output, Rect, Spot};
use windows::core::{w, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("DeskBuddy");

// ── Monitors ─────────────────────────────────────────────────────────────────

fn rect_of(it: RECT) -> Rect {
    Rect { left: it.left, top: it.top, right: it.right, bottom: it.bottom }
}

pub fn describe(monitor: HMONITOR) -> Option<Output> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` says which of the two kinds it is by its size.
    unsafe { GetMonitorInfoW(monitor, &mut info as *mut _ as _) }.ok().ok()?;
    let (mut dpi, mut same) = (96, 96);
    // SAFETY: both answers are variables of ours.
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
    let (bounds, work, scale) =
        (info.monitorInfo.rcMonitor, info.monitorInfo.rcWork, dpi as f64 / 96.0);
    if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
        // Plugged in, but off.
        return None;
    }
    let name = String::from_utf16_lossy(&info.szDevice);
    Some(Output {
        name: name.trim_end_matches('\0').to_string(),
        width: (bounds.right - bounds.left) as f64 / scale,
        height: (bounds.bottom - bounds.top) as f64 / scale,
        scale,
        taskbar: (bounds.bottom - work.bottom) as f64 / scale,
        bounds: rect_of(bounds),
        work: rect_of(work),
    })
}

pub fn outputs() -> Vec<Output> {
    extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which outlives the enumeration and nobody else uses.
        let list = unsafe { &mut *(list.0 as *mut Vec<Output>) };
        list.extend(describe(monitor));
        true.into()
    }
    let mut list: Vec<Output> = Vec::new();
    let to = LPARAM(&mut list as *mut _ as isize);
    // SAFETY: `add` gets the pointer that it expects, and only until this returns.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), to) };
    list
}

fn pointer() -> POINT {
    let mut at = POINT::default();
    // SAFETY: the answer is a variable of ours.
    let _ = unsafe { GetCursorPos(&mut at) };
    at
}

/// The monitor with the pointer.
pub fn output_at_hand() -> Option<Output> {
    // SAFETY: it always answers with a monitor.
    describe(unsafe { MonitorFromPoint(pointer(), MONITOR_DEFAULTTOPRIMARY) })
}

/// The first of those monitors that is there, or else the one with the pointer.
pub fn choose_output(names: &[&str]) -> Option<Output> {
    let list = outputs();
    let named = |name: &&str| list.iter().find(|output| output.name == **name).cloned();
    names.iter().find_map(named).or_else(output_at_hand)
}

// ── Pictures ─────────────────────────────────────────────────────────────────

/// Pixels in memory that Windows can show.
pub struct Picture {
    pub dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u32,
    pub width: i32,
    pub height: i32,
}

impl Picture {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        let (width, height) = (width.max(1), height.max(1));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // From the top down.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `bits` is only used if there is a bitmap, and all of it is given back in `drop`, or here
        // if it goes wrong half way.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(error) => {
                    let _ = DeleteDC(dc);
                    return Err(error);
                }
            };
            let before = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, before, bits: bits as *mut u32, width, height })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: it only waits for Windows to be done with the picture.
        let _ = unsafe { GdiFlush() };
        // SAFETY: the bitmap is this large, lives as long as `self` and is reached only through it.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize) }
    }

    /// To paint on it by hand.
    pub fn canvas(&mut self) -> Canvas<'_> {
        let (width, height) = (self.width, self.height);
        Canvas { pixels: self.pixels(), width, height }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: all three are ours, and nobody uses them any more. The bitmap has to be out of the way
        // before it can be deleted.
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

// ── The windows of the pet ───────────────────────────────────────────────────

pub struct Layer {
    window: HWND,
    picture: Picture,
    /// Nothing after painting: Windows has not got the new picture yet.
    spot: Option<Spot>,
    is_wanted: bool,
    is_visible: bool,
}

pub fn new_window(style: WINDOW_STYLE, extended: WINDOW_EX_STYLE) -> Result<HWND> {
    // SAFETY: the class is registered before anything else, and it takes no data of ours along.
    unsafe {
        let module = GetModuleHandleW(None)?;
        CreateWindowExW(
            extended,
            CLASS,
            w!("Desk Buddy"),
            style,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )
    }
}

impl Layer {
    /// `is_solid` for the pointer: the patch that is grabbed. The other one is as if it was not there.
    pub fn new(width: i32, height: i32, is_solid: bool) -> Result<Self> {
        let through = if is_solid { WINDOW_EX_STYLE(0) } else { WS_EX_TRANSPARENT };
        let picture = Picture::new(width, height)?;
        let window = new_window(
            WS_POPUP,
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | through,
        )?;
        let mut layer = Self { window, picture, spot: None, is_wanted: false, is_visible: false };
        if is_solid {
            shell::give_role(window, Role::Grip);
            // As good as invisible, but the pointer finds it: it goes through what has no opacity at all.
            layer.picture.pixels().fill(0x0100_0000);
        }
        Ok(layer)
    }

    pub fn paint(&mut self, drawing: &Drawing) {
        let mut canvas = self.picture.canvas();
        canvas.pixels.fill(0);
        canvas.draw(drawing, 0, 0, canvas.all(), 1.0);
        self.spot = None;
    }

    /// Puts it there, with its latest picture. Whatever falls out of `within`, which is its monitor, is
    /// not seen on the next one.
    pub fn place(&mut self, x: i32, y: i32, within: Option<Rect>) {
        let spot = Spot::new(x, y, (self.picture.width, self.picture.height), within);
        if self.spot == Some(spot) {
            return;
        }
        let is_only_moved = self.spot.is_some_and(|before| before.has_same_part(&spot));
        self.spot = Some(spot);
        let done = if spot.is_empty() {
            Ok(())
        } else if is_only_moved {
            let how = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
            // SAFETY: the window is ours.
            unsafe { SetWindowPos(self.window, None, spot.x, spot.y, 0, 0, how) }
        } else {
            self.send(&spot)
        };
        if let Err(error) = done {
            crate::log(&format!("the pet cannot be put on the screen: {error}"));
            self.spot = None;
        }
        self.mind_visibility();
    }

    /// Gives Windows the picture, or the part of it that is seen.
    fn send(&self, spot: &Spot) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let to = POINT { x: spot.x, y: spot.y };
        let from = POINT { x: spot.skipped.0, y: spot.skipped.1 };
        let size = SIZE { cx: spot.width, cy: spot.height };
        // SAFETY: the window and the picture are ours, and the rest outlives the call.
        unsafe {
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&to),
                Some(&size),
                Some(self.picture.dc),
                Some(&from),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    /// How far its corner is from where it was put, because of what is not seen.
    pub fn skipped(&self) -> (i32, i32) {
        self.spot.map_or((0, 0), |spot| spot.skipped)
    }

    /// The one of its whole picture.
    pub fn size(&self) -> (i32, i32) {
        (self.picture.width, self.picture.height)
    }

    pub fn show(&mut self, is_wanted: bool) {
        self.is_wanted = is_wanted;
        self.mind_visibility();
    }

    fn mind_visibility(&mut self) {
        let is_visible = self.is_wanted && !self.spot.is_some_and(|spot| spot.is_empty());
        if self.is_visible != is_visible {
            self.is_visible = is_visible;
            let how = if is_visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
            // SAFETY: the window is ours.
            let _ = unsafe { ShowWindow(self.window, how) };
        }
    }

    /// Above everything again: other windows that are always on top end up over it.
    pub fn raise(&self) {
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: the window is ours.
        let _ = unsafe { SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, how) };
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: the window is ours, and nobody uses it any more.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

/// An icon out of a drawing that is `side` pixels wide and tall.
pub fn icon(drawing: &Drawing, side: i32) -> Result<HICON> {
    let mut picture = Picture::new(side, side)?;
    let mut canvas = picture.canvas();
    canvas.pixels.fill(0);
    canvas.draw(drawing, 0, 0, canvas.all(), 1.0);
    // SAFETY: the icon keeps copies of both bitmaps, so they can go as soon as it is made.
    unsafe {
        let mask = CreateBitmap(side, side, 1, 1, None);
        SelectObject(picture.dc, picture.before);
        let info = ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: picture.bitmap,
            ..Default::default()
        };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(mask.into());
        icon
    }
}
