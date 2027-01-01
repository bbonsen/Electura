//! One schematic file to one sheet.

use super::bank::{clean, prefix, Bank, Drawing, Shape};
use super::doc::{kind, Document, Record};
use super::shapes::{self, Frame, RawPin};
use super::touch::{Lines, Web};
use super::{power, Scope};
use crate::notes::Notes;
use crate::record::Props;
use crate::text;
use electura_core::{Block, BlockPin, Label, LabelKind, NoConnect, Part, PortDir, Sheet, Side, Text, Wire};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Most wires of one sheet: finding out what is connected takes the square of their number.
const MAX_WIRES: usize = 20_000;
/// Most channels of a sheet that is repeated.
const MAX_CHANNELS: i64 = 256;

/// Counts of what has been given out, across all sheets.
#[derive(Default)]
pub struct Ids(HashMap<&'static str, usize>);

impl Ids {
    pub fn next(&mut self, what: &'static str) -> String {
        let n = self.0.entry(what).or_default();
        *n += 1;
        format!("{what}{n}")
    }
}

/// Names count without regard to case in Altium but not in Electura: the first spelling is used
/// for all of them.
#[derive(Default)]
pub struct Names {
    first: HashMap<String, String>,
    pub changed: BTreeSet<String>,
}

impl Names {
    pub fn of(&mut self, raw: &str) -> String {
        let name = text::name(raw);
        let first = self.first.entry(name.to_lowercase()).or_insert_with(|| name.clone());
        if *first != name {
            self.changed.insert(name);
        }
        first.clone()
    }
}

/// What all sheets of a design share.
pub struct Context {
    pub scope: Scope,
    pub names: Names,
    /// The members of every type of harness, by the name of the type in small letters.
    pub harness: BTreeMap<String, Vec<String>>,
    pub ids: Ids,
    pub bank: Bank,
    pub power: BTreeSet<i64>,
    pub parameters: BTreeMap<String, String>,
    pub notes: Notes,
}

/// A sheet symbol: the blocks it became, and the file it shows.
pub struct Sub {
    pub uid: String,
    pub file: String,
    /// One, or one for every channel, with the name of its room.
    pub blocks: Vec<Block>,
}

pub struct Converted {
    pub sheet: Sheet,
    pub subs: Vec<Sub>,
    /// The parts by their unique id in Altium.
    pub parts: Vec<(String, String)>,
    pub parameters: BTreeMap<String, String>,
}

/// The height of a sheet, for turning y over.
fn height(doc: &Document) -> f64 {
    const HEIGHTS: [f64; 18] = [760., 1110., 1570., 2230., 3150., 750., 950., 1500., 2000., 3200., 850., 850., 1100., 790., 990., 1590., 2090., 3290.];
    let Some(sheet) = doc.records.iter().find(|r| r.kind == kind::SHEET) else { return HEIGHTS[0] };
    let h = if sheet.props.yes("USECUSTOMSHEET") { sheet.props.unit("CUSTOMY") } else { HEIGHTS.get(sheet.props.int("SHEETSTYLE") as usize).copied().unwrap_or(HEIGHTS[0]) };
    (h.max(0.0) / 10.0).ceil() * 10.0
}

fn turned(p: &Props) -> i32 {
    ((360 - 90 * p.int("ORIENTATION").rem_euclid(4)) % 360) as i32
}

fn spot(x: f64, y: f64) -> (i64, i64) {
    ((x * 20.0).round() as i64, (y * 20.0).round() as i64)
}

/// The members of a bus or a harness, as Electura writes them.
fn group(name: &str, members: &[String]) -> String {
    format!("{name}{{{}}}", members.join(","))
}

/// A name that can stand in a list of members.
pub fn member(raw: &str) -> String {
    text::name(raw).chars().map(|c| if matches!(c, ',' | ' ' | '{' | '}' | '[' | ']') { '_' } else { c }).collect()
}

/// A place on the edge of a box, as entries of sheets and harnesses have it.
fn on_edge(p: &Props) -> (Side, f64) {
    let side = match p.int("SIDE") {
        1 => Side::Right,
        2 => Side::Top,
        3 => Side::Bottom,
        _ => Side::Left,
    };
    (side, shapes::round(p.int("DISTANCEFROMTOP") as f64 * 10.0 + p.int("DISTANCEFROMTOP_FRAC1") as f64 / 100_000.0))
}

fn outward(side: Side) -> i32 {
    match side {
        Side::Right => 0,
        Side::Bottom => 90,
        Side::Left => 180,
        Side::Top => 270,
    }
}

fn direction(p: &Props) -> PortDir {
    match p.int("IOTYPE") {
        1 => PortDir::Out,
        2 => PortDir::In,
        3 => PortDir::Bidir,
        _ => PortDir::Passive,
    }
}

struct PortPlace<'a> {
    props: &'a Props,
    /// Its two ends, with the turn of a label that starts there and lies over the port.
    ends: [(f64, f64, i32); 2],
}

