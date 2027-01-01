//! Reading the tables of an SQLite file.
//!
//! Written from the public description of the format (sqlite.org/fileformat2.html), for reading whole
//! tables and nothing else. Changes that SQLite still keeps in the `-wal` file beside the database are
//! read with it. The file is not trusted: every page is visited once at most, and lengths and depths
//! have limits.

use std::collections::{HashMap, HashSet};

/// Largest row, and all rows of one table together.
const LARGEST_ROW: usize = 4_000_000;
const LARGEST_TABLE: usize = 256_000_000;
const DEEPEST: usize = 40;

const BROKEN: &str = "the database is damaged, or was being written while it was read. Try again.";

#[derive(Clone, Copy, PartialEq)]
enum Letters {
    Utf8,
    Utf16Le,
    Utf16Be,
}

/// What the file says of a table or view.
struct Entry {
    kind: String,
    name: String,
    root: u32,
    sql: String,
}

pub struct Database<'a> {
    data: &'a [u8],
    /// Pages that were changed since, from the `-wal` file.
    newer: HashMap<u32, &'a [u8]>,
    page: usize,
    usable: usize,
    letters: Letters,
    entries: Vec<Entry>,
}

/// The contents of a table as text. What is empty in the database is an empty text.
#[derive(Debug, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq)]
enum Cell {
    Null,
    Whole(i64),
    Real(f64),
    Text(String),
    Bytes,
}

impl Cell {
    fn text(&self) -> String {
        match self {
            Cell::Null | Cell::Bytes => String::new(),
            Cell::Whole(n) => n.to_string(),
            Cell::Real(f) => f.to_string(),
            Cell::Text(t) => t.clone(),
        }
    }
}

fn be(data: &[u8], at: usize, bytes: usize) -> Option<u64> {
    Some(data.get(at..at.checked_add(bytes)?)?.iter().fold(0, |n, b| n << 8 | u64::from(*b)))
}

/// A number of one to nine bytes, and how many it took.
fn varint(data: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut n = 0u64;
    for i in 0..9 {
        let b = *data.get(at.checked_add(i)?)?;
        if i == 8 {
            return Some((n << 8 | u64::from(b), 9));
        }
        n = n << 7 | u64::from(b & 0x7f);
        if b & 0x80 == 0 {
            return Some((n, i + 1));
        }
    }
    None
}

/// The pages in a `-wal` file that belong to finished changes. What does not add up ends it, as it
/// does for SQLite: that part was being written, or is left from before.
fn changes(wal: &[u8], page: usize) -> HashMap<u32, &[u8]> {
    let mut out = HashMap::new();
    let word = |at: usize| be(wal, at, 4).map(|n| n as u32);
    let (Some(magic), Some(size)) = (word(0), word(8)) else { return out };
    if magic & !1 != 0x377f_0682 || size as usize != page {
        return out;
    }
    let little = magic & 1 == 0;
    let sum = |from: (u32, u32), part: &[u8]| {
        part.as_chunks::<8>().0.iter().fold(from, |(a, b), c| {
            let read = |i: usize| { let x = [c[i], c[i + 1], c[i + 2], c[i + 3]]; if little { u32::from_le_bytes(x) } else { u32::from_be_bytes(x) } };
            let a = a.wrapping_add(read(0)).wrapping_add(b);
            (a, b.wrapping_add(read(4)).wrapping_add(a))
        })
    };
    let mut so_far = sum((0, 0), &wal[..24]);
    if (word(24), word(28)) != (Some(so_far.0), Some(so_far.1)) {
        return out;
    }
    let mut open: Vec<(u32, &[u8])> = Vec::new();
    for frame in wal[32..].chunks_exact(24 + page) {
        let word = |at: usize| be(frame, at, 4).map_or(0, |n| n as u32);
        if frame[8..16] != wal[16..24] {
            break;
        }
        so_far = sum(sum(so_far, &frame[..8]), &frame[24..]);
        if (word(16), word(20)) != so_far {
            break;
        }
        open.push((word(0), &frame[24..]));
        if word(4) != 0 {
            out.extend(open.drain(..));
        }
    }
    out
}

