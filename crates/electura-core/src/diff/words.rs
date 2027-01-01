//! Differences in plain words: "R5: value 10k → 22k, moved".

use super::align::{Nets, PinId};
use super::items::{Facets, Flat, Key, Kind, SEP};
use crate::model::*;
use crate::netlist::{effective_ref, natural_cmp};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Starts the name of a net that only one of the copies has, see [`super::merge`].
pub const OWN: char = '\u{1}';

/// The name of a net without the mark of the copy it is from.
pub fn net_name(name: &str) -> &str {
    name.strip_prefix(OWN).map_or(name, |n| &n[1..])
}

/// One copy of the project, in every form the comparison needs.
pub struct Copy {
    pub project: Project,
    pub flat: Flat,
    pub nets: Nets,
    /// Reference by where the part is: `path|part`.
    pub refs: HashMap<String, String>,
}

impl Copy {
    /// `project` as it is compared, with the nets it has under their own names.
    pub fn new(project: Project, nets: Nets) -> Copy {
        let mut refs = HashMap::new();
        for i in &nets.analysis.netlist.instances {
            for part in project.sheet(&i.sheet).into_iter().flat_map(|s| &s.parts) {
                refs.insert(format!("{}|{}", i.key, part.id), effective_ref(&project, &i.key, part).to_string());
            }
        }
        Copy { flat: Flat::of(&project), project, nets, refs }
    }

    fn part(&self, key: &Key) -> Option<&Part> {
        self.project.sheet(&key.scope)?.parts.iter().find(|p| p.id == key.id)
    }

    fn sheet_name(&self, id: &str) -> String {
        self.project.sheet(id).map_or(id, |s| &s.name).to_string()
    }

    pub fn layout_name(&self, id: &str) -> String {
        let board = super::align::board_of(&self.project, id);
        board.and_then(|b| b.name.clone()).unwrap_or_else(|| if id.is_empty() { "Board".into() } else { id.into() })
    }

    /// The component behind `path|part`.
    pub fn reference(&self, source: &str) -> String {
        self.refs.get(source).cloned().or_else(|| source.strip_prefix('=').map(str::to_string)).unwrap_or_else(|| "a component".into())
    }

    fn goal(&self, id: &str) -> String {
        self.project.safety.iter().flat_map(|s| &s.goals).find(|g| g.id == id).map_or_else(|| "a goal that is gone".into(), |g| format!("\"{}\"", g.name))
    }

    fn mechanism(&self, id: &str) -> String {
        self.project.safety.iter().flat_map(|s| &s.mechanisms).find(|m| m.id == id).map_or_else(|| "a mechanism that is gone".into(), |m| m.name.clone())
    }

    /// Reference and value of a part on a sheet; for a supply symbol what it stands for.
    fn part_name(&self, key: &Key) -> String {
        let Some(p) = self.part(key) else { return "a part".into() };
        let symbol = self.project.symbols.get(&p.symbol);
        if symbol.is_some_and(|s| s.power) || p.reference.starts_with('#') {
            return format!("the symbol {}", if p.value.is_empty() { symbol.map_or("", |s| &s.name) } else { &p.value });
        }
        // A sheet that is used several times has its parts under several names.
        let mut names: Vec<&str> = self.refs.iter().filter(|(s, _)| s.rsplit('|').next() == Some(&key.id)).map(|(_, r)| r.as_str()).collect();
        names.sort_by(|a, b| natural_cmp(a, b));
        names.dedup();
        if names.is_empty() { p.reference.clone() } else { names.join(", ") }
    }

    fn part_title(&self, key: &Key) -> String {
        let name = self.part_name(key);
        match self.part(key) {
            Some(p) if !name.starts_with("the symbol") && !p.value.is_empty() => format!("{name} ({})", p.value),
            _ => name,
        }
    }

