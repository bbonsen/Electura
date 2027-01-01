//! What is in KiCad's libraries, for a search over all of them: names, descriptions and a few facts,
//! without drawing anything. KiCad's own libraries have more than 20,000 symbols in 200 MB of text;
//! building a tree of each file to get at the names would take most of a minute.
//!
//! [`symbols`] and [`footprint`] run over the text once and keep nothing else. [`excerpt`] cuts one
//! symbol out of a library, with those it is derived from, for [`crate::import_symbol_lib`].
//!
//! Rows are written as plain arrays: with this many of them the names of the fields would be most of
//! the file.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

/// Lists inside lists; KiCad's own files have fewer than ten.
const MOST_NESTED: usize = 100;
/// Symbols of one library.
const MOST_SYMBOLS: usize = 100_000;
/// Characters of a text that are kept.
const LONGEST: usize = 300;
/// A symbol derived from one that is derived itself, and so on.
const MOST_DERIVED: usize = 16;

/// Everything in a set of libraries, by library.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Index {
    pub symbols: BTreeMap<String, Vec<SymbolRow>>,
    pub footprints: BTreeMap<String, Vec<FootprintRow>>,
}

/// Name, description, keywords, footprint, pins, units, is it a power symbol, and the value where that
/// is another than the name.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct SymbolRow(pub String, pub String, pub String, pub String, pub u32, pub u32, pub u8, pub String);

/// Name, description, tags, and how many pads have a number of their own.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct FootprintRow(pub String, pub String, pub String, pub u32);

// ---- reading -------------------------------------------------------------------------------------------

enum Token<'a> {
    /// The beginning of a list, with its first word.
    Open(&'a str),
    Close,
    Word(&'a str),
    /// What stands between quotes, as it is written.
    Quoted(&'a str),
}

struct Scan<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
}

impl<'a> Scan<'a> {
    fn new(text: &'a str) -> Scan<'a> {
        Scan { text, at: 0, depth: 0 }
    }

    fn word(&mut self) -> &'a str {
        let from = self.at;
        let rest = &self.text.as_bytes()[from..];
        // All of these are single bytes, so the cut is between two letters.
        self.at += rest.iter().position(|c| matches!(c, b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b'"')).unwrap_or(rest.len());
        &self.text[from..self.at]
    }

    fn next(&mut self) -> Result<Option<Token<'a>>, String> {
        let bytes = self.text.as_bytes();
        while bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        let Some(c) = bytes.get(self.at) else { return Ok(None) };
        Ok(Some(match c {
            b'(' => {
                self.at += 1;
                self.depth += 1;
                if self.depth > MOST_NESTED {
                    return Err("lists are nested too deep for a KiCad file".into());
                }
                Token::Open(self.word())
            }
            b')' => {
                self.at += 1;
                self.depth = self.depth.checked_sub(1).ok_or("there is a ')' too many")?;
                Token::Close
            }
            b'"' => {
                let from = self.at + 1;
                let mut to = from;
                loop {
                    match bytes.get(to) {
                        None => return Err("a text has no end".into()),
                        Some(b'"') => break,
                        Some(b'\\') => to += 2,
                        Some(_) => to += 1,
                    }
                }
                self.at = to + 1;
                Token::Quoted(&self.text[from..to])
            }
            // A control character that is no white space: as a word of its own.
            _ => match self.word() {
                "" => return Err("a character that does not belong here".into()),
                word => Token::Word(word),
            },
        }))
    }

    /// The next argument of the list just begun, when it is a text or a word. Anything else stays.
    fn argument(&mut self) -> Result<Option<Cow<'a, str>>, String> {
        let (at, depth) = (self.at, self.depth);
        match self.next()? {
            Some(Token::Quoted(t)) => Ok(Some(plain(t))),
            Some(Token::Word(w)) => Ok(Some(Cow::Borrowed(w))),
            _ => {
                (self.at, self.depth) = (at, depth);
                Ok(None)
            }
        }
    }
}

