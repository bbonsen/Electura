//! Sheets of a project → `<schematic>`.
//!
//! A block becomes an instance of a module when Eagle can give its parts and nets the names they
//! have: a reference in a module is `BLOCK:R1`, or a number with the same offset for all parts.
//! Every other sheet becomes a sheet of its own for each place it is shown, and its nets are
//! joined by name.

use super::library::{free, gate, tidy};
use super::Shared;
use crate::shape::{mm, number, Rot};
use crate::wiring::{Contact, Line, Wiring};
use crate::xml::Element;
use electura_core::drawing::Align;
use electura_core::netlist::{effective_ref, marks_supply, natural_cmp};
use electura_core::{bus, Block, Label, LabelKind, Part, PortDir, Sheet, Side};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The part of a block outside the rectangle Eagle gives, in schematic units: see the import.
const REACH: f64 = 20.0;

/// A sheet that becomes a module.
struct Module {
    sheet: String,
    name: String,
    /// The path of the first place it is shown, by which its nets are looked up.
    first: String,
    /// Part id → its name in the module.
    names: HashMap<String, String>,
    /// Block id → what its instance adds to the numbers.
    offsets: HashMap<String, Option<u64>>,
    /// Block id → how it is placed, next to the first one.
    turns: HashMap<String, Rot>,
}

/// Where names have to be unique.
#[derive(Default)]
struct Scope {
    /// Eagle's name → the part, its symbol and the units that are drawn.
    parts: BTreeMap<String, PartOut>,
    /// Names of nets in a module; elsewhere those of the whole design are used.
    module: Option<HashMap<usize, String>>,
    made_up: usize,
    buses: usize,
}

struct PartOut {
    element: Element,
    symbol: String,
    reference: String,
    units: BTreeSet<u32>,
}

pub(super) fn write(shared: &mut Shared) -> Element {
    let project = shared.project;
    let modules = modules(shared);
    let in_module: HashSet<&str> = modules.iter().map(|m| m.sheet.as_str()).collect();
    shared.inner = shared.list.instances.iter().filter(|i| in_module.contains(i.sheet.as_str())).map(|i| format!("{}/", i.name)).collect();
    let mut top = Scope::default();
    let mut sheets = Vec::new();
    let instances: Vec<_> = shared.list.instances.iter().map(|i| (i.key.clone(), i.sheet.clone(), i.name.clone())).filter(|i| !in_module.contains(i.1.as_str())).collect();
    let empty = |s: &Sheet| s.parts.is_empty() && s.wires.is_empty() && s.labels.is_empty() && s.texts.is_empty() && s.blocks.iter().all(|b| b.pins.is_empty() && !in_module.contains(b.sheet.as_str()));
    let mut flat = Vec::new();
    for (key, id, path) in &instances {
        let Some(sheet) = project.sheet(id) else { continue };
        // An overview that only shows the other sheets is what Eagle has anyway.
        if instances.len() > 1 && empty(sheet) {
            continue;
        }
        if sheet.blocks.iter().any(|b| !b.pins.is_empty() && !in_module.contains(b.sheet.as_str())) {
            flat.push(sheet.name.clone());
        }
        let named = instances.len() > 1 || key != "/";
        let mut e = write_sheet(shared, &mut top, key, sheet, &modules);
        if named {
            let shown = if instances.iter().filter(|i| i.1 == *id).count() > 1 { path.trim_start_matches('/').to_string() } else { sheet.name.clone() };
            e.children.insert(0, Element { text: shown, ..Element::new("description") });
        }
        sheets.push(e);
    }
    shared.notes.about("The blocks on these sheets could not be modules of Eagle, which names the parts in a module BLOCK:R1 and needs room for the ports. What is in them is on sheets of its own, joined by the names of the nets: ", &flat, ".");
    let mut module_elements = Vec::new();
    for m in &modules {
        module_elements.push(write_module(shared, m, &modules));
    }
    let variants = project.configurations.iter().map(|c| Element::new("variantdef").with("name", tidy(&c.name, &c.id)));
    let variants = Element::new("variantdefs").inside(variants);
    if project.configurations.iter().any(|c| c.layout.is_some()) {
        shared.notes.say("Configurations with a layout of their own only keep what is fitted.");
    }
    Element::new("schematic").with("xreflabel", "%F%N/%S.%C%R").with("xrefpart", "/%S.%C%R").inside([
        shared.libraries.element(false),
        Element::new("attributes"),
        variants,
        shared.classes_element(),
        Element::new("modules").inside(module_elements),
        Element::new("parts").inside(top.parts.into_values().map(|p| p.element)),
        Element::new("sheets").inside(sheets),
    ])
}

