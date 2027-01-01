//! The library of a company or team: the parts it has approved, with its own numbers and fields.
//!
//! Wherever it is kept, it is read into one [`Library`]: a folder with tables and drawings ([`folder`]),
//! which a git repository is too, a database file ([`sqlite`], [`dbl`]), or a web service in the format
//! of KiCad's HTTP libraries ([`service`]). [`check`] holds a design against it.
//!
//! What comes from outside is not trusted: there are limits on what is read, text is cut to a sensible
//! length, and a line that makes no sense is left out and named in `notes`.

use std::collections::{BTreeMap, HashMap};

use electura_core::netlist::Netlist;
use serde::{Deserialize, Serialize};

use crate::cost::needs;
use crate::list::quoted;
use crate::part::plain;

pub mod check;
pub mod dbl;
pub mod folder;
pub mod service;
pub mod sqlite;

/// The property of a part in a design that holds the company's own number.
pub const NUMBER: &str = "partNumber";

/// More parts than this are not read.
pub const MOST_PARTS: usize = 200_000;
const MOST_COLUMNS: usize = 200;
const MOST_NOTES: usize = 50;
const LONGEST: usize = 2_000;

/// What is known of a library after it was read. This is also what a host keeps as the last copy.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Library {
    pub name: String,
    pub parts: Vec<Approved>,
    /// What could not be read, in words.
    pub notes: Vec<String>,
}

/// One part of the library.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Approved {
    /// The company's own number. No two parts have the same.
    pub number: String,
    pub name: String,
    /// `Library:Name` of a symbol in the library's folder or of KiCad's, or `builtin:Name`.
    pub symbol: String,
    /// `Library:Name`, or the name of a standard footprint.
    pub footprint: String,
    pub value: String,
    pub description: String,
    pub keywords: String,
    pub category: String,
    /// In the words of the library; empty when it says nothing.
    pub status: String,
    /// Whether that means it may be used.
    pub approved: bool,
    /// `mpn`, `manufacturer`, `datasheet`, order numbers, and the library's own fields by their names.
    pub props: BTreeMap<String, String>,
}

impl Approved {
    /// The properties a part in a design gets when it is this one.
    pub fn for_part(&self) -> BTreeMap<String, String> {
        let mut out = self.props.clone();
        out.insert(NUMBER.into(), self.number.clone());
        if !self.footprint.is_empty() {
            out.insert("footprint".into(), self.footprint.clone());
        }
        out
    }
}

/// Words that say a part may be used.
const GOOD: &[&str] = &["approved", "active", "released", "production", "in production", "preferred", "valid", "ok", "yes", "true", "1"];

/// What the library says about itself, in `library.json`. All of it may be left out.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Manifest {
    pub name: String,
    /// What a column is for, where its title does not say so: `{"number": "Art. nr."}`.
    pub columns: BTreeMap<String, String>,
    /// Words in the column for the status that mean approved, besides the usual ones.
    pub approved: Vec<String>,
}

/// What the column of a table is for.
#[derive(Clone, Debug, PartialEq)]
enum Column {
    Number,
    Name,
    Symbol,
    Footprint,
    Value,
    Description,
    Keywords,
    Category,
    Status,
    Prop(String),
    /// Not of use here.
    Skip,
}

