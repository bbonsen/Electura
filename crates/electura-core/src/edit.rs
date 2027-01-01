//! Changes to a design in the terms a person would use: add this part between these nets, connect
//! this pin to that one, take this resistor out.
//!
//! For callers that cannot point at a drawing: the assistant, outside agents, scripts. They name
//! parts, pins and nets; where things go on the sheet is worked out here. What was asked for is
//! checked against the netlist afterwards, so an edit never joins two nets by accident: it does what
//! it says or it fails, and then nothing has changed.
//!
//! Pins are written `U1.3` or `U1.RESET` (number or name), pins of a block `LED A.IN`.

use crate::annotate::split_ref;
use crate::bus;
use crate::model::*;
use crate::drawing::SheetShape;
use crate::netlist::{analyze, instances, Analysis};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

type Pt = (f64, f64);
const STEP: f64 = 10.0;

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Edit {
    /// Put a part on a sheet, with its pins connected.
    AddPart {
        /// Symbol id, e.g. `builtin:R`.
        symbol: String,
        #[serde(default)]
        value: Option<String>,
        /// Pin number or name -> net name or another pin.
        #[serde(default)]
        pins: BTreeMap<String, String>,
        /// Name or id of the sheet; the sheet of what it is connected to, or the top one, when left out.
        #[serde(default)]
        sheet: Option<String>,
        /// Reference of a part to place it close to.
        #[serde(default)]
        near: Option<String>,
        #[serde(default)]
        footprint: Option<String>,
        /// The next free number when left out.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
        #[serde(default)]
        unit: Option<u32>,
        #[serde(default)]
        props: BTreeMap<String, String>,
    },
    /// Join a pin to a net or to another pin.
    Connect { pin: String, to: String },
    /// Mark a pin as left open on purpose.
    NoConnect { pin: String },
    /// Change the value, footprint or other facts of a part. A property set to "" is removed.
    Set {
        #[serde(rename = "ref")]
        reference: String,
        #[serde(default)]
        value: Option<String>,
        #[serde(default)]
        footprint: Option<String>,
        #[serde(default)]
        dnp: Option<bool>,
        #[serde(default)]
        props: BTreeMap<String, String>,
    },
    /// Take parts (by reference) or single items (by id) off the sheet. What hung on a removed part
    /// alone goes with it.
    Remove { items: Vec<String> },
    /// Move a component on the board; tracks stay where they are.
    MoveOnBoard {
        #[serde(rename = "ref")]
        reference: String,
        x: f64,
        y: f64,
        #[serde(default)]
        rot: Option<f64>,
        #[serde(default)]
        side: Option<BoardSide>,
    },
}

/// Where the edit finds symbols that are not in the project yet, by id.
pub type Library<'a> = &'a dyn Fn(&str) -> Option<Symbol>;

/// The project with all edits made, and what each of them did, in words.
pub fn edit(project: &Project, edits: &[Edit], library: Library) -> Result<(Project, Vec<String>), String> {
    let mut e = Editor { p: project.clone(), library, last_id: last_id(project), fresh: HashMap::new(), last: HashMap::new() };
    let mut did = Vec::new();
    for (i, edit) in edits.iter().enumerate() {
        did.push(e.apply(edit).map_err(|err| if edits.len() > 1 { format!("edit {}: {err}", i + 1) } else { err })?);
    }
    Ok((e.p, did))
}

struct Editor<'a> {
    p: Project,
    library: Library<'a>,
    last_id: u64,
    /// Nets that these edits made, by sheet index and name: the pin that has the name, so that the
    /// next part can be drawn in line with it.
    fresh: HashMap<(usize, String), Fresh>,
    /// Where the last part went, per sheet.
    last: HashMap<usize, Pt>,
}

#[derive(Clone)]
struct Fresh {
    pin: Pt,
    out: Pt,
    label: Id,
}

/// A pin of a part or a block, on its sheet.
#[derive(Clone)]
struct Spot {
    sheet: usize,
    inst: String,
    at: Pt,
    /// Away from the body.
    out: Pt,
    name: String,
    /// The id of the block it belongs to; empty for a pin of a part.
    block: Id,
    net: Option<usize>,
    connected: bool,
}

#[derive(Clone)]
enum Target {
    Power(Box<Symbol>, String),
    Label(LabelKind, String),
    Pin(Spot),
}

