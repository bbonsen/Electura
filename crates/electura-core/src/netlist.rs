//! Connectivity: flattens the sheet hierarchy and works out which pins are joined into which net.
//!
//! ## Rules
//!
//! * A wire connects to another wire when an end point of one lies anywhere on the other.
//!   Wires that merely cross are not connected.
//! * A pin, label or block pin connects to every wire its point lies on, and to any other pin,
//!   label or block pin at exactly the same point.
//! * Local labels and sheet ports with the same text name the same net within one sheet instance.
//!   Global labels and power symbols name the same net across the whole project.
//! * A sheet port connects to the pin of the same name on every block that shows the sheet.
//! * Buses carry named members (see [`crate::bus`]). A bus label, bus port or bus block pin on a
//!   bus ties member *i* of the bus to its own member *i*, so buses connect through the hierarchy
//!   by position while each member is still an ordinary named net inside a sheet.
//! * A flag that marks a net as supplied (see [`marks_supply`]) is on the net like any pin, but is
//!   not a component and names nothing.
//! * Hidden power-input pins join the global net with the pin's name (KiCad library convention).

use crate::bus;
use crate::model::*;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Geometric tolerance in schematic units.
const EPS: f64 = 0.02;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A problem found in the design, with enough location data for the UI to jump to it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub severity: Severity,
    /// Stable machine-readable rule name, e.g. `pin-unconnected`.
    pub code: String,
    pub message: String,
    /// Sheet instance key (see [`path_key`]).
    pub path: String,
    /// Sheet id.
    pub sheet: Id,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Ids of the items involved, on that sheet.
    pub items: Vec<Id>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetNode {
    #[serde(rename = "ref")]
    pub reference: String,
    /// Pin number.
    pub pin: String,
    pub pin_name: String,
    pub pin_type: PinType,
    /// Sheet instance key of the part.
    pub path: String,
    /// Part id.
    pub part: Id,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Net {
    pub name: String,
    /// Component pins on the net (power symbols are not components and are left out).
    pub nodes: Vec<NetNode>,
    /// True when the name comes from a label or power symbol rather than being generated.
    pub named: bool,
    /// True when a power symbol or global label is on the net.
    pub global: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComponentUnit {
    pub path: String,
    pub sheet: Id,
    pub part: Id,
    pub unit: u32,
}

/// One physical device: all units that share a reference designator.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    #[serde(rename = "ref")]
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub symbol: String,
    pub description: String,
    pub props: BTreeMap<String, String>,
    /// Not fitted: by the part's own mark, by the configuration the project is resolved for, or
    /// because the board leaves the component out.
    pub dnp: bool,
    pub units: Vec<ComponentUnit>,
}

impl Component {
    /// The keys [`BoardComponent::source`] may have for this component, one per unit. The first is
    /// the one new entries are made with.
    pub fn sources(&self) -> Vec<String> {
        self.units.iter().map(|u| format!("{}|{}", u.path, u.part)).collect()
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstanceInfo {
    /// Instance key: `/` or `/b1/b2`.
    pub key: String,
    pub sheet: Id,
    /// Readable path: `/` or `/Power/Buck`.
    pub name: String,
    pub depth: usize,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Netlist {
    pub nets: Vec<Net>,
    pub components: Vec<Component>,
    pub instances: Vec<InstanceInfo>,
    /// Net index of schematic items, for highlighting. Keys are `<instance key>|<wire or label
    /// id>`, `<instance key>|<part id>|<pin number>` and `<instance key>|<block id>|<pin name>`.
    pub item_nets: BTreeMap<String, usize>,
}

/// What the connectivity pass learned about one pin.
#[derive(Clone, Debug)]
pub struct PinFact {
    pub path: String,
    pub sheet: Id,
    pub part: Id,
    pub reference: String,
    pub number: String,
    pub name: String,
    pub kind: PinType,
    pub x: f64,
    pub y: f64,
    /// Index into [`Netlist::nets`].
    pub net: usize,
    /// Something else (wire, pin, label, block pin) is attached to the pin.
    pub connected: bool,
    /// A no-connect flag sits on the pin.
    pub no_connect: bool,
    pub power_symbol: bool,
    /// The pin of a flag that marks its net as supplied.
    pub supply_flag: bool,
    pub hidden: bool,
}

/// Per-net facts the electrical rule check needs beyond the netlist itself.
#[derive(Clone, Debug, Default)]
pub struct NetFact {
    /// Indices into [`Analysis::pins`], power symbols included.
    pub pins: Vec<usize>,
    pub has_local_label: bool,
    pub has_port: bool,
    pub has_block_pin: bool,
    /// Where to point at when reporting the net: its first label, else its first pin.
    pub anchor: Option<(String, Id, f64, f64, Id)>,
}

/// Result of the connectivity pass: the netlist plus the facts and structural issues that the
/// electrical rule check reports.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub netlist: Netlist,
    pub issues: Vec<Issue>,
    pub pins: Vec<PinFact>,
    pub net_facts: Vec<NetFact>,
}

/// Build the netlist of a project.
pub fn netlist(project: &Project) -> Netlist {
    analyze(project).netlist
}

// ---------------------------------------------------------------------------------------------

struct Uf(Vec<usize>);

impl Uf {
    fn add(&mut self) -> usize {
        self.0.push(self.0.len());
        self.0.len() - 1
    }
    fn find(&mut self, mut a: usize) -> usize {
        while self.0[a] != a {
            self.0[a] = self.0[self.0[a]];
            a = self.0[a];
        }
        a
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            // Keep the smaller index as root so results do not depend on visiting order.
            if ra < rb {
                self.0[rb] = ra;
            } else {
                self.0[ra] = rb;
            }
        }
    }
}

/// A sheet instance reached from the root.
pub(crate) struct Inst {
    pub key: String,
    pub sheet: usize,
    pub name: String,
    pub depth: usize,
}

/// All sheet instances in depth-first order, root first. Recursive and dangling block references
/// are reported and skipped.
pub(crate) fn instances(project: &Project, issues: &mut Vec<Issue>) -> Vec<Inst> {
    let mut out = Vec::new();
    let Some(root) = project.sheets.iter().position(|s| s.id == project.root) else {
        issues.push(Issue {
            severity: Severity::Error,
            code: "missing-root".into(),
            message: format!("The project's top sheet '{}' does not exist.", project.root),
            path: "/".into(),
            sheet: project.root.clone(),
            x: None,
            y: None,
            items: vec![],
        });
        return out;
    };
    // (sheet index, block id path, readable name, chain of sheet indices from the root)
    let mut stack: Vec<(usize, Vec<Id>, String, Vec<usize>)> = vec![(root, vec![], "/".to_string(), vec![root])];
    while let Some((si, blocks, name, chain)) = stack.pop() {
        let sheet = &project.sheets[si];
        let key = path_key(&blocks);
        // Push children in reverse so they pop in drawing order.
        for b in sheet.blocks.iter().rev() {
            let Some(ci) = project.sheets.iter().position(|s| s.id == b.sheet) else {
                issues.push(Issue {
                    severity: Severity::Error,
                    code: "missing-sheet".into(),
                    message: format!("Block '{}' refers to a sheet that does not exist.", b.name),
                    path: key.clone(),
                    sheet: sheet.id.clone(),
                    x: Some(b.x),
                    y: Some(b.y),
                    items: vec![b.id.clone()],
                });
                continue;
            };
            if chain.contains(&ci) {
                issues.push(Issue {
                    severity: Severity::Error,
                    code: "recursive-sheet".into(),
                    message: format!(
                        "Block '{}' shows sheet '{}', which contains this sheet: a sheet cannot contain itself.",
                        b.name, project.sheets[ci].name
                    ),
                    path: key.clone(),
                    sheet: sheet.id.clone(),
                    x: Some(b.x),
                    y: Some(b.y),
                    items: vec![b.id.clone()],
                });
                continue;
            }
            let mut child_blocks = blocks.clone();
            child_blocks.push(b.id.clone());
            let child_name = if name == "/" { format!("/{}", b.name) } else { format!("{}/{}", name, b.name) };
            let mut child_chain = chain.clone();
            child_chain.push(ci);
            stack.push((ci, child_blocks, child_name, child_chain));
        }
        out.push(Inst { key, sheet: si, name, depth: blocks.len() });
    }
    out
}

pub(crate) fn child_key(parent: &str, block: &str) -> String {
    if parent == "/" {
        format!("/{block}")
    } else {
        format!("{parent}/{block}")
    }
}

/// Reference of a part in a given sheet instance.
pub fn effective_ref<'a>(project: &'a Project, instance_key: &str, part: &'a Part) -> &'a str {
    project
        .instance_refs
        .get(instance_key)
        .and_then(|m| m.get(&part.id))
        .map(|s| s.as_str())
        .unwrap_or(&part.reference)
}

/// Whether a symbol is a flag that says "this net is supplied": the built-in `Supplied`, and KiCad's
/// own `PWR_FLAG` as it is imported. It has a power output and a reference that starts with `#`.
pub fn marks_supply(sym: &Symbol) -> bool {
    !sym.power && sym.prefix.starts_with('#') && sym.pins.iter().any(|p| p.kind == PinType::PowerOut)
}

fn on_segment(px: f64, py: f64, w: &Wire) -> bool {
    let (dx, dy) = (w.x2 - w.x1, w.y2 - w.y1);
    let len2 = dx * dx + dy * dy;
    if len2 < EPS * EPS {
        return (px - w.x1).abs() < EPS && (py - w.y1).abs() < EPS;
    }
    let t = ((px - w.x1) * dx + (py - w.y1) * dy) / len2;
    let len = len2.sqrt();
    if t < -EPS / len || t > 1.0 + EPS / len {
        return false;
    }
    let cross = (px - w.x1) * dy - (py - w.y1) * dx;
    cross.abs() / len < EPS
}

fn wires_touch(a: &Wire, b: &Wire) -> bool {
    on_segment(a.x1, a.y1, b) || on_segment(a.x2, a.y2, b) || on_segment(b.x1, b.y1, a) || on_segment(b.x2, b.y2, a)
}

fn point_key(x: f64, y: f64) -> (i64, i64) {
    ((x * 20.0).round() as i64, (y * 20.0).round() as i64)
}

/// Compare strings so that `R2` sorts before `R10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let na = std::str::from_utf8(&a[si..i]).unwrap_or("").trim_start_matches('0');
            let nb = std::str::from_utf8(&b[sj..j]).unwrap_or("").trim_start_matches('0');
            let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let ord = a[i].to_ascii_lowercase().cmp(&b[j].to_ascii_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j)).then_with(|| a.cmp(b))
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Wire,
    BusWire,
    /// Index into the pin fact list.
    Pin(usize),
    Label,
    BlockPin,
    /// A name or bus-member node: connects things, has no geometry.
    Virtual,
}

