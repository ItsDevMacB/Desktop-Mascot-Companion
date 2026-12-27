//! Messages: calls, their answers and signals, and how each of them travels.

use super::value::{path, text, variant, Value};
use super::wire::{pad, Reader};
use std::io;

/// The standard says 128 MB. Nothing that a pet asks for comes anywhere near this.
const LARGEST: usize = 16 * 1024 * 1024;
const LITTLE: u8 = b'l';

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
    /// Nobody is to be started only to answer this.
    pub wakes_nobody: bool,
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

    pub(super) fn write(&self, serial: u32) -> Vec<u8> {
        let mut body = Vec::new();
        let mut signature = String::new();
        for value in &self.body {
            value.sign(&mut signature);
            value.write(&mut body);
        }
        let kind = [Kind::Call, Kind::Reply, Kind::Error, Kind::Signal];
        let kind = kind.iter().position(|it| *it == self.kind).unwrap_or(0) as u8 + 1;
        let is_one_way = self.wants_no_reply || self.kind != Kind::Call;
        let flags = u8::from(is_one_way) | u8::from(self.wakes_nobody) << 1;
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
    pub(super) fn length(data: &[u8]) -> io::Result<Option<usize>> {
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
    pub(super) fn read(data: &[u8]) -> Option<Self> {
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

#[cfg(test)]
mod tests {
    use super::super::value::{table, texts};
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
    }

    #[test]
    fn a_list_of_nothings_does_not_go_on_for_ever() {
        // Four bytes of length, and an empty structure takes up none of them.
        let mut reader = Reader {
            data: &[8, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1],
            at: 0,
            is_little: true,
        };
        assert!(reader.value("a()", 0).is_none());
        let mut reader = Reader { data: &[2, 0, 0, 0, 1, 1, 1, 1], at: 0, is_little: true };
        assert!(reader.value("au", 0).is_none(), "it goes beyond its end");
    }
}
