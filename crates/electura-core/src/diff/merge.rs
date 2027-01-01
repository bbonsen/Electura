//! What changed between copies of a project, in groups a person can decide about, and the project
//! that follows from the decisions.
//!
//! An [`Atom`] is the smallest difference: a facet of an item, or an item as a whole that is there in
//! one copy only. Atoms that make no sense without each other are one [`Unit`]: a part and the wires
//! that moved with it, a sheet and what is on it, the tracks of one net on one layout.

use super::align::{self, Nets};
use super::items::{Facets, Flat, Key, Kind, SEP};
use super::words::{self, connections, differing, net_name, plural, say, Copy, Said, OWN};
use crate::board::free_reference;
use crate::model::{Block, Project, Sheet};
use crate::safety::Safety;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Mine,
    Theirs,
    Both,
}

#[derive(Clone, Debug)]
struct Atom {
    key: Key,
    /// `None`: the item as a whole is there in one copy only.
    facet: Option<String>,
    /// Who changed it.
    by: Side,
}

/// Something to draw: the list and id of an item, and the sheet or layout it is on.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub list: &'static str,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
}

/// A change, or several that belong together, to decide about at once.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Unit {
    pub id: String,
    /// Who made it. `both`: the same thing was changed in both copies, so somebody has to choose.
    pub by: Side,
    /// `add`, `remove` or `change`.
    pub kind: &'static str,
    pub place: Place,
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
    /// For `both`: what each copy did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mine: Option<Told>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<Told>,
    pub options: Vec<Side>,
    /// What the result has; nothing while the choice is open, and the result then is as `mine`.
    pub choice: Option<Side>,
    pub items: Vec<Item>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Place {
    pub kind: &'static str,
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Told {
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

impl From<Said> for Told {
    fn from(s: Said) -> Told {
        Told { text: s.text, details: s.details }
    }
}

struct Group {
    atoms: Vec<usize>,
    ask: bool,
    /// Taking both is possible: they changed different tracks of the same net.
    both: bool,
}

/// The copies on the same terms, and their differences.
pub struct Comparison {
    base: Option<Copy>,
    pub mine: Copy,
    pub theirs: Copy,
    atoms: Vec<Atom>,
    groups: Vec<Group>,
}

fn copy_of(mut p: Project, name: impl Fn(&Nets, &mut Project)) -> Copy {
    let nets = Nets::of(&p);
    name(&nets, &mut p);
    align::name_bottom(&mut p);
    Copy::new(p, nets)
}

/// Call the nets of another copy as `mine` does, and mark those it does not have.
fn as_mine<'a>(mine: &'a Nets, mark: char) -> impl Fn(&Nets, &mut Project) + 'a {
    move |nets, p| {
        let same = nets.names_in(mine);
        let known: HashSet<&str> = nets.analysis.netlist.nets.iter().map(|n| n.name.as_str()).collect();
        align::rename_nets(p, &|n| known.contains(n).then(|| same.get(n).cloned().unwrap_or_else(|| format!("{OWN}{mark}{n}"))));
    }
}

impl Comparison {
    /// The differences between `mine` and `theirs`. `base` is the version both come from. Without
    /// one nobody can tell who changed what, and every difference is a choice.
    pub fn new(base: Option<Project>, mut mine: Project, mut theirs: Project) -> Comparison {
        align::tidy(&mut mine);
        align::tidy(&mut theirs);
        let mut base = base;
        if let Some(b) = &mut base {
            align::tidy(b);
            align::separate(b, &mine, &mut theirs);
        }
        let mine = copy_of(mine, |_, _| {});
        let theirs = copy_of(theirs, as_mine(&mine.nets, 't'));
        let base = base.map(|b| copy_of(b, as_mine(&mine.nets, 'b')));
        let mut c = Comparison { base, mine, theirs, atoms: Vec::new(), groups: Vec::new() };
        c.find();
        c.group();
        c
    }

    fn keys(&self) -> Vec<Key> {
        let mut seen = HashSet::new();
        self.mine.flat.order.iter().chain(&self.theirs.flat.order).filter(|k| seen.insert(*k)).cloned().collect()
    }

    /// Who changed it, given the versions of one thing.
    fn by<T: PartialEq + ?Sized>(&self, base: Option<&T>, mine: Option<&T>, theirs: Option<&T>) -> Side {
        match self.base {
            Some(_) if mine == base => Side::Theirs,
            Some(_) if theirs == base => Side::Mine,
            _ => Side::Both,
        }
    }

