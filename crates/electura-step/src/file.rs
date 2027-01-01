//! The text of a STEP file (ISO 10303-21): numbered records that name each other.
//!
//! A file has up to some hundred thousand of them, most of which are points. They are found once, by
//! their place in the text, and read when somebody asks for them.

use crate::{MAX_BYTES, MAX_RECORDS};

/// Lists within lists: a spline surface needs two levels, a made-up file could ask for any number.
const MAX_DEPTH: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    /// Another record: `#12`.
    Ref(u32),
    Num(f64),
    /// What stands between the quotes, as it is in the file.
    Text(&'a str),
    /// `.T.` without its points.
    Word(&'a str),
    List(Vec<Value<'a>>),
    /// `LENGTH_MEASURE(25.4)`
    Typed(&'a str, Vec<Value<'a>>),
    /// `$` and `*`
    Missing,
}

impl<'a> Value<'a> {
    pub fn id(&self) -> Option<u32> {
        if let Value::Ref(id) = self { Some(*id) } else { None }
    }

    pub fn num(&self) -> Option<f64> {
        match self {
            Value::Num(v) => Some(*v),
            Value::Typed(_, args) => args.first()?.num(),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Value<'a>] {
        if let Value::List(l) = self { l } else { &[] }
    }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.list().iter().filter_map(Value::id)
    }

    pub fn is(&self, word: &str) -> bool {
        matches!(self, Value::Word(w) if *w == word)
    }
}

/// One record. Most have one part, `CIRCLE('',#5,2.)`; some are several things at once, each with a part
/// of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Record<'a> {
    pub parts: Vec<(&'a str, Vec<Value<'a>>)>,
}

impl<'a> Record<'a> {
    /// What it is, when it is one thing.
    pub fn kind(&self) -> &'a str {
        if let [(name, _)] = self.parts[..] { name } else { "" }
    }

    /// The arguments of one of its parts.
    pub fn part(&self, name: &str) -> Option<&[Value<'a>]> {
        self.parts.iter().find(|(n, _)| *n == name).map(|(_, args)| args.as_slice())
    }

    /// An argument of a record that is one thing.
    pub fn arg(&self, i: usize) -> &Value<'a> {
        self.parts.first().and_then(|(_, args)| args.get(i)).unwrap_or(&Value::Missing)
    }
}

pub struct File<'a> {
    pub text: &'a str,
    /// Number of the record, and where it stands between `=` and `;`; by number.
    pub records: Vec<(u32, usize, usize)>,
}

/// The end of the quoted text that begins at `at`. Two quotes in a row are one within the text.
fn skip_text(b: &[u8], mut at: usize) -> usize {
    at += 1;
    while at < b.len() {
        if b[at] == b'\'' {
            if b.get(at + 1) != Some(&b'\'') {
                return at + 1;
            }
            at += 1;
        }
        at += 1;
    }
    at
}

fn skip_comment(b: &[u8], mut at: usize) -> usize {
    at += 2;
    while at + 1 < b.len() && &b[at..at + 2] != b"*/" {
        at += 1;
    }
    (at + 2).min(b.len())
}

impl<'a> File<'a> {
    pub fn read(text: &'a str) -> Result<File<'a>, String> {
        if text.len() > MAX_BYTES {
            return Err(format!("This model is larger than {} MB.", MAX_BYTES / 1_000_000));
        }
        if !text.trim_start_matches('\u{feff}').trim_start().starts_with("ISO-10303-21") {
            return Err("This is not a STEP file: it does not begin with ISO-10303-21.".into());
        }
        let b = text.as_bytes();
        let mut records = Vec::new();
        let mut at = 0;
        // Every statement ends with a semicolon; those that begin with a number are records.
        while at < b.len() {
            match b[at] {
                b'#' => {
                    let from = at + 1;
                    let mut end = from;
                    while b.get(end).is_some_and(u8::is_ascii_digit) {
                        end += 1;
                    }
                    let id = text[from..end].parse::<u32>();
                    let mut start = None;
                    at = end;
                    while at < b.len() && b[at] != b';' {
                        match b[at] {
                            b'\'' => at = skip_text(b, at),
                            b'/' if b.get(at + 1) == Some(&b'*') => at = skip_comment(b, at),
                            b'=' if start.is_none() => {
                                at += 1;
                                start = Some(at);
                            }
                            _ => at += 1,
                        }
                    }
                    if let (Ok(id), Some(start), true) = (id, start, at < b.len()) {
                        records.push((id, start, at));
                        if records.len() > MAX_RECORDS {
                            return Err("This model has more parts than Electura reads.".into());
                        }
                    }
                    at += 1;
                }
                b'\'' => at = skip_text(b, at),
                b'/' if b.get(at + 1) == Some(&b'*') => at = skip_comment(b, at),
                _ => at += 1,
            }
        }
        if records.is_empty() {
            return Err("There is nothing in this STEP file.".into());
        }
        // Nearly always in order already.
        records.sort_by_key(|r| r.0);
        records.dedup_by_key(|r| r.0);
        Ok(File { text, records })
    }

    /// Where the record stands in the list.
    pub fn place(&self, id: u32) -> Option<usize> {
        self.records.binary_search_by_key(&id, |r| r.0).ok()
    }

    pub fn get(&self, id: u32) -> Option<Record<'a>> {
        let (_, from, to) = self.records[self.place(id)?];
        Reader { text: &self.text[from..to], at: 0 }.record()
    }