#[derive(Clone, Copy, Debug)]
struct Area {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl Area {
    fn of(points: &[Pt]) -> Area {
        let mut a = Area { x1: f64::MAX, y1: f64::MAX, x2: f64::MIN, y2: f64::MIN };
        for p in points {
            a = Area { x1: a.x1.min(p.0), y1: a.y1.min(p.1), x2: a.x2.max(p.0), y2: a.y2.max(p.1) };
        }
        a
    }
    fn grow(self, d: f64) -> Area {
        Area { x1: self.x1 - d, y1: self.y1 - d, x2: self.x2 + d, y2: self.y2 + d }
    }
    fn meets(&self, o: &Area) -> bool {
        self.x1 < o.x2 && self.x2 > o.x1 && self.y1 < o.y2 && self.y2 > o.y1
    }
}

/// Items about to be drawn.
#[derive(Default, Clone)]
struct Draft {
    parts: Vec<Part>,
    wires: Vec<Wire>,
    labels: Vec<Label>,
    symbols: Vec<Symbol>,
    areas: Vec<Area>,
}

fn last_id(p: &Project) -> u64 {
    let board = p.board.iter().chain(p.layouts.iter().map(|l| &l.board));
    let mut ids: Vec<&str> = p.sheets.iter().map(|s| s.id.as_str()).chain(p.layouts.iter().map(|l| l.id.as_str())).collect();
    ids.extend(p.configurations.iter().map(|c| c.id.as_str()));
    for s in &p.sheets {
        ids.extend(s.parts.iter().map(|x| x.id.as_str()).chain(s.wires.iter().map(|x| x.id.as_str())).chain(s.labels.iter().map(|x| x.id.as_str())));
        ids.extend(s.blocks.iter().map(|x| x.id.as_str()).chain(s.flags.iter().map(|x| x.id.as_str())).chain(s.texts.iter().map(|x| x.id.as_str())).chain(s.drawings.iter().map(|x| x.id.as_str())));
    }
    for b in board {
        ids.extend(b.tracks.iter().map(|x| x.id.as_str()).chain(b.vias.iter().map(|x| x.id.as_str())).chain(b.zones.iter().map(|x| x.id.as_str())));
        ids.extend(b.keepouts.iter().map(|x| x.id.as_str()).chain(b.drawings.iter().map(|x| x.id.as_str())));
    }
    // What a layout or a configuration says of a part that is gone must not hold for a new one.
    ids.extend(p.configurations.iter().flat_map(|c| c.fitted.keys().chain(c.foreign.values().flat_map(|k| k.keys()))).chain(p.board.iter().chain(p.layouts.iter().map(|l| &l.board)).flat_map(|b| &b.omitted)).map(String::as_str));
    let number = |id: &str| id[id.trim_end_matches(|c: char| c.is_ascii_digit()).len()..].parse::<u64>().ok();
    ids.into_iter().filter_map(number).filter(|n| *n < u64::MAX / 2).max().unwrap_or(0)
}

fn near(a: Pt, b: Pt) -> bool {
    (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02
}
fn along(p: Pt, dir: Pt, d: f64) -> Pt {
    (p.0 + dir.0 * d, p.1 + dir.1 * d)
}
fn inward(dir: PinDir) -> Pt {
    match dir {
        PinDir::Right => (1.0, 0.0),
        PinDir::Left => (-1.0, 0.0),
        PinDir::Up => (0.0, -1.0),
        PinDir::Down => (0.0, 1.0),
    }
}
/// Which way a pin of a placed part leads away from the body.
fn outward(part: &Part, pin: &Pin) -> Pt {
    let d = inward(pin.dir);
    let (o, t) = (part.transform(0.0, 0.0), part.transform(d.0, d.1));
    (o.0 - t.0, o.1 - t.1)
}
fn in_unit(unit: u32, part: &Part) -> bool {
    unit == 0 || unit == part.unit
}
/// Clockwise rotation of a label that leads in a direction.
fn label_rot(dir: Pt) -> i32 {
    match (dir.0.round() as i32, dir.1.round() as i32) {
        (1, _) => 0,
        (_, 1) => 90,
        (-1, _) => 180,
        _ => 270,
    }
}
/// A pin name without the mark of an active-low signal.
fn plain(name: &str) -> &str {
    name.trim_start_matches('~').trim_matches(|c| c == '{' || c == '}')
}
fn pin_is(number: &str, name: &str, wanted: &str) -> bool {
    number.eq_ignore_ascii_case(wanted) || (!name.is_empty() && plain(name).eq_ignore_ascii_case(plain(wanted)))
}

fn body_points(sym: &Symbol, part: &Part) -> Vec<Pt> {
    let mut pts = Vec::new();
    for g in &sym.graphics {
        match g {
            Graphic::Line { pts: line, unit, .. } if in_unit(*unit, part) => pts.extend(line.iter().map(|p| (p[0], p[1]))),
            Graphic::Rect { x, y, w, h, unit, .. } if in_unit(*unit, part) => pts.extend([(*x, *y), (x + w, y + h)]),
            Graphic::Circle { cx, cy, r, unit, .. } | Graphic::Arc { cx, cy, r, unit, .. } if in_unit(*unit, part) => {
                pts.extend([(cx - r, cy - r), (cx + r, cy + r)])
            }
            _ => {}
        }
    }
    pts.into_iter().map(|p| part.transform(p.0, p.1)).collect()
}

/// The space a placed part takes on the sheet: body with pins, and its texts.
fn part_areas(sym: &Symbol, part: &Part) -> Vec<Area> {
    let mut pts = body_points(sym, part);
    let mut sides = (false, false);
    for pin in sym.pins.iter().filter(|p| in_unit(p.unit, part)) {
        let at = part.transform(pin.x, pin.y);
        let out = outward(part, pin);
        pts.extend([at, along(at, out, -pin.length)]);
        if out.0.abs() > 0.5 { sides.0 = true } else { sides.1 = true }
    }
    if pts.is_empty() {
        pts.push((part.x, part.y));
    }
    let body = Area::of(&pts);
    let width = |t: &str| t.chars().count() as f64 * 3.2 + 3.0;
    let (cx, cy) = ((body.x1 + body.x2) / 2.0, (body.y1 + body.y2) / 2.0);
    if sym.power {
        let half = width(&part.value) / 2.0;
        return vec![Area { x1: body.x1.min(cx - half), x2: body.x2.max(cx + half), ..body.grow(if sides.1 { 7.0 } else { 0.0 }) }];
    }
    let text = width(&part.reference).max(width(&part.value));
    let label = match sides {
        // Pins left and right: text above and below.
        (true, false) => Area { x1: cx - text / 2.0, x2: cx + text / 2.0, y1: body.y1 - 8.0, y2: body.y2 + 8.0 },
        (false, _) => Area { x1: cx, x2: body.x2 + text, y1: cy - 6.0, y2: cy + 6.0 },
        (true, true) => Area { x1: body.x1 - text, x2: body.x1 + 4.0, y1: body.y1 - 14.0, y2: body.y1 },
    };
    vec![body, label]
}

fn label_area(l: &Label) -> Area {
    let len = l.text.chars().count() as f64 * 3.2 + if l.kind == LabelKind::Local { 3.0 } else { 9.0 };
    let (dir, across) = match l.rot.rem_euclid(360) {
        0 => ((1.0, 0.0), 4.0),
        90 => ((0.0, 1.0), 4.0),
        180 => ((-1.0, 0.0), 4.0),
        _ => ((0.0, -1.0), 4.0),
    };
    let end = along((l.x, l.y), dir, len);
    let a = Area::of(&[(l.x, l.y), end]);
    match dir.0 == 0.0 {
        true => Area { x1: a.x1 - across, x2: a.x2 + across, ..a },
        false => Area { y1: a.y1 - across - 2.0, y2: a.y2 + across, ..a },
    }
}

fn wire_area(w: &Wire) -> Area {
    Area::of(&[(w.x1, w.y1), (w.x2, w.y2)]).grow(1.0)
}

impl Editor<'_> {
    fn apply(&mut self, edit: &Edit) -> Result<String, String> {
        match edit {
            Edit::AddPart { .. } => self.add_part(edit),
            Edit::Connect { pin, to } => self.connect(pin, to),
            Edit::NoConnect { pin } => self.no_connect(pin),
            Edit::Set { reference, value, footprint, dnp, props } => self.set(reference, value.as_deref(), footprint.as_deref(), *dnp, props),
            Edit::Remove { items } => self.remove(items),
            Edit::MoveOnBoard { reference, x, y, rot, side } => self.move_on_board(reference, (*x, *y), *rot, *side),
        }
    }

    fn id(&mut self, prefix: &str) -> Id {
        self.last_id += 1;
        format!("{prefix}{}", self.last_id)
    }

    // ---- finding things ----------------------------------------------------------------------

    /// Every (sheet index, part index, instance key) with a reference. Supply symbols and parts
    /// without a number are not found: many have the same one.
    fn parts_named(&self, reference: &str) -> Vec<(usize, usize, String)> {
        let mut out = Vec::new();
        if reference.contains('?') || reference.starts_with('#') {
            return out;
        }
        for inst in instances(&self.p, &mut Vec::new()) {
            for (i, part) in self.p.sheets[inst.sheet].parts.iter().enumerate() {
                if self.reference(&inst.key, part).eq_ignore_ascii_case(reference) {
                    out.push((inst.sheet, i, inst.key.clone()));
                }
            }
        }
        out
    }

    fn reference<'p>(&'p self, inst: &str, part: &'p Part) -> &'p str {
        crate::netlist::effective_ref(&self.p, inst, part)
    }

    fn find_sheet(&self, name: &str) -> Result<usize, String> {
        let hit = self.p.sheets.iter().position(|s| s.id == name).or_else(|| self.p.sheets.iter().position(|s| s.name.eq_ignore_ascii_case(name)));
        hit.ok_or_else(|| format!("There is no sheet '{name}'. Sheets: {}.", self.p.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")))
    }

    /// The pins `text` names, or None when it does not read as a pin of something in the design.
    fn spots(&self, text: &str, a: &Analysis) -> Option<Result<Vec<Spot>, String>> {
        let mut known = None;
        for (at, _) in text.match_indices('.') {
            let (owner, pin) = (text[..at].trim(), text[at + 1..].trim());
            let parts = self.parts_named(owner);
            let mut hits: Vec<Spot> = Vec::new();
            for (si, pi, inst) in &parts {
                let part = &self.p.sheets[*si].parts[*pi];
                let Some(sym) = self.p.symbols.get(&part.symbol).filter(|s| !s.power) else { continue };
                known = Some(owner.to_string());
                for p in sym.pins.iter().filter(|p| in_unit(p.unit, part) && pin_is(&p.number, &p.name, pin)) {
                    let fact = a.pins.iter().find(|f| f.path == *inst && f.part == part.id && f.number == p.number);
                    hits.push(Spot {
                        sheet: *si,
                        inst: inst.clone(),
                        at: part.transform(p.x, p.y),
                        out: outward(part, p),
                        name: format!("{}.{}", self.reference(inst, part), p.number),
                        block: Id::new(),
                        net: fact.map(|f| f.net),
                        connected: fact.is_some_and(|f| f.connected),
                    });
                }
            }
            for inst in instances(&self.p, &mut Vec::new()) {
                for b in self.p.sheets[inst.sheet].blocks.iter().filter(|b| b.name.eq_ignore_ascii_case(owner)) {
                    known = Some(owner.to_string());
                    for p in b.pins.iter().filter(|p| p.name.eq_ignore_ascii_case(pin)) {
                        hits.push(Spot {
                            sheet: inst.sheet,
                            inst: inst.key.clone(),
                            at: b.pin_point(p),
                            out: match p.side {
                                Side::Left => (-1.0, 0.0),
                                Side::Right => (1.0, 0.0),
                                Side::Top => (0.0, -1.0),
                                Side::Bottom => (0.0, 1.0),
                            },
                            name: format!("{}.{}", b.name, p.name),
                            block: b.id.clone(),
                            net: a.netlist.item_nets.get(&format!("{}|{}|{}", inst.key, b.id, p.name)).copied(),
                            connected: false,
                        });
                    }
                }
            }
            // A number is meant before a name.
            if hits.iter().any(|h| h.name.ends_with(&format!(".{pin}"))) {
                hits.retain(|h| h.name.ends_with(&format!(".{pin}")));
            }
            if !hits.is_empty() {
                return Some(Ok(hits));
            }
        }
        known.map(|owner| Err(format!("{owner} has no pin '{}'. {}", text[owner.len()..].trim_start_matches('.').trim(), self.pins_of(&owner))))
    }

    fn pins_of(&self, reference: &str) -> String {
        let mut names = Vec::new();
        for (si, pi, _) in self.parts_named(reference) {
            let part = &self.p.sheets[si].parts[pi];
            if let Some(sym) = self.p.symbols.get(&part.symbol) {
                names.extend(sym.pins.iter().filter(|p| in_unit(p.unit, part)).map(pin_label));
            }
        }
        names.dedup();
        list("Its pins", &names)
    }

    /// The one pin `text` names.
    fn spot(&self, text: &str, a: &Analysis) -> Result<Spot, String> {
        let hits = self.spots(text, a).unwrap_or_else(|| Err(format!("There is no pin '{text}'. Write a pin as U1.3 or U1.RESET.")))?;
        let same = hits.iter().all(|h| h.net == hits[0].net);
        if !same {
            let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
            return Err(format!("'{text}' is not one pin but {}. Name the one you mean by its number.", names.join(", ")));
        }
        Ok(hits.into_iter().next().unwrap())
    }

    /// What to draw at a pin on a sheet to join it to `to`, a net or a pin.
    fn target(&self, to: &str, sheet: usize, inst: &str, a: &Analysis) -> Result<Target, String> {
        let to = to.trim();
        if to.is_empty() {
            return Err("A pin needs the name of a net or of another pin.".into());
        }
        if let Some(hits) = self.spots(to, a) {
            hits?;
            return self.join(&self.spot(to, a)?, sheet, inst, a);
        }
        self.named(to, sheet, inst, a)
    }

    fn join(&self, spot: &Spot, sheet: usize, inst: &str, a: &Analysis) -> Result<Target, String> {
        if spot.sheet == sheet {
            return Ok(Target::Pin(spot.clone()));
        }
        match spot.net.map(|n| &a.netlist.nets[n]).filter(|n| n.global) {
            Some(net) => self.named(&net.name, sheet, inst, a),
            None => Err(format!("{} is on another sheet. Connect both pins to a net all sheets know, such as a supply, or draw the connection through a port.", spot.name)),
        }
    }

    fn named(&self, name: &str, sheet: usize, inst: &str, a: &Analysis) -> Result<Target, String> {
        if bus::members(name).is_some() {
            return Err(format!("'{name}' is a bus. Name one of its members."));
        }
        let s = &self.p.sheets[sheet];
        let all_parts = || self.p.sheets.iter().flat_map(|s| &s.parts);
        let power_part = |p: &&Part| self.p.symbols.get(&p.symbol).is_some_and(|y| y.power && if p.value.trim().is_empty() { y.name == name } else { p.value.trim() == name });
        if let Some(sym) = all_parts().find(power_part).and_then(|p| self.p.symbols.get(&p.symbol)) {
            return Ok(Target::Power(Box::new(sym.clone()), name.into()));
        }
        if self.p.sheets.iter().flat_map(|s| &s.labels).any(|l| l.kind == LabelKind::Global && l.text.trim() == name) {
            return Ok(Target::Label(LabelKind::Global, name.into()));
        }
        // Below the top sheet a net is called after its block: `/LED A/IN`.
        let here = instances(&self.p, &mut Vec::new()).into_iter().find(|i| i.key == inst).map(|i| format!("{}/", i.name.trim_end_matches('/'))).unwrap_or_default();
        let short = if here.len() > 1 { name.strip_prefix(here.as_str()).unwrap_or(name) } else { name };
        let on_sheet = |l: &Label| l.text.trim() == short || bus::members(l.text.trim()).is_some_and(|m| m.iter().any(|x| x == short));
        if s.labels.iter().any(|l| l.kind != LabelKind::Global && on_sheet(l)) {
            return Ok(Target::Label(LabelKind::Local, short.into()));
        }
        if let Some(net) = a.netlist.nets.iter().find(|n| n.name == name) {
            if net.global {
                return Ok(Target::Label(LabelKind::Global, name.into()));
            }
            // It has no name on this sheet: join one of its pins that is here.
            for node in net.nodes.iter().filter(|n| n.path == inst) {
                if let Ok(spot) = self.spot(&format!("{}.{}", node.reference, node.pin), a) {
                    return Ok(Target::Pin(spot));
                }
            }
            return Err(format!("The net '{name}' is not on sheet {}. Only supplies and global names go from sheet to sheet; others need a port.", s.name));
        }
        if let Some(sym) = (self.library)(&format!("builtin:{name}")).filter(|y| y.power) {
            return Ok(Target::Power(Box::new(sym), name.into()));
        }
        if name.starts_with('/') || name.starts_with("Net-(") {
            return Err(format!("There is no net '{name}'."));
        }
        Ok(Target::Label(LabelKind::Local, name.into()))
    }

    // ---- drawing -----------------------------------------------------------------------------

    fn obstacles(&self, sheet: usize) -> Vec<Area> {
        let s = &self.p.sheets[sheet];
        let mut out = Vec::new();
        for part in &s.parts {
            if let Some(sym) = self.p.symbols.get(&part.symbol) {
                out.extend(part_areas(sym, part));
            }
        }
        out.extend(s.wires.iter().map(wire_area));
        out.extend(s.labels.iter().map(label_area));
        out.extend(s.blocks.iter().map(|b| Area { x1: b.x, y1: b.y - 8.0, x2: b.x + b.w, y2: b.y + b.h + 8.0 }));
        out.extend(s.texts.iter().map(|t| {
            let lines = t.text.lines().count().max(1) as f64;
            let widest = t.text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
            Area { x1: t.x, y1: t.y - t.size, x2: t.x + widest * t.size * 0.6, y2: t.y + lines * t.size * 1.3 }
        }));
        // A line or a frame may well have a circuit in it; what is to be read or looked at may not.
        out.extend(s.drawings.iter().filter(|d| matches!(d.shape, SheetShape::Box { .. } | SheetShape::Table(_) | SheetShape::Picture { .. })).map(|d| {
            let [x1, y1, x2, y2] = d.bounds();
            Area { x1, y1, x2, y2 }
        }));
        out
    }

    /// Items of a draft get their ids when they are put on the sheet.
    fn wire(&self, d: &mut Draft, a: Pt, b: Pt) {
        if !near(a, b) {
            d.wires.push(Wire { id: Id::new(), x1: a.0, y1: a.1, x2: b.0, y2: b.1, bus: false });
        }
    }

    /// The ways to draw a named net at a pin, nicest first.
    fn attachments(&self, at: Pt, out: Pt, to: &Target) -> Vec<Draft> {
        let mut ways = Vec::new();
        let kind_and_text = match to {
            Target::Pin(_) => return ways,
            Target::Label(kind, text) => (*kind, text.clone()),
            Target::Power(sym, name) => {
                // Which way the symbol leads from its pin; a supply points up, a ground down.
                let pts = body_points(sym, &Part { unit: 1, ..Default::default() });
                let up = !pts.is_empty() && Area::of(&pts).y2 < 1.0;
                let natural = if up { (0.0, -1.0) } else { (0.0, 1.0) };
                let straight = near(out, natural);
                let lengths: &[f64] = if straight { &[0.0, STEP] } else if out.0 != 0.0 { &[STEP, 2.0 * STEP] } else { &[] };
                for len in lengths {
                    let mut d = Draft::default();
                    let end = along(at, out, *len);
                    self.wire(&mut d, at, end);
                    let part = Part { symbol: sym.id.clone(), x: end.0, y: end.1, unit: 1, reference: "#PWR".into(), value: name.clone(), ..Default::default() };
                    d.areas.extend(part_areas(sym, &part));
                    d.symbols.push((**sym).clone());
                    d.parts.push(part);
                    ways.push(d);
                }
                (LabelKind::Global, name.clone())
            }
        };
        for len in [STEP, 2.0 * STEP, 0.0] {
            let mut d = Draft::default();
            let end = along(at, out, len);
            self.wire(&mut d, at, end);
            let l = Label { id: Id::new(), x: end.0, y: end.1, rot: label_rot(out), text: kind_and_text.1.clone(), kind: kind_and_text.0, dir: PortDir::Passive };
            d.areas.push(label_area(&l));
            d.labels.push(l);
            ways.push(d);
        }
        ways
    }

    /// Put a draft on the sheet and make sure that it joins what it should and nothing else.
    /// `allowed` are nets that are meant to become one.
    fn commit(&mut self, sheet: usize, d: &Draft, before: &Analysis, allowed: &[usize], check: &dyn Fn(&Analysis) -> bool) -> bool {
        let (saved, last_id) = (self.p.clone(), self.last_id);
        let mut d = d.clone();
        d.parts.iter_mut().filter(|x| x.id.is_empty()).for_each(|x| x.id = self.id("p"));
        d.wires.iter_mut().for_each(|x| x.id = self.id("w"));
        d.labels.iter_mut().for_each(|x| x.id = self.id("l"));
        for sym in &d.symbols {
            self.p.symbols.entry(sym.id.clone()).or_insert_with(|| sym.clone());
        }
        let s = &mut self.p.sheets[sheet];
        s.parts.extend(d.parts);
        s.wires.extend(d.wires);
        s.labels.extend(d.labels);
        let after = analyze(&self.p);
        if joins_nothing_else(before, &after, allowed) && check(&after) {
            return true;
        }
        self.p = saved;
        self.last_id = last_id;
        false
    }

    // ---- the edits ---------------------------------------------------------------------------

    fn add_part(&mut self, edit: &Edit) -> Result<String, String> {
        let Edit::AddPart { symbol, value, pins, sheet, near: close_to, footprint, reference, unit, props } = edit else { unreachable!() };
        let sym = self.p.symbols.get(symbol).cloned().or_else(|| (self.library)(symbol)).or_else(|| (self.library)(&format!("builtin:{symbol}")));
        let sym = sym.ok_or_else(|| format!("There is no symbol '{symbol}'. Search the library for its id."))?;
        if sym.power {
            return Err(format!("{} is a supply symbol. Connect a pin to the net '{}' instead; the symbol is drawn for you.", sym.id, sym.name));
        }
        let unit = unit.unwrap_or(1);
        if unit == 0 || unit > sym.units.max(1) {
            return Err(format!("{} has units 1 to {}.", sym.name, sym.units.max(1)));
        }
        let before = analyze(&self.p);

        // Which sheet: as asked, else where what it is connected to is.
        let anchor = match close_to {
            Some(r) => Some(self.parts_named(r).into_iter().next().ok_or_else(|| format!("There is no part {r}."))?),
            None => None,
        };
        let (sheet, inst) = {
            let first = pins.values().find_map(|t| self.spots(t, &before)?.ok()?.into_iter().next());
            let wanted = sheet.as_deref().map(|s| self.find_sheet(s)).transpose()?;
            let root = self.p.sheets.iter().position(|s| s.id == self.p.root).ok_or("The project has no top sheet.")?;
            let si = wanted.or(anchor.as_ref().map(|a| a.0)).or(first.as_ref().map(|s| s.sheet)).unwrap_or(root);
            let keys: Vec<String> = instances(&self.p, &mut Vec::new()).into_iter().filter(|i| i.sheet == si).map(|i| i.key).collect();
            let named = anchor.as_ref().filter(|a| a.0 == si).map(|a| a.2.clone()).or(first.filter(|s| s.sheet == si).map(|s| s.inst));
            let key = named.or(keys.into_iter().next()).ok_or_else(|| format!("Sheet {} is not used in the design.", self.p.sheets[si].name))?;
            (si, key)
        };

        let mut part = Part {
            id: self.id("p"),
            symbol: sym.id.clone(),
            unit,
            reference: reference.clone().unwrap_or_else(|| format!("{}999", sym.prefix)),
            value: value.clone().unwrap_or_else(|| sym.props.get("value").cloned().unwrap_or_else(|| sym.name.clone())),
            ..Default::default()
        };
        for k in ["footprint", "lcsc", "mouser", "digikey", "mpn", "manufacturer", "datasheet", "height"] {
            if let Some(v) = sym.props.get(k).filter(|v| !v.is_empty()) {
                part.props.insert(k.into(), v.clone());
            }
        }
        part.props.extend(props.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.clone(), v.clone())));
        if let Some(f) = footprint.as_ref().filter(|f| !f.is_empty()) {
            part.props.insert("footprint".into(), f.clone());
        }

        // What every pin goes to.
        let mut wanted: Vec<(Pin, Target, String)> = Vec::new();
        for (pin, to) in pins {
            let hits: Vec<Pin> = sym.pins.iter().filter(|p| in_unit(p.unit, &part) && p.number.eq_ignore_ascii_case(pin)).cloned().collect();
            let hits = if hits.is_empty() { sym.pins.iter().filter(|p| in_unit(p.unit, &part) && pin_is(&p.number, &p.name, pin)).cloned().collect() } else { hits };
            if hits.is_empty() {
                let names: Vec<String> = sym.pins.iter().filter(|p| in_unit(p.unit, &part)).map(pin_label).collect();
                return Err(format!("{} has no pin '{pin}'. {}", sym.name, list("Its pins", &names)));
            }
            let target = self.target(to, sheet, &inst, &before)?;
            for p in hits {
                if let Some((_, _, other)) = wanted.iter().find(|w| w.0.number == p.number) {
                    if other != to.trim() {
                        return Err(format!("Pin {} is to go to both '{other}' and '{to}'.", p.number));
                    }
                    continue;
                }
                wanted.push((p, target.clone(), to.trim().to_string()));
            }
        }

        let placed = self.place(sheet, &part, &sym, &wanted, anchor.map(|a| (a.0, a.1)), &before).ok_or_else(|| {
            format!("There is no place on sheet {} where {} can be connected like that.", self.p.sheets[sheet].name, sym.name)
        })?;
        self.last.insert(sheet, (placed.x, placed.y));
        let name = self.number(sheet, &placed.id, &sym, reference.as_deref(), unit)?;
        for (pin, target, _) in &wanted {
            if let Target::Label(LabelKind::Local, text) = target {
                let (at, out) = (placed.transform(pin.x, pin.y), outward(&placed, pin));
                let label = self.p.sheets[sheet].labels.iter().find(|l| l.text == *text && near((l.x, l.y), along(at, out, STEP))).map(|l| l.id.clone());
                if let (false, Some(label)) = (before.netlist.nets.iter().any(|n| n.name.ends_with(text.as_str())), label) {
                    self.fresh.entry((sheet, text.clone())).or_insert(Fresh { pin: at, out, label });
                }
            }
        }
        let to: Vec<String> = wanted.iter().map(|(p, _, to)| format!("{} to {to}", pin_label(p))).collect();
        let to = if to.is_empty() { String::new() } else { format!(", pin {}", to.join(", pin ")) };
        Ok(format!("Added {name} ({}, {}) on sheet {}{to}.{}", placed.value, sym.id, self.p.sheets[sheet].name, self.hint(&wanted, &before)))
    }

    /// Point out that a net came into being, in case an existing one was meant.
    fn hint(&self, wanted: &[(Pin, Target, String)], before: &Analysis) -> String {
        let bare = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let mut out = String::new();
        for (_, target, _) in wanted {
            let Target::Label(LabelKind::Local, text) = target else { continue };
            if let Some(n) = before.netlist.nets.iter().find(|n| n.named && n.name != *text && bare(&n.name) == bare(text)) {
                out = format!(" Note: '{text}' is a net of its own, not '{}'.", n.name);
            }
        }
        out
    }

    /// Find a free place for a part and draw it with what it is connected to.
    fn place(&mut self, sheet: usize, part: &Part, sym: &Symbol, wanted: &[(Pin, Target, String)], anchor: Option<(usize, usize)>, before: &Analysis) -> Option<Part> {
        let obstacles = self.obstacles(sheet);
        // A pin to be in line with: another part's, or one that brought a net into these edits.
        let lead = wanted.iter().enumerate().find_map(|(i, (_, t, _))| match t {
            Target::Pin(s) if !s.connected => Some((i, s.at, s.out, None)),
            Target::Label(LabelKind::Local, name) => self.fresh.get(&(sheet, name.clone())).map(|f| (i, f.pin, f.out, Some((name.clone(), f.label.clone())))),
            _ => None,
        });
        let score = |p: &Part| -> i32 {
            let of = |(pin, t, _): &(Pin, Target, String)| {
                let out = outward(p, pin);
                match t {
                    Target::Power(y, _) => {
                        let up = Area::of(&body_points(y, &Part { unit: 1, ..Default::default() })).y2 < 1.0;
                        let natural = if up { -1.0 } else { 1.0 };
                        if out.1 == natural { 3 } else if out.1 == 0.0 { 0 } else { -4 }
                    }
                    Target::Label(..) => i32::from(out.0 != 0.0),
                    Target::Pin(_) => 0,
                }
            };
            wanted.iter().map(of).sum()
        };
        let mut turned: Vec<Part> = [0, 90, 180, 270].map(|rot| Part { rot, ..part.clone() }).to_vec();
        turned.sort_by_key(|p| -score(p));

        // In line with the pin it is connected to.
        if let Some((i, at, out, fresh)) = &lead {
            for dist in [2.0, 3.0, 4.0, 6.0, 8.0].map(|n| n * STEP) {
                for base in &turned {
                    let pin = &wanted[*i].0;
                    let o = outward(base, pin);
                    if !near(o, (-out.0, -out.1)) {
                        continue;
                    }
                    let (goal, now) = (along(*at, *out, dist), base.transform(pin.x, pin.y));
                    let p = Part { x: goal.0 - now.0, y: goal.1 - now.1, ..base.clone() };
                    let mut own = Draft::default();
                    let from = if fresh.is_some() { along(*at, *out, STEP) } else { *at };
                    self.wire(&mut own, from, goal);
                    // The label of the net it continues is under the new wire, not in its way.
                    let label = fresh.as_ref().and_then(|f| self.p.sheets[sheet].labels.iter().find(|l| l.id == f.1).map(label_area));
                    let free: Vec<Area> = obstacles.iter().filter(|a| label.is_none_or(|l| !(near((a.x1, a.y1), (l.x1, l.y1)) && near((a.x2, a.y2), (l.x2, l.y2))))).copied().collect();
                    let path = Area::of(&[along(*at, *out, STEP + 2.0), goal]).grow(1.0);
                    if free.iter().any(|a| a.meets(&path)) {
                        continue;
                    }
                    if self.try_at(sheet, &p, sym, wanted, Some(*i), own, &free, before) {
                        if let Some((name, id)) = fresh {
                            if let Some(l) = self.p.sheets[sheet].labels.iter_mut().find(|l| l.id == *id) {
                                l.rot = 0;
                            }
                            self.fresh.remove(&(sheet, name.clone()));
                        }
                        return Some(p);
                    }
                }
            }
        }

        // Anywhere free, as close as possible to where it belongs.
        let s = &self.p.sheets[sheet];
        let center = anchor.filter(|a| a.0 == sheet).map(|a| (s.parts[a.1].x, s.parts[a.1].y));
        let below = || {
            let all = Area::of(&obstacles.iter().flat_map(|a| [(a.x1, a.y1), (a.x2, a.y2)]).collect::<Vec<_>>());
            if obstacles.is_empty() { (0.0, 0.0) } else { ((all.x1 + all.x2) / 2.0, all.y2 + 4.0 * STEP) }
        };
        let center = center.or(lead.as_ref().map(|l| along(l.1, l.2, 6.0 * STEP))).or(self.last.get(&sheet).copied()).unwrap_or_else(below);
        let grid = |v: f64| (v / STEP).round() * STEP;
        let mut places: Vec<(f64, Pt)> = Vec::new();
        for dx in -40i32..=40 {
            for dy in -40i32..=40 {
                let (x, y) = (dx as f64 * STEP, dy as f64 * STEP);
                places.push((x.hypot(y * 1.2), (grid(center.0) + x, grid(center.1) + y)));
            }
        }
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, at) in places {
            let p = Part { x: at.0, y: at.1, ..turned[0].clone() };
            let taken = part_areas(sym, &p).iter().any(|a| obstacles.iter().any(|o| o.meets(&a.grow(4.0))));
            if !taken && self.try_at(sheet, &p, sym, wanted, None, Draft::default(), &obstacles, before) {
                return Some(p);
            }
        }
        None
    }

