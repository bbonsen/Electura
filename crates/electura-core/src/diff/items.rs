//! A project taken apart into items, and items into facets: the smallest things two people can change
//! independently of each other. The value of a resistor and its place are two facets; its x and its y
//! are one, because a place put together from two people's coordinates is nobody's.
//!
//! [`Flat::of`] and [`Flat::build`] are each other's inverse, but for the pictures: the name of a picture
//! follows from its contents, so nobody can change one, and who puts a project together brings them along.

use crate::model::*;
use crate::safety::Safety;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Between the parts of a facet's name that come from the project, such as a failure mode and a goal.
pub const SEP: char = '\u{1f}';

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Project,
    Sheet,
    Part,
    Block,
    Label,
    Wire,
    Flag,
    Text,
    /// A line, shape, text box, table or picture on a sheet.
    SheetDrawing,
    /// Reference of a part in one use of its sheet; the scope is the path.
    Ref,
    /// A layout; the first one has the scope ''. The items on it have the same scope.
    Board,
    Component,
    Track,
    Via,
    Zone,
    Keepout,
    Drawing,
    Configuration,
    Safety,
    Goal,
    Mechanism,
    /// The entry of a component in the FMEDA.
    Failure,
    /// Sources, probes, models and settings of the simulation.
    Simulation,
    Symbol,
    Footprint,
}

impl Kind {
    /// Name of the list in the file the item is in.
    pub fn list(self) -> &'static str {
        match self {
            Kind::Project | Kind::Board => "",
            Kind::Sheet => "sheets",
            Kind::Part => "parts",
            Kind::Block => "blocks",
            Kind::Label => "labels",
            Kind::Wire => "wires",
            Kind::Flag => "flags",
            Kind::Text => "texts",
            Kind::Ref => "instanceRefs",
            Kind::Component => "components",
            Kind::Track => "tracks",
            Kind::Via => "vias",
            Kind::Zone => "zones",
            Kind::Keepout => "keepouts",
            Kind::Drawing | Kind::SheetDrawing => "drawings",
            Kind::Configuration => "configurations",
            Kind::Safety | Kind::Failure => "safety",
            Kind::Goal => "goals",
            Kind::Mechanism => "mechanisms",
            Kind::Simulation => "simulation",
            Kind::Symbol => "symbols",
            Kind::Footprint => "footprints",
        }
    }
    pub fn on_sheet(self) -> bool {
        (Kind::Part..=Kind::SheetDrawing).contains(&self)
    }
    pub fn on_board(self) -> bool {
        (Kind::Component..=Kind::Drawing).contains(&self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub kind: Kind,
    /// Id of the sheet or layout the item is on, or the path of a reference.
    pub scope: String,
    pub id: String,
}

impl Key {
    pub fn new(kind: Kind, scope: &str, id: &str) -> Key {
        Key { kind, scope: scope.into(), id: id.into() }
    }
    /// The item this one comes and goes with.
    pub fn container(&self) -> Option<Key> {
        match self.kind {
            k if k.on_sheet() => Some(Key::new(Kind::Sheet, "", &self.scope)),
            k if k.on_board() => Some(Key::new(Kind::Board, &self.scope, "")),
            Kind::Goal | Kind::Mechanism | Kind::Failure => Some(Key::new(Kind::Safety, "", "")),
            _ => None,
        }
    }
    pub fn name(&self) -> String {
        format!("{:?}:{}/{}", self.kind, self.scope, self.id).to_lowercase()
    }
}

/// Facets by name, in the order of the file.
#[derive(Clone, Debug, Default)]
pub struct Facets(pub Vec<(String, Value)>);

impl Facets {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|f| f.0 == name).map(|f| &f.1)
    }
    pub fn set(&mut self, name: &str, value: Option<Value>) {
        match (self.0.iter().position(|f| f.0 == name), value) {
            (Some(i), Some(v)) => self.0[i].1 = v,
            (Some(i), None) => drop(self.0.remove(i)),
            (None, Some(v)) => self.0.push((name.into(), v)),
            (None, None) => {}
        }
    }
    /// One field of the facet, as text.
    pub fn text(&self, facet: &str, field: &str) -> &str {
        self.get(facet).and_then(|v| v[field].as_str()).unwrap_or("")
    }
}

