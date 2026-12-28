//! The icon by the clock, for the desktops that have a place for them: StatusNotifierItem, with its menu.
//! Here it is the panel that asks: what the icon looks like, what is in its menu, and tells of the clicks.

mod menu;

use super::bus::{session, text, variant, Kind, Message, Value, DAEMON, PROPERTIES};
use super::desk::tell;
use crate::drawing::{Canvas, Drawing};
use crate::event::{Event, TrayItem};
use crate::platform::Main;
use crate::Fallible;
use menu::Menu;
use std::cell::RefCell;

/// How large its icon is, in pixels. The panels make it as small as they need.
const SIDE: i32 = 48;
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";
const UNKNOWN_PROPERTY: &str = "org.freedesktop.DBus.Error.UnknownProperty";
const READ_ONLY: &str = "org.freedesktop.DBus.Error.PropertyReadOnly";

/// What it is like, for those that ask before they talk to it.
const LIKENESS: &str = r#"<node><interface name="org.kde.StatusNotifierItem">
<property name="Category" type="s" access="read"/><property name="Id" type="s" access="read"/>
<property name="Title" type="s" access="read"/><property name="Status" type="s" access="read"/>
<property name="WindowId" type="i" access="read"/><property name="IconThemePath" type="s" access="read"/>
<property name="Menu" type="o" access="read"/><property name="ItemIsMenu" type="b" access="read"/>
<property name="IconName" type="s" access="read"/><property name="IconPixmap" type="a(iiay)" access="read"/>
<property name="OverlayIconName" type="s" access="read"/>
<property name="OverlayIconPixmap" type="a(iiay)" access="read"/>
<property name="AttentionIconName" type="s" access="read"/>
<property name="AttentionIconPixmap" type="a(iiay)" access="read"/>
<property name="AttentionMovieName" type="s" access="read"/>
<property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
<method name="Activate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
<method name="SecondaryActivate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
<method name="ContextMenu"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
<method name="Scroll"><arg name="delta" type="i" direction="in"/><arg name="orientation" type="s" direction="in"/></method>
<signal name="NewIcon"/></interface></node>"#;

struct Item {
    /// Premultiplied, 0xAARRGGBB, `SIDE` wide and tall.
    pixels: Vec<u32>,
    tip: String,
    menu: Menu,
    is_there: bool,
    /// The number of the last time that it asked to be shown, until it is answered.
    asked: Option<u32>,
}

thread_local! {
    static ICON: RefCell<Option<Item>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Item) -> T) -> Option<T> {
    ICON.with_borrow_mut(|item| item.as_mut().map(act))
}

// ── Its picture ──────────────────────────────────────────────────────────────

fn painted(drawing: &Drawing) -> Vec<u32> {
    let mut pixels = vec![0; (SIDE * SIDE) as usize];
    let mut canvas = Canvas { pixels: &mut pixels, width: SIDE, height: SIDE };
    let all = canvas.all();
    canvas.draw(drawing, 0, 0, all, 1.0);
    pixels
}

/// Half as wide and half as tall: each pixel is what four of them were.
fn halved(pixels: &[u32], side: usize) -> Vec<u32> {
    let half = side / 2;
    let mixed = |at: usize| {
        let four = [at, at + 1, at + side, at + side + 1].map(|at| pixels[at]);
        let part = |shift: u32| (four.iter().map(|it| it >> shift & 255).sum::<u32>() + 2) / 4;
        [24, 16, 8, 0].into_iter().fold(0, |pixel, shift| pixel | part(shift) << shift)
    };
    (0..half * half).map(|i| mixed(i / half * 2 * side + i % half * 2)).collect()
}

/// As those outside want it: opacity, red, green and blue, without having them multiplied.
fn apart(pixel: u32) -> [u8; 4] {
    let alpha = pixel >> 24;
    let part = |shift: u32| match alpha {
        0 => 0,
        _ => ((pixel >> shift & 255) * 255 / alpha).min(255) as u8,
    };
    [alpha as u8, part(16), part(8), part(0)]
}

fn pixmap(pixels: &[u32], side: i32) -> Value {
    let bytes = pixels.iter().copied().flat_map(apart).collect();
    Value::Struct(vec![Value::I32(side), Value::I32(side), Value::Bytes(bytes)])
}

fn pixmaps(them: Vec<Value>) -> Value {
    Value::Array("(iiay)".into(), them)
}