    pub fn follow(&self, v: &Value) -> Option<Record<'a>> {
        self.get(v.id()?)
    }

    /// All records that are `kind`, or have a part of that name. Looks at the text only, so it is quick.
    pub fn all(&'a self, kind: &'a str) -> impl Iterator<Item = (u32, Record<'a>)> + 'a {
        self.records.iter().filter_map(move |&(id, from, to)| {
            let text = self.text[from..to].trim_start();
            let found = if text.starts_with('(') { text.contains(kind) } else { text.starts_with(kind) };
            let r = found.then(|| self.get(id)).flatten()?;
            r.part(kind).is_some().then_some((id, r))
        })
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn peek(&mut self) -> Option<u8> {
        let b = self.text.as_bytes();
        loop {
            match b.get(self.at)? {
                c if c.is_ascii_whitespace() => self.at += 1,
                b'/' if b.get(self.at + 1) == Some(&b'*') => self.at = skip_comment(b, self.at),
                c => return Some(*c),
            }
        }
    }

    fn take(&mut self, c: u8) -> bool {
        let there = self.peek() == Some(c);
        self.at += usize::from(there);
        there
    }

    fn while_(&mut self, fits: impl Fn(u8) -> bool) -> &'a str {
        let (b, from) = (self.text.as_bytes(), self.at);
        while b.get(self.at).is_some_and(|c| fits(*c)) {
            self.at += 1;
        }
        // Only ASCII fits, so this is never in the middle of a letter.
        &self.text[from..self.at]
    }

    fn name(&mut self) -> Option<&'a str> {
        self.peek()?;
        let n = self.while_(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
        (!n.is_empty()).then_some(n)
    }

    fn record(&mut self) -> Option<Record<'a>> {
        let mut parts = Vec::new();
        if self.take(b'(') {
            while self.peek()? != b')' {
                let name = self.name()?;
                parts.push((name, self.arguments(0)?));
            }
        } else {
            let name = self.name()?;
            parts.push((name, self.arguments(0)?));
        }
        (!parts.is_empty()).then_some(Record { parts })
    }

    fn arguments(&mut self, depth: usize) -> Option<Vec<Value<'a>>> {
        if depth > MAX_DEPTH || !self.take(b'(') {
            return None;
        }
        let mut out = Vec::new();
        loop {
            match self.peek()? {
                b')' => {
                    self.at += 1;
                    return Some(out);
                }
                b',' => self.at += 1,
                _ => out.push(self.value(depth + 1)?),
            }
        }
    }

    fn value(&mut self, depth: usize) -> Option<Value<'a>> {
        Some(match self.peek()? {
            b'#' => {
                self.at += 1;
                Value::Ref(self.while_(|c| c.is_ascii_digit()).parse().ok()?)
            }
            b'$' | b'*' => {
                self.at += 1;
                Value::Missing
            }
            b'(' => Value::List(self.arguments(depth)?),
            b'\'' => {
                let from = self.at + 1;
                self.at = skip_text(self.text.as_bytes(), self.at);
                Value::Text(self.text.get(from..self.at.checked_sub(1)?)?)
            }
            b'.' if self.text.as_bytes().get(self.at + 1).is_some_and(u8::is_ascii_alphabetic) => {
                self.at += 1;
                let word = self.while_(|c| c.is_ascii_alphanumeric() || c == b'_');
                self.take(b'.');
                Value::Word(word)
            }
            b'"' => {
                self.at += 1;
                self.while_(|c| c != b'"' && c.is_ascii());
                self.at += 1;
                Value::Missing
            }
            c if c.is_ascii_alphabetic() => {
                let name = self.name()?;
                Value::Typed(name, self.arguments(depth)?)
            }
            _ => Value::Num(self.while_(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.' | b'e' | b'E')).parse().ok().filter(|v: &f64| v.is_finite())?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_of_all_kinds() {
        let text = "ISO-10303-21;HEADER;/* #1=NO(); */FILE_NAME('a;#2=NO();''x');ENDSEC;DATA;
            #10 = CIRCLE ( 'it''s; round' , #11, 2.5E-1 ) ;
            #12=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));#9=A((1.,-2.),$,LENGTH_MEASURE(25.4),.T.);ENDSEC;";
        let f = File::read(text).unwrap();
        assert_eq!(f.records.iter().map(|r| r.0).collect::<Vec<_>>(), [9, 10, 12]);
        let c = f.get(10).unwrap();
        assert_eq!((c.kind(), c.arg(0), c.arg(1).id(), c.arg(2).num()), ("CIRCLE", &Value::Text("it''s; round"), Some(11), Some(0.25)));
        let u = f.get(12).unwrap();
        assert!(u.kind().is_empty() && u.part("SI_UNIT").unwrap()[0].is("MILLI"));
        let a = f.get(9).unwrap();
        assert_eq!((a.arg(0).list().len(), a.arg(2).num(), a.arg(3).is("T"), a.arg(9)), (2, Some(25.4), true, &Value::Missing));
        assert_eq!(f.all("SI_UNIT").count(), 1);
    }

    #[test]
    fn what_is_broken_is_refused_or_passed_over() {
        assert!(File::read("solid x").is_err());
        assert!(File::read("ISO-10303-21;DATA;ENDSEC;").is_err());
        let deep = format!("ISO-10303-21;#1=A({}{});#2=B('open", "(".repeat(5000), ")".repeat(5000));
        let f = File::read(&deep).unwrap();
        assert!(f.get(1).is_none() && f.get(2).is_none() && f.get(3).is_none());
    }
}
