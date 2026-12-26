//! Monitors, pictures and the two windows of the pet: the drawing, which the pointer goes through, and
//! an invisible patch over its body, which is what you grab.

use crate::script::Drawing;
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

fn describe(monitor: HMONITOR) -> Option<Output> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(monitor, &mut info as *mut _ as _) }.ok().ok()?;
    let (mut dpi, mut same) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
    let (bounds, work, scale) = (info.monitorInfo.rcMonitor, info.monitorInfo.rcWork, dpi as f64 / 96.0);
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
        let list = unsafe { &mut *(list.0 as *mut Vec<Output>) };
        list.extend(describe(monitor));
        true.into()
    }
    let mut list: Vec<Output> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut list as *mut _ as isize)) };
    list
}

pub fn pointer() -> POINT {
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    at
}

/// The monitor you chose, or the one it is on already, or the one with the pointer.
pub fn choose_output(chosen: &str, current: &str) -> Option<Output> {
    let list = outputs();
    let named = |name: &str| list.iter().find(|output| output.name == name).cloned();
    named(chosen)
        .or_else(|| named(current))
        .or_else(|| describe(unsafe { MonitorFromPoint(pointer(), MONITOR_DEFAULTTOPRIMARY) }))
}

/// Whether something in fullscreen, a game or a film, covers that monitor.
pub fn is_covered(output: &Output) -> bool {
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() {
        return false;
    }
    let mut class = [0u16; 32];
    let length = unsafe { GetClassNameW(front, &mut class) }.max(0) as usize;
    // The desktop is as large as the screen too.
    if ["Progman", "WorkerW", "DeskBuddy"].contains(&String::from_utf16_lossy(&class[..length]).as_str()) {
        return false;
    }
    let mut rect = RECT::default();
    let known = unsafe { GetWindowRect(front, &mut rect) }.is_ok();
    let b = output.bounds;
    known && rect.left <= b.left && rect.top <= b.top && rect.right >= b.right && rect.bottom >= b.bottom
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
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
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
        let _ = unsafe { GdiFlush() };
        // The bitmap is this large and lives as long as `self`.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize) }
    }

    /// Paints a drawing with its corner at (x, y), without going out of `clip`.
    pub fn draw(&mut self, drawing: &Drawing, x: i32, y: i32, clip: RECT, dim: f32) {
        let (width, height) = (self.width, self.height);
        let pixels = self.pixels();
        for rect in drawing.chunks_exact(12) {
            let side = |at: usize| i16::from_le_bytes([rect[at], rect[at + 1]]) as i32;
            let color = u32::from_le_bytes([rect[8], rect[9], rect[10], rect[11]]);
            let (left, right) = ((x + side(0)).max(clip.left).max(0), (x + side(4)).min(clip.right).min(width));
            let (top, bottom) = ((y + side(2)).max(clip.top).max(0), (y + side(6)).min(clip.bottom).min(height));
            if left >= right || top >= bottom {
                continue;
            }
            let alpha = ((color >> 24) as f32 * dim) as u32;
            for row in top..bottom {
                let line = &mut pixels[(row * width + left) as usize..(row * width + right) as usize];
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
    let mix = |shift: u32, top: u32| ((top * alpha + (under >> shift & 255) * rest + 127) / 255) << shift;
    mix(24, 255) | mix(16, color >> 16 & 255) | mix(8, color >> 8 & 255) | mix(0, color & 255)
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

// ── The windows of the pet ───────────────────────────────────────────────────

pub struct Layer {
    pub window: HWND,
    picture: Picture,
    at: Option<(i32, i32)>,
    is_visible: bool,
}

pub fn new_window(style: WINDOW_STYLE, extended: WINDOW_EX_STYLE) -> Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        CreateWindowExW(extended, CLASS, w!("Desk Buddy"), style, 0, 0, 0, 0, None, None, Some(module.into()), None)
    }
}

impl Layer {
    /// `is_solid` for the pointer: the patch that is grabbed. The other one is as if it was not there.
    pub fn new(width: i32, height: i32, is_solid: bool) -> Result<Self> {
        let through = if is_solid { WINDOW_EX_STYLE(0) } else { WS_EX_TRANSPARENT };
        let window = new_window(WS_POPUP, WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | through)?;
        let mut layer = Self { window, picture: Picture::new(width, height)?, at: None, is_visible: false };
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
        self.at = None;
    }

    /// Puts it there, with its latest picture.
    pub fn place(&mut self, x: i32, y: i32) {
        if self.at == Some((x, y)) {
            return;
        }
        let is_new = self.at.is_none();
        self.at = Some((x, y));
        let moved = unsafe {
            if is_new {
                let size = SIZE { cx: self.picture.width, cy: self.picture.height };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                    ..Default::default()
                };
                let (to, from) = (POINT { x, y }, POINT::default());
                let source = Some(self.picture.dc);
                UpdateLayeredWindow(
                    self.window, None, Some(&to), Some(&size), source, Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA,
                )
            } else {
                let how = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
                SetWindowPos(self.window, None, x, y, 0, 0, how)
            }
        };
        if moved.is_err() {
            self.at = None;
        }
    }

    pub fn show(&mut self, is_visible: bool) {
        if self.is_visible != is_visible {
            self.is_visible = is_visible;
            let _ = unsafe { ShowWindow(self.window, if is_visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        }
    }

    /// Above everything again: other windows that are always on top end up over it.
    pub fn raise(&self) {
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let _ = unsafe { SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, how) };
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

/// An icon out of a drawing that is `side` pixels wide and tall.
pub fn icon(drawing: &Drawing, side: i32) -> Result<HICON> {
    let mut picture = Picture::new(side, side)?;
    picture.pixels().fill(0);
    picture.draw(drawing, 0, 0, RECT { left: 0, top: 0, right: side, bottom: side }, 1.0);
    unsafe {
        let mask = CreateBitmap(side, side, 1, 1, None);
        SelectObject(picture.dc, picture.before);
        let info = ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: picture.bitmap, ..Default::default() };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(mask.into());
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_paint_covers_and_half_paint_mixes() {
        assert_eq!(over(0x00FF_FFFF, 255, 0xFF00_0000), 0xFFFF_FFFF);
        assert_eq!(over(0x00FF_0000, 0, 0xFF12_3456), 0xFF12_3456);
        assert_eq!(over(0x00FF_FFFF, 128, 0), 0x8080_8080);
    }
}
