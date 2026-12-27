//! What there is to know of a version: its number, what is new in it and the file to bring. It comes in
//! latest.json, which goes with every release, and nothing in it is taken for good without a look.

use crate::Fallible;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt;

/// Where the releases are.
pub const HOME: &str = "https://github.com/ItsDevMacB/Desktop-Mascot-Companion/releases";
/// The most that latest.json and the file of a version may take, in bytes.
pub const LONGEST_NEWS: usize = 64 * 1024;
const LARGEST_FILE: u64 = 128 * 1024 * 1024;
/// How many lines are told of what is new, and how long each one may be, in characters.
const LINES: usize = 4;
const LINE: usize = 120;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(u32, u32, u32);

impl Version {
    /// This one.
    pub fn own() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self(0, 0, 0))
    }

    /// Three numbers and nothing else.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let is_number = !part.is_empty() && part.bytes().all(|it| it.is_ascii_digit());
            is_number.then(|| part.parse().ok()).flatten()
        });
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The file that a system needs.
#[derive(Clone, PartialEq, Debug)]
pub struct Parcel {
    pub name: String,
    pub size: u64,
    /// Its SHA-256.
    digest: [u8; 32],
}

impl Parcel {
    fn read(value: &Value) -> Option<Self> {
        let name = value["name"].as_str().filter(|name| is_plain(name))?;
        let size = value["size"].as_u64().filter(|size| (1..=LARGEST_FILE).contains(size))?;
        Some(Self { name: name.into(), size, digest: digest_in(value["sha256"].as_str()?)? })
    }

    /// Checks it as it comes.
    pub fn scale(&self) -> Scale<'_> {
        Scale { parcel: self, seen: 0, digest: Sha256::new() }
    }
}

/// The name of a file and not a way to somewhere else.
fn is_plain(name: &str) -> bool {
    let is_known = |it: u8| it.is_ascii_alphanumeric() || b"._-".contains(&it);
    (1..=100).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(is_known)
}

fn digest_in(text: &str) -> Option<[u8; 32]> {
    let mut digest = [0; 32];
    if text.len() != 64 || !text.bytes().all(|it| it.is_ascii_hexdigit()) {
        return None;
    }
    for (i, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(digest)
}

/// Weighs what comes of a file: it has to be all of it, no more, and exactly the one that was announced.
pub struct Scale<'a> {
    parcel: &'a Parcel,
    seen: u64,
    digest: Sha256,
}

