//! D-Bus, and only as much of it as a pet needs: asking, answering and hearing the news. It is a plain
//! socket, so whoever waits for other things as well can wait for all of them at once (see `fd`).

mod message;
pub mod session;
#[cfg(test)]
pub mod testing;
mod value;
mod wire;

pub use message::{Kind, Message};
pub use value::{path, table, text, texts, variant, Value};

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Error {
    /// The connection is of no use any more.
    Broken(io::Error),
    /// The other one says no: the name of the error and what it says.
    Refused(String, String),
    /// It takes too long.
    Silent,
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Broken(error) => write!(out, "{error}"),
            Error::Refused(name, why) => write!(out, "{name}: {why}"),
            Error::Silent => write!(out, "no answer"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Error::Broken(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub struct Bus {
    stream: UnixStream,
    /// What has come and does not make a whole message yet.
    inbox: Vec<u8>,
    ready: VecDeque<Message>,
    serial: u32,
    /// For how long it waits for an answer.
    patience: Duration,
    /// Ours in the bus: ":1.42".
    pub name: String,
}

pub const DAEMON: &str = "org.freedesktop.DBus";
const DAEMON_PATH: &str = "/org/freedesktop/DBus";
pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// Sockets that an address names, in order: "unix:path=/run/user/1000/bus;unix:abstract=x,guid=y".
fn sockets(address: &str) -> impl Iterator<Item = io::Result<SocketAddr>> + '_ {
    address.split(';').filter_map(|one| {
        let (kind, about) = one.split_once(':')?;
        let about = about.split(',').filter_map(|pair| pair.split_once('='));
        (kind == "unix").then_some(about)?.find_map(|(key, value)| match key {
            "path" => Some(SocketAddr::from_pathname(unescape(value))),
            "abstract" => Some(SocketAddr::from_abstract_name(unescape(value))),
            _ => None,
        })
    })
}

/// "%20" is a space.
fn unescape(text: &str) -> String {
    let mut parts = text.split('%');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        match part.get(..2).and_then(|code| u8::from_str_radix(code, 16).ok()) {
            Some(byte) => {
                bytes.push(byte);
                bytes.extend(&part.as_bytes()[2..]);
            }
            None => {
                bytes.push(b'%');
                bytes.extend(part.as_bytes());
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Waits until there is something to read or room to write. Says whether there is.
pub fn wait_for(fd: RawFd, events: i16, patience: Duration) -> io::Result<bool> {
    let mut one = libc::pollfd { fd, events, revents: 0 };
    // SAFETY: it is one, and it is ours for as long as the call lasts.
    let count = unsafe { libc::poll(&mut one, 1, patience.as_millis().min(60_000) as i32) };
    match count {
        -1 => match io::Error::last_os_error() {
            error if error.kind() == io::ErrorKind::Interrupted => Ok(false),
            error => Err(error),
        },
        count => Ok(count > 0),
    }
}

/// The most that is read in one go: whoever talks without a rest does not keep it from anything else.
const MOUTHFUL: usize = 1024 * 1024;
/// The most room that is kept between one message and the next.
const ROOM: usize = 64 * 1024;

impl Bus {
    /// The one of the session. No answer will be waited for longer than `patience`.
    pub fn session(patience: Duration) -> Result<Self> {
        let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_else(|_| {
            let folder = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
            format!("unix:path={folder}/bus")
        });
        Self::connect(&address, patience)
    }

    pub fn connect(address: &str, patience: Duration) -> Result<Self> {
        let mut last = io::Error::new(io::ErrorKind::AddrNotAvailable, "no address");
        for socket in sockets(address) {
            match socket.and_then(|socket| UnixStream::connect_addr(&socket)) {
                Ok(stream) => return Self::greet(stream, patience),
                Err(error) => last = error,
            }
        }
        Err(last.into())
    }

    fn greet(mut stream: UnixStream, patience: Duration) -> Result<Self> {
        let since = Instant::now();
        stream.set_read_timeout(Some(patience))?;
        stream.set_write_timeout(Some(patience))?;
        let user = std::fs::metadata("/proc/self")?.uid().to_string();
        let user: String = user.bytes().map(|digit| format!("{digit:02x}")).collect();
        stream.write_all(format!("\0AUTH EXTERNAL {user}\r\n").as_bytes())?;
        let mut answer = Vec::new();
        while !answer.ends_with(b"\r\n") && answer.len() < 512 {
            if since.elapsed() > patience {
                return Err(Error::Silent);
            }
            let mut byte = [0];
            stream.read_exact(&mut byte)?;
            answer.push(byte[0]);
        }
        if !answer.starts_with(b"OK ") {
            let why = String::from_utf8_lossy(&answer).trim().to_string();
            return Err(Error::Refused("auth".into(), why));
        }
        stream.write_all(b"BEGIN\r\n")?;
        stream.set_nonblocking(true)?;
        let mut bus = Self {
            stream,
            inbox: Vec::new(),
            ready: VecDeque::new(),
            serial: 0,
            patience,
            name: String::new(),
        };
        let hello = bus.ask_daemon("Hello", vec![])?;
        bus.name = hello.first().and_then(Value::text).unwrap_or_default().to_string();
        Ok(bus)
    }

    /// To wait for it along with other things. Before waiting, there must be nothing left in `next`.
    pub fn fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }

    /// Sends it and says its number, which will be the `reply_to` of the answer.
    pub fn send(&mut self, message: &Message) -> Result<u32> {
        self.serial = self.serial.checked_add(1).unwrap_or(1);
        let data = message.write(self.serial);
        let (mut rest, since) = (&data[..], Instant::now());
        while !rest.is_empty() {
            match self.stream.write(rest) {
                Ok(count) => rest = &rest[count..],
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    let left = self.patience.saturating_sub(since.elapsed());
                    if left.is_zero() {
                        // Half of it may have gone out: nothing that is said after that makes sense.
                        return Err(io::Error::from(io::ErrorKind::TimedOut).into());
                    }
                    wait_for(self.fd(), libc::POLLOUT, left)?;
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(self.serial)
    }

    /// Whatever has come, without waiting for it.
    fn receive(&mut self) -> Result<()> {
        let mut chunk = [0; 4096];
        let full = self.inbox.len() + MOUTHFUL;
        while self.inbox.len() < full {
            match self.stream.read(&mut chunk) {
                Ok(0) => {
                    return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
                }
                Ok(count) => self.inbox.extend(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error.into()),
            }
        }
        let mut at = 0;
        while let Some(length) = Message::length(&self.inbox[at..])? {
            let Some(data) = self.inbox.get(at..at + length) else { break };
            self.ready.extend(Message::read(data));
            at += length;
        }
        self.inbox.drain(..at);
        if self.inbox.is_empty() && self.inbox.capacity() > ROOM {
            // The cover of a record may come in here. There is no need to keep the room for it.
            self.inbox = Vec::new();
        }
        Ok(())
    }

    /// Whether something has already been read and is waiting for `next`.
    pub fn has_more(&self) -> bool {
        !self.ready.is_empty()
    }

    /// The next message that has come, if any.
    pub fn next(&mut self) -> Result<Option<Message>> {
        if self.ready.is_empty() {
            self.receive()?;
        }
        Ok(self.ready.pop_front())
    }

    /// Asks and waits for the answer. Whatever comes in the meantime stays for `next`.
    pub fn ask(&mut self, message: &Message) -> Result<Vec<Value>> {
        let serial = self.send(message)?;
        let since = Instant::now();
        loop {
            self.receive()?;
            let is_it = |it: &Message| it.reply_to == serial && it.kind != Kind::Signal;
            if let Some(answer) =
                self.ready.iter().position(is_it).and_then(|at| self.ready.remove(at))
            {
                if answer.kind == Kind::Error {
                    let why = answer.arg(0).text().unwrap_or_default().to_string();
                    return Err(Error::Refused(answer.error, why));
                }
                return Ok(answer.body);
            }
            let left = self.patience.saturating_sub(since.elapsed());
            if left.is_zero() {
                return Err(Error::Silent);
            }
            wait_for(self.fd(), libc::POLLIN, left)?;
        }
    }

    pub fn ask_daemon(&mut self, member: &str, body: Vec<Value>) -> Result<Vec<Value>> {
        self.ask(&Message::call(DAEMON, DAEMON_PATH, DAEMON, member, body))
    }

    /// From now on, whatever fits the rule comes to `next`.
    pub fn listen(&mut self, rule: &str) -> Result<()> {
        self.ask_daemon("AddMatch", vec![text(rule)]).map(|_| ())
    }

    /// Who has a name right now, if anybody.
    pub fn owner_of(&mut self, name: &str) -> Result<Option<String>> {
        match self.ask_daemon("GetNameOwner", vec![text(name)]) {
            Ok(answer) => Ok(answer.first().and_then(Value::text).map(Into::into)),
            Err(Error::Refused(..)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Takes a name. Says whether it is ours: another one may have it.
    pub fn claim(&mut self, name: &str) -> Result<bool> {
        const DO_NOT_QUEUE: u32 = 4;
        let answer = self.ask_daemon("RequestName", vec![text(name), Value::U32(DO_NOT_QUEUE)])?;
        Ok(matches!(answer.first().and_then(Value::number), Some(1 | 4)))
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Daemon;
    use super::*;

    #[test]
    fn finds_the_socket_in_an_address() {
        let of = |address| sockets(address).map(|it| it.unwrap()).collect::<Vec<_>>();
        assert_eq!(
            of("unix:path=/run/user/1000/bus")[0].as_pathname().unwrap().to_str(),
            Some("/run/user/1000/bus")
        );
        assert_eq!(
            of("tcp:host=a;unix:abstract=/tmp/dbus-x,guid=1")[0].as_abstract_name(),
            Some(&b"/tmp/dbus-x"[..])
        );
        assert_eq!(unescape("/a%20b%2"), "/a b%2");
    }

    #[test]
    fn talks_to_a_real_daemon() {
        let Some(daemon) = Daemon::start() else { return };
        let (mut one, mut other) = (daemon.connect(), daemon.connect());
        assert!(one.claim("a.b").unwrap() && !other.claim("a.b").unwrap());
        assert_eq!(other.owner_of("a.b").unwrap().as_ref(), Some(&one.name));
        assert_eq!(other.owner_of("c.d").unwrap(), None);
        one.listen("type='signal',interface='e.f'").unwrap();
        let large = "x".repeat(3 * MOUTHFUL);
        other.send(&Message::signal("/", "e.f", "G", vec![text(large.as_str())])).unwrap();
        let heard = loop {
            if let Some(message) = one.next().unwrap().filter(|it| it.is("e.f", "G")) {
                break message;
            }
            wait_for(one.fd(), libc::POLLIN, Duration::from_secs(5)).unwrap();
        };
        assert_eq!(heard.arg(0).text().map(str::len), Some(large.len()));
    }

    #[test]
    fn does_not_wait_for_ever() {
        let Some(daemon) = Daemon::start() else { return };
        let (mut one, mut mute) = (daemon.connect(), daemon.connect());
        assert!(mute.claim("a.b").unwrap());
        one.patience = Duration::from_millis(50);
        let since = Instant::now();
        assert!(matches!(
            one.ask(&Message::call("a.b", "/", "c.d", "E", vec![])),
            Err(Error::Silent)
        ));
        assert!(since.elapsed() < Duration::from_secs(2));
    }
}