impl<'a> Database<'a> {
    /// `wal` is what stands in the file of the same name with `-wal` behind it, when there is one.
    pub fn open(data: &'a [u8], wal: Option<&'a [u8]>) -> Result<Database<'a>, String> {
        if data.len() < 100 || !data.starts_with(b"SQLite format 3\0") {
            return Err("this is not an SQLite database, or it is encrypted.".into());
        }
        let page = match be(data, 16, 2) { Some(1) => 65536, Some(n) => n as usize, None => 0 };
        let usable = page.saturating_sub(data[20] as usize);
        if !page.is_power_of_two() || page < 512 || usable < 480 {
            return Err(BROKEN.into());
        }
        let newer = wal.filter(|w| w.len() > 32).map(|w| changes(w, page)).unwrap_or_default();
        let mut db = Database { data, newer, page, usable, letters: Letters::Utf8, entries: vec![] };
        db.letters = match be(db.at(1)?, 56, 4) {
            Some(2) => Letters::Utf16Le,
            Some(3) => Letters::Utf16Be,
            _ => Letters::Utf8,
        };
        let mut entries = Vec::new();
        db.walk(1, &mut |_, row| {
            if let [Cell::Text(kind), Cell::Text(name), _, root, sql, ..] = &row[..] {
                if (kind == "table" || kind == "view") && !name.starts_with("sqlite_") {
                    entries.push(Entry { kind: kind.clone(), name: name.clone(), root: if let Cell::Whole(n) = root { u32::try_from(*n).unwrap_or(0) } else { 0 }, sql: sql.text() });
                }
            }
        })?;
        db.entries = entries;
        Ok(db)
    }

    /// Names of the tables, without the views.
    pub fn tables(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().filter(|e| e.kind == "table").map(|e| e.name.as_str())
    }

    fn at(&self, number: u32) -> Result<&'a [u8], String> {
        if let Some(p) = self.newer.get(&number) {
            return Ok(p);
        }
        let start = (number as usize).checked_sub(1).and_then(|n| n.checked_mul(self.page));
        start.and_then(|s| self.data.get(s..s.checked_add(self.page)?)).ok_or_else(|| BROKEN.to_string())
    }

    /// Every row of the table that begins at a page: its number and its cells.
    fn walk(&self, root: u32, row: &mut dyn FnMut(i64, Vec<Cell>)) -> Result<(), String> {
        let broken = || BROKEN.to_string();
        let (mut todo, mut seen, mut size) = (vec![(root, 0)], HashSet::new(), 0);
        while let Some((number, depth)) = todo.pop() {
            if !seen.insert(number) || depth > DEEPEST {
                return Err(broken());
            }
            let page = self.at(number)?;
            let head = if number == 1 { 100 } else { 0 };
            let cells = be(page, head + 3, 2).ok_or_else(broken)? as usize;
            let inner = match page.get(head) {
                Some(5) => true,
                Some(13) => false,
                _ => return Err(broken()),
            };
            let place = |i: usize| be(page, head + if inner { 12 } else { 8 } + 2 * i, 2).map(|n| n as usize).ok_or_else(broken);
            if inner {
                let mut below = Vec::with_capacity(cells + 1);
                for i in 0..cells {
                    below.push(be(page, place(i)?, 4).ok_or_else(broken)? as u32);
                }
                below.push(be(page, head + 8, 4).ok_or_else(broken)? as u32);
                todo.extend(below.into_iter().rev().map(|p| (p, depth + 1)));
                continue;
            }
            for i in 0..cells {
                let at = place(i)?;
                let (length, a) = varint(page, at).ok_or_else(broken)?;
                let (id, b) = varint(page, at + a).ok_or_else(broken)?;
                let length = usize::try_from(length).ok().filter(|n| *n <= LARGEST_ROW).ok_or("a row is larger than Electura reads.")?;
                size += length;
                if size > LARGEST_TABLE {
                    return Err("the table is larger than Electura reads.".into());
                }
                let body = self.payload(page, at + a + b, length)?;
                row(id as i64, self.record(&body).ok_or_else(broken)?);
            }
        }
        Ok(())
    }

    /// The bytes of a row, which go on in other pages when they do not fit in one.
    fn payload(&self, page: &[u8], at: usize, length: usize) -> Result<Vec<u8>, String> {
        let broken = || BROKEN.to_string();
        let most = self.usable - 35;
        if length <= most {
            return page.get(at..at + length).map(<[u8]>::to_vec).ok_or_else(broken);
        }
        let least = (self.usable - 12) * 32 / 255 - 23;
        let fits = least + (length - least) % (self.usable - 4);
        let here = if fits <= most { fits } else { least };
        let mut out = page.get(at..at + here).ok_or_else(broken)?.to_vec();
        let mut next = be(page, at + here, 4).ok_or_else(broken)? as u32;
        // Every page brings something, so this ends after as many as the length needs.
        while out.len() < length {
            let more = self.at(next)?;
            next = be(more, 0, 4).ok_or_else(broken)? as u32;
            let n = (length - out.len()).min(self.usable - 4);
            out.extend_from_slice(&more[4..4 + n]);
        }
        Ok(out)
    }

    fn record(&self, body: &[u8]) -> Option<Vec<Cell>> {
        let (head, mut at) = varint(body, 0)?;
        let head = usize::try_from(head).ok()?;
        let mut data = head;
        let mut out = Vec::new();
        while at < head {
            let (kind, n) = varint(body, at)?;
            at += n;
            let whole = |bytes: usize| be(body, data, bytes).map(|n| { let shift = 64 - 8 * bytes as u32; (n << shift) as i64 >> shift });
            let (cell, length) = match kind {
                0 => (Cell::Null, 0),
                1..=4 => (Cell::Whole(whole(kind as usize)?), kind as usize),
                5 => (Cell::Whole(whole(6)?), 6),
                6 => (Cell::Whole(whole(8)?), 8),
                7 => (Cell::Real(f64::from_bits(be(body, data, 8)?)), 8),
                8 | 9 => (Cell::Whole(kind as i64 - 8), 0),
                10 | 11 => return None,
                n => {
                    let length = usize::try_from((n - 12) / 2).ok()?;
                    let bytes = body.get(data..data.checked_add(length)?)?;
                    (if n % 2 == 0 { Cell::Bytes } else { Cell::Text(self.letters(bytes)) }, length)
                }
            };
            data = data.checked_add(length)?;
            out.push(cell);
        }
        Some(out)
    }

    fn letters(&self, bytes: &[u8]) -> String {
        let wide = |one: fn([u8; 2]) -> u16| String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|c| one(*c)).collect::<Vec<_>>());
        match self.letters {
            Letters::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Letters::Utf16Le => wide(u16::from_le_bytes),
            Letters::Utf16Be => wide(u16::from_be_bytes),
        }
    }

    /// A whole table.
    pub fn read(&self, name: &str) -> Result<Table, String> {
        let entry = self.entries.iter().find(|e| e.name == name).or_else(|| self.entries.iter().find(|e| e.name.eq_ignore_ascii_case(name)));
        let entry = entry.ok_or_else(|| format!("there is no table {name} in the database."))?;
        if entry.kind == "view" {
            return Err("it is a view, which only SQLite itself can work out. Keep the parts in a table.".into());
        }
        let columns = columns(&entry.sql)?;
        let stored: Vec<&Made> = columns.iter().filter(|c| !c.worked_out).collect();
        let mut rows = Vec::new();
        self.walk(entry.root, &mut |id, cells| {
            rows.push(stored.iter().enumerate().map(|(i, c)| match cells.get(i) {
                // The number of the row stands outside the row.
                Some(Cell::Null) if c.row_number => id.to_string(),
                Some(cell) => cell.text(),
                // The column was added to the table after the row was written.
                None => c.default.clone(),
            }).collect());
        })?;
        Ok(Table { columns: stored.iter().map(|c| c.name.clone()).collect(), rows })
    }
}