/// A harness connector: its box, and where its bundle leaves it.
struct Connector {
    kind: String,
    bundle: (f64, f64),
    inward: (f64, f64),
    entries: Vec<(String, f64, f64, i32)>,
}

struct Work<'a, 'c> {
    doc: &'a Document,
    cx: &'c mut Context,
    h: f64,
    out: Converted,
    pins: HashMap<(i64, i64), usize>,
    lines: Lines,
}

/// Convert a sheet. `below` says that a sheet symbol of the design shows it.
pub fn convert(doc: &Document, cx: &mut Context, id: String, below: bool) -> Converted {
    let name = doc.file.rsplit_once('.').map_or(doc.file.as_str(), |(n, _)| n);
    let mut parameters = cx.parameters.clone();
    parameters.extend(doc.parameters().filter(|(_, v)| !v.is_empty() && *v != "*").map(|(k, v)| (k.to_lowercase(), v.to_string())));
    let out = Converted { sheet: Sheet::new(&id, name), subs: Vec::new(), parts: Vec::new(), parameters };
    let mut w = Work { doc, cx, h: height(doc), out, pins: HashMap::new(), lines: Lines::default() };
    w.parts();
    w.wires();
    w.names(below);
    w.rest();
    w.out
}

impl<'a> Work<'a, '_> {
    fn at(&self, p: &Props) -> (f64, f64) {
        self.place(p.unit("LOCATION.X"), p.unit("LOCATION.Y"))
    }

    fn place(&self, x: f64, y: f64) -> (f64, f64) {
        (shapes::round(x), shapes::round(self.h - y))
    }

    fn touch(&mut self, x: f64, y: f64) {
        *self.pins.entry(spot(x, y)).or_default() += 1;
    }

    fn label(&mut self, x: f64, y: f64, rot: i32, text: String, kind: LabelKind, dir: PortDir) {
        let id = self.cx.ids.next("l");
        self.out.sheet.labels.push(Label { id, x, y, rot, text, kind, dir });
    }

    fn wire(&mut self, a: (f64, f64), b: (f64, f64), bus: bool) {
        if (a.0 - b.0).hypot(a.1 - b.1) < 1e-3 {
            return;
        }
        if self.out.sheet.wires.len() >= MAX_WIRES {
            self.cx.notes.lost.add("wires, as the sheet has too many");
            return;
        }
        let id = self.cx.ids.next("w");
        self.lines.add([a.0, a.1, b.0, b.1]);
        self.out.sheet.wires.push(Wire { id, x1: a.0, y1: a.1, x2: b.0, y2: b.1, bus });
    }

    // --- parts -------------------------------------------------------------------------------------

    fn parts(&mut self) {
        let doc = self.doc;
        let masks: Vec<[f64; 4]> = doc
            .top(kind::COMPILE_MASK)
            .map(|(_, r)| {
                let ((x1, y1), (x2, y2)) = (self.at(&r.props), self.place(r.props.unit("CORNER.X"), r.props.unit("CORNER.Y")));
                [x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)]
            })
            .collect();
        let mut masked = Vec::new();
        for (i, r) in doc.top(kind::COMPONENT) {
            let mut part = self.part(i, r);
            if masks.iter().any(|m| part.x >= m[0] && part.x <= m[2] && part.y >= m[1] && part.y <= m[3]) {
                part.dnp = true;
                masked.push(part.reference.clone());
            }
            self.out.parts.push((r.props.text("UNIQUEID").to_uppercase(), part.id.clone()));
            self.out.sheet.parts.push(part);
        }
        self.cx.notes.about("Parts under a compile mask, which Altium leaves out of the design, are here but marked as not fitted: ", &masked, ".");
    }

    fn part(&mut self, at: usize, r: &'a Record) -> Part {
        let doc = self.doc;
        let p = &r.props;
        let frame = Frame { x: p.unit("LOCATION.X"), y: p.unit("LOCATION.Y"), rot: turned(p), mirror: p.yes("ISMIRRORED") };
        let unit = p.int("CURRENTPARTID").clamp(1, 1000) as u32;
        let mode = p.int("DISPLAYMODE");
        let own: Vec<(&str, &str)> = doc.below(at, kind::PARAMETER).map(|c| (c.props.text("NAME"), c.props.text("TEXT"))).collect();
        let reference = doc.below(at, kind::DESIGNATOR).next().map_or("", |d| d.props.text("TEXT")).trim().to_string();

        let mut drawings: BTreeMap<u32, Drawing> = BTreeMap::new();
        for c in &r.children {
            let c = &doc.records[*c];
            if c.props.int("OWNERPARTDISPLAYMODE") != mode {
                continue;
            }
            let of = c.props.int("OWNERPARTID").clamp(0, 1000) as u32;
            let drawing = drawings.entry(of).or_default();
            if c.kind == kind::PIN {
                let mut raw = RawPin::from_props(&c.props);
                // Newer files keep the net of a hidden pin as a parameter of the pin.
                let below = c.children.iter().map(|g| &doc.records[*g]).find(|g| g.kind == kind::PARAMETER && g.props.text("NAME").eq_ignore_ascii_case("HiddenNetName"));
                if let Some(net) = below.map(|g| g.props.text("TEXT")).filter(|t| !t.is_empty()) {
                    raw.hidden_net = net.to_string();
                }
                if raw.is_hidden() && !raw.hidden_net.trim().is_empty() {
                    raw.hidden_net = self.cx.names.of(&raw.hidden_net);
                }
                drawing.add_pin(&raw, &frame, of);
            } else {
                let size = doc.font_size(c.props.int("FONTID"));
                let shown = |t: &'a str| (!t.starts_with('=')).then_some(t);
                drawing.graphics.extend(shapes::graphics(c.kind, &c.props, &frame, of, size, shown, &mut self.cx.notes.simpler));
            }
        }

        let library_name = p.text("LIBREFERENCE");
        let (value, mut props) = values(&own, library_name, &self.out.parameters);
        if let Some(model) = footprint(doc, at) {
            props.insert("footprint".into(), format!("altium:{}", clean(model)));
        }
        let mut part = Part {
            id: self.cx.ids.next("p"),
            x: shapes::round(frame.x),
            y: shapes::round(self.h - frame.y),
            rot: frame.rot,
            mirror: frame.mirror,
            unit,
            // A picture on the sheet that is no part of the product.
            reference: if p.int("COMPONENTKIND") == 2 { format!("#{}", if reference.is_empty() { "LOGO" } else { &reference }) } else { reference.clone() },
            value,
            props,
            ..Default::default()
        };
        for pin in drawings.iter().filter(|(u, _)| **u == 0 || **u == unit).flat_map(|(_, d)| &d.pins) {
            let (x, y) = part.transform(pin.x, pin.y);
            self.touch(x, y);
        }
        let shape = Shape {
            name: library_name.to_string(),
            library: p.text("SOURCELIBRARYNAME").to_string(),
            description: p.text("COMPONENTDESCRIPTION").to_string(),
            prefix: prefix(&reference),
            mode,
            // Altium counts one more than there are.
            units: (p.int("PARTCOUNT") - 1).clamp(1, 1000) as u32,
            drawings,
        };
        part.symbol = self.cx.bank.id(shape, unit);
        part
    }

    // --- wires -------------------------------------------------------------------------------------

    fn wires(&mut self) {
        let doc = self.doc;
        let mut crossings: Vec<(f64, f64)> = doc.top(kind::JUNCTION).map(|(_, r)| self.at(&r.props)).collect();
        crossings.truncate(MAX_WIRES);
        for (what, bus) in [(kind::WIRE, false), (kind::BUS, true), (kind::HARNESS_WIRE, true)] {
            for (_, r) in doc.top(what) {
                let pts: Vec<(f64, f64)> = shapes::points(&r.props).into_iter().map(|[x, y]| self.place(x, y)).collect();
                for pair in pts.windows(2) {
                    // Lines that cross are joined where Altium has a junction: Electura joins them
                    // where one of them ends.
                    let (a, b) = (pair[0], pair[1]);
                    let mut stops: Vec<(f64, f64)> = crossings.iter().copied().filter(|c| super::touch::on_line(c.0, c.1, [a.0, a.1, b.0, b.1])).collect();
                    stops.push(b);
                    stops.sort_by(|p, q| (p.0 - a.0).hypot(p.1 - a.1).total_cmp(&(q.0 - a.0).hypot(q.1 - a.1)));
                    let mut from = a;
                    for to in stops {
                        self.wire(from, to, bus);
                        from = to;
                    }
                }
            }
        }
        for (_, r) in doc.top(kind::BUS_ENTRY) {
            let (a, b) = (self.at(&r.props), self.place(r.props.unit("CORNER.X"), r.props.unit("CORNER.Y")));
            self.wire(a, b, false);
        }
    }

    // --- what names nets ---------------------------------------------------------------------------

    fn names(&mut self, below: bool) {
        let doc = self.doc;
        let scope = self.cx.scope;

        // Everything that a port could touch has to be known first.
        let ports: Vec<PortPlace> = doc
            .top(kind::PORT)
            .map(|(_, r)| {
                let (x, y) = self.at(&r.props);
                let width = r.props.unit("WIDTH");
                let ends = if r.props.int("STYLE") >= 4 { [(x, y, 270), (x, shapes::round(y - width), 90)] } else { [(x, y, 0), (shapes::round(x + width), y, 180)] };
                PortPlace { props: &r.props, ends }
            })
            .collect();
        for p in &ports {
            p.ends.iter().for_each(|e| self.touch(e.0, e.1));
        }
        let powers: Vec<&Props> = doc.top(kind::POWER).map(|(_, r)| &r.props).collect();
        for p in &powers {
            let (x, y) = self.at(p);
            self.touch(x, y);
        }
        let symbols: Vec<(usize, &Record)> = doc.top(kind::SHEET_SYMBOL).collect();
        for (i, r) in &symbols {
            for e in doc.below(*i, kind::SHEET_ENTRY) {
                let (x, y) = self.edge(&r.props, &e.props);
                self.touch(x, y);
            }
        }
        let connectors = self.connectors(&ports);

        // Which harness every line, port and entry of a harness belongs to, and what it is called.
        let lines: Vec<[f64; 4]> = doc
            .top(kind::HARNESS_WIRE)
            .flat_map(|(_, r)| shapes::points(&r.props).windows(2).map(|p| [p[0], p[1]]).collect::<Vec<_>>())
            .map(|[a, b]| {
                let ((x1, y1), (x2, y2)) = (self.place(a[0], a[1]), self.place(b[0], b[1]));
                [x1, y1, x2, y2]
            })
            .take(MAX_WIRES)
            .collect();
        let mut web = Web::new(lines);
        let mut types: HashMap<usize, String> = HashMap::new();
        let mut titles: HashMap<usize, String> = HashMap::new();
        for c in &connectors {
            let n = web.place(c.bundle.0, c.bundle.1);
            types.entry(n).or_insert_with(|| c.kind.clone());
        }
        for p in ports.iter().filter(|p| !p.props.text("HARNESSTYPE").is_empty()) {
            let (a, b) = (web.place(p.ends[0].0, p.ends[0].1), web.place(p.ends[1].0, p.ends[1].1));
            for n in [a, b] {
                types.entry(n).or_insert_with(|| p.props.text("HARNESSTYPE").to_string());
                titles.entry(n).or_insert_with(|| self.cx.names.of(p.props.text("NAME")));
            }
        }
        for (i, r) in &symbols {
            for e in doc.below(*i, kind::SHEET_ENTRY).filter(|e| !e.props.text("HARNESSTYPE").is_empty()) {
                let (x, y) = self.edge(&r.props, &e.props);
                let n = web.place(x, y);
                types.entry(n).or_insert_with(|| e.props.text("HARNESSTYPE").to_string());
            }
        }
        for (n, c) in connectors.iter().enumerate() {
            let at = web.place(c.bundle.0, c.bundle.1);
            let title = titles.get(&at).cloned().unwrap_or_else(|| format!("{}_{}", member(&c.kind), n + 1));
            let Some(members) = self.members(&c.kind) else { continue };
            self.wire(c.bundle, (shapes::round(c.bundle.0 + c.inward.0), shapes::round(c.bundle.1 + c.inward.1)), true);
            self.label(c.bundle.0, c.bundle.1, 0, group(&title, &members), LabelKind::Local, PortDir::Passive);
            for (name, x, y, rot) in &c.entries {
                self.label(*x, *y, *rot, format!("{title}.{name}"), LabelKind::Local, PortDir::Passive);
            }
        }

        // Power ports. A net label with the name of one is on the same net.
        let mut global: BTreeSet<String> = BTreeSet::new();
        for p in &powers {
            let (x, y) = self.at(p);
            let name = self.cx.names.of(p.text("TEXT"));
            if name.is_empty() {
                continue;
            }
            if scope == Scope::Strict {
                self.label(x, y, turned(p), name, LabelKind::Local, PortDir::Passive);
                self.cx.notes.simpler.add("power ports as labels, as the project keeps them to their sheet");
                continue;
            }
            global.insert(name.clone());
            if p.yes("ISCROSSSHEETCONNECTOR") {
                self.label(x, y, turned(p), name, LabelKind::Global, PortDir::Passive);
                continue;
            }
            let style = p.int("STYLE");
            let symbol = power::symbol(style);
            self.cx.power.insert(style);
            let reference = self.cx.ids.next("#PWR");
            let id = self.cx.ids.next("p");
            let rot = power::rotation(style, p.int("ORIENTATION"));
            self.out.sheet.parts.push(Part { id, symbol: symbol.id, x, y, rot, unit: 1, reference, value: name, ..Default::default() });
        }
        if scope != Scope::Strict {
            let symbols = self.out.sheet.parts.iter().map(|p| p.symbol.as_str()).collect::<BTreeSet<_>>();
            global.extend(symbols.into_iter().flat_map(|s| self.cx.bank.hidden_nets(s)));
        }

        // Ports are connected at either end.
        for port in &ports {
            let name = self.cx.names.of(port.props.text("NAME"));
            if name.is_empty() {
                continue;
            }
            let bundle = port.props.text("HARNESSTYPE");
            let text = if bundle.is_empty() { name } else { self.members(bundle).map_or(name.clone(), |m| group(&name, &m)) };
            let same_place = |e: &(f64, f64, i32)| port.ends.iter().filter(|o| spot(o.0, o.1) == spot(e.0, e.1)).count();
            let mut used: Vec<(f64, f64, i32)> =
                port.ends.iter().copied().filter(|e| self.lines.at(e.0, e.1).next().is_some() || self.pins.get(&spot(e.0, e.1)).is_some_and(|n| *n > same_place(e))).collect();
            if used.is_empty() {
                used.push(port.ends[0]);
            }
            let kind = match scope {
                Scope::Flat | Scope::Global => LabelKind::Global,
                _ if below => LabelKind::Port,
                _ => LabelKind::Local,
            };
            for (x, y, rot) in used {
                self.label(x, y, rot, text.clone(), kind, direction(port.props));
            }
        }

        // Net labels.
        for (_, r) in doc.top(kind::NET_LABEL) {
            let (x, y) = self.at(&r.props);
            let name = self.cx.names.of(r.props.text("TEXT"));
            if name.is_empty() {
                continue;
            }
            let bundle = if web.lines.at(x, y).next().is_some() { types.get(&web.place(x, y)).cloned() } else { None };
            let text = bundle.and_then(|b| self.members(&b)).map_or(name.clone(), |m| group(&name, &m));
            let kind = if scope == Scope::Global || global.contains(&name) { LabelKind::Global } else { LabelKind::Local };
            self.label(x, y, turned(&r.props), text, kind, PortDir::Passive);
        }
        if below && matches!(scope, Scope::Hierarchical | Scope::Strict) {
            self.keep_apart();
        }

        for (i, r) in symbols {
            self.sub(i, r);
        }
    }

    /// A port and a net label of the same name are the same net in Electura, but in Altium only when
    /// a wire joins them. Where none does, the label gets another name.
    fn keep_apart(&mut self) {
        let sheet = &self.out.sheet;
        let mut web = Web::new(sheet.wires.iter().map(|w| [w.x1, w.y1, w.x2, w.y2]));
        let mut nodes: HashMap<(&str, LabelKind2), usize> = HashMap::new();
        for l in &sheet.labels {
            let n = web.place(l.x, l.y);
            match nodes.get(&(l.text.as_str(), l.kind.into())) {
                Some(first) => web.join(*first, n),
                None => drop(nodes.insert((l.text.as_str(), l.kind.into()), n)),
            }
        }
        let apart: BTreeSet<String> = nodes
            .iter()
            .filter(|((_, k), _)| *k == LabelKind2::Port)
            .filter_map(|((name, _), port)| {
                let label = *nodes.get(&(*name, LabelKind2::Local))?;
                (web.find(label) != web.find(*port)).then(|| name.to_string())
            })
            .collect();
        for l in self.out.sheet.labels.iter_mut().filter(|l| l.kind == LabelKind::Local && apart.contains(&l.text)) {
            // In front of the brackets of a bus.
            let end = l.text.find(['[', '{']).unwrap_or(l.text.len());
            l.text.insert_str(end, "_net");
        }
        let names: Vec<&String> = apart.iter().collect();
        self.cx.notes.about(
            "In Altium a port and a net label of the same name are two nets when no wire joins them; the label got '_net' behind its name: ",
            &names,
            &format!(" (sheet {}).", self.out.sheet.name),
        );
    }

    /// The members of a type of harness. A type that no connector and no file describes has none.
    fn members(&mut self, kind: &str) -> Option<Vec<String>> {
        let found = self.cx.harness.get(&kind.to_lowercase()).filter(|m| !m.is_empty()).cloned();
        if found.is_none() {
            self.cx.notes.say(format!("What is in the signal harness '{kind}' is not described in the files, so it is a single net here."));
        }
        found
    }

    /// The place of an entry on the edge of its box.
    fn edge(&self, of: &Props, entry: &Props) -> (f64, f64) {
        let (x, y) = self.at(of);
        let (side, pos) = on_edge(entry);
        let b = Block { x, y, w: of.unit("XSIZE"), h: of.unit("YSIZE"), ..Default::default() };
        let (x, y) = b.pin_point(&BlockPin { side, pos, ..Default::default() });
        (shapes::round(x), shapes::round(y))
    }

    fn connectors(&mut self, ports: &[PortPlace]) -> Vec<Connector> {
        let doc = self.doc;
        let mut out = Vec::new();
        for (i, r) in doc.top(kind::HARNESS_CONNECTOR) {
            let p = &r.props;
            let (x, y) = self.at(p);
            let (w, h) = (p.unit("XSIZE"), p.unit("YSIZE"));
            let from = p.unit("PRIMARYCONNECTIONPOSITION");
            let entries: Vec<(String, f64, f64, i32)> = doc
                .below(i, kind::HARNESS_ENTRY)
                .map(|e| {
                    let (x, y) = self.edge(p, &e.props);
                    (member(super::harness_entry(&e.props)), x, y, outward(on_edge(&e.props).0))
                })
                .filter(|e| !e.0.is_empty())
                .collect();
            for e in &entries {
                self.touch(e.1, e.2);
            }
            // The bundle leaves on the side where something of a harness begins.
            let sides = [((x + w, y + from), (-5.0, 0.0)), ((x, y + from), (5.0, 0.0)), ((x + from, y), (0.0, 5.0)), ((x + from, y + h), (0.0, -5.0))];
            let meets = |(x, y): (f64, f64)| {
                self.lines.at(x, y).any(|l| self.out.sheet.wires.get(l).is_some_and(|w| w.bus)) || ports.iter().any(|p| p.ends.iter().any(|e| spot(e.0, e.1) == spot(x, y)))
            };
            let (bundle, inward) = sides.into_iter().find(|s| meets(s.0)).unwrap_or(sides[0]);
            self.touch(bundle.0, bundle.1);
            let kind = doc.below(i, kind::HARNESS_TYPE).next().map_or("", |t| t.props.text("TEXT")).to_string();
            out.push(Connector { kind, bundle: (shapes::round(bundle.0), shapes::round(bundle.1)), inward, entries });
        }
        out
    }

    // --- sub-sheets --------------------------------------------------------------------------------

    fn sub(&mut self, at: usize, r: &Record) {
        let doc = self.doc;
        let p = &r.props;
        let (x, y) = self.at(p);
        let (w, h) = (p.unit("XSIZE"), p.unit("YSIZE"));
        let title = doc.below(at, kind::SHEET_NAME).next().map_or("", |t| t.props.text("TEXT")).trim();
        let file = doc.below(at, kind::FILE_NAME).next().map_or("", |t| t.props.text("TEXT")).trim();
        // One sheet symbol can show several files; the first is taken.
        let mut files = file.split(';').map(str::trim).filter(|f| !f.is_empty());
        let first = files.next().unwrap_or("").to_string();
        if files.next().is_some() {
            self.cx.notes.say(format!("The sheet symbol '{title}' shows several files at once ({file}); only the first is under it here."));
        }
        let channels = channels(title);
        let joined = matches!(self.cx.scope, Scope::Hierarchical | Scope::Strict);
        let mut pins: Vec<(BlockPin, bool)> = Vec::new();
        for e in doc.below(at, kind::SHEET_ENTRY) {
            let raw = e.props.text("NAME").trim();
            let inner = channels.as_ref().and_then(|_| repeated(raw)).and_then(|l| l.strip_suffix(')'));
            let name = self.cx.names.of(inner.unwrap_or(raw));
            let bundle = e.props.text("HARNESSTYPE");
            let name = if bundle.is_empty() { name } else { self.members(bundle).map_or(name.clone(), |m| group(&name, &m)) };
            let (side, pos) = on_edge(&e.props);
            if name.is_empty() {
                continue;
            }
            if joined {
                pins.push((BlockPin { name, side, pos }, inner.is_some()));
            } else {
                self.cx.notes.lost.add("entries of sheet symbols, as the project joins its nets by name and not through them");
            }
        }
        let uid = p.text("UNIQUEID").to_uppercase();
        let Some((name, from, to)) = channels else {
            let name = if title.is_empty() { first.rsplit_once('.').map_or(first.as_str(), |f| f.0) } else { title };
            let block = Block { id: self.cx.ids.next("b"), x, y, w, h, name: name.to_string(), sheet: String::new(), pins: pins.into_iter().map(|p| p.0).collect() };
            self.out.subs.push(Sub { uid, file: first, blocks: vec![block] });
            return;
        };

        // A sheet that is repeated: one block for every channel, below the sheet. What was at the
        // sheet symbol gets a name, and so does every pin of the blocks.
        self.cx.notes.say(format!("'{title}' is {} blocks here, below the drawing on sheet {}, joined to it by names.", to - from + 1, self.out.sheet.name));
        let whole = Block { x, y, w, h, ..Default::default() };
        let own = |pin: &BlockPin| format!("{name}.{}", pin.name);
        for (pin, many) in &pins {
            let (px, py) = whole.pin_point(pin);
            let text = if *many { format!("{}[{from}..{to}]", own(pin)) } else { own(pin) };
            self.label(px, py, outward(pin.side), text, LabelKind::Local, PortDir::Passive);
        }
        let mut blocks = Vec::new();
        let top = self.h.max(self.out.sheet.wires.iter().fold(0.0, |m, w| w.y1.max(w.y2).max(m))) + 60.0 + self.out.subs.iter().filter(|s| s.blocks.len() > 1).map(|s| s.blocks[0].h + 80.0).sum::<f64>();
        for n in from..=to {
            let bx = 100.0 + (n - from) as f64 * (w + 200.0);
            let block = Block { id: self.cx.ids.next("b"), x: bx, y: top, w, h, name: format!("{name}{n}"), sheet: String::new(), pins: pins.iter().map(|p| p.0.clone()).collect() };
            for (pin, many) in &pins {
                let (px, py) = block.pin_point(pin);
                let (px, py) = (shapes::round(px), shapes::round(py));
                let text = if *many { format!("{}{n}", own(pin)) } else { own(pin) };
                if electura_core::bus::is_bus(&text) {
                    let (dx, dy) = [(10.0, 0.0), (0.0, 10.0), (-10.0, 0.0), (0.0, -10.0)][outward(pin.side) as usize / 90];
                    self.wire((px, py), (px + dx, py + dy), true);
                }
                self.label(px, py, outward(pin.side), text, LabelKind::Local, PortDir::Passive);
            }
            blocks.push(block);
        }
        self.out.subs.push(Sub { uid, file: first, blocks });
    }

    // --- the rest ----------------------------------------------------------------------------------

    fn rest(&mut self) {
        let doc = self.doc;
        let template = doc.of_template();
        for (_, r) in doc.top(kind::NO_ERC) {
            let (x, y) = self.at(&r.props);
            let alone = self.lines.at(x, y).next().is_none();
            if alone && self.pins.contains_key(&spot(x, y)) {
                let id = self.cx.ids.next("n");
                self.out.sheet.flags.push(NoConnect { id, x, y });
            } else {
                self.cx.notes.lost.add("no-ERC marks that are not on an unconnected pin");
            }
        }
        let mut drawn = 0;
        for (i, r) in doc.records.iter().enumerate() {
            if r.parent.is_some() || template.contains(&i) {
                continue;
            }
            let lost = &mut self.cx.notes.lost;
            match r.kind {
                kind::LABEL | kind::TEXT_FRAME | kind::NOTE | kind::HYPERLINK => self.text(r),
                kind::BEZIER | kind::POLYLINE | kind::POLYGON | kind::ELLIPSE | kind::PIE | kind::ROUND_RECT | kind::ELLIPSE_ARC | kind::ARC | kind::LINE | kind::RECT => drawn += 1,
                kind::IMAGE => lost.add("pictures on a sheet"),
                kind::PARAMETER_SET => lost.add("directives on nets (classes, pairs and rules come from the board)"),
                kind::BLANKET => lost.add("blankets"),
                _ => {}
            }
        }
        self.cx.notes.lost.many("lines and shapes drawn on a sheet", drawn);
        if !template.is_empty() {
            self.cx.notes.say("The frame and the title block of a template are left out: Electura draws its own.");
        }
        let all = self.doc.records.iter().filter(|r| r.kind == kind::COMPONENT && matches!(r.props.int("COMPONENTKIND"), 4 | 5)).count();
        self.cx.notes.lost.many("marks that keep a part out of the parts list", all);
    }

    fn text(&mut self, r: &Record) {
        let p = &r.props;
        let parameters = &self.out.parameters;
        let raw = text::resolve(p.text("TEXT"), |n| parameters.get(&n.to_lowercase()).map(String::as_str)).to_string();
        let size = self.doc.font_size(p.int("FONTID"));
        let boxed = matches!(r.kind, kind::TEXT_FRAME | kind::NOTE);
        // The text of a frame starts below its upper left corner; that of a label ends at its foot.
        let (x, y) = if boxed { self.place(p.unit("LOCATION.X").min(p.unit("CORNER.X")), p.unit("LOCATION.Y").max(p.unit("CORNER.Y")) - size) } else { self.at(p) };
        let text = raw.replace("~1", "\n");
        let text = text.trim_end();
        if text.trim().is_empty() {
            return;
        }
        if p.int("ORIENTATION") % 2 != 0 {
            self.cx.notes.simpler.add("upright texts");
        }
        let id = self.cx.ids.next("t");
        self.out.sheet.texts.push(Text { id, x: x + if boxed { 2.0 } else { 0.0 }, y, text: text.to_string(), size: shapes::round(size), ..Default::default() });
    }
}

