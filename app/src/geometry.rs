//! Rectangles and monitors, in the same terms on every system.

/// In pixels of the display. The right and bottom edges are the first ones out of it.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// A monitor. Sizes are in pixels at 100 %; `bounds` and `work` have the real ones. Their corner is where it
/// is among the others, in the units of each system: only the platform knows what to make of it.
#[derive(Clone, PartialEq, Debug)]
pub struct Output {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    /// Height of the taskbar, when it is at the bottom.
    pub taskbar: f64,
    pub bounds: Rect,
    pub work: Rect,
}

impl Output {
    /// One to rehearse on, where there is no screen at all.
    pub fn pretended() -> Self {
        let bounds = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
        let name = "pretended".into();
        let (width, height, scale, taskbar) = (1920.0, 1080.0, 1.0, 0.0);
        Self { name, width, height, scale, taskbar, bounds, work: bounds }
    }
}

/// Where a window is, and which part of its picture is in it.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// What has been left out on the left and at the top.
    pub skipped: (i32, i32),
}

#[cfg(windows)]
impl Spot {
    /// With its corner at (x, y). Whatever falls out of `within` is not in it.
    pub fn new(x: i32, y: i32, (width, height): (i32, i32), within: Option<Rect>) -> Self {
        let edge = within.unwrap_or(Rect { left: x, top: y, right: x + width, bottom: y + height });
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

    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    pub fn has_same_part(&self, other: &Self) -> bool {
        (self.width, self.height, self.skipped) == (other.width, other.height, other.skipped)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_seen_beyond_its_monitor() {
        let monitor = Some(Rect { left: 0, top: 0, right: 1000, bottom: 800 });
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
}
