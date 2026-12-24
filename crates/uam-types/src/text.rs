// SPDX-License-Identifier: MIT

//! The text form of the data between the parts of the compiler: nested lists in parentheses.
//!
//! An item is an atom (`vec4`, `$12`, `location=3`), a string in quotes or a list. The writer puts
//! statements on lines of their own, so two files can be compared line by line.

use std::fmt::{self, Display, Write as _};

/// Builds a text of nested lists.
#[derive(Default)]
pub struct Writer {
    pub out: String,
    pub depth: usize,
    /// An item was written on this level, so the next one needs a space.
    spaced: bool,
}

impl Writer {
    pub fn new(depth: usize) -> Self {
        Self {
            depth,
            ..Self::default()
        }
    }

    fn space(&mut self) {
        if self.spaced {
            self.out.push(' ');
        }
        self.spaced = true;
    }

    pub fn atom(&mut self, atom: impl Display) -> &mut Self {
        self.space();
        // Writing to a string does not fail.
        let _ = write!(self.out, "{atom}");
        self
    }

    /// Writes a string in quotes, `nil` if there is none.
    pub fn string_or_nil(&mut self, text: Option<&str>) -> &mut Self {
        match text {
            Some(text) => self.string(text),
            None => self.atom("nil"),
        }
    }

    pub fn string(&mut self, text: &str) -> &mut Self {
        self.space();
        self.out.push('"');
        for byte in text.bytes() {
            match byte {
                b'"' | b'\\' => {
                    self.out.push('\\');
                    self.out.push(char::from(byte));
                }
                b'\n' => self.out.push_str("\\n"),
                32..=126 => self.out.push(char::from(byte)),
                _ => {
                    let _ = write!(self.out, "\\x{byte:02x}");
                }
            }
        }
        self.out.push('"');
        self
    }

    /// Starts a list with the name `kind`.
    pub fn open(&mut self, kind: impl Display) -> &mut Self {
        self.space();
        let _ = write!(self.out, "({kind}");
        self
    }

    pub fn close(&mut self) -> &mut Self {
        self.out.push(')');
        self.spaced = true;
        self
    }

    /// Continues on a new line, indented by the depth.
    pub fn line(&mut self) -> &mut Self {
        self.out.push('\n');
        self.out.extend(std::iter::repeat_n(' ', self.depth));
        self.spaced = false;
        self
    }

    /// Writes `key=value` unless the value is 0.
    pub fn attr(&mut self, key: &str, value: impl Into<i64>) -> &mut Self {
        self.attr_unless(key, value, 0)
    }

    pub fn attr_unless(&mut self, key: &str, value: impl Into<i64>, default: i64) -> &mut Self {
        let value = value.into();
        if value != default {
            self.atom(format_args!("{key}={value}"));
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl Error {
    pub fn new(message: impl Display) -> Self {
        Self(message.to_string())
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// One item of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item<'a> {
    Atom(&'a str),
    String(String),
    List(List<'a>),
}

/// A list. The first atom behind the parenthesis is its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List<'a> {
    pub kind: &'a str,
    pub items: Vec<Item<'a>>,
}

impl<'a> Item<'a> {
    pub fn atom(&self) -> Result<&'a str> {
        match self {
            Self::Atom(atom) => Ok(atom),
            other => Err(Error::new(format_args!(
                "expected an atom, found {other:?}"
            ))),
        }
    }

    pub fn list(&self) -> Result<&List<'a>> {
        match self {
            Self::List(list) => Ok(list),
            other => Err(Error::new(format_args!("expected a list, found {other:?}"))),
        }
    }

    pub fn string(&self) -> Result<&str> {
        match self {
            Self::String(text) => Ok(text),
            other => Err(Error::new(format_args!(
                "expected a string, found {other:?}"
            ))),
        }
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Self::Atom("nil"))
    }

    /// The item without `nil`, which stands for something that is not there.
    pub fn some(&self) -> Option<&Self> {
        (!self.is_nil()).then_some(self)
    }
}

impl<'a> List<'a> {
    pub fn get(&self, index: usize) -> Result<&Item<'a>> {
        self.items
            .get(index)
            .ok_or_else(|| Error::new(format_args!("({}) has no item {index}", self.kind)))
    }

    /// The first list of this kind inside.
    pub fn find(&self, kind: &str) -> Option<&List<'a>> {
        self.lists().find(|l| l.kind == kind)
    }

