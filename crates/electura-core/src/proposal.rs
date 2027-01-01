//! Changes to a design that a person decides about.
//!
//! Whatever changes a design on its own account (placement, routing, the assistant, back annotation)
//! returns a [`Proposal`]: the project as it would become, and the list of changes that lead there.
//! [`apply`] takes over all of them or some.
//!
//! ## Items
//!
//! A change names the things it touches by key. Only what is named is taken over, so every
//! difference between the two projects has to be in the `items` of a change; [`between`] makes such
//! a list. Those on the board are the selection keys of the interface:
//!
//! | Key | Item |
//! |---|---|
//! | `c:<ref>` `t:<id>` `v:<id>` `z:<id>` `k:<id>` `d:<id>` | component, track, via, zone, keep-out, drawing |
//! | `outline` `cutouts` `stackup` `rules` | that part of the board |
//! | `board-name` `omitted` | name of the layout, components it leaves out |
//! | `layout:<id>` `config:<id>` | a further layout, a configuration, each as a whole |
//! | `board` | the board as a whole, where there was none or will be none |
//! | `s:<sheet id>/<item id>` | part, wire, label, block, flag, text or drawing on a sheet |
//! | `sheet:<id>` | the name of a sheet, or the whole sheet where it is new or removed |
//! | `sym:<id>` `fp:<id>` | an embedded symbol or footprint |
//! | `name` `root` `refs` `meta` | project name, top sheet, references per instance, project facts |
//! | `simulation` | sources, probes, models and settings of the simulation, as a whole |
//!
//! Embedded symbols, footprints and pictures that a change needs come along without being named.

use crate::model::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    /// What was done, in a few words: "Place 12 components".
    pub title: String,
    /// What it brings and what is left to do, in a sentence or two.
    #[serde(default)]
    pub summary: String,
    /// The project with every change in it.
    pub project: Project,
    pub changes: Vec<Change>,
}

/// The smallest thing that can be accepted or refused.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: String,
    /// `add`, `change` or `remove`, or a more telling word such as `move` or `route`.
    pub kind: String,
    /// The change in plain words: "Move C4 to U1 pin 8".
    pub text: String,
    /// Keys of the items it touches, see the module description.
    pub items: Vec<String>,
}

/// The project after [`apply`].
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub project: Project,
    /// Ids of accepted changes left out because their items have been edited since.
    pub skipped: Vec<String>,
}

/// `project` with the accepted changes of a proposal; `accept: None` means all of them.
///
/// `base` is the project the proposal was made for. When given, a change is skipped if one of its
/// items is no longer what it was then, so that later work is never overwritten.
pub fn apply(project: &Project, proposal: &Proposal, accept: Option<&[String]>, base: Option<&Project>) -> Result<Applied, String> {
    if let Some(id) = accept.into_iter().flatten().find(|id| !proposal.changes.iter().any(|c| c.id == **id)) {
        return Err(format!("the proposal has no change '{id}'"));
    }
    let mut out = project.clone();
    let mut skipped = Vec::new();
    for change in proposal.changes.iter().filter(|c| accept.is_none_or(|a| a.contains(&c.id))) {
        let keys = change.items.iter().map(|k| Key::parse(k).ok_or_else(|| format!("change '{}' names an unknown item '{k}'", change.id)));
        let keys = keys.collect::<Result<Vec<Key>, String>>()?;
        let edited = |k: &Key| base.is_some_and(|b| k.get(project) != k.get(b) && k.get(project) != k.get(&proposal.project));
        if keys.iter().any(edited) {
            skipped.push(change.id.clone());
            continue;
        }
        for key in &keys {
            key.take(&mut out, &proposal.project);
        }
    }
    embed(&mut out, &proposal.project);
    Ok(Applied { project: out, skipped })
}

/// A proposal that turns `before` into `after`, with one change for every item that differs.
pub fn between(title: &str, summary: &str, before: &Project, after: Project) -> Proposal {
    let mut keys = keys_of(before);
    let known: BTreeSet<Key> = keys.iter().cloned().collect();
    keys.extend(keys_of(&after).into_iter().filter(|k| !known.contains(k)));
    let mut changes = Vec::new();
    for key in keys {
        // A sheet or board that is new or gone is one change, not one per item on it.
        if key.parent().is_some_and(|p| p.get(before).is_none() || p.get(&after).is_none()) {
            continue;
        }
        let (old, new) = (key.get(before), key.get(&after));
        if old == new {
            continue;
        }
        let (kind, verb) = match (&old, &new) {
            (None, _) => ("add", "Add"),
            (_, None) => ("remove", "Remove"),
            _ => ("change", "Change"),
        };
        let name = key.describe(if new.is_some() { &after } else { before });
        changes.push(Change { id: key.to_string(), kind: kind.into(), text: format!("{verb} {name}"), items: vec![key.to_string()] });
    }
    Proposal { title: title.into(), summary: summary.into(), project: after, changes }
}