/// A candidate net name attached to a node.
struct NameRec {
    node: usize,
    /// 0 = global, 1 = local.
    priority: u8,
    depth: usize,
    display: String,
}

struct Names {
    map: HashMap<String, usize>,
    recs: Vec<NameRec>,
}

impl Names {
    fn node(&mut self, uf: &mut Uf, items: &mut Vec<Item>, key: String) -> (usize, bool) {
        if let Some(&n) = self.map.get(&key) {
            return (n, false);
        }
        let n = uf.add();
        items.push(Item::Virtual);
        self.map.insert(key, n);
        (n, true)
    }
    fn local(&mut self, uf: &mut Uf, items: &mut Vec<Item>, inst: &Inst, name: &str) -> usize {
        let (n, new) = self.node(uf, items, format!("L|{}|{}", inst.key, name));
        if new {
            let display = if inst.depth == 0 { name.to_string() } else { format!("{}/{}", inst.name, name) };
            self.recs.push(NameRec { node: n, priority: 1, depth: inst.depth, display });
        }
        n
    }
    fn global(&mut self, uf: &mut Uf, items: &mut Vec<Item>, name: &str) -> usize {
        let (n, new) = self.node(uf, items, format!("G|{name}"));
        if new {
            self.recs.push(NameRec { node: n, priority: 0, depth: 0, display: name.to_string() });
        }
        n
    }
    /// The port `name` of the sheet instance `key`, seen from both the child and its block.
    fn port(&mut self, uf: &mut Uf, items: &mut Vec<Item>, key: &str, name: &str) -> usize {
        self.node(uf, items, format!("P|{key}|{name}")).0
    }
    fn port_member(&mut self, uf: &mut Uf, items: &mut Vec<Item>, key: &str, text: &str, i: usize) -> usize {
        self.node(uf, items, format!("PB|{key}|{text}|{i}")).0
    }
}

