//! What it says, in the language of Windows: Spanish or, for any other, English.

use serde_json::{Map, Value};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

pub struct Texts(Map<String, Value>);

impl Texts {
    pub fn load() -> Self {
        const SPANISH: u16 = 0x0A;
        // The lower bits are the language and the rest, the country.
        let is_spanish = match std::env::var("DESK_BUDDY_LANG") {
            Ok(language) => language == "es",
            // SAFETY: it only gives a number.
            Err(_) => (unsafe { GetUserDefaultUILanguage() } & 0x3FF) == SPANISH,
        };
        Self::parse(if is_spanish {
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
