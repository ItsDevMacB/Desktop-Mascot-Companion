//! Letters and icons: which font has each character, where each one goes on its line, and how much of each
//! pixel it covers, which is kept for as long as the menu is open.

use super::others::Others;
use super::shapes::{Paint, Surface};
use crate::geometry::Rect;
use crate::theme::{Area, Color, Font, Icon};
use crate::Fallible;
use ab_glyph::{point, Font as _, FontArc, GlyphId, PxScale};
use std::collections::HashMap;

/// The fonts that come with the program, in this order. Those of the system go after them.
const OWN: [&[u8]; 3] = [
    include_bytes!("../../../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../../assets/fonts/Lucide-menu.ttf"),
];
const REGULAR: usize = 0;
const SEMI_BOLD: usize = 1;
const ICONS: usize = 2;
/// How many places within a pixel a letter may start at.
const STEPS: f32 = 4.0;
/// A glyph wider or taller than these many times its size is not a letter: a broken font.
const LARGEST: f32 = 4.0;
/// Longer than any line of the menu: the rest of a title would not be seen anyway.
const LONGEST: usize = 200;
const ELLIPSIS: char = '…';

/// The font and the size of something written, at 100 %.
#[derive(Clone, Copy)]
pub struct Style {
    face: usize,
    size: f32,
}

impl From<Font> for Style {
    fn from(font: Font) -> Self {
        let (face, size) = match font {
            Font::Title => (SEMI_BOLD, 18.0),
            Font::Body => (REGULAR, 14.0),
            Font::Strong => (SEMI_BOLD, 14.0),
            Font::Small => (REGULAR, 12.0),
        };
        Self { face, size }
    }
}

const ICON_STYLE: Style = Style { face: ICONS, size: 15.0 };