// ---------------------------------------------------------------------------------------------
// Items

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Name,
    Root,
    Refs,
    Meta,
    Simulation,
    Symbol(Id),
    Footprint(Id),
    Sheet(Id),
    /// Sheet id, item id.
    Item(Id, Id),
    Board,
    Outline,
    Cutouts,
    Stackup,
    Rules,
    BoardName,
    Omitted,
    Component(String),
    Track(Id),
    Via(Id),
    Zone(Id),
    Keepout(Id),
    Drawing(Id),
    Layout(Id),
    Configuration(Id),
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Key::Name => f.write_str("name"),
            Key::Root => f.write_str("root"),
            Key::Refs => f.write_str("refs"),
            Key::Meta => f.write_str("meta"),
            Key::Simulation => f.write_str("simulation"),
            Key::Board => f.write_str("board"),
            Key::Outline => f.write_str("outline"),
            Key::Cutouts => f.write_str("cutouts"),
            Key::Stackup => f.write_str("stackup"),
            Key::Rules => f.write_str("rules"),
            Key::BoardName => f.write_str("board-name"),
            Key::Omitted => f.write_str("omitted"),
            Key::Symbol(id) => write!(f, "sym:{id}"),
            Key::Footprint(id) => write!(f, "fp:{id}"),
            Key::Sheet(id) => write!(f, "sheet:{id}"),
            Key::Item(sheet, id) => write!(f, "s:{sheet}/{id}"),
            Key::Component(r) => write!(f, "c:{r}"),
            Key::Track(id) => write!(f, "t:{id}"),
            Key::Via(id) => write!(f, "v:{id}"),
            Key::Zone(id) => write!(f, "z:{id}"),
            Key::Keepout(id) => write!(f, "k:{id}"),
            Key::Drawing(id) => write!(f, "d:{id}"),
            Key::Layout(id) => write!(f, "layout:{id}"),
            Key::Configuration(id) => write!(f, "config:{id}"),
        }
    }
}

/// Put `theirs`' version of one list entry into `mine`: replaced in its place, added or removed.
fn take<T: Clone>(mine: &mut Vec<T>, theirs: &[T], same: impl Fn(&T) -> bool) {
    let at = mine.iter().position(&same);
    match (at, theirs.iter().find(|t| same(t))) {
        (Some(i), Some(new)) => mine[i] = new.clone(),
        (Some(i), None) => drop(mine.remove(i)),
        (None, Some(new)) => mine.push(new.clone()),
        (None, None) => {}
    }
}

fn take_entry<T: Clone>(mine: &mut BTreeMap<String, T>, theirs: &BTreeMap<String, T>, id: &str) {
    match theirs.get(id) {
        Some(new) => drop(mine.insert(id.to_string(), new.clone())),
        None => drop(mine.remove(id)),
    }
}

impl Key {
    fn parse(s: &str) -> Option<Key> {
        let Some((kind, id)) = s.split_once(':') else {
            return Some(match s {
                "name" => Key::Name,
                "root" => Key::Root,
                "refs" => Key::Refs,
                "meta" => Key::Meta,
                "simulation" => Key::Simulation,
                "board" => Key::Board,
                "outline" => Key::Outline,
                "cutouts" => Key::Cutouts,
                "stackup" => Key::Stackup,
                "rules" => Key::Rules,
                "board-name" => Key::BoardName,
                "omitted" => Key::Omitted,
                _ => return None,
            });
        };
        let id = id.to_string();
        Some(match kind {
            "sym" => Key::Symbol(id),
            "fp" => Key::Footprint(id),
            "sheet" => Key::Sheet(id),
            "s" => id.split_once('/').map(|(sheet, item)| Key::Item(sheet.into(), item.into()))?,
            "c" => Key::Component(id),
            "t" => Key::Track(id),
            "v" => Key::Via(id),
            "z" => Key::Zone(id),
            "k" => Key::Keepout(id),
            "d" => Key::Drawing(id),
            "layout" => Key::Layout(id),
            "config" => Key::Configuration(id),
            _ => return None,
        })
    }

