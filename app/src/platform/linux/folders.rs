//! Where things are kept, the time it is and the language that you speak.

use std::ffi::OsString;
use std::fs::DirBuilder;
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// What its folders are called inside of those of everybody.
const OWN: &str = "desk-buddy";
/// The languages that it speaks. The first one is for whoever speaks none of them.
const LANGUAGES: [&str; 2] = ["en", "es"];

/// The variables of the environment, as something that can be asked.
type Environment<'a> = &'a dyn Fn(&str) -> Option<OsString>;

fn real(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

/// A variable that says where something is. The standard says to take no notice of relative ways.
fn absolute(env: Environment, name: &str) -> Option<PathBuf> {
    env(name).map(PathBuf::from).filter(|it| it.is_absolute())
}

/// One of the folders of the standard: the one that the variable says, or else the usual one in your home.
fn base(env: Environment, variable: &str, usual: &str) -> Option<PathBuf> {
    absolute(env, variable).or_else(|| absolute(env, "HOME").map(|home| home.join(usual)))
}

pub(super) fn home() -> Option<PathBuf> {
    absolute(&real, "HOME")
}

/// ~/.config, where the desktop looks for what it starts.
pub(super) fn config_home() -> Option<PathBuf> {
    base(&real, "XDG_CONFIG_HOME", ".config")
}

/// ~/.config/desk-buddy
pub fn settings_folder() -> Option<PathBuf> {
    config_home().map(|it| it.join(OWN))
}

/// ~/.local/state/desk-buddy
pub fn log_folder() -> Option<PathBuf> {
    base(&real, "XDG_STATE_HOME", ".local/state").map(|it| it.join(OWN))
}

/// ~/.cache/desk-buddy
pub(super) fn cache_folder() -> Option<PathBuf> {
    base(&real, "XDG_CACHE_HOME", ".cache").map(|it| it.join(OWN))
}

/// Where what only lasts as long as the session goes, and nobody else may look: the folder that the session
/// gives, or else one of our own in /tmp. Not in TMPDIR: every start has to find the same one.
pub(super) fn runtime_folder() -> Option<PathBuf> {
    absolute(&real, "XDG_RUNTIME_DIR").or_else(|| private_folder(Path::new("/tmp")))
}

/// A folder that only you can enter. Anybody can make one with that name before, so it is looked at.
fn private_folder(parent: &Path) -> Option<PathBuf> {
    let own = rustix::process::getuid().as_raw();
    let folder = parent.join(format!("{OWN}-{own}"));
    let made = DirBuilder::new().mode(0o700).create(&folder);
    let is_there = made.map_or_else(|error| error.kind() == ErrorKind::AlreadyExists, |()| true);
    // Not following links: a link to a folder of yours is not a folder that was made for this.
    let is_private = is_there
        && std::fs::symlink_metadata(&folder)
            .is_ok_and(|it| it.is_dir() && it.uid() == own && it.mode() & 0o077 == 0);
    if !is_private {
        crate::log(&format!("{} is not a folder of its own", folder.display()));
    }
    is_private.then_some(folder)
}

/// The time of that many seconds since 1970, where you are.
fn local(seconds: libc::time_t) -> Option<libc::tm> {
    // SAFETY: it is made of numbers and of a pointer that may be null, so zeros are fine.
    let mut date: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both are variables of ours.
    let done = unsafe { libc::localtime_r(&seconds, &mut date) };
    (!done.is_null()).then_some(date)
}

fn stamp(date: &libc::tm) -> String {
    let day = format!("{}-{:02}-{:02}", date.tm_year + 1900, date.tm_mon + 1, date.tm_mday);
    format!("{day} {:02}:{:02}:{:02}", date.tm_hour, date.tm_min, date.tm_sec)
}

/// The date and the time, for the log.
pub fn now() -> String {
    // SAFETY: without anywhere to write it to, it only gives a number.
    let seconds = unsafe { libc::time(std::ptr::null_mut()) };
    local(seconds).map_or_else(String::new, |date| stamp(&date))
}

/// The one of ours that a name like "es_AR.UTF-8" asks for.
fn known(wish: &str) -> Option<&'static str> {
    let language = wish.split(['_', '.', '@']).next()?;
    LANGUAGES.into_iter().find(|it| *it == language)
}

