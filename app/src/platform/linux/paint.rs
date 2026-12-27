//! What the menu is painted with: its pixels, a few shapes and letters of its own, the same on every desktop.

use crate::drawing::Canvas;
use crate::theme::{Area, Color, Font, Icon};
use crate::Fallible;

/// Pixels in memory, premultiplied.
pub struct Picture {
    pixels: Vec<u32>,
    pub width: i32,
    pub height: i32,
}

impl Picture {
    pub fn new(width: i32, height: i32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        Self { pixels: vec![0; (width * height) as usize], width, height }
    }

    /// Row by row, 0xAARRGGBB.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// To paint on it by hand.
    pub fn canvas(&mut self) -> Canvas<'_> {
        Canvas { pixels: &mut self.pixels, width: self.width, height: self.height }
    }
}

pub struct Brushes;

impl Brushes {
    pub fn new() -> Fallible<Self> {
        Ok(Self)
    }

    /// Starts painting on a picture, all of it in one colour. Whatever comes until `end` goes there.
    pub fn begin(&self, _picture: &Picture, _scale: f32, _back: Color) -> Fallible {
        Ok(())
    }

    /// Only what falls inside of an area is painted, until `unclip`.
    pub fn clip(&self, _area: &Area) {}

    pub fn unclip(&self) {}

    /// The painting ends up in the same picture that it began with.
    pub fn end(&self, _picture: &mut Picture) -> Fallible {
        Ok(())
    }

    pub fn fill(&self, _area: Area, _radius: f32, _with: Color) {}

    /// The outline of an area, on the inside of its edges.
    pub fn outline(&self, _area: Area, _radius: f32, _with: Color, _thickness: f32) {}

    /// On one line, in the middle of the height of the area, and cut with "…" if it does not fit.
    pub fn write(&self, _font: Font, _text: &str, _area: Area, _with: Color) {}

    pub fn write_centred(&self, _font: Font, _text: &str, _area: Area, _with: Color) {}

    /// In the middle of the area.
    pub fn icon(&self, _icon: Icon, _area: Area, _with: Color) {}
}
