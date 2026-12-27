//! Rounded rectangles and their outlines on premultiplied pixels, with smooth corners and edges on whole
//! pixels.

use crate::geometry::Rect;
use crate::theme::{Area, Color};

/// Where the painting is done, in real pixels.
pub struct Surface {
    pub pixels: Vec<u32>,
    pub width: i32,
    pub height: i32,
    /// Real pixels for each one at 100 %.
    pub scale: f32,
    /// Nothing is painted out of it. It is never larger than the whole.
    pub clip: Rect,
}

impl Default for Surface {
    fn default() -> Self {
        Self { pixels: Vec::new(), width: 0, height: 0, scale: 1.0, clip: Rect::default() }
    }
}

/// A colour ready to be laid on pixels.
#[derive(Clone, Copy)]
pub struct Paint {
    rgb: u32,
    alpha: f32,
}

impl From<Color> for Paint {
    fn from(it: Color) -> Self {
        let part = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
        Self { rgb: part(it.r) << 16 | part(it.g) << 8 | part(it.b), alpha: it.a.clamp(0.0, 1.0) }
    }
}

impl Paint {
    /// Over a pixel that it covers as much as `cover` says, from 0 to 255.
    fn over(self, cover: u32, under: u32) -> u32 {
        let alpha = (self.alpha * cover as f32).round() as u32;
        if alpha >= 255 {
            return 0xFF00_0000 | self.rgb;
        }
        let rest = 255 - alpha;
        let mix = |shift: u32, top: u32| {
            ((top * alpha + (under >> shift & 255) * rest + 127) / 255) << shift
        };
        let rgb = self.rgb;
        mix(24, 255) | mix(16, rgb >> 16 & 255) | mix(8, rgb >> 8 & 255) | mix(0, rgb & 255)
    }
}

/// A rectangle on whole pixels, with round corners.
#[derive(Clone, Copy)]
struct Round {
    edges: Rect,
    radius: f32,
}

impl Round {
    /// The radius never goes past half of the shortest side.
    fn new(edges: Rect, radius: f32) -> Self {
        let half = edges.width().min(edges.height()).max(0) as f32 / 2.0;
        Self { edges, radius: radius.clamp(0.0, half) }
    }

    /// How much of a pixel is inside, from 0 to 1, going by how far its centre is from the corner.
    fn cover(&self, x: i32, y: i32) -> f32 {
        let Rect { left, top, right, bottom } = self.edges;
        if x < left || x >= right || y < top || y >= bottom {
            return 0.0;
        }
        let (x, y, radius) = (x as f32 + 0.5, y as f32 + 0.5, self.radius);
        let dx = (left as f32 + radius - x).max(x - (right as f32 - radius));
        let dy = (top as f32 + radius - y).max(y - (bottom as f32 - radius));
        if dx <= 0.0 || dy <= 0.0 {
            return 1.0;
        }
        (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0)
    }
}

impl Surface {
    pub fn begin(&mut self, width: i32, height: i32, scale: f32, back: Color) {
        (self.width, self.height, self.scale) = (width, height, scale);
        self.clip = self.all();
        let back = Paint::from(back).over(255, 0);
        self.pixels.clear();
        self.pixels.resize((width * height) as usize, back);
    }

    pub fn all(&self) -> Rect {
        Rect { left: 0, top: 0, right: self.width, bottom: self.height }
    }

    /// An area at 100 % on the pixels of the screen.
    pub fn whole(&self, area: &Area) -> Rect {
        let whole = |it: f32| (it * self.scale).round() as i32;
        Rect {
            left: whole(area.left),
            top: whole(area.top),
            right: whole(area.right),
            bottom: whole(area.bottom),
        }
    }

    /// What is left of a rectangle inside of the clip.
    pub fn within(&self, it: Rect) -> Rect {
        let left = it.left.max(self.clip.left);
        let top = it.top.max(self.clip.top);
        let right = it.right.min(self.clip.right).max(left);
        let bottom = it.bottom.min(self.clip.bottom).max(top);
        Rect { left, top, right, bottom }
    }

    pub fn fill(&mut self, area: &Area, radius: f32, with: Color) {
        let shape = Round::new(self.whole(area), radius * self.scale);
        self.draw(shape, None, with.into());
    }

    /// A line of whole pixels along the inside of the edges. Its corners are those of a line of that radius
    /// drawn through its middle, as Direct2D has them.
    pub fn outline(&mut self, area: &Area, radius: f32, with: Color, thickness: f32) {
        let edges = self.whole(area);
        let thickness = (thickness * self.scale).round().max(1.0);
        let radius = radius * self.scale;
        let by = thickness as i32;
        let inside = Rect {
            left: edges.left + by,
            top: edges.top + by,
            right: edges.right - by,
            bottom: edges.bottom - by,
        };
        let outer = Round::new(edges, radius + thickness / 2.0);
        let hole = Round::new(inside, radius - thickness / 2.0);
        self.draw(outer, Some(hole), with.into());
    }