// ---------------------------------------------------------------------------------------------
// Modules
// ---------------------------------------------------------------------------------------------

/// The sheets Eagle can have as modules.
fn modules(shared: &Shared) -> Vec<Module> {
    let project = shared.project;
    let list = &shared.list;
    let mut out: Vec<Module> = Vec::new();
    // Modules have their names from the whole design.
    let all: Vec<&Block> = project.sheets.iter().flat_map(|s| &s.blocks).collect();
    'sheets: for sheet in project.sheets.iter().filter(|s| s.id != project.root && s.blocks.is_empty()) {
        let shown: Vec<_> = list.instances.iter().filter(|i| i.sheet == sheet.id).collect();
        let blocks: Vec<(&str, &Block)> = shown.iter().filter_map(|i| i.key.rsplit_once('/')).filter_map(|(parent, id)| Some((parent, *all.iter().find(|b| b.id == id)?))).collect();
        if blocks.is_empty() || blocks.len() != shown.len() {
            continue;
        }
        let name_of = |b: &Block| tidy(&b.name, "BLOCK");
        for (parent, b) in &blocks {
            let parent = if parent.is_empty() { "/" } else { parent };
            let twice = list.instances.iter().filter(|i| list.instances.iter().any(|p| p.key == parent && p.sheet == i.sheet)).count() > 1;
            let alone = all.iter().filter(|o| name_of(o) == name_of(b)).count() == 1;
            if twice || !alone || b.pins.is_empty() || b.w < 2.0 * REACH + 20.0 || b.h < 2.0 * REACH + 20.0 || b.pins.iter().any(|p| bus::is_bus(&p.name)) {
                continue 'sheets;
            }
        }
        // Names that count outside have no place in a module.
        let outside = sheet.labels.iter().any(|l| l.kind == LabelKind::Global || bus::is_bus(&l.text)) || sheet.wires.iter().any(|w| w.bus);
        let implied = sheet.parts.iter().filter_map(|p| project.symbols.get(&p.symbol)).any(|s| s.power || s.pins.iter().any(|p| p.hidden && p.kind == electura_core::PinType::PowerIn && !p.name.trim().is_empty()));
        if outside || implied {
            continue;
        }
        // Each net of the module has one port at most.
        let first = shown[0].key.clone();
        let mut ports: HashMap<usize, &str> = HashMap::new();
        for l in sheet.labels.iter().filter(|l| l.kind == LabelKind::Port) {
            if let Some(n) = list.item_nets.get(&format!("{first}|{}", l.id)) {
                if ports.insert(*n, l.text.trim()).is_some_and(|before| before != l.text.trim()) {
                    continue 'sheets;
                }
            }
        }
        let turns: Option<HashMap<String, Rot>> = blocks.iter().map(|(_, b)| Some((b.id.clone(), turned(blocks[0].1, b)?))).collect();
        let Some(turns) = turns else { continue };
        let Some((names, offsets)) = module_names(shared, sheet, &shown.iter().map(|i| i.key.as_str()).zip(blocks.iter().map(|b| b.1)).collect::<Vec<_>>()) else { continue };
        let name = free(&tidy(&sheet.name, "MODULE"), |n| out.iter().any(|m| m.name == n));
        out.push(Module { sheet: sheet.id.clone(), name, first, names, offsets, turns });
    }
    out
}

