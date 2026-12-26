//! The menu: a flyout in the style of Windows 11, painted with Direct2D by the processor. It takes no
//! memory while it is closed. Everything in it applies at the first click.

use crate::config::Config;
use crate::screen::{new_window, Output, Picture};
use crate::script::{Drawing, Script};
use crate::text::Texts;
use serde_json::{json, Value};
use std::collections::HashMap;
use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{BitBlt, GetDC, ReleaseDC, SRCCOPY};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::ViewManagement::{UIColorType, UISettings};

/// Its measures, in pixels at 100 %.
const WIDTH: f32 = 384.0;
const HEIGHT: f32 = 640.0;
const PAD: f32 = 16.0;
const GAP: f32 = 6.0;
const STAGE_H: f32 = 124.0;
const BUTTON_H: f32 = 34.0;
const ROW_H: f32 = 52.0;
const LINE_H: f32 = 48.0;

const TRICKS: &[&str] = &[
    "wave", "love", "leap", "stretch", "code", "paint", "coffee", "fish", "butterfly", "sun", "stars", "cheer", "gloom",
    "startle", "dizzy", "charge",
];
const JOBS: &[&str] = &["cook", "brew", "jam", "forge", "conjure", "sprout", "hatch", "levitate"];
const TRIPS: &[&str] = &[
    "stroll", "run", "flip", "skate", "balloon", "umbrella", "cape", "climb", "chase", "bounce", "peek", "meteor",
    "parachute", "saucer", "jetpack", "plane",
];
const COATS: &[&str] = &["#d97757", "#5b9bd5", "#5fb89a", "#9d84e0", "#e0a83e", "#de7f9f", "#8089a0"];
const SWITCHES: &[&str] =
    &["roams", "walls", "falls", "follow_claude", "captions", "watch_typing", "above_fullscreen"];
const TABS: &[(&str, &str)] = &[("play", "\u{E7FC}"), ("look", "\u{E790}"), ("habits", "\u{E713}")];

/// What a click asks for.
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Tab(usize),
    Trick(String),
    Surprise,
    Set(String, Value),
    PickColor,
    Startup(bool),
}

struct Target {
    area: D2D_RECT_F,
    action: Action,
    /// Whether it moves with the list.
    is_scrolled: bool,
}

struct Theme {
    is_dark: bool,
    back: D2D1_COLOR_F,
    card: D2D1_COLOR_F,
    hover: D2D1_COLOR_F,
    line: D2D1_COLOR_F,
    text: D2D1_COLOR_F,
    faint: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    on_accent: D2D1_COLOR_F,
}

fn color(rgb: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| (rgb >> shift & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a: 1.0 }
}

impl Theme {
    /// Light or dark, and the accent, as chosen in the settings of Windows.
    fn current() -> Self {
        let settings = UISettings::new().ok();
        let ask = |kind| settings.as_ref().and_then(|it| it.GetColorValue(kind).ok());
        let is_dark = ask(UIColorType::Background).is_none_or(|back| back.R < 128);
        let kind = if is_dark { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 };
        let accent = ask(kind)
            .filter(|it| it.A > 0)
            .map_or(if is_dark { 0x60CDFF } else { 0x005FB8 }, |it| (it.R as u32) << 16 | (it.G as u32) << 8 | it.B as u32);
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

struct Formats {
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    strong: IDWriteTextFormat,
    small: IDWriteTextFormat,
    icon: IDWriteTextFormat,
}

struct Brushes {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    formats: Formats,
}

fn formats() -> Result<Formats> {
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let format = |family: PCWSTR, weight, size| {
            let (style, stretch) = (DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL);
            let format = factory.CreateTextFormat(family, None, weight, style, stretch, size, w!(""))?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            format.SetTrimming(&trimming, &factory.CreateEllipsisTrimmingSign(&format)?)?;
            Ok::<_, windows::core::Error>(format)
        };
        let segoe = w!("Segoe UI Variable Text");
        Ok(Formats {
            title: format(segoe, DWRITE_FONT_WEIGHT_SEMI_BOLD, 18.0)?,
            body: format(segoe, DWRITE_FONT_WEIGHT_NORMAL, 14.0)?,
            strong: format(segoe, DWRITE_FONT_WEIGHT_SEMI_BOLD, 14.0)?,
            small: format(segoe, DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
            icon: format(w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL, 15.0)?,
        })
    }
}

impl Brushes {
    fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                ..Default::default()
            })?;
            let brush = target.CreateSolidColorBrush(&color(0), None)?;
            Ok(Self { target, brush, formats: formats()? })
        }
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + width, bottom: y + height }
}

