//! Whole files: a schematic and its board, a board alone, a library.

use crate::board;
use crate::library::{shown_name, Device, Libraries, Packages};
use crate::notes::Notes;
use crate::rules::Drc;
use crate::schematic;
use crate::xml::{self, Element};
use electura_core::{Footprint, Project, Symbol};
use std::collections::BTreeMap;

/// The outcome of [`import_project`].
#[derive(Clone, Debug, PartialEq)]
pub struct ImportResult {
    pub project: Project,
    /// What could not be carried over as it is, in words.
    pub warnings: Vec<String>,
}

/// What an Eagle library holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub symbols: Vec<Symbol>,
    pub footprints: Vec<Footprint>,
    pub warnings: Vec<String>,
}

/// What is in a file of Eagle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Schematic,
    Board,
    Library,
}

impl Kind {
    fn tag(self) -> &'static str {
        match self {
            Kind::Schematic => "schematic",
            Kind::Board => "board",
            Kind::Library => "library",
        }
    }

    /// Schematic, board or library, by the end of the file name.
    pub fn of(name: &str) -> Option<Kind> {
        match name.rsplit_once('.')?.1.to_lowercase().as_str() {
            "sch" => Some(Kind::Schematic),
            "brd" => Some(Kind::Board),
            "lbr" => Some(Kind::Library),
            _ => None,
        }
    }
}

/// Read a file down to its `<drawing>`.
fn open(text: &str, kind: Kind) -> Result<Element, String> {
    let what = kind.tag();
    // Before version 6 the files were binary, with this in front.
    if text.starts_with('\u{10}') {
        return Err(format!(
            "this {what} is in the binary format of Eagle 5 and older. Open and save it in Eagle 6 or newer (or in Fusion) and import that file."
        ));
    }
    if text.trim_start_matches('\u{feff}').trim_start().starts_with("(kicad") || text.starts_with("EESchema") {
        return Err(format!("this {what} is a KiCad file, not one of Eagle"));
    }
    let mut root = xml::parse(text).map_err(|e| format!("this is not an Eagle {what} (XML, from Eagle 6 on): {e}"))?;
    if root.name != "eagle" {
        return Err(format!("this is not an Eagle {what}: it is a file with '{}' in it", root.name));
    }
    let drawing = root.children.iter().position(|c| c.name == "drawing").map(|i| root.children.swap_remove(i));
    let drawing = drawing.ok_or_else(|| format!("this Eagle {what} is empty"))?;
    if drawing.child(what).is_none() {
        let other = ["schematic", "board", "library"].iter().find(|n| drawing.child(n).is_some());
        return Err(match other {
            Some(other) => format!("this is an Eagle {other}, not a {what}"),
            None => format!("there is no {what} in this Eagle file"),
        });
    }
    Ok(drawing)
}

/// Import a schematic, a board, or both of one design.
///
/// Without a schematic one is made from the board, with a box for each component, so that no
/// connection is lost.
pub fn import_project(sch: Option<&str>, brd: Option<&str>, name: &str) -> Result<ImportResult, String> {
    let sch = sch.map(|t| open(t, Kind::Schematic)).transpose()?;
    let brd = brd.map(|t| open(t, Kind::Board)).transpose()?;
    let mut notes = Notes::default();
    let mut packages = Packages::default();
    let board = brd.as_ref().and_then(|d| Some((d, d.child("board")?)));
    if let Some((_, board)) = board {
        packages.drc = Drc::read(board.child("designrules"));
        // What the board has is what is made: its footprints come before those of the schematic.
        let libraries = Libraries::read(board.items("libraries", "library"));
        for e in board.items("elements", "element") {
            if let Some((lib, package)) = libraries.of(e).and_then(|l| Some((l, libraries.item(l, "package", e.get("package"))?))) {
                packages.add(lib, package, &mut notes);
            }
        }
    }
    let (mut project, read) = match (sch.as_ref().and_then(|d| d.child("schematic")), board) {
        (Some(s), _) => {
            let (project, read) = schematic::read(s, name, &mut packages, &mut notes)?;
            (project, Some(read))
        }
        (None, Some((_, b))) => {
            let mut project = Project::new(name);
            board::make_schematic(b, &mut project, &mut packages, &mut notes);
            (project, None)
        }
        (None, None) => return Err("give a schematic (.sch), a board (.brd), or both".to_string()),
    };
    if let Some((drawing, b)) = board {
        project.footprints = std::mem::take(&mut packages.footprints);
        packages.footprints = project.footprints.clone();
        board::read(drawing, b, &mut project, &mut packages, read.as_ref(), &mut notes)?;
    } else if read.as_ref().is_some_and(|r| r.members.iter().any(|(class, _)| *class != 0)) {
        notes.say("The net classes belong to the board: import the .brd file together with the .sch file to have them.");
    }
    for (id, fp) in packages.footprints {
        project.footprints.entry(id).or_insert(fp);
    }
    Ok(ImportResult { project, warnings: notes.done() })
}

/// Replace the board of a project by one from Eagle. The schematic stays, and says what is
/// connected.
pub fn import_board(text: &str, project: &mut Project) -> Result<Vec<String>, String> {
    let drawing = open(text, Kind::Board)?;
    let Some(b) = drawing.child("board") else { return Err("there is no board in this file".to_string()) };
    let mut notes = Notes::default();
    let mut packages = Packages { drc: Drc::read(b.child("designrules")), ..Default::default() };
    board::read(&drawing, b, project, &mut packages, None, &mut notes)?;
    project.footprints.append(&mut packages.footprints);
    Ok(notes.done())
}

/// The symbols and footprints of a library. `name` is what it is called: the file has no name.
pub fn import_library(text: &str, name: &str) -> Result<Library, String> {
    let drawing = open(text, Kind::Library)?;
    let Some(lib) = drawing.child("library") else { return Err("there is no library in this file".to_string()) };
    let mut lib = lib.clone();
    if lib.get("name").is_empty() {
        lib.attrs.retain(|(n, _)| n != "name");
        lib = lib.with("name", name);
    }
    let mut notes = Notes::default();
    let mut packages = Packages::default();
    let libraries = Libraries::read(std::iter::once(&lib));
    let key = packages.names.get(lib.get("name"), lib.get("urn"));
    let mut symbols: BTreeMap<String, Symbol> = BTreeMap::new();
    let packages_of: Vec<&Element> = lib.items("packages", "package").collect();
    for p in &packages_of {
        packages.add(&lib, p, &mut notes);
    }
    let mut without = Vec::new();
    for set in lib.items("devicesets", "deviceset") {
        for d in set.items("devices", "device") {
            let Some(device) = Device::find(&libraries, &lib, set.get("name"), d.get("name")) else { continue };
            let package = device.package().and_then(|n| libraries.item(&lib, "package", n));
            if device.package().is_some() && package.is_none() {
                without.push(shown_name(set.get("name"), d.get("name"), ""));
            }
            let footprint = package.map(|p| packages.add(&lib, p, &mut notes));
            let id = format!("eagle:{key}:{}", crate::library::clean(&shown_name(set.get("name"), d.get("name"), ""), "device"));
            symbols.entry(id.clone()).or_insert_with(|| device.symbol(id, footprint.as_deref(), device.role(false), &mut notes));
        }
    }
    notes.about("The package of these devices is not in the library: ", &without, ".");
    Ok(Library { symbols: symbols.into_values().collect(), footprints: packages.footprints.into_values().collect(), warnings: notes.done() })
}
