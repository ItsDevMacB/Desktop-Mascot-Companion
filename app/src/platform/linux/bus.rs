//! D-Bus, and only as much of it as a pet needs: asking, answering and hearing the news. It is a plain
//! socket, so whoever waits for other things as well can wait for all of them at once (see `fd`).

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::time::{Duration, Instant};

/// The standard says 128 MB. Nothing that a pet asks for comes anywhere near this.
const LARGEST: usize = 16 * 1024 * 1024;
const DEEPEST: u8 = 32;
const LITTLE: u8 = b'l';

// ── Values ───────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    U8(u8),
    Bool(bool),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    F64(f64),
    Text(String),
    Path(String),
    Signature(String),
    Bytes(Vec<u8>),
    /// The signature of what is in it goes first: it may be empty.
    Array(String, Vec<Value>),
    Entry(Box<Value>, Box<Value>),
    Struct(Vec<Value>),
    Variant(Box<Value>),
    /// The place of a file descriptor. This connection never asks for them.
    Fd(u32),
}

pub fn text(it: impl Into<String>) -> Value {
    Value::Text(it.into())
}

pub fn path(it: impl Into<String>) -> Value {
    Value::Path(it.into())
}

pub fn variant(it: Value) -> Value {
    Value::Variant(Box::new(it))
}

pub fn texts<'a>(them: impl IntoIterator<Item = &'a str>) -> Value {
    Value::Array("s".into(), them.into_iter().map(text).collect())
}

/// The table of names and anything that nearly every service takes: a{sv}.
pub fn table<'a>(entries: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
    let entry = |(key, value)| Value::Entry(Box::new(text(key)), Box::new(variant(value)));
    Value::Array("{sv}".into(), entries.into_iter().map(entry).collect())
}