impl PartialEq for Facets {
    fn eq(&self, other: &Facets) -> bool {
        self.0.len() == other.0.len() && self.0.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

/// The facet a field belongs to. Fields that only make sense together share one.
fn facet_of(kind: Kind, field: &str) -> &str {
    match (kind, field) {
        (Kind::Part, "x" | "y" | "rot" | "mirror") => "place",
        (Kind::Part, "symbol" | "unit") => "symbol",
        (Kind::Wire, "x1" | "y1") => "start",
        (Kind::Wire, "x2" | "y2") => "end",
        (Kind::Label, "x" | "y" | "rot") => "place",
        (Kind::Label, "kind" | "dir") => "kind",
        (Kind::Block, "x" | "y") => "place",
        (Kind::Block, "w" | "h") => "size",
        (Kind::Flag | Kind::Text, "x" | "y") | (Kind::Text, "rot" | "align" | "valign") => "place",
        (Kind::Text, _) => "text",
        // The points of a line and the columns of a table hang together, and a picture keeps its shape.
        (Kind::SheetDrawing, "width" | "dash" | "color" | "fill" | "fillColor") => "looks",
        (Kind::SheetDrawing, "words" | "foreign") => field,
        (Kind::SheetDrawing, _) => "shape",
        (Kind::Component, "x" | "y" | "rot" | "side") => "place",
        // Who draws a track himself takes it out of the hands of the router: `auto` goes with the path.
        (Kind::Track, "pts" | "arcs" | "layer" | "auto") => "path",
        (Kind::Via, "x" | "y" | "from" | "to" | "diameter" | "drill" | "auto") => "path",
        (Kind::Zone, "outline" | "layer") => "outline",
        (Kind::Keepout, "outline") => "outline",
        // Corners and arcs say which points they are at.
        (Kind::Board, "outlineShape") => "outline",
        (Kind::Board, "cutoutShapes") => "cutouts",
        (Kind::Keepout, _) => "what",
        (Kind::Drawing, _) => "shape",
        // An entry is made for a certain part: what it says and what it was checked against are one.
        (Kind::Failure, "class" | "rate" | "basis" | "source" | "checked") => "basis",
        _ => field,
    }
}

/// Fields that are a map: every entry is a facet of its own.
fn is_map(kind: Kind, field: &str) -> bool {
    matches!((kind, field), (Kind::Part, "props") | (Kind::Configuration, "fitted") | (Kind::Project, "meta") | (Kind::Safety, "mission") | (Kind::Simulation, "models" | "run"))
}

fn object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

fn json_of<T: Serialize>(v: &T) -> Map<String, Value> {
    object(serde_json::to_value(v).unwrap_or_default())
}

fn unique<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = HashSet::new();
    names.all(|n| !n.contains(SEP) && seen.insert(n))
}

fn take_apart(kind: Kind, item: Map<String, Value>, skip: &[&str]) -> Facets {
    let mut out: Vec<(String, Value)> = Vec::new();
    for (field, value) in item {
        if skip.contains(&field.as_str()) {
            continue;
        }
        if is_map(kind, &field) {
            out.extend(object(value).into_iter().map(|(k, v)| (format!("{field}.{k}"), v)));
            continue;
        }
        match (kind, field.as_str()) {
            (Kind::Block, "pins") => {
                let pins = value.as_array().cloned().unwrap_or_default();
                if !unique(pins.iter().filter_map(|p| p["name"].as_str())) {
                    out.push((field, value));
                    continue;
                }
                out.extend(pins.into_iter().map(|p| (format!("pin.{}", p["name"].as_str().unwrap_or("")), json!({ "side": p["side"], "pos": p["pos"] }))));
            }
            (Kind::Failure, "modes") => {
                let modes = value.as_array().cloned().unwrap_or_default();
                if !unique(modes.iter().filter_map(|m| m["name"].as_str())) {
                    out.push(("modes".into(), value));
                    continue;
                }
                for m in &modes {
                    let name = m["name"].as_str().unwrap_or("");
                    out.extend(m["effects"].as_object().into_iter().flatten().map(|(goal, e)| (format!("effect.{name}{SEP}{goal}"), e.clone())));
                }
                out.push(("modes".into(), modes.iter().map(|m| json!({ "name": m["name"], "share": m["share"] })).collect()));
            }
            (Kind::Board, "omitted") => out.extend(value.as_array().into_iter().flatten().filter_map(|s| Some((format!("omitted.{}", s.as_str()?), json!(true))))),
            (Kind::Simulation, "sources" | "probes") if unique(value.as_array().into_iter().flatten().filter_map(|x| x["id"].as_str())) => {
                out.extend(value.as_array().into_iter().flatten().map(|x| (format!("{field}.{}", x["id"].as_str().unwrap_or("")), x.clone())));
            }
            (Kind::Simulation, _) => out.push((field, value)),
            (Kind::Board, "rules") => rules_apart(object(value), &mut out),
            _ => {
                let facet = facet_of(kind, &field);
                let at = out.iter().position(|f| f.0 == facet).unwrap_or_else(|| {
                    out.push((facet.into(), json!({})));
                    out.len() - 1
                });
                out[at].1[field] = value;
            }
        }
    }
    Facets(out)
}

fn rules_apart(rules: Map<String, Value>, out: &mut Vec<(String, Value)>) {
    for (field, value) in rules {
        match field.as_str() {
            "classes" => {
                let mut member: Vec<(String, Vec<Value>)> = Vec::new();
                for (name, class) in object(value) {
                    let mut class = object(class);
                    for net in class.remove("nets").and_then(|n| n.as_array().cloned()).unwrap_or_default() {
                        let net = net.as_str().unwrap_or("").to_string();
                        match member.iter_mut().find(|m| m.0 == net) {
                            Some(m) => m.1.push(json!(name)),
                            None => member.push((net, vec![json!(name)])),
                        }
                    }
                    out.push((format!("class.{name}"), Value::Object(class)));
                }
                out.extend(member.into_iter().map(|(net, classes)| (format!("member.{net}"), Value::Array(classes))));
            }
            "pairs" if unique(value.as_array().into_iter().flatten().filter_map(|p| p["name"].as_str())) => {
                out.extend(value.as_array().into_iter().flatten().map(|p| (format!("pair.{}", p["name"].as_str().unwrap_or("")), p.clone())));
            }
            _ => out.push((format!("rule.{field}"), value)),
        }
    }
}

fn put_together(kind: Kind, facets: &Facets) -> Map<String, Value> {
    let mut out = Map::new();
    let mut effects: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut rules = Map::new();
    let mut members: Vec<(&str, &Value)> = Vec::new();
    let push = |out: &mut Map<String, Value>, list: &str, v: Value| {
        if let Some(l) = out.entry(list).or_insert_with(|| json!([])).as_array_mut() {
            l.push(v);
        }
    };
    for (name, value) in &facets.0 {
        let (head, rest) = name.split_once('.').unwrap_or((name, ""));
        match (kind, head) {
            _ if name.contains('.') && is_map(kind, head) => {
                if let Some(m) = out.entry(head).or_insert_with(|| json!({})).as_object_mut() {
                    m.insert(rest.into(), value.clone());
                }
            }
            (Kind::Block, "pin") => push(&mut out, "pins", json!({ "name": rest, "side": value["side"], "pos": value["pos"] })),
            (Kind::Failure, "effect") => {
                if let Some((mode, goal)) = rest.split_once(SEP) {
                    effects.entry(mode.into()).or_default().insert(goal.into(), value.clone());
                }
            }
            (Kind::Simulation, "sources" | "probes") if !rest.is_empty() => push(&mut out, head, value.clone()),
            (Kind::Simulation, _) | (Kind::Block, "pins") | (Kind::Failure, "modes") => drop(out.insert(head.into(), value.clone())),
            (Kind::Board, "omitted") => push(&mut out, "omitted", json!(rest)),
            (Kind::Board, "rule") => drop(rules.insert(rest.into(), value.clone())),
            (Kind::Board, "pair") => push(&mut rules, "pairs", value.clone()),
            (Kind::Board, "class") => rules.entry("classes").or_insert_with(|| json!({}))[rest] = value.clone(),
            (Kind::Board, "member") => members.push((rest, value)),
            _ => out.extend(value.as_object().cloned().unwrap_or_default()),
        }
    }
    for (net, classes) in members {
        for class in classes.as_array().into_iter().flatten().filter_map(Value::as_str) {
            // A class that one copy removed while the other put a net in it is there again.
            let class = rules.entry("classes").or_insert_with(|| json!({})).as_object_mut().map(|c| c.entry(class).or_insert_with(|| json!({})));
            if let Some(Value::Object(class)) = class {
                push(class, "nets", json!(net));
            }
        }
    }
    if kind == Kind::Board {
        out.insert("rules".into(), Value::Object(rules));
    }
    for mode in out.get_mut("modes").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(e) = mode["name"].as_str().and_then(|n| effects.remove(n)) {
            mode["effects"] = Value::Object(e);
        }
    }
    out
}