/// A text without the signs that keep it together in the file.
fn plain(t: &str) -> Cow<'_, str> {
    if !t.contains('\\') {
        return Cow::Borrowed(t);
    }
    let mut out = String::with_capacity(t.len());
    let mut chars = t.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n' | 't' | 'r') | None => ' ',
                Some(other) => other,
            },
            other => other,
        });
    }
    Cow::Owned(out)
}

fn short(t: &str) -> String {
    let t = t.trim();
    t.char_indices().nth(LONGEST).map_or(t, |(at, _)| &t[..at]).to_string()
}

// ---- symbols -------------------------------------------------------------------------------------------

#[derive(Default, Clone)]
struct Found {
    row: SymbolRow,
    /// Which of the fields the symbol has itself: description, keywords, footprint, value.
    has: [bool; 4],
    extends: Option<String>,
    /// It has a pin that takes power. Without one it only marks a net, like `PWR_FLAG`.
    fed: bool,
    span: Range<usize>,
}

fn scan_symbols(text: &str) -> Result<Vec<Found>, String> {
    let mut scan = Scan::new(text);
    if !matches!(scan.next()?, Some(Token::Open("kicad_symbol_lib"))) {
        return Err("this is no KiCad symbol library".into());
    }
    let mut out: Vec<Found> = Vec::new();
    let mut now = Found::default();
    let mut inside = false;
    // Does this drawing belong to the normal form of the symbol?
    let mut normal = true;
    loop {
        let from = scan.at;
        let Some(token) = scan.next()? else { return Err("the end of the file is missing".into()) };
        match token {
            Token::Open("symbol") if scan.depth == 2 => {
                if out.len() >= MOST_SYMBOLS {
                    return Err(format!("it has more than {MOST_SYMBOLS} symbols"));
                }
                let name = scan.argument()?.ok_or("a symbol without a name")?;
                // The name has to lead back to the symbol, so it is not cut.
                now = Found { row: SymbolRow(name.trim().to_string(), String::new(), String::new(), String::new(), 0, 1, 0, String::new()), span: from..from, ..Default::default() };
                inside = true;
            }
            Token::Open(tag) if inside && scan.depth == 3 => match tag {
                "property" => {
                    let (Some(key), Some(value)) = (scan.argument()?, scan.argument()?) else { continue };
                    let (slot, field) = match &*key {
                        "Description" | "ki_description" => (0, &mut now.row.1),
                        "ki_keywords" => (1, &mut now.row.2),
                        "Footprint" => (2, &mut now.row.3),
                        "Value" => (3, &mut now.row.7),
                        _ => continue,
                    };
                    *field = short(&value);
                    now.has[slot] = true;
                }
                "extends" => now.extends = scan.argument()?.map(Cow::into_owned),
                "power" => now.row.6 = 1,
                "symbol" => {
                    // `LM358_2_1`: the second unit in its first form. 0 stands for all of them.
                    let name = scan.argument()?.unwrap_or_default();
                    let mut ends = name.rsplitn(3, '_');
                    let form = ends.next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(1);
                    let unit = ends.next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(1);
                    normal = form <= 1;
                    now.row.5 = now.row.5.max(unit.min(1000));
                }
                _ => {}
            },
            Token::Open("pin") if inside && scan.depth == 4 && normal => {
                now.row.4 += 1;
                now.fed |= scan.argument()?.as_deref() == Some("power_in");
            }
            Token::Close if inside && scan.depth == 1 => {
                now.span.end = scan.at;
                now.row.6 *= u8::from(now.fed);
                inside = false;
                normal = true;
                if !now.row.0.is_empty() {
                    out.push(std::mem::take(&mut now));
                }
            }
            Token::Close if scan.depth == 0 => return Ok(out),
            _ => {}
        }
    }
}

