//! What goes through D-Bus: its types, and how to take them apart without trusting anybody's word.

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
    pub(super) fn sign(&self, out: &mut String) {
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