/// What each column may be called, in lower case and with spaces for other signs.
const TITLES: &[(&str, &[&str])] = &[
    ("number", &["number", "part number", "partnumber", "own number", "own part number", "internal part number", "company part number", "ipn", "part id", "item number"]),
    ("name", &["name", "part name", "title"]),
    ("symbol", &["symbol", "symbols", "symbolidstr"]),
    ("footprint", &["footprint", "footprints"]),
    ("value", &["value"]),
    ("description", &["description", "desc"]),
    ("keywords", &["keywords", "tags"]),
    ("category", &["category", "group"]),
    ("status", &["status", "state", "lifecycle", "life cycle"]),
    ("mpn", &["mpn", "manufacturer part number", "manufacturer part no", "mfr part number", "mfr part no", "manf#", "mfg part number"]),
    ("manufacturer", &["manufacturer", "mfr", "mfg", "manf", "maker"]),
    ("datasheet", &["datasheet", "data sheet", "datasheet link"]),
    ("lcsc", &["lcsc", "lcsc part", "lcsc part #", "lcsc part number"]),
    ("mouser", &["mouser", "mouser part", "mouser part number"]),
    ("digikey", &["digikey", "digi key", "digikey part number", "digi key part number"]),
    ("", &["reference", "footprint filters", "exclude from bom", "exclude from board", "exclude from sim"]),
];

fn title(text: &str) -> String {
    let spaced: String = text.trim().chars().map(|c| if matches!(c, '_' | '-' | '.') { ' ' } else { c }).flat_map(char::to_lowercase).collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Column {
    fn of_field(field: &str) -> Column {
        match field {
            "number" => Column::Number,
            "name" => Column::Name,
            "symbol" => Column::Symbol,
            "footprint" => Column::Footprint,
            "value" => Column::Value,
            "description" => Column::Description,
            "keywords" => Column::Keywords,
            "category" => Column::Category,
            "status" => Column::Status,
            "" => Column::Skip,
            other => Column::Prop(other.into()),
        }
    }

    /// What a column with this title is for.
    fn titled(text: &str, manifest: &Manifest) -> Column {
        let t = title(text);
        if let Some((field, _)) = manifest.columns.iter().find(|(_, theirs)| title(theirs) == t) {
            return Column::of_field(&TITLES.iter().find(|(f, _)| *f == title(field)).map_or_else(|| field.clone(), |(f, _)| f.to_string()));
        }
        // Another column was named for it, so this one is a field like others.
        let free = |field: &str| !manifest.columns.keys().any(|k| title(k) == field);
        match TITLES.iter().find(|(f, names)| names.contains(&t.as_str()) && free(f)) {
            Some((field, _)) => Column::of_field(field),
            None => match clean(text, 60) {
                name if name.is_empty() => Column::Skip,
                name => Column::Prop(name),
            },
        }
    }
}

/// One line of text, not longer than `most`.
fn clean(text: &str, most: usize) -> String {
    let one: String = text.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(most).collect();
    one.trim_end().to_string()
}

/// Puts a library together from what its parts are made of.
struct Collector<'a> {
    manifest: &'a Manifest,
    good: Vec<String>,
    known: HashMap<String, usize>,
    library: Library,
    more_notes: usize,
}

