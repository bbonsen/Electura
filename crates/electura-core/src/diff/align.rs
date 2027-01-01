//! Bringing copies of a project to the same terms before they are compared.
//!
//! Two people who add something to copies of the same project give it the same id and, as often as
//! not, the same reference number: both count on from where the project was. And a net without a name
//! is called after one of its pins, so its name changes when something else does. None of that is a
//! difference somebody made. [`tidy`], [`separate`] and [`Nets`] take it out of the way.

use super::items::component_id;
use crate::board::free_reference;
use crate::model::*;
use crate::netlist::{analyze, Analysis};
use crate::safety::{Safety, SafetyGoal, SafetyMechanism};
use crate::simulation::Simulation;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The number of the bottom layer while boards are compared, however many layers they have.
const BOTTOM: usize = 1000;

fn boards(p: &mut Project) -> impl Iterator<Item = (String, &mut Board)> {
    p.board.iter_mut().map(|b| (String::new(), b)).chain(p.layouts.iter_mut().map(|l| (l.id.clone(), &mut l.board)))
}

fn text<T: Serialize>(x: &T) -> String {
    serde_json::to_string(x).unwrap_or_default()
}

/// Give items without an id, or with one that is taken, an id made from what they are: the same in
/// every copy as long as nobody changed them. In letters, so that nobody counts on from it.
fn give_ids<T: Serialize>(list: &mut [T], mut id: impl FnMut(&mut T) -> &mut String, taken: &mut HashSet<String>) {
    for x in list {
        let own = id(x).clone();
        if !own.is_empty() && taken.insert(own.clone()) {
            continue;
        }
        let mut hash = text(x).bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let new = loop {
            let mut left = hash;
            let letters: String = (0..10).map(|_| (char::from(b'a' + (left % 26) as u8), left /= 26).0).collect();
            if taken.insert(letters.clone()) {
                break letters;
            }
            hash = hash.wrapping_add(1);
        };
        *id(x) = new;
    }
}

/// See to it that every item can be told from the others: an id of its own, and for a component where
/// it comes from.
pub fn tidy(p: &mut Project) {
    for s in &mut p.sheets {
        let mut taken = HashSet::new();
        give_ids(&mut s.parts, |x| &mut x.id, &mut taken);
        give_ids(&mut s.blocks, |x| &mut x.id, &mut taken);
        give_ids(&mut s.labels, |x| &mut x.id, &mut taken);
        give_ids(&mut s.wires, |x| &mut x.id, &mut taken);
        give_ids(&mut s.flags, |x| &mut x.id, &mut taken);
        give_ids(&mut s.texts, |x| &mut x.id, &mut taken);
        give_ids(&mut s.drawings, |x| &mut x.id, &mut taken);
    }
    if p.board.is_none() && p.layouts.is_empty() {
        return;
    }
    let first: HashMap<String, String> = crate::netlist::netlist(p).components.iter().flat_map(|c| {
        let sources = c.sources();
        let first = sources[0].clone();
        sources.into_iter().map(move |s| (s, first.clone())).chain([(format!("={}", c.reference), c.sources()[0].clone())]).collect::<Vec<_>>()
    }).collect();
    for (_, b) in boards(p) {
        let mut taken = HashSet::new();
        for c in b.components.iter_mut().filter(|c| !c.free) {
            if let Some(s) = first.get(&component_id(c)) {
                c.source = s.clone();
            }
        }
        // A second component from the same part, or of the same name, gets a name of its own.
        let mut names: BTreeSet<String> = b.components.iter().map(|c| c.reference.clone()).collect();
        for c in &mut b.components {
            if !taken.insert(component_id(c)) {
                c.source.clear();
                c.reference = free_reference(&c.reference, &names);
                names.insert(c.reference.clone());
                taken.insert(component_id(c));
            }
        }
        let mut taken = HashSet::new();
        give_ids(&mut b.tracks, |x| &mut x.id, &mut taken);
        give_ids(&mut b.vias, |x| &mut x.id, &mut taken);
        give_ids(&mut b.zones, |x| &mut x.id, &mut taken);
        give_ids(&mut b.keepouts, |x| &mut x.id, &mut taken);
        give_ids(&mut b.drawings, |x| &mut x.id, &mut taken);
    }
}