    /// Draw a part at a place with everything its pins need; false, and nothing drawn, when it does
    /// not fit. The pin `done` is connected by `own` already.
    #[allow(clippy::too_many_arguments)]
    fn try_at(&mut self, sheet: usize, p: &Part, sym: &Symbol, wanted: &[(Pin, Target, String)], done: Option<usize>, own: Draft, obstacles: &[Area], before: &Analysis) -> bool {
        let mut d = own;
        let own_areas = part_areas(sym, p);
        if own_areas.iter().any(|a| obstacles.iter().any(|o| o.meets(a))) {
            return false;
        }
        // Other pins of the part must stay free of what is drawn at one of them.
        let pins: Vec<(String, Pt)> = sym.pins.iter().filter(|x| in_unit(x.unit, p)).map(|x| (x.number.clone(), p.transform(x.x, x.y))).collect();
        let mut joined: Vec<(String, Spot)> = Vec::new();
        for (i, (pin, target, _)) in wanted.iter().enumerate() {
            if done == Some(i) {
                continue;
            }
            let (at, out) = (p.transform(pin.x, pin.y), outward(p, pin));
            let mut ways = match target {
                // Too far for a line: give both ends the same name.
                Target::Pin(spot) => {
                    joined.push((pin.number.clone(), spot.clone()));
                    let name = self.shared_name(spot, sheet, before);
                    let mut both = self.attachments(at, out, &name.0);
                    if name.1 {
                        let there = self.attachments(spot.at, spot.out, &name.0);
                        let fits = |w: &Draft| !w.areas.iter().any(|a| obstacles.iter().any(|o| o.meets(&a.grow(-1.0))));
                        let Some(end) = there.iter().find(|w| fits(w)).or(there.last()) else { return false };
                        for w in &mut both {
                            w.wires.extend(end.wires.iter().cloned());
                            w.labels.extend(end.labels.iter().cloned());
                        }
                    }
                    both
                }
                other => self.attachments(at, out, other),
            };
            let fits = |w: &Draft| {
                let blocked = |a: &Area| obstacles.iter().chain(&d.areas).any(|o| o.meets(a)) || pins.iter().any(|q| q.0 != pin.number && Area::of(&[q.1]).grow(1.5).meets(a));
                let lines = w.wires.iter().map(|x| Area::of(&[(x.x1, x.y1), (x.x2, x.y2)]).grow(0.5));
                !w.areas.iter().any(blocked) && !lines.filter(|l| l.meets(&Area::of(&[at]).grow(30.0))).any(|l| d.areas.iter().any(|o| o.meets(&l)))
            };
            let Some(at) = ways.iter().position(fits) else { return false };
            let w = ways.swap_remove(at);
            d.parts.extend(w.parts);
            d.wires.extend(w.wires);
            d.labels.extend(w.labels);
            d.symbols.extend(w.symbols);
            d.areas.extend(w.areas);
        }
        d.symbols.push(sym.clone());
        d.parts.push(p.clone());
        // Pins with different goals must not end up on one net, unless those goals are one.
        let id = p.id.clone();
        let goals: Vec<(String, String)> = wanted.iter().map(|(p, _, to)| (p.number.clone(), to.clone())).collect();
        let open: HashSet<String> = pins.iter().map(|q| q.0.clone()).filter(|n| !goals.iter().any(|g| g.0 == *n)).collect();
        self.commit(sheet, &d, before, &[], &|a: &Analysis| {
            let facts = || a.pins.iter().filter(|f| f.part == id);
            let of = |number: &str| facts().find(|f| f.number == number).map(|f| f.net);
            let reached = |n: &str, s: &Spot| of(n) == net_at(a, s);
            goals.iter().all(|g| of(&g.0).is_some() && goals.iter().all(|h| (g.1 == h.1) == (of(&g.0) == of(&h.0)) || same_net(before, &g.1, &h.1)))
                && facts().filter(|f| open.contains(&f.number)).all(|f| !f.connected)
                && joined.iter().all(|(n, s)| reached(n, s))
        })
    }

