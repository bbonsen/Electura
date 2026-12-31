//! Projects → Eagle files, in the format of Eagle 9 (which Eagle 6 and later and Fusion read).
//!
//! Names go with what is the same in both files: a net of the board has the name of the net of the
//! schematic, an element that of its part.

mod board;
mod library;
mod schematic;

use crate::notes::Notes;
use crate::rules::Copper;
use crate::xml::{self, Element};
use electura_core::board::rules_for;
use electura_core::netlist::{netlist, Netlist};
use electura_core::{DesignRules, Footprint, Project, Symbol};
use library::{free, tidy, Libraries, Placed};
use std::collections::{BTreeSet, HashMap};

/// The outcome of [`export_project`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exported {
    /// Name and text: `NAME.sch`, and `NAME.brd` when there is a board.
    pub files: Vec<(String, String)>,
    /// What Eagle has no place for, in words.
    pub warnings: Vec<String>,
}

/// Eagle has eight net classes, the usual one among them.
const MAX_CLASSES: usize = 7;

/// What both files share.
struct Shared<'p> {
    project: &'p Project,
    list: Netlist,
    libraries: Libraries,
    /// Reference → name of the part, and the device it has.
    parts: HashMap<String, (String, Placed)>,
    /// Net → name in Eagle.
    nets: HashMap<usize, String>,
    net_names: BTreeSet<String>,
    made_up: usize,
    /// The paths of the sheets that are modules, with a slash behind them.
    inner: Vec<String>,
    /// Names of the net classes; the first is class 1.
    classes: Vec<String>,
    notes: Notes,
}

impl Shared<'_> {
    /// Eagle's name for a net.
    fn net(&mut self, index: usize) -> String {
        if let Some(name) = self.nets.get(&index) {
            return name.clone();
        }
        let net = &self.list.nets[index];
        // One that has its name from inside a module has none outside.
        let inside = self.inner.iter().any(|path| net.name.starts_with(path));
        let name = if net.named && !inside { free(&tidy(&net.name, "NET"), |n| self.net_names.contains(n)) } else { self.made_up_name() };
        self.set_net(index, name.clone());
        name
    }

    fn set_net(&mut self, index: usize, name: String) {
        self.net_names.insert(name.clone());
        self.nets.insert(index, name);
    }

    /// `N$1`, `N$2`, …, past those the project has.
    fn made_up_name(&mut self) -> String {
        loop {
            self.made_up += 1;
            let name = format!("N${}", self.made_up);
            if !self.net_names.contains(&name) {
                return name;
            }
        }
    }

    /// The number of the class of a net.
    fn class(&self, net: &str) -> usize {
        let Some(board) = &self.project.board else { return 0 };
        let class = rules_for(&board.rules, net).class;
        self.classes.iter().position(|c| *c == class).map_or(0, |i| i + 1)
    }

    fn classes_element(&self) -> Element {
        let mm = crate::shape::number;
        let class = |number: usize, name: &str, width: f64, drill: f64, clearance: f64| {
            let e = Element::new("class").with("number", number.to_string()).with("name", name).with("width", mm(width)).with("drill", mm(drill));
            if clearance > 0.0 { e.inside([Element::new("clearance").with("class", number.to_string()).with("value", mm(clearance))]) } else { e }
        };
        let usual = DesignRules::default();
        let rules = self.project.board.as_ref().map_or(&usual, |b| &b.rules);
        let mut out = vec![class(0, "default", rules.track_width, rules.via_drill, 0.0)];
        for (i, name) in self.classes.iter().enumerate() {
            let c = &rules.classes[name];
            out.push(class(i + 1, name, c.track_width.unwrap_or(0.0), 0.0, c.clearance.unwrap_or(0.0)));
        }
        Element::new("classes").inside(out)
    }
}