/// How a block is placed when `like` is placed upright: Eagle draws all instances of a module the
/// same, turned or mirrored. `None` when it has its ports in other places.
fn turned(like: &Block, block: &Block) -> Option<Rot> {
    let ports = |b: &Block| -> BTreeMap<String, (f64, f64)> {
        let place = |p| {
            let (x, y) = b.pin_point(p);
            (x - b.x - b.w / 2.0, b.y + b.h / 2.0 - y)
        };
        b.pins.iter().map(|p| (p.name.trim().to_string(), place(p))).collect()
    };
    let (from, to) = (ports(like), ports(block));
    let same = |a: f64, b: f64| (a - b).abs() < 0.05;
    let all = [false, true].into_iter().flat_map(|mirror| [0.0, 90.0, 180.0, 270.0].map(|angle| Rot { mirror, spin: false, angle }));
    all.into_iter().find(|rot| {
        let (w, h) = if rot.angle % 180.0 == 0.0 { (like.w, like.h) } else { (like.h, like.w) };
        let at = |name: &String, (x, y): (f64, f64)| to.get(name).is_some_and(|q| { let p = rot.place(x, y); same(p.0, q.0) && same(p.1, q.1) });
        same(w, block.w) && same(h, block.h) && from.len() == to.len() && from.iter().all(|(n, p)| at(n, *p))
    })
}

/// Names for the parts of a sheet from which Eagle makes the references they have.
type ModuleNames = (HashMap<String, String>, HashMap<String, Option<u64>>);

fn module_names(shared: &Shared, sheet: &Sheet, shown: &[(&str, &Block)]) -> Option<ModuleNames> {
    let split = |r: &str| {
        let letters = r.trim_end_matches(|c: char| c.is_ascii_digit());
        r[letters.len()..].parse::<u64>().ok().map(|n| (letters.to_string(), n))
    };
    let mut names: HashMap<String, String> = HashMap::new();
    let mut offsets = HashMap::new();
    for (key, block) in shown {
        let inner = format!("{}:", tidy(&block.name, "BLOCK"));
        let refs: Vec<(&Part, &str)> = sheet.parts.iter().map(|p| (p, effective_ref(shared.project, key, p))).collect();
        let parts: Vec<_> = refs.iter().filter(|(_, r)| !r.starts_with('#')).collect();
        // A part whose other units are elsewhere cannot be in a module.
        if parts.iter().any(|(_, r)| shared.list.components.iter().any(|c| c.reference == *r && c.units.iter().any(|u| u.path != *key))) {
            return None;
        }
        let offset = if parts.iter().all(|(_, r)| r.starts_with(&inner)) {
            None
        } else {
            let numbers: Vec<(String, u64)> = parts.iter().map(|(_, r)| split(r)).collect::<Option<_>>()?;
            let known = parts.iter().zip(&numbers).find_map(|((p, _), (_, n))| Some((names.get(&p.id)?, n)));
            let offset = match known {
                Some((base, n)) => n.checked_sub(split(base)?.1)?,
                None => numbers.iter().map(|(_, n)| n / 100 * 100).min()?,
            };
            Some(offset).filter(|o| *o > 0)?.into()
        };
        for (p, r) in &refs {
            let base = match (r.strip_prefix('#'), offset) {
                (Some(r), _) => tidy(r.strip_prefix(&inner).unwrap_or(r), "SUPPLY"),
                (None, None) => r[inner.len()..].to_string(),
                (None, Some(o)) => split(r).and_then(|(letters, n)| Some(format!("{letters}{}", n.checked_sub(o)?)))?,
            };
            match names.get(&p.id) {
                // Supply symbols are only drawn: their names do not matter.
                Some(before) if *before != base && !r.starts_with('#') => return None,
                Some(_) => {}
                None => drop(names.insert(p.id.clone(), base)),
            }
        }
        offsets.insert(block.id.clone(), offset);
    }
    Some((names, offsets))
}

