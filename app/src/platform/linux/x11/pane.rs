//! The pieces that the windows are made of: a picture that the server keeps, which is what a window shows by
//! itself whenever more of it comes into view, and a window that is put somewhere with an outline.

use super::link::Link;
use super::shapes::{is_empty, rectangle};
use crate::geometry::Rect;
use crate::Fallible;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::*;

/// More than what the header of a request to paint takes.
const HEADER: usize = 64;

/// The picture of a window, as the server keeps it.
pub(super) struct Sheet {
    pixmap: Pixmap,
    window: Window,
}

fn bytes_of(pixels: &[u32]) -> &[u8] {
    // SAFETY: any pixel is four bytes, it is the same memory, and it lives for as long.
    unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast(), size_of_val(pixels)) }
}

impl Sheet {
    /// For a window of that size, with nothing on it.
    pub fn new(link: &Link, window: Window, (width, height): (i32, i32)) -> Fallible<Self> {
        let pixmap = link.conn.generate_id()?;
        let all = rectangle(&Rect { left: 0, top: 0, right: width, bottom: height });
        link.conn.create_pixmap(link.look.depth, pixmap, window, all.width, all.height)?;
        link.conn.poly_fill_rectangle(pixmap, link.gc, &[all])?;
        Ok(Self { pixmap, window })
    }

    /// Leaves an area of it as in `pixels`, which are those of the area and no others. It is not seen yet.
    pub fn put(&self, link: &Link, area: &Rect, pixels: &[u32]) -> Fallible {
        let width = area.width().max(1) as usize;
        let rows = ((link.conn.maximum_request_bytes() - HEADER) / (width * 4)).max(1);
        for (top, part) in (area.top..).step_by(rows).zip(pixels.chunks(rows * width)) {
            link.conn.put_image(
                ImageFormat::Z_PIXMAP,
                self.pixmap,
                link.gc,
                width as u16,
                (part.len() / width) as u16,
                area.left as i16,
                top as i16,
                0,
                link.look.depth,
                bytes_of(part),
            )?;
        }
        Ok(())
    }

    /// Shows what has been put in an area.
    pub fn show(&self, link: &Link, area: &Rect) -> Fallible {
        // Without saying it again, the server might have kept a copy of how it was.
        let aux = ChangeWindowAttributesAux::new().background_pixmap(self.pixmap);
        link.conn.change_window_attributes(self.window, &aux)?;
        let it = rectangle(area);
        link.conn.clear_area(false, self.window, it.x, it.y, it.width, it.height)?;
        Ok(())
    }

    pub fn discard(&self, link: &Link) -> Fallible {
        link.conn.free_pixmap(self.pixmap)?;
        Ok(())
    }
}

/// A window that window managers leave alone, and how it is at the moment.
pub(super) struct Pane {
    pub window: Window,
    pub at: Rect,
    /// The rectangles that its outline is made of, from its corner.
    outline: Option<Vec<Rect>>,
    pub is_mapped: bool,
}

impl Pane {
    pub fn new(window: Window) -> Self {
        Self { window, at: Rect::default(), outline: None, is_mapped: false }
    }

    /// Puts it there, with that outline. Without any it is not on the screen: some compositors take that for
    /// a window without an outline of its own.
    pub fn put(&mut self, link: &Link, at: Rect, outline: Vec<Rect>, is_wanted: bool) -> Fallible {
        let is_seen = is_wanted && !is_empty(&at) && !outline.is_empty();
        if !is_seen {
            return self.hide(link);
        }
        if self.at != at {
            let aux = ConfigureWindowAux::new().x(at.left).y(at.top);
            let has_grown = (self.at.width(), self.at.height()) != (at.width(), at.height());
            let size = (at.width() as u32, at.height() as u32);
            let aux = if has_grown { aux.width(size.0).height(size.1) } else { aux };
            link.conn.configure_window(self.window, &aux)?;
            self.at = at;
        }
        if self.outline.as_ref() != Some(&outline) {
            let parts: Vec<Rectangle> = outline.iter().map(rectangle).collect();
            let (how, which, order) = (SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED);
            link.conn.shape_rectangles(how, which, order, self.window, 0, 0, &parts)?;
            self.outline = Some(outline);
        }
        if !self.is_mapped {
            self.is_mapped = true;
            link.conn.map_window(self.window)?;
            self.raise(link)?;
        }
        Ok(())
    }

    pub fn hide(&mut self, link: &Link) -> Fallible {
        if std::mem::take(&mut self.is_mapped) {
            link.conn.unmap_window(self.window)?;
        }
        Ok(())
    }

    /// Above everything again.
    pub fn raise(&self, link: &Link) -> Fallible {
        if self.is_mapped {
            let aux = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
            link.conn.configure_window(self.window, &aux)?;
        }
        Ok(())
    }
}