    /// A name under which a pin can be reached on its sheet, and whether the pin has yet to get it.
    fn shared_name(&self, spot: &Spot, sheet: usize, a: &Analysis) -> (Target, bool) {
        let net = spot.net.map(|n| &a.netlist.nets[n]);
        if let Some(t) = net.filter(|n| n.named).and_then(|n| self.named(&n.name, sheet, &spot.inst, a).ok()).filter(|t| !matches!(t, Target::Pin(_))) {
            return (t, false);
        }
        let clean: String = spot.name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let used = |n: &str| self.p.sheets.iter().flat_map(|s| &s.labels).any(|l| l.text == n);
        let name = std::iter::once(clean.clone()).chain((2..).map(|i| format!("{clean}_{i}"))).find(|n| !used(n)).unwrap_or(clean);
        (Target::Label(LabelKind::Local, name), true)
    }

    /// Give a new part its number: the one asked for, or the next free one in every use of the sheet.
    fn number(&mut self, sheet: usize, id: &str, sym: &Symbol, wanted: Option<&str>, unit: u32) -> Result<String, String> {
        let prefix = if sym.prefix.is_empty() { "U" } else { &sym.prefix }.to_string();
        let keys: Vec<String> = instances(&self.p, &mut Vec::new()).into_iter().filter(|i| i.sheet == sheet).map(|i| i.key).collect();
        let mut used: HashSet<String> = self.p.sheets.iter().flat_map(|s| &s.parts).filter(|p| p.id != id).map(|p| p.reference.clone()).collect();
        used.extend(self.p.instance_refs.values().flat_map(|m| m.values().cloned()));
        if let Some(r) = wanted {
            if used.contains(r) {
                let others: Vec<(String, u32)> = self.p.sheets.iter().flat_map(|s| &s.parts).filter(|p| p.reference == r && p.id != id).map(|p| (p.symbol.clone(), p.unit)).collect();
                let free = sym.units > 1 && !others.is_empty() && others.iter().all(|o| o.0 == sym.id && o.1 != unit);
                if !free {
                    return Err(format!("{r} is taken. Leave the number out to get the next free one."));
                }
            } else if split_ref(r).1.is_none() {
                return Err(format!("'{r}' is not a reference such as {prefix}12."));
            }
        }
        let mut names = Vec::new();
        for (i, key) in keys.iter().enumerate() {
            let mut name = wanted.filter(|_| i == 0).map(String::from);
            for n in 1.. {
                let next = format!("{prefix}{n}");
                if name.is_some() || !used.contains(&next) {
                    name = name.or(Some(next));
                    break;
                }
            }
            let name = name.unwrap_or_default();
            used.insert(name.clone());
            if keys.len() > 1 {
                self.p.instance_refs.entry(key.clone()).or_default().insert(id.to_string(), name.clone());
            }
            names.push(name);
        }
        if let Some(part) = self.p.sheets[sheet].parts.iter_mut().find(|p| p.id == id) {
            part.reference = if keys.len() > 1 { format!("{prefix}?") } else { names[0].clone() };
        }
        Ok(names.join(" and "))
    }