/// Something with a position that attaches to wires and to other things at the same point.
struct Point {
    node: usize,
    x: f64,
    y: f64,
}

enum BusSource {
    Label(LabelKind),
    /// Block pin: key of the child instance and the pin text.
    BlockPin(String, String),
}

struct BusAttach {
    wire_node: usize,
    members: Vec<String>,
    source: BusSource,
    text: String,
    x: f64,
    y: f64,
    item: Id,
}

struct Tap {
    inst: usize,
    wire: usize,
    wire_node: usize,
    bus_node: usize,
    x: f64,
    y: f64,
}

struct BusGroup {
    members: Vec<usize>,
    names: Vec<String>,
    label: String,
}

fn issue(sev: Severity, code: &str, message: String, inst: &Inst, sheet: &Sheet, at: Option<(f64, f64)>, items: Vec<Id>) -> Issue {
    Issue {
        severity: sev,
        code: code.to_string(),
        message,
        path: inst.key.clone(),
        sheet: sheet.id.clone(),
        x: at.map(|p| p.0),
        y: at.map(|p| p.1),
        items,
    }
}

/// Run the connectivity pass.
pub fn analyze(project: &Project) -> Analysis {
    let mut issues = Vec::new();
    let insts = instances(project, &mut issues);

    let mut uf = Uf(Vec::new());
    let mut items: Vec<Item> = Vec::new();
    let mut names = Names { map: HashMap::new(), recs: Vec::new() };
    let mut pins: Vec<PinFact> = Vec::new();
    let mut pin_nodes: Vec<usize> = Vec::new();
    let mut item_nodes: Vec<(String, usize)> = Vec::new();
    // Per node: (instance, x, y, item id) of labels, for anchoring net issues.
    let mut label_sites: Vec<(usize, usize, f64, f64, Id, LabelKind)> = Vec::new();
    let mut block_pin_nodes: Vec<usize> = Vec::new();
    let mut taps: Vec<Tap> = Vec::new();
    let mut bus_groups: HashMap<usize, BusGroup> = HashMap::new();
    let mut components: BTreeMap<String, Component> = BTreeMap::new();

    for (ii, inst) in insts.iter().enumerate() {
        let sheet = &project.sheets[inst.sheet];
        let mut points: Vec<Point> = Vec::new();
        let mut attaches: Vec<BusAttach> = Vec::new();

        // --- wires -------------------------------------------------------------------------
        let mut wire_nodes = Vec::with_capacity(sheet.wires.len());
        for w in &sheet.wires {
            let n = uf.add();
            items.push(if w.bus { Item::BusWire } else { Item::Wire });
            wire_nodes.push(n);
            if !w.bus {
                item_nodes.push((format!("{}|{}", inst.key, w.id), n));
            }
        }
        for a in 0..sheet.wires.len() {
            for b in a + 1..sheet.wires.len() {
                let (wa, wb) = (&sheet.wires[a], &sheet.wires[b]);
                if wa.bus == wb.bus && wires_touch(wa, wb) {
                    uf.union(wire_nodes[a], wire_nodes[b]);
                }
            }
        }
        let bus_at = |x: f64, y: f64| sheet.wires.iter().position(|w| w.bus && on_segment(x, y, w));
        let wire_at = |x: f64, y: f64| sheet.wires.iter().any(|w| !w.bus && on_segment(x, y, w));

        // --- parts and pins ----------------------------------------------------------------
        for part in &sheet.parts {
            let Some(sym) = project.symbols.get(&part.symbol) else {
                issues.push(issue(
                    Severity::Error,
                    "missing-symbol",
                    format!("{} uses symbol '{}', which is not in the project.", part.reference, part.symbol),
                    inst,
                    sheet,
                    Some((part.x, part.y)),
                    vec![part.id.clone()],
                ));
                continue;
            };
            let reference = effective_ref(project, &inst.key, part).to_string();
            let supply_flag = marks_supply(sym);
            for pin in &sym.pins {
                if pin.unit != 0 && pin.unit != part.unit {
                    continue;
                }
                let (x, y) = part.transform(pin.x, pin.y);
                let n = uf.add();
                items.push(Item::Pin(pins.len()));
                pin_nodes.push(n);
                pins.push(PinFact {
                    path: inst.key.clone(),
                    sheet: sheet.id.clone(),
                    part: part.id.clone(),
                    reference: reference.clone(),
                    number: pin.number.clone(),
                    name: pin.name.clone(),
                    kind: pin.kind,
                    x,
                    y,
                    net: 0,
                    connected: false,
                    no_connect: false,
                    power_symbol: sym.power,
                    supply_flag,
                    hidden: pin.hidden,
                });
                item_nodes.push((format!("{}|{}|{}", inst.key, part.id, pin.number), n));
                if sym.power {
                    let net_name = if part.value.trim().is_empty() { sym.name.as_str() } else { part.value.trim() };
                    let g = names.global(&mut uf, &mut items, net_name);
                    uf.union(n, g);
                } else if pin.hidden && pin.kind == PinType::PowerIn && !pin.name.trim().is_empty() {
                    let g = names.global(&mut uf, &mut items, pin.name.trim());
                    uf.union(n, g);
                }
                points.push(Point { node: n, x, y });
            }
            // Flags and other parts with a '#' reference (as KiCad has them) take part in connectivity
            // and the rule check but are not components: they stay out of the netlist and BOM.
            if !sym.power && !supply_flag && !reference.starts_with('#') {
                let unit = ComponentUnit {
                    path: inst.key.clone(),
                    sheet: sheet.id.clone(),
                    part: part.id.clone(),
                    unit: part.unit,
                };
                let prop = |k: &str| part.props.get(k).or_else(|| sym.props.get(k)).cloned().unwrap_or_default();
                components
                    .entry(reference.clone())
                    .and_modify(|c| {
                        c.units.push(unit.clone());
                        // A device is one thing on the board: marking any of its units leaves all of it out.
                        c.dnp |= part.dnp;
                    })
                    .or_insert_with(|| {
                        let mut props = sym.props.clone();
                        props.remove("value");
                        for (k, v) in &part.props {
                            props.insert(k.clone(), v.clone());
                        }
                        Component {
                            reference: reference.clone(),
                            value: part.value.clone(),
                            footprint: prop("footprint"),
                            symbol: part.symbol.clone(),
                            description: sym.description.clone(),
                            props,
                            dnp: part.dnp,
                            units: vec![unit.clone()],
                        }
                    });
            }
        }

        // --- labels ------------------------------------------------------------------------
        for l in &sheet.labels {
            let text = l.text.trim();
            if text.is_empty() {
                continue;
            }
            if let Some(members) = bus::members(text) {
                if l.kind == LabelKind::Port {
                    // Each member of a bus port is the local net of the same name.
                    for (i, m) in members.iter().enumerate() {
                        let a = names.local(&mut uf, &mut items, inst, m);
                        let b = names.port_member(&mut uf, &mut items, &inst.key, text, i);
                        uf.union(a, b);
                    }
                }
                match bus_at(l.x, l.y) {
                    Some(wi) => attaches.push(BusAttach {
                        wire_node: wire_nodes[wi],
                        members,
                        source: BusSource::Label(l.kind),
                        text: text.to_string(),
                        x: l.x,
                        y: l.y,
                        item: l.id.clone(),
                    }),
                    None if wire_at(l.x, l.y) => issues.push(issue(
                        Severity::Error,
                        "bus-label-on-wire",
                        format!("'{text}' names a bus but sits on a single wire. Draw the wire as a bus, or name one net."),
                        inst,
                        sheet,
                        Some((l.x, l.y)),
                        vec![l.id.clone()],
                    )),
                    None if l.kind == LabelKind::Port => {}
                    None => issues.push(issue(
                        Severity::Warning,
                        "label-dangling",
                        format!("Bus label '{text}' is not attached to a bus."),
                        inst,
                        sheet,
                        Some((l.x, l.y)),
                        vec![l.id.clone()],
                    )),
                }
                continue;
            }
            let n = uf.add();
            items.push(Item::Label);
            label_sites.push((n, ii, l.x, l.y, l.id.clone(), l.kind));
            item_nodes.push((format!("{}|{}", inst.key, l.id), n));
            let named = match l.kind {
                LabelKind::Global => names.global(&mut uf, &mut items, text),
                LabelKind::Local | LabelKind::Port => names.local(&mut uf, &mut items, inst, text),
            };
            uf.union(n, named);
            if l.kind == LabelKind::Port {
                let p = names.port(&mut uf, &mut items, &inst.key, text);
                uf.union(n, p);
            }
            if bus_at(l.x, l.y).is_some() && !wire_at(l.x, l.y) {
                issues.push(issue(
                    Severity::Error,
                    "label-on-bus",
                    format!("'{text}' names one net but sits on a bus. Use bus syntax such as '{text}[0..7]'."),
                    inst,
                    sheet,
                    Some((l.x, l.y)),
                    vec![l.id.clone()],
                ));
            }
            points.push(Point { node: n, x: l.x, y: l.y });
        }

        // --- blocks ------------------------------------------------------------------------
        for b in &sheet.blocks {
            let ckey = child_key(&inst.key, &b.id);
            let child = project.sheet(&b.sheet);
            if let Some(child) = child {
                let ports: HashSet<&str> = child
                    .labels
                    .iter()
                    .filter(|l| l.kind == LabelKind::Port)
                    .map(|l| l.text.trim())
                    .collect();
                for pin in &b.pins {
                    if !ports.contains(pin.name.trim()) {
                        let (x, y) = b.pin_point(pin);
                        issues.push(issue(
                            Severity::Error,
                            "block-pin-unmatched",
                            format!("Block '{}' has a pin '{}' but sheet '{}' has no port with that name.", b.name, pin.name, child.name),
                            inst,
                            sheet,
                            Some((x, y)),
                            vec![b.id.clone()],
                        ));
                    }
                }
                let mut missing: Vec<&str> =
                    ports.iter().copied().filter(|p| !b.pins.iter().any(|pin| pin.name.trim() == *p)).collect();
                missing.sort();
                for p in missing {
                    issues.push(issue(
                        Severity::Warning,
                        "port-not-on-block",
                        format!("Port '{}' of sheet '{}' has no pin on block '{}'.", p, child.name, b.name),
                        inst,
                        sheet,
                        Some((b.x, b.y)),
                        vec![b.id.clone()],
                    ));
                }
            }
            for pin in &b.pins {
                let name = pin.name.trim();
                let (x, y) = b.pin_point(pin);
                if let Some(members) = bus::members(name) {
                    match bus_at(x, y) {
                        Some(wi) => attaches.push(BusAttach {
                            wire_node: wire_nodes[wi],
                            members,
                            source: BusSource::BlockPin(ckey.clone(), name.to_string()),
                            text: name.to_string(),
                            x,
                            y,
                            item: b.id.clone(),
                        }),
                        None if wire_at(x, y) => issues.push(issue(
                            Severity::Error,
                            "bus-pin-on-wire",
                            format!("Pin '{}' of block '{}' is a bus but a single wire is attached. Draw a bus instead.", name, b.name),
                            inst,
                            sheet,
                            Some((x, y)),
                            vec![b.id.clone()],
                        )),
                        None => issues.push(issue(
                            Severity::Warning,
                            "block-pin-unconnected",
                            format!("Bus pin '{}' of block '{}' is not connected.", name, b.name),
                            inst,
                            sheet,
                            Some((x, y)),
                            vec![b.id.clone()],
                        )),
                    }
                    continue;
                }
                let n = uf.add();
                items.push(Item::BlockPin);
                block_pin_nodes.push(n);
                item_nodes.push((format!("{}|{}|{}", inst.key, b.id, name), n));
                let p = names.port(&mut uf, &mut items, &ckey, name);
                uf.union(n, p);
                if bus_at(x, y).is_some() && !wire_at(x, y) {
                    issues.push(issue(
                        Severity::Error,
                        "pin-on-bus",
                        format!("Pin '{}' of block '{}' carries one net but a bus is attached.", name, b.name),
                        inst,
                        sheet,
                        Some((x, y)),
                        vec![b.id.clone()],
                    ));
                }
                points.push(Point { node: n, x, y });
            }
        }

        // --- geometry: points on wires, points on points -------------------------------------
        let mut at_point: HashMap<(i64, i64), usize> = HashMap::new();
        for p in &points {
            for (wi, w) in sheet.wires.iter().enumerate() {
                if !w.bus && on_segment(p.x, p.y, w) {
                    uf.union(p.node, wire_nodes[wi]);
                }
            }
            match at_point.get(&point_key(p.x, p.y)) {
                Some(&other) => uf.union(p.node, other),
                None => {
                    at_point.insert(point_key(p.x, p.y), p.node);
                }
            }
        }

        // --- no-connect flags ----------------------------------------------------------------
        for f in &sheet.flags {
            let key = point_key(f.x, f.y);
            let mut hit = false;
            for (pi, fact) in pins.iter_mut().enumerate() {
                if fact.path == inst.key && point_key(fact.x, fact.y) == key {
                    fact.no_connect = true;
                    hit = true;
                    let _ = pi;
                }
            }
            if !hit {
                issues.push(issue(
                    Severity::Warning,
                    "flag-dangling",
                    "This no-connect flag is not on a pin.".to_string(),
                    inst,
                    sheet,
                    Some((f.x, f.y)),
                    vec![f.id.clone()],
                ));
            }
        }

        // --- wire ends: bus taps and dangling ends -------------------------------------------
        for (wi, w) in sheet.wires.iter().enumerate() {
            if w.bus {
                continue;
            }
            for (x, y) in [(w.x1, w.y1), (w.x2, w.y2)] {
                let mut attached = at_point.contains_key(&point_key(x, y));
                if let Some(bi) = bus_at(x, y) {
                    attached = true;
                    taps.push(Tap { inst: ii, wire: wi, wire_node: wire_nodes[wi], bus_node: wire_nodes[bi], x, y });
                }
                if !attached {
                    attached = sheet.wires.iter().enumerate().any(|(oi, o)| oi != wi && !o.bus && on_segment(x, y, o));
                }
                if !attached {
                    issues.push(issue(
                        Severity::Warning,
                        "wire-dangling",
                        "This wire end is not connected to anything.".to_string(),
                        inst,
                        sheet,
                        Some((x, y)),
                        vec![w.id.clone()],
                    ));
                }
            }
        }

        // --- labels that touch nothing ---------------------------------------------------------
        for l in &sheet.labels {
            let text = l.text.trim();
            if text.is_empty() || bus::is_bus(text) {
                continue;
            }
            let on_wire = sheet.wires.iter().any(|w| on_segment(l.x, l.y, w));
            let on_pin = pins.iter().any(|p| p.path == inst.key && point_key(p.x, p.y) == point_key(l.x, l.y));
            let on_block_pin = sheet.blocks.iter().any(|b| b.pins.iter().any(|p| point_key(b.pin_point(p).0, b.pin_point(p).1) == point_key(l.x, l.y)));
            if !on_wire && !on_pin && !on_block_pin {
                issues.push(issue(
                    Severity::Warning,
                    "label-dangling",
                    format!("Label '{text}' is not attached to a wire or pin."),
                    inst,
                    sheet,
                    Some((l.x, l.y)),
                    vec![l.id.clone()],
                ));
            }
        }

        // --- buses -----------------------------------------------------------------------------
        let mut by_group: BTreeMap<usize, Vec<BusAttach>> = BTreeMap::new();
        for a in attaches {
            by_group.entry(uf.find(a.wire_node)).or_default().push(a);
        }
        for (wi, w) in sheet.wires.iter().enumerate() {
            if w.bus && !by_group.contains_key(&uf.find(wire_nodes[wi])) {
                // Report each unlabeled bus once, at its first segment.
                let root = uf.find(wire_nodes[wi]);
                if root == wire_nodes[wi] {
                    issues.push(issue(
                        Severity::Warning,
                        "bus-unlabeled",
                        "This bus has no label, so its members are unknown. Add a label such as 'D[0..7]'.".to_string(),
                        inst,
                        sheet,
                        Some((w.x1, w.y1)),
                        vec![w.id.clone()],
                    ));
                }
            }
        }
        for (root, group) in by_group {
            let width = group[0].members.len();
            let member_nodes: Vec<usize> = (0..width)
                .map(|_| {
                    items.push(Item::Virtual);
                    uf.add()
                })
                .collect();
            let mut label = String::new();
            let mut member_names = Vec::new();
            for a in &group {
                if a.members.len() != width {
                    issues.push(issue(
                        Severity::Error,
                        "bus-width-mismatch",
                        format!(
                            "'{}' has {} members but the bus it is on has {} ('{}').",
                            a.text,
                            a.members.len(),
                            width,
                            group[0].text
                        ),
                        inst,
                        sheet,
                        Some((a.x, a.y)),
                        vec![a.item.clone()],
                    ));
                    continue;
                }
                for (i, m) in a.members.iter().enumerate() {
                    let n = match &a.source {
                        BusSource::Label(LabelKind::Global) => names.global(&mut uf, &mut items, m),
                        BusSource::Label(_) => names.local(&mut uf, &mut items, inst, m),
                        BusSource::BlockPin(ckey, text) => names.port_member(&mut uf, &mut items, ckey, text, i),
                    };
                    uf.union(member_nodes[i], n);
                }
                if matches!(a.source, BusSource::Label(_)) && label.is_empty() {
                    label = a.text.clone();
                    member_names = a.members.clone();
                }
            }
            if label.is_empty() {
                label = group[0].text.clone();
            }
            bus_groups.insert(root, BusGroup { members: member_nodes, names: member_names, label });
        }
    }

    // --- resolve groups into nets ----------------------------------------------------------------
    let node_count = uf.0.len();
    let mut physical: HashMap<usize, usize> = HashMap::new();
    for (n, item) in items.iter().enumerate().take(node_count) {
        if matches!(item, Item::Wire | Item::Pin(_) | Item::Label | Item::BlockPin) {
            *physical.entry(uf.find(n)).or_default() += 1;
        }
    }
    // Best name per group.
    let mut best: HashMap<usize, &NameRec> = HashMap::new();
    let mut is_global: HashSet<usize> = HashSet::new();
    let name_roots: Vec<usize> = names.recs.iter().map(|r| uf.find(r.node)).collect();
    for (rec, &root) in names.recs.iter().zip(&name_roots) {
        if rec.priority == 0 {
            is_global.insert(root);
        }
        let better = match best.get(&root) {
            None => true,
            Some(cur) => {
                (rec.priority, rec.depth).cmp(&(cur.priority, cur.depth)).then_with(|| natural_cmp(&rec.display, &cur.display))
                    == Ordering::Less
            }
        };
        if better {
            best.insert(root, rec);
        }
    }
    // Pins per group.
    let mut group_pins: HashMap<usize, Vec<usize>> = HashMap::new();
    for (pi, &n) in pin_nodes.iter().enumerate() {
        group_pins.entry(uf.find(n)).or_default().push(pi);
    }

    struct Draft {
        root: usize,
        net: Net,
        fact: NetFact,
    }
    let mut drafts: Vec<Draft> = Vec::new();
    let mut roots: Vec<usize> = physical.keys().copied().collect();
    roots.sort();
    for root in roots {
        let mut pin_ids = group_pins.remove(&root).unwrap_or_default();
        pin_ids.sort_by(|&a, &b| {
            natural_cmp(&pins[a].reference, &pins[b].reference).then_with(|| natural_cmp(&pins[a].number, &pins[b].number))
        });
        let real: Vec<usize> =
            pin_ids.iter().copied().filter(|&p| !pins[p].power_symbol && !pins[p].supply_flag && !pins[p].reference.starts_with('#')).collect();
        let (name, named) = match best.get(&root) {
            Some(rec) => (rec.display.clone(), true),
            None => match real.first() {
                Some(&p) if real.len() == 1 && physical[&root] == 1 => {
                    (format!("unconnected-({}-{})", pins[p].reference, pins[p].number), false)
                }
                Some(&p) => (format!("Net-({}-{})", pins[p].reference, pins[p].number), false),
                None => (String::new(), false),
            },
        };
        let nodes = real
            .iter()
            .map(|&p| NetNode {
                reference: pins[p].reference.clone(),
                pin: pins[p].number.clone(),
                pin_name: pins[p].name.clone(),
                pin_type: pins[p].kind,
                path: pins[p].path.clone(),
                part: pins[p].part.clone(),
            })
            .collect();
        let connected = physical[&root] > 1;
        for &p in &pin_ids {
            pins[p].connected = connected;
        }
        drafts.push(Draft {
            root,
            net: Net { name, nodes, named, global: is_global.contains(&root) },
            fact: NetFact { pins: pin_ids, ..Default::default() },
        });
    }
    // Nets without any name or pin (stray wires) get stable placeholder names.
    let mut stray = 0;
    for d in drafts.iter_mut() {
        if d.net.name.is_empty() {
            stray += 1;
            d.net.name = format!("unnamed-{stray}");
        }
    }
    drafts.sort_by(|a, b| natural_cmp(&a.net.name, &b.net.name).then(a.root.cmp(&b.root)));
    let net_of_root: HashMap<usize, usize> = drafts.iter().enumerate().map(|(i, d)| (d.root, i)).collect();

    for (i, d) in drafts.iter().enumerate() {
        for &p in &d.fact.pins {
            pins[p].net = i;
        }
    }
    for (node, ii, x, y, id, kind) in &label_sites {
        if let Some(&ni) = net_of_root.get(&uf.find(*node)) {
            let fact = &mut drafts[ni].fact;
            match kind {
                LabelKind::Local => fact.has_local_label = true,
                LabelKind::Port => fact.has_port = true,
                LabelKind::Global => {}
            }
            if fact.anchor.is_none() {
                let inst = &insts[*ii];
                fact.anchor = Some((inst.key.clone(), project.sheets[inst.sheet].id.clone(), *x, *y, id.clone()));
            }
        }
    }
    for n in &block_pin_nodes {
        if let Some(&ni) = net_of_root.get(&uf.find(*n)) {
            drafts[ni].fact.has_block_pin = true;
        }
    }
    for d in drafts.iter_mut() {
        if d.fact.anchor.is_none() {
            if let Some(&p) = d.fact.pins.first() {
                let f = &pins[p];
                d.fact.anchor = Some((f.path.clone(), f.sheet.clone(), f.x, f.y, f.part.clone()));
            }
        }
    }

    // --- bus taps: the tapping wire must carry a member of the bus -------------------------------
    for t in &taps {
        let Some(group) = bus_groups.get(&uf.find(t.bus_node)) else { continue };
        let wire_root = uf.find(t.wire_node);
        let is_member = group.members.iter().any(|&m| uf.find(m) == wire_root);
        if !is_member {
            let inst = &insts[t.inst];
            let sheet = &project.sheets[inst.sheet];
            let hint = if group.names.is_empty() {
                String::new()
            } else {
                let shown: Vec<&str> = group.names.iter().take(4).map(|s| s.as_str()).collect();
                format!(" Label the wire with a member name such as {}.", shown.join(", "))
            };
            issues.push(issue(
                Severity::Error,
                "bus-tap-unknown",
                format!("This wire joins bus '{}' but is not one of its members.{}", group.label, hint),
                inst,
                sheet,
                Some((t.x, t.y)),
                vec![sheet.wires[t.wire].id.clone()],
            ));
        }
    }

    let mut item_nets = BTreeMap::new();
    for (key, node) in item_nodes {
        if let Some(&ni) = net_of_root.get(&uf.find(node)) {
            item_nets.insert(key, ni);
        }
    }

    let mut components: Vec<Component> = components.into_values().collect();
    for c in components.iter_mut() {
        c.units.sort_by(|a, b| a.unit.cmp(&b.unit).then(a.path.cmp(&b.path)));
        // The configuration has the last word; any unit may be the one it names the component by.
        if let Some(fitted) = c.sources().iter().find_map(|s| project.fitting.get(s)) {
            c.dnp = !fitted;
        }
        // Without a footprint there is nothing to fit it on.
        if project.board.as_ref().is_some_and(|b| b.leaves_out(c)) {
            c.dnp = true;
        }
    }
    components.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));

    let mut nets = Vec::with_capacity(drafts.len());
    let mut net_facts = Vec::with_capacity(drafts.len());
    for d in drafts {
        nets.push(d.net);
        net_facts.push(d.fact);
    }

    Analysis {
        netlist: Netlist {
            nets,
            components,
            instances: insts
                .iter()
                .map(|i| InstanceInfo {
                    key: i.key.clone(),
                    sheet: project.sheets[i.sheet].id.clone(),
                    name: i.name.clone(),
                    depth: i.depth,
                })
                .collect(),
            item_nets,
        },
        issues,
        pins,
        net_facts,
    }
}
