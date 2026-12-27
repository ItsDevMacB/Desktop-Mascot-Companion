//! The colours, the letters and the areas of the menu, in the same terms on every system.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub fn color(rgb: u32) -> Color {
    let part = |shift: u32| (rgb >> shift & 255) as f32 / 255.0;
    Color { r: part(16), g: part(8), b: part(0), a: 1.0 }
}

/// In pixels at 100 %.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> Area {
    Area { left: x, top: y, right: x + width, bottom: y + height }
}

pub fn contains(area: &Area, (x, y): (f32, f32)) -> bool {
    x >= area.left && x < area.right && y >= area.top && y < area.bottom
}

/// The same area with its edges further out, or further in with a negative number.
pub fn grown(area: Area, by: f32) -> Area {
    Area {
        left: area.left - by,
        top: area.top - by,
        right: area.right + by,
        bottom: area.bottom + by,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Font {
    Title,
    Body,
    Strong,
    Small,
}

/// The little signs of the menu. Each system draws them its own way.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Play,
    Look,
    Habits,
    Palette,
}

/// What you have chosen for the whole system.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub is_dark: bool,
    /// 0xRRGGBB, already light or dark enough for that background, when there is one.
    pub accent: Option<u32>,
}

pub struct Theme {
    pub is_dark: bool,
    pub back: Color,
    pub card: Color,
    pub hover: Color,
    pub line: Color,
    pub text: Color,
    pub faint: Color,
    pub accent: Color,
    pub on_accent: Color,
}

impl Theme {
    pub fn new(look: Look) -> Self {
        let is_dark = look.is_dark;
        let of = |dark, light| color(if is_dark { dark } else { light });
        Self {
            is_dark,
            back: of(0x202020, 0xF3F3F3),
            card: of(0x2D2D2D, 0xFBFBFB),
            hover: of(0x383838, 0xEAEAEA),
            line: of(0x3D3D3D, 0xDEDEDE),
            text: of(0xFFFFFF, 0x1A1A1A),
            faint: of(0xC0C0C0, 0x5D5D5D),
            accent: look.accent.map_or(of(0x60CDFF, 0x005FB8), color),
            on_accent: of(0x000000, 0xFFFFFF),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_has_its_first_edges_and_not_its_last() {
        let area = rect(10.0, 20.0, 30.0, 40.0);
        assert!(contains(&area, (10.0, 20.0)) && contains(&area, (39.9, 59.9)));
        assert!(!contains(&area, (40.0, 30.0)) && !contains(&area, (20.0, 60.0)));
        assert!(contains(&grown(area, 1.0), (40.5, 60.5)));
    }

    #[test]
    fn takes_colours_apart() {
        let orange = color(0xD97757);
        let whole = |part: f32| (part * 255.0).round() as u32;
        assert_eq!((whole(orange.r), whole(orange.g), whole(orange.b)), (0xD9, 0x77, 0x57));
        assert_eq!(orange.a, 1.0);
    }

    #[test]
    fn wears_your_accent_or_one_of_its_own() {
        let own = Theme::new(Look { is_dark: true, accent: None });
        assert_eq!(own.accent, color(0x60CDFF));
        let yours = Theme::new(Look { is_dark: false, accent: Some(0x123456) });
        assert_eq!((yours.accent, yours.on_accent), (color(0x123456), color(0xFFFFFF)));
    }
}
