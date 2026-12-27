//! What the menu has in it: its three tabs and what they are made of.

use crate::config::Config;
use crate::drawing::Drawing;
use crate::platform::Brushes;
use crate::platform::Chat;
use crate::script::Script;
use crate::text::Texts;
use crate::theme::{color, contains, grown, rect, Area, Font, Icon, Theme};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Its measures, in pixels at 100 %.
pub const WIDTH: f32 = 384.0;
pub const HEIGHT: f32 = 640.0;
const PAD: f32 = 16.0;
const GAP: f32 = 6.0;
const STAGE_H: f32 = 124.0;
const BUTTON_H: f32 = 34.0;
const ROW_H: f32 = 52.0;
const SHORT_ROW_H: f32 = 42.0;

#[rustfmt::skip]
const TRICKS: &[&str] = &[
    "wave", "love", "leap", "stretch", "code", "paint", "coffee", "fish", "butterfly", "sun",
    "stars", "cheer", "gloom", "startle", "dizzy", "charge",
];
const JOBS: &[&str] = &["cook", "brew", "jam", "forge", "conjure", "sprout", "hatch", "levitate"];
#[rustfmt::skip]
const TRIPS: &[&str] = &[
    "stroll", "run", "flip", "skate", "balloon", "umbrella", "cape", "climb", "chase", "bounce",
    "peek", "meteor", "parachute", "saucer", "jetpack", "plane",
];
const COATS: &[&str] =
    &["#d97757", "#5b9bd5", "#5fb89a", "#9d84e0", "#e0a83e", "#de7f9f", "#8089a0"];
/// The ones of the grid that opens where the system has no dialog for colours: how strong and how light
/// each row is, and how many hues there are in it. The last column has the greys.
const TONES: &[(f32, f32)] = &[(0.65, 0.78), (0.60, 0.65), (0.55, 0.52), (0.55, 0.38)];
const HUES: usize = 11;
const SIZES: &[&str] = &["small", "medium", "large", "huge"];
const PACES: &[&str] = &["minimal", "low", "medium", "high"];
#[rustfmt::skip]
const SWITCHES: &[&str] = &[
    "roams", "walls", "falls", "follow_claude", "follow_chat", "captions", "watch_typing",
    "above_fullscreen",
];
/// How many minutes without you until it falls asleep.
const NAPS: &[i64] = &[1, 5, 15, 30];
/// Their names and their icons.
pub const TABS: &[(&str, Icon)] =
    &[("play", Icon::Play), ("look", Icon::Look), ("habits", Icon::Habits)];

/// What it does right where it stands.
pub fn acts() -> impl Iterator<Item = &'static str> {
    TRICKS.iter().chain(JOBS).copied()
}

/// What takes it all over the screen, or out of it.
pub fn trips() -> impl Iterator<Item = &'static str> {
    TRIPS.iter().copied()
}

pub fn any_trick(seed: usize) -> &'static str {
    let all = TRICKS.len() + JOBS.len() + TRIPS.len();
    acts().chain(trips()).nth(seed % all).unwrap_or("wave")
}

/// What a click asks for.
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Tab(usize),
    Trick(String),
    Surprise,
    Set(String, Value),
    PickColor,
    Startup(bool),
    /// One of those of the command line.
    Order(&'static str),
}

/// What the card at the top has to say about versions.
#[derive(Clone, PartialEq, Debug)]
pub enum Card {
    Nothing,
    /// There is a new one.
    Offer {
        version: String,
        notes: Vec<String>,
    },
    /// How much of it is here, from 0 to 1.
    Bringing {
        version: String,
        done: f64,
    },
    /// This one is new, and you have not seen what it brings.
    Fresh {
        version: String,
        notes: Vec<String>,
    },
}

/// A colour as 0xRRGGBB. The hue goes from 0 to 1, all the way around.
fn hsl(hue: f32, strength: f32, light: f32) -> u32 {
    let reach = strength * light.min(1.0 - light);
    let part = |shift: f32| {
        let at = (shift + hue * 12.0) % 12.0;
        let it = light - reach * (at - 3.0).min(9.0 - at).clamp(-1.0, 1.0);
        (it * 255.0).round() as u32
    };
    part(0.0) << 16 | part(8.0) << 8 | part(4.0)
}

fn set(key: &str, value: impl Into<Value>) -> Action {
    Action::Set(key.into(), value.into())
}

/// Something that answers to clicks.
pub struct Target {
    pub area: Area,
    pub action: Action,
    /// Whether it moves with the list.
    pub is_scrolled: bool,
}

