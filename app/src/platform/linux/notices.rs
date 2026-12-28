//! What is said where the desktop says things, and the session bus, which this and the icon share.

use super::bus::{session, table, text, texts, Kind, Message, Value};
use super::{tray, APP_ID};
use crate::event::{Event, Notice};
use crate::platform::Main;
use crate::Fallible;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::os::fd::RawFd;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

const SERVER: &str = "org.freedesktop.Notifications";
const SERVER_PATH: &str = "/org/freedesktop/Notifications";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const OPENER: &str = "org.freedesktop.portal.OpenURI";
const REQUEST: &str = "org.freedesktop.portal.Request";
/// What a click on the notice itself does: it opens the menu.
const ON_ITSELF: (&str, &str) = ("default", "open");
/// Of how many notices, and of how many questions, it remembers what they were about.
const MEMORY: usize = 16;
/// Nobody has an address longer than this.
const LONGEST: usize = 2000;

type Orders = Vec<&'static str>;

/// Something that has been asked, until the answer comes.
enum Question {
    /// What the server can do, to know how to say this.
    Skills(Notice),
    /// To show a notice that offers this.
    Show(Orders),
    /// To open this page. The portal answers twice: that it is on it, with the name of the request, and how it
    /// went.
    Open(String),
}

#[derive(Default)]
struct Desk {
    asked: VecDeque<(u32, Question)>,
    /// The notices that are there, and what each one offers.
    shown: VecDeque<(u32, Orders)>,
    /// The pages that are being opened, by the name of their request.
    opening: VecDeque<(String, String)>,
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::default();
}

/// Remembers it, and forgets the oldest one if there are too many.
fn keep<T>(them: &mut VecDeque<T>, it: T) {
    them.push_back(it);
    them.drain(..them.len().saturating_sub(MEMORY));
}

/// Takes out the one with that key.
fn take<K: PartialEq, T>(them: &mut VecDeque<(K, T)>, key: &K) -> Option<T> {
    let at = them.iter().position(|(it, _)| it == key)?;
    them.remove(at).map(|(_, it)| it)
}

/// Asks without waiting. Says whether it could.
fn ask(message: &Message, question: Question) -> bool {
    let Some(number) = session::send(message) else { return false };
    DESK.with_borrow_mut(|desk| keep(&mut desk.asked, (number, question)));
    true
}

/// What to wait for, once there is a bus.
pub(super) fn fd() -> Option<RawFd> {
    session::fd()
}

/// Takes in whatever the bus has said.
pub(super) fn mind() {
    session::mind();
    super::rest::mind();
}

/// There is a new connection to the bus: what was asked on the one before has no answer any more.
pub(super) fn begin() {
    DESK.take();
    let rule = format!("type='signal',sender='{SERVER}',interface='{SERVER}',path='{SERVER_PATH}'");
    if let Err(error) = session::with(|bus| bus.listen(&rule)) {
        crate::log(&format!("it will not know what you answer to its notices: {error}"));
    }
}

// ── Notices ──────────────────────────────────────────────────────────────────