    fn find(&mut self) {
        let mut atoms = Vec::new();
        for key in self.keys() {
            let (b, m, t) = (self.base.as_ref().and_then(|b| b.flat.get(&key)), self.mine.flat.get(&key), self.theirs.flat.get(&key));
            let (Some(mf), Some(tf)) = (m, t) else {
                // Symbols and footprints come and go with what uses them.
                if !matches!(key.kind, Kind::Symbol | Kind::Footprint) {
                    let by = self.by(b, m, t);
                    atoms.push(Atom { key, facet: None, by });
                }
                continue;
            };
            for facet in differing(mf, tf) {
                let by = self.by(b.and_then(|b| b.get(facet)), mf.get(facet), tf.get(facet));
                // A block grows with its connections: the result is as large as the larger one.
                if by == Side::Both && key.kind == Kind::Block && facet == "size" && self.base.is_some() {
                    continue;
                }
                atoms.push(Atom { key: key.clone(), facet: Some(facet.to_string()), by });
            }
        }
        self.atoms = atoms;
    }

    /// Whether an atom is about an item that is there in `mine` only (false: in `theirs` only).
    fn only_mine(&self, a: &Atom) -> bool {
        self.theirs.flat.get(&a.key).is_none()
    }

    fn group(&mut self) {
        let n = self.atoms.len();
        let mut uf = Uf((0..n).collect());
        let mut ask = vec![false; n];
        let whole: HashMap<Key, usize> = self.atoms.iter().enumerate().filter(|(_, a)| a.facet.is_none()).map(|(i, a)| (a.key.clone(), i)).collect();

        let parts: HashMap<String, usize> = whole.iter().filter(|(k, _)| k.kind == Kind::Part).map(|(k, i)| (k.id.clone(), *i)).collect();

        // A sheet, layout or part that comes or goes takes along what belongs to it. When the other
        // copy changed any of that, the question is about the whole.
        for i in 0..n {
            let key = self.atoms[i].key.clone();
            let owner = key.container().and_then(|c| whole.get(&c).copied());
            if let Some(o) = owner {
                if self.atoms[i].by != self.atoms[o].by {
                    ask[o] = true;
                }
                uf.join(i, o);
                continue;
            }
            let part = match key.kind {
                Kind::Component | Kind::Failure => key.id.rsplit_once('|').map(|(_, p)| p),
                Kind::Ref => Some(key.id.as_str()),
                _ => None,
            };
            let part = part.filter(|_| self.atoms[i].facet.is_none()).and_then(|p| parts.get(p).copied());
            if let Some(o) = part.filter(|o| self.only_mine(&self.atoms[*o]) == self.only_mine(&self.atoms[i])) {
                self.atoms[i].by = self.atoms[o].by;
                uf.join(i, o);
            }
            if key.kind == Kind::Block && self.atoms[i].facet.is_none() {
                let copy = if self.only_mine(&self.atoms[i]) { &self.mine } else { &self.theirs };
                let sheet = copy.flat.get(&key).map(|f| f.text("sheet", "sheet").to_string()).unwrap_or_default();
                if let Some(o) = whole.get(&Key::new(Kind::Sheet, "", &sheet)).filter(|o| self.only_mine(&self.atoms[**o]) == self.only_mine(&self.atoms[i])) {
                    uf.join(i, *o);
                }
            }
        }
        // Both made the first board: one of the two.
        if let Some(b) = &self.base {
            let first = Key::new(Kind::Board, "", "");
            if b.flat.get(&first).is_none() && !whole.contains_key(&first) {
                let on: Vec<usize> = (0..n).filter(|i| { let k = &self.atoms[*i].key; (k.kind == Kind::Board || k.kind.on_board()) && k.scope.is_empty() }).collect();
                for i in &on {
                    ask[*i] = true;
                    uf.join(*i, on[0]);
                }
            }
        }

        self.join_touching(&mut uf);
        let both_ok = self.join_routing(&mut uf, &mut ask);
        self.join_judgements(&mut uf, &mut ask);

        // Everything one copy did to one item is one change, unless some of it is in question. What
        // ended up together but comes from different people is always a question: taking it as a change
        // of one of them would lose what the other did.
        let asked = |uf: &mut Uf, atoms: &[Atom], ask: &[bool]| {
            let mut by: HashMap<usize, Side> = HashMap::new();
            let mut out = HashSet::new();
            for i in 0..atoms.len() {
                let root = uf.find(i);
                if ask[i] || atoms[i].by == Side::Both || *by.entry(root).or_insert(atoms[i].by) != atoms[i].by {
                    out.insert(root);
                }
            }
            out
        };
        let open = asked(&mut uf, &self.atoms, &ask);
        let mut first: HashMap<(Key, Side, bool), usize> = HashMap::new();
        for (i, a) in self.atoms.iter().enumerate() {
            if open.contains(&uf.find(i)) {
                continue;
            }
            let locked = a.facet.as_deref() == Some("locked");
            // Locking many things at once is one change.
            let key = if locked { Key::new(Kind::Board, &a.key.scope, "") } else { a.key.clone() };
            let j = *first.entry((key, a.by, locked)).or_insert(i);
            uf.join(i, j);
        }
        let open = asked(&mut uf, &self.atoms, &ask);
        let mut groups: BTreeMap<usize, Group> = BTreeMap::new();
        for i in 0..n {
            let root = uf.find(i);
            let g = groups.entry(root).or_insert(Group { atoms: Vec::new(), ask: open.contains(&root), both: false });
            g.atoms.push(i);
            g.both |= both_ok.contains(&i);
        }
        self.groups = groups.into_values().collect();
        self.groups.sort_by_key(|g| g.atoms[0]);
    }

