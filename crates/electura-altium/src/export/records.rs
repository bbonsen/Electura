//! Writing lists of properties and binary records.

use crate::record::{to_western, MM};

/// Text for a file that is read in the code page of Windows, or with a mark in front as UTF-8.
pub fn western_or_utf8(text: &str) -> Vec<u8> {
    to_western(text).unwrap_or_else(|| [b"\xEF\xBB\xBF", text.as_bytes()].concat())
}

/// A list of properties being written.
#[derive(Clone, Debug, Default)]
pub struct List(Vec<u8>);

impl List {
    pub fn new(record: i64) -> List {
        List::default().set("RECORD", record)
    }

    pub fn set(mut self, name: &str, value: impl std::fmt::Display) -> List {
        // The bar parts properties, and a line break ends some of them.
        let value = value.to_string().replace('|', "¦").replace(['\r', '\n', '\0'], " ");
        let plain = to_western(&value);
        if plain.is_none() {
            self.0.extend(format!("|%UTF8%{name}={value}").bytes());
        }
        self.0.extend(format!("|{name}=").bytes());
        self.0.extend(plain.unwrap_or_else(|| value.chars().map(|c| to_western(&c.to_string()).map_or(b'?', |b| b[0])).collect()));
        self
    }

    pub fn yes(self, name: &str, when: bool) -> List {
        if when { self.set(name, "T") } else { self }
    }

    /// `TRUE` or `FALSE`, as boards have it.
    pub fn bool(self, name: &str, value: bool) -> List {
        self.set(name, if value { "TRUE" } else { "FALSE" })
    }

    /// A length on a sheet, which is whole units and hundred-thousandths. Nothing means 0.
    pub fn unit(self, name: &str, value: f64) -> List {
        let all = (value.clamp(-1e6, 1e6) * 100_000.0).round() as i64;
        let (whole, rest) = (all / 100_000, all % 100_000);
        let list = if whole != 0 { self.set(name, whole) } else { self };
        if rest != 0 { list.set(&format!("{name}_FRAC"), rest) } else { list }
    }

    /// A length on a board, in mils.
    pub fn mm(self, name: &str, value: f64) -> List {
        let mil = (value / 0.0254 * 10_000.0).round() / 10_000.0;
        self.set(name, format!("{mil}mil"))
    }

    /// These, and then others.
    pub fn then(mut self, more: List) -> List {
        self.0.extend(more.0);
        self
    }

    /// With its length in front and a zero at the end.
    pub fn block(mut self) -> Vec<u8> {
        self.0.push(0);
        block(&self.0)
    }

}

/// Bytes behind their length.
pub fn block(data: &[u8]) -> Vec<u8> {
    [&(data.len() as u32).to_le_bytes(), data].concat()
}

/// A short text behind its length, in a block.
pub fn text_block(text: &str) -> Vec<u8> {
    block(&pascal(text))
}

pub fn pascal(text: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = text.chars().map(|c| to_western(&c.to_string()).map_or(b'?', |b| b[0])).collect();
    bytes.truncate(255);
    let mut out = vec![bytes.len() as u8];
    out.extend(bytes);
    out
}

/// A binary record being written.
#[derive(Default)]
pub struct Bin(pub Vec<u8>);

impl Bin {
    pub fn u8(mut self, v: u8) -> Bin {
        self.0.push(v);
        self
    }

    pub fn u16(mut self, v: u16) -> Bin {
        self.0.extend(v.to_le_bytes());
        self
    }

    pub fn u32(mut self, v: u32) -> Bin {
        self.0.extend(v.to_le_bytes());
        self
    }

    pub fn f64(mut self, v: f64) -> Bin {
        self.0.extend(v.to_le_bytes());
        self
    }

    /// A length in millimetres, in ten-thousandths of a mil.
    pub fn mm(mut self, v: f64) -> Bin {
        self.0.extend(((v / MM).round() as i32).to_le_bytes());
        self
    }

    /// A place, with y down here and up there.
    pub fn at(self, p: [f64; 2]) -> Bin {
        self.mm(p[0]).mm(-p[1])
    }

    pub fn zeros(mut self, n: usize) -> Bin {
        self.0.resize(self.0.len() + n, 0);
        self
    }

    /// Zeros up to a place counted from the start.
    pub fn up_to(mut self, at: usize) -> Bin {
        debug_assert!(self.0.len() <= at, "{} is behind {at}", self.0.len());
        self.0.resize(at, 0);
        self
    }

    /// Behind its kind and its length.
    pub fn record(self, kind: u8) -> Vec<u8> {
        [vec![kind], block(&self.0)].concat()
    }
}