/// Some servers read the body as if it were a page.
fn escaped(body: &str) -> String {
    body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The order to show it, to a server that can do those things.
fn order_for(notice: &Notice, skills: &Value) -> Message {
    let can = |skill: &str| skills.items().iter().any(|it| it.text() == Some(skill));
    let body = if can("body-markup") { escaped(&notice.body) } else { notice.body.clone() };
    let offers = notice.offers.iter().flat_map(|(order, says)| [*order, says.as_str()]);
    let actions = [ON_ITSELF.0, "Desk Buddy"].into_iter().chain(offers);
    let actions = texts(actions.filter(|_| can("actions")));
    let picture = tray::portrait().map(|(side, bytes)| {
        let numbers = [side, side, side * 4].map(Value::I32);
        let kind = [Value::Bool(true), Value::I32(8), Value::I32(4), Value::Bytes(bytes)];
        ("image-data", Value::Struct(numbers.into_iter().chain(kind).collect()))
    });
    let hints = [("desktop-entry", text(APP_ID))].into_iter().chain(picture);
    let body = vec![
        text("Desk Buddy"),
        // It does not take the place of any other.
        Value::U32(0),
        text(APP_ID),
        text(&*notice.title),
        text(body),
        actions,
        table(hints),
        // For as long as the server sees fit.
        Value::I32(-1),
    ];
    Message::call(SERVER, SERVER_PATH, SERVER, "Notify", body)
}

/// Shows a notice. What you answer comes back as an order.
pub fn notify(_main: Main, notice: &Notice) -> Fallible {
    let Notice { title, body, offers } = notice;
    let notice = Notice { title: title.clone(), body: body.clone(), offers: offers.clone() };
    // The server may be another one by now, so it is asked every time: there are not many notices.
    let question = Message::call(SERVER, SERVER_PATH, SERVER, "GetCapabilities", vec![]);
    let has_asked = ask(&question, Question::Skills(notice));
    has_asked.then_some(()).ok_or_else(|| "there is no session bus".into())
}

/// One of the buttons of a notice, or the notice itself, if it is one of these.
fn mind_click(id: u32, action: &str) {
    let Some(orders) = DESK.with_borrow_mut(|desk| take(&mut desk.shown, &id)) else { return };
    let order = match action {
        it if it == ON_ITSELF.0 => Some(ON_ITSELF.1),
        it => orders.into_iter().find(|order| *order == it),
    };
    if let Some(order) = order {
        super::desk::tell(Event::Order(order.into()));
    }
    // There are servers that leave it there after it has been answered.
    let mut done =
        Message::call(SERVER, SERVER_PATH, SERVER, "CloseNotification", vec![Value::U32(id)]);
    done.wants_no_reply = true;
    session::send(&done);
}

// ── Pages ────────────────────────────────────────────────────────────────────

/// Only pages from a secure address: anything else could be a file, or something to run.
fn is_page(address: &str) -> bool {
    address.len() <= LONGEST
        && address.strip_prefix("https://").is_some_and(|rest| !rest.is_empty())
        && address.bytes().all(|it| it.is_ascii_graphic() && !b"\"'<>\\`".contains(&it))
}

/// Opens a page in the browser of the user.
pub fn open(address: &str) {
    if !is_page(address) {
        return crate::log("that is not a page that it may open");
    }
    let body = vec![text(""), text(address), table([])];
    let order = Message::call(PORTAL, PORTAL_PATH, OPENER, "OpenURI", body);
    if !ask(&order, Question::Open(address.into())) {
        open_by_hand(address);
    }
}

/// Without a portal, or with one that cannot. It is the whole address or nothing: there is no shell.
fn open_by_hand(address: &str) {
    let mut command = Command::new("xdg-open");
    command.arg(address).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // The browser may stay with it, and it does not have to leave along with the pet.
    command.process_group(0);
    let wait = move || match command.status() {
        Ok(how) if how.success() => {}
        Ok(how) => crate::log(&format!("the page does not open: {how}")),
        Err(error) => crate::log(&format!("the page does not open: {error}")),
    };
    let thread = std::thread::Builder::new().name("page".into()).stack_size(128 * 1024);
    if let Err(error) = thread.spawn(wait) {
        crate::log(&format!("the page does not open: {error}"));
    }
}

// ── What comes ───────────────────────────────────────────────────────────────

fn mind_answer(question: Question, message: &Message) {
    let is_done = message.kind == Kind::Reply;
    match question {
        Question::Skills(notice) if is_done => {
            let orders = notice.offers.iter().map(|(order, _)| *order).collect();
            ask(&order_for(&notice, message.arg(0)), Question::Show(orders));
        }
        Question::Show(orders) if is_done => {
            if let Some(id) = message.arg(0).number() {
                DESK.with_borrow_mut(|desk| keep(&mut desk.shown, (id as u32, orders)));
            }
        }
        Question::Open(address) if is_done => {
            let request = message.arg(0).text().unwrap_or_default().to_string();
            DESK.with_borrow_mut(|desk| keep(&mut desk.opening, (request, address)));
        }
        Question::Open(address) => open_by_hand(&address),
        Question::Skills(_) | Question::Show(_) => {
            crate::log(&format!("nobody shows its notices: {}", message.error));
        }
    }
}

/// Takes what is about its notices and its pages. Says whether it was.
pub(super) fn hear(message: &Message) -> bool {
    if matches!(message.kind, Kind::Reply | Kind::Error) {
        let question = DESK.with_borrow_mut(|desk| take(&mut desk.asked, &message.reply_to));
        let is_it = question.is_some();
        if let Some(question) = question {
            mind_answer(question, message);
        }
        return is_it;
    }
    if message.kind != Kind::Signal {
        return false;
    }
    let id = message.arg(0).number().unwrap_or(0) as u32;
    if message.is(SERVER, "ActionInvoked") {
        mind_click(id, message.arg(1).text().unwrap_or_default());
    } else if message.is(SERVER, "NotificationClosed") {
        DESK.with_borrow_mut(|desk| take(&mut desk.shown, &id));
    } else if message.is(REQUEST, "Response") {
        const FAILED: u32 = 2;
        let page = DESK.with_borrow_mut(|desk| take(&mut desk.opening, &message.path));
        if let Some(address) = page.filter(|_| id == FAILED) {
            open_by_hand(&address);
        }
    } else {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::bus::testing::{comes_to_be, Daemon, Fake};
    use super::super::desk::next_event;
    use super::*;
    use std::sync::{Arc, Mutex};

    type Calls = Arc<Mutex<Vec<Message>>>;

    fn notice() -> Notice {
        let offers = vec![("update", "Bring it".to_string()), ("page", "What is new".to_string())];
        Notice { title: "A <new> one".into(), body: "This & <that>".into(), offers }
    }

    /// Shows whatever it is told, with that number, and writes it down.
    fn server(daemon: &Daemon, id: u32) -> (Fake, Calls) {
        let calls = Calls::default();
        let list = calls.clone();
        let server = daemon.serve(SERVER, move |message| {
            list.lock().unwrap().push(message.clone());
            match message.member.as_str() {
                "GetCapabilities" => vec![message.reply(vec![texts(["actions", "body-markup"])])],
                "Notify" => vec![message.reply(vec![Value::U32(id)])],
                _ => vec![],
            }
        });
        (server, calls)
    }

    fn has(calls: &Calls, member: &str) -> bool {
        calls.lock().unwrap().iter().any(|it| it.member == member)
    }

    fn click(id: u32, action: &str) -> Message {
        Message::signal(SERVER_PATH, SERVER, "ActionInvoked", vec![Value::U32(id), text(action)])
    }

    #[test]
    fn says_it_as_each_server_wants_it() {
        let rich = order_for(&notice(), &texts(["actions", "body-markup"]));
        assert_eq!(rich.arg(4), &text("This &amp; &lt;that&gt;"));
        assert_eq!(rich.arg(3), &text("A <new> one"));
        let actions = ["default", "Desk Buddy", "update", "Bring it", "page", "What is new"];
        assert_eq!(rich.arg(5), &texts(actions));
        assert_eq!(rich.arg(6).get("desktop-entry"), Some(&text(APP_ID)));
        let plain = order_for(&notice(), &texts([]));
        assert_eq!((plain.arg(4), plain.arg(5)), (&text("This & <that>"), &texts([])));
    }

    #[test]
    fn what_you_answer_comes_back_once_and_the_notice_goes() {
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let (server, calls) = server(&daemon, 7);
        notify(Main, &notice()).unwrap();
        assert!(comes_to_be(|| DESK.with_borrow(|desk| !desk.shown.is_empty())));
        // One of somebody else, and something that it never offered in its own.
        server.say(click(8, "update"));
        server.say(click(7, "update"));
        server.say(click(7, "update"));
        assert!(comes_to_be(|| has(&calls, "CloseNotification")));
        assert!(matches!(next_event(), Some(Event::Order(order)) if order == "update"));
        assert!(!comes_soon(), "it was already answered");
    }

    /// Whether anything happens in the next few turns.
    fn comes_soon() -> bool {
        (0..20).any(|_| {
            session::mind();
            std::thread::sleep(std::time::Duration::from_millis(5));
            next_event().is_some()
        })
    }

    #[test]
    fn a_click_on_the_notice_itself_opens_the_menu_and_nonsense_does_nothing() {
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let (server, calls) = server(&daemon, 7);
        for (action, order) in [("default", Some("open")), ("rm -rf", None)] {
            notify(Main, &notice()).unwrap();
            assert!(comes_to_be(|| DESK.with_borrow(|desk| !desk.shown.is_empty())));
            server.say(click(7, action));
            assert!(comes_to_be(|| has(&calls, "CloseNotification")));
            calls.lock().unwrap().clear();
            let told = next_event().map(|it| matches!(it, Event::Order(it) if Some(&*it) == order));
            assert_eq!(told, order.map(|_| true));
        }
    }

    #[test]
    fn without_a_bus_it_says_so() {
        assert!(notify(Main, &notice()).is_err());
        assert!(fd().is_none());
    }

    #[test]
    fn opens_pages_and_nothing_else() {
        assert!(is_page("https://github.com/a/b/releases/tag/v1.2.3?x=1#y"));
        for bad in [
            "http://a.b",
            "file:///etc/passwd",
            "https://",
            "https://a.b/ c",
            "https://a.b/\n",
            "https://a.b/\"$(x)",
            "--help",
            "",
        ] {
            assert!(!is_page(bad), "{bad:?}");
        }
        assert!(!is_page(&format!("https://{}", "a".repeat(LONGEST))));
    }

    #[test]
    fn asks_the_portal_to_open_the_page() {
        let Some(daemon) = Daemon::start() else { return };
        daemon.share();
        let request = "/org/freedesktop/portal/desktop/request/1/a";
        let portal = daemon.serve(PORTAL, move |message| match message.member.as_str() {
            "OpenURI" => {
                assert_eq!(message.arg(1).text(), Some("https://a.b/c"));
                vec![message.reply(vec![super::super::bus::path(request)])]
            }
            _ => vec![message.refuse("a.b.No")],
        });
        open("https://a.b/c");
        assert!(comes_to_be(|| DESK.with_borrow(|desk| desk.opening.len() == 1)));
        let own = session::with(|bus| Ok(bus.name.clone())).unwrap();
        let mut done =
            Message::signal(request, REQUEST, "Response", vec![Value::U32(0), table([])]);
        done.destination = own;
        portal.say(done);
        assert!(comes_to_be(|| DESK.with_borrow(|desk| desk.opening.is_empty())));
    }
}