    fn connect(&mut self, pin: &str, to: &str) -> Result<String, String> {
        let before = analyze(&self.p);
        let from = self.spot(pin, &before)?;
        let target = self.target(to, from.sheet, &from.inst, &before)?;
        let goal = match &target {
            Target::Pin(s) => s.net,
            Target::Power(_, name) => before.netlist.nets.iter().position(|n| n.name == *name),
            Target::Label(_, name) => before.netlist.nets.iter().position(|n| n.name == to.trim() || n.name == *name),
        };
        if from.net.is_some() && from.net == goal {
            return Ok(format!("{} is on {to} already.", from.name));
        }
        // A pin that gets a connection is not left open any more.
        let flags = self.p.sheets[from.sheet].flags.clone();
        self.p.sheets[from.sheet].flags.retain(|f| !near((f.x, f.y), from.at));
        let allowed: Vec<usize> = from.net.into_iter().chain(goal).collect();
        let obstacles = self.obstacles(from.sheet);
        let mut ways: Vec<Draft> = Vec::new();
        if let Target::Pin(s) = &target {
            self.p.sheets[from.sheet].flags.retain(|f| !near((f.x, f.y), s.at));
            ways.extend(self.routes(&from, s, &obstacles));
            // Either end may have a name already; else both get one.
            let there = self.shared_name(s, from.sheet, &before);
            let here = self.shared_name(&from, from.sheet, &before);
            let (name, ends) = if !there.1 { (there.0, vec![&from]) } else if !here.1 { (here.0, vec![s]) } else { (there.0, vec![&from, s]) };
            let mut both = vec![Draft::default()];
            for end in ends {
                let options = self.free_first(end, &name, &obstacles);
                both = both.iter().flat_map(|b| options.iter().map(move |o| merged(b, o))).collect();
            }
            ways.extend(both);
        } else {
            ways.extend(self.free_first(&from, &target, &obstacles));
        }
        for d in &ways {
            let done = |a: &Analysis| match &target {
                Target::Pin(s) => net_at(a, &from) == net_at(a, s),
                Target::Power(_, name) | Target::Label(LabelKind::Global, name) => net_at(a, &from).is_some_and(|n| a.netlist.nets[n].name == *name),
                Target::Label(..) => true,
            };
            if self.commit(from.sheet, d, &before, &allowed, &done) {
                return Ok(format!("Connected {} to {to}.{}", from.name, self.hint(&[(Pin::default(), target.clone(), String::new())], &before)));
            }
        }
        self.p.sheets[from.sheet].flags = flags;
        Err(format!("{} cannot be connected to {to} without touching something else on the sheet.", from.name))
    }

