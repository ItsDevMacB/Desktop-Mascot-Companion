//! What the menu is painted with: the colours of Windows, its letters and a few shapes. Direct2D works
//! on the processor here, which takes far less memory than waking the graphics card up for a menu.

use super::screen::Picture;
use crate::theme::{grown, Area, Color, Font, Icon, Look};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::UI::ViewManagement::{UIColorType, UISettings};

/// The palette, the gamepad and the rest, in "Segoe Fluent Icons".
fn glyph(icon: Icon) -> &'static str {
    match icon {
        Icon::Play => "\u{E7FC}",
        Icon::Look => "\u{E790}",
        Icon::Habits => "\u{E713}",
        Icon::Palette => "\u{EF3C}",
    }
}

fn area_of(it: Area) -> D2D_RECT_F {
    D2D_RECT_F { left: it.left, top: it.top, right: it.right, bottom: it.bottom }
}

fn color_of(it: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: it.r, g: it.g, b: it.b, a: it.a }
}

/// Light or dark, and the accent, as chosen in the settings of Windows.
pub fn look() -> Look {
    let settings = UISettings::new().ok();
    let ask = |kind| settings.as_ref().and_then(|it| it.GetColorValue(kind).ok());
    let is_dark = ask(UIColorType::Background).is_none_or(|back| back.R < 128);
    let kind = if is_dark { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 };
    let accent = ask(kind).filter(|it| it.A > 0);
    let accent = accent.map(|it| (it.R as u32) << 16 | (it.G as u32) << 8 | it.B as u32);
    Look { is_dark, accent }
}

/// The last of the formats.
const ICONS: usize = 4;

/// In the order of `Font`, and the one of the icons.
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
            let brush = target.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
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
            self.target.Clear(Some(&color_of(back)));
        }
        Ok(())
    }

    /// Only what falls inside of an area is painted, until `unclip`.
    pub fn clip(&self, area: &Area) {
        // SAFETY: between `begin` and `end`, and with its own `unclip`.
        unsafe { self.target.PushAxisAlignedClip(&area_of(*area), D2D1_ANTIALIAS_MODE_ALIASED) };
    }

    pub fn unclip(&self) {
        // SAFETY: it undoes the `clip` before it.
        unsafe { self.target.PopAxisAlignedClip() };
    }

    /// The painting ends up in the same picture that it began with.
    pub fn end(&self, _picture: &mut Picture) -> Result<()> {
        // SAFETY: it closes what `begin` opened.
        unsafe { self.target.EndDraw(None, None) }
    }

    pub fn fill(&self, area: Area, radius: f32, with: Color) {
        let round = D2D1_ROUNDED_RECT { rect: area_of(area), radiusX: radius, radiusY: radius };
        // SAFETY: plain COM calls with values of ours.
        unsafe {
            self.brush.SetColor(&color_of(with));
            self.target.FillRoundedRectangle(&round, &self.brush);
        }
    }

    /// The outline of an area, on the inside of its edges.
    pub fn outline(&self, area: Area, radius: f32, with: Color, thickness: f32) {
        let inner = grown(area, -thickness / 2.0);
        let round = D2D1_ROUNDED_RECT { rect: area_of(inner), radiusX: radius, radiusY: radius };
        // SAFETY: plain COM calls with values of ours.
        unsafe {
            self.brush.SetColor(&color_of(with));
            self.target.DrawRoundedRectangle(&round, &self.brush, thickness, None);
        }
    }

    pub fn write(&self, font: Font, text: &str, area: Area, with: Color) {
        self.put(font as usize, text, area, with, DWRITE_TEXT_ALIGNMENT_LEADING);
    }

    pub fn write_centred(&self, font: Font, text: &str, area: Area, with: Color) {
        self.put(font as usize, text, area, with, DWRITE_TEXT_ALIGNMENT_CENTER);
    }

    /// In the middle of the area.
    pub fn icon(&self, icon: Icon, area: Area, with: Color) {
        self.put(ICONS, glyph(icon), area, with, DWRITE_TEXT_ALIGNMENT_CENTER);
    }

    fn put(&self, format: usize, text: &str, area: Area, with: Color, side: DWRITE_TEXT_ALIGNMENT) {
        let text: Vec<u16> = text.encode_utf16().collect();
        let format = &self.formats[format];
        let (options, measuring) = (D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        // SAFETY: plain COM calls. The text lives until they return.
        unsafe {
            let _ = format.SetTextAlignment(side);
            self.brush.SetColor(&color_of(with));
            self.target.DrawText(&text, format, &area_of(area), &self.brush, options, measuring);
        }
    }
}