/// [`LabelKind`] as a key.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum LabelKind2 {
    Local,
    Global,
    Port,
}

impl From<LabelKind> for LabelKind2 {
    fn from(k: LabelKind) -> LabelKind2 {
        match k {
            LabelKind::Local => LabelKind2::Local,
            LabelKind::Global => LabelKind2::Global,
            LabelKind::Port => LabelKind2::Port,
        }
    }
}

/// What stands behind `Repeat(`.
fn repeated(text: &str) -> Option<&str> {
    text.get(..7).filter(|h| h.eq_ignore_ascii_case("repeat(")).map(|_| &text[7..])
}

/// `Repeat(NAME,1,4)`: a sheet that is there several times.
fn channels(title: &str) -> Option<(String, i64, i64)> {
    let mut parts = repeated(title)?.strip_suffix(')')?.split(',').map(str::trim);
    let (name, from, to) = (parts.next()?, parts.next()?.parse::<i64>().ok()?, parts.next()?.parse::<i64>().ok()?);
    let (from, to) = (from.min(to), from.max(to));
    (from >= 0 && to - from < MAX_CHANNELS).then(|| (member(name), from, to))
}

/// The name of the footprint a component is used with.
fn footprint(doc: &Document, at: usize) -> Option<&str> {
    let models = || {
        let list = doc.records[at].children.iter().filter(|c| doc.records[**c].kind == kind::IMPLEMENTATIONS);
        list.flat_map(|l| doc.below(*l, kind::IMPLEMENTATION)).filter(|m| m.props.text("MODELTYPE").eq_ignore_ascii_case("PCBLIB"))
    };
    let name = models().find(|m| m.props.yes("ISCURRENT")).or_else(|| models().next())?.props.text("MODELNAME").trim();
    (!name.is_empty()).then_some(name)
}