/// Write a project as Eagle files: the schematic, and the board when there is one. `find` gives
/// the footprints that parts ask for and the project does not have yet.
pub fn export_project(project: &Project, find: &dyn Fn(&str) -> Option<Footprint>) -> Exported {
    let list = netlist(project);
    let mut notes = Notes::default();
    let wanted: BTreeSet<&str> = list.components.iter().map(|c| c.footprint.trim()).filter(|f| !f.is_empty() && !project.footprints.contains_key(*f)).collect();
    let mut whole = None;
    let mut missing = Vec::new();
    for id in wanted {
        match find(id) {
            Some(fp) => drop(whole.get_or_insert_with(|| project.clone()).footprints.insert(id.to_string(), fp)),
            None => missing.push(id),
        }
    }
    notes.about("These footprints are not in the project, so their parts have none in Eagle: ", &missing, ".");
    let project = whole.as_ref().unwrap_or(project);
    let rules = project.board.as_ref().map(|b| &b.rules);
    let classes: Vec<String> = rules.map(|r| r.classes.keys().take(MAX_CLASSES).cloned().collect()).unwrap_or_default();
    if let Some(r) = rules {
        let more: Vec<&String> = r.classes.keys().skip(MAX_CLASSES).collect();
        notes.about("Eagle has seven net classes besides the usual one. These do not fit, their nets have the usual rules: ", &more, ".");
        notes.lost.many("currents of net classes", r.classes.values().filter(|c| c.current.is_some()).count());
        notes.lost.many("rules for differential pairs and lengths", r.pairs.len() + r.lengths.len());
    }
    if !project.layouts.is_empty() {
        notes.say("Eagle has one board for a schematic: only the first layout of the project is written.");
    }
    if project.safety.is_some() {
        notes.lost.add("safety analysis");
    }
    // Names that are taken before others are made up.
    let mut shared = Shared { project, list, libraries: Libraries::default(), parts: HashMap::new(), nets: HashMap::new(), net_names: BTreeSet::new(), made_up: 0, inner: Vec::new(), classes, notes };
    shared.net_names.extend(shared.list.nets.iter().filter(|n| n.name.starts_with("N$")).map(|n| n.name.clone()));
    let own: Vec<(usize, String)> = shared.list.nets.iter().enumerate().filter(|(_, n)| n.name.starts_with("N$")).map(|(i, n)| (i, n.name.clone())).collect();
    shared.nets.extend(own);
    let schematic = schematic::write(&mut shared);
    let board = board::write(&mut shared);
    let name = file_name(&project.name);
    // The copper layers have the names of the project.
    let copper = project.board.as_ref().map(|b| Copper::numbers(b).0.into_iter().zip(b.stackup.copper.iter().map(|c| tidy(&c.name, "Layer"))).collect()).unwrap_or_default();
    let mut files = vec![(format!("{name}.sch"), document(schematic, &copper))];
    files.extend(board.map(|b| (format!("{name}.brd"), document(b, &copper))));
    Exported { files, warnings: shared.notes.done() }
}

/// Write symbols and footprints as one library (`.lbr`). A footprint that no symbol uses is in it
/// as well.
pub fn export_library(symbols: &[Symbol], footprints: &[Footprint]) -> (String, Vec<String>) {
    let mut libraries = Libraries::default();
    let mut notes = Notes::default();
    let by_id: HashMap<&str, &Footprint> = footprints.iter().map(|f| (f.id.as_str(), f)).collect();
    let mut used = BTreeSet::new();
    let mut missing = Vec::new();
    // One library, whatever they were in before. Two of the same name stay two.
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut ids_of = |s: &Symbol| {
        let name = s.id.rsplit(':').next().unwrap_or(&s.id).to_string();
        let n = names.entry(name.clone()).or_default();
        *n += 1;
        if *n == 1 { format!("eagle:library:{name}") } else { format!("eagle:library:{name}-{n}") }
    };
    for s in symbols {
        let wanted = s.props.get("footprint").filter(|f| !f.is_empty());
        let fp = wanted.and_then(|f| by_id.get(f.as_str())).copied();
        if let (Some(w), None) = (wanted, fp) {
            missing.push(format!("{} ({w})", s.name));
        }
        used.extend(fp.map(|f| f.id.clone()));
        let supply = s.power.then_some(s.name.as_str());
        libraries.device(&ids_of(s), s, fp, supply, &mut notes);
    }
    for fp in footprints.iter().filter(|f| !used.contains(&f.id)) {
        libraries.package("library", fp, &mut notes);
    }
    notes.about("The footprint of these symbols was not given, so they have none in the library: ", &missing, ".");
    (document(libraries.single(), &HashMap::new()), notes.done())
}