/// The picture of the icon for others to show, if there is one: its side, and red, green, blue and opacity.
pub(super) fn portrait() -> Option<(i32, Vec<u8>)> {
    let turned = |pixel: &u32| {
        let [alpha, red, green, blue] = apart(*pixel);
        [red, green, blue, alpha]
    };
    with(|item| (SIDE, item.pixels.iter().flat_map(turned).collect()))
}

// ── What it answers ──────────────────────────────────────────────────────────

/// The answer to a question about the properties of something.
fn describe<'a>(message: &Message, all: impl IntoIterator<Item = (&'a str, Value)>) -> Message {
    let wanted = message.arg(1).text().unwrap_or_default();
    match message.member.as_str() {
        "GetAll" => message.reply(vec![super::bus::table(all)]),
        "Get" => match all.into_iter().find(|(name, _)| *name == wanted) {
            Some((_, value)) => message.reply(vec![variant(value)]),
            None => message.refuse(UNKNOWN_PROPERTY),
        },
        _ => message.refuse(READ_ONLY),
    }
}

impl Item {
    fn properties(&self) -> [(&'static str, Value); 16] {
        let whole = pixmap(&self.pixels, SIDE);
        let half = pixmap(&halved(&self.pixels, SIDE as usize), SIDE / 2);
        let tip = vec![text(""), pixmaps(vec![]), text(&*self.tip), text("")];
        [
            ("Category", text("ApplicationStatus")),
            ("Id", text("desk-buddy")),
            ("Title", text("Desk Buddy")),
            ("Status", text("Active")),
            ("WindowId", Value::I32(0)),
            ("IconThemePath", text("")),
            ("Menu", super::bus::path(MENU_PATH)),
            ("ItemIsMenu", Value::Bool(false)),
            // With a name, they would look for a picture of the desktop instead of this one.
            ("IconName", text("")),
            ("IconPixmap", pixmaps(vec![whole, half])),
            ("OverlayIconName", text("")),
            ("OverlayIconPixmap", pixmaps(vec![])),
            ("AttentionIconName", text("")),
            ("AttentionIconPixmap", pixmaps(vec![])),
            ("AttentionMovieName", text("")),
            ("ToolTip", Value::Struct(tip)),
        ]
    }

    /// Nothing if it is not something that an icon understands.
    fn answer(&self, message: &Message) -> Option<Message> {
        if message.interface == PROPERTIES {
            return Some(describe(message, self.properties()));
        }
        if message.is(INTROSPECTABLE, "Introspect") {
            return Some(message.reply(vec![text(LIKENESS)]));
        }
        let at = |i: usize| message.arg(i).number().unwrap_or(0) as i32;
        match message.member.as_str() {
            "Activate" => tell(Event::TrayClick),
            "SecondaryActivate" | "XAyatanaSecondaryActivate" => tell(Event::Hotkey),
            "ContextMenu" => tell(Event::TrayMenu(at(0), at(1))),
            // Not every panel takes a no for an answer.
            "Scroll" | "ProvideXdgActivationToken" => {}
            _ => return None,
        }
        Some(message.reply(vec![]))
    }
}

/// There is a new connection to the bus, and nobody on it knows of the icon.
pub(super) fn begin() {
    with(|item| (item.is_there, item.asked) = (false, None));
    let rule = format!(
        "type='signal',sender='{DAEMON}',interface='{DAEMON}',member='NameOwnerChanged',arg0='{WATCHER}'"
    );
    if let Err(error) = session::with(|bus| bus.listen(&rule)) {
        crate::log(&format!("it will not know when the panel comes back: {error}"));
    }
}

/// Takes what is for the icon or its menu. Says whether it was.
pub(super) fn hear(message: &Message) -> bool {
    if message.is(DAEMON, "NameOwnerChanged") && message.arg(0).text() == Some(WATCHER) {
        let is_known = with(|item| (item.is_there, item.asked) = (false, None)).is_some();
        if is_known && message.arg(2).text().is_some_and(|owner| !owner.is_empty()) {
            tell(Event::TrayGone);
        }
        return true;
    }
    if matches!(message.kind, Kind::Reply | Kind::Error) {
        return with(|item| {
            let is_it = item.asked.take_if(|asked| *asked == message.reply_to).is_some();
            if is_it {
                item.is_there = message.kind == Kind::Reply;
            }
            if is_it && !item.is_there {
                crate::log(&format!("the panel does not take the icon: {}", message.error));
            }
            is_it
        })
        .unwrap_or(false);
    }
    if message.kind != Kind::Call {
        return false;
    }
    let answer = with(|item| match message.path.as_str() {
        ITEM_PATH => item.answer(message),
        MENU_PATH => item.menu.answer(message),
        _ => None,
    });
    let Some(answer) = answer.flatten() else { return false };
    if !message.wants_no_reply {
        session::send(&answer);
    }
    true
}

// ── What the program does with it ────────────────────────────────────────────

pub struct Tray;

impl Tray {
    /// How large its icon is, in pixels.
    pub fn side() -> i32 {
        SIDE
    }

