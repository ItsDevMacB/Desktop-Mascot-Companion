//! The drawings that come out of the scripts, and how they get onto a picture: solid rectangles on
//! premultiplied pixels, 0xAARRGGBB.

use crate::geometry::Rect;
use std::path::Path;

/// 12 bytes per rectangle, as packed in prelude.luau.
pub type Drawing = Vec<u8>;

/// Pixels in memory, wherever each system keeps them.
pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: i32,
    pub height: i32,
}

impl Canvas<'_> {
    pub fn all(&self) -> Rect {
        Rect { left: 0, top: 0, right: self.width, bottom: self.height }
    }

    /// Paints a drawing with its corner at (x, y), without going out of `clip`.
    pub fn draw(&mut self, drawing: &Drawing, x: i32, y: i32, clip: Rect, dim: f32) {
        let (width, height) = (self.width, self.height);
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
                    &mut self.pixels[(row * width + left) as usize..(row * width + right) as usize];
                if alpha >= 255 {
                    line.fill(color);
                } else {
                    line.iter_mut().for_each(|under| *under = over(color, alpha, *under));
                }
            }
        }
    }

    /// Leaves it in a file, as a BMP.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        const START: u32 = 54;
        let size = (self.width * self.height * 4) as u32;
        let mut bytes = b"BM".to_vec();
        let (width, height) = (self.width as u32, (-self.height) as u32);
        for number in [START + size, 0, START, 40, width, height, 1 | 32 << 16, 0, size, 0, 0, 0, 0]
        {
            bytes.extend(number.to_le_bytes());
        }
        self.pixels.iter().for_each(|pixel| bytes.extend((pixel | 0xFF00_0000).to_le_bytes()));
        std::fs::write(path, bytes)
    }
}

/// A colour with some opacity over a premultiplied pixel.
fn over(color: u32, alpha: u32, under: u32) -> u32 {
    let rest = 255 - alpha;
    let mix =
        |shift: u32, top: u32| ((top * alpha + (under >> shift & 255) * rest + 127) / 255) << shift;
    mix(24, 255) | mix(16, color >> 16 & 255) | mix(8, color >> 8 & 255) | mix(0, color & 255)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rectangle, from (left, top) to (right, bottom).
    fn block([left, top, right, bottom]: [i16; 4], color: u32) -> Drawing {
        let sides = [left, top, right, bottom].into_iter().flat_map(i16::to_le_bytes);
        sides.chain(color.to_le_bytes()).collect()
    }

    #[test]
    fn solid_paint_covers_and_half_paint_mixes() {
        assert_eq!(over(0x00FF_FFFF, 255, 0xFF00_0000), 0xFFFF_FFFF);
        assert_eq!(over(0x00FF_0000, 0, 0xFF12_3456), 0xFF12_3456);
        assert_eq!(over(0x00FF_FFFF, 128, 0), 0x8080_8080);
    }

    #[test]
    fn paints_inside_of_its_clip_and_nowhere_else() {
        let mut pixels = [0u32; 16];
        let mut canvas = Canvas { pixels: &mut pixels, width: 4, height: 4 };
        let clip = Rect { left: 1, top: 1, right: 3, bottom: 9 };
        canvas.draw(&block([-5, -5, 9, 9], 0xFF11_2233), 0, 0, clip, 1.0);
        let painted: Vec<usize> = (0..16).filter(|at| pixels[*at] != 0).collect();
        assert_eq!(painted, [5, 6, 9, 10, 13, 14]);
        assert_eq!(pixels[5], 0xFF11_2233);
    }
}
