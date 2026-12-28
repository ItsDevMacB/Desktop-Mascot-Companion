//! One at a time: finds the one that is already running, passes orders on to it, and takes its place if it is
//! older.
//!
//! The one running listens on a socket of the session. Whoever connects is greeted with a line that says
//! "desk-buddy VERSION PID", may send one order, in a line, and is told "ok".

use super::{desk, folders, install, processes};
use crate::event::Event;
use crate::release::Version;
use rustix::fs::{flock, FlockOperation};
use rustix::net::sockopt::socket_peercred;
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SOCKET: &str = "desk-buddy.sock";
const LOCK: &str = "desk-buddy.lock";
const GREETING: &str = "desk-buddy ";
const DONE: &str = "ok";
/// The longest order, in bytes, without the end of its line.
const LONGEST_ORDER: usize = 512;
/// The longest greeting or answer that is listened to, in bytes.
const LONGEST_REPLY: u64 = 64;
/// How long the one that is running gets to answer: it may be busy.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long a visitor gets to say its order, and how many of them are listened to at once.
const VISIT: Duration = Duration::from_secs(2);
const CROWD: usize = 8;
/// How long the one that is starting before this one gets, and the older one to leave.
const TURN: Duration = Duration::from_secs(10);
const GOODBYE: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_millis(20);

/// The one that is already running.
#[derive(Clone, Copy)]
pub struct Other {
    /// Nothing if it did not say it.
    version: Option<Version>,
    pid: u32,
}

/// Held by the one that is starting, until the next one can find it. The lock goes with the file.
pub struct Turn {
    _lock: File,
}

impl Turn {
    pub fn wait() -> Option<Self> {
        // The first thing that is run here: see `install::program`.
        install::program();
        Self::at(&folders::runtime_folder()?.join(LOCK), TURN)
    }

    fn at(path: &Path, patience: Duration) -> Option<Self> {
        let how =
            OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(path);
        let file = match how {
            Ok(file) => file,
            Err(error) => {
                crate::log(&format!("no lock for starting: {error}"));
                return None;
            }
        };
        let deadline = Instant::now() + patience;
        while let Err(error) = flock(&file, FlockOperation::NonBlockingLockExclusive) {
            if Instant::now() >= deadline {
                crate::log(&format!("another one does not finish starting: {error}"));
                return None;
            }
            std::thread::sleep(LOOK);
        }
        Some(Self { _lock: file })
    }
}

/// Whether the other end of it is a program of yours.
fn is_yours(stream: &UnixStream) -> bool {
    socket_peercred(stream).is_ok_and(|it| it.uid == rustix::process::getuid())
}

// ── Answering ────────────────────────────────────────────────────────────────

/// Somebody who has connected and has not said everything yet.
struct Visitor {
    stream: UnixStream,
    heard: Vec<u8>,
    until: Instant,
}

enum Visit {
    Waiting,
    Said(String),
    /// It left, or what it says is no order.
    Over,
}

/// The order in what has been heard, once the whole line is there.
fn order_in(heard: &[u8]) -> Visit {
    let Some(end) = heard.iter().position(|it| *it == b'\n') else {
        return if heard.len() > LONGEST_ORDER { Visit::Over } else { Visit::Waiting };
    };
    match std::str::from_utf8(&heard[..end]) {
        Ok(order) if end <= LONGEST_ORDER => Visit::Said(order.to_string()),
        _ => Visit::Over,
    }
}

impl Visitor {
    fn greet(stream: UnixStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        let version = env!("CARGO_PKG_VERSION");
        let greeting = format!("{GREETING}{version} {}\n", std::process::id());
        (&stream).write_all(greeting.as_bytes())?;
        Ok(Self { stream, heard: Vec::new(), until: Instant::now() + VISIT })
    }

