//! Where things have to go for their pixels to be the ones of the display, and which part of a drawing has
//! to go to the screen.

use crate::drawing::Drawing;
use crate::geometry::Rect;

/// A scale of 100 %, as Wayland tells them: in 120ths.
pub(super) const WHOLE: u32 = 120;

pub(super) fn area(left: i32, top: i32, width: i32, height: i32) -> Rect {
    Rect { left, top, right: left + width, bottom: top + height }
}

pub(super) fn is_empty(it: Rect) -> bool {
    it.left >= it.right || it.top >= it.bottom
}

/// What both of them have in common. Nothing at all is always the same nothing.
pub(super) fn meet(one: Rect, other: Rect) -> Rect {
    let both = Rect {
        left: one.left.max(other.left),
        top: one.top.max(other.top),
        right: one.right.min(other.right),
        bottom: one.bottom.min(other.bottom),
    };
    if is_empty(both) {
        Rect::default()
    } else {
        both
    }
}

/// The smallest one with both of them inside.
fn join(one: Rect, other: Rect) -> Rect {
    if is_empty(one) {
        return other;
    }
    Rect {
        left: one.left.min(other.left),
        top: one.top.min(other.top),
        right: one.right.max(other.right),
        bottom: one.bottom.max(other.bottom),
    }
}

/// The smallest area with all that is seen of a drawing inside.
pub(super) fn bounds(drawing: &Drawing) -> Rect {
    let seen = drawing.as_chunks::<12>().0.iter().filter(|it| it[11] != 0).map(|it| {
        let edge = |at: usize| i16::from_le_bytes([it[at], it[at + 1]]) as i32;
        Rect { left: edge(0), top: edge(2), right: edge(4), bottom: edge(6) }
    });
    seen.filter(|it| !is_empty(*it)).fold(Rect::default(), join)
}

/// Where an edge falls on a monitor `by` times as large.
fn resized_edge(edge: i32, by: f64) -> i32 {
    (edge as f64 * by).round() as i32
}

/// The same area on a monitor with another scale.
pub(super) fn resized(it: Rect, by: f64) -> Rect {
    let to = |edge| resized_edge(edge, by);
    Rect { left: to(it.left), top: to(it.top), right: to(it.right), bottom: to(it.bottom) }
}

/// The same drawing on a monitor with another scale. Neighbours have an edge in common, so they still touch.
pub(super) fn resized_drawing(drawing: &Drawing, by: f64) -> Drawing {
    let resized = drawing.as_chunks::<12>().0.iter().flat_map(|it| {
        let edge = |at: usize| {
            let edge = i16::from_le_bytes([it[at], it[at + 1]]) as i32;
            (resized_edge(edge, by).clamp(i16::MIN.into(), i16::MAX.into()) as i16).to_le_bytes()
        };
        [edge(0), edge(2), edge(4), edge(6), [it[8], it[9]], [it[10], it[11]]].into_iter().flatten()
    });
    resized.collect()
}

/// How a surface has to be laid out for its pixels to be the ones of the display, one by one.
///
/// A surface is so many whole points wide, and the compositor rounds both of its ends to whole pixels.
/// Only when its width is also a whole number of pixels do they fall on their place wherever it is, and
/// that takes some multiples: at 125 %, four points are five pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Grid {
    /// In 120ths.
    pub scale: u32,
    /// The smallest number of points that makes a whole number of pixels, and that number.
    points: i32,
    pixels: i32,
}

impl Grid {
    pub fn new(scale: u32) -> Self {
        let scale = scale.max(1);
        let (mut a, mut b) = (scale, WHOLE);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        Self { scale, points: (WHOLE / a) as i32, pixels: (scale / a) as i32 }
    }

    /// From points to pixels, rounding halves away from zero, as compositors do.
    pub fn to_pixels(self, points: i32) -> i32 {
        let twice = points as i64 * self.scale as i64 * 2;
        let whole = WHOLE as i64;
        ((twice + whole * twice.signum()) / (whole * 2)) as i32
    }

