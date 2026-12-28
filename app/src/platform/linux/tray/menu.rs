//! The menu of the icon as the panels want it, com.canonical.dbusmenu: they ask what is in it, draw it
//! their own way and tell which line was clicked.

use super::{describe, INTROSPECTABLE, MENU_PATH};
use crate::event::{Event, TrayItem};
use crate::platform::linux::bus::{table, text, texts, variant, Message, Value, PROPERTIES};
use crate::platform::linux::desk::tell;

const MENU: &str = "com.canonical.dbusmenu";
/// The one that has all the others inside.
const ROOT: i32 = 0;
/// Those that are on or off: they keep the room for their mark.
const SWITCHES: [&str; 2] = ["toggle", "quiet"];
/// The most lines that anybody may ask about in one go.
const MOST: usize = 64;
const BAD_ARGUMENTS: &str = "org.freedesktop.DBus.Error.InvalidArgs";

const LIKENESS: &str = r#"<node><interface name="com.canonical.dbusmenu">
<property name="Version" type="u" access="read"/><property name="Status" type="s" access="read"/>
<property name="TextDirection" type="s" access="read"/><property name="IconThemePath" type="as" access="read"/>
<method name="GetLayout"><arg name="parentId" type="i" direction="in"/>
<arg name="recursionDepth" type="i" direction="in"/><arg name="propertyNames" type="as" direction="in"/>
<arg name="revision" type="u" direction="out"/><arg name="layout" type="(ia{sv}av)" direction="out"/></method>
<method name="GetGroupProperties"><arg name="ids" type="ai" direction="in"/>
<arg name="propertyNames" type="as" direction="in"/><arg name="properties" type="a(ia{sv})" direction="out"/></method>
<method name="GetProperty"><arg name="id" type="i" direction="in"/><arg name="name" type="s" direction="in"/>
<arg name="value" type="v" direction="out"/></method>
<method name="Event"><arg name="id" type="i" direction="in"/><arg name="eventId" type="s" direction="in"/>
<arg name="data" type="v" direction="in"/><arg name="timestamp" type="u" direction="in"/></method>
<method name="EventGroup"><arg name="events" type="a(isvu)" direction="in"/>
<arg name="idErrors" type="ai" direction="out"/></method>
<method name="AboutToShow"><arg name="id" type="i" direction="in"/>
<arg name="needUpdate" type="b" direction="out"/></method>
<method name="AboutToShowGroup"><arg name="ids" type="ai" direction="in"/>
<arg name="updatesNeeded" type="ai" direction="out"/><arg name="idErrors" type="ai" direction="out"/></method>
<signal name="ItemsPropertiesUpdated"><arg name="updatedProps" type="a(ia{sv})"/>
<arg name="removedProps" type="a(ias)"/></signal>
<signal name="LayoutUpdated"><arg name="revision" type="u"/><arg name="parent" type="i"/></signal>
</interface></node>"#;

#[derive(Default)]
pub struct Menu {
    items: Vec<TrayItem>,
    /// Every order that there has been. Its place, from one on, is the number of its line, which is always the
    /// same: the panel may still have the menu of before on the screen.
    orders: Vec<&'static str>,
    revision: u32,
}