    /// Where the pins of a new part go: "1 to GND, 2 to +5V".
    fn pins(&self, key: &Key) -> Option<String> {
        let end = format!("|{}", key.id);
        let mut pins: Vec<(&PinId, usize)> = self.nets.of_pin.iter().filter(|(p, _)| p.0.ends_with(&end)).map(|(p, n)| (p, *n)).collect();
        pins.sort_by(|a, b| natural_cmp(&a.0 .0, &b.0 .0).then(natural_cmp(&a.0 .1, &b.0 .1)));
        let first = pins.first()?.0 .0.clone();
        pins.retain(|(p, n)| p.0 == first && self.nets.pins[*n].len() > 1);
        if pins.is_empty() || pins.len() > 8 {
            return None;
        }
        Some(pins.iter().map(|(p, n)| format!("pin {} to {}", p.1, self.nets.name(*n))).collect::<Vec<_>>().join(", "))
    }
}

pub fn plural(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// Some of a list, and how many more there are.
pub fn list(all: &[String], most: usize) -> String {
    match all.len() {
        0 => String::new(),
        n if n <= most => match all.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => all[0].clone(),
        },
        n => format!("{} and {} more", all[..most - 1].join(", "), n - most + 1),
    }
}

fn number(v: f64) -> String {
    let t = format!("{v:.4}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn show(v: &Value) -> String {
    match v {
        Value::Null => "nothing".into(),
        Value::String(s) if s.is_empty() => "nothing".into(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
        Value::Number(n) => number(n.as_f64().unwrap_or(0.0)),
        _ => "other values".into(),
    }
}

/// `camelCase` as words.
fn spaced(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// "value 10k → 22k", for a facet of one field or the first of its fields that differs.
fn from_to(name: &str, field: &str, old: Option<&Value>, new: Option<&Value>) -> String {
    let get = |v: Option<&Value>| v.map(|v| if v.is_object() { v[field].clone() } else { v.clone() }).unwrap_or_default();
    match (get(old), get(new)) {
        (o, n) if n.is_null() || n == "" => format!("{name} removed (was {})", show(&o)),
        (o, n) if o.is_null() || o == "" => format!("{name} {}", show(&n)),
        (o, n) => format!("{name} {} → {}", show(&o), show(&n)),
    }
}

fn effect(copy: &Copy, e: Option<&Value>) -> String {
    let Some(e) = e else { return "not judged".into() };
    let mut t = match e["kind"].as_str().unwrap_or("") {
        "violates" => "violates the goal",
        "contributes" => "contributes to a violation",
        "safe" => "safe",
        _ => "not related",
    }
    .to_string();
    if let Some(m) = e["mechanism"].as_str() {
        t += &format!(", covered by {}", copy.mechanism(m));
    }
    if let Some(m) = e["reportedBy"].as_str() {
        t += &format!(", reported by {}", copy.mechanism(m));
    }
    if e["note"].as_str().is_some_and(|n| !n.is_empty()) {
        t += &format!(" ({})", e["note"].as_str().unwrap_or(""));
    }
    t + if e["suggested"] == true { " (suggested, not accepted)" } else { " (accepted)" }
}

/// How the shape of something moved.
fn moved(kind: Kind, old: &Value, new: &Value) -> String {
    let mut out = Vec::new();
    if old["side"] != new["side"] {
        out.push(format!("put on the {}", show(&new["side"])));
    }
    if old["x"] != new["x"] || old["y"] != new["y"] {
        // On a board the distance says something; on a sheet it does not.
        let by = |k: &str| new[k].as_f64().unwrap_or(0.0) - old[k].as_f64().unwrap_or(0.0);
        let (dx, dy) = (by("x"), by("y"));
        let way = match (dx.abs() < 0.005, dy.abs() < 0.005) {
            (false, true) => if dx < 0.0 { " to the left" } else { " to the right" },
            (true, false) => if dy < 0.0 { " up" } else { " down" },
            _ => "",
        };
        let far = (dx.hypot(dy) * 100.0).round() / 100.0;
        out.push(if kind == Kind::Component && far > 0.0 { format!("moved {far} mm{way}") } else { "moved".into() });
    }
    if old["rot"] != new["rot"] || old["mirror"] != new["mirror"] {
        out.push("turned".to_string());
    }
    out.join(" and ")
}

/// What became of the shape of a drawing on a sheet.
fn redrawn(old: &Value, new: &Value) -> String {
    // The shape seen from its first point: the same one somewhere else has only moved.
    let apart = |v: &Value| {
        let mut rest = v.as_object().cloned().unwrap_or_default();
        let mut at: Vec<f64> = ["x", "y", "cx", "cy"].iter().filter_map(|k| rest.remove(*k)?.as_f64()).collect();
        let points: Vec<Vec<f64>> = rest.remove("pts").and_then(|p| serde_json::from_value(p).ok()).unwrap_or_default();
        let first = points.first().cloned().unwrap_or_default();
        let seen: Vec<i64> = points.iter().flat_map(|p| p.iter().zip(&first).map(|(a, b)| ((a - b) * 1e3).round() as i64)).collect();
        at.extend(first);
        (at, seen, rest)
    };
    let (old, new) = (apart(old), apart(new));
    match (old.0 == new.0, old.1 == new.1 && old.2 == new.2) {
        (false, true) => "moved",
        (true, false) => "drawn differently",
        _ => "moved and drawn differently",
    }
    .into()
}

/// A property as the interface calls it.
fn property_name(key: &str) -> &str {
    match key {
        "mpn" => "part number",
        "lcsc" => "LCSC number",
        "mouser" => "Mouser number",
        "digikey" => "Digi-Key number",
        "power" => "power in W",
        "rth" => "K/W to its pads",
        "rair" => "K/W to air",
        other => other,
    }
}

/// What changed in one facet.
fn facet_words(kind: Kind, name: &str, old: Option<&Value>, new: Option<&Value>, from: &Copy, to: &Copy) -> String {
    let (head, rest) = name.split_once('.').unwrap_or((name, ""));
    let v = |x: Option<&Value>| x.cloned().unwrap_or_default();
    match (kind, head) {
        (_, "place") => moved(kind, &v(old), &v(new)),
        (_, "locked") => if new.is_some() { "locked" } else { "unlocked" }.into(),
        (Kind::Part, "dnp") => if new.is_some() { "marked as not fitted" } else { "fitted again" }.into(),
        (Kind::Part, "props") => from_to(property_name(rest), "", old, new),
        (Kind::Part, "ref") | (Kind::Component, "ref") => from_to("number", "ref", old, new),
        (Kind::Part, "symbol") => "another symbol or unit".into(),
        (Kind::Block, "size") => "resized".into(),
        (Kind::Block, "pin") => match (old, new) {
            (None, _) => format!("connection {rest} added"),
            (_, None) => format!("connection {rest} removed"),
            _ => format!("connection {rest} moved"),
        },
        (Kind::Block, "sheet") => "shows another sheet".into(),
        (Kind::Label, "kind") => "another kind of label".into(),
        (Kind::Text, "text") if v(old)["text"] == v(new)["text"] => "looks different".into(),
        (Kind::Text | Kind::SheetDrawing, "foreign") => "what is kept for other programs changed".into(),
        (Kind::SheetDrawing, "shape") => redrawn(&v(old), &v(new)),
        (Kind::SheetDrawing, "looks") => "looks different".into(),
        (Kind::SheetDrawing, "words") => if v(old)["words"]["text"] == v(new)["words"]["text"] { "looks different".into() } else { format!("text \"{}\"", show(&v(new)["words"]["text"])) },
        (Kind::Text, "text") => format!("note \"{}\"", show(&v(new)["text"])),
        (Kind::Component, "free") => "now of the board only".into(),
        (Kind::Zone, "outline") => "another shape or layer".into(),
        (Kind::Zone, "net") => format!("net {} → {}", net_name(&show(&v(old)["net"])), net_name(&show(&v(new)["net"]))),
        (Kind::Zone, "thermal") => "other thermal reliefs".into(),
        (Kind::Keepout, "outline") => "another shape".into(),
        (Kind::Keepout, "what") => "other things are kept out".into(),
        (Kind::Configuration, "layout") => format!("layout {}", to.layout_name(v(new)["layout"].as_str().unwrap_or(""))),
        (Kind::Configuration, "fitted") => {
            let r = if to.refs.contains_key(rest) { to.reference(rest) } else { from.reference(rest) };
            match new {
                Some(Value::Bool(true)) => format!("{r} fitted"),
                Some(_) => format!("{r} not fitted"),
                None => format!("{r} as the schematic says"),
            }
        }
        (Kind::Board, "outline") => match size(new) {
            Some(_) if v(old)["outline"] == v(new)["outline"] => "corners of the outline changed".into(),
            Some(s) => format!("outline {s}"),
            None => "outline removed".into(),
        },
        (Kind::Board, "cutouts") => "cut-outs changed".into(),
        (Kind::Board, "stackup") => {
            let n = |x: Option<&Value>| v(x)["stackup"]["copper"].as_array().map_or(2, Vec::len);
            if n(old) == n(new) { "layer thickness changed".into() } else { format!("{} → {} copper layers", n(old), n(new)) }
        }
        (Kind::Board, "omitted") => format!("{} {}", to.reference(rest), if new.is_some() { "left out" } else { "taken in again" }),
        (Kind::Board, "rule") => match rest {
            "lengths" => "rules for the length of nets changed".into(),
            "pairs" => "differential pairs changed".into(),
            _ => from_to(&format!("rule {}", spaced(rest)), "", old, new),
        },
        (Kind::Board, "class") => match (old, new) {
            (None, _) => format!("net class {rest} added"),
            (_, None) => format!("net class {rest} removed"),
            _ => format!("net class {rest} changed"),
        },
        (Kind::Board, "member") => match new.and_then(|c| c[0].as_str()) {
            Some(c) => format!("net {} in class {c}", net_name(rest)),
            None => format!("net {} in no class", net_name(rest)),
        },
        (Kind::Board, "pair") => format!("differential pair {rest} {}", if new.is_some() { "set" } else { "removed" }),
        (Kind::Board | Kind::Component | Kind::Configuration, "foreign") => "what is kept for other programs changed".into(),
        (Kind::Safety, "standard") => from_to("standard", "standard", old, new).replace("iso26262", "ISO 26262").replace("iec61508", "IEC 61508"),
        (Kind::Safety, "mission") => from_to(&spaced(rest), "", old, new),
        (Kind::Goal | Kind::Mechanism, _) => from_to(&spaced(head), head, old, new),
        (Kind::Failure, "basis") => {
            let (o, n) = (v(old), v(new));
            let mut out: Vec<String> = [("class", "class"), ("rate", "failure rate"), ("source", "source")].iter().filter(|(f, _)| o[f] != n[f]).map(|(f, name)| from_to(name, f, old, new)).collect();
            if o["checked"] != n["checked"] {
                out.push("checked for another part".into());
            }
            if out.is_empty() { "basis of the rate changed".into() } else { out.join(", ") }
        }
        (Kind::Failure, "modes") => "other failure modes or shares".into(),
        (Kind::Failure, "effect") => {
            let (mode, goal) = rest.split_once(SEP).unwrap_or((rest, ""));
            let g = if to.project.safety.iter().flat_map(|s| &s.goals).any(|x| x.id == goal) { to.goal(goal) } else { from.goal(goal) };
            format!("\"{mode}\" for {g}: {} → {}", effect(from, old), effect(to, new))
        }
        (Kind::Simulation, "sources") => {
            let name = |x: Option<&Value>| v(x)["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("without a name").to_string();
            match (old, new) {
                (None, _) => format!("source {} added", name(new)),
                (_, None) => format!("source {} removed", name(old)),
                _ => format!("source {} changed", name(new)),
            }
        }
        (Kind::Simulation, "probes") => format!("a probe {}", match (old, new) { (None, _) => "added", (_, None) => "removed", _ => "changed" }),
        (Kind::Simulation, "models") => format!("model {rest} {}", match (old, new) { (None, _) => "loaded", (_, None) => "removed", _ => "replaced" }),
        (Kind::Simulation, "run") => match rest {
            "temperature" | "ground" => from_to(rest, "", old, new),
            _ => "other settings for the run".into(),
        },
        (Kind::Project, "meta") => from_to(match rest { "fab" => "board house", other => other }, "", old, new),
        (Kind::Project, "root") => "another top sheet".into(),
        _ => from_to(&spaced(head), head, old, new),
    }
}

fn size(outline: Option<&Value>) -> Option<String> {
    let pts: Vec<[f64; 2]> = serde_json::from_value(outline?["outline"].clone()).ok()?;
    let shape = serde_json::from_value(outline?["outlineShape"].clone()).unwrap_or_default();
    let b = crate::geom::points_box(&crate::shape::Ring::new(&pts, &shape).points());
    b[0].is_finite().then(|| format!("{} × {} mm", number(b[2] - b[0]), number(b[3] - b[1])))
}

/// What is said about a group of changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub kind: &'static str,
    pub text: String,
    /// All of it, when the text says only the most important.
    pub details: Vec<String>,
}

/// Where a change is: the kind of place, its id and its name.
pub fn section(key: &Key, a: &Copy, b: &Copy) -> (&'static str, String, String) {
    let sheet = |id: &str| if b.project.sheet(id).is_some() { b.sheet_name(id) } else { a.sheet_name(id) };
    let layout = |id: &str| if super::align::board_of(&b.project, id).is_some() { b.layout_name(id) } else { a.layout_name(id) };
    match key.kind {
        Kind::Sheet => ("sheet", key.id.clone(), sheet(&key.id)),
        k if k.on_sheet() => ("sheet", key.scope.clone(), sheet(&key.scope)),
        k if k == Kind::Board || k.on_board() => ("board", key.scope.clone(), layout(&key.scope)),
        Kind::Configuration => ("configurations", String::new(), "Configurations".into()),
        Kind::Safety | Kind::Goal | Kind::Mechanism | Kind::Failure => ("safety", String::new(), "Functional safety".into()),
        Kind::Simulation => ("simulation", String::new(), "Simulation".into()),
        Kind::Symbol | Kind::Footprint => ("library", String::new(), "Symbols and footprints".into()),
        _ => ("project", String::new(), "Project".into()),
    }
}

/// What an item is called.
pub fn name_of(key: &Key, copy: &Copy) -> String {
    let field = |facet: &str, field: &str| copy.flat.get(key).map_or("", |f| f.text(facet, field)).to_string();
    match key.kind {
        Kind::Project => "Project".into(),
        Kind::Sheet => format!("sheet {}", copy.sheet_name(&key.id)),
        Kind::Part => copy.part_name(key),
        Kind::Block => format!("block {}", field("name", "name")),
        Kind::Label => format!("label {}", field("text", "text")),
        Kind::Wire => "wires".into(),
        Kind::Flag => "a no-connect flag".into(),
        Kind::Text => {
            let text = field("text", "text").split_whitespace().collect::<Vec<_>>().join(" ");
            let short: String = text.chars().take(40).collect();
            format!("the note \"{}\"", if short.len() < text.len() { short.trim_end().to_string() + "…" } else { short })
        }
        Kind::SheetDrawing => copy.project.sheet(&key.scope).and_then(|s| s.drawings.iter().find(|d| d.id == key.id)).map_or_else(|| "a drawing".into(), |d| d.name()),
        Kind::Ref => copy.refs.get(&format!("{}|{}", key.scope, key.id)).cloned().unwrap_or_else(|| "a part".into()),
        Kind::Board => format!("layout {}", copy.layout_name(&key.scope)),
        Kind::Component => format!("{} on the board", copy.flat.get(key).and_then(|f| f.get("ref")).and_then(|r| r["ref"].as_str()).unwrap_or("")),
        Kind::Track | Kind::Via => match net_name(&field("net", "net")) {
            "" => "copper without a net".into(),
            net => format!("routing of {net}"),
        },
        Kind::Zone => format!("copper zone on {}", net_name(&field("net", "net"))),
        Kind::Keepout => "a keep-out area".into(),
        Kind::Drawing => "a drawing on the board".into(),
        Kind::Configuration => format!("configuration {}", field("name", "name")),
        Kind::Safety => "the safety analysis".into(),
        Kind::Simulation => "the simulation".into(),
        Kind::Goal => format!("goal {}", copy.goal(&key.id)),
        Kind::Mechanism => format!("mechanism {}", copy.mechanism(&key.id)),
        Kind::Failure => format!("the failures of {}", copy.reference(&key.id)),
        Kind::Symbol => format!("symbol {}", copy.project.symbols.get(&key.id).map_or("", |s| &s.name)),
        Kind::Footprint => format!("footprint {}", copy.project.footprints.get(&key.id).map_or("", |s| &s.name)),
    }
}

/// Say what turns `from` into `to`, as far as it concerns these facets; `None` is the whole item.
pub fn say(atoms: &[(&Key, Option<&str>)], from: &Copy, to: &Copy) -> Said {
    let mut keys: Vec<&Key> = Vec::new();
    let mut whole: HashSet<&Key> = HashSet::new();
    let mut parts: HashSet<&str> = HashSet::new();
    for (k, facet) in atoms {
        if facet.is_none() && whole.insert(k) && k.kind == Kind::Part {
            parts.insert(&k.id);
        }
        if keys.last() != Some(k) {
            keys.push(k);
        }
    }
    keys.sort_by_key(|k| k.kind);
    keys.dedup();
    let mut counts = [0; 3];
    // What is added, removed and changed; the first two by name, with more to say about each.
    let mut named: [Vec<(String, String)>; 2] = Default::default();
    let mut changed: Vec<String> = Vec::new();
    // And how many of what is not worth a name.
    let mut wires = [0; 3];
    let mut tracks: BTreeMap<String, [[usize; 3]; 2]> = BTreeMap::new();
    let mut locks: BTreeMap<bool, usize> = BTreeMap::new();
    let mut symbols: [BTreeMap<String, usize>; 2] = Default::default();
    for key in keys {
        let (old, new) = (from.flat.get(key), to.flat.get(key));
        let how = match (old, new) {
            (None, None) => continue,
            (None, _) => 0,
            (_, None) => 1,
            _ => 2,
        };
        let mine: Vec<&str> = match (old, new) {
            (Some(o), Some(n)) if whole.contains(key) => differing(o, n),
            _ => atoms.iter().filter(|a| a.0 == key).filter_map(|a| a.1).collect(),
        };
        if how == 2 && mine.is_empty() {
            continue;
        }
        counts[how] += 1;
        // Told by the sheet, layout or part they come and go with.
        let part = match key.kind {
            Kind::Component | Kind::Failure => key.id.rsplit('|').next().unwrap_or(""),
            Kind::Ref => &key.id,
            _ => "",
        };
        if how < 2 && (key.container().is_some_and(|c| whole.contains(&c)) || parts.contains(part)) {
            continue;
        }
        let copy = if how == 0 { to } else { from };
        match key.kind {
            Kind::Wire => wires[how] += 1,
            Kind::Track | Kind::Via if mine == ["locked"] => *locks.entry(new.is_some_and(|n| n.get("locked").is_some())).or_default() += 1,
            Kind::Track | Kind::Via => {
                let net = copy.flat.get(key).map_or("", |f| f.text("net", "net"));
                tracks.entry(net_name(net).to_string()).or_default()[usize::from(key.kind == Kind::Via)][how] += 1;
            }
            _ if how < 2 => {
                let name = if key.kind == Kind::Part { copy.part_title(key) } else { name_of(key, copy) };
                if let Some(symbol) = name.strip_prefix("the symbol ") {
                    *symbols[how].entry(symbol.to_string()).or_default() += 1;
                    continue;
                }
                let more = match key.kind {
                    Kind::Sheet | Kind::Board => contents(key, copy).map(|c| format!(" with {c}")),
                    Kind::Part if how == 0 => copy.pins(key).map(|p| format!(": {p}")),
                    _ => None,
                };
                named[how].push((name, more.unwrap_or_default()));
            }
            _ => {
                let words: Vec<String> = match key.kind {
                    Kind::Symbol | Kind::Footprint => vec!["drawn or described differently".into()],
                    Kind::Drawing => vec!["changed".into()],
                    Kind::Ref => vec![format!("now {}", new.and_then(|n| n.get("ref")).and_then(Value::as_str).unwrap_or(""))],
                    _ => mine.iter().map(|f| facet_words(key.kind, f, old.and_then(|o| o.get(f)), new.and_then(|n| n.get(f)), from, to)).filter(|w| !w.is_empty()).collect(),
                };
                let words = if words.is_empty() { "changed".into() } else { words.join(", ") };
                let name = name_of(key, copy);
                changed.push(format!("{}: {words}", capital(name.strip_prefix("a ").or_else(|| name.strip_prefix("the ")).unwrap_or(&name))));
            }
        }
    }
    for (how, symbols) in symbols.into_iter().enumerate() {
        named[how].extend(symbols.into_iter().map(|(name, n)| (if n == 1 { format!("a symbol {name}") } else { format!("{n} symbols {name}") }, String::new())));
    }
    let count = |c: &[usize; 3], one: &str| -> Vec<String> { ["added", "removed", "changed"].iter().zip(c).filter(|(_, n)| **n > 0).map(|(w, n)| format!("{} {w}", plural(*n, one))).collect() };
    for (net, [t, v]) in &tracks {
        let on = if net.is_empty() { "Copper without a net".to_string() } else { format!("Routing of {net}") };
        changed.push(format!("{on}: {}", count(t, "track").into_iter().chain(count(v, "via")).collect::<Vec<_>>().join(", ")));
    }
    for (on, n) in locks {
        changed.push(format!("{} {n} {}", if on { "Lock" } else { "Unlock" }, if n == 1 { "track or via" } else { "tracks and vias" }));
    }

    let mut text: Vec<String> = Vec::new();
    let mut details: Vec<String> = Vec::new();
    for (verb, names) in ["Add", "Remove"].iter().zip(&named) {
        if names.is_empty() {
            continue;
        }
        let short: Vec<String> = names.iter().map(|(n, more)| if names.len() == 1 && !more.starts_with(':') { format!("{n}{more}") } else { n.clone() }).collect();
        text.push(format!("{verb} {}", list(&short, 5)));
        details.extend(names.iter().map(|(n, more)| format!("{verb} {n}{more}")));
    }
    text.extend(changed.iter().take(if changed.len() > 3 { 2 } else { 3 }).cloned());
    if changed.len() > 3 {
        text.push(format!("{} more changes", changed.len() - 2));
    }
    details.extend(changed);
    let wires = count(&wires, "wire").join(", ");
    let mut text = text.join("; ");
    if !wires.is_empty() {
        text = if text.is_empty() { capital(&wires) } else { format!("{text}, with {wires}") };
        details.push(capital(&wires));
    }
    if details.len() == 1 && details[0] == text {
        details.clear();
    }
    let kind = match counts {
        [_, 0, 0] => "add",
        [0, _, 0] => "remove",
        _ => "change",
    };
    Said { kind, text, details }
}

fn capital(t: &str) -> String {
    let mut chars = t.chars();
    // A reference or net keeps its letters; only words of ours begin a sentence.
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// What is on a sheet or board, in numbers.
fn contents(key: &Key, copy: &Copy) -> Option<String> {
    let scope = if key.kind == Kind::Sheet { &key.id } else { &key.scope };
    let kinds: &[(Kind, &str)] = if key.kind == Kind::Sheet { &[(Kind::Part, "part"), (Kind::Block, "block"), (Kind::Wire, "wire")] } else { &[(Kind::Component, "component"), (Kind::Track, "track"), (Kind::Zone, "zone")] };
    let all: Vec<String> = kinds.iter().map(|(k, one)| (copy.flat.of_kind(*k, scope).count(), one)).filter(|(n, _)| *n > 0).map(|(n, one)| plural(n, one)).collect();
    (!all.is_empty()).then(|| list(&all, 9))
}

/// A pin as people call it: "U1 pin 3".
pub fn pin_name(pin: &PinId, copy: &Copy) -> String {
    format!("{} pin {}", copy.reference(&pin.0), pin.1)
}

/// What became of the connections between two versions, for the pins both have.
pub fn connections(from: &Copy, to: &Copy) -> Vec<String> {
    let names = to.nets.names_in(&from.nets);
    let real = |c: &Copy, p: &PinId| c.refs.get(&p.0).is_some_and(|r| !r.starts_with('#'));
    let alone = |c: &Copy, n: usize| c.nets.pins[n].iter().filter(|p| real(c, p)).count() < 2 && c.nets.name(n).starts_with("unconnected-(") || c.nets.pins[n].len() < 2;
    let mut moves: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    let mut out = Vec::new();
    for (pin, n) in &to.nets.of_pin {
        let Some(old) = from.nets.of_pin.get(pin).filter(|_| real(to, pin)) else { continue };
        let (was, now) = (from.nets.name(*old), to.nets.name(*n));
        if names.get(now).is_some_and(|x| x == was) || alone(from, *old) && alone(to, *n) {
            continue;
        }
        let was = if alone(from, *old) { "" } else { was };
        let now = if alone(to, *n) { "" } else { now };
        moves.entry((was.into(), now.into())).or_default().push(pin_name(pin, to));
    }
    for ((was, now), mut pins) in moves {
        pins.sort_by(|a, b| natural_cmp(a, b));
        let (who, is) = (list(&pins, 6), if pins.len() == 1 { "is" } else { "are" });
        out.push(match (was.as_str(), now.as_str()) {
            ("", n) => format!("{who} {is} now connected to {n}"),
            (w, "") => format!("{who} {is} no longer connected to {w}"),
            (w, n) if w == n => format!("{who} {is} on another net, also called {n}"),
            (w, n) => format!("{who} {is} now on {n} instead of {w}"),
        });
    }
    let by_pin = |n: &str| n.starts_with("Net-(") || n.starts_with("unconnected-(");
    for (now, was) in &names {
        if now != was && !(by_pin(now) && by_pin(was)) {
            out.push(format!("The net {was} is now called {now}"));
        }
    }
    out.sort_by(|a, b| natural_cmp(a, b));
    out
}

/// The facets of an item that differ.
pub fn differing<'a>(a: &'a Facets, b: &'a Facets) -> Vec<&'a str> {
    let mut out: Vec<&str> = a.0.iter().filter(|(k, v)| b.get(k) != Some(v)).map(|f| f.0.as_str()).collect();
    out.extend(b.0.iter().filter(|(k, _)| a.get(k).is_none()).map(|f| f.0.as_str()));
    out
}