// ---- the columns of a table, from the statement that made it ------------------------------------------------

#[derive(Debug, Default, PartialEq)]
struct Made {
    name: String,
    /// It is the number of the row, which is not stored in the row.
    row_number: bool,
    /// Worked out from others whenever it is read, so it is not stored.
    worked_out: bool,
    default: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    /// Without quotes.
    Word(String),
    Quoted(String),
    Sign(char),
}

impl Token {
    fn is(&self, word: &str) -> bool {
        matches!(self, Token::Word(w) if w.eq_ignore_ascii_case(word))
    }
    fn text(&self) -> String {
        match self {
            Token::Word(t) | Token::Quoted(t) => t.clone(),
            Token::Sign(c) => c.to_string(),
        }
    }
}

fn tokens(sql: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut letters = sql.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            c if c.is_whitespace() => {}
            '-' if letters.peek() == Some(&'-') => while letters.next().is_some_and(|c| c != '\n') {},
            '/' if letters.peek() == Some(&'*') => {
                letters.next();
                let mut last = ' ';
                for c in letters.by_ref() {
                    if (last, c) == ('*', '/') {
                        break;
                    }
                    last = c;
                }
            }
            '"' | '\'' | '`' | '[' => {
                let end = if c == '[' { ']' } else { c };
                let mut text = String::new();
                while let Some(c) = letters.next() {
                    if c != end {
                        text.push(c);
                    } else if end != ']' && letters.peek() == Some(&end) {
                        text.extend(letters.next());
                    } else {
                        break;
                    }
                }
                out.push(Token::Quoted(text));
            }
            c if c.is_alphanumeric() || c == '_' || c == '$' || c == '.' || !c.is_ascii() => {
                let mut text = String::from(c);
                while let Some(c) = letters.next_if(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.') || !c.is_ascii()) {
                    text.push(c);
                }
                out.push(Token::Word(text));
            }
            c => out.push(Token::Sign(c)),
        }
    }
    out
}