impl Value {
    fn sign(&self, out: &mut String) {
        match self {
            Value::U8(_) => out.push('y'),
            Value::Bool(_) => out.push('b'),
            Value::I16(_) => out.push('n'),
            Value::U16(_) => out.push('q'),
            Value::I32(_) => out.push('i'),
            Value::U32(_) => out.push('u'),
            Value::I64(_) => out.push('x'),
            Value::U64(_) => out.push('t'),
            Value::F64(_) => out.push('d'),
            Value::Text(_) => out.push('s'),
            Value::Path(_) => out.push('o'),
            Value::Signature(_) => out.push('g'),
            Value::Bytes(_) => out.push_str("ay"),
            Value::Variant(_) => out.push('v'),
            Value::Fd(_) => out.push('h'),
            Value::Array(of, _) => {
                out.push('a');
                out.push_str(of);
            }
            Value::Entry(key, value) => {
                out.push('{');
                key.sign(out);
                value.sign(out);
                out.push('}');
            }
            Value::Struct(fields) => {
                out.push('(');
                fields.iter().for_each(|field| field.sign(out));
                out.push(')');
            }
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(it) | Value::Path(it) | Value::Signature(it) => Some(it),
            Value::Variant(it) => it.text(),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<i64> {
        Some(match self {
            Value::U8(it) => (*it).into(),
            Value::Bool(it) => (*it).into(),
            Value::I16(it) => (*it).into(),
            Value::U16(it) => (*it).into(),
            Value::I32(it) => (*it).into(),
            Value::U32(it) => (*it).into(),
            Value::I64(it) => *it,
            Value::U64(it) => (*it).min(i64::MAX as u64) as i64,
            Value::F64(it) => *it as i64,
            Value::Variant(it) => return it.number(),
            _ => return None,
        })
    }

    pub fn real(&self) -> Option<f64> {
        match self {
            Value::F64(it) => Some(*it),
            Value::Variant(it) => it.real(),
            other => other.number().map(|it| it as f64),
        }
    }

    pub fn is_true(&self) -> bool {
        match self {
            Value::Variant(it) => it.is_true(),
            other => *other == Value::Bool(true),
        }
    }

    /// What is in an array or a structure.
    pub fn items(&self) -> &[Value] {
        match self {
            Value::Array(_, items) | Value::Struct(items) => items,
            Value::Variant(it) => it.items(),
            _ => &[],
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.items().iter().filter_map(|item| match item {
            Value::Entry(key, value) => Some((key.text()?, value.bare())),
            _ => None,
        })
    }

    /// What a table has under a name.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.entries().find(|(key, _)| *key == name).map(|(_, value)| value)
    }

    /// Without the wrapping.
    pub fn bare(&self) -> &Value {
        match self {
            Value::Variant(it) => it.bare(),
            other => other,
        }
    }
}

// ── Writing ──────────────────────────────────────────────────────────────────

fn pad(out: &mut Vec<u8>, to: usize) {
    out.resize(out.len().next_multiple_of(to), 0);
}

fn write_text(out: &mut Vec<u8>, it: &str) {
    pad(out, 4);
    // A zero in the middle would get the connection closed.
    let it = it.split('\0').next().unwrap_or_default();
    out.extend((it.len() as u32).to_le_bytes());
    out.extend(it.as_bytes());
    out.push(0);
}

fn align_of(signature: &str) -> usize {
    match signature.as_bytes().first() {
        Some(b'n' | b'q') => 2,
        Some(b'b' | b'i' | b'u' | b'h' | b's' | b'o' | b'a') => 4,
        Some(b'x' | b't' | b'd' | b'(' | b'{') => 8,
        _ => 1,
    }
}

impl Value {
    fn write(&self, out: &mut Vec<u8>) {
        macro_rules! plain {
            ($it:expr, $size:expr) => {{
                pad(out, $size);
                out.extend($it.to_le_bytes());
            }};
        }
        match self {
            Value::U8(it) => out.push(*it),
            Value::Bool(it) => plain!(u32::from(*it), 4),
            Value::I16(it) => plain!(it, 2),
            Value::U16(it) => plain!(it, 2),
            Value::I32(it) => plain!(it, 4),
            Value::U32(it) | Value::Fd(it) => plain!(it, 4),
            Value::I64(it) => plain!(it, 8),
            Value::U64(it) => plain!(it, 8),
            Value::F64(it) => plain!(it, 8),
            Value::Text(it) | Value::Path(it) => write_text(out, it),
            Value::Signature(it) => {
                out.push(it.len() as u8);
                out.extend(it.as_bytes());
                out.push(0);
            }
            Value::Bytes(it) => {
                plain!((it.len() as u32), 4);
                out.extend(it);
            }
            Value::Array(of, items) => {
                pad(out, 4);
                let length_at = out.len();
                out.extend([0; 4]);
                pad(out, align_of(of));
                let start = out.len();
                items.iter().for_each(|item| item.write(out));
                let length = (out.len() - start) as u32;
                out[length_at..length_at + 4].copy_from_slice(&length.to_le_bytes());
            }
            Value::Entry(key, value) => {
                pad(out, 8);
                key.write(out);
                value.write(out);
            }
            Value::Struct(fields) => {
                pad(out, 8);
                fields.iter().for_each(|field| field.write(out));
            }
            Value::Variant(it) => {
                let mut signature = String::new();
                it.sign(&mut signature);
                Value::Signature(signature).write(out);
                it.write(out);
            }
        }
    }
}

// ── Reading ──────────────────────────────────────────────────────────────────

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    is_little: bool,
}

/// Splits a signature after its first whole type.
fn first_type(signature: &str) -> Option<(&str, &str)> {
    let bytes = signature.as_bytes();
    let (mut at, mut depth) = (0, 0usize);
    loop {
        match bytes.get(at)? {
            b'a' => {}
            b'(' | b'{' => depth += 1,
            b')' | b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    break;
                }
            }
            _ if depth == 0 => break,
            _ => {}
        }
        at += 1;
    }
    Some(signature.split_at(at + 1))
}