fn sign(icon: Icon) -> char {
    match icon {
        Icon::Play => '\u{E0DF}',    // gamepad-2
        Icon::Look => '\u{E1DD}',    // palette
        Icon::Habits => '\u{E154}',  // settings
        Icon::Palette => '\u{E13B}', // pipette
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Middle,
}

/// One character on its way to the line.
#[derive(Clone, Copy)]
struct Letter {
    face: usize,
    id: GlyphId,
    /// How far the next one starts, in real pixels.
    advance: f32,
    /// How much closer to the one before it goes.
    kern: f32,
    /// Of a script that runs from right to left.
    is_leftward: bool,
}

/// What a glyph covers, from the point of the baseline where it starts.
#[derive(Default)]
struct Stamp {
    left: i32,
    top: i32,
    width: i32,
    covers: Vec<u8>,
}

/// Font, glyph, size and place within the pixel.
type Key = (usize, u16, u32, u8);

pub struct Letters {
    faces: Vec<FontArc>,
    others: Others,
    stamps: HashMap<Key, Stamp>,
}

/// ab_glyph measures a font by its height, and everything here by its em, as DirectWrite does.
fn scale_of(face: &FontArc, em: f32) -> PxScale {
    let units = face.units_per_em().unwrap_or(1000.0);
    PxScale::from(em * face.height_unscaled() / units)
}

/// Hebrew, Arabic and the others that run from right to left.
fn is_leftward(it: char) -> bool {
    matches!(u32::from(it), 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Those that say something about their neighbours and have no shape of their own.
fn is_unseen(it: char) -> bool {
    let code = u32::from(it);
    it.is_control()
        || matches!(code, 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F)
        || matches!(code, 0xFE00..=0xFE0F | 0xFEFF | 0xE0000..=0xE01EF)
}

/// From the order in which it is read to the one in which it is seen: every stretch of right-to-left letters,
/// with the spaces between them, is turned around. Enough for a name inside of a line of ours.
fn turn_around(letters: &mut [Letter], spaces: &[bool]) {
    let mut at = 0;
    while at < letters.len() {
        if !letters[at].is_leftward {
            at += 1;
            continue;
        }
        let rest = letters[at..].iter().zip(&spaces[at..]);
        let stretch = rest.take_while(|(it, is_space)| it.is_leftward || **is_space).count();
        // The spaces after its last letter stay where they are.
        let last = letters[at..at + stretch].iter().rposition(|it| it.is_leftward);
        let end = at + last.map_or(1, |last| last + 1);
        letters[at..end].reverse();
        at = end;
    }
}

impl Letters {
    pub fn new() -> Fallible<Self> {
        let faces = OWN.iter().map(|data| FontArc::try_from_slice(data));
        let faces = faces.collect::<Result<Vec<_>, _>>()?;
        Ok(Self { faces, others: Others::default(), stamps: HashMap::new() })
    }

    pub fn write(
        &mut self,
        surface: &mut Surface,
        style: Style,
        text: &str,
        area: &Area,
        with: Color,
        side: Side,
    ) {
        let em = style.size * surface.scale;
        let edges = surface.whole(area);
        let room = edges.width() as f32;
        let letters = self.line(style.face, text, em, room);
        let wide: f32 = letters.iter().map(|it| it.kern + it.advance).sum();
        let spare = if side == Side::Middle { (room - wide) / 2.0 } else { 0.0 };
        let face = &self.faces[style.face];
        let tall = face.height_unscaled() / face.units_per_em().unwrap_or(1000.0) * em;
        let ascent = face.ascent_unscaled() / face.units_per_em().unwrap_or(1000.0) * em;
        let middle = (area.top + area.bottom) / 2.0 * surface.scale;
        let baseline = (middle - tall / 2.0 + ascent).round() as i32;
        // As on Windows, nothing shows out of its area. A pixel to the sides, for the letters that lean out.
        let clip = surface.clip;
        let room = Rect { left: edges.left - 1, right: edges.right + 1, ..edges };
        surface.clip = surface.within(room);
        let mut x = edges.left as f32 + spare.max(0.0).round();
        for letter in letters {
            x += letter.kern;
            self.draw(surface, letter, em, (x, baseline), with.into());
            x += letter.advance;
        }
        surface.clip = clip;
    }

    pub fn icon(&mut self, surface: &mut Surface, icon: Icon, area: &Area, with: Color) {
        let mut buffer = [0; 4];
        let text = sign(icon).encode_utf8(&mut buffer);
        self.write(surface, ICON_STYLE, text, area, with, Side::Middle);
    }

    /// The letters of a text as they are seen, cut with "…" if they are wider than `room`.
    fn line(&mut self, face: usize, text: &str, em: f32, room: f32) -> Vec<Letter> {
        let mut letters: Vec<Letter> = Vec::new();
        let mut spaces = Vec::new();
        let mut wide = 0.0;
        for it in text.chars().take(LONGEST) {
            let it = if it.is_whitespace() { ' ' } else { it };
            let Some(mut letter) = self.letter(face, it, em) else { continue };
            letter.kern = self.kern(letters.last(), &letter, em);
            wide += letter.kern + letter.advance;
            letters.push(letter);
            spaces.push(it == ' ');
            if wide > room + 0.5 {
                self.cut(&mut letters, &mut spaces, face, em, room);
                break;
            }
        }
        turn_around(&mut letters, &spaces);
        letters
    }

    /// Takes letters off the end until "…" fits after them.
    fn cut(
        &mut self,
        line: &mut Vec<Letter>,
        spaces: &mut Vec<bool>,
        face: usize,
        em: f32,
        room: f32,
    ) {
        let Some(dots) = self.letter(face, ELLIPSIS, em) else { return };
        let mut wide: f32 = line.iter().map(|it| it.kern + it.advance).sum();
        while let Some(last) = line.last() {
            let is_space = spaces.last() == Some(&true);
            if !is_space && wide + dots.advance <= room + 0.5 {
                break;
            }
            wide -= last.kern + last.advance;
            line.pop();
            spaces.pop();
        }
        if dots.advance <= room + 0.5 {
            line.push(dots);
            spaces.push(false);
        }
    }

    /// The character in the font that was asked for, or in any other that has it. Nothing if none does.
    fn letter(&mut self, wanted: usize, it: char, em: f32) -> Option<Letter> {
        if is_unseen(it) {
            return None;
        }
        let own = self.faces[wanted].glyph_id(it);
        let (face, id) = if own.0 != 0 {
            (wanted, own)
        } else {
            self.others.find(&mut self.faces, OWN.len(), it)?
        };
        let font = &self.faces[face];
        let units = font.units_per_em().unwrap_or(1000.0);
        let advance = font.h_advance_unscaled(id) * em / units;
        // A glyph that is only a picture in colours has no outline to paint: better no room than a gap.
        if it != ' ' && face >= OWN.len() && font.outline(id).is_none() {
            return None;
        }
        Some(Letter { face, id, advance, kern: 0.0, is_leftward: is_leftward(it) })
    }

    fn kern(&self, before: Option<&Letter>, after: &Letter, em: f32) -> f32 {
        let Some(before) = before.filter(|it| it.face == after.face) else { return 0.0 };
        let font = &self.faces[after.face];
        font.kern_unscaled(before.id, after.id) * em / font.units_per_em().unwrap_or(1000.0)
    }

    fn draw(
        &mut self,
        surface: &mut Surface,
        it: Letter,
        em: f32,
        (x, y): (f32, i32),
        with: Paint,
    ) {
        let steps = (x * STEPS).round() as i32;
        let (whole, part) = (steps.div_euclid(STEPS as i32), steps.rem_euclid(STEPS as i32));
        let key = (it.face, it.id.0, em.to_bits(), part as u8);
        let face = &self.faces[it.face];
        let stamp = self.stamps.entry(key).or_insert_with(|| rasterise(face, it.id, em, part));
        surface.stamp((whole + stamp.left, y + stamp.top), stamp.width, &stamp.covers, with);
    }
}

/// Nothing for the glyphs with no shape, as the space, and for those of an impossible size.
fn rasterise(face: &FontArc, id: GlyphId, em: f32, part: i32) -> Stamp {
    let at = point(part as f32 / STEPS, 0.0);
    let glyph = id.with_scale_and_position(scale_of(face, em), at);
    let Some(outline) = face.outline_glyph(glyph) else { return Stamp::default() };
    let bounds = outline.px_bounds();
    let largest = em * LARGEST;
    let is_sane = |it: f32| (0.0..=largest).contains(&it);
    if !is_sane(bounds.width()) || !is_sane(bounds.height()) {
        return Stamp::default();
    }
    let (width, height) = (bounds.width() as usize, bounds.height() as usize);
    let mut covers = vec![0u8; width * height];
    outline.draw(|x, y, cover| {
        if let Some(it) = covers.get_mut(y as usize * width + x as usize) {
            *it = (cover.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    });
    Stamp { left: bounds.min.x as i32, top: bounds.min.y as i32, width: width as i32, covers }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EM: f32 = 14.0;

    fn read(letters: &mut Letters, text: &str, room: f32) -> Vec<(usize, u16)> {
        let line = letters.line(REGULAR, text, EM, room);
        line.iter().map(|it| (it.face, it.id.0)).collect()
    }

    fn glyphs(letters: &Letters, text: &str) -> Vec<(usize, u16)> {
        text.chars().map(|it| (REGULAR, letters.faces[REGULAR].glyph_id(it).0)).collect()
    }

    fn width(letters: &mut Letters, text: &str) -> f32 {
        let line = letters.line(REGULAR, text, EM, f32::MAX);
        line.iter().map(|it| it.kern + it.advance).sum()
    }

    #[test]
    fn a_line_that_fits_is_left_whole_and_a_longer_one_ends_in_dots() {
        let mut letters = Letters::new().unwrap();
        let text = "Stretch and wave";
        let room = width(&mut letters, text);
        assert_eq!(read(&mut letters, text, room), glyphs(&letters, text));
        let short = read(&mut letters, text, room - 2.0);
        assert_eq!(short.last(), glyphs(&letters, "…").last());
        let narrow = width(&mut letters, "Stretch …");
        assert_eq!(
            read(&mut letters, text, narrow),
            glyphs(&letters, "Stretch…"),
            "no space before"
        );
        assert!(read(&mut letters, text, 1.0).is_empty());
    }

    #[test]
    fn has_every_letter_of_what_it_says() {
        let letters = Letters::new().unwrap();
        let spoken =
            [include_str!("../../../../text/es.json"), include_str!("../../../../text/en.json")];
        for it in spoken.concat().chars().filter(|it| !it.is_control()).chain("−·…".chars()) {
            for face in [REGULAR, SEMI_BOLD] {
                assert_ne!(letters.faces[face].glyph_id(it).0, 0, "{it:?}");
            }
        }
    }

    #[test]
    fn draws_close_together_what_leaves_a_gap() {
        let mut letters = Letters::new().unwrap();
        let apart = width(&mut letters, "A") + width(&mut letters, "V");
        assert!(width(&mut letters, "AV") < apart - 0.3);
    }

    #[test]
    fn a_character_that_nobody_has_is_skipped() {
        let mut letters = Letters::new().unwrap();
        // For private use, and the second one is no character at all.
        let text = "a\u{10FFFD}\u{FFFF}\u{200D}b";
        assert_eq!(read(&mut letters, text, 100.0), glyphs(&letters, "ab"));
    }

    #[test]
    fn turns_around_what_is_read_from_right_to_left() {
        let letter = |id, is_leftward| Letter {
            face: 0,
            id: GlyphId(id),
            advance: 1.0,
            kern: 0.0,
            is_leftward,
        };
        // "a אב גד b", with the Hebrew letters as 3, 4, 6 and 7.
        let ids = [(1, false), (2, false), (3, true), (4, true), (5, false), (6, true), (7, true)];
        let mut line: Vec<Letter> = ids.iter().map(|(id, it)| letter(*id, *it)).collect();
        line.extend([letter(8, false), letter(9, false)]);
        let spaces = [false, true, false, false, true, false, false, true, false];
        turn_around(&mut line, &spaces);
        let seen: Vec<u16> = line.iter().map(|it| it.id.0).collect();
        assert_eq!(seen, [1, 2, 7, 6, 5, 4, 3, 8, 9]);
    }

    #[test]
    fn keeps_what_it_has_drawn() {
        let mut letters = Letters::new().unwrap();
        let mut surface = Surface::default();
        surface.begin(100, 30, 1.0, crate::theme::color(0));
        let area = crate::theme::rect(0.0, 0.0, 100.0, 30.0);
        for _ in 0..3 {
            let white = crate::theme::color(0xFFFFFF);
            letters.write(&mut surface, Font::Body.into(), "oooo", &area, white, Side::Left);
        }
        assert!(letters.stamps.len() <= STEPS as usize);
    }
}