impl Scale<'_> {
    /// Takes the next piece. Says how much there is of it, from 0 to 1.
    pub fn add(&mut self, piece: &[u8]) -> Fallible<f64> {
        self.seen += piece.len() as u64;
        if self.seen > self.parcel.size {
            return Err("it is longer than it should be".into());
        }
        self.digest.update(piece);
        Ok(self.seen as f64 / self.parcel.size as f64)
    }

    pub fn close(self) -> Fallible {
        if self.seen < self.parcel.size {
            return Err(format!("it stopped at {} of {} bytes", self.seen, self.parcel.size).into());
        }
        if self.digest.finalize().as_slice() != self.parcel.digest {
            return Err("it is not the file that was announced".into());
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    pub version: Version,
    /// By language.
    notes: Value,
    /// Nothing if there is none for this system, or if it is not up to this program to bring it.
    pub parcel: Option<Parcel>,
}

impl Release {
    /// `kind` is what the file of this system is called in it.
    pub fn read(text: &[u8], kind: Option<&str>) -> Fallible<Self> {
        let news: Value = serde_json::from_slice(text)?;
        let version = news["version"].as_str().and_then(Version::parse);
        let version = version.ok_or("it does not say which version it is")?;
        let parcel = kind.and_then(|kind| Parcel::read(&news["files"][kind]));
        Ok(Self { version, notes: news["notes"].clone(), parcel })
    }

    pub fn is_news(&self) -> bool {
        self.version > Version::own()
    }

    /// What is new in it, in a few lines, or nothing.
    pub fn notes(&self, language: &str) -> Vec<String> {
        let own = self.notes[language].as_array().or(self.notes["en"].as_array());
        let lines = own.into_iter().flatten().filter_map(Value::as_str);
        let clean = |line: &str| -> String {
            line.chars().filter(|it| !it.is_control()).take(LINE).collect::<String>().trim().into()
        };
        lines.map(clean).filter(|line| !line.is_empty()).take(LINES).collect()
    }

    /// Where its page is, for whoever has to bring it by hand.
    pub fn page(&self) -> String {
        format!("{HOME}/tag/v{}", self.version)
    }

    /// Where its file is, from where the releases are.
    pub fn address(&self, home: &str) -> Option<String> {
        let parcel = self.parcel.as_ref()?;
        Some(format!("{home}/download/v{}/{}", self.version, parcel.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The SHA-256 of "abc".
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn news(version: &str, name: &str, size: u64, sha256: &str) -> Vec<u8> {
        let file = serde_json::json!({ "name": name, "size": size, "sha256": sha256 });
        serde_json::json!({
            "version": version,
            "notes": { "en": ["One\u{7} thing", "", "Another"], "es": ["Una cosa"] },
            "files": { "here": file },
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn versions_are_three_numbers_that_go_in_order() {
        let version = |text| Version::parse(text).unwrap();
        assert!(version("1.10.0") > version("1.9.9") && version("2.0.0") > version("1.99.99"));
        assert_eq!(version("1.2.3").to_string(), "1.2.3");
        for odd in
            ["1.2", "1.2.3.4", "v1.2.3", "1.2.x", "1..3", "", "1.2.-3", "1.2.99999999999", "+1.2.3"]
        {
            assert_eq!(Version::parse(odd), None, "{odd}");
        }
        assert!(Version::own() > version("1.0.0"));
    }

    #[test]
    fn reads_what_is_new_in_your_language_or_in_english() {
        let release = Release::read(&news("9.0.0", "a.exe", 3, ABC), Some("here")).unwrap();
        assert!(release.is_news());
        assert_eq!(release.notes("es"), ["Una cosa"]);
        assert_eq!(release.notes("fr"), ["One thing", "Another"]);
        let address = release.address("https://x").unwrap();
        assert_eq!(address, "https://x/download/v9.0.0/a.exe");
        assert!(!Release::read(&news("0.9.0", "a", 3, ABC), None).unwrap().is_news());
    }

    #[test]
    fn a_file_that_looks_odd_is_no_file() {
        let parcel = |name: &str, size, sha: &str| {
            Release::read(&news("9.0.0", name, size, sha), Some("here")).unwrap().parcel
        };
        assert!(parcel("desk-buddy_1.0.exe", 3, ABC).is_some());
        for name in ["../a", "a/b", "a\\b", "", ".a", "a b", "a?b", "a%2fb"] {
            assert_eq!(parcel(name, 3, ABC), None, "{name}");
        }
        assert_eq!(parcel("a", 0, ABC), None, "empty");
        assert_eq!(parcel("a", LARGEST_FILE + 1, ABC), None, "too large");
        assert_eq!(parcel("a", 3, &ABC[1..]), None, "half a digest");
        assert_eq!(parcel("a", 3, &ABC.replace('b', "x")), None, "not a digest");
        let elsewhere = Release::read(&news("9.0.0", "a", 3, ABC), Some("there")).unwrap();
        assert_eq!(elsewhere.parcel, None, "for another system");
        assert!(elsewhere.address("https://x").is_none());
    }

    #[test]
    fn whatever_is_not_news_is_an_error() {
        for odd in ["", "[]", "{}", r#"{"version":7}"#, r#"{"version":"new"}"#, "<html>"] {
            assert!(Release::read(odd.as_bytes(), Some("here")).is_err(), "{odd}");
        }
    }

    #[test]
    fn a_file_is_good_only_if_it_is_the_one_that_was_announced() {
        let release = |size| Release::read(&news("9.0.0", "a", size, ABC), Some("here")).unwrap();
        let weigh = |size, pieces: &[&[u8]]| -> Fallible {
            let parcel = release(size).parcel.unwrap();
            let mut scale = parcel.scale();
            for piece in pieces {
                scale.add(piece)?;
            }
            scale.close()
        };
        assert!(weigh(3, &[b"abc"]).is_ok() && weigh(3, &[b"a", b"", b"bc"]).is_ok());
        assert!(weigh(3, &[b"abd"]).is_err(), "another one");
        assert!(weigh(3, &[b"ab"]).is_err(), "cut short");
        assert!(weigh(3, &[b"abc", b"d"]).is_err(), "with something else after it");
    }
}