    /// Wires follow the parts they are at. What touches on a sheet and was changed by the same person
    /// is one change; what touches something in question is part of the question.
    fn join_touching(&self, uf: &mut Uf) {
        let shape = |f: &Option<String>| f.as_deref().is_none_or(|f| matches!(f, "place" | "start" | "end" | "symbol" | "size") || f.starts_with("pin"));
        let mut sheets: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, a) in self.atoms.iter().enumerate().filter(|(_, a)| a.key.kind.on_sheet() && shape(&a.facet)) {
            sheets.entry(&a.key.scope).or_default().push(i);
        }
        for (copy, side) in [(self.base.as_ref(), None), (Some(&self.mine), Some(Side::Mine)), (Some(&self.theirs), Some(Side::Theirs))] {
            let Some(copy) = copy else { continue };
            for (sheet, atoms) in &sheets {
                let Some(sheet) = copy.project.sheet(sheet) else { continue };
                let points = points_of(sheet, &copy.project);
                let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
                for i in atoms.iter().filter(|i| side.is_none_or(|s| self.atoms[**i].by == s || self.atoms[**i].by == Side::Both)) {
                    for p in points.get(self.atoms[*i].key.id.as_str()).into_iter().flatten() {
                        at.entry(*p).or_default().push(*i);
                    }
                }
                // An end in the middle of a wire is connected to it.
                for i in atoms.iter().filter(|i| self.atoms[**i].key.kind == Kind::Wire) {
                    let Some([a, b]) = points.get(self.atoms[*i].key.id.as_str()).and_then(|p| <[(i64, i64); 2]>::try_from(p.as_slice()).ok()) else { continue };
                    for (p, list) in at.iter_mut().filter(|(p, _)| on_segment(**p, a, b)) {
                        if *p != a && *p != b && side.is_none_or(|s| self.atoms[*i].by == s || self.atoms[*i].by == Side::Both) {
                            list.push(*i);
                        }
                    }
                }
                for list in at.values() {
                    for by in [Side::Mine, Side::Theirs] {
                        let mut same = list.iter().filter(|i| self.atoms[**i].by == by || self.atoms[**i].by == Side::Both);
                        if let Some(first) = same.next() {
                            same.for_each(|i| uf.join(*i, *first));
                        }
                    }
                }
            }
        }
    }

    /// The tracks and vias of one net on one layout are one change. Two people's routes for the same
    /// net do not add up to a route, so that is a question even when they touched different tracks.
    /// Returns the atoms for which the answer may be "both".
    fn join_routing(&self, uf: &mut Uf, ask: &mut [bool]) -> HashSet<usize> {
        let mut nets: BTreeMap<(&str, String), Vec<usize>> = BTreeMap::new();
        for (i, a) in self.atoms.iter().enumerate() {
            if !matches!(a.key.kind, Kind::Track | Kind::Via) || a.facet.as_deref() == Some("locked") {
                continue;
            }
            let copy = if a.by == Side::Theirs && !self.only_mine(a) || self.mine.flat.get(&a.key).is_none() { &self.theirs } else { &self.mine };
            let net = copy.flat.get(&a.key).map_or("", |f| f.text("net", "net"));
            nets.entry((&a.key.scope, net.to_string())).or_default().push(i);
        }
        let mut both = HashSet::new();
        for list in nets.values() {
            let mixed = list.iter().any(|i| self.atoms[*i].by != self.atoms[list[0]].by);
            let shared = list.iter().any(|i| self.atoms[*i].by == Side::Both);
            for i in list {
                uf.join(*i, list[0]);
                if mixed {
                    ask[*i] = true;
                }
                if mixed && !shared {
                    both.insert(*i);
                }
            }
        }
        both
    }

    /// What was said about the failures of a part holds for the part it was said about, and for the
    /// failure modes it then had. When one copy changed that and the other judged, a person has to look.
    fn join_judgements(&self, uf: &mut Uf, ask: &mut [bool]) {
        let mut entries: BTreeMap<&Key, Vec<usize>> = BTreeMap::new();
        for (i, a) in self.atoms.iter().enumerate().filter(|(_, a)| a.key.kind == Kind::Failure && a.facet.is_some()) {
            entries.entry(&a.key).or_default().push(i);
        }
        for (key, list) in entries {
            let mixed = list.iter().any(|i| self.atoms[*i].by != self.atoms[list[0]].by) || self.atoms[list[0]].by == Side::Both;
            let checked = |c: &Copy| c.flat.get(key).and_then(|f| f.get("basis")).map(|b| b["checked"].clone());
            let ground = checked(&self.mine) != checked(&self.theirs) || list.iter().any(|i| self.atoms[*i].facet.as_deref() == Some("modes"));
            if mixed && ground {
                for i in &list {
                    uf.join(*i, list[0]);
                    ask[*i] = true;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The result

/// The project after merging.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Merged {
    pub project: Project,
    pub changes: Vec<Unit>,
    /// How many changes still need a choice.
    pub open: usize,
    /// What was put right so that both copies fit together, and what to look at.
    pub notes: Vec<String>,
    /// Their copy with the ids it has in the result, for drawing the changes.
    pub theirs: Project,
}

impl Comparison {
    fn told(&self, g: &Group, from: &Copy, to: &Copy, by: Option<Side>) -> Said {
        let atoms: Vec<(&Key, Option<&str>)> = g.atoms.iter().map(|i| &self.atoms[*i]).filter(|a| by.is_none_or(|s| a.by == s || a.by == Side::Both)).map(|a| (&a.key, a.facet.as_deref())).collect();
        say(&atoms, from, to)
    }

    fn name(&self, g: &Group) -> String {
        let a = &self.atoms[g.atoms[0]];
        match &a.facet {
            Some(f) => format!("{}#{}", a.key.name(), f.replace([SEP, OWN], "/")),
            None => a.key.name(),
        }
    }

    fn items(&self, g: &Group) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        for i in &g.atoms {
            let k = &self.atoms[*i].key;
            let item = Item {
                list: k.kind.list(),
                id: k.id.clone(),
                sheet: if k.kind == Kind::Sheet { Some(k.id.clone()) } else { k.kind.on_sheet().then(|| k.scope.clone()) },
                layout: (k.kind == Kind::Board || k.kind.on_board()).then(|| k.scope.clone()),
            };
            if !out.contains(&item) {
                out.push(item);
            }
        }
        out
    }

    fn unit(&self, g: &Group, choose: &BTreeMap<String, Side>) -> Unit {
        let id = self.name(g);
        let by = if g.ask { Side::Both } else { self.atoms[g.atoms[0]].by };
        let mut options = vec![Side::Mine, Side::Theirs];
        if g.both {
            options.push(Side::Both);
        }
        let choice = choose.get(&id).copied().filter(|c| options.contains(c)).or((by != Side::Both).then_some(by));
        let base = self.base.as_ref();
        let said = match by {
            Side::Mine => self.told(g, base.unwrap_or(&self.theirs), &self.mine, None),
            _ => self.told(g, base.filter(|_| !g.ask).unwrap_or(&self.mine), &self.theirs, None),
        };
        // Without the version both come from, one copy can only be told from the other.
        let told = |copy: &Copy, side| {
            let said = self.told(g, base.unwrap_or(&self.mine), copy, base.map(|_| side));
            Told::from(if said.text.is_empty() { Said { text: "Unchanged".into(), ..said } } else { said })
        };
        let (mine, theirs) = if g.ask { (Some(if base.is_some() { told(&self.mine, Side::Mine) } else { Told { text: "As it is in your copy".into(), details: vec![] } }), Some(told(&self.theirs, Side::Theirs))) } else { (None, None) };
        let (kind, place, name) = words::section(&self.atoms[g.atoms[0]].key, &self.mine, &self.theirs);
        let subject = if g.ask { self.subject(g) } else { said.text };
        Unit { id, by, kind: said.kind, place: Place { kind, id: place, name }, text: subject, details: if g.ask { vec![] } else { said.details }, mine, theirs, options, choice, items: self.items(g) }
    }

    /// What a question is about, without saying what happened to it.
    fn subject(&self, g: &Group) -> String {
        let mut names: Vec<String> = Vec::new();
        let mut keys: Vec<&Key> = g.atoms.iter().map(|i| &self.atoms[*i].key).collect();
        keys.sort_by_key(|k| k.kind);
        let top = keys[0].kind;
        for k in keys.iter().filter(|k| k.kind == top || !matches!(k.kind, Kind::Wire | Kind::Flag) && matches!(top, Kind::Part | Kind::Block | Kind::Label)) {
            let copy = if self.mine.flat.get(k).is_some() { &self.mine } else { &self.theirs };
            let name = words::name_of(k, copy);
            if !names.contains(&name) && !(k.kind == Kind::Component && top == Kind::Part) {
                names.push(name);
            }
        }
        words::list(&names, 4)
    }

    /// The differences, as what `theirs` does to `mine`.
    pub fn changes(&self) -> Vec<Unit> {
        let none = BTreeMap::new();
        self.groups.iter().map(|g| self.unit(g, &none)).collect()
    }

    /// The project with what was decided. `choose` has the answers by the id of the change; a change
    /// of one copy is taken over unless it says otherwise.
    pub fn merge(&self, choose: &BTreeMap<String, Side>) -> Result<Merged, String> {
        let changes: Vec<Unit> = self.groups.iter().map(|g| self.unit(g, choose)).collect();
        if let Some(id) = choose.keys().find(|id| !changes.iter().any(|c| c.id == **id)) {
            return Err(format!("there is no change '{id}'"));
        }
        let mut side: HashMap<(&Key, Option<&str>), Side> = HashMap::new();
        for (g, u) in self.groups.iter().zip(&changes) {
            for i in &g.atoms {
                let a = &self.atoms[*i];
                let s = match u.choice {
                    Some(Side::Both) => a.by,
                    Some(s) => s,
                    None => Side::Mine,
                };
                side.insert((&a.key, a.facet.as_deref()), s);
            }
        }
        let (mine, theirs) = (&self.mine.flat, &self.theirs.flat);
        let mut laid_out = self.theirs.project.clone();
        align::number_layers(&mut laid_out, [&self.theirs.project; 2]);
        align::rename_nets(&mut laid_out, &|n| Some(net_name(n).to_string()));
        let open = changes.iter().filter(|c| c.choice.is_none()).count();
        // All of one copy is that copy, to the letter.
        let all = |s| side.values().all(|x| *x == s);
        let copy = if all(Side::Mine) { Some(&self.mine.project) } else { all(Side::Theirs).then_some(&self.theirs.project) };
        if let Some(copy) = copy {
            let mut project = copy.clone();
            align::number_layers(&mut project, [copy; 2]);
            align::rename_nets(&mut project, &|n| Some(net_name(n).to_string()));
            return Ok(Merged { project, changes, open, notes: Vec::new(), theirs: laid_out });
        }

        let mut out = Flat::default();
        for key in self.keys() {
            let (m, t) = (mine.get(&key), theirs.get(&key));
            let taken = match (m, t) {
                (Some(m), Some(t)) => {
                    let mut f = m.clone();
                    for name in differing(m, t) {
                        match side.get(&(&key, Some(name))) {
                            Some(Side::Theirs) => f.set(name, t.get(name).cloned()),
                            Some(_) => {}
                            None => f.set(name, Some(larger(m, t))),
                        }
                    }
                    Some(f)
                }
                (m, t) => match side.get(&(&key, None)) {
                    Some(Side::Theirs) => t.cloned(),
                    Some(_) => m.cloned(),
                    None => m.or(t).cloned(),
                },
            };
            if let Some(f) = taken {
                out.put(key, f);
            }
        }
        let mut notes = self.bring_back(&mut out);
        let mut project = out.build()?;
        project.version = project.version.max(self.mine.project.version).max(self.theirs.project.version);
        for copy in [&self.theirs, &self.mine] {
            project.pictures.extend(copy.project.pictures.clone());
        }
        self.drop_unused(&mut project);
        for id in align::number_layers(&mut project, [&self.mine.project, &self.theirs.project]) {
            notes.push(format!("Layout {} keeps its inner layers, because there is copper on them.", self.mine.layout_name(&id)));
        }
        self.keep_judgements(&mut project, &mut notes);
        self.spread_pins(&mut project, &mut notes);
        self.renumber(&mut project, &mut notes);
        let nets = self.name_nets(&mut project);
        let plain = changes.iter().all(|u| u.by != Side::Both && u.choice == Some(u.by));
        notes.extend(self.check_connections(&project, nets, plain));

        Ok(Merged { project, changes, open, notes, theirs: laid_out })
    }

    /// What is used in the result has to be in it, even when one of the copies took it away.
    fn bring_back(&self, out: &mut Flat) -> Vec<String> {
        let mut notes = Vec::new();
        let copies: Vec<&Copy> = [Some(&self.mine), Some(&self.theirs), self.base.as_ref()].into_iter().flatten().collect();
        loop {
            let mut wanted: Vec<Key> = Vec::new();
            for (key, f) in out.order.iter().filter_map(|k| Some((k, out.get(k)?))) {
                match key.kind {
                    Kind::Block => wanted.push(Key::new(Kind::Sheet, "", f.text("sheet", "sheet"))),
                    Kind::Project => wanted.push(Key::new(Kind::Sheet, "", f.text("root", "root"))),
                    Kind::Configuration if !f.text("layout", "layout").is_empty() => wanted.push(Key::new(Kind::Board, f.text("layout", "layout"), "")),
                    _ => {}
                }
            }
            let missing = wanted.into_iter().filter(|k| out.get(k).is_none()).find_map(|k| Some((copies.iter().find(|c| c.flat.get(&k).is_some())?, k)));
            let Some((copy, key)) = missing else { return notes };
            let (_, _, name) = words::section(&key, copy, copy);
            notes.push(format!("{} {name} stays, because it is still used.", if key.kind == Kind::Sheet { "Sheet" } else { "Layout" }));
            for k in copy.flat.order.iter().filter(|k| **k == key || k.container().as_ref() == Some(&key)) {
                if let Some(f) = copy.flat.get(k) {
                    out.put(k.clone(), f.clone());
                }
            }
        }
    }

    /// Symbols, footprints and pictures one copy removed and nothing uses any more go.
    fn drop_unused(&self, p: &mut Project) {
        let mut symbols: BTreeSet<String> = BTreeSet::new();
        let mut footprints: BTreeSet<String> = BTreeSet::new();
        for part in p.sheets.iter().flat_map(|s| &s.parts) {
            symbols.insert(part.symbol.clone());
            footprints.extend(part.props.get("footprint").cloned());
        }
        footprints.extend(p.board.iter().chain(p.layouts.iter().map(|l| &l.board)).flat_map(|b| &b.components).map(|c| c.footprint.clone()));
        let both = |f: &dyn Fn(&Project) -> bool| f(&self.mine.project) && f(&self.theirs.project);
        p.symbols.retain(|id, _| symbols.contains(id) || both(&|p| p.symbols.contains_key(id)));
        p.footprints.retain(|id, _| footprints.contains(id) || both(&|p| p.footprints.contains_key(id)));
        let shown: BTreeSet<String> = p.pictures_shown().map(String::from).collect();
        p.pictures.retain(|id, _| shown.contains(id));
    }

    /// A judgement stands on its goal and its mechanisms. Without the goal it goes; without a
    /// mechanism it is not what somebody accepted any more, and has to be accepted again.
    fn keep_judgements(&self, p: &mut Project, notes: &mut Vec<String>) {
        let Some(s) = &mut p.safety else { return };
        let goals: BTreeSet<&String> = s.goals.iter().map(|g| &g.id).collect();
        let mechanisms: BTreeSet<&String> = s.mechanisms.iter().map(|m| &m.id).collect();
        let before = |test: &dyn Fn(&Safety) -> bool| [&self.mine, &self.theirs].iter().filter_map(|c| c.project.safety.as_ref()).any(test);
        let (mut gone, mut again) = (0, 0);
        for mode in s.parts.values_mut().flat_map(|p| &mut p.modes) {
            let all = mode.effects.len();
            // A judgement about a goal that neither copy has was there before and is none of our business.
            mode.effects.retain(|g, _| goals.contains(g) || !before(&|s| s.goals.iter().any(|x| x.id == *g)));
            gone += all - mode.effects.len();
            for e in mode.effects.values_mut() {
                let mut lost = false;
                for m in [&mut e.mechanism, &mut e.reported_by] {
                    if m.as_ref().is_some_and(|m| !mechanisms.contains(m) && before(&|s| s.mechanisms.iter().any(|x| x.id == *m))) {
                        *m = None;
                        lost = true;
                    }
                }
                if lost {
                    e.suggested = true;
                    again += 1;
                }
            }
        }
        if gone > 0 {
            notes.push(format!("What was said about {} for a goal that was removed went with the goal.", plural(gone, "failure")));
        }
        if again > 0 {
            notes.push(format!("{} relied on a safety mechanism that was removed: accept {} again.", plural(again, "failure"), if again == 1 { "it" } else { "them" }));
        }
    }

    /// Two connections added to one block may have landed on the same spot of its edge. Theirs moves
    /// on, and the wires that ended there with it.
    fn spread_pins(&self, p: &mut Project, notes: &mut Vec<String>) {
        for sheet in &mut p.sheets {
            let (Some(mine), theirs) = (self.mine.project.sheet(&sheet.id), self.theirs.project.sheet(&sheet.id)) else { continue };
            for block in &mut sheet.blocks {
                let own = mine.blocks.iter().find(|b| b.id == block.id);
                for i in 0..block.pins.len() {
                    let (side, pos) = (block.pins[i].side, block.pins[i].pos);
                    let taken = |b: &Block, pos: f64| b.pins.iter().enumerate().any(|(j, q)| j != i && q.side == side && (q.pos - pos).abs() < 1e-6);
                    if own.is_none_or(|b| b.pins.iter().any(|q| q.name == block.pins[i].name)) || !taken(block, pos) {
                        continue;
                    }
                    let old = block.pin_point(&block.pins[i]);
                    let free = (1..).map(|n| f64::from(n) * 10.0).find(|p| !taken(block, *p)).unwrap_or(pos);
                    block.pins[i].pos = free;
                    let new = block.pin_point(&block.pins[i]);
                    let is_new = |id: &str| !mine.wires.iter().any(|w| w.id == id) && theirs.is_some_and(|t| t.wires.iter().any(|w| w.id == id));
                    let at = |x: f64, y: f64| (x - old.0).abs() < 1e-6 && (y - old.1).abs() < 1e-6;
                    for w in sheet.wires.iter_mut().filter(|w| is_new(&w.id)) {
                        if at(w.x1, w.y1) {
                            (w.x1, w.y1) = new;
                        }
                        if at(w.x2, w.y2) {
                            (w.x2, w.y2) = new;
                        }
                    }
                    notes.push(format!("Connection {} of block {} moved along the edge, because both copies added one at that place.", block.pins[i].name, block.name));
                }
                for q in &block.pins {
                    match q.side {
                        crate::model::Side::Left | crate::model::Side::Right => block.h = block.h.max(q.pos + 10.0),
                        crate::model::Side::Top | crate::model::Side::Bottom => block.w = block.w.max(q.pos + 10.0),
                    }
                }
            }
        }
    }

    /// Both people numbered on from where the project was. A number that now belongs to two
    /// components stays with `mine`.
    fn renumber(&self, p: &mut Project, notes: &mut Vec<String>) {
        let refs = Copy::new(p.clone(), Nets::of(p)).refs;
        let mut owners: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
        for (source, r) in refs.iter().filter(|(_, r)| !r.starts_with('#') && !r.ends_with('?') && !r.is_empty()) {
            owners.entry(r).or_default().push(source);
        }
        let mut taken: BTreeSet<String> = refs.values().cloned().collect();
        taken.extend(p.board.iter().chain(p.layouts.iter().map(|l| &l.board)).flat_map(|b| &b.components).map(|c| c.reference.clone()));
        let one = |c: &Copy, a: &str, b: &str| c.refs.contains_key(a) && c.refs.get(a) == c.refs.get(b);
        let mut renamed: Vec<(String, String)> = Vec::new();
        for (r, list) in owners.iter().filter(|(_, l)| l.len() > 1) {
            let together = |a: &str, b: &str| one(&self.mine, a, b) || one(&self.theirs, a, b);
            if list.iter().all(|a| list.iter().all(|b| a == b || together(a, b))) {
                continue;
            }
            // The number came with their copy, and mine has it for something else.
            let new: Vec<&&String> = list.iter().filter(|s| self.theirs.refs.get(**s).is_some_and(|t| t == r) && self.mine.refs.get(**s).is_none_or(|m| m != r)).collect();
            if new.is_empty() || new.len() == list.len() {
                continue;
            }
            let fresh = free_reference(r, &taken);
            taken.insert(fresh.clone());
            notes.push(format!("Both copies had a new {r}. The other one's is {fresh} now."));
            renamed.extend(new.into_iter().map(|s| ((*s).clone(), fresh.clone())));
        }
        for (source, new) in &renamed {
            let (path, part) = source.split_once('|').unwrap_or(("/", source));
            if let Some(r) = p.instance_refs.get_mut(path).and_then(|m| m.get_mut(part)) {
                *r = new.clone();
            } else if let Some(x) = p.sheets.iter_mut().flat_map(|s| &mut s.parts).find(|x| x.id == part) {
                x.reference = new.clone();
            }
            for b in p.board.iter_mut().chain(p.layouts.iter_mut().map(|l| &mut l.board)) {
                b.components.iter_mut().filter(|c| c.source == *source).for_each(|c| c.reference = new.clone());
            }
        }
    }

    /// Give the copper and the rules the names their nets have in the result.
    fn name_nets(&self, p: &mut Project) -> Nets {
        let now = Nets::of(p);
        let mine = self.mine.nets.followed_to(&now);
        let theirs = self.theirs.nets.followed_to(&now);
        let base = self.base.as_ref().map(|b| b.nets.followed_to(&now)).unwrap_or_default();
        align::rename_nets(p, &|n| match n.strip_prefix(OWN) {
            None => mine.get(n).cloned(),
            Some(own) => {
                let name = &own[1..];
                let from = if own.starts_with('t') { &theirs } else { &base };
                Some(from.get(name).cloned().unwrap_or_else(|| name.to_string()))
            }
        });
        now
    }

    /// Pins that are connected in the result though neither copy connects them, and the other way round.
    fn check_connections(&self, p: &Project, nets: Nets, plain: bool) -> Vec<String> {
        // Pins that are together in both copies stand for each other.
        let (m, t) = (&self.mine.nets, &self.theirs.nets);
        let result = Copy::new(p.clone(), nets);
        let mut classes: BTreeMap<(Option<usize>, Option<usize>), Vec<&align::PinId>> = BTreeMap::new();
        for pin in result.nets.of_pin.keys() {
            classes.entry((m.of_pin.get(pin).copied(), t.of_pin.get(pin).copied())).or_default().push(pin);
        }
        let classes: Vec<_> = classes.into_iter().map(|(k, mut pins)| { pins.sort(); (k, pins) }).collect();
        let net = |pin: &align::PinId| result.nets.of_pin[pin];
        let mut notes = Vec::new();
        // Everything somebody connected, taken together.
        let mut uf = Uf((0..classes.len()).collect());
        let mut seen: [HashMap<usize, usize>; 2] = Default::default();
        for (i, ((a, b), pins)) in classes.iter().enumerate() {
            for (side, n) in [(0, a), (1, b)] {
                if let Some(n) = n {
                    let first = *seen[side].entry(*n).or_insert(i);
                    uf.join(i, first);
                }
            }
            let apart = pins.iter().find(|p| net(p) != net(pins[0]));
            if let (Some(other), true) = (apart, a.is_some() && b.is_some() || plain) {
                notes.push(format!("Look at {} and {}: they were connected in both copies and are not any more.", words::pin_name(pins[0], &result), words::pin_name(other, &result)));
            }
        }
        let mut first: BTreeMap<usize, usize> = BTreeMap::new();
        for (i, (_, pins)) in classes.iter().enumerate() {
            let j = *first.entry(net(pins[0])).or_insert(i);
            if uf.find(i) != uf.find(j) {
                uf.join(i, j);
                notes.push(format!("Look at {} and {}: they are connected now and were not in either copy.", words::pin_name(classes[j].1[0], &result), words::pin_name(pins[0], &result)));
            }
        }
        if notes.len() > 6 {
            let more = notes.len() - 5;
            notes.truncate(5);
            notes.push(format!("{more} more connections differ from both copies. The electrical check shows more."));
        }
        notes
    }

    /// Where the pins of the parts go that both have, when that changed.
    pub fn connections(&self) -> Vec<String> {
        connections(&self.mine, &self.theirs)
    }
}

/// Of two sizes of a block, the larger in each direction.
fn larger(a: &Facets, b: &Facets) -> serde_json::Value {
    let of = |f: &Facets, k: &str| f.get("size").and_then(|s| s[k].as_f64()).unwrap_or(0.0);
    json!({ "w": of(a, "w").max(of(b, "w")), "h": of(a, "h").max(of(b, "h")) })
}

struct Uf(Vec<usize>);

impl Uf {
    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        // The first of a group stands for it.
        self.0[a.max(b)] = a.min(b);
    }
}

/// Places where the items of a sheet connect, on a grid of a hundredth unit.
fn points_of<'a>(sheet: &'a Sheet, p: &Project) -> HashMap<&'a str, Vec<(i64, i64)>> {
    let at = |(x, y): (f64, f64)| ((x * 100.0).round() as i64, (y * 100.0).round() as i64);
    let mut out: HashMap<&str, Vec<(i64, i64)>> = HashMap::new();
    for x in &sheet.parts {
        let pins = p.symbols.get(&x.symbol).map(|s| s.pins.iter().filter(|q| q.unit == 0 || q.unit == x.unit).map(|q| at(x.transform(q.x, q.y))).collect());
        out.insert(&x.id, pins.unwrap_or_default());
    }
    out.extend(sheet.wires.iter().map(|w| (w.id.as_str(), vec![at((w.x1, w.y1)), at((w.x2, w.y2))])));
    out.extend(sheet.labels.iter().map(|l| (l.id.as_str(), vec![at((l.x, l.y))])));
    out.extend(sheet.flags.iter().map(|f| (f.id.as_str(), vec![at((f.x, f.y))])));
    out.extend(sheet.blocks.iter().map(|b| (b.id.as_str(), b.pins.iter().map(|q| at(b.pin_point(q))).collect())));
    out
}

fn on_segment(p: (i64, i64), a: (i64, i64), b: (i64, i64)) -> bool {
    let cross = (b.0 - a.0) as i128 * (p.1 - a.1) as i128 - (b.1 - a.1) as i128 * (p.0 - a.0) as i128;
    cross == 0 && p.0 >= a.0.min(b.0) && p.0 <= a.0.max(b.0) && p.1 >= a.1.min(b.1) && p.1 <= a.1.max(b.1)
}