    /// `drawing` is `side` pixels wide and tall. Without anybody to show it, there is no icon.
    pub fn new(_main: Main, drawing: &Drawing, tip: &str) -> Fallible<Self> {
        if session::with(|bus| bus.owner_of(WATCHER))?.is_none() {
            return Err("this desktop has no place for it".into());
        }
        ICON.set(Some(Item {
            pixels: painted(drawing),
            tip: tip.into(),
            menu: Menu::default(),
            is_there: false,
            asked: None,
        }));
        let mut tray = Self;
        tray.appear();
        Ok(tray)
    }

    /// Also after the panel has been restarted, which forgets everybody.
    pub fn appear(&mut self) {
        let name = format!("{ITEM}-{}-1", std::process::id());
        let asked = session::with(|bus| {
            // In a container, another one may have the same number: then it goes by the name that it was given.
            let service = if bus.claim(&name)? { name } else { bus.name.clone() };
            let body = vec![text(service)];
            let mut order =
                Message::call(WATCHER, WATCHER_PATH, WATCHER, "RegisterStatusNotifierItem", body);
            order.wakes_nobody = true;
            bus.send(&order)
        });
        with(|item| item.asked = asked.ok());
    }

    /// Right after signing in, there may be no panel yet: it is asked again.
    pub fn insist(&mut self) {
        if with(|item| !item.is_there).unwrap_or(false) {
            self.appear();
        }
    }

    pub fn change(&mut self, drawing: &Drawing) -> Fallible {
        let pixels = painted(drawing);
        let is_news = with(|item| {
            let is_news = item.pixels != pixels;
            item.pixels = pixels;
            is_news
        });
        if is_news == Some(true) {
            session::send(&Message::signal(ITEM_PATH, ITEM, "NewIcon", vec![]));
        }
        Ok(())
    }

    /// What there will be in its menu.
    pub fn offer(&mut self, items: Vec<TrayItem>) {
        let news = with(|item| item.menu.offer(items)).unwrap_or_default();
        for signal in &news {
            session::send(signal);
        }
    }

