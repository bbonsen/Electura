//! `.sch` → the sheets of a project.
//!
//! | Eagle | Electura |
//! |---|---|
//! | one sheet | the top sheet |
//! | several sheets | a block on the top sheet for each, their nets joined by name through global labels |
//! | module | a sheet; each instance is a block that shows it |
//! | port of a module | port label and block pin |
//! | part, with an instance for each gate | a part for each unit |
//! | supply symbol | power symbol; within a module, where it names a net of the module, a drawing with a label |
//! | net, bus | wires and labels; see [`crate::wiring`] for where a label is needed |
//!
//! After that the nets are worked out from the drawing and compared with what the file says. What
//! differs is named, never passed over.

use crate::library::{is_placeholder, Device, Libraries, Packages, Role};
use crate::notes::{plain_text, Notes};
use crate::shape::{convert, units, Frame, Rot};
use crate::wiring::{Contact, Group, Line, Wiring};
use crate::xml::Element;
use electura_core::netlist::{natural_cmp, netlist, Netlist};
use electura_core::{bus, path_key, Block, BlockPin, Configuration, Graphic, Label, LabelKind, Part, PortDir, Project, Sheet, Side, Text, Wire};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The most lines, and the most pins, on one sheet: comparing them takes the square of it.
const MAX_ON_SHEET: usize = 20_000;
/// The most instances of modules, and how deep they may be in one another.
const MAX_INSTANCES: usize = 2_000;
const MAX_DEPTH: usize = 8;
/// Free space left and above when a sheet has to be moved.
const MARGIN: f64 = 20.0;

/// What the schematic of a file gives, besides the project.
#[derive(Debug, Default)]
pub(crate) struct Read {
    /// Eagle's name of a net (as in the board, `MODULE:NET` in a module) → Electura's.
    pub nets: BTreeMap<String, String>,
    /// Nets of each class, by Electura's names.
    pub members: Vec<(u32, String)>,
}

/// Counters for the ids of items: `p12`.
#[derive(Default)]
struct Ids(BTreeMap<&'static str, usize>);

impl Ids {
    fn next(&mut self, kind: &'static str) -> String {
        let n = self.0.entry(kind).or_default();
        *n += 1;
        format!("{kind}{n}")
    }
}

/// A net name that Electura does not take for a bus.
fn net_name(name: &str) -> String {
    let name = name.trim();
    if bus::is_bus(name) { name.replace(['[', '{'], "(").replace([']', '}'], ")") } else { name.to_string() }
}

/// A bus name in Electura's way: `D[0..7]`, `{A[0..3],RD}`. Eagle has `NAME:A[0..3],RD`.
fn bus_name(name: &str) -> Option<String> {
    let members = name.rsplit_once(':').map_or(name, |(_, m)| m).trim();
    let text = if members.contains(',') { format!("{{{members}}}") } else { members.to_string() };
    bus::is_bus(&text).then_some(text)
}

/// True for the names Eagle makes up: `N$12`.
fn is_made_up(name: &str) -> bool {
    name.strip_prefix("N$").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
}

/// The reference of a part of a module in an instance of it: `AMP1:R3`, or `R103` when the
/// instance adds an offset.
fn module_reference(name: &str, instance: &str, offset: Option<u32>) -> String {
    match offset {
        Some(offset) => {
            let letters = name.trim_end_matches(|c: char| c.is_ascii_digit());
            let number: u64 = name[letters.len()..].parse().unwrap_or(0);
            format!("{letters}{}", number + u64::from(offset))
        }
        None => format!("{instance}:{name}"),
    }
}

/// The schematic itself, or a module: its parts and its nets have names of their own.
struct Scope<'a> {
    element: &'a Element,
    module: Option<&'a str>,
    parts: HashMap<&'a str, PartInfo<'a>>,
    nets: Vec<Net>,
    by_name: HashMap<&'a str, usize>,
    /// Ids of the Electura sheets, by the number of the Eagle sheet. For a module all the same.
    sheets: Vec<String>,
}

struct PartInfo<'a> {
    element: &'a Element,
    device: Device<'a>,
    role: Role,
    symbol: String,
    placed: BTreeSet<&'a str>,
    /// Ids of the parts on the sheets, one for each gate.
    ids: Vec<String>,
}

#[derive(Default)]
struct Net {
    /// As the file has it.
    name: String,
    /// As it is on labels.
    text: String,
    class: u32,
    /// Other names the file has for it: see [`one_net_for_each_pin`].
    also: Vec<String>,
    /// Its name counts in the whole design.
    global: bool,
    /// Pieces that do not touch each other.
    pieces: usize,
    has_port_label: bool,
    /// Pins: the id of the Electura part and the pin number, with the sheet they are on.
    pins: Vec<(String, String, String)>,
}

/// A sheet of the file, on its way.
#[derive(Default)]
struct Page {
    sheet: Sheet,
    wiring: Wiring,
    /// Labels of the file: net, place, turn.
    labels: Vec<(usize, [f64; 2], i32)>,
    /// Part (index in `sheet.parts`) and net of the supply symbols, for their values.
    supplies: Vec<(usize, usize)>,
    /// Pins of a part on this sheet: part and gate → index of the part, first contact.
    contacts: HashMap<(String, String, String), usize>,
    ports: HashMap<(String, String), usize>,
}

pub(crate) fn read(schematic: &Element, name: &str, packages: &mut Packages, notes: &mut Notes) -> Result<(Project, Read), String> {
    let mut project = Project::new(name);
    project.sheets.clear();
    let libraries = Libraries::read(schematic.items("libraries", "library"));
    if schematic.items("libraries", "library").any(|l| l.child("packages3d").is_some_and(|p| !p.children.is_empty())) {
        notes.say("Eagle keeps the 3D models of footprints online: they are not in the file.");
    }
    let mut importer = Importer { libraries, project: &mut project, packages, notes, ids: Ids::default(), modules: HashMap::new(), instances: Vec::new(), missing: Vec::new(), added: 0, removed: 0 };
    let read = importer.run(schematic)?;
    Ok((project, read))
}