    /// Takes in what there is, without waiting for more.
    fn hear(&mut self) -> Visit {
        let mut piece = [0; LONGEST_ORDER + 1];
        loop {
            match self.stream.read(&mut piece) {
                Ok(0) => return Visit::Over,
                Ok(length) => self.heard.extend_from_slice(&piece[..length]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Visit::Waiting,
                Err(_) => return Visit::Over,
            }
            match order_in(&self.heard) {
                Visit::Waiting => {}
                done => return done,
            }
        }
    }

    fn thank(&self) {
        // It may not be there to hear it any more, and the order has been taken all the same.
        let _ = (&self.stream).write_all(format!("{DONE}\n").as_bytes());
    }
}

/// Where the next ones knock.
struct Door {
    listener: UnixListener,
    visitors: Vec<Visitor>,
}

impl Door {
    /// Whoever had it before is gone: there is one at a time.
    fn open(path: &Path) -> io::Result<Self> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = UnixListener::bind(path)?;
        listener.set_nonblocking(true)?;
        Ok(Self { listener, visitors: Vec::new() })
    }

    fn fds(&self) -> Vec<RawFd> {
        let visitors = self.visitors.iter().map(|it| it.stream.as_raw_fd());
        std::iter::once(self.listener.as_raw_fd()).chain(visitors).collect()
    }

    fn let_in(&mut self) {
        loop {
            let stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                Err(error) => return crate::log(&format!("nobody can get in: {error}")),
            };
            if !is_yours(&stream) {
                continue;
            }
            // A crowd that says nothing does not keep the others out.
            if self.visitors.len() >= CROWD {
                self.visitors.remove(0);
            }
            // One that has left already is nothing to tell about.
            self.visitors.extend(Visitor::greet(stream).ok());
        }
    }

    /// Takes in whoever has come and gives the orders that are complete. It never waits.
    fn mind(&mut self) -> Vec<String> {
        self.let_in();
        let mut orders = Vec::new();
        self.visitors.retain_mut(|visitor| match visitor.hear() {
            Visit::Waiting => Instant::now() < visitor.until,
            Visit::Said(order) => {
                visitor.thank();
                orders.push(order);
                false
            }
            Visit::Over => false,
        });
        orders
    }
}

thread_local! {
    static DOOR: RefCell<Option<Door>> = const { RefCell::new(None) };
}

fn socket() -> Option<PathBuf> {
    Some(folders::runtime_folder()?.join(SOCKET))
}

/// From now on the next one finds this one.
pub(super) fn answer() {
    install::program();
    let Some(path) = socket() else { return };
    match Door::open(&path) {
        Ok(door) => DOOR.set(Some(door)),
        Err(error) => crate::log(&format!("the next one will not find this one: {error}")),
    }
}

/// What to wait for.
pub(super) fn fds() -> Vec<RawFd> {
    DOOR.with_borrow(|door| door.as_ref().map_or_else(Vec::new, Door::fds))
}

/// Takes in the orders that others have passed on.
pub(super) fn mind() {
    let orders = DOOR.with_borrow_mut(|door| door.as_mut().map_or_else(Vec::new, Door::mind));
    for order in orders {
        desk::tell(Event::Order(order));
    }
}

// ── Asking ───────────────────────────────────────────────────────────────────

fn read_reply(stream: &UnixStream) -> Option<String> {
    let mut reply = String::new();
    BufReader::new(stream.take(LONGEST_REPLY)).read_line(&mut reply).ok()?;
    reply.strip_suffix('\n').map(String::from)
}

/// The version in a greeting.
fn version_in(greeting: &str) -> Option<Version> {
    let (version, _) = greeting.strip_prefix(GREETING)?.split_once(' ')?;
    Version::parse(version)
}