fn write_module(shared: &mut Shared, m: &Module, modules: &[Module]) -> Element {
    let project = shared.project;
    let Some(sheet) = project.sheet(&m.sheet) else { return Element::new("module") };
    let places: Vec<(String, &Block)> = shared
        .list
        .instances
        .iter()
        .filter(|i| i.sheet == m.sheet)
        .filter_map(|i| Some((i.key.clone(), project.sheets.iter().flat_map(|s| &s.blocks).find(|b| i.key.ends_with(&format!("/{}", b.id)))?)))
        .collect();
    let block = places[0].1;
    // What nets are called inside: after the port, or after a label.
    let mut names: HashMap<usize, String> = HashMap::new();
    for kind in [LabelKind::Port, LabelKind::Local] {
        for l in sheet.labels.iter().filter(|l| l.kind == kind) {
            if let Some(n) = shared.list.item_nets.get(&format!("{}|{}", m.first, l.id)) {
                names.entry(*n).or_insert_with(|| tidy(&l.text, "NET"));
            }
        }
    }
    let mut scope = Scope { module: Some(names), ..Default::default() };
    let e = write_sheet(shared, &mut scope, &m.first, sheet, modules);
    // In the board they have the name of the instance in front, unless they go outside.
    let names = scope.module.take().unwrap_or_default();
    let mut inside: Vec<(String, String)> = Vec::new();
    for (key, n) in shared.list.item_nets.iter().filter_map(|(k, n)| Some((k.strip_prefix(&m.first)?.strip_prefix('|')?, n))) {
        if let Some(name) = names.get(n) {
            inside.push((key.to_string(), name.clone()));
        }
    }
    for (key, block) in &places {
        for (item, name) in &inside {
            if let Some(n) = shared.list.item_nets.get(&format!("{key}|{item}")).copied() {
                if !shared.nets.contains_key(&n) {
                    let name = format!("{}:{name}", tidy(&block.name, "BLOCK"));
                    shared.set_net(n, name);
                }
            }
        }
    }
    let ports = block.pins.iter().map(|p| {
        let (side, along) = match p.side {
            Side::Left => ("left", block.h / 2.0 - p.pos),
            Side::Right => ("right", block.h / 2.0 - p.pos),
            Side::Top => ("top", p.pos - block.w / 2.0),
            Side::Bottom => ("bottom", p.pos - block.w / 2.0),
        };
        let dir = sheet.labels.iter().find(|l| l.kind == LabelKind::Port && l.text.trim() == p.name.trim()).map(|l| l.dir).unwrap_or_default();
        let dir = match dir {
            PortDir::In => "in",
            PortDir::Out => "out",
            PortDir::Bidir => "io",
            PortDir::Passive => "pas",
        };
        Element::new("port").with("name", tidy(&p.name, "PORT")).with("side", side).with("coord", number(mm(along))).with("direction", dir)
    });
    let (dx, dy) = (mm(block.w - 2.0 * REACH), mm(block.h - 2.0 * REACH));
    Element::new("module").with("name", m.name.as_str()).with("prefix", "").with("dx", number(dx)).with("dy", number(dy)).inside([
        Element::new("ports").inside(ports),
        Element::new("variantdefs"),
        Element::new("parts").inside(scope.parts.into_values().map(|p| p.element)),
        Element::new("sheets").inside([e]),
    ])
}

// ---------------------------------------------------------------------------------------------
// One sheet
// ---------------------------------------------------------------------------------------------

/// A property as an attribute of Eagle; the ones Electura knows have usual names there.
fn attribute_name(key: &str) -> String {
    match key {
        "mpn" => "MPN".to_string(),
        "manufacturer" => "MF".to_string(),
        "lcsc" => "LCSC".to_string(),
        "mouser" => "MOUSER".to_string(),
        "digikey" => "DIGIKEY".to_string(),
        "datasheet" => "DATASHEET".to_string(),
        _ => tidy(key, "ATTRIBUTE"),
    }
}

