//! Monitors, pictures and the two windows of the pet: the drawing, which the pointer goes through, and
//! an invisible patch over its body, which is what you grab.

use crate::script::Drawing;
use std::path::Path;
use windows::core::{w, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("DeskBuddy");

// ── Monitors ─────────────────────────────────────────────────────────────────

/// A monitor. Sizes are in pixels at 100 %; `bounds` and `work` are the real ones.
#[derive(Clone, PartialEq)]
pub struct Output {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    /// Height of the taskbar, when it is at the bottom.
    pub taskbar: f64,
    pub bounds: RECT,
    pub work: RECT,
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
        bounds,
        work,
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

pub fn pointer() -> POINT {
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
    /// Leaves it in a file, as a BMP.
    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        const START: u32 = 54;
        let size = (self.width * self.height * 4) as u32;
        let mut bytes = b"BM".to_vec();
        let (width, height) = (self.width as u32, (-self.height) as u32);
        for number in [START + size, 0, START, 40, width, height, 1 | 32 << 16, 0, size, 0, 0, 0, 0]
        {
            bytes.extend(number.to_le_bytes());
        }
        self.pixels().iter().for_each(|pixel| bytes.extend((pixel | 0xFF00_0000).to_le_bytes()));
        std::fs::write(path, bytes)
    }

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

    pub fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: it only waits for Windows to be done with the picture.
        let _ = unsafe { GdiFlush() };
        // SAFETY: the bitmap is this large, lives as long as `self` and is reached only through it.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize) }
    }

    /// Paints a drawing with its corner at (x, y), without going out of `clip`.
    pub fn draw(&mut self, drawing: &Drawing, x: i32, y: i32, clip: RECT, dim: f32) {
        let (width, height) = (self.width, self.height);
        let pixels = self.pixels();
        for rect in drawing.as_chunks::<12>().0 {
            let side = |at: usize| i16::from_le_bytes([rect[at], rect[at + 1]]) as i32;
            let color = u32::from_le_bytes([rect[8], rect[9], rect[10], rect[11]]);
            let (left, right) =
                ((x + side(0)).max(clip.left).max(0), (x + side(4)).min(clip.right).min(width));
            let (top, bottom) =
                ((y + side(2)).max(clip.top).max(0), (y + side(6)).min(clip.bottom).min(height));
            if left >= right || top >= bottom {
                continue;
            }
            let alpha = ((color >> 24) as f32 * dim) as u32;
            for row in top..bottom {
                let line =
                    &mut pixels[(row * width + left) as usize..(row * width + right) as usize];
                if alpha >= 255 {
                    line.fill(color);
                } else {
                    line.iter_mut().for_each(|under| *under = over(color, alpha, *under));
                }
            }
        }
    }
}

/// A colour with some opacity over a premultiplied pixel.
fn over(color: u32, alpha: u32, under: u32) -> u32 {
    let rest = 255 - alpha;
    let mix =
        |shift: u32, top: u32| ((top * alpha + (under >> shift & 255) * rest + 127) / 255) << shift;
    mix(24, 255) | mix(16, color >> 16 & 255) | mix(8, color >> 8 & 255) | mix(0, color & 255)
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

/// Where a window is, and which part of its picture is in it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Spot {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    /// What has been left out on the left and at the top.
    skipped: (i32, i32),
}

impl Spot {
    fn new(x: i32, y: i32, (width, height): (i32, i32), within: Option<RECT>) -> Self {
        let edge = within.unwrap_or(RECT { left: x, top: y, right: x + width, bottom: y + height });
        let (left, top) = (x.max(edge.left), y.max(edge.top));
        let (right, bottom) = ((x + width).min(edge.right), (y + height).min(edge.bottom));
        Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
            skipped: (left - x, top - y),
        }
    }

    fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    fn has_same_part(&self, other: &Self) -> bool {
        (self.width, self.height, self.skipped) == (other.width, other.height, other.skipped)
    }
}

pub struct Layer {
    pub window: HWND,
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
            // As good as invisible, but the pointer finds it: it goes through what has no opacity at all.
            layer.picture.pixels().fill(0x0100_0000);
        }
        Ok(layer)
    }

    pub fn paint(&mut self, drawing: &Drawing) {
        self.picture.pixels().fill(0);
        let all = RECT { left: 0, top: 0, right: self.picture.width, bottom: self.picture.height };
        self.picture.draw(drawing, 0, 0, all, 1.0);
        self.spot = None;
    }

    /// Puts it there, with its latest picture. Whatever falls out of `within`, which is its monitor, is
    /// not seen on the next one.
    pub fn place(&mut self, x: i32, y: i32, within: Option<RECT>) {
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
    picture.pixels().fill(0);
    picture.draw(drawing, 0, 0, RECT { left: 0, top: 0, right: side, bottom: side }, 1.0);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_seen_beyond_its_monitor() {
        let monitor = Some(RECT { left: 0, top: 0, right: 1000, bottom: 800 });
        let inside = Spot::new(10, 20, (100, 50), monitor);
        assert_eq!(inside, Spot { x: 10, y: 20, width: 100, height: 50, skipped: (0, 0) });
        let right = Spot::new(960, 20, (100, 50), monitor);
        assert_eq!(right, Spot { x: 960, y: 20, width: 40, height: 50, skipped: (0, 0) });
        let corner = Spot::new(-30, -10, (100, 50), monitor);
        assert_eq!(corner, Spot { x: 0, y: 0, width: 70, height: 40, skipped: (30, 10) });
        assert!(Spot::new(1000, 20, (100, 50), monitor).is_empty());
        assert!(Spot::new(0, -50, (100, 50), monitor).is_empty());
        assert!(!Spot::new(5000, -50, (100, 50), None).is_empty(), "in your hand it goes anywhere");
        assert!(
            !inside.has_same_part(&right)
                && inside.has_same_part(&Spot::new(0, 0, (100, 50), monitor))
        );
    }

    #[test]
    fn solid_paint_covers_and_half_paint_mixes() {
        assert_eq!(over(0x00FF_FFFF, 255, 0xFF00_0000), 0xFFFF_FFFF);
        assert_eq!(over(0x00FF_0000, 0, 0xFF12_3456), 0xFF12_3456);
        assert_eq!(over(0x00FF_FFFF, 128, 0), 0x8080_8080);
    }
}