/// Connects to whoever listens there, and hears its greeting. A socket that nobody answers is what one that
/// did not say goodbye leaves behind, and it is removed.
fn knock(path: &Path) -> Option<(UnixStream, Other)> {
    let stream = match UnixStream::connect(path) {
        Ok(stream) => stream,
        Err(error) if error.kind() == ErrorKind::ConnectionRefused => {
            let _ = std::fs::remove_file(path);
            return None;
        }
        Err(error) if error.kind() == ErrorKind::NotFound => return None,
        Err(error) => {
            crate::log(&format!("it cannot ask whether there is another one: {error}"));
            return None;
        }
    };
    let who = socket_peercred(&stream).ok().filter(|it| it.uid == rustix::process::getuid())?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    stream.set_write_timeout(Some(PATIENCE)).ok()?;
    // One that is stuck says nothing, and it is there all the same.
    let version = read_reply(&stream).and_then(|greeting| version_in(&greeting));
    let pid = who.pid.as_raw_nonzero().get().unsigned_abs();
    Some((stream, Other { version, pid }))
}

fn send(path: &Path, order: &str) -> bool {
    if order.len() > LONGEST_ORDER || order.contains('\n') {
        return false;
    }
    let Some((mut stream, other)) = knock(path) else { return false };
    other.version.is_some()
        && stream.write_all(format!("{order}\n").as_bytes()).is_ok()
        && read_reply(&stream).is_some_and(|reply| reply == DONE)
}

/// Sends an older one away and waits until its process has ended.
fn make_way(path: &Path, other: Other, patience: Duration) -> bool {
    if other.version.is_none_or(|it| it >= Version::own()) {
        return false;
    }
    let Some(born) = processes::start_of(other.pid) else { return true };
    let deadline = Instant::now() + patience;
    let is_told = send(path, "quit");
    while is_told && processes::start_of(other.pid) == Some(born) && Instant::now() < deadline {
        std::thread::sleep(LOOK);
    }
    let has_left = processes::start_of(other.pid) != Some(born);
    if !has_left {
        crate::log("an older version is running and does not leave");
    }
    has_left
}

/// The one that is already running, if there is one.
pub fn running() -> Option<Other> {
    knock(&socket()?).map(|(_, other)| other)
}

/// Passes an order on to the one that is already running. Says whether it has got it.
pub fn pass_on(_other: Other, order: &str) -> bool {
    socket().is_some_and(|path| send(&path, order))
}

