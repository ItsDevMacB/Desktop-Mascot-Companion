//! The settings, in %APPDATA%\DeskBuddy\settings.json. Same names and values as in the plugin.

use serde_json::{json, Map, Value};
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub x: f64,
    pub y: Option<f64>,
}

pub struct Config {
    values: Value,
    path: PathBuf,
}

fn defaults() -> Map<String, Value> {
    let Value::Object(map) = json!({
        "size": "medium", "coat": "#d97757", "hat": "none", "glasses": "none", "pace": "medium",
        "walls": false, "follow_claude": true, "captions": true, "watch_typing": true, "roams": true,
        "falls": true, "sleep_after": 5, "above_fullscreen": false, "monitor": "", "floor_offset": 0,
        "shown": true, "quiet": false, "place": null, "is_settled": false,
    }) else {
        unreachable!()
    };
    map
}

/// The settings with whatever the text brings that makes sense: known names, with the right type.
fn read(text: &str) -> Map<String, Value> {
    let mut values = defaults();
    if let Ok(Value::Object(saved)) = serde_json::from_str(text) {
        for (key, value) in saved {
            let fits = values.get(&key).is_some_and(|known| {
                (known.is_null() && value.is_object()) || std::mem::discriminant(known) == std::mem::discriminant(&value)
            });
            if fits {
                values.insert(key, value);
            }
        }
    }
    values
}

impl Config {
    pub fn load() -> Self {
        let home = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
        let path = home.join("DeskBuddy").join("settings.json");
        let values = Value::Object(read(&fs::read_to_string(&path).unwrap_or_default()));
        Self { values, path }
    }

    pub fn folder(&self) -> PathBuf {
        self.path.parent().map(PathBuf::from).unwrap_or_default()
    }

    pub fn values(&self) -> &Value {
        &self.values
    }

    pub fn text(&self, key: &str) -> &str {
        self.values[key].as_str().unwrap_or("")
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.values[key].as_bool().unwrap_or(false)
    }

    pub fn number(&self, key: &str) -> i64 {
        self.values[key].as_f64().unwrap_or(0.0) as i64
    }

    pub fn place(&self) -> Option<Place> {
        let place = &self.values["place"];
        place["x"].as_f64().map(|x| Place { x, y: place["y"].as_f64() })
    }

    /// Changes something and saves it. Says whether it was any different.
    pub fn set(&mut self, key: &str, value: Value) -> bool {
        if self.values[key] == value {
            return false;
        }
        self.values[key] = value;
        if let Err(error) = self.save() {
            crate::log(&format!("settings not saved: {error}"));
        }
        true
    }

    // Written aside first: a power cut leaves either the old ones or the new ones.
    fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(self.folder())?;
        let aside = self.path.with_extension("tmp");
        fs::write(&aside, serde_json::to_string_pretty(&self.values)?)?;
        fs::rename(aside, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_fits_and_ignores_the_rest() {
        let values = read(r#"{"size":"huge","pace":7,"nonsense":1,"place":{"x":5}}"#);
        assert_eq!(values["size"], "huge");
        assert_eq!(values["pace"], "medium");
        assert!(!values.contains_key("nonsense"));
        assert_eq!(values["place"]["x"], 5);
    }

    #[test]
    fn a_broken_file_gives_the_defaults() {
        assert_eq!(read("{oh no"), defaults());
    }
}