/// The symbols of a `.kicad_sym` file, in the order of the file.
pub fn symbols(text: &str) -> Result<Vec<SymbolRow>, String> {
    let found = scan_symbols(text)?;
    let by_name: HashMap<&str, usize> = found.iter().enumerate().map(|(i, f)| (f.row.0.as_str(), i)).collect();
    Ok(found.iter().map(|f| {
        let (mut row, mut has) = (f.row.clone(), f.has);
        let mut top = f;
        for _ in 0..MOST_DERIVED {
            let Some(parent) = top.extends.as_deref().and_then(|name| by_name.get(name)) else { break };
            top = &found[*parent];
            let r = &top.row;
            (row.4, row.5, row.6) = (r.4, r.5, r.6);
            for (slot, (own, theirs)) in [(&mut row.1, &r.1), (&mut row.2, &r.2), (&mut row.3, &r.3), (&mut row.7, &r.7)].into_iter().enumerate() {
                if !has[slot] && top.has[slot] {
                    *own = theirs.clone();
                    has[slot] = true;
                }
            }
        }
        if row.7 == row.0 {
            row.7.clear();
        }
        row
    })
    .collect())
}

/// A library with nothing but the symbol `name` and those it is derived from.
pub fn excerpt(text: &str, name: &str) -> Result<String, String> {
    let found = scan_symbols(text)?;
    let by_name: HashMap<&str, usize> = found.iter().enumerate().map(|(i, f)| (f.row.0.as_str(), i)).collect();
    let mut chain = Vec::new();
    let mut next = Some(name);
    while let Some(n) = next {
        let at = *by_name.get(n).ok_or_else(|| format!("The symbol {n} is not in the library."))?;
        if chain.contains(&at) || chain.len() >= MOST_DERIVED {
            return Err(format!("The symbol {name} is derived from itself."));
        }
        chain.push(at);
        next = found[at].extends.as_deref();
    }
    let parts: Vec<&str> = chain.iter().rev().map(|i| &text[found[*i].span.clone()]).collect();
    Ok(format!("(kicad_symbol_lib (version 20231120) (generator electura)\n{}\n)\n", parts.join("\n")))
}

/// One library from the files of a folder `Name.kicad_symdir`, which has a file for each symbol.
pub fn join<'a>(texts: impl IntoIterator<Item = &'a str>) -> Result<String, String> {
    let mut out = String::from("(kicad_symbol_lib (version 20231120) (generator electura)\n");
    for text in texts {
        for f in scan_symbols(text)? {
            out.push_str(&text[f.span]);
            out.push('\n');
        }
    }
    Ok(out + ")\n")
}

// ---- footprints ----------------------------------------------------------------------------------------

/// What a `.kicad_mod` file called `name` holds. The name of the file counts in KiCad, and not the one
/// in it.
pub fn footprint(name: &str, text: &str) -> Result<FootprintRow, String> {
    let mut scan = Scan::new(text);
    if !matches!(scan.next()?, Some(Token::Open("footprint" | "module"))) {
        return Err("this is no KiCad footprint".into());
    }
    let mut row = FootprintRow(name.to_string(), String::new(), String::new(), 0);
    let mut numbers: Vec<Cow<str>> = Vec::new();
    while let Some(token) = scan.next()? {
        match token {
            Token::Open("descr") if scan.depth == 2 => row.1 = scan.argument()?.map(|t| short(&t)).unwrap_or_default(),
            Token::Open("tags") if scan.depth == 2 => row.2 = scan.argument()?.map(|t| short(&t)).unwrap_or_default(),
            Token::Open("pad") if scan.depth == 2 => numbers.extend(scan.argument()?.filter(|n| !n.is_empty())),
            Token::Close if scan.depth == 0 => {
                numbers.sort_unstable();
                numbers.dedup();
                row.3 = numbers.len() as u32;
                return Ok(row);
            }
            _ => {}
        }
    }
    Err("the end of the file is missing".into())
}