    /// The item this one is part of and comes and goes with.
    fn parent(&self) -> Option<Key> {
        match self {
            Key::Item(sheet, _) => Some(Key::Sheet(sheet.clone())),
            Key::Outline | Key::Cutouts | Key::Stackup | Key::Rules | Key::BoardName | Key::Omitted => Some(Key::Board),
            Key::Component(_) | Key::Track(_) | Key::Via(_) | Key::Zone(_) | Key::Keepout(_) | Key::Drawing(_) => Some(Key::Board),
            _ => None,
        }
    }

    /// The item as JSON, for comparing; `None` when the project does not have it.
    fn get(&self, p: &Project) -> Option<Value> {
        fn of<T: Serialize>(v: Option<&T>) -> Option<Value> {
            v.map(|v| serde_json::to_value(v).unwrap_or_default())
        }
        let board = p.board.as_ref();
        match self {
            Key::Name => of(Some(&p.name)),
            Key::Root => of(Some(&p.root)),
            Key::Refs => of(Some(&p.instance_refs)),
            Key::Meta => of(Some(&p.meta)),
            Key::Simulation => of(p.simulation.as_ref()),
            Key::Symbol(id) => of(p.symbols.get(id)),
            Key::Footprint(id) => of(p.footprints.get(id)),
            Key::Sheet(id) => p.sheet(id).map(|s| json!(s.name)),
            Key::Item(sheet, id) => {
                let s = p.sheet(sheet)?;
                of(s.parts.iter().find(|x| x.id == *id))
                    .or_else(|| of(s.wires.iter().find(|x| x.id == *id)))
                    .or_else(|| of(s.labels.iter().find(|x| x.id == *id)))
                    .or_else(|| of(s.blocks.iter().find(|x| x.id == *id)))
                    .or_else(|| of(s.flags.iter().find(|x| x.id == *id)))
                    .or_else(|| of(s.texts.iter().find(|x| x.id == *id)))
                    .or_else(|| of(s.drawings.iter().find(|x| x.id == *id)))
            }
            Key::Board => board.map(|_| json!(true)),
            // The corners and arcs belong to the points they count.
            Key::Outline => of(board.map(|b| (&b.outline, &b.outline_shape)).as_ref()),
            Key::Cutouts => of(board.map(|b| (&b.cutouts, &b.cutout_shapes)).as_ref()),
            Key::Stackup => of(board.map(|b| &b.stackup)),
            Key::Rules => of(board.map(|b| &b.rules)),
            Key::BoardName => of(board.map(|b| &b.name)),
            Key::Omitted => of(board.map(|b| &b.omitted)),
            Key::Layout(id) => of(p.layouts.iter().find(|x| x.id == *id)),
            Key::Configuration(id) => of(p.configurations.iter().find(|x| x.id == *id)),
            Key::Component(r) => of(board?.components.iter().find(|x| x.reference == *r)),
            Key::Track(id) => of(board?.tracks.iter().find(|x| x.id == *id)),
            Key::Via(id) => of(board?.vias.iter().find(|x| x.id == *id)),
            Key::Zone(id) => of(board?.zones.iter().find(|x| x.id == *id)),
            Key::Keepout(id) => of(board?.keepouts.iter().find(|x| x.id == *id)),
            Key::Drawing(id) => of(board?.drawings.iter().find(|x| x.id == *id)),
        }
    }

