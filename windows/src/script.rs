//! Runs the scripts of the plugin, which are inside the program: how the pet thinks, moves and looks
//! is the same code here and in Noctalia.

use crate::config::{Config, Place};
use crate::screen::Output;
use mlua::serde::SerializeOptions;
use mlua::{Buffer, Function, Lua, LuaSerdeExt, MultiValue, Result, Table, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

macro_rules! library {
    ($($name:literal),*) => { &[$(($name, include_str!(concat!("../../desk-buddy/lib/", $name, ".luau")))),*] };
}

const LIBRARY: &[(&str, &str)] = library!(
    "acts", "art", "body", "brain", "floor", "hand", "jobs", "moods", "moves", "pen", "senses", "settings", "stunts",
    "tag", "trips", "wardrobe", "ways"
);
const PRELUDE: &str = include_str!("prelude.luau");
const PET: &str = include_str!("../../desk-buddy/pet.luau");

/// A drawing: 12 bytes per rectangle, as packed in prelude.luau.
pub type Drawing = Vec<u8>;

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
}

impl Script {
    pub fn new(epoch: Instant) -> Result<Self> {
        let lua = Lua::new();
        let place = Rc::new(RefCell::new(None));
        let native = lua.create_table()?;
        native.set("nowMs", lua.create_function(move |_, ()| Ok(epoch.elapsed().as_secs_f64() * 1000.0 + 1e6))?)?;
        native.set("log", lua.create_function(|_, text: String| {
            crate::log(&text);
            Ok(())
        })?)?;
        native.set("load", lua.create_function(|lua, name: String| {
            let found = LIBRARY.iter().find(|(known, _)| *known == name);
            let (_, source) = found.ok_or_else(|| mlua::Error::runtime(format!("no module {name}")))?;
            lua.load(*source).set_name(format!("={name}")).into_function()
        })?)?;
        let kept = place.clone();
        native.set("remember", lua.create_function(move |_, (x, y): (f64, Option<f64>)| {
            *kept.borrow_mut() = Some(Place { x, y });
            Ok(())
        })?)?;
        let program = lua.load(PRELUDE).set_name("=prelude").call(native)?;
        Ok(Self { lua, program, place })
    }

    fn call(&self, name: &str, args: impl mlua::IntoLuaMulti) -> Result<MultiValue> {
        self.program.get::<Function>(name)?.call(args)
    }

    /// Nothing in JSON is nothing in Luau, and not a thing of its own.
    fn value(&self, value: &serde_json::Value) -> Result<Value> {
        self.lua.to_value_with(value, SerializeOptions::new().serialize_unit_to_null(false).serialize_none_to_null(false))
    }

    pub fn configure(&self, config: &Config, output: &Output) -> Result<()> {
        let table = self.lua.create_table()?;
        table.set("name", output.name.as_str())?;
        table.set("width", output.width)?;
        table.set("height", output.height)?;
        table.set("scaleFactor", output.scale)?;
        table.set("taskbar", output.taskbar)?;
        let place = match config.place() {
            Some(place) => {
                let spot = self.lua.create_table()?;
                spot.set("x", place.x)?;
                spot.set("y", place.y)?;
                Value::Table(spot)
            }
            None => Value::Nil,
        };
        self.call("configure", (self.value(config.values())?, table, place)).map(drop)
    }

    /// Brings the pet to life. Whatever it should know has to be set before.
    pub fn start_pet(&self) -> Result<()> {
        self.lua.load(PET).set_name("=pet").exec()
    }

    pub fn reconfigured(&self) -> Result<()> {
        self.call("reconfigured", ()).map(drop)
    }

    pub fn moved(&self) -> Result<()> {
        self.call("moved", ()).map(drop)
    }

    pub fn set(&self, key: &str, value: &serde_json::Value) -> Result<()> {
        self.call("set", (key, self.value(value)?)).map(drop)
    }

    pub fn hand(&self, phase: &str, x: f64, y: f64) -> Result<()> {
        self.call(phase, (x, y)).map(drop)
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

    pub fn act(&self, name: &str, frame: Option<u32>, unit: f64, width: i32, height: i32) -> Option<Drawing> {
        let drawn: Result<Option<Buffer>> =
            self.program.get::<Function>("act").and_then(|act| act.call((name, frame, unit, width, height)));
        drawn.ok().flatten().map(|bytes| bytes.to_vec())
    }

    pub fn portrait(&self, kind: &str, name: &str, unit: f64) -> Option<(Drawing, i32, i32)> {
        let drawn: Result<(Buffer, f64, f64)> =
            self.program.get::<Function>("portrait").and_then(|portrait| portrait.call((kind, name, unit)));
        drawn.ok().map(|(bytes, w, h)| (bytes.to_vec(), w.round() as i32, h.round() as i32))
    }

    pub fn names(&self) -> (Vec<String>, Vec<String>) {
        self.program.get::<Function>("names").and_then(|names| names.call(())).unwrap_or_default()
    }

    pub fn knows(&self, name: &str) -> bool {
        self.program.get::<Function>("isKnown").and_then(|known| known.call(name)).unwrap_or(false)
    }
}
