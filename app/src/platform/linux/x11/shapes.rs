//! Sums with rectangles: which part of a window is seen, and which rectangles a drawing is made of.

use crate::drawing::Drawing;
use crate::geometry::Rect;
use x11rb::protocol::xproto::Rectangle;

/// Where nothing puts what is see-through together, this much opacity makes something solid.
const SOLID: u32 = 128;
const OPAQUE: u32 = 0xFF00_0000;

pub(super) fn is_empty(it: &Rect) -> bool {
    it.left >= it.right || it.top >= it.bottom
}

/// What is in both of them.
pub(super) fn meet(one: Rect, other: Rect) -> Rect {
    let it = Rect {
        left: one.left.max(other.left),
        top: one.top.max(other.top),
        right: one.right.min(other.right),
        bottom: one.bottom.min(other.bottom),
    };
    if is_empty(&it) {
        Rect::default()
    } else {
        it
    }
}

/// The smallest one with both of them in it.
pub(super) fn join(one: Rect, other: Rect) -> Rect {
    if is_empty(&one) {
        return other;
    }
    if is_empty(&other) {
        return one;
    }
    Rect {
        left: one.left.min(other.left),
        top: one.top.min(other.top),
        right: one.right.max(other.right),
        bottom: one.bottom.max(other.bottom),
    }
}

pub(super) fn moved(it: Rect, x: i32, y: i32) -> Rect {
    Rect { left: it.left + x, top: it.top + y, right: it.right + x, bottom: it.bottom + y }
}

/// What is left of it around a hole.
pub(super) fn without(it: Rect, hole: Rect) -> impl Iterator<Item = Rect> {
    let hole = meet(it, hole);
    let around = if is_empty(&hole) {
        [it, hole, hole, hole]
    } else {
        [
            Rect { bottom: hole.top, ..it },
            Rect { top: hole.bottom, ..it },
            Rect { right: hole.left, top: hole.top, bottom: hole.bottom, ..it },
            Rect { left: hole.right, top: hole.top, bottom: hole.bottom, ..it },
        ]
    };
    around.into_iter().filter(|part| !is_empty(part))
}

/// The same, as X says it.
pub(super) fn rectangle(it: &Rect) -> Rectangle {
    let place = |at: i32| at.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
    let side = |long: i32| long.clamp(0, u16::MAX.into()) as u16;
    Rectangle {
        x: place(it.left),
        y: place(it.top),
        width: side(it.width()),
        height: side(it.height()),
    }
}

// ── Drawings ─────────────────────────────────────────────────────────────────

/// The rectangles of a drawing.
pub(super) fn parts(drawing: &Drawing) -> impl Iterator<Item = Rect> + '_ {
    drawing.as_chunks::<12>().0.iter().map(|it| {
        let side = |at: usize| i16::from_le_bytes([it[at], it[at + 1]]).into();
        Rect { left: side(0), top: side(2), right: side(4), bottom: side(6) }
    })
}

/// Only what is solid in a drawing, and all of it opaque.
pub(super) fn solid(drawing: &Drawing) -> Drawing {
    let color = |it: &[u8; 12]| u32::from_le_bytes([it[8], it[9], it[10], it[11]]);
    let rects = drawing.as_chunks::<12>().0.iter().filter(|it| color(it) >> 24 >= SOLID);
    rects
        .flat_map(|it| {
            let opaque = (color(it) | OPAQUE).to_le_bytes();
            it[..8].iter().copied().chain(opaque).collect::<Vec<u8>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    fn block([left, top, right, bottom]: [i16; 4], color: u32) -> Drawing {
        let sides = [left, top, right, bottom].into_iter().flat_map(i16::to_le_bytes);
        sides.chain(color.to_le_bytes()).collect()
    }

    #[test]
    fn what_is_far_apart_does_not_meet() {
        assert_eq!(meet(rect(0, 0, 9, 9), rect(5, 5, 20, 20)), rect(5, 5, 9, 9));
        assert!(is_empty(&meet(rect(0, 0, 9, 9), rect(9, 0, 20, 20))));
        assert_eq!(join(Rect::default(), rect(5, 5, 9, 9)), rect(5, 5, 9, 9));
        assert_eq!(join(rect(0, 0, 1, 1), rect(5, 5, 9, 9)), rect(0, 0, 9, 9));
    }

    #[test]
    fn a_hole_leaves_what_is_around_it_and_only_once() {
        let around: Vec<Rect> = without(rect(0, 0, 10, 10), rect(3, 4, 6, 8)).collect();
        let size: i32 = around.iter().map(|it| it.width() * it.height()).sum();
        assert_eq!((around.len(), size), (4, 100 - 3 * 4));
        assert!(around.iter().all(|it| is_empty(&meet(*it, rect(3, 4, 6, 8)))));
        let beside: Vec<Rect> = without(rect(0, 0, 10, 10), rect(20, 0, 30, 10)).collect();
        assert_eq!(beside, [rect(0, 0, 10, 10)]);
        assert_eq!(without(rect(0, 0, 10, 10), rect(-1, -1, 11, 11)).count(), 0);
    }

    #[test]
    fn half_seen_paint_is_either_solid_or_nothing() {
        let drawing = [block([0, 0, 4, 4], 0x8011_2233), block([4, 0, 8, 4], 0x4011_2233)].concat();
        let kept = solid(&drawing);
        assert_eq!(kept, block([0, 0, 4, 4], 0xFF11_2233));
        assert_eq!(parts(&kept).collect::<Vec<Rect>>(), [rect(0, 0, 4, 4)]);
    }

    #[test]
    fn what_does_not_fit_in_x_stays_at_its_edge() {
        let far = rectangle(&rect(-70_000, 5, 70_000, 9));
        assert_eq!((far.x, far.y, far.width, far.height), (i16::MIN, 5, u16::MAX, 4));
    }
}