impl<'a> Reader<'a> {
    fn skip_to(&mut self, multiple: usize) {
        self.at = self.at.next_multiple_of(multiple);
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let taken = self.data.get(self.at..self.at.checked_add(count)?)?;
        self.at += count;
        Some(taken)
    }

    fn u32(&mut self) -> Option<u32> {
        self.skip_to(4);
        let bytes = self.take(4)?.try_into().ok()?;
        Some(if self.is_little { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) })
    }

    fn u16(&mut self) -> Option<u16> {
        self.skip_to(2);
        let bytes = self.take(2)?.try_into().ok()?;
        Some(if self.is_little { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) })
    }

    fn u64(&mut self) -> Option<u64> {
        self.skip_to(8);
        let bytes = self.take(8)?.try_into().ok()?;
        Some(if self.is_little { u64::from_le_bytes(bytes) } else { u64::from_be_bytes(bytes) })
    }

    fn text(&mut self, length: usize) -> Option<String> {
        let text = String::from_utf8_lossy(self.take(length)?).into_owned();
        self.take(1)?;
        Some(text)
    }

    fn all(&mut self, mut signature: &str, depth: u8) -> Option<Vec<Value>> {
        let mut values = Vec::new();
        while !signature.is_empty() {
            let (first, rest) = first_type(signature)?;
            values.push(self.value(first, depth)?);
            signature = rest;
        }
        Some(values)
    }

    /// Reads one value of that type.
    fn value(&mut self, signature: &str, depth: u8) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        Some(match signature.as_bytes().first()? {
            b'y' => Value::U8(self.take(1)?[0]),
            b'b' => Value::Bool(self.u32()? != 0),
            b'n' => Value::I16(self.u16()? as i16),
            b'q' => Value::U16(self.u16()?),
            b'i' => Value::I32(self.u32()? as i32),
            b'u' => Value::U32(self.u32()?),
            b'h' => Value::Fd(self.u32()?),
            b'x' => Value::I64(self.u64()? as i64),
            b't' => Value::U64(self.u64()?),
            b'd' => Value::F64(f64::from_bits(self.u64()?)),
            kind @ (b's' | b'o') => {
                let length = self.u32()? as usize;
                let text = self.text(length)?;
                if *kind == b's' {
                    Value::Text(text)
                } else {
                    Value::Path(text)
                }
            }
            b'g' => {
                let length = self.take(1)?[0] as usize;
                Value::Signature(self.text(length)?)
            }
            b'v' => {
                let length = self.take(1)?[0] as usize;
                let inside = self.text(length)?;
                Value::Variant(Box::new(self.value(&inside, depth + 1)?))
            }
            b'(' => {
                self.skip_to(8);
                Value::Struct(self.all(&signature[1..signature.len() - 1], depth + 1)?)
            }
            b'{' => {
                self.skip_to(8);
                let mut both = self.all(&signature[1..signature.len() - 1], depth + 1)?;
                let (value, key) = (both.pop()?, both.pop()?);
                Value::Entry(Box::new(key), Box::new(value))
            }
            b'a' => {
                let length = self.u32()? as usize;
                let of = &signature[1..];
                self.skip_to(align_of(of));
                let end = self.at.checked_add(length).filter(|end| *end <= self.data.len())?;
                if of == "y" {
                    return Some(Value::Bytes(self.take(length)?.to_vec()));
                }
                let mut items = Vec::new();
                while self.at < end {
                    items.push(self.value(of, depth + 1)?);
                }
                Value::Array(of.into(), items)
            }
            _ => return None,
        })
    }
}

// ── Messages ─────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Call,
    Reply,
    Error,
    Signal,
}