// ---------------------------------------------------------------------------------------------
// Ids

/// Every id in a project, with what has it: for telling whether the other copy means the same thing.
fn ids(p: &Project) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = p.sheets.iter().flat_map(|s| ids_on(s).into_iter().chain([(s.id.clone(), text(s))])).collect();
    out.extend(p.layouts.iter().map(|x| (x.id.clone(), text(x))));
    out.extend(p.configurations.iter().map(|x| (x.id.clone(), text(x))));
    if let Some(s) = &p.safety {
        out.extend(s.goals.iter().map(|x| (x.id.clone(), text(x))));
        out.extend(s.mechanisms.iter().map(|x| (x.id.clone(), text(x))));
    }
    if let Some(s) = &p.simulation {
        out.extend(s.sources.iter().map(|x| (x.id.clone(), text(x))));
        out.extend(s.probes.iter().map(|x| (x.id.clone(), text(x))));
    }
    out
}

fn ids_on(s: &Sheet) -> HashMap<String, String> {
    let mut out = HashMap::new();
    out.extend(s.parts.iter().map(|x| (x.id.clone(), s.id.clone() + &text(x))));
    out.extend(s.blocks.iter().map(|x| (x.id.clone(), s.id.clone() + &text(x))));
    out.extend(s.labels.iter().map(|x| (x.id.clone(), s.id.clone() + &text(x))));
    out.extend(s.wires.iter().map(|x| (x.id.clone(), s.id.clone() + &text(x))));
    out.extend(s.flags.iter().map(|x| (x.id.clone(), s.id.clone() + &text(x))));
    out.extend(s.texts.iter().map(|x| (x.id.clone(), s.id.clone() + &text(x))));
    out.extend(s.drawings.iter().map(|x| (x.id.clone(), s.id.clone() + &text(x))));
    out
}

fn board_ids(b: &Board) -> HashMap<String, String> {
    let mut out = HashMap::new();
    out.extend(b.tracks.iter().map(|x| (x.id.clone(), text(x))));
    out.extend(b.vias.iter().map(|x| (x.id.clone(), text(x))));
    out.extend(b.zones.iter().map(|x| (x.id.clone(), text(x))));
    out.extend(b.keepouts.iter().map(|x| (x.id.clone(), text(x))));
    out.extend(b.drawings.iter().map(|x| (x.id.clone(), text(x))));
    out
}

/// Hands out ids nobody has.
struct Fresh(u64);

impl Fresh {
    fn learn<'a>(&mut self, ids: impl Iterator<Item = &'a String>) {
        for id in ids {
            let digits = id.len() - id.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            // Numbers this long were not counted up to.
            if (1..=12).contains(&digits) {
                self.0 = self.0.max(id[id.len() - digits..].parse().unwrap_or(0));
            }
        }
    }
    fn like(&mut self, id: &str) -> String {
        self.0 += 1;
        format!("{}{}", id.trim_end_matches(|c: char| c.is_ascii_digit()), self.0)
    }
    /// New ids for what is new in `theirs` and shares its id with something else that is new in `mine`.
    fn clashes(&mut self, base: &HashMap<String, String>, mine: &HashMap<String, String>, theirs: &HashMap<String, String>) -> HashMap<String, String> {
        let mut out: Vec<&String> = theirs.keys().filter(|id| !base.contains_key(*id) && mine.get(*id).is_some_and(|m| *m != theirs[*id])).collect();
        out.sort_by(|a, b| crate::netlist::natural_cmp(a, b));
        out.into_iter().map(|id| (id.clone(), self.like(id))).collect()
    }
}

fn swap(id: &mut String, renamed: &HashMap<String, String>) {
    if let Some(new) = renamed.get(id) {
        *id = new.clone();
    }
}

fn swap_path(path: &str, renamed: &HashMap<String, String>) -> String {
    path.split('/').map(|b| renamed.get(b).map_or(b, String::as_str)).collect::<Vec<_>>().join("/")
}

