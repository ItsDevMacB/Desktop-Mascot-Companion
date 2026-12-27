//! Runs the scripts of the plugin, which are inside the program: how the pet thinks, moves and looks
//! is the same code here and in Noctalia.

use crate::config::{Config, Place};
use crate::drawing::Drawing;
use crate::geometry::Output;
use crate::playing::Playing;
use mlua::serde::SerializeOptions;
use mlua::{Buffer, Function, Lua, LuaSerdeExt, MultiValue, Result, Table, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

macro_rules! library {
    ($($name:literal),*) => { &[$(($name, include_str!(concat!("../../desk-buddy/lib/", $name, ".luau")))),*] };
}

const LIBRARY: &[(&str, &str)] = library!(
    "acts", "art", "body", "brain", "floor", "gifts", "hand", "jobs", "media", "moods", "moves",
    "pen", "senses", "settings", "stunts", "tag", "trips", "wardrobe", "ways"
);
const PRELUDE: &str = include_str!("prelude.luau");
const PET: &str = include_str!("../../desk-buddy/pet.luau");

/// Without a picture the menu is still good for something, but it has to be known.
fn or_log<T>(what: &str, told: Result<T>) -> Option<T> {
    told.inspect_err(|error| crate::log(&format!("{what}: {error}"))).ok()
}

pub struct Step {
    pub interval: f64,
    pub is_fast: bool,
    pub is_shown: bool,
    pub pet: (f64, f64),
    pub grip: (f64, f64),
    pub drawing: Option<Drawing>,
    pub doing: String,
}

pub struct Script {
    lua: Lua,
    program: Table,
    place: Rc<RefCell<Option<Place>>>,
    wants_menu: Rc<Cell<bool>>,
}

impl Script {
    /// `now` is its clock, in milliseconds.
    pub fn new(now: impl Fn() -> f64 + 'static) -> Result<Self> {
        let lua = Lua::new();
        let place = Rc::new(RefCell::new(None));
        let native = lua.create_table()?;
        // Far from zero: to the scripts, that is a long time ago.
        native.set("nowMs", lua.create_function(move |_, ()| Ok(now() + 1e6))?)?;
        native.set(
            "log",
            lua.create_function(|_, text: String| {
                crate::log(&text);
                Ok(())
            })?,
        )?;
        native.set(
            "load",
            lua.create_function(|lua, name: String| {
                let found = LIBRARY.iter().find(|(known, _)| *known == name);
                let (_, source) =
                    found.ok_or_else(|| mlua::Error::runtime(format!("no module {name}")))?;
                lua.load(*source).set_name(format!("={name}")).into_function()
            })?,
        )?;
        let kept = place.clone();
        native.set(
            "remember",
            lua.create_function(move |_, (x, y): (f64, Option<f64>)| {
                *kept.borrow_mut() = Some(Place { x, y });
                Ok(())
            })?,
        )?;
        let wants_menu = Rc::new(Cell::new(false));
        let asked = wants_menu.clone();
        native.set(
            "openMenu",
            lua.create_function(move |_, ()| {
                asked.set(true);
                Ok(())
            })?,
        )?;
        let program = lua.load(PRELUDE).set_name("=prelude").call(native)?;
        Ok(Self { lua, program, place, wants_menu })
    }

    fn call(&self, name: &str, args: impl mlua::IntoLuaMulti) -> Result<MultiValue> {
        self.program.get::<Function>(name)?.call(args)
    }

    /// Nothing in JSON is nothing in Luau, and not a thing of its own.
    fn value(&self, value: &serde_json::Value) -> Result<Value> {
        self.lua.to_value_with(
            value,
            SerializeOptions::new().serialize_unit_to_null(false).serialize_none_to_null(false),
        )
    }

    fn output(&self, output: &Output) -> Result<Table> {
        let table = self.lua.create_table()?;
        table.set("name", output.name.as_str())?;
        table.set("width", output.width)?;
        table.set("height", output.height)?;
        table.set("scaleFactor", output.scale)?;
        table.set("taskbar", output.taskbar)?;
        Ok(table)
    }

    pub fn configure(&self, config: &Config, output: &Output) -> Result<()> {
        let place = match config.place() {
            Some(place) => {
                let spot = self.lua.create_table()?;
                spot.set("x", place.x)?;
                spot.set("y", place.y)?;
                Value::Table(spot)
            }
            None => Value::Nil,
        };
        self.call("configure", (self.value(config.values())?, self.output(output)?, place))
            .map(drop)
    }

    /// Brings the pet to life. Whatever it should know has to be set before.
    pub fn start_pet(&self) -> Result<()> {
        self.lua.load(PET).set_name("=pet").exec()
    }

    /// Other settings for the pet, which is out.
    pub fn reconfigure(&self, config: &Config, output: &Output) -> Result<()> {
        self.configure(config, output)?;
        self.call("reconfigured", ()).map(drop)
    }

    /// Another screen for the pet, which is out, or something of the same one that is not as it was.
    pub fn move_to(&self, config: &Config, output: &Output) -> Result<()> {
        self.configure(config, output)?;
        // Before anything else: only the first one to look around notices that it is not the same, and this
        // is the one that plans again what it was up to.
        self.call("moved", ())?;
        self.call("reconfigured", ()).map(drop)
    }

    /// Takes the pet, as it is, from one monitor to another. There it falls from the same spot.
    pub fn carry(&self, from: &Output, to: &Output) -> Result<()> {
        let far = |here: i32, there: i32| (there - here) as f64 / from.scale;
        let (left, top) =
            (far(from.bounds.left, to.bounds.left), far(from.bounds.top, to.bounds.top));
        self.call("carry", (self.output(to)?, left, top, from.scale / to.scale))?;
        self.start_pet()
    }

    /// Whether that is music or a video.
    pub fn kind_of(&self, it: &Playing) -> Result<String> {
        let table = self.lua.create_table()?;
        table.set("app", it.app.as_str())?;
        table.set("title", it.title.as_str())?;
        table.set("artist", it.artist.as_str())?;
        table.set("album", it.album.as_str())?;
        table.set("url", it.url.as_str())?;
        table.set("kind", it.kind)?;
        self.program.get::<Function>("kindOf")?.call(table)
    }

    pub fn set(&self, key: &str, value: &serde_json::Value) -> Result<()> {
        self.call("set", (key, self.value(value)?)).map(drop)
    }

    /// What the pointer does over it, with `phase` "down", "move" or "up". Says whether it has felt it.
    pub fn hand(&self, phase: &str, x: f64, y: f64) -> Result<bool> {
        self.program.get::<Function>(phase)?.call((x, y))
    }

    pub fn step(&self, is_frame: bool) -> Result<Step> {
        type Told = (f64, bool, bool, f64, f64, f64, f64, Option<Buffer>, Option<String>);
        let (interval, is_fast, is_shown, px, py, gx, gy, drawing, doing): Told =
            self.program.get::<Function>("step")?.call(is_frame)?;
        Ok(Step {
            interval,
            is_fast,
            is_shown,
            pet: (px, py),
            grip: (gx, gy),
            drawing: drawing.map(|bytes| bytes.to_vec()),
            doing: doing.unwrap_or_default(),
        })
    }

    /// Where it was left, if it has settled somewhere since the last time this was asked.
    pub fn new_place(&self) -> Option<Place> {
        self.place.borrow_mut().take()
    }

    /// Whether you have touched the present that it was holding: what is in it is in the menu.
    pub fn wants_menu(&self) -> bool {
        self.wants_menu.take()
    }

    pub fn act(
        &self,
        name: &str,
        frame: Option<u32>,
        unit: f64,
        width: i32,
        height: i32,
    ) -> Option<Drawing> {
        let drawn: Result<Option<Buffer>> = self
            .program
            .get::<Function>("act")
            .and_then(|act| act.call((name, frame, unit, width, height)));
        or_log(name, drawn).flatten().map(|bytes| bytes.to_vec())
    }

    pub fn portrait(&self, kind: &str, name: &str, unit: f64) -> Option<(Drawing, i32, i32)> {
        let drawn: Result<(Buffer, f64, f64)> = self
            .program
            .get::<Function>("portrait")
            .and_then(|portrait| portrait.call((kind, name, unit)));
        let (bytes, w, h) = or_log(name, drawn)?;
        Some((bytes.to_vec(), w.round() as i32, h.round() as i32))
    }

    pub fn names(&self) -> (Vec<String>, Vec<String>) {
        let names = self.program.get::<Function>("names").and_then(|names| names.call(()));
        or_log("wardrobe", names).unwrap_or_default()
    }

    pub fn knows(&self, name: &str) -> bool {
        let known = self.program.get::<Function>("isKnown").and_then(|known| known.call(name));
        or_log(name, known).unwrap_or_default()
    }
}