/// As gettext does it: the locale of the messages is the first of LC_ALL, LC_MESSAGES and LANG, and
/// LANGUAGE is a list of wishes that goes before it, unless that locale is the one of no language at all.
fn language_of(env: Environment) -> &'static str {
    let said = |name| env(name).and_then(|it| it.into_string().ok()).filter(|it| !it.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(said);
    let is_plain = |it: &str| it == "C" || it == "POSIX" || it.starts_with("C.");
    let Some(locale) = locale.filter(|it| !is_plain(it)) else { return LANGUAGES[0] };
    let wishes = said("LANGUAGE").unwrap_or(locale);
    wishes.split(':').find_map(known).unwrap_or(LANGUAGES[0])
}

/// "es" or "en".
pub fn language() -> &'static str {
    language_of(&real)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn env<'a>(set: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| set.iter().find(|(it, _)| *it == name).map(|(_, value)| value.into())
    }

    #[test]
    fn a_folder_is_where_the_variable_says_and_else_in_your_home() {
        let place = |set: &[(&str, &str)]| base(&env(set), "XDG_CONFIG_HOME", ".config");
        let both = [("XDG_CONFIG_HOME", "/else"), ("HOME", "/home/x")];
        assert_eq!(place(&both), Some("/else".into()));
        for odd in ["", "relative/way", "~/.config"] {
            let set = [("XDG_CONFIG_HOME", odd), ("HOME", "/home/x")];
            assert_eq!(place(&set), Some("/home/x/.config".into()), "{odd}");
        }
        assert_eq!(place(&[]), None);
        assert_eq!(place(&[("HOME", "here")]), None);
    }

    #[test]
    fn speaks_as_gettext_chooses() {
        let chosen = |set: &[(&str, &str)]| language_of(&env(set));
        assert_eq!(chosen(&[("LANG", "es_AR.UTF-8")]), "es");
        assert_eq!(chosen(&[("LANG", "es_ES"), ("LC_MESSAGES", "en_GB.UTF-8")]), "en");
        assert_eq!(chosen(&[("LC_MESSAGES", "en_US"), ("LC_ALL", "es_ES@euro")]), "es");
        assert_eq!(chosen(&[("LANG", "en_US"), ("LC_ALL", "")]), "en", "empty is not set");
        assert_eq!(chosen(&[("LANG", "en_US"), ("LANGUAGE", "fr:es_MX:en")]), "es");
        assert_eq!(chosen(&[("LANG", "es_ES"), ("LANGUAGE", "fr:de")]), "en");
        assert_eq!(chosen(&[("LANG", "C.UTF-8"), ("LANGUAGE", "es")]), "en");
        assert_eq!(chosen(&[("LANGUAGE", "es")]), "en", "without a locale it takes no notice");
        assert_eq!(chosen(&[("LANG", "est_EE")]), "en", "Estonian is not Spanish");
    }

    #[test]
    fn writes_the_date_and_the_time_in_order() {
        // SAFETY: it is made of numbers and of a pointer that may be null, so zeros are fine.
        let mut date: libc::tm = unsafe { std::mem::zeroed() };
        (date.tm_year, date.tm_mon, date.tm_mday) = (126, 0, 2);
        (date.tm_hour, date.tm_min, date.tm_sec) = (3, 4, 5);
        assert_eq!(stamp(&date), "2026-01-02 03:04:05");
        assert_eq!(now().len(), stamp(&date).len());
    }

    #[test]
    fn a_folder_of_its_own_is_one_that_nobody_else_can_enter() {
        let parent = std::env::temp_dir().join(format!("desk-buddy-own-{}", std::process::id()));
        std::fs::create_dir_all(&parent).unwrap();
        let folder = private_folder(&parent).expect("it makes it");
        assert_eq!(private_folder(&parent), Some(folder.clone()), "it is still its own");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(private_folder(&parent), None, "others can look");
        std::fs::remove_dir(&folder).unwrap();
        std::os::unix::fs::symlink(&parent, &folder).unwrap();
        assert_eq!(private_folder(&parent), None, "a link to somewhere else");
        std::fs::remove_dir_all(&parent).unwrap();
    }
}
