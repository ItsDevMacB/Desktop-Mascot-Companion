//! What it says, in the language of the system: Spanish or, for any other, English.

use crate::platform;
use serde_json::{Map, Value};

pub struct Texts(Map<String, Value>);

impl Texts {
    pub fn load() -> Self {
        let chosen = std::env::var("DESK_BUDDY_LANG");
        let language = chosen.as_deref().unwrap_or_else(|_| platform::language());
        Self::parse(if language == "es" {
            include_str!("../text/es.json")
        } else {
            include_str!("../text/en.json")
        })
    }

    fn parse(text: &str) -> Self {
        Self(serde_json::from_str(text).unwrap_or_default())
    }

    /// The text for a key, or the key itself, so that a missing one is easy to spot.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.0.get(key).and_then(Value::as_str).unwrap_or(key)
    }
}