#[derive(Clone, Debug, Default)]
pub struct Message {
    pub kind: Kind,
    pub wants_no_reply: bool,
    pub serial: u32,
    /// The call that this one answers to.
    pub reply_to: u32,
    pub path: String,
    pub interface: String,
    pub member: String,
    pub error: String,
    pub destination: String,
    pub sender: String,
    pub body: Vec<Value>,
}

impl Message {
    pub fn call(to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Self {
        Self {
            destination: to.into(),
            path: path.into(),
            interface: interface.into(),
            member: member.into(),
            body,
            ..Self::default()
        }
    }

    pub fn signal(path: &str, interface: &str, member: &str, body: Vec<Value>) -> Self {
        Self { kind: Kind::Signal, ..Self::call("", path, interface, member, body) }
    }

    /// The answer to this one.
    pub fn reply(&self, body: Vec<Value>) -> Self {
        Self {
            kind: Kind::Reply,
            reply_to: self.serial,
            destination: self.sender.clone(),
            body,
            ..Self::default()
        }
    }

    pub fn refuse(&self, error: &str) -> Self {
        Self {
            kind: Kind::Error,
            reply_to: self.serial,
            destination: self.sender.clone(),
            error: error.into(),
            body: vec![text(error)],
            ..Self::default()
        }
    }

    pub fn is(&self, interface: &str, member: &str) -> bool {
        self.interface == interface && self.member == member
    }

    pub fn arg(&self, i: usize) -> &Value {
        const NOTHING: Value = Value::Bool(false);
        self.body.get(i).unwrap_or(&NOTHING)
    }

    fn write(&self, serial: u32) -> Vec<u8> {
        let mut body = Vec::new();
        let mut signature = String::new();
        for value in &self.body {
            value.sign(&mut signature);
            value.write(&mut body);
        }
        let kind = [Kind::Call, Kind::Reply, Kind::Error, Kind::Signal];
        let kind = kind.iter().position(|it| *it == self.kind).unwrap_or(0) as u8 + 1;
        let flags = u8::from(self.wants_no_reply || self.kind != Kind::Call);
        let mut out = vec![LITTLE, kind, flags, 1];
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(serial.to_le_bytes());
        let field = |code: u8, value: Value| Value::Struct(vec![Value::U8(code), variant(value)]);
        let mut fields = Vec::new();
        for (code, it) in
            [(2, &self.interface), (3, &self.member), (4, &self.error), (6, &self.destination)]
        {
            if !it.is_empty() {
                fields.push(field(code, text(it.as_str())));
            }
        }
        if !self.path.is_empty() {
            fields.push(field(1, path(self.path.as_str())));
        }
        if self.reply_to != 0 {
            fields.push(field(5, Value::U32(self.reply_to)));
        }
        if !signature.is_empty() {
            fields.push(field(8, Value::Signature(signature)));
        }
        Value::Array("(yv)".into(), fields).write(&mut out);
        pad(&mut out, 8);
        out.extend(body);
        out
    }

    /// How long the message that starts there is, once its beginning has come.
    fn length(data: &[u8]) -> io::Result<Option<usize>> {
        let Some(head) = data.get(..16) else { return Ok(None) };
        let is_little = head[0] == LITTLE;
        let mut reader = Reader { data: head, at: 4, is_little };
        let (body, _serial, fields) = (reader.u32(), reader.u32(), reader.u32());
        let length =
            (16 + fields.unwrap_or(0) as usize).next_multiple_of(8) + body.unwrap_or(0) as usize;
        if head[3] != 1 || length > LARGEST {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "this is not D-Bus"));
        }
        Ok(Some(length))
    }

    /// Reads a whole one. None if it makes no sense.
    fn read(data: &[u8]) -> Option<Self> {
        let is_little = data[0] == LITTLE;
        let kind = *[Kind::Call, Kind::Reply, Kind::Error, Kind::Signal]
            .get(usize::from(data[1]).checked_sub(1)?)?;
        let mut reader = Reader { data, at: 8, is_little };
        let mut message = Self {
            kind,
            wants_no_reply: data[2] & 1 != 0,
            serial: reader.u32()?,
            ..Self::default()
        };
        let mut signature = String::new();
        for field in reader.value("a(yv)", 0)?.items() {
            let [Value::U8(code), value] = field.items() else { return None };
            let text = || value.text().unwrap_or_default().to_string();
            match code {
                1 => message.path = text(),
                2 => message.interface = text(),
                3 => message.member = text(),
                4 => message.error = text(),
                5 => message.reply_to = value.number()? as u32,
                6 => message.destination = text(),
                7 => message.sender = text(),
                8 => signature = text(),
                _ => {}
            }
        }
        reader.skip_to(8);
        // What is in it counts from here on.
        let mut body = Reader { data: &data[reader.at.min(data.len())..], at: 0, is_little };
        message.body = body.all(&signature, 0)?;
        Some(message)
    }
}