impl<'a> Collector<'a> {
    fn new(name: &str, manifest: &'a Manifest) -> Collector<'a> {
        let good = GOOD.iter().map(|w| w.to_string()).chain(manifest.approved.iter().map(|w| title(w))).collect();
        Collector { manifest, good, known: HashMap::new(), library: Library { name: clean(name, 100), ..Library::default() }, more_notes: 0 }
    }

    fn note(&mut self, text: String) {
        if self.library.notes.len() < MOST_NOTES { self.library.notes.push(text) } else { self.more_notes += 1 }
    }

    /// Add a part from cells with what each is for. `at` says where it stands, for the notes.
    fn add<'c>(&mut self, cells: impl Iterator<Item = (&'c Column, &'c str)>, category: &str, at: &str) -> Result<(), String> {
        if self.library.parts.len() >= MOST_PARTS {
            return Err(format!("The library has more than {MOST_PARTS} parts, which is more than Electura reads."));
        }
        let mut p = Approved::default();
        // KiCad allows several, separated by semicolons; the first is the usual one.
        let first = |t: &str| clean(t.split(';').next().unwrap_or_default(), 250);
        for (column, text) in cells {
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            match column {
                Column::Number => p.number = clean(text, 100),
                Column::Name => p.name = clean(text, 200),
                Column::Symbol => p.symbol = first(text),
                Column::Footprint => p.footprint = first(text),
                Column::Value => p.value = clean(text, 200),
                Column::Description => p.description = clean(text, LONGEST),
                Column::Keywords => p.keywords = clean(text, LONGEST),
                Column::Category => p.category = clean(text, 100),
                Column::Status => p.status = clean(text, 100),
                // "~" is how KiCad writes that there is none.
                Column::Prop(name) if name == "datasheet" && text == "~" => {}
                Column::Prop(name) => drop(p.props.insert(name.clone(), clean(text, LONGEST))),
                Column::Skip => {}
            }
        }
        if p.number.is_empty() {
            self.note(format!("{at} has no number and is left out."));
            return Ok(());
        }
        if let Some(before) = self.known.get(&plain(&p.number)) {
            let same = self.library.parts[*before].number.clone();
            self.note(format!("{at} has the number {same} again; the first one counts."));
            return Ok(());
        }
        if p.category.is_empty() {
            p.category = clean(category, 100);
        }
        if p.name.is_empty() {
            p.name = [&p.value, p.props.get("mpn").unwrap_or(&p.number)].into_iter().find(|t| !t.is_empty()).unwrap_or(&p.number).clone();
        }
        p.approved = p.status.is_empty() || self.good.contains(&title(&p.status));
        self.known.insert(plain(&p.number), self.library.parts.len());
        self.library.parts.push(p);
        Ok(())
    }

    /// Add the rows of a table whose first line names its columns. False when it is no table of parts.
    fn table(&mut self, head: &[String], rows: impl Iterator<Item = Vec<String>>, category: &str, what: &str) -> Result<bool, String> {
        let columns: Vec<Column> = head.iter().take(MOST_COLUMNS).map(|t| Column::titled(t, self.manifest)).collect();
        if !columns.contains(&Column::Number) {
            return Ok(false);
        }
        for (i, row) in rows.enumerate() {
            self.add(columns.iter().zip(row.iter().map(String::as_str)), category, &format!("{what}, line {}", i + 2))?;
        }
        Ok(true)
    }

    fn done(mut self) -> Library {
        if self.more_notes > 0 {
            self.library.notes.push(format!("And {} more like these.", self.more_notes));
        }
        let parts = &self.library.parts;
        if !parts.is_empty() && parts.iter().all(|p| !p.approved) {
            self.library.notes.push(format!("None of the parts counts as approved: their status is \"{}\". Name the words that mean approved in library.json, as {{\"approved\": [\"…\"]}}.", parts[0].status));
        }
        self.library
    }
}

/// A table to begin a library with: every part of a design once, with the columns that are understood.
/// The numbers are left for a person to fill in, where the design has none.
pub fn template(netlist: &Netlist) -> String {
    let heads = ["Number", "Name", "Symbol", "Footprint", "Value", "Description", "Category", "MPN", "Manufacturer", "Datasheet", "LCSC", "Mouser", "Digi-Key", "Status"];
    let mut out = heads.join(",") + "\r\n";
    for need in needs(netlist) {
        let Some(c) = netlist.components.iter().find(|c| c.reference == need.key) else { continue };
        let prop = |k: &str| c.props.get(k).cloned().unwrap_or_default();
        // A drawing of one's own is not on the computers of others.
        let symbol = c.symbol.strip_prefix("kicad:").or_else(|| Some(c.symbol.as_str()).filter(|s| s.starts_with("builtin:"))).unwrap_or_default();
        let name = Some(&need.mpn).filter(|m| !m.is_empty()).unwrap_or(&c.value);
        let cells = [&prop(NUMBER), name, symbol, &c.footprint, &c.value, &c.description, "", &need.mpn, &need.manufacturer, &prop("datasheet"), &prop("lcsc"), &prop("mouser"), &prop("digikey"), "approved"];
        out += &(cells.iter().map(|c| quoted(c)).collect::<Vec<_>>().join(",") + "\r\n");
    }
    out
}
