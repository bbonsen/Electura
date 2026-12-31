//! Electura projects as files of Altium Designer: a project (.PrjPcb), a sheet (.SchDoc) for every
//! sheet, and a board (.PcbDoc) for every layout.
//!
//! Nobody has opened one of these in Altium yet. They are read back by the importer here, and the
//! boards by KiCad's.

mod board;
mod records;
mod schematic;

use crate::notes::Notes;
use electura_core::{Footprint, Project};
use std::collections::BTreeSet;

/// What was written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exported {
    pub files: Vec<(String, Vec<u8>)>,
    pub warnings: Vec<String>,
}

/// See [`crate::export_project`].
pub(crate) fn project(p: &Project, find: &dyn Fn(&str) -> Option<Footprint>) -> Exported {
    let mut notes = Notes::default();
    let mut taken = BTreeSet::new();
    let mut name = |wanted: &str, ending: &str| {
        let base = file_name(wanted);
        let mut n = 1;
        loop {
            let name = if n == 1 { format!("{base}.{ending}") } else { format!("{base} {n}.{ending}") };
            if taken.insert(name.to_lowercase()) {
                return name;
            }
            n += 1;
        }
    };
    let title = file_name(&p.name);
    let sheets: Vec<String> = p.sheets.iter().map(|s| name(&s.name, "SchDoc")).collect();
    let mut names = schematic::Names::default();
    let mut files = schematic::sheets(p, &sheets, &mut names, &mut notes);
    let layouts = p.board.iter().map(|b| (b.name.as_deref().unwrap_or(&p.name), b)).chain(p.layouts.iter().map(|l| (l.board.name.as_deref().unwrap_or(&p.name), &l.board)));
    let mut boards = Vec::new();
    for (wanted, b) in layouts {
        let file = name(wanted, "PcbDoc");
        boards.push(file.clone());
        files.push((file, board::board(p, b, find, &mut names, &mut notes)));
    }
    names.tell(&mut notes);
    let kept = |f: &std::collections::BTreeMap<String, Vec<String>>| !f.is_empty();
    if p.board.iter().any(|b| kept(&b.foreign) || b.components.iter().any(|c| kept(&c.foreign))) || p.footprints.values().any(|f| kept(&f.foreign)) {
        notes.say("What an imported KiCad file had beyond Electura's model is not in the files for Altium.");
    }
    let documents: Vec<&String> = sheets.iter().chain(&boards).collect();
    files.insert(0, (format!("{title}.PrjPcb"), settings(p, &documents, &mut notes)));
    notes.say("These files are written after what is publicly known of the formats. They have been read back here, and the boards by KiCad, but nobody has opened them in Altium Designer yet.");
    Exported { files, warnings: notes.done() }
}

/// A name for a file, on every system.
fn file_name(wanted: &str) -> String {
    let clean: String = wanted.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(80).collect();
    let clean = clean.trim().trim_matches('.').to_string();
    if clean.is_empty() { "Electura".into() } else { clean }
}

/// The project file.
fn settings(p: &Project, documents: &[&String], notes: &mut Notes) -> Vec<u8> {
    let mut out = String::from("[Design]\r\nVersion=1.0\r\nHierarchyMode=2\r\nChannelRoomNamingStyle=0\r\nChannelDesignatorFormatString=$Component_$RoomName\r\n");
    for (i, d) in documents.iter().enumerate() {
        out += &format!("\r\n[Document{}]\r\nDocumentPath={d}\r\nAnnotationEnabled=1\r\nAnnotateScope=All\r\n", i + 1);
    }
    // What is not fitted is a matter of variants in Altium.
    let list = electura_core::netlist::netlist(p);
    let sources: Vec<(String, String, String, bool)> = list
        .components
        .iter()
        .filter_map(|c| Some((c.sources().into_iter().next()?, c.reference.clone(), schematic::unique_path(p, c.units.first()?)?, c.dnp)))
        .collect();
    let mut variants: Vec<(String, Option<&electura_core::Configuration>)> = p.configurations.iter().map(|c| (c.name.clone(), Some(c))).collect();
    let elsewhere: Vec<String> = p.configurations.iter().filter(|c| c.layout.is_some()).map(|c| format!("'{}'", c.name)).collect();
    notes.about("A variant in Altium does not say which board it is for; these configurations use a further board of the project: ", &elsewhere, ".");
    if variants.is_empty() && sources.iter().any(|s| s.3) {
        variants.push(("As drawn".into(), None));
        notes.say("Parts marked as not fitted are so in the project variant 'As drawn'.");
    }
    for (i, (name, c)) in variants.iter().enumerate() {
        let off: Vec<_> = sources.iter().filter(|s| !c.and_then(|c| c.fitted.get(&s.0)).copied().unwrap_or(!s.3)).collect();
        let name = name.replace(['\r', '\n'], " ");
        out += &format!("\r\n[ProjectVariant{}]\r\nDescription={name}\r\nAllowFabrication=0\r\nParameterCount=0\r\nVariationCount={}\r\n", i + 1, off.len());
        for (n, s) in off.iter().enumerate() {
            out += &format!("Variation{}=Designator={}|UniqueId={}|Kind=1|AlternatePart=\r\n", n + 1, s.1, s.2);
        }
    }
    records::western_or_utf8(&out)
}