fn swap_source(source: &str, renamed: &HashMap<String, String>) -> String {
    match source.split_once('|') {
        Some((path, part)) => format!("{}|{}", swap_path(path, renamed), renamed.get(part).map_or(part, String::as_str)),
        None => source.into(),
    }
}

/// Give what is new in `theirs` other ids where `mine` has something else that is new under the same
/// one. Whatever refers to them follows.
pub fn separate(base: &Project, mine: &Project, theirs: &mut Project) {
    let mut fresh = Fresh(0);
    for p in [base, mine, theirs] {
        fresh.learn(ids(p).keys());
        for b in p.board.iter().chain(p.layouts.iter().map(|l| &l.board)) {
            fresh.learn(board_ids(b).keys());
        }
    }
    let mut renamed = fresh.clashes(&ids(base), &ids(mine), &ids(theirs));
    // Where both drew on, two wires that happen to be alike are still two: each belongs to what its
    // own copy added there.
    for s in &theirs.sheets {
        // In a sheet that is another one, everything is something else.
        if renamed.contains_key(&s.id) {
            let mut inside = ids_on(s).into_keys().collect::<Vec<_>>();
            inside.sort_by(|a, b| crate::netlist::natural_cmp(a, b));
            for id in inside {
                renamed.entry(id.clone()).or_insert_with(|| fresh.like(&id));
            }
            continue;
        }
        let (Some(old), Some(own)) = (base.sheet(&s.id), mine.sheet(&s.id)) else { continue };
        let new = s.parts.iter().map(|x| &x.id).chain(s.labels.iter().map(|x| &x.id)).chain(s.blocks.iter().map(|x| &x.id));
        if !new.into_iter().any(|id| renamed.contains_key(id)) {
            continue;
        }
        let wires = s.wires.iter().filter(|w| own.wires.contains(w) && !old.wires.iter().any(|o| o.id == w.id)).map(|w| &w.id);
        let flags = s.flags.iter().filter(|w| own.flags.contains(w) && !old.flags.iter().any(|o| o.id == w.id)).map(|w| &w.id);
        for id in wires.chain(flags).collect::<Vec<_>>() {
            renamed.entry(id.clone()).or_insert_with(|| fresh.like(id));
        }
    }
    swap(&mut theirs.root, &renamed);
    for s in &mut theirs.sheets {
        swap(&mut s.id, &renamed);
        s.parts.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        s.wires.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        s.labels.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        s.flags.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        s.texts.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        s.drawings.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        for b in &mut s.blocks {
            swap(&mut b.id, &renamed);
            swap(&mut b.sheet, &renamed);
        }
    }
    let source = |s: &str| swap_source(s, &renamed);
    theirs.instance_refs = std::mem::take(&mut theirs.instance_refs)
        .into_iter()
        .map(|(path, refs)| (swap_path(&path, &renamed), refs.into_iter().map(|(part, r)| (renamed.get(&part).cloned().unwrap_or(part), r)).collect()))
        .collect();
    for (_, b) in boards(theirs) {
        b.components.iter_mut().for_each(|c| c.source = source(&c.source));
        b.omitted.iter_mut().for_each(|s| *s = source(s));
    }
    theirs.layouts.iter_mut().for_each(|l| swap(&mut l.id, &renamed));
    for c in &mut theirs.configurations {
        swap(&mut c.id, &renamed);
        c.layout.iter_mut().for_each(|l| swap(l, &renamed));
        c.fitted = std::mem::take(&mut c.fitted).into_iter().map(|(s, f)| (source(&s), f)).collect();
        for kept in c.foreign.values_mut() {
            *kept = std::mem::take(kept).into_iter().map(|(s, t)| (source(&s), t)).collect();
        }
    }
    if let Some(s) = &mut theirs.safety {
        separate_safety(s, &renamed);
    }
    if let Some(s) = &mut theirs.simulation {
        separate_simulation(s, &renamed);
    }
    let layouts = |p: &Project| -> BTreeMap<String, HashMap<String, String>> {
        p.board.iter().map(|b| (String::new(), board_ids(b))).chain(p.layouts.iter().map(|l| (l.id.clone(), board_ids(&l.board)))).collect()
    };
    let (old, own) = (layouts(base), layouts(mine));
    let none = HashMap::new();
    for (id, b) in boards(theirs) {
        let renamed = fresh.clashes(old.get(&id).unwrap_or(&none), own.get(&id).unwrap_or(&none), &board_ids(b));
        b.tracks.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        b.vias.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        b.zones.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        b.keepouts.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        b.drawings.iter_mut().for_each(|x| swap(&mut x.id, &renamed));
        // What is on the board only has nothing but its name to go by.
        separate_free(board_of(base, &id), board_of(mine, &id), b);
    }
}