/// Add a part to the scope, or a unit to one that is there. Returns its name.
fn part(shared: &mut Shared, scope: &mut Scope, key: &str, p: &Part, module: Option<&Module>) -> Option<String> {
    let project = shared.project;
    let Some(symbol) = project.symbols.get(&p.symbol) else {
        shared.notes.lost.add("parts whose symbol is not in the project");
        return None;
    };
    let reference = effective_ref(project, key, p).to_string();
    let is_part = !symbol.power && !reference.starts_with('#');
    // Another unit of a part that is there.
    let known = scope.parts.iter_mut().find(|(_, o)| is_part && o.reference == reference && o.symbol == p.symbol && !o.units.contains(&p.unit));
    if let Some((name, known)) = known {
        known.units.insert(p.unit);
        return Some(name.clone());
    }
    let wanted = match module.and_then(|m| m.names.get(&p.id)) {
        Some(name) => name.clone(),
        None => tidy(reference.trim_start_matches('#'), "PART"),
    };
    let name = free(&wanted, |n| scope.parts.contains_key(n));
    if is_part && name != wanted {
        shared.notes.about("These references are used more than once. Eagle needs a name for each part, so they got a number behind them: ", &[&reference], ".");
    }
    let supply = (symbol.power || symbol.prefix.starts_with('#') && symbol.pins.len() == 1).then(|| if p.value.trim().is_empty() { symbol.name.trim() } else { p.value.trim() });
    let component = shared.list.components.iter().find(|c| c.reference == reference).filter(|_| is_part);
    let footprint = component.map(|c| c.footprint.trim().to_string()).filter(|f| !f.is_empty());
    let fp = footprint.and_then(|f| project.footprints.get(&f));
    let placed = shared.libraries.device(&p.symbol, symbol, fp, supply, &mut shared.notes);
    let mut e = Element::new("part").with("name", name.as_str()).with("library", placed.library.as_str()).with("deviceset", placed.set.as_str()).with("device", placed.device.as_str());
    if is_part && !p.value.is_empty() {
        e = e.with("value", p.value.as_str());
    }
    let mut attributes: BTreeMap<String, &str> = BTreeMap::new();
    if is_part {
        for (key, value) in symbol.props.iter().chain(&p.props) {
            if !matches!(key.as_str(), "footprint" | "value") && !value.trim().is_empty() {
                attributes.insert(attribute_name(key), value);
            }
        }
    }
    e.children.extend(attributes.into_iter().map(|(n, v)| Element::new("attribute").with("name", n).with("value", v)));
    if let Some(c) = component {
        for config in &project.configurations {
            let fitted = c.sources().iter().find_map(|s| config.fitted.get(s)).copied().unwrap_or(!p.dnp);
            if !fitted {
                e.children.push(Element::new("variant").with("name", tidy(&config.name, &config.id)).with("populate", "no"));
            }
        }
        shared.parts.entry(reference.clone()).or_insert_with(|| (name.clone(), placed.clone()));
        if module.is_some() {
            // On the board it has its whole reference.
            shared.parts.insert(reference.clone(), (reference.clone(), placed.clone()));
        }
        if p.dnp && project.board.is_none() && project.configurations.is_empty() {
            shared.notes.say("Eagle marks what is not fitted on the board or in a variant: without either, that is not in the files.");
        }
    }
    scope.parts.insert(name.clone(), PartOut { element: e, symbol: p.symbol.clone(), reference, units: [p.unit].into() });
    Some(name)
}

fn at(e: Element, x: f64, y: f64) -> Element {
    e.with("x", number(mm(x))).with("y", number(mm(-y)))
}

fn wire(a: [f64; 2], b: [f64; 2], width: &str, layer: &str) -> Element {
    let n = |v: f64| number(mm(v));
    Element::new("wire").with("x1", n(a[0])).with("y1", n(-a[1])).with("x2", n(b[0])).with("y2", n(-b[1])).with("width", width).with("layer", layer)
}

fn label(l: &Label, everywhere: bool) -> Element {
    let turn = Rot::from_clockwise(f64::from(l.rot), false);
    let e = at(Element::new("label"), l.x, l.y).with("size", "1.778").with("layer", "95");
    e.with_opt("rot", (turn.angle != 0.0).then(|| turn.text())).with_opt("xref", everywhere.then_some("yes"))
}