    /// Make this item in `mine` what it is in `theirs`.
    fn take(&self, mine: &mut Project, theirs: &Project) {
        match self {
            Key::Name => mine.name = theirs.name.clone(),
            Key::Root => mine.root = theirs.root.clone(),
            Key::Refs => mine.instance_refs = theirs.instance_refs.clone(),
            Key::Meta => mine.meta = theirs.meta.clone(),
            Key::Simulation => mine.simulation = theirs.simulation.clone(),
            Key::Symbol(id) => take_entry(&mut mine.symbols, &theirs.symbols, id),
            Key::Footprint(id) => take_entry(&mut mine.footprints, &theirs.footprints, id),
            Key::Sheet(id) => match (mine.sheet_mut(id), theirs.sheet(id)) {
                (Some(m), Some(t)) => m.name = t.name.clone(),
                _ => take(&mut mine.sheets, &theirs.sheets, |s| s.id == *id),
            },
            Key::Item(sheet, id) => {
                let gone = Sheet::default();
                let t = theirs.sheet(sheet).unwrap_or(&gone);
                let Some(m) = mine.sheet_mut(sheet) else { return };
                take(&mut m.parts, &t.parts, |x| x.id == *id);
                take(&mut m.wires, &t.wires, |x| x.id == *id);
                take(&mut m.labels, &t.labels, |x| x.id == *id);
                take(&mut m.blocks, &t.blocks, |x| x.id == *id);
                take(&mut m.flags, &t.flags, |x| x.id == *id);
                take(&mut m.texts, &t.texts, |x| x.id == *id);
                take(&mut m.drawings, &t.drawings, |x| x.id == *id);
            }
            Key::Layout(id) => take(&mut mine.layouts, &theirs.layouts, |x| x.id == *id),
            Key::Configuration(id) => take(&mut mine.configurations, &theirs.configurations, |x| x.id == *id),
            Key::Board => match (&mine.board, &theirs.board) {
                (Some(_), Some(_)) => {}
                _ => mine.board = theirs.board.clone(),
            },
            _ => {
                let gone = Board::default();
                let t = theirs.board.as_ref().unwrap_or(&gone);
                let m = mine.board.get_or_insert_with(Board::default);
                match self {
                    Key::Outline => (m.outline, m.outline_shape) = (t.outline.clone(), t.outline_shape.clone()),
                    Key::Cutouts => (m.cutouts, m.cutout_shapes) = (t.cutouts.clone(), t.cutout_shapes.clone()),
                    Key::Stackup => m.stackup = t.stackup.clone(),
                    Key::Rules => m.rules = t.rules.clone(),
                    Key::BoardName => m.name = t.name.clone(),
                    Key::Omitted => m.omitted = t.omitted.clone(),
                    Key::Component(r) => take(&mut m.components, &t.components, |x| x.reference == *r),
                    Key::Track(id) => take(&mut m.tracks, &t.tracks, |x| x.id == *id),
                    Key::Via(id) => take(&mut m.vias, &t.vias, |x| x.id == *id),
                    Key::Zone(id) => take(&mut m.zones, &t.zones, |x| x.id == *id),
                    Key::Keepout(id) => take(&mut m.keepouts, &t.keepouts, |x| x.id == *id),
                    Key::Drawing(id) => take(&mut m.drawings, &t.drawings, |x| x.id == *id),
                    _ => {}
                }
            }
        }
    }

    /// The item in plain words, as it is in `p`.
    fn describe(&self, p: &Project) -> String {
        let on = |net: Option<&String>| net.filter(|n| !n.is_empty()).map_or(String::new(), |n| format!(" on {n}"));
        let board = p.board.as_ref();
        match self {
            Key::Name => format!("the project's name to {}", p.name),
            Key::Root => "the top sheet".into(),
            Key::Refs => "reference numbers of repeated sheets".into(),
            Key::Meta => "project settings".into(),
            Key::Simulation => "the simulation".into(),
            Key::Symbol(id) => format!("symbol {}", p.symbols.get(id).map_or(id, |s| &s.name)),
            Key::Footprint(id) => format!("footprint {}", p.footprints.get(id).map_or(id, |f| &f.name)),
            Key::Sheet(id) => format!("sheet {}", p.sheet(id).map_or(id, |s| &s.name)),
            Key::Item(sheet, id) => {
                let Some(s) = p.sheet(sheet) else { return id.clone() };
                let part = s.parts.iter().find(|x| x.id == *id).map(|x| format!("{} {}", x.reference, x.value).trim().to_string());
                let what = part
                    .or_else(|| s.wires.iter().find(|x| x.id == *id).map(|x| if x.bus { "a bus".into() } else { "a wire".into() }))
                    .or_else(|| s.labels.iter().find(|x| x.id == *id).map(|x| format!("label {}", x.text)))
                    .or_else(|| s.blocks.iter().find(|x| x.id == *id).map(|x| format!("block {}", x.name)))
                    .or_else(|| s.flags.iter().find(|x| x.id == *id).map(|_| "a no-connect flag".into()))
                    .or_else(|| s.drawings.iter().find(|x| x.id == *id).map(|x| x.name()))
                    .unwrap_or_else(|| "a note".into());
                format!("{what} on sheet {}", s.name)
            }
            Key::Board => "the board".into(),
            Key::Outline => "the board outline".into(),
            Key::Cutouts => "the cut-outs of the board".into(),
            Key::Stackup => "the layers of the board".into(),
            Key::Rules => "the design rules".into(),
            Key::BoardName => "the name of the layout".into(),
            Key::Omitted => "the components left out of the layout".into(),
            Key::Layout(id) => format!("layout {}", p.layouts.iter().find(|x| x.id == *id).and_then(|x| x.board.name.as_ref()).unwrap_or(id)),
            Key::Configuration(id) => format!("configuration {}", p.configurations.iter().find(|x| x.id == *id).map_or(id, |x| &x.name)),
            Key::Component(r) => format!("{r} on the board"),
            Key::Track(id) => format!("a track{}", on(board.and_then(|b| b.tracks.iter().find(|x| x.id == *id)).map(|x| &x.net))),
            Key::Via(id) => format!("a via{}", on(board.and_then(|b| b.vias.iter().find(|x| x.id == *id)).map(|x| &x.net))),
            Key::Zone(id) => format!("a copper zone{}", on(board.and_then(|b| b.zones.iter().find(|x| x.id == *id)).map(|x| &x.net))),
            Key::Keepout(_) => "a keep-out area".into(),
            Key::Drawing(_) => "a drawing on the board".into(),
        }
    }
}