fn contains(area: &D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= area.left && x < area.right && y >= area.top && y < area.bottom
}

/// A drawing on its way to the screen: they go last, straight onto the pixels.
struct Placed {
    drawing: Drawing,
    x: i32,
    y: i32,
    clip: D2D_RECT_F,
    dim: f32,
}

/// What it needs to know to paint itself.
pub struct Sight<'a> {
    pub config: &'a Config,
    pub texts: &'a Texts,
    pub script: &'a Script,
    pub monitors: &'a [String],
    pub doing: &'a str,
    pub title: &'a str,
    pub starts_up: bool,
}

pub struct Panel {
    pub window: HWND,
    /// Something of its own is open over it, so losing the focus does not close it.
    pub is_busy: bool,
    brushes: Brushes,
    theme: Theme,
    picture: Picture,
    scale: f32,
    tab: usize,
    scroll: f32,
    longest: f32,
    frame: u32,
    acted: String,
    pointer: Option<(f32, f32)>,
    focus: Option<usize>,
    shows_focus: bool,
    targets: Vec<Target>,
    thumbs: HashMap<String, (Drawing, i32, i32)>,
}

/// One painting of the panel: where the next thing goes, and what has been put so far.
struct Page<'a> {
    panel: &'a Brushes,
    theme: &'a Theme,
    sight: &'a Sight<'a>,
    scale: f32,
    pointer: Option<(f32, f32)>,
    focus: Option<usize>,
    y: f32,
    view: D2D_RECT_F,
    is_scrolled: bool,
    targets: Vec<Target>,
    placed: Vec<Placed>,
}