/// A drawing on its way to the screen: they go last, straight onto the pixels.
pub struct Placed {
    pub drawing: Drawing,
    pub x: i32,
    pub y: i32,
    pub clip: Area,
    pub dim: f32,
}

/// The drawings of the tiles, with their size in pixels. They are made once.
pub type Thumbs = HashMap<String, (Drawing, i32, i32)>;

/// What it needs to know to paint itself.
pub struct Sight<'a> {
    pub config: &'a Config,
    pub texts: &'a Texts,
    pub script: &'a Script,
    pub monitors: &'a [String],
    pub doing: &'a str,
    pub title: &'a str,
    pub starts_up: bool,
    pub card: Card,
    /// The key of what the button that looks for new versions says.
    pub update_note: &'a str,
}

/// One painting of the menu: where the next thing goes, and what has been put so far.
pub struct Page<'a> {
    pub on: &'a Brushes,
    pub theme: &'a Theme,
    pub sight: &'a Sight<'a>,
    pub scale: f32,
    pub pointer: Option<(f32, f32)>,
    pub focus: Option<usize>,
    pub y: f32,
    pub view: Area,
    pub is_scrolled: bool,
    pub targets: Vec<Target>,
    pub placed: Vec<Placed>,
}

impl Page<'_> {
    fn tr(&self, key: &str) -> String {
        self.sight.texts.get(key).to_string()
    }

    // ── What it is made of ───────────────────────────────────────────────────

    /// Makes an area answer to clicks. Says whether the pointer is on it.
    fn target(&mut self, area: Area, action: Action) -> bool {
        let is_on = |area: &Area| self.pointer.is_some_and(|at| contains(area, at));
        let is_over = is_on(&area) && (!self.is_scrolled || is_on(&self.view));
        if self.focus == Some(self.targets.len()) {
            self.on.outline(grown(area, 2.0), 7.0, self.theme.text, 2.0);
        }
        self.targets.push(Target { area, action, is_scrolled: self.is_scrolled });
        is_over
    }

    /// The whole width, and `height` tall. Leaves the page under it.
    fn row(&mut self, height: f32) -> Area {
        let area = rect(PAD, self.y, WIDTH - PAD * 2.0, height);
        self.y = area.bottom + GAP;
        area
    }

    /// The areas of `count` things laid out in rows. Leaves the page under them.
    fn grid(&mut self, count: usize, per_row: usize, height: f32) -> Vec<Area> {
        let width = (WIDTH - PAD * 2.0 - GAP * (per_row - 1) as f32) / per_row as f32;
        let top = self.y;
        self.y += count.div_ceil(per_row) as f32 * (height + GAP);
        let place = |i: usize| {
            let (column, row) = ((i % per_row) as f32, (i / per_row) as f32);
            rect(PAD + column * (width + GAP), top + row * (height + GAP), width, height)
        };
        (0..count).map(place).collect()
    }

    fn heading(&mut self, key: &str) {
        let area = rect(PAD, self.y + 8.0, WIDTH - PAD * 2.0, 22.0);
        self.on.write(Font::Strong, &self.tr(key), area, self.theme.text);
        self.y += 36.0;
    }

    fn card(&self, area: Area, is_over: bool) {
        let theme = self.theme;
        self.on.fill(area, 5.0, if is_over { theme.hover } else { theme.card });
        self.on.outline(area, 5.0, theme.line, 1.0);
    }

    fn button(&mut self, area: Area, text: &str, is_chosen: bool, action: Action) {
        let is_over = self.target(area, action);
        let theme = self.theme;
        if is_chosen {
            self.on.fill(area, 5.0, theme.accent);
        } else {
            self.card(area, is_over);
        }
        let inner = Area { left: area.left + 4.0, right: area.right - 4.0, ..area };
        let with = if is_chosen { theme.on_accent } else { theme.text };
        self.on.write_centred(Font::Small, text, inner, with);
    }

    /// One of several, in a row of buttons.
    fn choice(&mut self, key: &str, options: Vec<(Value, String)>) {
        let current = self.sight.config.values()[key].clone();
        let areas = self.grid(options.len(), options.len(), BUTTON_H);
        for (area, (value, text)) in areas.into_iter().zip(options) {
            self.button(area, &text, value == current, set(key, value));
        }
    }

    /// The same, for a setting whose options have a name.
    fn named_choice(&mut self, key: &str, names: &[&str]) {
        let text = |name: &&str| (json!(name), self.tr(&format!("settings.{key}.{name}")));
        self.choice(key, names.iter().map(text).collect());
    }

    /// A tile to choose something by its looks.
    fn tile(&mut self, area: Area, is_chosen: bool, action: Action) {
        let is_over = self.target(area, action);
        let theme = self.theme;
        self.on.fill(area, 6.0, if is_over { theme.hover } else { theme.card });
        let (line, thickness) = if is_chosen { (theme.accent, 2.0) } else { (theme.line, 1.0) };
        self.on.outline(area, 6.0, line, thickness);
    }

    /// The name at the foot of a tile.
    fn caption(&self, key: &str, area: Area) {
        let foot = Area {
            left: area.left + 2.0,
            top: area.bottom - 22.0,
            right: area.right - 2.0,
            bottom: area.bottom - 4.0,
        };
        self.on.write_centred(Font::Small, &self.tr(key), foot, self.theme.faint);
    }

    fn place(&mut self, drawing: Drawing, x: f32, y: f32, clip: Area, dim: f32) {
        let whole = |it: f32| (it * self.scale).round() as i32;
        self.placed.push(Placed { drawing, x: whole(x), y: whole(y), clip, dim });
    }

    fn switch(&mut self, title: &str, about: &str, is_on: bool, action: Action) {
        let area = self.row(if about.is_empty() { SHORT_ROW_H } else { ROW_H });
        let is_over = self.target(area, action);
        self.card(area, is_over);
        let (on, theme) = (self.on, self.theme);
        let (left, width) = (area.left + 12.0, area.right - area.left - 76.0);
        if about.is_empty() {
            on.write(Font::Body, title, rect(left, area.top, width, SHORT_ROW_H), theme.text);
        } else {
            on.write(Font::Body, title, rect(left, area.top + 6.0, width, 20.0), theme.text);
            on.write(Font::Small, about, rect(left, area.top + 26.0, width, 18.0), theme.faint);
        }
        let knob = rect(area.right - 52.0, (area.top + area.bottom) / 2.0 - 10.0, 40.0, 20.0);
        if is_on {
            on.fill(knob, 10.0, theme.accent);
            on.fill(rect(knob.right - 17.0, knob.top + 3.0, 14.0, 14.0), 7.0, theme.on_accent);
        } else {
            on.outline(knob, 10.0, theme.faint, 1.0);
            on.fill(rect(knob.left + 4.0, knob.top + 4.0, 12.0, 12.0), 6.0, theme.faint);
        }
    }

    // ── What is always there ─────────────────────────────────────────────────

    pub fn title(&mut self) {
        let area = rect(PAD, self.y, 240.0, 26.0);
        self.on.write(Font::Title, &self.tr("name"), area, self.theme.text);
        self.y += 34.0;
    }

    /// The pet itself, doing what it is doing, and what that is called.
    pub fn stage(&mut self, frame: u32) {
        let area = rect(PAD, self.y, WIDTH - PAD * 2.0, STAGE_H);
        // Always dark: it has a good few white things.
        self.on.fill(area, 8.0, color(0x2B2F4A));
        let is_shown = self.sight.config.is_on("shown");
        let (width, height) = (area.right - area.left - 4.0, STAGE_H - 10.0);
        let (w, h) = ((width * self.scale) as i32, (height * self.scale) as i32);
        let unit = 2.0 * self.scale as f64;
        let drawing = self.sight.script.act(self.sight.doing, Some(frame), unit, w, h);
        let dim = if is_shown { 1.0 } else { 0.4 };
        self.place(drawing.unwrap_or_default(), area.left + 2.0, area.top + 2.0, area, dim);
        let under = rect(PAD, area.bottom + 6.0, WIDTH - PAD * 2.0, 20.0);
        self.on.write_centred(Font::Small, &self.status(is_shown), under, self.theme.faint);
        self.y = area.bottom + 32.0;
    }

    fn status(&self, is_shown: bool) -> String {
        let (doing, title) = (self.sight.doing, self.sight.title);
        if !is_shown {
            return self.tr("panel.away");
        }
        let status = self.tr(&format!("doing.{doing}"));
        let has_title = ["dance", "watch"].contains(&doing) && !title.is_empty();
        if has_title {
            format!("{status} · {title}")
        } else {
            status
        }
    }

    pub fn tabs(&mut self, current: usize) {
        let areas = self.grid(TABS.len(), TABS.len(), 38.0);
        let (on, theme) = (self.on, self.theme);
        for (i, (area, (name, icon))) in areas.into_iter().zip(TABS).enumerate() {
            let (is_over, is_current) = (self.target(area, Action::Tab(i)), i == current);
            if is_over || is_current {
                on.fill(area, 5.0, if is_current { theme.card } else { theme.hover });
            }
            let with = if is_current { theme.text } else { theme.faint };
            on.icon(*icon, rect(area.left + 12.0, area.top, 20.0, 36.0), with);
            let label = rect(area.left + 40.0, area.top, area.right - area.left - 44.0, 36.0);
            on.write(Font::Body, &self.tr(&format!("panel.{name}")), label, with);
            if is_current {
                let middle = (area.left + area.right) / 2.0;
                on.fill(rect(middle - 10.0, area.bottom - 3.0, 20.0, 3.0), 1.5, theme.accent);
            }
        }
    }

    // ── New versions ─────────────────────────────────────────────────────────

    /// What there is to say about versions, over whatever the tab has.
    pub fn news(&mut self) {
        match self.sight.card.clone() {
            Card::Nothing => {}
            Card::Offer { version, notes } => {
                let buttons = [("update.now", "update"), ("update.page", "page")];
                self.news_card("update.offer", &version, &notes, &buttons);
            }
            Card::Fresh { version, notes } => {
                let buttons = [("update.seen", "seen"), ("update.page", "page")];
                self.news_card("update.fresh", &version, &notes, &buttons);
            }
            Card::Bringing { version, done } => self.progress(&version, done as f32),
        }
    }

    /// The box of the card, with its title. Says where it goes on.
    fn news_box(&mut self, title: &str, version: &str, height: f32) -> Area {
        let area = self.row(height);
        let (on, theme) = (self.on, self.theme);
        on.fill(area, 6.0, theme.card);
        on.outline(area, 6.0, theme.accent, 2.0);
        let title = self.tr(title).replace("{version}", version);
        let line = rect(area.left + 14.0, area.top + 10.0, area.right - area.left - 28.0, 20.0);
        on.write(Font::Strong, &title, line, theme.text);
        Area { top: line.bottom + 4.0, bottom: area.bottom - 12.0, ..line }
    }

    fn news_card(
        &mut self,
        title: &str,
        version: &str,
        notes: &[String],
        buttons: &[(&str, &'static str); 2],
    ) {
        const LINE_H: f32 = 18.0;
        let height = 34.0 + notes.len() as f32 * LINE_H + 8.0 + BUTTON_H + 12.0;
        let inside = self.news_box(title, version, height);
        for (i, note) in notes.iter().enumerate() {
            let top = inside.top + i as f32 * LINE_H;
            let line = rect(inside.left, top, inside.right - inside.left, LINE_H);
            self.on.write(Font::Small, &format!("· {note}"), line, self.theme.faint);
        }
        let width = (inside.right - inside.left - GAP) / 2.0;
        for (i, (key, order)) in buttons.iter().enumerate() {
            let left = inside.left + i as f32 * (width + GAP);
            let area = rect(left, inside.bottom - BUTTON_H, width, BUTTON_H);
            self.button(area, &self.tr(key), i == 0, Action::Order(order));
        }
    }

    fn progress(&mut self, version: &str, done: f32) {
        let inside = self.news_box("update.bringing", version, 78.0);
        let width = inside.right - inside.left;
        let about = rect(inside.left, inside.top, width, 18.0);
        self.on.write(Font::Small, &self.tr("update.patience"), about, self.theme.faint);
        let bar = rect(inside.left, inside.bottom - 6.0, width, 6.0);
        self.on.fill(bar, 3.0, self.theme.line);
        let full = rect(bar.left, bar.top, (width * done.clamp(0.0, 1.0)).max(6.0), 6.0);
        self.on.fill(full, 3.0, self.theme.accent);
    }

    // ── Tabs ─────────────────────────────────────────────────────────────────

    pub fn play(&mut self, thumbs: &mut Thumbs) {
        let config = self.sight.config;
        let (is_shown, is_quiet) = (config.is_on("shown"), config.is_on("quiet"));
        let surprise = self.row(BUTTON_H);
        self.button(surprise, &self.tr("panel.surprise"), false, Action::Surprise);
        self.switch(&self.tr("panel.show"), "", is_shown, set("shown", !is_shown));
        self.switch(&self.tr("panel.quiet"), "", is_quiet, set("quiet", !is_quiet));
        self.pictures("panel.tricks", TRICKS, thumbs);
        self.pictures("panel.jobs", JOBS, thumbs);
        self.heading("panel.trips");
        let areas = self.grid(TRIPS.len(), 2, BUTTON_H);
        for (area, name) in areas.into_iter().zip(TRIPS) {
            let action = Action::Trick(name.to_string());
            self.button(area, &self.tr(&format!("doing.{name}")), false, action);
        }
    }

    /// Tiles with what it looks like doing each thing.
    fn pictures(&mut self, heading: &str, names: &[&str], thumbs: &mut Thumbs) {
        const TILE_H: f32 = 84.0;
        const PICTURE_H: f32 = 56.0;
        self.heading(heading);
        let (script, unit) = (self.sight.script, self.scale as f64);
        let areas = self.grid(names.len(), 3, TILE_H);
        for (area, name) in areas.into_iter().zip(names) {
            self.tile(area, false, Action::Trick(name.to_string()));
            let width = area.right - area.left - 4.0;
            let (w, h) = ((width * self.scale) as i32, (PICTURE_H * self.scale) as i32);
            let draw = || (script.act(name, None, unit, w, h).unwrap_or_default(), w, h);
            let (drawing, ..) = thumbs.entry(name.to_string()).or_insert_with(draw);
            self.place(drawing.clone(), area.left + 2.0, area.top + 4.0, self.view, 1.0);
            self.caption(&format!("doing.{name}"), area);
        }
    }

    /// With `shows_colors`, there is a grid with many more of them.
    pub fn look(&mut self, thumbs: &mut Thumbs, shows_colors: bool) {
        self.heading("settings.size.label");
        self.named_choice("size", SIZES);
        self.heading("settings.coat.label");
        self.coats();
        if shows_colors {
            self.colors();
        }
        let (hats, glasses) = self.sight.script.names();
        self.wardrobe("hat", &hats, thumbs);
        self.wardrobe("glasses", &glasses, thumbs);
    }

    fn coats(&mut self) {
        let current = self.sight.config.text("coat").to_lowercase();
        let areas = self.grid(COATS.len() + 1, COATS.len() + 1, 38.0);
        for (area, coat) in areas.iter().zip(COATS) {
            self.tile(*area, current == *coat, set("coat", *coat));
            let (x, y) = ((area.left + area.right) / 2.0, (area.top + area.bottom) / 2.0);
            let rgb = u32::from_str_radix(&coat[1..], 16).unwrap_or(0);
            self.on.fill(rect(x - 9.0, y - 9.0, 18.0, 18.0), 9.0, color(rgb));
        }
        if let Some(last) = areas.last() {
            self.tile(*last, !COATS.contains(&current.as_str()), Action::PickColor);
            self.on.icon(Icon::Palette, *last, self.theme.faint);
        }
    }

    fn colors(&mut self) {
        let current = self.sight.config.text("coat").to_lowercase();
        let columns = HUES + 1;
        for (strength, light) in TONES {
            let areas = self.grid(columns, columns, 22.0);
            for (column, area) in areas.into_iter().enumerate() {
                let strength = if column < HUES { *strength } else { 0.0 };
                let rgb = hsl(column as f32 / HUES as f32, strength, *light);
                let name = format!("#{rgb:06x}");
                self.tile(area, current == name, set("coat", name));
                self.on.fill(grown(area, -4.0), 3.0, color(rgb));
            }
        }
    }

    /// `kind` is "hat" or "glasses".
    fn wardrobe(&mut self, kind: &str, names: &[String], thumbs: &mut Thumbs) {
        const TILE_H: f32 = 74.0;
        self.heading(&format!("settings.{kind}.label"));
        let current = self.sight.config.text(kind).to_string();
        let (script, unit) = (self.sight.script, (self.scale * 1.6) as f64);
        let areas = self.grid(names.len() + 1, 4, TILE_H);
        let names = std::iter::once("none").chain(names.iter().map(String::as_str));
        for (area, name) in areas.into_iter().zip(names) {
            self.tile(area, current == name, set(kind, name));
            let draw = || script.portrait(kind, name, unit).unwrap_or_default();
            let (drawing, w, h) = thumbs.entry(format!("{kind}{name}")).or_insert_with(draw);
            let (width, height) = (*w as f32 / self.scale, *h as f32 / self.scale);
            let (x, floor) = ((area.left + area.right - width) / 2.0, area.bottom - 24.0);
            self.place(drawing.clone(), x, floor - height, self.view, 1.0);
            self.caption(&format!("settings.{kind}.{name}"), area);
        }
    }

    pub fn habits(&mut self) {
        self.heading("settings.pace.label");
        self.named_choice("pace", PACES);
        self.y += 4.0;
        let can = |key: &&str| *key != "follow_chat" || Chat::CAN_SEE;
        for key in SWITCHES.iter().copied().filter(can) {
            let title = self.tr(&format!("settings.{key}.label"));
            let about = self.tr(&format!("settings.{key}.description"));
            let is_on = self.sight.config.is_on(key);
            self.switch(&title, &about, is_on, set(key, !is_on));
        }
        self.floor();
        self.heading("panel.sleep");
        let minutes = self.tr("panel.minutes");
        let nap = |it: &i64| (json!(it), minutes.replace("{count}", &it.to_string()));
        self.choice("sleep_after", NAPS.iter().map(nap).collect());
        self.monitors();
        self.y += 8.0;
        let starts_up = self.sight.starts_up;
        self.switch(&self.tr("win.startup"), "", starts_up, Action::Startup(!starts_up));
        self.versions();
    }

    /// Which one this is, and whether there is a newer one.
    fn versions(&mut self) {
        let heading = self.tr("update.heading").replace("{version}", env!("CARGO_PKG_VERSION"));
        self.heading(&heading);
        let is_on = self.sight.config.is_on("check_updates");
        let title = self.tr("settings.check_updates.label");
        let about = self.tr("settings.check_updates.description");
        self.switch(&title, &about, is_on, set("check_updates", !is_on));
        let area = self.row(BUTTON_H);
        self.button(area, &self.tr(self.sight.update_note), false, Action::Order("look"));
    }

    /// Which one it lives on, if there is more than one.
    fn monitors(&mut self) {
        let names = self.sight.monitors;
        if names.len() < 2 {
            return;
        }
        self.heading("settings.monitor.label");
        let number = |name: &String| name.trim_start_matches(r"\\.\DISPLAY").to_string();
        let automatic = std::iter::once((json!(""), self.tr("win.auto")));
        let options = automatic.chain(names.iter().map(|name| (json!(name), number(name))));
        self.choice("monitor", options.collect());
    }

    /// How high it stands, with a button to go down and another to go up.
    fn floor(&mut self) {
        let height = self.sight.config.number("floor_offset");
        let area = self.row(ROW_H);
        self.card(area, false);
        let title = rect(area.left + 12.0, area.top, 200.0, ROW_H);
        let text = self.tr("settings.floor_offset.label");
        self.on.write(Font::Body, &text, title, self.theme.text);
        for (x, sign, by) in [(area.right - 124.0, "−", -2), (area.right - 42.0, "+", 2)] {
            let action = set("floor_offset", (height + by).clamp(-200, 600));
            self.button(rect(x, area.top + 10.0, 32.0, 32.0), sign, false, action);
        }
        let number = rect(area.right - 90.0, area.top, 46.0, ROW_H);
        self.on.write_centred(Font::Body, &height.to_string(), number, self.theme.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_colours_out_of_their_hue() {
        assert_eq!(hsl(0.0, 1.0, 0.5), 0xFF0000);
        assert_eq!(hsl(1.0 / 3.0, 1.0, 0.5), 0x00FF00);
        assert_eq!(hsl(2.0 / 3.0, 1.0, 0.5), 0x0000FF);
        assert_eq!(hsl(0.4, 0.0, 0.5), 0x808080);
    }

    #[test]
    fn any_seed_gives_a_trick() {
        let count = acts().chain(trips()).count();
        assert_eq!(any_trick(0), "wave");
        assert_eq!(any_trick(count - 1), "plane");
        assert_eq!(any_trick(count), "wave");
    }

    #[test]
    fn everything_has_a_name_in_both_languages() {
        for text in [include_str!("../text/es.json"), include_str!("../text/en.json")] {
            let texts: Value = serde_json::from_str(text).expect("it is fine JSON");
            let doing = acts().chain(trips()).map(|name| format!("doing.{name}"));
            let about = |key: &&str| {
                [format!("settings.{key}.label"), format!("settings.{key}.description")]
            };
            let named = |key: &str, names: &[&str]| -> Vec<String> {
                names.iter().map(|name| format!("settings.{key}.{name}")).collect()
            };
            let tabs = TABS.iter().map(|(name, _)| format!("panel.{name}"));
            let keys = doing.chain(SWITCHES.iter().flat_map(about)).chain(tabs);
            for key in keys.chain(named("size", SIZES)).chain(named("pace", PACES)) {
                assert!(texts[&key].is_string(), "{key}");
            }
        }
    }
}
