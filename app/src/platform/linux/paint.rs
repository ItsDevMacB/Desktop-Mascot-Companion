//! What the menu is painted with: its pixels, a few shapes and letters of its own, the same on every desktop.

mod letters;
mod others;
mod shapes;

use crate::drawing::Canvas;
use crate::theme::{Area, Color, Font, Icon};
use crate::Fallible;
use letters::{Letters, Side};
use shapes::Surface;
use std::cell::RefCell;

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

/// What is being painted, and what it is painted with. The page only borrows the brushes, so what changes
/// while painting is behind a `RefCell`.
struct State {
    surface: Surface,
    letters: Letters,
}

pub struct Brushes {
    state: RefCell<State>,
}

impl Brushes {
    pub fn new() -> Fallible<Self> {
        let state = State { surface: Surface::default(), letters: Letters::new()? };
        Ok(Self { state: RefCell::new(state) })
    }

    /// Starts painting on a picture, all of it in one colour. Whatever comes until `end` goes there.
    pub fn begin(&self, picture: &Picture, scale: f32, back: Color) -> Fallible {
        let surface = &mut self.state.borrow_mut().surface;
        surface.begin(picture.width, picture.height, scale, back);
        Ok(())
    }

    /// Only what falls inside of an area is painted, until `unclip`.
    pub fn clip(&self, area: &Area) {
        let surface = &mut self.state.borrow_mut().surface;
        surface.clip = surface.within(surface.whole(area));
    }

    pub fn unclip(&self) {
        let surface = &mut self.state.borrow_mut().surface;
        surface.clip = surface.all();
    }

    /// The painting ends up in the same picture that it began with.
    pub fn end(&self, picture: &mut Picture) -> Fallible {
        let surface = &mut self.state.borrow_mut().surface;
        if surface.pixels.len() != picture.pixels.len() {
            return Err("the menu was painted for a picture of another size".into());
        }
        // Each takes the memory of the other: the next painting starts by covering it all.
        std::mem::swap(&mut surface.pixels, &mut picture.pixels);
        Ok(())
    }

    pub fn fill(&self, area: Area, radius: f32, with: Color) {
        self.state.borrow_mut().surface.fill(&area, radius, with);
    }

    /// The outline of an area, on the inside of its edges.
    pub fn outline(&self, area: Area, radius: f32, with: Color, thickness: f32) {
        self.state.borrow_mut().surface.outline(&area, radius, with, thickness);
    }

    /// On one line, in the middle of the height of the area, and cut with "…" if it does not fit.
    pub fn write(&self, font: Font, text: &str, area: Area, with: Color) {
        let state = &mut *self.state.borrow_mut();
        state.letters.write(&mut state.surface, font.into(), text, &area, with, Side::Left);
    }

    pub fn write_centred(&self, font: Font, text: &str, area: Area, with: Color) {
        let state = &mut *self.state.borrow_mut();
        state.letters.write(&mut state.surface, font.into(), text, &area, with, Side::Middle);
    }

    /// In the middle of the area.
    pub fn icon(&self, icon: Icon, area: Area, with: Color) {
        let state = &mut *self.state.borrow_mut();
        state.letters.icon(&mut state.surface, icon, &area, with);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{color, rect};

    const BLACK: u32 = 0xFF00_0000;

    fn painted(size: (i32, i32), scale: f32, paint: impl Fn(&Brushes)) -> Picture {
        let brushes = Brushes::new().unwrap();
        let mut picture = Picture::new(size.0, size.1);
        brushes.begin(&picture, scale, color(0)).unwrap();
        paint(&brushes);
        brushes.end(&mut picture).unwrap();
        picture
    }

    /// The box around everything that is not the background: (left, top, right, bottom).
    fn inked(picture: &Picture) -> Option<(i32, i32, i32, i32)> {
        let spots = picture.pixels().iter().enumerate().filter(|(_, it)| **it != BLACK);
        let places = spots.map(|(at, _)| (at as i32 % picture.width, at as i32 / picture.width));
        places.fold(None, |found, (x, y)| {
            let (l, t, r, b) = found.unwrap_or((x, y, x + 1, y + 1));
            Some((l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)))
        })
    }

    #[test]
    fn a_filled_area_covers_whole_pixels_at_any_scale() {
        let white = color(0xFFFFFF);
        let picture = painted((40, 40), 1.25, |it| it.fill(rect(2.0, 2.0, 10.0, 6.0), 0.0, white));
        assert_eq!(inked(&picture), Some((3, 3, 15, 10)));
        let covered = picture.pixels().iter().filter(|it| **it == 0xFFFF_FFFF).count();
        assert_eq!(covered, 12 * 7);
    }

    #[test]
    fn clips_shapes_and_letters_until_told_otherwise() {
        let white = color(0xFFFFFF);
        let picture = painted((60, 40), 1.0, |it| {
            it.clip(&rect(10.0, 10.0, 20.0, 8.0));
            it.fill(rect(0.0, 0.0, 60.0, 40.0), 0.0, white);
            it.write(Font::Title, "MMMM", rect(0.0, 0.0, 60.0, 40.0), white);
            it.unclip();
        });
        assert_eq!(inked(&picture), Some((10, 10, 30, 18)));
        let after = painted((8, 8), 1.0, |it| {
            it.clip(&rect(0.0, 0.0, 2.0, 2.0));
            it.unclip();
            it.fill(rect(4.0, 4.0, 2.0, 2.0), 0.0, white);
        });
        assert_eq!(inked(&after), Some((4, 4, 6, 6)));
    }

    #[test]
    fn centres_letters_and_icons_in_their_area() {
        let area = rect(10.0, 10.0, 80.0, 40.0);
        let white = color(0xFFFFFF);
        let text = painted((100, 60), 1.0, |it| it.write_centred(Font::Body, "HOH", area, white));
        let icon = painted((100, 60), 1.0, |it| it.icon(Icon::Habits, area, white));
        for picture in [text, icon] {
            let (left, top, right, bottom) = inked(&picture).unwrap();
            assert!((left + right - 100).abs() <= 1, "{left}..{right}");
            assert!((top + bottom - 60).abs() <= 1, "{top}..{bottom}");
        }
    }

    #[test]
    fn every_icon_is_there() {
        for icon in [Icon::Play, Icon::Look, Icon::Habits, Icon::Palette] {
            let area = rect(0.0, 0.0, 24.0, 24.0);
            let picture = painted((24, 24), 1.0, |it| it.icon(icon, area, color(0xFFFFFF)));
            assert!(inked(&picture).is_some(), "{icon:?}");
        }
    }

    #[test]
    fn nothing_gets_out_of_a_picture() {
        let white = color(0xFFFFFF);
        let picture = painted((10, 10), 2.0, |it| {
            it.fill(rect(-50.0, -50.0, 200.0, 200.0), 30.0, white);
            it.outline(rect(-5.0, 3.0, 8.0, 80.0), 7.0, white, 2.0);
            it.write(Font::Title, "Wide and tall", rect(-20.0, -10.0, 90.0, 30.0), white);
        });
        assert_eq!(picture.pixels().len(), 100);
    }
}