impl Page<'_> {
    fn fill(&self, area: D2D_RECT_F, radius: f32, with: D2D1_COLOR_F) {
        let round = D2D1_ROUNDED_RECT { rect: area, radiusX: radius, radiusY: radius };
        unsafe {
            self.panel.brush.SetColor(&with);
            self.panel.target.FillRoundedRectangle(&round, &self.panel.brush);
        }
    }

    fn outline(&self, area: D2D_RECT_F, radius: f32, with: D2D1_COLOR_F, thickness: f32) {
        let half = thickness / 2.0;
        let inner = D2D_RECT_F {
            left: area.left + half, top: area.top + half, right: area.right - half, bottom: area.bottom - half,
        };
        let round = D2D1_ROUNDED_RECT { rect: inner, radiusX: radius, radiusY: radius };
        unsafe {
            self.panel.brush.SetColor(&with);
            self.panel.target.DrawRoundedRectangle(&round, &self.panel.brush, thickness, None);
        }
    }

    fn write(&self, text: &str, area: D2D_RECT_F, format: &IDWriteTextFormat, with: D2D1_COLOR_F, is_centred: bool) {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let _ = format
                .SetTextAlignment(if is_centred { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING });
            self.panel.brush.SetColor(&with);
            self.panel.target.DrawText(
                &text, format, &area, &self.panel.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Makes an area answer to clicks. Says whether the pointer is on it.
    fn target(&mut self, area: D2D_RECT_F, action: Action) -> bool {
        let is_in_view = !self.is_scrolled || self.pointer.is_some_and(|(x, y)| contains(&self.view, x, y));
        let is_over = is_in_view && self.pointer.is_some_and(|(x, y)| contains(&area, x, y));
        if self.focus == Some(self.targets.len()) {
            let around =
                D2D_RECT_F { left: area.left - 2.0, top: area.top - 2.0, right: area.right + 2.0, bottom: area.bottom + 2.0 };
            self.outline(around, 7.0, self.theme.text, 2.0);
        }
        self.targets.push(Target { area, action, is_scrolled: self.is_scrolled });
        is_over
    }

    fn tr(&self, key: &str) -> String {
        self.sight.texts.get(key).to_string()
    }

    fn heading(&mut self, key: &str) {
        self.y += 8.0;
        let area = rect(PAD, self.y, WIDTH - PAD * 2.0, 22.0);
        self.write(&self.tr(key), area, &self.panel.formats.strong, self.theme.text, false);
        self.y += 28.0;
    }

    /// The areas of `count` things laid out in rows. Leaves the page under them.
    fn grid(&mut self, count: usize, per_row: usize, height: f32) -> Vec<D2D_RECT_F> {
        let width = (WIDTH - PAD * 2.0 - GAP * (per_row - 1) as f32) / per_row as f32;
        let top = self.y;
        self.y += count.div_ceil(per_row) as f32 * (height + GAP);
        (0..count)
            .map(|i| {
                let (column, row) = (i % per_row, i / per_row);
                rect(PAD + column as f32 * (width + GAP), top + row as f32 * (height + GAP), width, height)
            })
            .collect()
    }

    fn button(&mut self, area: D2D_RECT_F, text: &str, is_chosen: bool, action: Action) {
        let is_over = self.target(area, action);
        let theme = self.theme;
        let (back, front) = match (is_chosen, is_over) {
            (true, _) => (theme.accent, theme.on_accent),
            (_, true) => (theme.hover, theme.text),
            _ => (theme.card, theme.text),
        };
        self.fill(area, 5.0, back);
        if !is_chosen {
            self.outline(area, 5.0, theme.line, 1.0);
        }
        let inner = D2D_RECT_F { left: area.left + 4.0, right: area.right - 4.0, ..area };
        self.write(text, inner, &self.panel.formats.small, front, true);
    }

    /// One of several, in a row of buttons.
    fn choice(&mut self, key: &str, options: Vec<(Value, String)>) {
        let current = self.sight.config.values()[key].clone();
        let areas = self.grid(options.len(), options.len(), BUTTON_H);
        for (area, (value, text)) in areas.into_iter().zip(options) {
            self.button(area, &text, value == current, Action::Set(key.into(), value));
        }
    }

    /// A tile to choose something by its looks.
    fn tile(&mut self, area: D2D_RECT_F, is_chosen: bool, action: Action) {
        let is_over = self.target(area, action);
        let theme = self.theme;
        self.fill(area, 6.0, if is_over { theme.hover } else { theme.card });
        let (line, thickness) = if is_chosen { (theme.accent, 2.0) } else { (theme.line, 1.0) };
        self.outline(area, 6.0, line, thickness);
    }

    fn place(&mut self, drawing: Drawing, x: f32, y: f32, clip: D2D_RECT_F, dim: f32) {
        let (x, y) = ((x * self.scale).round() as i32, (y * self.scale).round() as i32);
        self.placed.push(Placed { drawing, x, y, clip, dim });
    }

    fn switch(&mut self, title: &str, about: &str, is_on: bool, action: Action) {
        let area = rect(PAD, self.y, WIDTH - PAD * 2.0, if about.is_empty() { 42.0 } else { ROW_H });
        self.y = area.bottom + GAP;
        let is_over = self.target(area, action);
        let theme = self.theme;
        self.fill(area, 5.0, if is_over { theme.hover } else { theme.card });
        self.outline(area, 5.0, theme.line, 1.0);
        let (left, width) = (area.left + 12.0, area.right - area.left - 76.0);
        if about.is_empty() {
            self.write(title, rect(left, area.top, width, 42.0), &self.panel.formats.body, theme.text, false);
        } else {
            self.write(title, rect(left, area.top + 6.0, width, 20.0), &self.panel.formats.body, theme.text, false);
            self.write(about, rect(left, area.top + 26.0, width, 18.0), &self.panel.formats.small, theme.faint, false);
        }
        let knob = rect(area.right - 52.0, (area.top + area.bottom) / 2.0 - 10.0, 40.0, 20.0);
        if is_on {
            self.fill(knob, 10.0, theme.accent);
            self.fill(rect(knob.right - 17.0, knob.top + 3.0, 14.0, 14.0), 7.0, theme.on_accent);
        } else {
            self.outline(knob, 10.0, theme.faint, 1.0);
            self.fill(rect(knob.left + 4.0, knob.top + 4.0, 12.0, 12.0), 6.0, theme.faint);
        }
    }

    // ── Tabs ─────────────────────────────────────────────────────────────────

    fn play(&mut self, thumbs: &mut HashMap<String, (Drawing, i32, i32)>) {
        let surprise = self.grid(1, 1, BUTTON_H)[0];
        self.button(surprise, &self.tr("panel.surprise"), false, Action::Surprise);
        let (is_shown, is_quiet) = (self.sight.config.is_on("shown"), self.sight.config.is_on("quiet"));
        self.switch(&self.tr("panel.show"), "", is_shown, Action::Set("shown".into(), json!(!is_shown)));
        self.switch(&self.tr("panel.quiet"), "", is_quiet, Action::Set("quiet".into(), json!(!is_quiet)));
        for (heading, names) in [("panel.tricks", TRICKS), ("panel.jobs", JOBS)] {
            self.heading(heading);
            let areas = self.grid(names.len(), 3, 84.0);
            for (area, name) in areas.into_iter().zip(names) {
                self.tile(area, false, Action::Trick(name.to_string()));
                let (width, height) = (area.right - area.left - 4.0, 56.0);
                let (w, h) = ((width * self.scale) as i32, (height * self.scale) as i32);
                let script = self.sight.script;
                let unit = self.scale as f64;
                let (drawing, ..) = thumbs
                    .entry(name.to_string())
                    .or_insert_with(|| (script.act(name, None, unit, w, h).unwrap_or_default(), w, h));
                self.place(drawing.clone(), area.left + 2.0, area.top + 4.0, self.view, 1.0);
                let label = rect(area.left + 4.0, area.bottom - 22.0, width - 4.0, 18.0);
                self.write(&self.tr(&format!("doing.{name}")), label, &self.panel.formats.small, self.theme.faint, true);
            }
        }
        self.heading("panel.trips");
        let areas = self.grid(TRIPS.len(), 2, BUTTON_H);
        for (area, name) in areas.into_iter().zip(TRIPS) {
            self.button(area, &self.tr(&format!("doing.{name}")), false, Action::Trick(name.to_string()));
        }
    }

    fn coats(&mut self) {
        let current = self.sight.config.text("coat").to_lowercase();
        let areas = self.grid(COATS.len() + 1, COATS.len() + 1, 38.0);
        for (area, coat) in areas.iter().zip(COATS) {
            self.tile(*area, current == *coat, Action::Set("coat".into(), json!(coat)));
            let (x, y) = ((area.left + area.right) / 2.0, (area.top + area.bottom) / 2.0);
            let rgb = u32::from_str_radix(&coat[1..], 16).unwrap_or(0);
            self.fill(rect(x - 9.0, y - 9.0, 18.0, 18.0), 9.0, color(rgb));
        }
        if let Some(last) = areas.last() {
            self.tile(*last, !COATS.contains(&current.as_str()), Action::PickColor);
            self.write("\u{EF3C}", *last, &self.panel.formats.icon, self.theme.faint, true);
        }
    }

    fn wardrobe(&mut self, kind: &str, names: &[String], thumbs: &mut HashMap<String, (Drawing, i32, i32)>) {
        self.heading(&format!("settings.{kind}.label"));
        let current = self.sight.config.text(kind).to_string();
        let areas = self.grid(names.len() + 1, 4, 74.0);
        for (area, name) in areas.into_iter().zip(std::iter::once("none").chain(names.iter().map(String::as_str))) {
            self.tile(area, current == name, Action::Set(kind.into(), json!(name)));
            let script = self.sight.script;
            let unit = (self.scale * 1.6) as f64;
            let (drawing, width, height) = thumbs
                .entry(format!("{kind}{name}"))
                .or_insert_with(|| script.portrait(kind, name, unit).unwrap_or_default());
            let (width, height) = (*width as f32 / self.scale, *height as f32 / self.scale);
            let x = (area.left + area.right - width) / 2.0;
            let floor = area.bottom - 24.0;
            self.place(drawing.clone(), x, floor - height, self.view, 1.0);
            let label = rect(area.left + 2.0, area.bottom - 21.0, area.right - area.left - 4.0, 18.0);
            self.write(&self.tr(&format!("settings.{kind}.{name}")), label, &self.panel.formats.small, self.theme.faint, true);
        }
    }

    fn look(&mut self, thumbs: &mut HashMap<String, (Drawing, i32, i32)>) {
        self.heading("settings.size.label");
        let sizes = ["small", "medium", "large", "huge"];
        self.choice("size", sizes.iter().map(|it| (json!(it), self.tr(&format!("settings.size.{it}")))).collect());
        self.heading("settings.coat.label");
        self.coats();
        let (hats, glasses) = self.sight.script.names();
        self.wardrobe("hat", &hats, thumbs);
        self.wardrobe("glasses", &glasses, thumbs);
    }

    fn floor(&mut self) {
        let height = self.sight.config.number("floor_offset");
        let area = rect(PAD, self.y, WIDTH - PAD * 2.0, ROW_H);
        self.y = area.bottom + GAP;
        self.fill(area, 5.0, self.theme.card);
        self.outline(area, 5.0, self.theme.line, 1.0);
        let title = rect(area.left + 12.0, area.top, 200.0, ROW_H);
        self.write(&self.tr("settings.floor_offset.label"), title, &self.panel.formats.body, self.theme.text, false);
        let mut step = |x: f32, sign: &str, by: i64| {
            let to = (height + by).clamp(-200, 600);
            self.button(rect(x, area.top + 10.0, 32.0, 32.0), sign, false, Action::Set("floor_offset".into(), json!(to)));
        };
        step(area.right - 124.0, "−", -2);
        step(area.right - 42.0, "+", 2);
        let number = rect(area.right - 90.0, area.top, 46.0, ROW_H);
        self.write(&height.to_string(), number, &self.panel.formats.body, self.theme.text, true);
    }

    fn habits(&mut self) {
        self.heading("settings.pace.label");
        let paces = ["minimal", "low", "medium", "high"];
        self.choice("pace", paces.iter().map(|it| (json!(it), self.tr(&format!("settings.pace.{it}")))).collect());
        self.y += 4.0;
        for key in SWITCHES {
            let (title, about) = (self.tr(&format!("settings.{key}.label")), self.tr(&format!("settings.{key}.description")));
            let is_on = self.sight.config.is_on(key);
            self.switch(&title, &about, is_on, Action::Set(key.to_string(), json!(!is_on)));
        }
        self.floor();
        self.heading("panel.sleep");
        let minutes = self.tr("panel.minutes");
        self.choice("sleep_after", [1, 5, 15, 30].iter().map(|it| (json!(it), minutes.replace("{count}", &it.to_string()))).collect());
        if self.sight.monitors.len() > 1 {
            self.heading("settings.monitor.label");
            let mut options = vec![(json!(""), self.tr("win.auto"))];
            let names = self.sight.monitors.iter();
            options.extend(names.map(|name| (json!(name), name.trim_start_matches(r"\\.\DISPLAY").to_string())));
            self.choice("monitor", options);
        }
        self.y += 8.0;
        let starts_up = self.sight.starts_up;
        self.switch(&self.tr("win.startup"), "", starts_up, Action::Startup(!starts_up));
    }

    // ── What is always there ─────────────────────────────────────────────────

    fn stage(&mut self, frame: u32) {
        let area = rect(PAD, self.y, WIDTH - PAD * 2.0, STAGE_H);
        // Always dark: it has a good few white things.
        self.fill(area, 8.0, color(0x2B2F4A));
        let is_shown = self.sight.config.is_on("shown");
        let (width, height) = ((area.right - area.left - 4.0), STAGE_H - 10.0);
        let (w, h) = ((width * self.scale) as i32, (height * self.scale) as i32);
        let drawing = self.sight.script.act(self.sight.doing, Some(frame), 2.0 * self.scale as f64, w, h);
        self.place(drawing.unwrap_or_default(), area.left + 2.0, area.top + 2.0, area, if is_shown { 1.0 } else { 0.4 });
        self.y = area.bottom + 6.0;
        let mut status = self.tr(&if is_shown { format!("doing.{}", self.sight.doing) } else { "panel.away".into() });
        if is_shown && ["dance", "watch"].contains(&self.sight.doing) && !self.sight.title.is_empty() {
            status = format!("{status} · {}", self.sight.title);
        }
        self.write(&status, rect(PAD, self.y, WIDTH - PAD * 2.0, 20.0), &self.panel.formats.small, self.theme.faint, true);
        self.y += 26.0;
    }

    fn tabs(&mut self, current: usize) {
        let areas = self.grid(TABS.len(), TABS.len(), 38.0);
        for (i, (area, (name, glyph))) in areas.into_iter().zip(TABS).enumerate() {
            let is_over = self.target(area, Action::Tab(i));
            if is_over || i == current {
                self.fill(area, 5.0, if i == current { self.theme.card } else { self.theme.hover });
            }
            let with = if i == current { self.theme.text } else { self.theme.faint };
            self.write(glyph, rect(area.left + 14.0, area.top, 20.0, 36.0), &self.panel.formats.icon, with, false);
            let label = rect(area.left + 40.0, area.top, area.right - area.left - 44.0, 36.0);
            self.write(&self.tr(&format!("panel.{name}")), label, &self.panel.formats.body, with, false);
            if i == current {
                let middle = (area.left + area.right) / 2.0;
                self.fill(rect(middle - 10.0, area.bottom - 3.0, 20.0, 3.0), 1.5, self.theme.accent);
            }
        }
    }
}

impl Panel {
    /// Opens over `anchor`, or by the corner of the taskbar, always inside the monitor.
    pub fn open(output: &Output, anchor: Option<RECT>) -> Result<Self> {
        let scale = output.scale as f32;
        let work = output.work;
        let margin = (12.0 * scale) as i32;
        let width = (WIDTH * scale).round() as i32;
        let height = ((HEIGHT * scale).round() as i32).min(work.bottom - work.top - margin * 2);
        let (mut x, mut y) = (work.right - width - margin, work.bottom - height - margin);
        if let Some(pet) = anchor {
            // Beside it, not over it: it shows what you choose.
            let is_right = pet.left + pet.right > work.left + work.right;
            x = if is_right { pet.left - width - margin } else { pet.right + margin };
            y = pet.bottom - height;
        }
        x = x.clamp(work.left + margin, (work.right - width - margin).max(work.left + margin));
        y = y.clamp(work.top + margin, (work.bottom - height - margin).max(work.top + margin));
        let theme = Theme::current();
        let window = new_window(WS_POPUP, WS_EX_TOOLWINDOW | WS_EX_TOPMOST)?;
        let is_dark = windows::core::BOOL::from(theme.is_dark);
        let corners = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, &is_dark as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, &corners as *const _ as _, 4);
            SetWindowPos(window, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE)?;
        }
        Ok(Self {
            window,
            is_busy: false,
            brushes: Brushes::new()?,
            theme,
            picture: Picture::new(width, height)?,
            scale,
            tab: 0,
            scroll: 0.0,
            longest: 0.0,
            frame: 0,
            acted: String::new(),
            pointer: None,
            focus: None,
            shows_focus: false,
            targets: Vec::new(),
            thumbs: HashMap::new(),
        })
    }

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.window, SW_SHOW);
            let _ = SetForegroundWindow(self.window);
        }
    }

    pub fn paint(&mut self, sight: &Sight, is_new_frame: bool) -> Result<()> {
        if self.acted != sight.doing {
            (self.acted, self.frame) = (sight.doing.to_string(), 0);
        } else if is_new_frame {
            self.frame += 1;
        }
        let (width, height) = (self.picture.width, self.picture.height);
        let tall = height as f32 / self.scale;
        let target = &self.brushes.target;
        unsafe {
            target.BindDC(self.picture.dc, &RECT { left: 0, top: 0, right: width, bottom: height })?;
            target.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            target.BeginDraw();
            target.Clear(Some(&self.theme.back));
        }
        let mut page = Page {
            panel: &self.brushes,
            theme: &self.theme,
            sight,
            scale: self.scale,
            pointer: self.pointer,
            focus: self.focus.filter(|_| self.shows_focus),
            y: 12.0,
            view: rect(0.0, 0.0, WIDTH, tall),
            is_scrolled: false,
            targets: Vec::new(),
            placed: Vec::new(),
        };
        page.write(&page.tr("name"), rect(PAD, page.y, 240.0, 26.0), &page.panel.formats.title, self.theme.text, false);
        page.y += 34.0;
        page.stage(self.frame);
        page.tabs(self.tab);
        page.view = rect(0.0, page.y + 2.0, WIDTH, tall - page.y - 2.0);
        let top = page.view.top + 4.0;
        (page.is_scrolled, page.y) = (true, top - self.scroll);
        unsafe { target.PushAxisAlignedClip(&page.view, D2D1_ANTIALIAS_MODE_ALIASED) };
        match self.tab {
            0 => page.play(&mut self.thumbs),
            1 => page.look(&mut self.thumbs),
            _ => page.habits(),
        }
        let room = page.view.bottom - top;
        let length = page.y + self.scroll - top + 10.0;
        self.longest = (length - room).max(0.0);
        if self.longest > 0.0 {
            let bar = (room * room / length).max(24.0);
            let at = page.view.top + (room - bar) * self.scroll / self.longest;
            page.fill(rect(WIDTH - 7.0, at, 3.0, bar), 1.5, self.theme.faint);
        }
        unsafe {
            target.PopAxisAlignedClip();
        }
        let Page { targets, placed, .. } = page;
        unsafe { target.EndDraw(None, None)? };
        self.targets = targets;
        let whole = |it: f32| (it * self.scale).round() as i32;
        for it in placed {
            let clip = RECT { left: whole(it.clip.left), top: whole(it.clip.top), right: whole(it.clip.right), bottom: whole(it.clip.bottom) };
            self.picture.draw(&it.drawing, it.x, it.y, clip, it.dim);
        }
        unsafe {
            let screen = GetDC(Some(self.window));
            let shown = BitBlt(screen, 0, 0, width, height, Some(self.picture.dc), 0, 0, SRCCOPY);
            ReleaseDC(Some(self.window), screen);
            shown
        }
    }

    // ── Pointer and keyboard ─────────────────────────────────────────────────

    fn hit(&self, x: f32, y: f32) -> Option<&Target> {
        // Those of the list slide under the header, which came first.
        self.targets.iter().find(|it| contains(&it.area, x, y))
    }

    pub fn point(&mut self, at: Option<(i32, i32)>) {
        self.pointer = at.map(|(x, y)| (x as f32 / self.scale, y as f32 / self.scale));
    }

    pub fn click(&mut self) -> Option<Action> {
        self.shows_focus = false;
        let (x, y) = self.pointer?;
        let list_top = self.targets.iter().filter(|it| !it.is_scrolled).map(|it| it.area.bottom).fold(0.0, f32::max);
        self.hit(x, y).filter(|it| !it.is_scrolled || y > list_top).map(|it| it.action.clone())
    }

    pub fn wheel(&mut self, notches: f32) {
        self.scroll = (self.scroll - notches * LINE_H * 1.5).clamp(0.0, self.longest);
    }

    pub fn go_to(&mut self, tab: usize) {
        (self.tab, self.scroll) = (tab.min(TABS.len() - 1), 0.0);
    }

    /// Forgets the drawings: it wears something else now.
    pub fn redraw(&mut self) {
        self.thumbs.clear();
    }

    /// Moves with Tab and the arrows, and chooses with Enter or the space bar.
    pub fn key(&mut self, key: u16, is_shifted: bool) -> Option<Action> {
        let count = self.targets.len();
        if count == 0 {
            return None;
        }
        let by = match VIRTUAL_KEY(key) {
            VK_TAB if is_shifted => -1,
            VK_LEFT | VK_UP => -1,
            VK_TAB | VK_RIGHT | VK_DOWN => 1,
            VK_RETURN | VK_SPACE => return self.focus.and_then(|i| self.targets.get(i)).map(|it| it.action.clone()),
            VK_PRIOR => {
                self.wheel(4.0);
                return None;
            }
            VK_NEXT => {
                self.wheel(-4.0);
                return None;
            }
            _ => return None,
        };
        let next = self.focus.map_or(if by > 0 { 0 } else { count - 1 }, |i| (i as i32 + by).rem_euclid(count as i32) as usize);
        (self.focus, self.shows_focus) = (Some(next), true);
        let it = &self.targets[next];
        if it.is_scrolled {
            let tall = self.picture.height as f32 / self.scale;
            let top = self.targets.iter().filter(|it| !it.is_scrolled).map(|it| it.area.bottom).fold(0.0, f32::max) + 12.0;
            let off = (it.area.bottom + 12.0 - tall).max(0.0) - (top - it.area.top).max(0.0);
            self.scroll = (self.scroll + off).clamp(0.0, self.longest);
        }
        None
    }

    pub fn save_picture(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        crate::save_bmp(&mut self.picture, path)
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

/// Any of its tricks, jobs or trips.
pub fn any_trick(seed: usize) -> &'static str {
    let all = TRICKS.len() + JOBS.len() + TRIPS.len();
    TRICKS.iter().chain(JOBS).chain(TRIPS).nth(seed % all).copied().unwrap_or("wave")
}

pub fn all_tricks() -> impl Iterator<Item = &'static str> {
    TRICKS.iter().chain(JOBS).chain(TRIPS).copied()
}

pub fn wide(text: &str) -> HSTRING {
    HSTRING::from(text)
}
