//! The records of a schematic file, with who belongs to whom.

use crate::cfb::{is_compound, Compound};
use crate::record::{Blocks, Props};
use std::collections::BTreeSet;

/// Most records of one sheet.
const MAX_RECORDS: usize = 2_000_000;

/// The numbers of the kinds of records.
pub mod kind {
    pub const COMPONENT: i64 = 1;
    pub const PIN: i64 = 2;
    pub const LABEL: i64 = 4;
    pub const BEZIER: i64 = 5;
    pub const POLYLINE: i64 = 6;
    pub const POLYGON: i64 = 7;
    pub const ELLIPSE: i64 = 8;
    pub const PIE: i64 = 9;
    pub const ROUND_RECT: i64 = 10;
    pub const ELLIPSE_ARC: i64 = 11;
    pub const ARC: i64 = 12;
    pub const LINE: i64 = 13;
    pub const RECT: i64 = 14;
    pub const SHEET_SYMBOL: i64 = 15;
    pub const SHEET_ENTRY: i64 = 16;
    pub const POWER: i64 = 17;
    pub const PORT: i64 = 18;
    pub const NO_ERC: i64 = 22;
    pub const NET_LABEL: i64 = 25;
    pub const BUS: i64 = 26;
    pub const WIRE: i64 = 27;
    pub const TEXT_FRAME: i64 = 28;
    pub const JUNCTION: i64 = 29;
    pub const IMAGE: i64 = 30;
    pub const SHEET: i64 = 31;
    pub const SHEET_NAME: i64 = 32;
    pub const FILE_NAME: i64 = 33;
    pub const DESIGNATOR: i64 = 34;
    pub const BUS_ENTRY: i64 = 37;
    pub const TEMPLATE: i64 = 39;
    pub const PARAMETER: i64 = 41;
    pub const PARAMETER_SET: i64 = 43;
    pub const IMPLEMENTATIONS: i64 = 44;
    pub const IMPLEMENTATION: i64 = 45;
    pub const NOTE: i64 = 209;
    pub const COMPILE_MASK: i64 = 211;
    pub const HARNESS_CONNECTOR: i64 = 215;
    pub const HARNESS_ENTRY: i64 = 216;
    pub const HARNESS_TYPE: i64 = 217;
    pub const HARNESS_WIRE: i64 = 218;
    pub const BLANKET: i64 = 225;
    pub const HYPERLINK: i64 = 226;
}

#[derive(Debug, Default)]
pub struct Record {
    pub kind: i64,
    pub props: Props,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

/// A schematic file.
#[derive(Debug, Default)]
pub struct Document {
    /// The name of the file, without its folder.
    pub file: String,
    pub records: Vec<Record>,
    /// Something at the end of the file is missing.
    pub cut: bool,
}

impl Document {
    /// Read a `.SchDoc`: the binary form, or the text form ("Advanced Schematic ascii").
    pub fn read(data: &[u8], file: &str) -> Result<Document, String> {
        let mut doc = Document { file: file.to_string(), ..Default::default() };
        if is_compound(data) {
            let c = Compound::open(data)?;
            let main = c.stream(c.root(), "FileHeader").ok_or("there is no schematic in it")??;
            doc.cut |= doc.add_blocks(&main);
            // Signal harnesses are kept apart from the rest.
            if let Some(more) = c.stream(c.root(), "Additional") {
                match more {
                    Ok(more) => doc.cut |= doc.add_blocks(&more),
                    Err(_) => doc.cut = true,
                }
            }
        } else if data.windows(8).take(64).any(|w| w == b"|HEADER=") {
            let all = data.split(|b| *b == b'\n').map(Props::parse).filter(|p| !p.is_empty());
            doc.add(all.skip(1));
        } else {
            return Err("this is not a schematic of Altium Designer (.SchDoc)".into());
        }
        if doc.records.is_empty() {
            return Err("there is no schematic in it".into());
        }
        Ok(doc)
    }

    /// Returns whether the stream was cut off.
    fn add_blocks(&mut self, stream: &[u8]) -> bool {
        let mut blocks = Blocks::new(stream);
        // The first block is a header of its own, and records are counted from the one after it.
        let list: Vec<Props> = blocks.by_ref().skip(1).map(|(_, b)| Props::parse(b)).collect();
        self.add(list.into_iter());
        blocks.cut
    }

    fn add(&mut self, list: impl Iterator<Item = Props>) {
        let first = self.records.len();
        for props in list.take(MAX_RECORDS) {
            let at = self.records.len();
            // An owner comes before what it owns; anything else would make a circle possible.
            let more = props.yes("OWNERINDEXADDITIONALLIST");
            let base = if first == 0 || more { first } else { 0 };
            // Altium leaves out a zero. In the main list that is the sheet, in the other one a connector.
            let parent = props
                .get("OWNERINDEX")
                .or(more.then_some("0"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .map(|n| base.saturating_add(n))
                .filter(|p| *p < at && self.records[*p].kind != kind::SHEET);
            if let Some(p) = parent {
                self.records[p].children.push(at);
            }
            self.records.push(Record { kind: props.int("RECORD"), props, parent, children: Vec::new() });
        }
    }

    /// The records below this one, of one kind.
    pub fn below(&self, at: usize, kind: i64) -> impl Iterator<Item = &Record> + '_ {
        self.records[at].children.iter().map(|c| &self.records[*c]).filter(move |r| r.kind == kind)
    }

    /// The records that stand on the sheet itself, of one kind.
    pub fn top(&self, kind: i64) -> impl Iterator<Item = (usize, &Record)> + '_ {
        self.records.iter().enumerate().filter(move |(_, r)| r.kind == kind && r.parent.is_none())
    }

    /// What belongs to the template of the sheet: its frame and its title block.
    pub fn of_template(&self) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        for (i, r) in self.records.iter().enumerate() {
            if r.kind == kind::TEMPLATE || r.parent.is_some_and(|p| out.contains(&p)) {
                out.insert(i);
            }
        }
        out
    }

    /// The files that the sheet symbols of this sheet show, without their folders.
    pub fn shows(&self) -> Vec<String> {
        let names = self.records.iter().filter(|r| r.kind == kind::FILE_NAME);
        names.map(|r| super::file_name(r.props.text("TEXT").split(';').next().unwrap_or("").trim()).to_string()).filter(|n| !n.is_empty()).collect()
    }

    /// The parameters of the sheet: its title, who drew it, and what its designer added.
    pub fn parameters(&self) -> impl Iterator<Item = (&str, &str)> {
        self.top(kind::PARAMETER).map(|(_, r)| (r.props.text("NAME"), r.props.text("TEXT")))
    }

    /// The height of the letters of a font of this sheet.
    pub fn font_size(&self, id: i64) -> f64 {
        let points = self.records.iter().find(|r| r.kind == kind::SHEET).and_then(|r| r.props.number(&format!("SIZE{}", id.max(1)))).unwrap_or(10.0);
        // Ten points stand well between lines a tenth of an inch apart.
        (points * 0.8).clamp(1.0, 200.0)
    }
}
