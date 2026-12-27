//! The settings, in settings.json. Same names and values as in the plugin.

use crate::platform;
use serde_json::{json, Map, Value};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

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
        // The monitor it was taken to by hand, which counts when you have not chosen any.
        "home": "",
        "follow_chat": true, "check_updates": true,
        // The one that ran the last time, and what is new in this one until you have seen it.
        "version": "", "news": "",
        // The new version that you have been told about, and when.
        "told_version": "", "told_at": 0,
        // How many times it has said that it is still there when you hide it.
        "hints": 0,
    }) else {
        unreachable!()
    };
    map
}

/// The settings with whatever the text brings that makes sense: known names, with the right type.
fn read(text: &str) -> serde_json::Result<Map<String, Value>> {
    let mut values = defaults();
    // Some programs leave a mark at the beginning that is not part of it.
    let saved: Map<String, Value> = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    for (key, value) in saved {
        let fits = values.get(&key).is_some_and(|known| {
            (known.is_null() && value.is_object())
                || std::mem::discriminant(known) == std::mem::discriminant(&value)
        });
        if fits {
            values.insert(key, value);
        }
    }
    Ok(values)
}

/// What the file says. If somebody has it, an antivirus for instance, it will not be for long.
fn text_in(path: &Path) -> io::Result<String> {
    const TRIES: u32 = 10;
    for _ in 0..TRIES {
        match fs::read_to_string(path) {
            Err(error)
                if ![ErrorKind::NotFound, ErrorKind::InvalidData].contains(&error.kind()) =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            known => return known,
        }
    }
    fs::read_to_string(path)
}

/// The settings of a file. Without one, it is the first time. One that makes no sense is something else:
/// it is kept aside, in case you want to fix it, and only the looks start over.
fn open(path: &Path) -> Map<String, Value> {
    let told = match text_in(path) {
        Ok(text) => read(&text).map_err(io::Error::from),
        Err(error) if error.kind() == ErrorKind::NotFound => return defaults(),
        Err(error) => Err(error),
    };
    told.unwrap_or_else(|error| {
        crate::log(&format!("the settings make no sense and start over: {error}"));
        let _ = fs::rename(path, path.with_extension("bad.json"));
        let mut values = defaults();
        values.insert("is_settled".into(), json!(true));
        values
    })
}

impl Config {
    pub fn load() -> Self {
        let path = platform::settings_folder().unwrap_or_default().join("settings.json");
        let values = Value::Object(open(&path));
        Self { values, path }
    }

    /// The ones it comes with, except for these. They are not kept anywhere.
    pub fn with(changes: Value) -> Self {
        let mut config = Self { values: Value::Object(defaults()), path: PathBuf::new() };
        config.change(changes);
        config
    }

    /// Several at once, without saving them.
    pub fn change(&mut self, changes: Value) {
        for (key, value) in changes.as_object().into_iter().flatten() {
            self.values[key] = value.clone();
        }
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

    /// A change as it is written in the command line, "size=large", if there is such a setting and it fits.
    pub fn change_in(&self, word: &str) -> Option<(String, Value)> {
        let (key, text) = word.split_once('=')?;
        let value = match self.values.get(key)? {
            Value::Bool(_) => match text {
                "on" | "true" => json!(true),
                "off" | "false" => json!(false),
                _ => return None,
            },
            Value::Number(_) => json!(text.parse::<i64>().ok()?),
            Value::String(_) => json!(text),
            _ => return None,
        };
        Some((key.into(), value))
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
    fn save(&self) -> io::Result<()> {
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
        let values = read(r#"{"size":"huge","pace":7,"nonsense":1,"place":{"x":5}}"#).unwrap();
        assert_eq!(values["size"], "huge");
        assert_eq!(values["pace"], "medium");
        assert!(!values.contains_key("nonsense"));
        assert_eq!(values["place"]["x"], 5);
    }

    #[test]
    fn reads_a_change_from_the_command_line() {
        let config = Config::with(json!({}));
        let change = |word| config.change_in(word).map(|(_, value)| value);
        assert_eq!(change("coat=#5b9bd5"), Some(json!("#5b9bd5")));
        assert_eq!(change("walls=on"), Some(json!(true)));
        assert_eq!(change("sleep_after=15"), Some(json!(15)));
        for odd in ["walls=perhaps", "sleep_after=soon", "nonsense=1", "place=3", "coat"] {
            assert_eq!(change(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_mark_at_the_beginning_does_not_matter() {
        assert_eq!(read("\u{feff}{\"size\":\"huge\"}").unwrap()["size"], "huge");
    }

    /// A folder of its own, which goes away with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("desk-buddy-{}-{name}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn without_a_file_it_is_the_first_time() {
        let folder = Folder::new("first");
        assert_eq!(open(&folder.0.join("settings.json")), defaults());
    }

    #[test]
    fn a_broken_file_is_kept_aside_and_is_not_the_first_time() {
        let folder = Folder::new("broken");
        let path = folder.0.join("settings.json");
        fs::write(&path, r#"{"size":"huge",}"#).unwrap();
        let values = open(&path);
        assert_eq!((&values["size"], &values["is_settled"]), (&json!("medium"), &json!(true)));
        assert!(!path.exists() && folder.0.join("settings.bad.json").exists());
    }
}