fn write_sheet(shared: &mut Shared, scope: &mut Scope, key: &str, sheet: &Sheet, modules: &[Module]) -> Element {
    let project = shared.project;
    let module = modules.iter().find(|m| m.sheet == sheet.id);
    let mut wiring = Wiring::default();
    // The nets on this sheet, by a number of their own.
    let mut here: Vec<usize> = Vec::new();
    let mut local = |n: usize| here.iter().position(|h| *h == n).unwrap_or_else(|| {
        here.push(n);
        here.len() - 1
    });
    let net_of = |shared: &Shared, item: &str| shared.list.item_nets.get(&format!("{key}|{item}")).copied();
    let mut references: Vec<Element> = Vec::new();
    let mut instances = Vec::new();
    for p in &sheet.parts {
        let Some(symbol) = project.symbols.get(&p.symbol) else { continue };
        if marks_supply(symbol) {
            shared.notes.lost.add("flags that say a net is supplied");
            continue;
        }
        let Some(name) = part(shared, scope, key, p, module) else { continue };
        let turn = Rot::from_clockwise(f64::from(p.rot.rem_euclid(360)), p.mirror);
        let instance = at(Element::new("instance").with("part", name.as_str()).with("gate", gate(p.unit)), p.x, p.y);
        instances.push(instance.with_opt("rot", (turn.angle != 0.0 || turn.mirror).then(|| turn.text())));
        // The device again, for the names of the pins.
        let supply = (symbol.power || symbol.prefix.starts_with('#') && symbol.pins.len() == 1).then(|| if p.value.trim().is_empty() { symbol.name.trim() } else { p.value.trim() });
        let placed = shared.libraries.names(&p.symbol, supply);
        let mut seen = BTreeSet::new();
        for pin in symbol.pins.iter().filter(|q| q.unit == 0 || q.unit == p.unit) {
            let Some(pin_name) = placed.get(&(if symbol.units > 1 { p.unit } else { 1 }, pin.number.clone())) else { continue };
            if !seen.insert(pin_name.clone()) {
                continue;
            }
            let (x, y) = p.transform(pin.x, pin.y);
            let net = net_of(shared, &format!("{}|{}", p.id, pin.number));
            wiring.contacts.push(Contact { at: [x, y], net: net.map(&mut local), out: 0, names: false });
            references.push(Element::new("pinref").with("part", name.as_str()).with("gate", gate(p.unit)).with("pin", pin_name.as_str()));
        }
    }
    let mut module_instances = Vec::new();
    for b in &sheet.blocks {
        let Some(m) = modules.iter().find(|m| m.sheet == b.sheet) else { continue };
        let name = tidy(&b.name, "BLOCK");
        let e = Element::new("moduleinst").with("name", name.as_str()).with("module", m.name.as_str()).with_opt("offset", m.offsets.get(&b.id).copied().flatten().map(|o| o.to_string()));
        let turn = m.turns.get(&b.id).filter(|t| t.angle != 0.0 || t.mirror).map(Rot::text);
        module_instances.push(at(e, b.x + b.w / 2.0, b.y + b.h / 2.0).with_opt("rot", turn));
        for pin in &b.pins {
            let (x, y) = b.pin_point(pin);
            let net = net_of(shared, &format!("{}|{}", b.id, pin.name.trim())).or_else(|| net_of(shared, &format!("{}|{}", b.id, pin.name)));
            wiring.contacts.push(Contact { at: [x, y], net: net.map(&mut local), out: 0, names: false });
            references.push(Element::new("portref").with("moduleinst", name.as_str()).with("port", tidy(&pin.name, "PORT")));
        }
    }
    let mut bus_wiring = Wiring::default();
    for w in &sheet.wires {
        let (a, b) = ([w.x1, w.y1], [w.x2, w.y2]);
        if w.bus {
            bus_wiring.lines.push(Line { a, b, net: 0, gone: false });
        } else if let Some(net) = net_of(shared, &w.id) {
            wiring.lines.push(Line { a, b, net: local(net), gone: false });
        }
    }
    let mut labels: Vec<(usize, &Label)> = Vec::new();
    for l in sheet.labels.iter().filter(|l| !bus::is_bus(&l.text)) {
        labels.extend(net_of(shared, &l.id).map(|n| (local(n), l)));
    }

    // Each piece of a net is a segment.
    let groups = wiring.groups(here.len());
    let mut nets: Vec<(String, Element)> = Vec::new();
    for (index, groups) in groups.iter().enumerate() {
        let net = here[index];
        let shared_net = shared.list.nets[net].nodes.len() > 1 || shared.list.nets[net].named;
        let mut on: HashMap<usize, Vec<Element>> = HashMap::new();
        for (_, l) in labels.iter().filter(|(n, _)| *n == index) {
            if let Some((g, _)) = wiring.label_at(groups, index, [l.x, l.y]) {
                on.entry(g).or_default().push(label(l, l.kind == LabelKind::Global));
            }
        }
        let mut segments = Vec::new();
        for (g, group) in groups.iter().enumerate() {
            let labels = on.remove(&g).unwrap_or_default();
            if group.lines.is_empty() && labels.is_empty() && !(shared_net && (group.contacts.len() > 1 || shared.list.nets[net].nodes.len() > 1)) {
                continue;
            }
            // A port nothing is connected to is on no net outside its module.
            if group.lines.is_empty() && labels.is_empty() && matches!(group.contacts[..], [c] if references[c].name == "portref") {
                continue;
            }
            let mut s = Element::new("segment");
            s.children.extend(group.contacts.iter().map(|c| references[*c].clone()));
            s.children.extend(group.lines.iter().map(|l| &wiring.lines[*l]).filter(|l| l.a != l.b).map(|l| wire(l.a, l.b, "0.1524", "91")));
            s.children.extend(labels);
            segments.push(s);
        }
        if segments.is_empty() {
            continue;
        }
        let name = match &mut scope.module {
            Some(names) => match names.get(&net) {
                Some(name) => name.clone(),
                None => {
                    let used: BTreeSet<&String> = names.values().collect();
                    let name = loop {
                        scope.made_up += 1;
                        let name = format!("N${}", scope.made_up);
                        if !used.contains(&name) {
                            break name;
                        }
                    };
                    names.insert(net, name.clone());
                    name
                }
            },
            None => shared.net(net),
        };
        let class = shared.class(&shared.list.nets[net].name);
        nets.push((name.clone(), Element::new("net").with("name", name).with("class", class.to_string()).inside(segments)));
    }
    nets.sort_by(|a, b| natural_cmp(&a.0, &b.0));

    let mut buses: BTreeMap<String, Vec<Element>> = BTreeMap::new();
    let bus_groups = bus_wiring.groups(1);
    for (g, group) in bus_groups.iter().flatten().enumerate() {
        let on = |l: &&Label| bus::is_bus(&l.text) && bus_wiring.label_at(&bus_groups[0], 0, [l.x, l.y]).is_some_and(|(at, p)| at == g && (p[0] - l.x).hypot(p[1] - l.y) < 0.1);
        let labels: Vec<&Label> = sheet.labels.iter().filter(on).collect();
        let name = labels.first().map_or_else(
            || {
                scope.buses += 1;
                format!("B${}", scope.buses)
            },
            |l| bus_name(&l.text),
        );
        let mut s = Element::new("segment");
        s.children.extend(group.lines.iter().map(|l| &bus_wiring.lines[*l]).map(|l| wire(l.a, l.b, "0.762", "92")));
        s.children.extend(labels.iter().map(|l| label(l, false)));
        buses.entry(name).or_default().push(s);
    }

    shared.notes.lost.many("marks that a pin stays open", sheet.flags.len());
    shared.notes.lost.many("lines, shapes, text boxes, tables and pictures on sheets", sheet.drawings.len());
    let texts = sheet.texts.iter().map(|t| {
        let align = match (t.valign, t.align) {
            (Align::Start, Align::Start) => "top-left",
            (Align::Start, Align::Middle) => "top-center",
            (Align::Start, Align::End) => "top-right",
            (Align::Middle, Align::Start) => "center-left",
            (Align::Middle, Align::Middle) => "center",
            (Align::Middle, Align::End) => "center-right",
            (Align::End, Align::Start) => "bottom-left",
            (Align::End, Align::Middle) => "bottom-center",
            (Align::End, Align::End) => "bottom-right",
        };
        let mut e = at(Element::new("text"), t.x, t.y).with("size", number(mm(t.size))).with("layer", "97");
        if t.rot.rem_euclid(180) == 90 {
            e = e.with("rot", "R90");
        }
        let e = e.with("align", align);
        Element { text: t.text.clone(), ..e }
    });
    Element::new("sheet").inside([
        Element::new("plain").inside(texts),
        Element::new("moduleinsts").inside(module_instances),
        Element::new("instances").inside(instances),
        Element::new("busses").inside(buses.into_iter().map(|(name, segments)| Element::new("bus").with("name", name).inside(segments))),
        Element::new("nets").inside(nets.into_iter().map(|(_, e)| e)),
    ])
}

/// `{A[0..3],RD}` → `A[0..3],RD`. A group with a prefix is spelled out.
fn bus_name(text: &str) -> String {
    let text = text.trim();
    match text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
        Some(inside) => inside.split([',', ' ']).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(","),
        None if text.contains('{') => bus::members(text).unwrap_or_default().join(","),
        None => text.to_string(),
    }
}