    pub fn expect(&self, kind: &str) -> Result<&List<'a>> {
        self.find(kind)
            .ok_or_else(|| Error::new(format_args!("({}) has no ({kind})", self.kind)))
    }

    pub fn lists(&self) -> impl Iterator<Item = &List<'a>> {
        self.items.iter().filter_map(|i| match i {
            Item::List(list) => Some(list),
            _ => None,
        })
    }

    pub fn atoms(&self) -> impl Iterator<Item = &'a str> {
        self.items.iter().filter_map(|i| match i {
            Item::Atom(atom) => Some(*atom),
            _ => None,
        })
    }

    /// The text behind `key=`.
    pub fn text(&self, key: &str) -> Option<&'a str> {
        self.atoms()
            .find_map(|a| a.strip_prefix(key)?.strip_prefix('='))
    }

    /// The number behind `key=`, `default` if it is not there.
    pub fn attr<T: std::str::FromStr>(&self, key: &str, default: T) -> Result<T> {
        self.text(key).map_or(Ok(default), number)
    }

    pub fn flag(&self, key: &str) -> Result<bool> {
        Ok(self.attr(key, 0u32)? != 0)
    }

    /// The items that are not `key=value`, one after the other.
    pub fn cursor(&self) -> Cursor<'_, 'a> {
        Cursor {
            kind: self.kind,
            items: self.items.iter(),
        }
    }
}

/// Walks over the items of a list that have their meaning by position.
#[derive(Clone)]
pub struct Cursor<'l, 'a> {
    kind: &'a str,
    items: std::slice::Iter<'l, Item<'a>>,
}

impl<'l, 'a> Iterator for Cursor<'l, 'a> {
    type Item = &'l Item<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        self.items
            .find(|item| !matches!(item, Item::Atom(atom) if atom.contains('=')))
    }
}

impl<'l, 'a> Cursor<'l, 'a> {
    pub fn item(&mut self) -> Result<&'l Item<'a>> {
        let kind = self.kind;
        self.next()
            .ok_or_else(|| Error::new(format_args!("({kind}) has too few items")))
    }

    pub fn atom(&mut self) -> Result<&'a str> {
        self.item()?.atom()
    }

    pub fn list(&mut self) -> Result<&'l List<'a>> {
        self.item()?.list()
    }

    pub fn string(&mut self) -> Result<&'l str> {
        self.item()?.string()
    }

    pub fn number<T: std::str::FromStr>(&mut self) -> Result<T> {
        number(self.atom()?)
    }

    /// Reads the next item with `read`, `None` if it is `nil`.
    pub fn some<T>(&mut self, read: impl FnOnce(&'l Item<'a>) -> Result<T>) -> Result<Option<T>> {
        self.item()?.some().map(read).transpose()
    }
}

/// Reads a decimal number.
pub fn number<T: std::str::FromStr>(text: &str) -> Result<T> {
    text.parse()
        .map_err(|_| Error::new(format_args!("bad number {text:?}")))
}

/// Reads a number that is written as `0x...`.
pub fn hex(text: &str) -> Result<u64> {
    text.strip_prefix("0x")
        .and_then(|digits| u64::from_str_radix(digits, 16).ok())
        .ok_or_else(|| Error::new(format_args!("bad hexadecimal number {text:?}")))
}

/// Lists may stand inside of each other this often, enough for any shader and not too deep for the
/// stack of the readers.
const MAX_DEPTH: usize = 4096;