/// The value of a part and its other properties. Altium shows the comment of a part, which may
/// refer to a parameter; many libraries leave the name of the part there and keep the value apart.
pub fn values(own: &[(&str, &str)], library_name: &str, around: &BTreeMap<String, String>) -> (String, BTreeMap<String, String>) {
    fn named<'a>(own: &[(&str, &'a str)], n: &str) -> Option<&'a str> {
        own.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| *v)
    }
    let find = |n: &str| named(own, n);
    let full = |t: &str| -> String {
        let t = text::resolve(t, |n| find(n));
        let t = text::resolve(t, |n| around.get(&n.to_lowercase()).map(String::as_str));
        if t.starts_with('=') || t == "*" { String::new() } else { t.trim().to_string() }
    };
    let (comment, value) = (full(find("Comment").unwrap_or("")), full(find("Value").unwrap_or("")));
    let named = comment.is_empty() || comment.eq_ignore_ascii_case(library_name.trim());
    let shown = if named && !value.is_empty() { &value } else { &comment };
    let mut props = BTreeMap::new();
    for (name, other) in [("Comment", &comment), ("Value", &value)] {
        if !other.is_empty() && other != shown {
            props.insert(name.to_string(), other.clone());
        }
    }
    for (name, v) in own {
        let v = full(v);
        let lower = name.to_lowercase();
        if v.is_empty() || name.trim().is_empty() || matches!(lower.as_str(), "comment" | "value" | "footprint") {
            continue;
        }
        // A link is a pair: what it is, and where it goes.
        let link = lower.strip_suffix("url").and_then(|n| find(&format!("{n}description"))).is_some_and(|d| d.to_lowercase().contains("datasheet"));
        props.entry(if link { "datasheet".into() } else { text::prop_key(name) }).or_insert(v);
    }
    (shown.clone(), props)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_is_what_tells_parts_apart() {
        let none = BTreeMap::new();
        let of = |own: &[(&str, &str)], lib: &str| values(own, lib, &none).0;
        assert_eq!(of(&[("Comment", "=Value"), ("Value", "10k")], "RES"), "10k");
        assert_eq!(of(&[("Comment", "RES"), ("Value", "10k")], "RES"), "10k");
        assert_eq!(of(&[("Comment", "LM358"), ("Value", "")], "LM358"), "LM358");
        assert_eq!(of(&[("Comment", "4k7"), ("Value", "1k")], "RES"), "4k7");
        let (_, props) = values(&[("Comment", "4k7"), ("Value", "1k"), ("ComponentLink1Description", "Datasheet"), ("ComponentLink1URL", "http://x"), ("Manufacturer Part Number", "A1")], "RES", &none);
        assert_eq!((props["Value"].as_str(), props["datasheet"].as_str(), props["mpn"].as_str()), ("1k", "http://x", "A1"));
    }

    #[test]
    fn repeated_sheets_are_understood() {
        assert_eq!(channels("Repeat(CH, 1, 4)"), Some(("CH".into(), 1, 4)));
        assert_eq!(channels("REPEAT(CH,1,100000)"), None);
        assert_eq!(channels("Repeatér"), None);
    }
}
