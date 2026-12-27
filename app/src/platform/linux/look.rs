//! Light or dark, and the accent, as chosen in the settings of the desktop. The portal knows, on any of them.

use super::bus::{session, texts, Kind, Message, Value, DAEMON};
use super::desk::tell;
use crate::event::Event;
use crate::theme::Look;
use std::cell::Cell;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const SCHEME: &str = "color-scheme";
const ACCENT: &str = "accent-color";

/// What the accent goes over: the lightest one of the menu when it is dark, and the darkest when it is light.
const DARK_BACK: Rgb = [0.18; 3];
const LIGHT_BACK: Rgb = [0.95; 3];
/// How much it has to stand out for anybody to read it, as the guides of accessibility measure it.
const ENOUGH: f64 = 4.5;
/// It is taken towards white or black in this many steps.
const STEPS: u32 = 20;

type Rgb = [f64; 3];

/// As the portal has told it.
#[derive(Clone, Copy, PartialEq)]
struct Known {
    is_dark: bool,
    accent: Option<Rgb>,
}

/// Without a portal.
const NOTHING: Known = Known { is_dark: true, accent: None };

thread_local! {
    static KNOWN: Cell<Known> = const { Cell::new(NOTHING) };
    /// The number of the question that has no answer yet.
    static ASKED: Cell<Option<u32>> = const { Cell::new(None) };
}

// ── Colours ──────────────────────────────────────────────────────────────────