/// Reads the one list that a text consists of.
pub fn parse(text: &str) -> Result<List<'_>> {
    let bytes = text.as_bytes();
    let mut stack: Vec<List<'_>> = Vec::new();
    let mut at = 0;
    let atom_end = |start: usize| {
        bytes[start..]
            .iter()
            .position(|b| matches!(b, b' ' | b'\n' | b'(' | b')' | b'"'))
            .map_or(bytes.len(), |n| start + n)
    };
    while at < bytes.len() {
        let item = match bytes[at] {
            b' ' | b'\n' => {
                at += 1;
                continue;
            }
            b'(' => {
                if stack.len() == MAX_DEPTH {
                    return Err(Error::new("lists are nested too deep"));
                }
                let end = atom_end(at + 1);
                stack.push(List {
                    kind: &text[at + 1..end],
                    items: Vec::new(),
                });
                at = end;
                continue;
            }
            b')' => {
                at += 1;
                let list = stack
                    .pop()
                    .ok_or_else(|| Error::new("too many closing parentheses"))?;
                if stack.is_empty() {
                    return if text[at..].trim().is_empty() {
                        Ok(list)
                    } else {
                        Err(Error::new("text behind the last parenthesis"))
                    };
                }
                Item::List(list)
            }
            b'"' => {
                let (string, end) = parse_string(bytes, at + 1)?;
                at = end;
                Item::String(string)
            }
            _ => {
                let end = atom_end(at);
                let atom = &text[at..end];
                at = end;
                Item::Atom(atom)
            }
        };
        match stack.last_mut() {
            Some(list) => list.items.push(item),
            None => return Err(Error::new("text outside of a list")),
        }
    }
    Err(Error::new("a closing parenthesis is missing"))
}

fn parse_string(bytes: &[u8], mut at: usize) -> Result<(String, usize)> {
    let mut out = Vec::new();
    loop {
        match bytes.get(at) {
            Some(b'"') => {
                let text = String::from_utf8(out).map_err(|_| Error::new("string is not UTF-8"))?;
                return Ok((text, at + 1));
            }
            Some(b'\\') => {
                let escaped = bytes.get(at + 1).copied();
                at += 2;
                match escaped {
                    Some(b'n') => out.push(b'\n'),
                    Some(b'x') => {
                        let digits = bytes
                            .get(at..at + 2)
                            .and_then(|d| std::str::from_utf8(d).ok());
                        let byte = digits.and_then(|d| u8::from_str_radix(d, 16).ok());
                        out.push(byte.ok_or_else(|| Error::new("bad escape in a string"))?);
                        at += 2;
                    }
                    Some(byte) => out.push(byte),
                    None => {}
                }
            }
            Some(&byte) => {
                out.push(byte);
                at += 1;
            }
            None => return Err(Error::new("a string does not end")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut w = Writer::new(1);
        w.open("a")
            .atom(1)
            .string("x \"\\\n\u{1}")
            .attr("k", 3)
            .attr("none", 0);
        w.line().open("b").close().atom("$2").close();
        assert_eq!(w.out, "(a 1 \"x \\\"\\\\\\n\\x01\" k=3\n (b) $2)");
        let list = parse(&w.out).unwrap();
        assert_eq!(list.kind, "a");
        assert_eq!(list.get(1).unwrap().string().unwrap(), "x \"\\\n\u{1}");
        assert_eq!(list.attr("k", 0).unwrap(), 3);
        assert_eq!(list.attr("none", 7).unwrap(), 7);
        assert!(list.find("b").unwrap().items.is_empty());
    }

    #[test]
    fn broken_texts() {
        for text in [
            "",
            "(a",
            "a)",
            "(a))",
            "(a \"x)",
            "(a) b",
            "\"x\"",
            "(a \"\\x1\")",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        assert!(parse(&"(".repeat(5000)).is_err());
    }
}