/// A project name as a file name.
fn file_name(name: &str) -> String {
    let out: String = name.trim().chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    if out.is_empty() { "project".to_string() } else { out }
}

/// The layers of Eagle, those it always has and those with a meaning in Electura: number, name,
/// colour and fill.
const LAYERS: [(u32, &str, u32, u32); 47] = [
    (1, "Top", 4, 1), (2, "Route2", 1, 3), (3, "Route3", 4, 3), (4, "Route4", 1, 4), (5, "Route5", 4, 4), (6, "Route6", 1, 8), (7, "Route7", 4, 8), (8, "Route8", 1, 2),
    (9, "Route9", 4, 2), (10, "Route10", 1, 7), (11, "Route11", 4, 7), (12, "Route12", 1, 5), (13, "Route13", 4, 5), (14, "Route14", 1, 6), (15, "Route15", 4, 6), (16, "Bottom", 1, 1),
    (17, "Pads", 2, 1), (18, "Vias", 2, 1), (19, "Unrouted", 6, 1), (20, "Dimension", 15, 1), (21, "tPlace", 7, 1), (22, "bPlace", 7, 1), (23, "tOrigins", 15, 1), (24, "bOrigins", 15, 1),
    (25, "tNames", 7, 1), (26, "bNames", 7, 1), (27, "tValues", 7, 1), (28, "bValues", 7, 1), (29, "tStop", 7, 3), (30, "bStop", 7, 6), (31, "tCream", 7, 4), (32, "bCream", 7, 5),
    (39, "tKeepout", 4, 11), (40, "bKeepout", 1, 11), (41, "tRestrict", 4, 10), (42, "bRestrict", 1, 10), (43, "vRestrict", 2, 10), (44, "Drills", 7, 1), (45, "Holes", 7, 1), (46, "Milling", 3, 1),
    (47, "Measures", 7, 1), (48, "Document", 7, 1), (51, "tDocu", 7, 1), (52, "bDocu", 7, 1), (91, "Nets", 2, 1), (92, "Busses", 1, 1), (94, "Symbols", 4, 1),
];

/// A whole file around a schematic, a board or a library.
fn document(content: Element, copper: &HashMap<u32, String>) -> String {
    let layer = |(number, name, color, fill): (u32, &str, u32, u32)| {
        let name = copper.get(&number).map_or(name, String::as_str);
        Element::new("layer").with("number", number.to_string()).with("name", name).with("color", color.to_string()).with("fill", fill.to_string()).with("visible", "yes").with("active", "yes")
    };
    let more = [(93, "Pins", 2, 1), (95, "Names", 7, 1), (96, "Values", 7, 1), (97, "Info", 7, 1), (98, "Guide", 6, 1)];
    let grid = [("distance", "0.1"), ("unitdist", "inch"), ("unit", "inch"), ("style", "lines"), ("multiple", "1"), ("display", "no"), ("altdistance", "0.01"), ("altunitdist", "inch"), ("altunit", "inch")];
    let grid = grid.into_iter().fold(Element::new("grid"), |e, (n, v)| e.with(n, v));
    let settings = [("alwaysvectorfont", "no"), ("verticaltext", "up")].map(|(n, v)| Element::new("setting").with(n, v));
    let drawing = Element::new("drawing").inside([Element::new("settings").inside(settings), grid, Element::new("layers").inside(LAYERS.into_iter().chain(more).map(layer)), content]);
    let root = Element::new("eagle").with("version", "9.6.2").inside([drawing]);
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE eagle SYSTEM \"eagle.dtd\">\n{}", xml::to_text(&root))
}