    /// Here it is the panel that opens its menu, so there is nothing to open.
    pub fn ask(&self, _at: (i32, i32)) -> bool {
        false
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        ICON.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::super::bus::testing::{comes_to_be, comes_true, Daemon, Fake};
    use super::super::bus::Bus;
    use super::super::desk::next_event;
    use super::*;
    use std::sync::{Arc, Mutex};

    type Guests = Arc<Mutex<Vec<String>>>;

    /// A panel that lets everybody in, and writes down by what name.
    fn watcher(daemon: &Daemon) -> (Fake, Guests) {
        let guests = Guests::default();
        let list = guests.clone();
        let watcher = daemon.serve(WATCHER, move |message| {
            if message.member != "RegisterStatusNotifierItem" {
                return vec![];
            }
            list.lock().unwrap().push(message.arg(0).text().unwrap().into());
            vec![message.reply(vec![])]
        });
        (watcher, guests)
    }

    /// The whole of it in one colour.
    fn block(color: u32) -> Drawing {
        let sides = [0, 0, SIDE as i16, SIDE as i16].into_iter().flat_map(i16::to_le_bytes);
        sides.chain(color.to_le_bytes()).collect()
    }

    fn is_there() -> bool {
        with(|item| item.is_there).unwrap_or(false)
    }

    /// The panel asks, on a thread of its own, while the pet goes on with its life.
    fn asked(mut bus: Bus, questions: Vec<Message>) -> (Bus, Vec<Vec<Value>>) {
        let thread = std::thread::spawn(move || {
            let answers = questions.iter().map(|it| bus.ask(it).unwrap()).collect();
            (bus, answers)
        });
        assert!(comes_to_be(|| thread.is_finished()));
        thread.join().unwrap()
    }

    #[test]
    fn half_an_icon_has_the_colours_of_the_whole() {
        let (red, clear) = (0xFFFF_0000, 0);
        let pixels = [red, red, clear, clear, red, red, red, red];
        assert_eq!(halved(&[pixels, pixels].concat(), 4), [red, 0x8080_0000, red, 0x8080_0000]);
        assert_eq!(apart(0x8080_0000), [0x80, 0xFF, 0, 0]);
        assert_eq!(apart(0), [0; 4]);
    }

    #[test]
    fn there_is_no_icon_where_nobody_shows_it() {
        assert!(Tray::new(Main, &block(0), "").is_err(), "there is no bus at all");
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        assert!(Tray::new(Main, &block(0), "").is_err());
    }

    #[test]
    fn a_panel_gets_the_icon_and_its_clicks_come_back() {
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let (_watcher, guests) = watcher(&daemon);
        let mut tray = Tray::new(Main, &block(0xFFD9_7757), "A pet").unwrap();
        assert!(comes_to_be(is_there));
        let name = guests.lock().unwrap()[0].clone();
        assert_eq!(name, format!("{ITEM}-{}-1", std::process::id()));

        let call = |interface: &str, member: &str, body| {
            Message::call(&name, ITEM_PATH, interface, member, body)
        };
        let point = || vec![Value::I32(3), Value::I32(4)];
        let questions = vec![
            call(PROPERTIES, "GetAll", vec![text(ITEM)]),
            call(PROPERTIES, "Get", vec![text(ITEM), text("Menu")]),
            call(INTROSPECTABLE, "Introspect", vec![]),
            call(ITEM, "Activate", point()),
            call(ITEM, "SecondaryActivate", point()),
            call(ITEM, "ContextMenu", point()),
        ];
        let (mut bus, answers) = asked(daemon.connect(), questions);
        let all = &answers[0][0];
        assert_eq!(all.get("Id").and_then(Value::text), Some("desk-buddy"));
        assert_eq!(all.get("ToolTip").unwrap().items()[2], text("A pet"));
        assert_eq!(answers[1][0].text(), Some(MENU_PATH));
        let icons = all.get("IconPixmap").unwrap().items();
        for (icon, side) in icons.iter().zip([SIDE, SIDE / 2]) {
            let [Value::I32(width), Value::I32(height), Value::Bytes(bytes)] = icon.items() else {
                panic!("that is not a picture");
            };
            assert_eq!((*width, *height, bytes.len() as i32), (side, side, side * side * 4));
            assert_eq!(bytes[..4], [0xFF, 0xD9, 0x77, 0x57]);
        }
        assert!(matches!(next_event(), Some(Event::TrayClick)));
        assert!(matches!(next_event(), Some(Event::Hotkey)));
        assert!(matches!(next_event(), Some(Event::TrayMenu(3, 4))));

        bus.listen(&format!("type='signal',interface='{ITEM}'")).unwrap();
        tray.change(&block(0xFFD9_7757)).unwrap();
        tray.change(&block(0xFF00_0000)).unwrap();
        let mut count = 0;
        assert!(comes_true(|| {
            count += usize::from(bus.next().unwrap().is_some_and(|it| it.member == "NewIcon"));
            count > 0
        }));
        assert_eq!(count, 1);
    }

    #[test]
    fn a_nonsense_question_gets_a_no_and_not_silence() {
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let (_watcher, _) = watcher(&daemon);
        let _tray = Tray::new(Main, &block(0), "").unwrap();
        let own = session::with(|bus| Ok(bus.name.clone())).unwrap();
        let mut bus = daemon.connect();
        let thread = std::thread::spawn(move || {
            [(ITEM_PATH, "Fly"), (MENU_PATH, "Fly"), ("/else", "Fly"), (MENU_PATH, "GetLayout")]
                .map(|(path, member)| {
                    bus.ask(&Message::call(&own, path, ITEM, member, vec![text("x")])).is_err()
                })
        });
        assert!(comes_to_be(|| thread.is_finished()));
        assert_eq!(thread.join().unwrap(), [true; 4]);
    }

    #[test]
    fn asks_for_its_place_again_when_the_panel_comes_back() {
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let first = watcher(&daemon);
        let mut tray = Tray::new(Main, &block(0), "").unwrap();
        assert!(comes_to_be(is_there));
        drop(first);
        assert!(comes_to_be(|| !is_there()));
        let (_second, guests) = watcher(&daemon);
        assert!(comes_to_be(|| matches!(next_event(), Some(Event::TrayGone))));
        tray.appear();
        assert!(comes_to_be(is_there));
        assert_eq!(guests.lock().unwrap().len(), 1);
    }
}