fn separate_safety(s: &mut Safety, renamed: &HashMap<String, String>) {
    s.goals.iter_mut().for_each(|g: &mut SafetyGoal| swap(&mut g.id, renamed));
    s.mechanisms.iter_mut().for_each(|m: &mut SafetyMechanism| swap(&mut m.id, renamed));
    s.parts = std::mem::take(&mut s.parts).into_iter().map(|(k, v)| (swap_source(&k, renamed), v)).collect();
    for mode in s.parts.values_mut().flat_map(|p| &mut p.modes) {
        for e in mode.effects.values_mut() {
            e.mechanism.iter_mut().for_each(|m| swap(m, renamed));
            e.reported_by.iter_mut().for_each(|m| swap(m, renamed));
        }
        mode.effects = std::mem::take(&mut mode.effects).into_iter().map(|(mut g, e)| { swap(&mut g, renamed); (g, e) }).collect();
    }
}

fn separate_simulation(s: &mut Simulation, renamed: &HashMap<String, String>) {
    // `<path>|<part>|<pin>`: the pin has its number from the symbol and keeps it.
    let pin = |at: &mut String| {
        if let Some((part, number)) = at.rsplit_once('|') {
            *at = format!("{}|{number}", swap_source(part, renamed));
        }
    };
    for x in &mut s.sources {
        swap(&mut x.id, renamed);
        pin(&mut x.at);
        x.to.iter_mut().for_each(pin);
    }
    for x in &mut s.probes {
        swap(&mut x.id, renamed);
        pin(&mut x.at);
        x.to.iter_mut().for_each(pin);
    }
    if let Some(f) = &mut s.run.frequency {
        swap(&mut f.input, renamed);
    }
    if let Some(w) = &mut s.run.sweep {
        w.what = swap_source(&w.what, renamed);
        swap(&mut w.what, renamed);
    }
}

pub fn board_of<'a>(p: &'a Project, layout: &str) -> Option<&'a Board> {
    if layout.is_empty() { p.board.as_ref() } else { p.layouts.iter().find(|l| l.id == layout).map(|l| &l.board) }
}