fn brightness(rgb: Rgb) -> f64 {
    let [red, green, blue] = rgb.map(|it| match it {
        it if it <= 0.04045 => it / 12.92,
        it => ((it + 0.055) / 1.055).powf(2.4),
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

fn contrast(one: Rgb, other: Rgb) -> f64 {
    let (one, other) = (brightness(one), brightness(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// The same colour, as light or as dark as it takes to be read over the menu.
fn legible(accent: Rgb, is_dark: bool) -> u32 {
    let (back, end) = if is_dark { (DARK_BACK, 1.0) } else { (LIGHT_BACK, 0.0) };
    let mixed = |step: u32| accent.map(|it| it + (end - it) * f64::from(step) / f64::from(STEPS));
    let is_enough = |it: &Rgb| contrast(*it, back) >= ENOUGH;
    let found = (0..=STEPS).map(mixed).find(is_enough).unwrap_or([end; 3]);
    found.iter().fold(0, |rgb, part| rgb << 8 | (part * 255.0).round() as u32)
}

/// Three parts, from 0 to 1. Out of there, it means that there is none.
fn accent_in(value: &Value) -> Option<Rgb> {
    let [red, green, blue] = value.items() else { return None };
    let rgb = [red.real()?, green.real()?, blue.real()?];
    rgb.iter().all(|part| (0.0..=1.0).contains(part)).then_some(rgb)
}

// ── What the portal says ─────────────────────────────────────────────────────

impl Known {
    fn with(self, key: &str, value: &Value) -> Self {
        const DARK: i64 = 1;
        match (key, value.number()) {
            // The desktops where you have not chosen say that it is all the same, and are light.
            (SCHEME, Some(scheme)) => Self { is_dark: scheme == DARK, ..self },
            (ACCENT, _) => Self { accent: accent_in(value), ..self },
            _ => self,
        }
    }
}

fn learn(now: Known) {
    if KNOWN.replace(now) != now {
        tell(Event::Theme);
    }
}

fn ask() {
    let wanted = vec![texts([APPEARANCE])];
    let question = Message::call(PORTAL, PORTAL_PATH, SETTINGS, "ReadAll", wanted);
    ASKED.set(session::send(&question));
}

/// There is a new connection to the bus.
pub(super) fn begin() {
    let rules = [
        format!("type='signal',sender='{PORTAL}',interface='{SETTINGS}',member='SettingChanged',arg0='{APPEARANCE}'"),
        format!(
            "type='signal',sender='{DAEMON}',interface='{DAEMON}',member='NameOwnerChanged',arg0='{PORTAL}'"
        ),
    ];
    if let Err(error) = session::with(|bus| rules.iter().try_for_each(|rule| bus.listen(rule))) {
        crate::log(&format!("it will not know when the colours change: {error}"));
    }
    ask();
}

/// Takes what is about the colours. Says whether it was.
pub(super) fn hear(message: &Message) -> bool {
    if matches!(message.kind, Kind::Reply | Kind::Error) {
        if ASKED.get() != Some(message.reply_to) {
            return false;
        }
        ASKED.set(None);
        if let Some(table) = message.arg(0).get(APPEARANCE) {
            learn(table.entries().fold(NOTHING, |known, (key, value)| known.with(key, value)));
        }
        return true;
    }
    if message.is(SETTINGS, "SettingChanged") && message.arg(0).text() == Some(APPEARANCE) {
        let key = message.arg(1).text().unwrap_or_default();
        learn(KNOWN.get().with(key, message.arg(2).bare()));
        return true;
    }
    if message.is(DAEMON, "NameOwnerChanged") && message.arg(0).text() == Some(PORTAL) {
        // It may come later than the pet, or be another one.
        if message.arg(2).text().is_some_and(|owner| !owner.is_empty()) {
            ask();
        }
        return true;
    }
    false
}

/// What was last known. If that turns out to be old, there will be an `Event::Theme`.
pub fn look() -> Look {
    let Known { is_dark, accent } = KNOWN.get();
    Look { is_dark, accent: accent.map(|it| legible(it, is_dark)) }
}

#[cfg(test)]
mod tests {
    use super::super::bus::testing::{comes_to_be, Daemon};
    use super::super::bus::{table, text, variant};
    use super::super::desk::next_event;
    use super::*;

    const BLUE: Rgb = [0.21, 0.52, 0.89];

    fn accent([red, green, blue]: Rgb) -> Value {
        Value::Struct([red, green, blue].map(Value::F64).into())
    }

    fn rgb(color: u32) -> Rgb {
        [16, 8, 0].map(|shift| f64::from(color >> shift & 255) / 255.0)
    }

    #[test]
    fn any_accent_can_be_read_over_its_background() {
        for accent in [BLUE, [0.0; 3], [1.0; 3], [1.0, 1.0, 0.0], [0.9, 0.1, 0.2], [0.0, 0.0, 1.0]]
        {
            for (is_dark, back) in [(true, DARK_BACK), (false, LIGHT_BACK)] {
                let contrast = contrast(rgb(legible(accent, is_dark)), back);
                assert!(contrast > ENOUGH - 0.05, "{accent:?} {is_dark}: {contrast}");
            }
        }
        assert_eq!(legible([1.0, 1.0, 0.0], true), 0xFFFF00, "it was already fine");
    }

    #[test]
    fn an_accent_out_of_range_or_of_another_kind_is_none() {
        assert_eq!(accent_in(&accent(BLUE)), Some(BLUE));
        assert_eq!(accent_in(&accent([-1.0; 3])), None);
        assert_eq!(accent_in(&accent([f64::NAN; 3])), None);
        assert_eq!(accent_in(&text("blue")), None);
    }

    #[test]
    fn wears_what_the_portal_says_and_changes_along_with_it() {
        assert_eq!(look(), Look { is_dark: true, accent: None }, "nobody has said anything");
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let portal = daemon.serve(PORTAL, |message| {
            let about = table([(SCHEME, Value::U32(2)), (ACCENT, accent(BLUE))]);
            let entry = Value::Entry(Box::new(text(APPEARANCE)), Box::new(about));
            vec![message.reply(vec![Value::Array("{sa{sv}}".into(), vec![entry])])]
        });
        let has_changed = || matches!(next_event(), Some(Event::Theme));
        assert!(comes_to_be(has_changed));
        assert_eq!(look(), Look { is_dark: false, accent: Some(legible(BLUE, false)) });
        let change = |namespace: &str, key: &str, value| {
            let body = vec![text(namespace), text(key), variant(value)];
            Message::signal(PORTAL_PATH, SETTINGS, "SettingChanged", body)
        };
        portal.say(change("org.gnome.desktop", SCHEME, Value::U32(0)));
        portal.say(change(APPEARANCE, "contrast", Value::U32(1)));
        portal.say(change(APPEARANCE, SCHEME, Value::U32(1)));
        assert!(comes_to_be(has_changed));
        assert_eq!(look(), Look { is_dark: true, accent: Some(legible(BLUE, true)) });
    }
}