    /// The ways to draw a named net at a pin, those that lie free first.
    fn free_first(&self, spot: &Spot, to: &Target, obstacles: &[Area]) -> Vec<Draft> {
        let ways = self.attachments(spot.at, spot.out, to);
        let own = Area::of(&[spot.at]).grow(0.5);
        let (mut good, rest): (Vec<Draft>, Vec<Draft>) = ways.into_iter().partition(|w| !w.areas.iter().any(|a| obstacles.iter().any(|o| o.meets(&a.grow(-1.0)) && !o.meets(&own))));
        good.extend(rest);
        good
    }

    /// Lines from pin to pin with at most two corners that lie free.
    fn routes(&self, a: &Spot, b: &Spot, obstacles: &[Area]) -> Vec<Draft> {
        let (p, q) = (a.at, b.at);
        let (p1, q1) = (along(p, a.out, STEP), along(q, b.out, STEP));
        let mid = (((p1.0 + q1.0) / 2.0 / STEP).round() * STEP, ((p1.1 + q1.1) / 2.0 / STEP).round() * STEP);
        let paths = [
            vec![p, q],
            vec![p, (q.0, p.1), q],
            vec![p, (p.0, q.1), q],
            vec![p, p1, (q1.0, p1.1), q1, q],
            vec![p, p1, (p1.0, q1.1), q1, q],
            vec![p, p1, (mid.0, p1.1), (mid.0, q1.1), q1, q],
            vec![p, p1, (p1.0, mid.1), (q1.0, mid.1), q1, q],
        ];
        let mut out = Vec::new();
        for mut path in paths {
            path.dedup_by(|x, y| near(*x, *y));
            let straight = path.windows(2).all(|s| (s[0].0 - s[1].0).abs() < 0.02 || (s[0].1 - s[1].1).abs() < 0.02);
            // Away from the body at both ends, and not back over itself.
            let dir = |x: Pt, y: Pt| ((y.0 - x.0).signum() * f64::from((y.0 - x.0).abs() > 0.02), (y.1 - x.1).signum() * f64::from((y.1 - x.1).abs() > 0.02));
            let back = path.windows(3).any(|s| { let (d, e) = (dir(s[0], s[1]), dir(s[1], s[2])); near((d.0 + e.0, d.1 + e.1), (0.0, 0.0)) });
            if path.len() < 2 || !straight || back || near(dir(p, path[1]), (-a.out.0, -a.out.1)) || near(dir(q, path[path.len() - 2]), (-b.out.0, -b.out.1)) {
                continue;
            }
            // The first and last bit may touch the pins they belong to.
            let ends = [Area::of(&[p]).grow(1.5), Area::of(&[q]).grow(1.5)];
            let clear = path.windows(2).all(|s| {
                let seg = Area::of(s).grow(0.5);
                !obstacles.iter().any(|o| o.meets(&seg) && !ends.iter().any(|e| o.meets(e) && only_at(&seg, o, e)))
            });
            if clear {
                let mut d = Draft::default();
                for s in path.windows(2) {
                    self.wire(&mut d, s[0], s[1]);
                }
                out.push(d);
            }
        }
        out
    }