fn separate_free(base: Option<&Board>, mine: Option<&Board>, theirs: &mut Board) {
    let Some(mine) = mine else { return };
    let has = |b: &Board, r: &str| b.components.iter().any(|c| c.reference == r);
    let mut taken: BTreeSet<String> = mine.components.iter().chain(&theirs.components).map(|c| c.reference.clone()).collect();
    for c in theirs.components.iter_mut().filter(|c| c.free) {
        let clash = mine.components.iter().any(|m| m.reference == c.reference && m != c) && !base.is_some_and(|b| has(b, &c.reference));
        if clash {
            c.reference = free_reference(&c.reference, &taken);
            taken.insert(c.reference.clone());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Layers

fn each_layer(b: &mut Board, change: impl Fn(usize) -> usize) {
    b.tracks.iter_mut().for_each(|t| t.layer = change(t.layer));
    b.zones.iter_mut().for_each(|z| z.layer = change(z.layer));
    b.keepouts.iter_mut().flat_map(|k| &mut k.layers).for_each(|l| *l = change(*l));
    for v in &mut b.vias {
        (v.from, v.to) = (change(v.from), change(v.to));
    }
}

/// Count the bottom layer as the same one, whatever number it has, so that adding inner layers is not
/// a change to everything on the bottom. [`number_layers`] is the way back.
pub fn name_bottom(p: &mut Project) {
    for (_, b) in boards(p) {
        let bottom = crate::board::bottom_layer(b);
        each_layer(b, |l| if l == bottom && l > 0 { BOTTOM } else { l });
    }
}

/// Give the bottom layer its number again. When one copy took inner layers away and the other used
/// them, they are there again: returns the names of those layouts.
pub fn number_layers(p: &mut Project, others: [&Project; 2]) -> Vec<String> {
    let mut back = Vec::new();
    for (id, b) in boards(p) {
        let inner = b.tracks.iter().map(|t| t.layer).chain(b.zones.iter().map(|z| z.layer)).filter(|l| *l < BOTTOM).max().unwrap_or(0);
        if inner > 0 && inner + 1 >= b.stackup.copper.len() {
            let more = others.iter().filter_map(|o| board_of(o, &id)).max_by_key(|o| o.stackup.copper.len());
            if let Some(o) = more.filter(|o| o.stackup.copper.len() > b.stackup.copper.len()) {
                b.stackup.copper = o.stackup.copper.clone();
                back.push(id);
            }
        }
        let bottom = crate::board::bottom_layer(b);
        each_layer(b, |l| if l == BOTTOM { bottom } else { l });
    }
    back
}

// ---------------------------------------------------------------------------------------------
// Nets

/// A pin of the design whatever its component is called: where the part is, and the pin's number.
pub type PinId = (String, String);

pub struct Nets {
    pub analysis: Analysis,
    /// The pins of each net, power symbols included.
    pub pins: Vec<Vec<PinId>>,
    pub of_pin: HashMap<PinId, usize>,
}

impl Nets {
    pub fn of(p: &Project) -> Nets {
        let analysis = analyze(p);
        let mut pins = vec![Vec::new(); analysis.netlist.nets.len()];
        let mut of_pin = HashMap::new();
        for f in &analysis.pins {
            let id = (format!("{}|{}", f.path, f.part), f.number.clone());
            if let Some(list) = pins.get_mut(f.net) {
                list.push(id.clone());
                of_pin.insert(id, f.net);
            }
        }
        Nets { analysis, pins, of_pin }
    }

    pub fn name(&self, i: usize) -> &str {
        self.analysis.netlist.nets.get(i).map_or("", |n| &n.name)
    }

    /// The net here that has most of the pins of a net there; one of the same name when in doubt.
    fn best(&self, from: &Nets, net: usize) -> Option<usize> {
        let mut count: BTreeMap<usize, usize> = BTreeMap::new();
        for pin in &from.pins[net] {
            if let Some(n) = self.of_pin.get(pin) {
                *count.entry(*n).or_default() += 2;
            }
        }
        let name = from.name(net);
        if let Some(same) = self.analysis.netlist.nets.iter().position(|n| n.name == name) {
            if count.is_empty() || count.contains_key(&same) {
                *count.entry(same).or_default() += 1;
            }
        }
        count.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|(n, _)| n)
    }

    /// What the nets here are called in `other`, for each that is the same net there.
    pub fn names_in(&self, other: &Nets) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for i in 0..self.pins.len() {
            let Some(there) = other.best(self, i) else { continue };
            if self.best(other, there) == Some(i) {
                out.insert(self.name(i).to_string(), other.name(there).to_string());
            }
        }
        out
    }

    /// What the nets here have become in `other`: also those that are only part of a net there.
    pub fn followed_to(&self, other: &Nets) -> BTreeMap<String, String> {
        (0..self.pins.len()).filter_map(|i| Some((self.name(i).to_string(), other.name(other.best(self, i)?).to_string()))).collect()
    }
}

/// Change the names of nets on every board of a project.
pub fn rename_nets(p: &mut Project, change: &impl Fn(&str) -> Option<String>) {
    for (_, b) in boards(p) {
        let nets = b.tracks.iter_mut().map(|t| &mut t.net).chain(b.vias.iter_mut().map(|v| &mut v.net)).chain(b.zones.iter_mut().map(|z| &mut z.net));
        let rules = b.rules.classes.values_mut().flat_map(|c| &mut c.nets);
        let rules = rules.chain(b.rules.pairs.iter_mut().flat_map(|p| &mut p.nets)).chain(b.rules.lengths.iter_mut().flat_map(|l| &mut l.nets));
        for net in nets.chain(rules) {
            if let Some(new) = change(net) {
                *net = new;
            }
        }
    }
}