/// If the one that is running is an older version, sends it away and says that its place is free.
pub fn takes_over(other: Other) -> bool {
    socket().is_some_and(|path| make_way(&path, other, GOODBYE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::JoinHandle;

    /// A folder of its own, which goes away with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = format!("desk-buddy-only-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// One that is running: minds its door until it is stopped, and then says what it was told.
    struct Running {
        is_over: Arc<AtomicBool>,
        thread: JoinHandle<Vec<String>>,
    }

    impl Running {
        fn at(path: &Path) -> Self {
            let mut door = Door::open(path).unwrap();
            let is_over = Arc::new(AtomicBool::new(false));
            let stop = is_over.clone();
            let thread = std::thread::spawn(move || {
                let mut orders = Vec::new();
                while !stop.load(Ordering::Relaxed) {
                    orders.extend(door.mind());
                    std::thread::sleep(Duration::from_millis(2));
                }
                orders
            });
            Self { is_over, thread }
        }

        fn stop(self) -> Vec<String> {
            self.is_over.store(true, Ordering::Relaxed);
            self.thread.join().unwrap()
        }
    }

    #[test]
    fn finds_the_one_that_is_running_and_passes_orders_on_to_it() {
        let folder = Folder::new("orders");
        let path = folder.0.join(SOCKET);
        assert!(knock(&path).is_none(), "nobody yet");
        let running = Running::at(&path);
        let (_, other) = knock(&path).expect("it is there");
        assert_eq!((other.version, other.pid), (Some(Version::own()), std::process::id()));
        assert!(send(&path, "trick cook"));
        assert!(send(&path, ""));
        assert!(send(&path, &"x".repeat(LONGEST_ORDER)));
        assert!(!send(&path, &"x".repeat(LONGEST_ORDER + 1)));
        assert!(!send(&path, "two\nlines"));
        let orders = running.stop();
        assert_eq!(orders, ["trick cook".into(), String::new(), "x".repeat(LONGEST_ORDER)]);
    }

    #[test]
    fn what_is_left_behind_by_one_that_is_gone_is_removed() {
        let folder = Folder::new("stale");
        let path = folder.0.join(SOCKET);
        drop(UnixListener::bind(&path).unwrap());
        assert!(path.exists() && knock(&path).is_none() && !path.exists());
    }

    #[test]
    fn whoever_says_nothing_or_too_much_holds_nobody_up() {
        let folder = Folder::new("rude");
        let path = folder.0.join(SOCKET);
        let mut door = Door::open(&path).unwrap();
        let silent: Vec<UnixStream> =
            (0..CROWD + 3).map(|_| UnixStream::connect(&path).unwrap()).collect();
        let start = Instant::now();
        assert!(door.mind().is_empty());
        assert!(start.elapsed() < Duration::from_millis(500), "it never waits");
        assert_eq!(door.visitors.len(), CROWD);
        let mut chatty = UnixStream::connect(&path).unwrap();
        chatty.write_all(&[b'x'; LONGEST_ORDER * 3]).unwrap();
        let mut garbled = UnixStream::connect(&path).unwrap();
        garbled.write_all(b"\xff\xfe\n").unwrap();
        let mut polite = UnixStream::connect(&path).unwrap();
        polite.write_all(b"hide\n").unwrap();
        assert_eq!(door.mind(), ["hide"]);
        assert!(door.visitors.len() < CROWD, "the chatty ones are out");
        door.visitors.iter_mut().for_each(|it| it.until = Instant::now());
        assert!(door.mind().is_empty() && door.visitors.is_empty(), "their time is up");
        drop(silent);
    }

    #[test]
    fn an_order_may_come_in_pieces() {
        let folder = Folder::new("pieces");
        let path = folder.0.join(SOCKET);
        let mut door = Door::open(&path).unwrap();
        let mut slow = UnixStream::connect(&path).unwrap();
        slow.write_all(b"trick ").unwrap();
        assert!(door.mind().is_empty());
        assert_eq!(door.fds().len(), 2, "it waits for the rest");
        slow.write_all(b"wave\n").unwrap();
        assert_eq!(door.mind(), ["trick wave"]);
        assert_eq!(door.fds().len(), 1);
    }

    #[test]
    fn only_one_has_the_turn() {
        let folder = Folder::new("turn");
        let path = folder.0.join(LOCK);
        let short = Duration::from_millis(100);
        let first = Turn::at(&path, short);
        assert!(first.is_some() && Turn::at(&path, short).is_none());
        let waiting =
            std::thread::spawn(move || Turn::at(&path, Duration::from_secs(10)).is_some());
        std::thread::sleep(short);
        drop(first);
        assert!(waiting.join().unwrap(), "its turn comes when the first one is done");
    }

    #[test]
    fn an_older_one_makes_way_and_no_other() {
        let folder = Folder::new("older");
        let path = folder.0.join(SOCKET);
        let running = Running::at(&path);
        // The process of the older one is another one, which ends when it has been told to.
        let mut older = Command::new("sleep").arg("60").spawn().unwrap();
        let old = Other { version: Version::parse("0.0.1"), pid: older.id() };
        assert!(!make_way(&path, old, Duration::from_millis(200)), "it does not leave");
        for version in [Some(Version::own()), Version::parse("99.0.0"), None] {
            assert!(!make_way(&path, Other { version, ..old }, GOODBYE));
        }
        let leaving = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            older.kill().unwrap();
            older
        });
        assert!(make_way(&path, old, GOODBYE));
        leaving.join().unwrap().wait().unwrap();
        assert!(make_way(&path, old, GOODBYE), "already gone");
        assert_eq!(running.stop(), ["quit", "quit"]);
    }

    #[test]
    fn reads_the_version_in_a_greeting() {
        assert_eq!(version_in("desk-buddy 1.2.3 456"), Version::parse("1.2.3"));
        for odd in ["desk-buddy 1.2.3", "other 1.2.3 4", "desk-buddy new 4", ""] {
            assert_eq!(version_in(odd), None, "{odd}");
        }
    }
}