/// A project as a list of items.
#[derive(Clone, Debug, Default)]
pub struct Flat {
    pub order: Vec<Key>,
    pub items: HashMap<Key, Facets>,
}

/// The key of a component within its layout: where it comes from in the schematic, or its name.
pub fn component_id(c: &BoardComponent) -> String {
    if c.free || c.source.is_empty() { format!("={}", c.reference) } else { c.source.clone() }
}

impl Flat {
    pub fn get(&self, key: &Key) -> Option<&Facets> {
        self.items.get(key)
    }

    pub fn put(&mut self, key: Key, facets: Facets) {
        if self.items.insert(key.clone(), facets).is_none() {
            self.order.push(key);
        }
    }

    /// The items in order, with those of one kind and scope only.
    pub fn of_kind<'a>(&'a self, kind: Kind, scope: &'a str) -> impl Iterator<Item = (&'a Key, &'a Facets)> {
        self.order.iter().filter(move |k| k.kind == kind && k.scope == scope).filter_map(|k| Some((k, self.items.get(k)?)))
    }

    fn list<T: Serialize>(&mut self, kind: Kind, scope: &str, list: &[T], id: impl Fn(&T) -> String) {
        for x in list {
            self.put(Key::new(kind, scope, &id(x)), take_apart(kind, json_of(x), &["id"]));
        }
    }

    fn board(&mut self, id: &str, board: &Board) {
        let lists = ["components", "tracks", "vias", "zones", "keepouts", "drawings"];
        self.put(Key::new(Kind::Board, id, ""), take_apart(Kind::Board, json_of(board), &lists));
        self.list(Kind::Component, id, &board.components, component_id);
        self.list(Kind::Track, id, &board.tracks, |x| x.id.clone());
        self.list(Kind::Via, id, &board.vias, |x| x.id.clone());
        self.list(Kind::Zone, id, &board.zones, |x| x.id.clone());
        self.list(Kind::Keepout, id, &board.keepouts, |x| x.id.clone());
        self.list(Kind::Drawing, id, &board.drawings, |x| x.id.clone());
    }

    /// Take a project apart. Its items must have ids of their own, see [`super::align`].
    pub fn of(p: &Project) -> Flat {
        let mut f = Flat::default();
        let head = json!({ "name": p.name, "root": p.root, "meta": p.meta });
        f.put(Key::new(Kind::Project, "", ""), take_apart(Kind::Project, object(head), &[]));
        for s in &p.sheets {
            f.put(Key::new(Kind::Sheet, "", &s.id), take_apart(Kind::Sheet, object(json!({ "name": s.name })), &[]));
            f.list(Kind::Part, &s.id, &s.parts, |x| x.id.clone());
            f.list(Kind::Wire, &s.id, &s.wires, |x| x.id.clone());
            f.list(Kind::Label, &s.id, &s.labels, |x| x.id.clone());
            f.list(Kind::Block, &s.id, &s.blocks, |x| x.id.clone());
            f.list(Kind::Flag, &s.id, &s.flags, |x| x.id.clone());
            f.list(Kind::Text, &s.id, &s.texts, |x| x.id.clone());
            f.list(Kind::SheetDrawing, &s.id, &s.drawings, |x| x.id.clone());
        }
        for (path, refs) in &p.instance_refs {
            for (part, reference) in refs {
                f.put(Key::new(Kind::Ref, path, part), Facets(vec![("ref".into(), json!(reference))]));
            }
        }
        if let Some(b) = &p.board {
            f.board("", b);
        }
        for l in &p.layouts {
            f.board(&l.id, &l.board);
        }
        f.list(Kind::Configuration, "", &p.configurations, |x| x.id.clone());
        if let Some(s) = &p.safety {
            f.put(Key::new(Kind::Safety, "", ""), take_apart(Kind::Safety, json_of(s), &["goals", "mechanisms", "parts"]));
            f.list(Kind::Goal, "", &s.goals, |x| x.id.clone());
            f.list(Kind::Mechanism, "", &s.mechanisms, |x| x.id.clone());
            for (source, entry) in &s.parts {
                f.put(Key::new(Kind::Failure, "", source), take_apart(Kind::Failure, json_of(entry), &[]));
            }
        }
        if let Some(s) = &p.simulation {
            f.put(Key::new(Kind::Simulation, "", ""), take_apart(Kind::Simulation, json_of(s), &[]));
        }
        for (id, s) in &p.symbols {
            f.put(Key::new(Kind::Symbol, "", id), Facets(vec![("drawing".into(), Value::Object(json_of(s)))]));
        }
        for (id, x) in &p.footprints {
            f.put(Key::new(Kind::Footprint, "", id), Facets(vec![("drawing".into(), Value::Object(json_of(x)))]));
        }
        f
    }

    fn all<T: DeserializeOwned>(&self, kind: Kind, scope: &str) -> Result<Vec<T>, String> {
        let one = |(key, facets): (&Key, &Facets)| {
            let mut item = put_together(kind, facets);
            if kind != Kind::Component {
                item.insert("id".into(), json!(key.id));
            }
            serde_json::from_value(Value::Object(item)).map_err(|e| format!("{}: {e}", key.name()))
        };
        self.of_kind(kind, scope).map(one).collect()
    }

    fn build_board(&self, id: &str) -> Result<Option<Board>, String> {
        let Some(facets) = self.get(&Key::new(Kind::Board, id, "")) else { return Ok(None) };
        let mut b: Board = serde_json::from_value(Value::Object(put_together(Kind::Board, facets))).map_err(|e| format!("layout '{id}': {e}"))?;
        b.components = self.all(Kind::Component, id)?;
        b.tracks = self.all(Kind::Track, id)?;
        b.vias = self.all(Kind::Via, id)?;
        b.zones = self.all(Kind::Zone, id)?;
        b.keepouts = self.all(Kind::Keepout, id)?;
        b.drawings = self.all(Kind::Drawing, id)?;
        Ok(Some(b))
    }

    /// Put the items together again to a project.
    pub fn build(&self) -> Result<Project, String> {
        let head = self.get(&Key::new(Kind::Project, "", "")).map(|f| put_together(Kind::Project, f)).unwrap_or_default();
        let text = |k: &str| head.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let mut p = Project::new(&text("name"));
        p.root = text("root");
        p.meta = head.get("meta").cloned().map(serde_json::from_value).transpose().map_err(|e| e.to_string())?.unwrap_or_default();
        p.sheets.clear();
        for (key, facets) in self.of_kind(Kind::Sheet, "") {
            p.sheets.push(Sheet {
                id: key.id.clone(),
                name: facets.text("name", "name").into(),
                parts: self.all(Kind::Part, &key.id)?,
                wires: self.all(Kind::Wire, &key.id)?,
                labels: self.all(Kind::Label, &key.id)?,
                blocks: self.all(Kind::Block, &key.id)?,
                flags: self.all(Kind::Flag, &key.id)?,
                texts: self.all(Kind::Text, &key.id)?,
                drawings: self.all(Kind::SheetDrawing, &key.id)?,
            });
        }
        p.board = self.build_board("")?;
        for key in self.order.iter().filter(|k| k.kind == Kind::Board && !k.scope.is_empty()) {
            p.layouts.extend(self.build_board(&key.scope)?.map(|board| Layout { id: key.scope.clone(), board }));
        }
        p.configurations = self.all(Kind::Configuration, "")?;
        if let Some(facets) = self.get(&Key::new(Kind::Safety, "", "")) {
            let mut s: Safety = serde_json::from_value(Value::Object(put_together(Kind::Safety, facets))).map_err(|e| e.to_string())?;
            s.goals = self.all(Kind::Goal, "")?;
            s.mechanisms = self.all(Kind::Mechanism, "")?;
            for (key, facets) in self.of_kind(Kind::Failure, "") {
                s.parts.insert(key.id.clone(), serde_json::from_value(Value::Object(put_together(Kind::Failure, facets))).map_err(|e| format!("{}: {e}", key.name()))?);
            }
            p.safety = Some(s);
        }
        if let Some(facets) = self.get(&Key::new(Kind::Simulation, "", "")) {
            p.simulation = Some(serde_json::from_value(Value::Object(put_together(Kind::Simulation, facets))).map_err(|e| format!("simulation: {e}"))?);
        }
        for key in &self.order {
            let Some(facets) = self.get(key) else { continue };
            let drawing = || facets.get("drawing").cloned().unwrap_or_default();
            match key.kind {
                Kind::Ref => drop(p.instance_refs.entry(key.scope.clone()).or_default().insert(key.id.clone(), facets.get("ref").and_then(Value::as_str).unwrap_or("").into())),
                Kind::Symbol => drop(p.symbols.insert(key.id.clone(), serde_json::from_value(drawing()).map_err(|e| e.to_string())?)),
                Kind::Footprint => drop(p.footprints.insert(key.id.clone(), serde_json::from_value(drawing()).map_err(|e| e.to_string())?)),
                _ => {}
            }
        }
        Ok(p)
    }
}
