//! Values as they travel, byte by byte. Whatever comes may be nonsense: then there is no value.

use super::value::Value;

/// How many things may be inside of each other.
const DEEPEST: u8 = 32;

// ── Writing ──────────────────────────────────────────────────────────────────

pub(super) fn pad(out: &mut Vec<u8>, to: usize) {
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
    pub(super) fn write(&self, out: &mut Vec<u8>) {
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

pub(super) struct Reader<'a> {
    pub data: &'a [u8],
    pub at: usize,
    pub is_little: bool,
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
    pub fn skip_to(&mut self, multiple: usize) {
        self.at = self.at.next_multiple_of(multiple);
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let taken = self.data.get(self.at..self.at.checked_add(count)?)?;
        self.at += count;
        Some(taken)
    }

    pub fn u32(&mut self) -> Option<u32> {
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

    pub fn all(&mut self, mut signature: &str, depth: u8) -> Option<Vec<Value>> {
        let mut values = Vec::new();
        while !signature.is_empty() {
            let (first, rest) = first_type(signature)?;
            values.push(self.value(first, depth)?);
            signature = rest;
        }
        Some(values)
    }

    /// Reads one value of that type.
    pub fn value(&mut self, signature: &str, depth: u8) -> Option<Value> {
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
            b'a' => self.array(&signature[1..], depth + 1)?,
            _ => return None,
        })
    }

    fn array(&mut self, of: &str, depth: u8) -> Option<Value> {
        let length = self.u32()? as usize;
        self.skip_to(align_of(of));
        let end = self.at.checked_add(length).filter(|end| *end <= self.data.len())?;
        if of == "y" {
            return Some(Value::Bytes(self.take(length)?.to_vec()));
        }
        let mut items = Vec::new();
        while self.at < end {
            let before = self.at;
            items.push(self.value(of, depth)?);
            if self.at == before {
                // Things that take up no room would never come to an end.
                return None;
            }
        }
        (self.at == end).then(|| Value::Array(of.into(), items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_is_split_type_by_type() {
        assert_eq!(first_type("a{sv}as"), Some(("a{sv}", "as")));
        assert_eq!(first_type("(i(ss))u"), Some(("(i(ss))", "u")));
        assert_eq!(first_type("su"), Some(("s", "u")));
        assert!(first_type("a{s").is_none() && first_type("a").is_none());
    }
}