// ── The connection ───────────────────────────────────────────────────────────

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

const PATIENCE: Duration = Duration::from_secs(5);

impl Bus {
    /// The one of the session.
    pub fn session() -> Result<Self> {
        let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_else(|_| {
            let folder = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
            format!("unix:path={folder}/bus")
        });
        Self::connect(&address)
    }

    /// The one of the whole computer.
    pub fn system() -> Result<Self> {
        let address = std::env::var("DBUS_SYSTEM_BUS_ADDRESS")
            .unwrap_or_else(|_| "unix:path=/run/dbus/system_bus_socket".into());
        Self::connect(&address)
    }

    pub fn connect(address: &str) -> Result<Self> {
        let mut last = io::Error::new(io::ErrorKind::AddrNotAvailable, "no address");
        for socket in sockets(address) {
            match socket.and_then(|socket| UnixStream::connect_addr(&socket)) {
                Ok(stream) => return Self::greet(stream),
                Err(error) => last = error,
            }
        }
        Err(last.into())
    }

    fn greet(mut stream: UnixStream) -> Result<Self> {
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let user = std::fs::metadata("/proc/self")?.uid().to_string();
        let user: String = user.bytes().map(|digit| format!("{digit:02x}")).collect();
        stream.write_all(format!("\0AUTH EXTERNAL {user}\r\n").as_bytes())?;
        let mut answer = Vec::new();
        while !answer.ends_with(b"\r\n") && answer.len() < 512 {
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
                    if since.elapsed() > PATIENCE {
                        return Err(Error::Silent);
                    }
                    wait_for(self.fd(), libc::POLLOUT, PATIENCE)?;
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(self.serial)
    }

    /// Whatever has come, without waiting for it.
    fn receive(&mut self) -> Result<()> {
        let mut chunk = [0; 4096];
        loop {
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
        if self.inbox.is_empty() && self.inbox.capacity() > 64 * 1024 {
            // The cover of a record may come in here. There is no need to keep the room for it.
            self.inbox = Vec::new();
        }
        Ok(())
    }

    /// The next message that has come, if any.
    pub fn next(&mut self) -> Result<Option<Message>> {
        if self.ready.is_empty() {
            self.receive()?;
        }
        Ok(self.ready.pop_front())
    }

    /// Asks and waits for the answer. Whatever comes in the meantime stays for `next`.
    pub fn ask(&mut self, message: &Message, patience: Duration) -> Result<Vec<Value>> {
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
            let left = patience.saturating_sub(since.elapsed());
            if left.is_zero() {
                return Err(Error::Silent);
            }
            wait_for(self.fd(), libc::POLLIN, left)?;
        }
    }

    pub fn call(
        &mut self,
        to: &str,
        path: &str,
        interface: &str,
        member: &str,
        body: Vec<Value>,
    ) -> Result<Vec<Value>> {
        self.ask(&Message::call(to, path, interface, member, body), PATIENCE)
    }

    pub fn ask_daemon(&mut self, member: &str, body: Vec<Value>) -> Result<Vec<Value>> {
        self.call(DAEMON, DAEMON_PATH, DAEMON, member, body)
    }

    /// From now on, whatever fits the rule comes to `next`.
    pub fn listen(&mut self, rule: &str) -> Result<()> {
        self.ask_daemon("AddMatch", vec![text(rule)]).map(|_| ())
    }

    pub fn stop_listening(&mut self, rule: &str) -> Result<()> {
        self.ask_daemon("RemoveMatch", vec![text(rule)]).map(|_| ())
    }

    /// Who has a name right now, if anybody.
    pub fn owner_of(&mut self, name: &str) -> Option<String> {
        let answer = self.ask_daemon("GetNameOwner", vec![text(name)]).ok()?;
        answer.first()?.text().map(Into::into)
    }

    /// Whether somebody has it, or would come if called.
    pub fn is_there(&mut self, name: &str) -> bool {
        self.owner_of(name).is_some()
            || self.ask_daemon("ListActivatableNames", vec![]).is_ok_and(|answer| {
                answer
                    .first()
                    .is_some_and(|names| names.items().iter().any(|it| it.text() == Some(name)))
            })
    }

    /// Takes a name. Says whether it is ours: another one may have it.
    pub fn claim(&mut self, name: &str) -> Result<bool> {
        const DO_NOT_QUEUE: u32 = 4;
        let answer = self.ask_daemon("RequestName", vec![text(name), Value::U32(DO_NOT_QUEUE)])?;
        Ok(matches!(answer.first().and_then(Value::number), Some(1 | 4)))
    }

    pub fn property(&mut self, to: &str, path: &str, interface: &str, name: &str) -> Result<Value> {
        let answer = self.call(to, path, PROPERTIES, "Get", vec![text(interface), text(name)])?;
        let value = answer.into_iter().next();
        Ok(value.map_or(Value::Bool(false), |value| value.bare().clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there_and_back(body: Vec<Value>) -> Vec<Value> {
        let message = Message::call("a.b", "/c", "d.e", "F", body);
        let data = message.write(7);
        assert_eq!(Message::length(&data).unwrap(), Some(data.len()));
        let read = Message::read(&data).expect("it is whole");
        assert_eq!((read.serial, read.kind), (7, Kind::Call));
        assert_eq!((read.path.as_str(), read.member.as_str()), ("/c", "F"));
        read.body
    }

    #[test]
    fn what_is_written_is_what_is_read() {
        let body = vec![
            Value::U8(1),
            Value::U64(u64::MAX),
            Value::Bool(true),
            Value::F64(-0.5),
            text("¿Qué?"),
            path("/a/b"),
            Value::Bytes(vec![1, 2, 3]),
            texts(["one", "two"]),
            table([("a", Value::I32(-1)), ("b", table([("c", text("d"))]))]),
            Value::Array("(iu)".into(), vec![]),
            Value::Struct(vec![Value::I16(-2), Value::U16(3), Value::I64(-4)]),
        ];
        assert_eq!(there_and_back(body.clone()), body);
    }

    #[test]
    fn half_a_message_or_nonsense_is_not_one() {
        let data = Message::signal("/a", "b.c", "D", vec![table([("e", text("f"))])]).write(1);
        for length in 16..data.len() {
            assert!(Message::read(&data[..length]).is_none(), "{length} bytes");
        }
        assert!(Message::length(&data[..15]).unwrap().is_none());
        assert!(Message::length(b"HTTP/1.1 400 Bad Request").is_err());
        assert!(first_type("a{s").is_none() && first_type("a").is_none());
    }

    #[test]
    fn a_signature_is_split_type_by_type() {
        assert_eq!(first_type("a{sv}as"), Some(("a{sv}", "as")));
        assert_eq!(first_type("(i(ss))u"), Some(("(i(ss))", "u")));
        assert_eq!(first_type("su"), Some(("s", "u")));
    }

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
}