    fn no_connect(&mut self, pin: &str) -> Result<String, String> {
        let a = analyze(&self.p);
        let hits = self.spots(pin, &a).unwrap_or_else(|| Err(format!("There is no pin '{pin}'. Write a pin as U1.3 or U1.RESET.")))?;
        for s in hits.iter() {
            if s.connected {
                return Err(format!("{} is connected; it cannot be marked as left open.", s.name));
            }
            if !self.p.sheets[s.sheet].flags.iter().any(|f| near((f.x, f.y), s.at)) {
                let id = self.id("f");
                self.p.sheets[s.sheet].flags.push(NoConnect { id, x: s.at.0, y: s.at.1 });
            }
        }
        Ok(format!("Marked {} as left open.", hits.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")))
    }

    fn set(&mut self, reference: &str, value: Option<&str>, footprint: Option<&str>, dnp: Option<bool>, props: &BTreeMap<String, String>) -> Result<String, String> {
        let hits = self.parts_named(reference);
        if hits.is_empty() {
            return Err(format!("There is no part {reference}."));
        }
        let mut did = Vec::new();
        did.extend(value.map(|v| format!("value {v}")));
        did.extend(footprint.map(|v| format!("footprint {}", if v.is_empty() { "none" } else { v })));
        did.extend(dnp.map(|v| if v { "not fitted".to_string() } else { "fitted".to_string() }));
        did.extend(props.iter().map(|(k, v)| format!("{k} {}", if v.is_empty() { "removed" } else { v })));
        if did.is_empty() {
            return Err("There is nothing to set.".into());
        }
        for (si, pi, _) in &hits {
            let part = &mut self.p.sheets[*si].parts[*pi];
            if let Some(v) = value {
                part.value = v.into();
            }
            if let Some(v) = dnp {
                part.dnp = v;
            }
            for (k, v) in props.iter().map(|(k, v)| (k.as_str(), v.as_str())).chain(footprint.map(|f| ("footprint", f))) {
                match v {
                    "" => drop(part.props.remove(k)),
                    _ => drop(part.props.insert(k.into(), v.into())),
                }
            }
        }
        let (si, pi, _) = &hits[0];
        let part = &self.p.sheets[*si].parts[*pi];
        let twins: Vec<String> = instances(&self.p, &mut Vec::new()).iter().filter(|i| i.sheet == *si).map(|i| self.reference(&i.key, part).to_string()).filter(|r| !r.eq_ignore_ascii_case(reference)).collect();
        let too = if twins.is_empty() { String::new() } else { format!(" The same goes for {}: the sheet is used more than once.", twins.join(", ")) };
        Ok(format!("Set {reference}: {}.{too}", did.join(", ")))
    }

    fn remove(&mut self, items: &[String]) -> Result<String, String> {
        if items.is_empty() {
            return Err("There is nothing to remove.".into());
        }
        let mut names = Vec::new();
        for item in items {
            let parts = self.parts_named(item);
            let mut loose: Vec<(usize, Pt)> = Vec::new();
            if !parts.is_empty() {
                let ids: HashSet<(usize, Id)> = parts.iter().map(|(si, pi, _)| (*si, self.p.sheets[*si].parts[*pi].id.clone())).collect();
                for (si, id) in &ids {
                    let part = self.p.sheets[*si].parts.iter().find(|p| p.id == *id).cloned().unwrap_or_default();
                    if let Some(sym) = self.p.symbols.get(&part.symbol) {
                        loose.extend(sym.pins.iter().filter(|p| in_unit(p.unit, &part)).map(|p| (*si, part.transform(p.x, p.y))));
                    }
                    self.p.sheets[*si].parts.retain(|p| p.id != *id);
                    for map in self.p.instance_refs.values_mut() {
                        map.remove(id);
                    }
                }
                self.p.instance_refs.retain(|_, m| !m.is_empty());
                names.push(item.clone());
            } else {
                let mut hit = false;
                for s in &mut self.p.sheets {
                    let count = |s: &Sheet| s.parts.len() + s.wires.len() + s.labels.len() + s.flags.len() + s.texts.len() + s.drawings.len();
                    let n = count(s);
                    if s.blocks.iter().any(|b| b.id == *item) {
                        return Err("Blocks are removed by hand: a whole sheet hangs on them.".into());
                    }
                    s.parts.retain(|x| x.id != *item);
                    s.wires.retain(|x| x.id != *item);
                    s.labels.retain(|x| x.id != *item);
                    s.flags.retain(|x| x.id != *item);
                    s.texts.retain(|x| x.id != *item);
                    s.drawings.retain(|x| x.id != *item);
                    hit |= count(s) != n;
                }
                if !hit {
                    return Err(format!("There is no part or item '{item}'."));
                }
                names.push(item.clone());
            }
            for (si, at) in loose {
                self.prune(si, at);
            }
        }
        Ok(format!("Removed {}.", names.join(", ")))
    }

    /// Take away what is left hanging at a point after the pin there has gone.
    fn prune(&mut self, sheet: usize, at: Pt) {
        let s = &self.p.sheets[sheet];
        let here = |p: Pt| near(p, at);
        let mut wires: Vec<&Wire> = s.wires.iter().filter(|w| here((w.x1, w.y1)) || here((w.x2, w.y2))).collect();
        let through = s.wires.iter().any(|w| !here((w.x1, w.y1)) && !here((w.x2, w.y2)) && Area::of(&[(w.x1, w.y1), (w.x2, w.y2)]).grow(0.02).meets(&Area::of(&[at]).grow(0.01)));
        let labels: Vec<Id> = s.labels.iter().filter(|l| here((l.x, l.y)) && l.kind != LabelKind::Port).map(|l| l.id.clone()).collect();
        let ports = s.labels.iter().any(|l| here((l.x, l.y)) && l.kind == LabelKind::Port) || s.blocks.iter().any(|b| b.pins.iter().any(|p| here(b.pin_point(p))));
        let mut power = Vec::new();
        let mut pins = false;
        for p in &s.parts {
            let Some(sym) = self.p.symbols.get(&p.symbol) else { continue };
            if sym.pins.iter().filter(|x| in_unit(x.unit, p)).any(|x| here(p.transform(x.x, x.y))) {
                if sym.power { power.push(p.id.clone()) } else { pins = true }
            }
        }
        if pins || ports || through || wires.len() > 1 || (wires.len() == 1 && (!labels.is_empty() || !power.is_empty())) {
            return;
        }
        let next = wires.pop().map(|w| (w.id.clone(), if here((w.x1, w.y1)) { (w.x2, w.y2) } else { (w.x1, w.y1) }));
        let s = &mut self.p.sheets[sheet];
        s.flags.retain(|f| !here((f.x, f.y)));
        s.labels.retain(|l| !labels.contains(&l.id));
        s.parts.retain(|p| !power.contains(&p.id));
        if let Some((id, other)) = next {
            s.wires.retain(|w| w.id != id);
            self.prune(sheet, other);
        }
    }

    fn move_on_board(&mut self, reference: &str, at: Pt, rot: Option<f64>, side: Option<BoardSide>) -> Result<String, String> {
        let board = self.p.board.as_mut().ok_or("There is no board yet.")?;
        let c = board.components.iter_mut().find(|c| c.reference.eq_ignore_ascii_case(reference)).ok_or_else(|| format!("{reference} is not on the board."))?;
        if c.locked {
            return Err(format!("{reference} is locked on the board. The user has to unlock it first."));
        }
        if !at.0.is_finite() || !at.1.is_finite() {
            return Err("The position is not a number.".into());
        }
        (c.x, c.y) = at;
        c.rot = rot.unwrap_or(c.rot).rem_euclid(360.0);
        c.side = side.unwrap_or(c.side);
        Ok(format!("Moved {reference} to {:.2}, {:.2} mm on the {} side, turned {}°.", c.x, c.y, if c.side == BoardSide::Bottom { "bottom" } else { "top" }, c.rot))
    }
}

/// Do two areas only meet around an end?
fn only_at(seg: &Area, o: &Area, end: &Area) -> bool {
    seg.x1.max(o.x1) >= end.x1 - 0.1 && seg.x2.min(o.x2) <= end.x2 + 0.1 && seg.y1.max(o.y1) >= end.y1 - 0.1 && seg.y2.min(o.y2) <= end.y2 + 0.1
}

fn merged(a: &Draft, b: &Draft) -> Draft {
    let mut d = a.clone();
    d.parts.extend(b.parts.iter().cloned());
    d.wires.extend(b.wires.iter().cloned());
    d.labels.extend(b.labels.iter().cloned());
    d.symbols.extend(b.symbols.iter().cloned());
    d.areas.extend(b.areas.iter().copied());
    d
}

/// The net at a pin after a change; its place and instance stay the same.
fn net_at(a: &Analysis, s: &Spot) -> Option<usize> {
    let (owner, pin) = s.name.rsplit_once('.')?;
    a.pins.iter().find(|f| f.path == s.inst && f.reference == owner && f.number == pin).map(|f| f.net).or_else(|| {
        // A pin of a block.
        let id = &s.block;
        a.netlist.item_nets.get(&format!("{}|{id}|{pin}", s.inst)).copied().filter(|_| !id.is_empty())
    })
}

/// Were two names, of nets or pins, one net before?
fn same_net(a: &Analysis, x: &str, y: &str) -> bool {
    let of = |t: &str| {
        let pin = t.rsplit_once('.').and_then(|(r, p)| a.pins.iter().find(|f| f.reference.eq_ignore_ascii_case(r) && pin_is(&f.number, &f.name, p)));
        pin.map(|f| f.net).or_else(|| a.netlist.nets.iter().position(|n| n.name == t))
    };
    of(x).is_some() && of(x) == of(y)
}

/// Nets that were apart are still apart, but for those in `allowed`; and none came apart.
fn joins_nothing_else(before: &Analysis, after: &Analysis, allowed: &[usize]) -> bool {
    let now: HashMap<(&str, &str, &str), usize> = after.pins.iter().map(|f| ((f.path.as_str(), f.part.as_str(), f.number.as_str()), f.net)).collect();
    let mut to: HashMap<usize, usize> = HashMap::new();
    let mut from: HashMap<usize, usize> = HashMap::new();
    for f in &before.pins {
        let Some(&n) = now.get(&(f.path.as_str(), f.part.as_str(), f.number.as_str())) else { return false };
        if *to.entry(f.net).or_insert(n) != n {
            return false;
        }
        let first = *from.entry(n).or_insert(f.net);
        if first != f.net && !(allowed.contains(&first) && allowed.contains(&f.net)) {
            return false;
        }
    }
    true
}

fn pin_label(p: &Pin) -> String {
    match plain(&p.name) {
        "" => p.number.clone(),
        n if n == p.number => p.number.clone(),
        n => format!("{} ({n})", p.number),
    }
}

fn list(what: &str, names: &[String]) -> String {
    let more = if names.len() > 60 { format!(" and {} more", names.len() - 60) } else { String::new() };
    format!("{what}: {}{more}.", names.iter().take(60).cloned().collect::<Vec<_>>().join(", "))
}