    /// Paints a shape without what is inside of its hole. Only the pixels by its two sides are looked at one
    /// by one: all of those in between, in a row, are the same.
    fn draw(&mut self, shape: Round, hole: Option<Round>, paint: Paint) {
        let seen = self.within(shape.edges);
        let line = hole.map_or(0.0, |it| (it.edges.left - shape.edges.left) as f32);
        let inner = hole.map_or(0.0, |it| it.radius);
        let side = shape.radius.max(line + inner).ceil() as i32;
        let start = (shape.edges.left + side).clamp(seen.left, seen.right);
        let end = (shape.edges.right - side).clamp(start, seen.right);
        for y in seen.top..seen.bottom {
            let cover = |x| {
                let it = shape.cover(x, y) - hole.map_or(0.0, |hole| hole.cover(x, y));
                (it.clamp(0.0, 1.0) * 255.0).round() as u32
            };
            for x in (seen.left..start).chain(end..seen.right) {
                self.dot(x, y, paint, cover(x));
            }
            if start < end {
                self.run(start, end, y, paint, cover(start));
            }
        }
    }

    /// One pixel, which has to be inside of the picture.
    fn dot(&mut self, x: i32, y: i32, paint: Paint, cover: u32) {
        if cover > 0 {
            let pixel = &mut self.pixels[(y * self.width + x) as usize];
            *pixel = paint.over(cover, *pixel);
        }
    }

    /// Part of a row, all of it covered as much.
    fn run(&mut self, left: i32, right: i32, y: i32, paint: Paint, cover: u32) {
        if cover == 0 {
            return;
        }
        let row = (y * self.width) as usize;
        let line = &mut self.pixels[row + left as usize..row + right as usize];
        if cover == 255 && paint.alpha >= 1.0 {
            line.fill(paint.over(255, 0));
        } else {
            line.iter_mut().for_each(|pixel| *pixel = paint.over(cover, *pixel));
        }
    }

    /// Lays a shape that is already worked out, as the one of a letter, with its corner at (left, top).
    pub fn stamp(&mut self, (left, top): (i32, i32), width: i32, covers: &[u8], paint: Paint) {
        if width <= 0 {
            return;
        }
        let height = covers.len() as i32 / width;
        let seen = self.within(Rect { left, top, right: left + width, bottom: top + height });
        for y in seen.top..seen.bottom {
            for x in seen.left..seen.right {
                let cover = covers[((y - top) * width + x - left) as usize];
                self.dot(x, y, paint, u32::from(cover));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{color, rect};

    fn painted(paint: impl Fn(&mut Surface)) -> Surface {
        let mut surface = Surface::default();
        surface.begin(20, 12, 1.0, color(0));
        paint(&mut surface);
        surface
    }

    /// The red of a pixel: with white paint on black, how much of it is covered.
    fn at(surface: &Surface, x: i32, y: i32) -> u32 {
        surface.pixels[(y * surface.width + x) as usize] >> 16 & 255
    }

    #[test]
    fn round_corners_are_smooth_and_the_same_on_all_four() {
        let it = painted(|it| it.fill(&rect(0.0, 0.0, 20.0, 12.0), 4.0, color(0xFFFFFF)));
        assert_eq!(at(&it, 0, 0), 0);
        assert!((1..255).contains(&at(&it, 1, 1)), "{}", at(&it, 1, 1));
        assert_eq!((at(&it, 10, 0), at(&it, 0, 6), at(&it, 19, 5)), (255, 255, 255));
        for (x, y) in [(1, 1), (2, 0), (0, 3)] {
            let same = [at(&it, 19 - x, y), at(&it, x, 11 - y), at(&it, 19 - x, 11 - y)];
            assert_eq!(same, [at(&it, x, y); 3]);
        }
    }

    #[test]
    fn an_outline_stays_inside_and_leaves_the_middle() {
        let it = painted(|it| it.outline(&rect(2.0, 2.0, 16.0, 8.0), 0.0, color(0xFFFFFF), 2.0));
        assert_eq!((at(&it, 10, 2), at(&it, 10, 3), at(&it, 10, 4)), (255, 255, 0));
        assert_eq!(
            (at(&it, 2, 6), at(&it, 3, 6), at(&it, 4, 6), at(&it, 17, 6)),
            (255, 255, 0, 255)
        );
        assert_eq!((at(&it, 1, 6), at(&it, 10, 1), at(&it, 18, 6)), (0, 0, 0));
    }

    #[test]
    fn a_thin_line_never_gets_thinner_than_a_pixel() {
        let it = painted(|it| it.outline(&rect(0.0, 0.0, 20.0, 12.0), 5.0, color(0xFFFFFF), 0.2));
        assert_eq!((at(&it, 10, 0), at(&it, 10, 1)), (255, 0));
    }

    #[test]
    fn half_paint_mixes_with_what_is_under() {
        let half = Color { a: 0.5, ..color(0xFFFFFF) };
        let it = painted(|it| it.fill(&rect(0.0, 0.0, 20.0, 12.0), 0.0, half));
        assert_eq!(it.pixels[0], 0xFF80_8080);
    }
}