    /// The same area with its edges further out, where a surface may have them.
    pub fn widen(self, it: Rect) -> Rect {
        let down = |edge: i32| edge.div_euclid(self.pixels) * self.pixels;
        let up = |edge: i32| -down(-edge);
        Rect { left: down(it.left), top: down(it.top), right: up(it.right), bottom: up(it.bottom) }
    }

    /// Pixels that are on the grid, in points.
    pub fn to_points(self, pixels: i32) -> i32 {
        pixels / self.pixels * self.points
    }

    /// Where a surface has to be put to be seen at `at`, in points. One that starts half a pixel before the
    /// screen would come out a pixel longer, as halves are rounded away from zero: stretched, with soft
    /// edges. Such a one goes a point further in.
    pub fn off_halves(self, at: i32) -> i32 {
        let is_half = (at as i64 * self.scale as i64).rem_euclid(WHOLE as i64) == WHOLE as i64 / 2;
        if at < 0 && is_half {
            at + 1
        } else {
            at
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing(list: &[(Rect, u32)]) -> Drawing {
        let bytes = list.iter().flat_map(|(it, color)| {
            let edges = [it.left, it.top, it.right, it.bottom];
            let edges = edges.into_iter().flat_map(|edge| (edge as i16).to_le_bytes());
            edges.chain(color.to_le_bytes())
        });
        bytes.collect()
    }

    #[test]
    fn a_drawing_is_as_large_as_what_is_seen_of_it() {
        let it = drawing(&[
            (area(10, 20, 5, 5), 0xFFD9_7757),
            (area(-3, 22, 4, 1), 0x80FF_FFFF),
            (area(500, 500, 9, 9), 0x00FF_FFFF),
            (area(300, 300, 0, 9), 0xFFFF_FFFF),
        ]);
        assert_eq!(bounds(&it), Rect { left: -3, top: 20, right: 15, bottom: 25 });
        assert_eq!(bounds(&Drawing::new()), Rect::default());
    }

    #[test]
    fn on_another_scale_neighbours_still_touch() {
        let it = drawing(&[(area(0, 0, 3, 3), 0xFF11_2233), (area(3, 0, 3, 3), 0x8011_2233)]);
        let half = drawing(&[(area(0, 0, 2, 2), 0xFF11_2233), (area(2, 0, 1, 2), 0x8011_2233)]);
        assert_eq!(resized_drawing(&it, 0.5), half);
        assert_eq!(bounds(&resized_drawing(&it, 1.5)), resized(bounds(&it), 1.5));
    }

    #[test]
    fn areas_that_do_not_touch_have_nothing_in_common() {
        assert_eq!(meet(area(0, 0, 10, 10), area(4, -5, 10, 10)), area(4, 0, 6, 5));
        assert_eq!(meet(area(0, 0, 10, 10), area(10, 0, 10, 10)), Rect::default());
    }

    #[test]
    fn a_grid_has_whole_points_and_whole_pixels() {
        let of = |scale| (Grid::new(scale).points, Grid::new(scale).pixels);
        assert_eq!(of(120), (1, 1));
        assert_eq!(of(150), (4, 5), "125 %");
        assert_eq!(of(180), (2, 3), "150 %");
        assert_eq!(of(240), (1, 2));
        assert_eq!(of(128), (15, 16), "106.7 %");
        assert_eq!(of(121), (120, 121));
    }

    #[test]
    fn surfaces_on_the_grid_are_never_stretched() {
        for scale in [120, 128, 132, 138, 141, 150, 160, 175, 180, 200, 210, 240, 270, 300, 360] {
            let grid = Grid::new(scale);
            let wide = grid.widen(area(-7, 3, 149, 90));
            assert!(wide.left <= -7 && wide.right >= 142 && wide.top <= 3 && wide.bottom >= 93);
            let points = grid.to_points(wide.width());
            for at in -400..400 {
                let at = grid.off_halves(at);
                let pixels = grid.to_pixels(at + points) - grid.to_pixels(at);
                assert_eq!(pixels, wide.width(), "{scale}/120 at {at}");
            }
        }
    }
}
