//! What the menu is painted with: the colours of Windows, its letters and a few shapes. Direct2D works
//! on the processor here, which takes far less memory than waking the graphics card up for a menu.

use crate::screen::Picture;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::UI::ViewManagement::{UIColorType, UISettings};

pub type Color = D2D1_COLOR_F;
pub type Area = D2D_RECT_F;

pub fn color(rgb: u32) -> Color {
    let part = |shift: u32| (rgb >> shift & 255) as f32 / 255.0;
    Color { r: part(16), g: part(8), b: part(0), a: 1.0 }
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
    /// Light or dark, and the accent, as chosen in the settings of Windows.
    pub fn current() -> Self {
        let settings = UISettings::new().ok();
        let ask = |kind| settings.as_ref().and_then(|it| it.GetColorValue(kind).ok());
        let is_dark = ask(UIColorType::Background).is_none_or(|back| back.R < 128);
        let kind = if is_dark { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 };
        let accent = ask(kind).filter(|it| it.A > 0);
        let accent = accent.map_or(if is_dark { 0x60CDFF } else { 0x005FB8 }, |it| {
            (it.R as u32) << 16 | (it.G as u32) << 8 | it.B as u32
        });
        let of = |dark, light| color(if is_dark { dark } else { light });
        Self {
            is_dark,
            back: of(0x202020, 0xF3F3F3),
            card: of(0x2D2D2D, 0xFBFBFB),
            hover: of(0x383838, 0xEAEAEA),
            line: of(0x3D3D3D, 0xDEDEDE),
            text: of(0xFFFFFF, 0x1A1A1A),
            faint: of(0xC0C0C0, 0x5D5D5D),
            accent: color(accent),
            on_accent: of(0x000000, 0xFFFFFF),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Font {
    Title,
    Body,
    Strong,
    Small,
    Icon,
}

/// In the order of `Font`.
fn formats() -> Result<[IDWriteTextFormat; 5]> {
    // SAFETY: plain COM calls. Everything they are given lives until they return.
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let format = |family: PCWSTR, weight, size| {
            let (style, stretch) = (DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL);
            let format =
                factory.CreateTextFormat(family, None, weight, style, stretch, size, w!(""))?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let granularity = DWRITE_TRIMMING_GRANULARITY_CHARACTER;
            let trimming = DWRITE_TRIMMING { granularity, ..Default::default() };
            format.SetTrimming(&trimming, &factory.CreateEllipsisTrimmingSign(&format)?)?;
            Ok::<_, windows::core::Error>(format)
        };
        let segoe = w!("Segoe UI Variable Text");
        Ok([
            format(segoe, DWRITE_FONT_WEIGHT_SEMI_BOLD, 18.0)?,
            format(segoe, DWRITE_FONT_WEIGHT_NORMAL, 14.0)?,
            format(segoe, DWRITE_FONT_WEIGHT_SEMI_BOLD, 14.0)?,
            format(segoe, DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
            format(w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL, 15.0)?,
        ])
    }
}

pub struct Brushes {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    formats: [IDWriteTextFormat; 5],
}

impl Brushes {
    pub fn new() -> Result<Self> {
        let about = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            ..Default::default()
        };
        // SAFETY: plain COM calls. Everything they are given lives until they return.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&about)?;
            let brush = target.CreateSolidColorBrush(&color(0), None)?;
            Ok(Self { target, brush, formats: formats()? })
        }
    }

    /// Starts painting on a picture, all of it in one colour. Whatever comes until `end` goes there.
    pub fn begin(&self, picture: &Picture, scale: f32, back: Color) -> Result<()> {
        let all = RECT { left: 0, top: 0, right: picture.width, bottom: picture.height };
        // SAFETY: the picture outlives the call, and it is painted on before anything else is done with it.
        unsafe {
            self.target.BindDC(picture.dc, &all)?;
            self.target.SetDpi(96.0 * scale, 96.0 * scale);
            self.target.BeginDraw();
            self.target.Clear(Some(&back));
        }
        Ok(())
    }

    /// Only what falls inside of an area is painted, until `unclip`.
    pub fn clip(&self, area: &Area) {
        // SAFETY: between `begin` and `end`, and with its own `unclip`.
        unsafe { self.target.PushAxisAlignedClip(area, D2D1_ANTIALIAS_MODE_ALIASED) };
    }

    pub fn unclip(&self) {
        // SAFETY: it undoes the `clip` before it.
        unsafe { self.target.PopAxisAlignedClip() };
    }

    pub fn end(&self) -> Result<()> {
        // SAFETY: it closes what `begin` opened.
        unsafe { self.target.EndDraw(None, None) }
    }

    pub fn fill(&self, area: Area, radius: f32, with: Color) {
        let round = D2D1_ROUNDED_RECT { rect: area, radiusX: radius, radiusY: radius };
        // SAFETY: plain COM calls with values of ours.
        unsafe {
            self.brush.SetColor(&with);
            self.target.FillRoundedRectangle(&round, &self.brush);
        }
    }

    /// The outline of an area, on the inside of its edges.
    pub fn outline(&self, area: Area, radius: f32, with: Color, thickness: f32) {
        let inner = grown(area, -thickness / 2.0);
        let round = D2D1_ROUNDED_RECT { rect: inner, radiusX: radius, radiusY: radius };
        // SAFETY: plain COM calls with values of ours.
        unsafe {
            self.brush.SetColor(&with);
            self.target.DrawRoundedRectangle(&round, &self.brush, thickness, None);
        }
    }

    pub fn write(&self, font: Font, text: &str, area: Area, with: Color) {
        self.put(font, text, area, with, DWRITE_TEXT_ALIGNMENT_LEADING);
    }

    pub fn write_centred(&self, font: Font, text: &str, area: Area, with: Color) {
        self.put(font, text, area, with, DWRITE_TEXT_ALIGNMENT_CENTER);
    }

    fn put(&self, font: Font, text: &str, area: Area, with: Color, side: DWRITE_TEXT_ALIGNMENT) {
        let text: Vec<u16> = text.encode_utf16().collect();
        let format = &self.formats[font as usize];
        let (options, measuring) = (D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        // SAFETY: plain COM calls. The text lives until they return.
        unsafe {
            let _ = format.SetTextAlignment(side);
            self.brush.SetColor(&with);
            self.target.DrawText(&text, format, &area, &self.brush, options, measuring);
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
}