fn columns(sql: &str) -> Result<Vec<Made>, String> {
    let all = tokens(sql);
    if all.get(1).is_some_and(|t| t.is("virtual")) {
        return Err("it is a virtual table, which only SQLite itself can read.".into());
    }
    let start = all.iter().position(|t| *t == Token::Sign('(')).ok_or(BROKEN)?;
    let (mut depth, mut parts, mut end) = (0, vec![Vec::new()], all.len());
    for (i, t) in all.iter().enumerate().skip(start) {
        match t {
            Token::Sign('(') => depth += 1,
            Token::Sign(')') => depth -= 1,
            Token::Sign(',') if depth == 1 => {
                parts.push(Vec::new());
                continue;
            }
            _ => {}
        }
        if depth == 0 {
            end = i;
            break;
        }
        if i > start {
            parts.last_mut().expect("there is one from the start").push(t.clone());
        }
    }
    let after = &all[end.min(all.len())..];
    if after.windows(2).any(|w| w[0].is("without") && w[1].is("rowid")) {
        return Err("it was made WITHOUT ROWID, which Electura does not read.".into());
    }
    let mut out: Vec<Made> = Vec::new();
    let mut whole = Vec::new();
    for p in parts {
        let Some(first) = p.first() else { continue };
        if ["constraint", "primary", "unique", "check", "foreign"].iter().any(|w| first.is(w)) {
            // PRIMARY KEY (x) after the columns does the same as behind the column.
            if let Some(i) = p.iter().position(|t| t.is("primary")) {
                if let [Token::Sign('('), name, Token::Sign(')'), ..] = p.get(i + 2..).unwrap_or_default() {
                    if let Some(c) = out.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&name.text()) && whole.contains(&c.name)) {
                        c.row_number = true;
                    }
                }
            }
            continue;
        }
        let name = first.text();
        // Only a type of exactly this name makes the key the number of the row.
        let integer = p.get(1).is_some_and(|t| t.is("integer")) && !matches!(p.get(2), Some(Token::Sign('(')));
        if integer {
            whole.push(name.clone());
        }
        let key = p.windows(2).position(|w| w[0].is("primary") && w[1].is("key"));
        let falling = key.is_some_and(|i| p.get(i + 2).is_some_and(|t| t.is("desc")));
        let default = p.iter().position(|t| t.is("default")).and_then(|i| match p.get(i + 1)? {
            Token::Sign(s @ ('-' | '+')) => Some(format!("{}{}", if *s == '-' { "-" } else { "" }, p.get(i + 2)?.text())),
            Token::Sign(_) => None,
            t if t.is("null") => None,
            t => Some(t.text()),
        });
        let made = p.windows(2).any(|w| w[0].is("as") && w[1] == Token::Sign('('));
        out.push(Made { name, row_number: integer && key.is_some() && !falling, worked_out: made && !p.iter().any(|t| t.is("stored")), default: default.unwrap_or_default() });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_as_people_write_them() {
        let made = columns("CREATE TABLE \"my parts\" (id INTEGER PRIMARY KEY AUTOINCREMENT, -- the key, and a comma\n [Part No] TEXT NOT NULL DEFAULT 'it''s', `w` DECIMAL(10,2) DEFAULT -1, both TEXT AS (a || ',' || b), kept TEXT GENERATED ALWAYS AS (w) STORED, /* ( */ \"a \"\"b\"\"\" TEXT, CHECK (w > 0), UNIQUE(w, both))").unwrap();
        let names: Vec<&str> = made.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["id", "Part No", "w", "both", "kept", "a \"b\""]);
        assert_eq!(made.iter().map(|c| c.row_number).collect::<Vec<_>>(), [true, false, false, false, false, false]);
        assert_eq!(made.iter().map(|c| c.worked_out).collect::<Vec<_>>(), [false, false, false, true, false, false]);
        assert_eq!((made[1].default.as_str(), made[2].default.as_str()), ("it's", "-1"));
        assert!(columns("CREATE TABLE t (a INTEGER, PRIMARY KEY (a))").unwrap()[0].row_number);
        assert!(!columns("CREATE TABLE t (a INT PRIMARY KEY)").unwrap()[0].row_number);
        assert!(columns("CREATE TABLE t (a TEXT PRIMARY KEY) WITHOUT ROWID").unwrap_err().contains("ROWID"));
        assert!(columns("CREATE VIRTUAL TABLE t USING fts5(a)").unwrap_err().contains("virtual"));
    }

    #[test]
    fn numbers_of_any_length() {
        assert_eq!(varint(&[0x7f], 0), Some((127, 1)));
        assert_eq!(varint(&[0x81, 0], 0), Some((128, 2)));
        assert_eq!(varint(&[0xff; 9], 0), Some((u64::MAX, 9)));
        assert_eq!(varint(&[0xff, 0xff], 0), None);
    }
}