type Property = (&'static str, Value);

fn numbers(them: impl IntoIterator<Item = i32>) -> Value {
    Value::Array("i".into(), them.into_iter().map(Value::I32).collect())
}

fn describe_line(item: &TrayItem) -> Vec<Property> {
    // A single one would underline the letter after it.
    let label = [("label", text(item.text.replace('_', "__")))];
    let is_switch = item.is_on || SWITCHES.contains(&item.order);
    let mark = is_switch.then(|| {
        let state = Value::I32(item.is_on.into());
        [("toggle-type", text("checkmark")), ("toggle-state", state)]
    });
    label.into_iter().chain(mark.into_iter().flatten()).collect()
}

/// The table of those that are wanted: all of them, if there is no name.
fn chosen(all: Vec<Property>, wanted: &Value) -> Value {
    let is_wanted = |name: &str| {
        wanted.items().is_empty() || wanted.items().iter().any(|it| it.text() == Some(name))
    };
    table(all.into_iter().filter(|(name, _)| is_wanted(name)))
}

impl Menu {
    /// Changes what is in it, and gives what the panel has to be told.
    pub fn offer(&mut self, items: Vec<TrayItem>) -> Vec<Message> {
        if items == self.items {
            return Vec::new();
        }
        for item in &items {
            if !self.orders.contains(&item.order) {
                self.orders.push(item.order);
            }
        }
        let is_same_line = |(old, new): (&TrayItem, &TrayItem)| old.order == new.order;
        let is_same_menu =
            items.len() == self.items.len() && self.items.iter().zip(&items).all(is_same_line);
        let changed = items.iter().filter(|item| !self.items.contains(item));
        let changed = changed.map(|item| {
            Value::Struct(vec![Value::I32(self.id_of(item.order)), table(describe_line(item))])
        });
        let body = vec![
            Value::Array("(ia{sv})".into(), changed.collect()),
            Value::Array("(ias)".into(), vec![]),
        ];
        self.items = items;
        if is_same_menu {
            return vec![Message::signal(MENU_PATH, MENU, "ItemsPropertiesUpdated", body)];
        }
        self.revision = self.revision.wrapping_add(1);
        let body = vec![Value::U32(self.revision), Value::I32(ROOT)];
        vec![Message::signal(MENU_PATH, MENU, "LayoutUpdated", body)]
    }

    fn id_of(&self, order: &str) -> i32 {
        self.orders.iter().position(|it| *it == order).map_or(-1, |at| at as i32 + 1)
    }

    fn line(&self, id: i32) -> Option<&TrayItem> {
        self.items.iter().find(|item| self.id_of(item.order) == id)
    }

    fn properties_of(&self, id: i32) -> Option<Vec<Property>> {
        if id == ROOT {
            return Some(vec![("children-display", text("submenu"))]);
        }
        self.line(id).map(describe_line)
    }

    /// A line as the panels want it: its number, what it is like and what it has inside.
    fn node(&self, id: i32, wanted: &Value, inside: Vec<Value>) -> Option<Value> {
        let properties = chosen(self.properties_of(id)?, wanted);
        Some(Value::Struct(vec![Value::I32(id), properties, Value::Array("v".into(), inside)]))
    }

    fn layout(&self, id: i32, depth: i64, wanted: &Value) -> Option<Value> {
        let is_open = id == ROOT && depth != 0;
        let lines = self.items.iter().filter(|_| is_open).map(|item| self.id_of(item.order));
        let inside = lines.filter_map(|id| self.node(id, wanted, vec![])).map(variant).collect();
        self.node(id, wanted, inside)
    }

    /// Of those lines or, without any number, of all of them.
    fn group(&self, ids: &Value, wanted: &Value) -> Value {
        let named: Vec<i32> = ids.items().iter().take(MOST).filter_map(id).collect();
        let ids = match named.is_empty() {
            true => self.items.iter().map(|item| self.id_of(item.order)).collect(),
            false => named,
        };
        let of = |id| {
            let properties = chosen(self.properties_of(id)?, wanted);
            Some(Value::Struct(vec![Value::I32(id), properties]))
        };
        Value::Array("(ia{sv})".into(), ids.into_iter().filter_map(of).collect())
    }

    /// Something has happened to a line. Says whether there is such a line.
    fn happen(&self, id: i32, what: Option<&str>) -> bool {
        let line = self.line(id);
        if let (Some(item), Some("clicked")) = (line, what) {
            tell(Event::TrayChoice(Some(item.order)));
        }
        line.is_some() || id == ROOT
    }

    fn happen_all(&self, events: &Value) -> Value {
        let missed = events.items().iter().take(MOST).filter_map(|event| {
            let [line, what, ..] = event.items() else { return None };
            let id = id(line)?;
            (!self.happen(id, what.text())).then_some(id)
        });
        numbers(missed.collect::<Vec<_>>())
    }

    /// Nothing if it is not something that a menu understands.
    pub fn answer(&self, message: &Message) -> Option<Message> {
        if message.interface == PROPERTIES {
            let all = [
                ("Version", Value::U32(3)),
                ("Status", text("normal")),
                ("TextDirection", text("ltr")),
                ("IconThemePath", texts([])),
            ];
            return Some(describe(message, all));
        }
        if message.is(INTROSPECTABLE, "Introspect") {
            return Some(message.reply(vec![text(LIKENESS)]));
        }
        let first = id(message.arg(0)).unwrap_or(-1);
        let body = match message.member.as_str() {
            "GetLayout" => {
                let depth = message.arg(1).number().unwrap_or(-1);
                let layout = self.layout(first, depth, message.arg(2));
                layout.map(|it| vec![Value::U32(self.revision), it])
            }
            "GetGroupProperties" => Some(vec![self.group(message.arg(0), message.arg(1))]),
            "GetProperty" => {
                let name = message.arg(1).text();
                let all = self.properties_of(first).unwrap_or_default();
                all.into_iter().find(|it| Some(it.0) == name).map(|it| vec![variant(it.1)])
            }
            "Event" => self.happen(first, message.arg(1).text()).then(Vec::new),
            "EventGroup" => Some(vec![self.happen_all(message.arg(0))]),
            // What is in it is always up to date.
            "AboutToShow" => Some(vec![Value::Bool(false)]),
            "AboutToShowGroup" => Some(vec![numbers([]), numbers([])]),
            _ => return None,
        };
        Some(body.map_or_else(|| message.refuse(BAD_ARGUMENTS), |body| message.reply(body)))
    }
}

fn id(value: &Value) -> Option<i32> {
    value.number()?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::linux::desk::next_event;

    fn item(order: &'static str, is_on: bool) -> TrayItem {
        TrayItem { order, text: format!("to_{order}"), is_on }
    }

    fn ask(menu: &Menu, member: &str, body: Vec<Value>) -> Vec<Value> {
        menu.answer(&Message::call("", MENU_PATH, MENU, member, body)).expect("an answer").body
    }

    /// The numbers of its lines and what they are like.
    fn lines(menu: &Menu) -> Vec<(i32, Value)> {
        let answer = ask(menu, "GetLayout", vec![Value::I32(0), Value::I32(-1), texts([])]);
        let inside = answer[1].items()[2].items().iter().map(|line| line.items());
        inside.map(|line| (id(&line[0]).unwrap(), line[1].clone())).collect()
    }

    #[test]
    fn only_the_switches_have_a_mark() {
        let mut menu = Menu::default();
        menu.offer(vec![item("menu", false), item("toggle", true), item("quiet", false)]);
        let marks: Vec<_> = lines(&menu)
            .iter()
            .map(|(_, line)| line.get("toggle-state").and_then(Value::number))
            .collect();
        assert_eq!(marks, [None, Some(1), Some(0)]);
        assert_eq!(lines(&menu)[0].1.get("label"), Some(&text("to__menu")));
    }

    #[test]
    fn a_line_keeps_its_number_when_another_one_comes() {
        let mut menu = Menu::default();
        let usual = [item("menu", false), item("quit", false)];
        assert_eq!(menu.offer(usual.to_vec())[0].member, "LayoutUpdated");
        let before = lines(&menu);
        assert!(menu.offer(usual.to_vec()).is_empty(), "there is nothing new to say");
        let more: Vec<_> = [item("update", false)].into_iter().chain(usual).collect();
        assert_eq!(menu.offer(more)[0].member, "LayoutUpdated");
        assert_eq!(lines(&menu)[1..], before);
    }

    #[test]
    fn tells_of_a_mark_that_changes_and_of_nothing_else() {
        let mut menu = Menu::default();
        menu.offer(vec![item("menu", false), item("quiet", false)]);
        let news = menu.offer(vec![item("menu", false), item("quiet", true)]);
        assert_eq!(news[0].member, "ItemsPropertiesUpdated");
        let [changed] = news[0].arg(0).items() else { panic!("only one has changed") };
        assert_eq!(changed.items()[0], Value::I32(2));
        assert_eq!(changed.items()[1].get("toggle-state"), Some(&Value::I32(1)));
    }

    #[test]
    fn a_click_on_a_line_is_its_order_and_on_none_is_nothing() {
        let mut menu = Menu::default();
        menu.offer(vec![item("menu", false), item("quit", false)]);
        let event =
            |id, what| vec![Value::I32(id), text(what), variant(Value::I32(0)), Value::U32(0)];
        ask(&menu, "Event", event(1, "hovered"));
        ask(&menu, "Event", event(9, "clicked"));
        assert!(next_event().is_none());
        ask(&menu, "Event", event(2, "clicked"));
        assert!(matches!(next_event(), Some(Event::TrayChoice(Some("quit")))));
        let group = [event(1, "clicked"), event(9, "clicked")].map(Value::Struct);
        let missed = ask(&menu, "EventGroup", vec![Value::Array("(isvu)".into(), group.into())]);
        assert!(matches!(next_event(), Some(Event::TrayChoice(Some("menu")))));
        assert_eq!(missed, [numbers([9])]);
    }

    #[test]
    fn gives_only_what_is_asked_for() {
        let mut menu = Menu::default();
        menu.offer(vec![item("menu", false), item("quiet", true)]);
        let answer = ask(&menu, "GetGroupProperties", vec![numbers([2, 7]), texts(["label"])]);
        let [line] = answer[0].items() else { panic!("there is no seventh") };
        assert_eq!(line.items()[1], table([("label", text("to__quiet"))]));
        let shut = ask(&menu, "GetLayout", vec![Value::I32(0), Value::I32(0), texts([])]);
        assert!(shut[1].items()[2].items().is_empty(), "it was not asked for what is inside");
    }
}