/// The keys of everything in a project.
fn keys_of(p: &Project) -> Vec<Key> {
    let mut out = vec![Key::Name, Key::Root, Key::Meta, Key::Simulation];
    out.extend(p.symbols.keys().map(|id| Key::Symbol(id.clone())));
    out.extend(p.footprints.keys().map(|id| Key::Footprint(id.clone())));
    for s in &p.sheets {
        out.push(Key::Sheet(s.id.clone()));
        let ids = s.parts.iter().map(|x| &x.id).chain(s.wires.iter().map(|x| &x.id)).chain(s.labels.iter().map(|x| &x.id));
        let ids = ids.chain(s.blocks.iter().map(|x| &x.id)).chain(s.flags.iter().map(|x| &x.id)).chain(s.texts.iter().map(|x| &x.id)).chain(s.drawings.iter().map(|x| &x.id));
        out.extend(ids.map(|id| Key::Item(s.id.clone(), id.clone())));
    }
    out.push(Key::Refs);
    if let Some(b) = &p.board {
        out.extend([Key::Board, Key::BoardName, Key::Outline, Key::Cutouts, Key::Stackup, Key::Rules, Key::Omitted]);
        out.extend(b.components.iter().map(|x| Key::Component(x.reference.clone())));
        out.extend(b.tracks.iter().map(|x| Key::Track(x.id.clone())));
        out.extend(b.vias.iter().map(|x| Key::Via(x.id.clone())));
        out.extend(b.zones.iter().map(|x| Key::Zone(x.id.clone())));
        out.extend(b.keepouts.iter().map(|x| Key::Keepout(x.id.clone())));
        out.extend(b.drawings.iter().map(|x| Key::Drawing(x.id.clone())));
    }
    out.extend(p.layouts.iter().map(|x| Key::Layout(x.id.clone())));
    out.extend(p.configurations.iter().map(|x| Key::Configuration(x.id.clone())));
    out
}

/// Copy the symbols, footprints and pictures `mine` refers to but does not have.
fn embed(mine: &mut Project, theirs: &Project) {
    let mut footprints: Vec<String> = mine.board.iter().chain(mine.layouts.iter().map(|l| &l.board)).flat_map(|b| &b.components).map(|c| c.footprint.clone()).collect();
    for part in mine.sheets.iter().flat_map(|s| &s.parts) {
        footprints.extend(part.props.get("footprint").cloned());
        if let (false, Some(symbol)) = (mine.symbols.contains_key(&part.symbol), theirs.symbols.get(&part.symbol)) {
            mine.symbols.insert(part.symbol.clone(), symbol.clone());
        }
    }
    for id in footprints {
        if let (false, Some(fp)) = (mine.footprints.contains_key(&id), theirs.footprints.get(&id)) {
            mine.footprints.insert(id, fp.clone());
        }
    }
    let shown: Vec<String> = mine.pictures_shown().filter(|id| !mine.pictures.contains_key(*id)).map(String::from).collect();
    for id in shown {
        if let Some(picture) = theirs.pictures.get(&id) {
            mine.pictures.insert(id, picture.clone());
        }
    }
}