/// Where a scope is shown.
struct Instance {
    /// Index into the scopes: 0 is the schematic.
    scope: usize,
    /// The ids of the blocks that lead to the scope (not to its sheets).
    blocks: Vec<String>,
    /// `AMP1`, for the names of nets.
    name: String,
    offset: Option<u32>,
    parent: Option<usize>,
    /// Name in the parent, and the port → net of the parent it is on.
    ports: HashMap<String, String>,
}

struct Importer<'a, 'p> {
    libraries: Libraries<'a>,
    project: &'p mut Project,
    packages: &'p mut Packages,
    notes: &'p mut Notes,
    ids: Ids,
    /// Module name → index of its scope.
    modules: HashMap<&'a str, usize>,
    instances: Vec<Instance>,
    missing: Vec<String>,
    /// Labels added, and lines taken out.
    added: usize,
    removed: usize,
}

impl<'a> Importer<'a, '_> {
    fn run(&mut self, schematic: &'a Element) -> Result<Read, String> {
        let mut elements = vec![(schematic, None)];
        for m in schematic.items("modules", "module") {
            if self.modules.insert(m.get("name"), elements.len()).is_none() {
                elements.push((m, Some(m.get("name"))));
            }
        }
        let mut scopes = Vec::new();
        for (element, module) in elements {
            let scope = self.scope(element, module);
            scopes.push(scope);
        }
        self.name_sheets(&mut scopes);
        for i in 0..scopes.len() {
            self.build(&mut scopes, i)?;
        }
        self.project.symbols.retain(|id, _| self.project.sheets.iter().any(|s| s.parts.iter().any(|p| p.symbol == *id)));
        self.follow_instances(&scopes)?;
        self.name_parts(&scopes);
        self.notes.about("The file has no library entry for these parts, so they are left out: ", &std::mem::take(&mut self.missing), ".");
        if self.removed > 0 {
            self.notes.say(format!("Lines that touch a net they do not belong to, which Eagle allows: {}. They were taken out, and labels keep the connection.", self.removed));
        }
        if self.added > 0 {
            self.notes.say(format!("Labels that were added: {}. Electura connects what touches or has the same label, Eagle also what only has the same name.", self.added));
        }
        let list = netlist(self.project);
        self.variants(schematic, &scopes, &list);
        Ok(self.compare(&scopes, &list))
    }

    /// The parts and nets of the schematic or of a module.
    fn scope(&mut self, element: &'a Element, module: Option<&'a str>) -> Scope<'a> {
        let mut scope = Scope { element, module, parts: HashMap::new(), nets: Vec::new(), by_name: HashMap::new(), sheets: Vec::new() };
        for p in element.items("parts", "part") {
            let device = self.libraries.of(p).and_then(|lib| Some((lib, Device::find(&self.libraries, lib, p.get("deviceset"), p.get("device"))?)));
            let Some((lib, device)) = device else {
                self.missing.push(p.get("name").to_string());
                continue;
            };
            let role = device.role(module.is_some());
            let package = device.package().and_then(|name| self.libraries.item(lib, "package", name));
            let footprint = package.map(|pkg| self.packages.add(lib, pkg, self.notes));
            if let (None, Some(name)) = (&footprint, device.package()) {
                self.notes.say(format!("The package '{name}' is not in the file: its parts have no footprint."));
            }
            let library = self.packages.names.get(lib.get("name"), lib.get("urn"));
            let set = crate::library::clean(&crate::library::shown_name(p.get("deviceset"), p.get("device"), ""), "device");
            let mut id = format!("eagle:{library}:{set}");
            if role == Role::LocalSupply {
                id.push_str("~module");
            }
            if !self.project.symbols.contains_key(&id) {
                let symbol = device.symbol(id.clone(), footprint.as_deref(), role, self.notes);
                self.project.symbols.insert(id.clone(), symbol);
            }
            scope.parts.insert(p.get("name"), PartInfo { element: p, device, role, symbol: id, placed: BTreeSet::new(), ids: Vec::new() });
        }
        let same = one_net_for_each_pin(element);
        for (name, other) in &same {
            self.notes.say(format!("Eagle has one pin on both '{other}' and '{name}': they are one net here."));
        }
        for sheet in element.items("sheets", "sheet") {
            for n in sheet.items("nets", "net") {
                let name = same.get(n.get("name")).copied().unwrap_or(n.get("name"));
                let index = *scope.by_name.entry(name).or_insert_with(|| {
                    scope.nets.push(Net { name: name.to_string(), text: net_name(name), class: n.get("class").parse().unwrap_or(0), ..Default::default() });
                    scope.nets.len() - 1
                });
                if name != n.get("name") && scope.by_name.insert(n.get("name"), index).is_none() {
                    scope.nets[index].also.push(n.get("name").to_string());
                }
                let supply = |r: &Element| scope.parts.get(r.get("part")).is_some_and(|p| p.role == Role::Supply);
                let shown_everywhere = n.items("segment", "label").any(|l| l.get("xref") == "yes");
                scope.nets[index].global |= module.is_none() && (shown_everywhere || n.items("segment", "pinref").any(supply));
            }
        }
        if module.is_none() && element.items("sheets", "sheet").count() > 1 {
            scope.nets.iter_mut().for_each(|n| n.global = true);
        }
        for n in &scope.nets {
            if n.text != n.name.trim() {
                self.notes.say(format!("The net '{}' has a name that stands for a bus in Electura: it is now '{}'.", n.name, n.text));
            }
        }
        scope
    }

    /// Give every sheet its id and its name, and put the overview on top when it is needed.
    fn name_sheets(&mut self, scopes: &mut [Scope<'a>]) {
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut unique = |wanted: String| {
            let mut name = wanted.clone();
            let mut n = 2;
            while !used.insert(name.clone()) {
                name = format!("{wanted} ({n})");
                n += 1;
            }
            name
        };
        let list: Vec<&Element> = scopes[0].element.items("sheets", "sheet").collect();
        let several = list.len() > 1;
        let top = Sheet::new(&self.ids.next("s"), &unique(if several { "Overview".to_string() } else { "Main".to_string() }));
        self.project.root = top.id.clone();
        self.project.sheets.push(top);
        if several {
            for (i, sheet) in list.iter().enumerate() {
                let said = sheet.child("description").map(|d| plain_text(&d.text)).filter(|t| !t.is_empty() && t.chars().count() <= 40);
                let new = Sheet::new(&self.ids.next("s"), &unique(said.unwrap_or_else(|| format!("Sheet {}", i + 1))));
                // Three to a row, in the order of the sheets.
                let (x, y) = (40.0 + (i % 3) as f64 * 200.0, 40.0 + (i / 3) as f64 * 100.0);
                let block = Block { id: self.ids.next("b"), x, y, w: 160.0, h: 60.0, name: new.name.clone(), sheet: new.id.clone(), pins: Vec::new() };
                self.project.sheets[0].blocks.push(block);
                scopes[0].sheets.push(new.id.clone());
                self.project.sheets.push(new);
            }
        } else {
            scopes[0].sheets = vec![self.project.root.clone()];
        }
        for scope in scopes.iter_mut().skip(1) {
            let new = Sheet::new(&self.ids.next("s"), &unique(scope.module.unwrap_or("Module").to_string()));
            scope.sheets = vec![new.id.clone(); scope.element.items("sheets", "sheet").count().max(1)];
            self.project.sheets.push(new);
        }
    }

    /// Draw the sheets of a scope.
    fn build(&mut self, scopes: &mut [Scope<'a>], at: usize) -> Result<(), String> {
        let sheets: Vec<&'a Element> = scopes[at].element.items("sheets", "sheet").collect();
        let mut pages = Vec::new();
        // The sheets of a module come below each other.
        let mut below = 0.0;
        for (i, sheet) in sheets.iter().enumerate() {
            let mut page = self.page(scopes, at, sheet)?;
            let stacked = at > 0 && i > 0;
            let bottom = page.settle(if stacked { Some(below) } else { None });
            below = bottom + 100.0;
            pages.push(page);
        }
        self.place_supply_units(&mut scopes[at], &mut pages);
        let scope = &mut scopes[at];
        let count = scope.nets.len();
        let mut groups: Vec<Vec<Vec<Group>>> = Vec::new();
        for page in &mut pages {
            self.removed += page.wiring.separate();
            let here = page.wiring.groups(count);
            for (n, g) in here.iter().enumerate() {
                scope.nets[n].pieces += g.len();
            }
            groups.push(here);
        }
        let directions: HashMap<String, PortDir> = if at > 0 { ports_of(scope.element).map(|p| (net_name(p.get("name")), port_direction(p.get("direction")))).collect() } else { HashMap::new() };
        for (i, (mut page, groups)) in pages.into_iter().zip(groups).enumerate() {
            self.label(scope, &mut page, &groups, &directions);
            for (index, net) in page.supplies.iter().copied() {
                page.sheet.parts[index].value = scope.nets[net].text.clone();
            }
            let wires = std::mem::take(&mut page.wiring.lines);
            for l in wires.into_iter().filter(|l| !l.gone) {
                page.sheet.wires.push(Wire { id: self.ids.next("w"), x1: l.a[0], y1: l.a[1], x2: l.b[0], y2: l.b[1], bus: false });
            }
            let id = scope.sheets[i].clone();
            let Some(target) = self.project.sheet_mut(&id) else { continue };
            let new = page.sheet;
            target.parts.extend(new.parts);
            target.wires.extend(new.wires);
            target.labels.extend(new.labels);
            target.blocks.extend(new.blocks);
            target.texts.extend(new.texts);
        }
        // Ports whose net is on no sheet of the module.
        if at > 0 {
            let mut y = MARGIN;
            for port in ports_of(scope.element) {
                let name = port.get("name");
                let known = scope.by_name.get(name).is_some_and(|n| scope.nets[*n].has_port_label);
                let text = match bus_name(name) {
                    Some(text) => {
                        self.notes.say("A port of a module that carries a bus connects the nets of the bus one by one. Check those connections.");
                        text
                    }
                    None if known => continue,
                    None => net_name(name),
                };
                let label = Label { id: self.ids.next("l"), x: -60.0, y, rot: 180, text, kind: LabelKind::Port, dir: port_direction(port.get("direction")) };
                y += 20.0;
                if let Some(sheet) = scope.sheets.first().and_then(|id| self.project.sheet_mut(id)) {
                    sheet.labels.push(label);
                }
            }
        }
        Ok(())
    }

    /// Everything on one sheet of the file, where the file has it.
    fn page(&mut self, scopes: &mut [Scope<'a>], at: usize, sheet: &'a Element) -> Result<Page, String> {
        let frame = Frame::SYMBOL;
        let mut page = Page::default();
        for e in sheet.items("instances", "instance") {
            let Some(info) = scopes[at].parts.get_mut(e.get("part")) else { continue };
            let gate = e.get("gate");
            if !info.placed.insert(gate) {
                continue;
            }
            let p = frame.at(e, "x", "y");
            let id = self.ids.next("p");
            if !page.add_part(info, gate, p, Rot::of(e), id, self.notes) {
                self.notes.lost.add("gates that are in no library of the file");
            }
            if e.get("smashed") == "yes" {
                self.notes.simpler.add("places of names and values (Electura puts them itself)");
            }
        }
        for e in sheet.items("moduleinsts", "moduleinst") {
            let Some(module) = self.modules.get(e.get("module")).copied() else {
                self.notes.about("The module of these blocks is not in the file: ", &[e.get("name")], ".");
                continue;
            };
            let block = Block { id: self.ids.next("b"), name: e.get("name").to_string(), sheet: scopes[module].sheets.first().cloned().unwrap_or_default(), ..Default::default() };
            page.add_block(block, e, scopes[module].element);
        }
        let nets = &scopes[at].by_name;
        let mut unplaced = 0;
        for n in sheet.items("nets", "net") {
            let Some(net) = nets.get(n.get("name")).copied() else { continue };
            for e in n.items("segment", "wire") {
                let (a, b) = (frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"));
                let pts = crate::shape::along(a, b, crate::shape::curve_of(e));
                page.wiring.lines.extend(pts.windows(2).filter(|w| w[0] != w[1]).map(|w| Line { a: w[0], b: w[1], net, gone: false }));
            }
            for e in n.items("segment", "label") {
                page.labels.push((net, frame.at(e, "x", "y"), Rot::of(e).direction()));
            }
            for e in n.items("segment", "pinref") {
                let key = (e.get("part").to_string(), e.get("gate").to_string(), e.get("pin").to_string());
                let Some(contact) = page.contacts.get(&key).copied() else {
                    unplaced += usize::from(scopes[at].parts.contains_key(e.get("part")));
                    continue;
                };
                page.wiring.contacts[contact].net = Some(net);
            }
            for e in n.items("segment", "portref") {
                if let Some(contact) = page.ports.get(&(e.get("moduleinst").to_string(), e.get("port").to_string())) {
                    page.wiring.contacts[*contact].net = Some(net);
                }
            }
        }
        if unplaced > 0 {
            self.notes.say(format!("{unplaced} connections are to pins that are not on their sheet: they are left out."));
        }
        if page.wiring.lines.len() > MAX_ON_SHEET || page.wiring.contacts.len() > MAX_ON_SHEET {
            return Err(format!("a sheet has more than {MAX_ON_SHEET} lines or pins, the most that is read"));
        }
        let info = &scopes[at];
        for (key, contact) in &page.contacts {
            let (Some(net), Some(part)) = (page.wiring.contacts[*contact].net, info.parts.get(key.0.as_str())) else { continue };
            if part.role == Role::Supply {
                let index = page.sheet.parts.iter().position(|p| part.ids.contains(&p.id));
                page.supplies.extend(index.map(|i| (i, net)));
            }
        }
        page.supplies.sort_unstable();
        self.buses(sheet, &frame, &mut page);
        self.plain(sheet, &frame, &mut page);
        let scope = &mut scopes[at];
        for (key, contact) in &page.contacts {
            let (Some(net), Some(part)) = (page.wiring.contacts[*contact].net, scope.parts.get(key.0.as_str())) else { continue };
            let id = page.sheet.parts.iter().find(|p| part.ids.contains(&p.id) && part.device.unit(&key.1).is_some_and(|u| u as u32 + 1 == p.unit)).map(|p| p.id.clone());
            let numbers = part.device.numbers(&key.1, &key.2);
            if let Some(id) = id {
                scope.nets[net].pins.extend(numbers.into_iter().map(|n| (String::new(), id.clone(), n)));
            }
        }
        Ok(page)
    }

    fn buses(&mut self, sheet: &Element, frame: &Frame, page: &mut Page) {
        for b in sheet.items("busses", "bus") {
            let text = bus_name(b.get("name"));
            if text.is_none() && !b.get("name").starts_with("B$") {
                self.notes.say(format!("The bus '{}' has a name Electura cannot read as a list of nets: it is drawn without a name.", b.get("name")));
            }
            for segment in b.all("segment") {
                let mut wires = Vec::new();
                for e in segment.all("wire") {
                    let (p, q) = (frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"));
                    if p != q && page.sheet.wires.len() < MAX_ON_SHEET {
                        wires.push(Wire { id: self.ids.next("w"), x1: p[0], y1: p[1], x2: q[0], y2: q[1], bus: true });
                    }
                }
                let mut spots: Vec<([f64; 2], i32)> = segment.all("label").map(|l| (frame.at(l, "x", "y"), Rot::of(l).direction())).collect();
                if let (true, Some(w)) = (spots.is_empty(), wires.first()) {
                    spots.push(([w.x1, w.y1], 0));
                }
                for (p, rot) in spots {
                    let near = |w: &Wire| electura_core::geom::closest_on_segment(p, [w.x1, w.y1], [w.x2, w.y2]);
                    let far = |q: [f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
                    let spot = wires.iter().map(near).min_by(|a, b| far(*a).total_cmp(&far(*b)));
                    if let (Some(q), Some(text)) = (spot, &text) {
                        let q = q.map(|v| crate::shape::round(v, 1e4));
                        page.sheet.labels.push(Label { id: self.ids.next("l"), x: q[0], y: q[1], rot, text: text.clone(), kind: LabelKind::Local, dir: PortDir::Passive });
                    }
                }
                page.sheet.wires.extend(wires);
            }
        }
    }

    /// Texts and lines that are only drawn.
    fn plain(&mut self, sheet: &Element, frame: &Frame, page: &mut Page) {
        for e in sheet.all("plain").flat_map(|p| &p.children) {
            if e.name != "text" {
                self.notes.lost.add("lines and shapes drawn on schematic sheets");
                continue;
            }
            if is_placeholder(e) {
                self.notes.lost.add("fields on schematic sheets (sheet number, date)");
                continue;
            }
            let Some(converted) = convert(e, frame) else { continue };
            if let Some(how) = converted.simpler.filter(|h| *h == "turned text") {
                self.notes.simpler.add(how);
            }
            let Some(Graphic::Text { x, y, size, anchor, .. }) = converted.drawn.first().map(|d| &d.shape) else { continue };
            let widest = e.text.lines().map(|l| l.trim().chars().count()).max().unwrap_or(0) as f64 * size * 0.6;
            let left = match anchor.as_str() {
                "start" => *x,
                "end" => x - widest,
                _ => x - widest / 2.0,
            };
            let round = |v: f64| crate::shape::round(v, 100.0);
            page.sheet.texts.push(Text { id: self.ids.next("t"), x: round(left), y: round(y - size / 2.0), text: e.text.trim_end().to_string(), size: round(*size), ..Default::default() });
        }
    }

    /// Gates that are on no sheet but have supply pins are connected all the same, to the net of
    /// the name of the pin. They come below what is drawn.
    fn place_supply_units(&mut self, scope: &mut Scope<'a>, pages: &mut [Page]) {
        let Some(page) = pages.first_mut() else { return };
        let mut wanted: Vec<(&'a str, &'a str)> = Vec::new();
        for (name, info) in &scope.parts {
            // A part that is nowhere at all is left over in the file.
            if info.placed.is_empty() || info.role != Role::Part {
                continue;
            }
            for (gate, symbol) in &info.device.gates {
                let supplied = |p: &Element| p.get("direction") == "pwr" && scope.by_name.contains_key(p.get("name").split('@').next().unwrap_or(""));
                if !info.placed.contains(gate) && symbol.all("pin").any(supplied) {
                    wanted.push((name, gate));
                }
            }
        }
        wanted.sort_by(|a, b| natural_cmp(a.0, b.0).then(a.1.cmp(b.1)));
        let (mut x, bottom) = (MARGIN + 40.0, page.bottom());
        let mut placed = Vec::new();
        for (name, gate) in wanted {
            let Some(info) = scope.parts.get_mut(name) else { continue };
            info.placed.insert(gate);
            let before = page.wiring.contacts.len();
            page.add_part(info, gate, [x, ((bottom + 100.0) / 10.0).ceil() * 10.0], Rot::default(), self.ids.next("p"), self.notes);
            x += 100.0;
            placed.push(name.to_string());
            let id = info.ids.last().cloned().unwrap_or_default();
            let pins: Vec<(String, usize)> = page.contacts.iter().filter(|(k, i)| k.0 == name && k.1 == gate && **i >= before).map(|(k, i)| (k.2.clone(), *i)).collect();
            for (pin, contact) in pins {
                if let Some(net) = scope.by_name.get(pin.split('@').next().unwrap_or("")) {
                    page.wiring.contacts[contact].net = Some(*net);
                    let numbers = info.device.numbers(gate, &pin);
                    scope.nets[*net].pins.extend(numbers.into_iter().map(|n| (String::new(), id.clone(), n)));
                }
            }
        }
        placed.dedup();
        self.notes.about("The supply pins of these parts are on no sheet in Eagle, which connects them by their name. They are drawn now, below the others: ", &placed, ".");
    }

    /// Labels where the file has them, and where a net would fall apart or lose its name.
    fn label(&mut self, scope: &mut Scope<'a>, page: &mut Page, groups: &[Vec<Group>], directions: &HashMap<String, PortDir>) {
        let mut labelled: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut labels: Vec<(usize, [f64; 2], i32)> = Vec::new();
        for (net, p, rot) in std::mem::take(&mut page.labels) {
            if let Some((group, spot)) = page.wiring.label_at(&groups[net], net, p) {
                let first = labelled.insert((net, group));
                let end = page.wiring.end_near(&groups[net][group], net, spot).filter(|_| first);
                let (spot, rot) = end.unwrap_or((spot, rot));
                if !labels.iter().any(|l| l.0 == net && l.1 == spot) {
                    labels.push((net, spot, rot));
                }
            }
        }
        for (n, groups) in groups.iter().enumerate() {
            let net = &scope.nets[n];
            if net.pieces < 2 && is_made_up(&net.name) && !directions.contains_key(&net.text) {
                continue;
            }
            for (g, group) in groups.iter().enumerate() {
                let named = group.contacts.iter().any(|c| page.wiring.contacts[*c].names) && net.global;
                if named || labelled.contains(&(n, g)) {
                    continue;
                }
                if let Some((p, rot)) = page.wiring.new_label(group, n) {
                    labels.push((n, p, rot));
                    self.added += 1;
                }
            }
        }
        for (n, p, rot) in labels {
            let net = &mut scope.nets[n];
            let port = directions.get(&net.text).filter(|_| !net.has_port_label);
            let kind = match port {
                Some(_) => LabelKind::Port,
                None if net.global => LabelKind::Global,
                None => LabelKind::Local,
            };
            net.has_port_label |= port.is_some();
            page.sheet.labels.push(Label { id: self.ids.next("l"), x: p[0], y: p[1], rot, text: net.text.clone(), kind, dir: port.copied().unwrap_or_default() });
        }
    }

    /// Every place a module is shown, from the top.
    fn follow_instances(&mut self, scopes: &[Scope<'a>]) -> Result<(), String> {
        self.instances.push(Instance { scope: 0, blocks: Vec::new(), name: String::new(), offset: None, parent: None, ports: HashMap::new() });
        let mut at = 0;
        while at < self.instances.len() {
            let (scope, blocks, name) = (self.instances[at].scope, self.instances[at].blocks.clone(), self.instances[at].name.clone());
            for (sheet, element) in scopes[scope].sheets.iter().zip(scopes[scope].element.items("sheets", "sheet")) {
                for m in element.items("moduleinsts", "moduleinst") {
                    let Some(module) = self.modules.get(m.get("module")).copied() else { continue };
                    let on_way = |mut i: usize| loop {
                        if self.instances[i].scope == module {
                            break true;
                        }
                        match self.instances[i].parent {
                            Some(p) => i = p,
                            None => break false,
                        }
                    };
                    if on_way(at) {
                        return Err(format!("the module '{}' contains itself", m.get("module")));
                    }
                    let mut path = blocks.clone();
                    path.extend(self.sheet_block(scope, sheet));
                    if path.len() > MAX_DEPTH + 1 || self.instances.len() >= MAX_INSTANCES {
                        return Err(format!("there are more than {MAX_INSTANCES} instances of modules, or they are more than {MAX_DEPTH} deep"));
                    }
                    let Some(block) = self.project.sheet(sheet).and_then(|s| s.blocks.iter().find(|b| b.name == m.get("name"))) else { continue };
                    path.push(block.id.clone());
                    let ports = element
                        .items("nets", "net")
                        .flat_map(|n| n.items("segment", "portref").filter(|p| p.get("moduleinst") == m.get("name")).map(|p| (p.get("port").to_string(), n.get("name").to_string())))
                        .collect();
                    let own = if name.is_empty() { m.get("name").to_string() } else { format!("{name}:{}", m.get("name")) };
                    let offset = m.get("offset").parse().ok().filter(|o| *o > 0);
                    self.instances.push(Instance { scope: module, blocks: path, name: own, offset, parent: Some(at), ports });
                }
            }
            at += 1;
        }
        Ok(())
    }

    /// The block on the overview that shows one of several sheets.
    fn sheet_block(&self, scope: usize, sheet: &str) -> Option<String> {
        if scope > 0 || *sheet == self.project.root {
            return None;
        }
        self.project.sheets[0].blocks.iter().find(|b| b.sheet == sheet).map(|b| b.id.clone())
    }

    /// References, for each instance of a module its own.
    fn name_parts(&mut self, scopes: &[Scope<'a>]) {
        let mut shown = vec![0; scopes.len()];
        self.instances.iter().for_each(|i| shown[i.scope] += 1);
        let mut references: HashMap<&str, String> = HashMap::new();
        let mut elsewhere: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for instance in &self.instances {
            for info in scopes[instance.scope].parts.values() {
                let name = info.element.get("name");
                let reference = if instance.scope == 0 { name.to_string() } else { module_reference(name, &instance.name, instance.offset) };
                let reference = if info.role == Role::Part && !reference.starts_with('#') { reference } else { format!("#{}", reference.trim_start_matches('#')) };
                for id in &info.ids {
                    if shown[instance.scope] > 1 {
                        elsewhere.entry(path_key(&instance.blocks)).or_default().insert(id.clone(), reference.clone());
                    }
                    references.entry(id).or_insert_with(|| reference.clone());
                }
            }
        }
        for part in self.project.sheets.iter_mut().flat_map(|s| &mut s.parts) {
            if let Some(r) = references.get(part.id.as_str()) {
                part.reference = r.clone();
            }
        }
        self.project.instance_refs = elsewhere;
    }

    fn variants(&mut self, schematic: &Element, scopes: &[Scope<'a>], list: &Netlist) {
        let sources: HashMap<&str, String> = list.components.iter().filter_map(|c| Some((c.reference.as_str(), c.sources().into_iter().next()?))).collect();
        for (i, v) in schematic.items("variantdefs", "variantdef").enumerate() {
            let mut fitted = BTreeMap::new();
            for instance in &self.instances {
                for info in scopes[instance.scope].parts.values().filter(|p| p.role == Role::Part) {
                    let Some(of) = info.element.all("variant").find(|x| x.get("name") == v.get("name")) else { continue };
                    let name = info.element.get("name");
                    let reference = if instance.scope == 0 { name.to_string() } else { module_reference(name, &instance.name, instance.offset) };
                    if of.get("populate") == "no" {
                        fitted.extend(sources.get(reference.as_str()).map(|s| (s.clone(), false)));
                    } else if !of.get("value").is_empty() && of.get("value") != info.element.get("value") || !of.get("technology").is_empty() && of.get("technology") != info.element.get("technology") {
                        self.notes.lost.add("values that a part has in a variant (a configuration only says what is fitted)");
                    }
                }
            }
            self.project.configurations.push(Configuration { id: format!("c{}", i + 1), name: v.get("name").to_string(), layout: None, fitted, ..Default::default() });
        }
    }

    /// The name the board has for a net: that of the outermost net it is connected to.
    fn outer_name(&self, mut instance: usize, net: &str) -> String {
        let mut net = net.to_string();
        loop {
            let i = &self.instances[instance];
            match (i.parent, i.ports.get(&net)) {
                (Some(parent), Some(outer)) => {
                    net = outer.clone();
                    instance = parent;
                }
                (None, _) => return net,
                (Some(_), None) => return format!("{}:{net}", i.name),
            }
        }
    }

    /// Work out the nets of the project and hold them against those of the file.
    fn compare(&mut self, scopes: &[Scope<'a>], list: &Netlist) -> Read {
        let mut read = Read::default();
        let mut found: BTreeMap<String, BTreeSet<Option<usize>>> = BTreeMap::new();
        let mut sheet_of: HashMap<&str, &str> = HashMap::new();
        for s in &self.project.sheets {
            sheet_of.extend(s.parts.iter().map(|p| (p.id.as_str(), s.id.as_str())));
        }
        let mut stated: BTreeSet<String> = BTreeSet::new();
        let mut class_of: BTreeMap<String, u32> = BTreeMap::new();
        let mut also: Vec<(String, String)> = Vec::new();
        for (i, instance) in self.instances.iter().enumerate() {
            let scope = &scopes[instance.scope];
            for net in &scope.nets {
                let outer = self.outer_name(i, &net.name);
                also.extend(net.also.iter().map(|n| (self.outer_name(i, n), outer.clone())));
                if instance.scope == 0 || !class_of.contains_key(&outer) {
                    class_of.insert(outer.clone(), net.class);
                }
                let of = found.entry(outer).or_default();
                for (_, part, number) in &net.pins {
                    let mut path = instance.blocks.clone();
                    path.extend(sheet_of.get(part.as_str()).and_then(|s| self.sheet_block(instance.scope, s)));
                    let key = format!("{}|{part}|{number}", path_key(&path));
                    of.insert(list.item_nets.get(&key).copied());
                    stated.insert(key);
                }
            }
        }
        // A net of the project may have pins of one net of the file only, and none that has no net.
        let mut wrong: BTreeSet<String> = BTreeSet::new();
        let mut owner: HashMap<usize, &str> = HashMap::new();
        for (name, nets) in &found {
            if nets.len() > 1 || nets.contains(&None) {
                wrong.insert(name.clone());
            }
            for n in nets.iter().flatten() {
                if let Some(other) = owner.insert(*n, name) {
                    wrong.extend([other.to_string(), name.clone()]);
                }
            }
        }
        let pins = |key: &str| key.matches('|').count() == 2;
        for (key, n) in list.item_nets.iter().filter(|(k, _)| pins(k) && !stated.contains(*k)) {
            let (path, rest) = key.split_once('|').unwrap_or((key, ""));
            let (part, _) = rest.split_once('|').unwrap_or((rest, ""));
            let symbol = self.project.sheets.iter().flat_map(|s| &s.parts).find(|p| p.id == part).and_then(|p| self.project.symbols.get(&p.symbol));
            if let (Some(name), Some(false), false) = (owner.get(n), symbol.map(|s| s.power), path.is_empty()) {
                wrong.insert(name.to_string());
            }
        }
        let wrong: Vec<String> = wrong.into_iter().collect();
        self.notes.about("These nets are not connected in quite the same way as in Eagle, check them: ", &wrong, ".");
        for (name, nets) in &found {
            let ours = nets.iter().flatten().next().and_then(|n| list.nets.get(*n)).map_or_else(|| net_name(name), |n| n.name.clone());
            read.members.push((class_of.get(name).copied().unwrap_or(0), ours.clone()));
            read.nets.insert(name.clone(), ours);
        }
        for (name, other) in also {
            if let Some(ours) = read.nets.get(&other).cloned() {
                read.nets.entry(name).or_insert(ours);
            }
        }
        read
    }
}

/// Nets that share a pin are one net, whatever they are called: another name → the name that
/// stays. Eagle can leave a design like that when pins are put on each other.
fn one_net_for_each_pin(scope: &Element) -> BTreeMap<&str, &str> {
    let mut on: HashMap<(&str, &str, &str), &str> = HashMap::new();
    let mut same: BTreeMap<&str, &str> = BTreeMap::new();
    fn last<'a>(same: &BTreeMap<&'a str, &'a str>, mut name: &'a str) -> &'a str {
        while let Some(next) = same.get(name) {
            name = next;
        }
        name
    }
    for n in scope.items("sheets", "sheet").flat_map(|s| s.items("nets", "net")) {
        for p in n.items("segment", "pinref") {
            let Some(other) = on.insert((p.get("part"), p.get("gate"), p.get("pin")), n.get("name")) else { continue };
            let (a, b) = (last(&same, other), last(&same, n.get("name")));
            if a != b {
                // A name someone gave goes before one Eagle made up.
                let (from, to) = if is_made_up(a) && !is_made_up(b) { (a, b) } else { (b, a) };
                same.insert(from, to);
            }
        }
    }
    same.keys().map(|name| (*name, last(&same, name))).collect()
}

fn ports_of(module: &Element) -> impl Iterator<Item = &Element> {
    module.items("ports", "port")
}

fn port_direction(direction: &str) -> PortDir {
    match direction {
        "in" => PortDir::In,
        "out" | "oc" | "hiz" => PortDir::Out,
        "io" | "" => PortDir::Bidir,
        _ => PortDir::Passive,
    }
}

/// Attributes that Electura knows under a name of its own.
fn prop_key(name: &str) -> String {
    match name.to_uppercase().as_str() {
        "MPN" | "MANUFACTURER_PART_NUMBER" | "MANUFACTURER_NAME_PN" => "mpn",
        "MF" | "MFR" | "MANUFACTURER" => "manufacturer",
        "LCSC" | "LCSC_PART" | "LCSC_PART_NUMBER" => "lcsc",
        "MOUSER" | "MOUSER_PART_NUMBER" | "MOUSER-PART-NUMBER" | "MOUSER_PN" | "MOUSER-PN" => "mouser",
        "DIGIKEY" | "DIGI-KEY" | "DIGIKEY_PART_NUMBER" | "DIGI-KEY_PART_NUMBER" | "DIGIKEY-PART-NUMBER" | "DIGIKEY_PN" | "DIGI-KEY_PN" | "DIGIKEY-PN" => "digikey",
        "DATASHEET" => "datasheet",
        _ => return name.to_string(),
    }
    .to_string()
}

impl Page {
    /// Put a gate of a part on the sheet. False when the library does not have it.
    fn add_part(&mut self, info: &mut PartInfo, gate: &str, p: [f64; 2], rot: Rot, id: String, notes: &mut Notes) -> bool {
        let Some(unit) = info.device.unit(gate) else { return false };
        let e = info.element;
        let technology = e.get("technology");
        let shown = || crate::library::shown_name(e.get("deviceset"), e.get("device"), technology);
        let value = match (e.attr("value"), info.role) {
            (_, Role::Drawing) => String::new(),
            (_, Role::Supply | Role::LocalSupply) => info.device.gates[unit].1.child("pin").map(|p| p.get("name").to_string()).unwrap_or_default(),
            (Some(v), _) => v.to_string(),
            (None, _) if info.device.set.get("uservalue") == "yes" => String::new(),
            (None, _) => shown(),
        };
        let mut part = Part { id: id.clone(), symbol: info.symbol.clone(), x: p[0], y: p[1], rot: rot.quarter(), mirror: rot.mirror, unit: unit as u32 + 1, value, ..Default::default() };
        let set = info.device.device.into_iter().flat_map(|d| d.items("technologies", "technology")).find(|t| t.get("name") == technology);
        for a in set.into_iter().flat_map(|t| t.all("attribute")).chain(e.all("attribute")) {
            let (name, value) = (a.get("name"), a.get("value").trim());
            if name.is_empty() || name.starts_with('_') {
                continue;
            }
            if value.is_empty() {
                part.props.remove(&prop_key(name));
            } else {
                part.props.insert(prop_key(name), value.to_string());
            }
        }
        if e.all("spice").next().is_some() || e.child("pinmapping").is_some() {
            notes.lost.add("simulation models of parts");
        }
        for pin in info.device.gates[unit].1.all("pin") {
            let q = Frame::SYMBOL.at(pin, "x", "y");
            let (x, y) = part.transform(q[0], q[1]);
            // The line of the pin runs to the symbol, a label the other way.
            let way = Rot::of(pin).place(1.0, 0.0);
            let (ox, oy) = part.transform(way.0, -way.1);
            let out = (((part.y - oy).atan2(part.x - ox).to_degrees() / 90.0).round() as i32).rem_euclid(4) * 90;
            let round = |v: f64| crate::shape::round(v, 1e4);
            self.contacts.insert((e.get("name").to_string(), gate.to_string(), pin.get("name").to_string()), self.wiring.contacts.len());
            self.wiring.contacts.push(Contact { at: [round(x), round(y)], net: None, out, names: info.role == Role::Supply });
        }
        info.ids.push(id);
        self.sheet.parts.push(part);
        true
    }

    /// Put an instance of a module on the sheet. Its ports are 5.08 mm outside the rectangle Eagle
    /// gives, so the block is that much larger.
    fn add_block(&mut self, mut block: Block, e: &Element, module: &Element) {
        const REACH: f64 = 5.08;
        let rot = Rot::of(e);
        let (x, y) = (e.n("x"), e.n("y"));
        let (hw, hh) = (module.n("dx").abs().max(5.08) / 2.0 + REACH, module.n("dy").abs().max(5.08) / 2.0 + REACH);
        let place = |px: f64, py: f64| {
            let (dx, dy) = rot.place(px, py);
            Frame::SYMBOL.point(x + dx, y + dy)
        };
        let (a, b) = (place(-hw, -hh), place(hw, hh));
        (block.x, block.y) = (a[0].min(b[0]), a[1].min(b[1]));
        (block.w, block.h) = (units((a[0] - b[0]).abs() * electura_core::MM_PER_UNIT), units((a[1] - b[1]).abs() * electura_core::MM_PER_UNIT));
        for port in ports_of(module) {
            let along = port.n("coord");
            let p = match port.get("side") {
                "left" => place(-hw, along),
                "right" => place(hw, along),
                "top" => place(along, hh),
                _ => place(along, -hh),
            };
            let near = |v: f64, w: f64| (v - w).abs() < 0.01;
            let (side, pos, out) = if near(p[0], block.x) {
                (Side::Left, p[1] - block.y, 180)
            } else if near(p[0], block.x + block.w) {
                (Side::Right, p[1] - block.y, 0)
            } else if near(p[1], block.y) {
                (Side::Top, p[0] - block.x, 270)
            } else {
                (Side::Bottom, p[0] - block.x, 90)
            };
            let name = port.get("name");
            block.pins.push(BlockPin { name: bus_name(name).unwrap_or_else(|| net_name(name)), side, pos: crate::shape::round(pos, 1e4) });
            self.ports.insert((e.get("name").to_string(), name.to_string()), self.wiring.contacts.len());
            self.wiring.contacts.push(Contact { at: p, net: None, out, names: false });
        }
        self.sheet.blocks.push(block);
    }

    fn points(&self) -> Vec<[f64; 2]> {
        let mut out: Vec<[f64; 2]> = self.wiring.lines.iter().flat_map(|l| [l.a, l.b]).collect();
        out.extend(self.wiring.contacts.iter().map(|c| c.at));
        out.extend(self.sheet.parts.iter().map(|p| [p.x, p.y]));
        out.extend(self.sheet.wires.iter().flat_map(|w| [[w.x1, w.y1], [w.x2, w.y2]]));
        out.extend(self.sheet.blocks.iter().flat_map(|b| [[b.x, b.y], [b.x + b.w, b.y + b.h]]));
        out.extend(self.sheet.texts.iter().map(|t| [t.x, t.y]));
        out
    }

    fn bottom(&self) -> f64 {
        self.points().iter().fold(0.0, |m, p| m.max(p[1]))
    }

    /// Move the sheet so that nothing is left of or above the origin, or below `under`. Whole
    /// steps of the grid keep everything on it. Returns where the sheet ends.
    fn settle(&mut self, under: Option<f64>) -> f64 {
        let b = electura_core::geom::points_box(&self.points());
        if !b[0].is_finite() {
            return under.unwrap_or(0.0);
        }
        let step = |from: f64, to: f64| ((to - from) / 10.0).ceil() * 10.0;
        let dx = if b[0] < 0.0 { step(b[0], MARGIN) } else { 0.0 };
        let dy = match under {
            Some(u) => step(b[1], u),
            None if b[1] < 0.0 => step(b[1], MARGIN),
            None => 0.0,
        };
        let shift = |p: &mut [f64; 2]| *p = [crate::shape::round(p[0] + dx, 1e4), crate::shape::round(p[1] + dy, 1e4)];
        self.wiring.lines.iter_mut().for_each(|l| {
            shift(&mut l.a);
            shift(&mut l.b);
        });
        self.wiring.contacts.iter_mut().for_each(|c| shift(&mut c.at));
        self.labels.iter_mut().for_each(|l| shift(&mut l.1));
        let both = |x: &mut f64, y: &mut f64| (*x, *y) = (crate::shape::round(*x + dx, 1e4), crate::shape::round(*y + dy, 1e4));
        self.sheet.parts.iter_mut().for_each(|p| both(&mut p.x, &mut p.y));
        self.sheet.blocks.iter_mut().for_each(|b| both(&mut b.x, &mut b.y));
        self.sheet.texts.iter_mut().for_each(|t| both(&mut t.x, &mut t.y));
        self.sheet.labels.iter_mut().for_each(|l| both(&mut l.x, &mut l.y));
        for w in &mut self.sheet.wires {
            both(&mut w.x1, &mut w.y1);
            both(&mut w.x2, &mut w.y2);
        }
        b[3] + dy
    }
}
