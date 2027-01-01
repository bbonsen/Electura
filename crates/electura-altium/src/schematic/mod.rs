//! Schematics: the sheets of a design, put together.

mod bank;
pub mod doc;
mod power;
mod shapes;
mod sheet;
mod touch;

pub(crate) use bank::{clean, prefix, symbol, Drawing, Shape};
pub(crate) use shapes::{graphics, Frame, RawPin};
pub(crate) use sheet::values;
pub(crate) use touch::on_line;

use crate::notes::Notes;
use crate::record::Props;
use doc::{kind, Document};
use electura_core::{path_key, Block, Id, Project, Sheet};
use sheet::{Context, Converted};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Most times that sheets are shown in all: sheets in sheets multiply.
const MAX_INSTANCES: usize = 5_000;

/// How far the names of nets reach: a setting of the project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// Ports join all sheets, net labels one.
    Flat,
    /// Ports join a sheet to the entry of the sheet symbol that shows it.
    #[default]
    Hierarchical,
    /// Ports and net labels join all sheets.
    Global,
    /// As hierarchical, and power ports stay on their sheet too.
    Strict,
}

impl Scope {
    /// The setting `HierarchyMode` of a project; without one, or with "automatic", the sheets tell.
    /// Ports of a harness do not count: a public design (NodeMCU) has one, and labels that join its
    /// sheets on the board that Altium made of it.
    fn of(setting: i64, docs: &[Document]) -> Scope {
        let any = |k: i64| docs.iter().any(|d| d.records.iter().any(|r| r.kind == k && r.props.text("HARNESSTYPE").is_empty()));
        match setting {
            1 => Scope::Flat,
            2 => Scope::Hierarchical,
            3 => Scope::Global,
            4 => Scope::Strict,
            _ if any(kind::SHEET_ENTRY) => Scope::Hierarchical,
            _ if any(kind::PORT) => Scope::Flat,
            _ => Scope::Global,
        }
    }
}

/// What a project says about its schematics.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub hierarchy: i64,
    /// The types of signal harnesses, from the `.Harness` files.
    pub harness: BTreeMap<String, Vec<String>>,
    pub parameters: BTreeMap<String, String>,
}

/// A reference that the board knows, with the unique ids of the sheet symbols and the part.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub path: Vec<String>,
    /// The names of the sheets and channels it is in.
    pub rooms: String,
    pub reference: String,
}

/// A part in one instance of its sheet.
#[derive(Clone, Debug)]
pub struct Instance {
    /// `/b1|p3`, as [`electura_core::BoardComponent::source`].
    pub source: String,
    /// The unique ids of the sheet symbols on the way and of the part.
    pub path: Vec<String>,
    pub reference: String,
}

pub(crate) struct Built {
    pub project: Project,
    pub instances: Vec<Instance>,
}

/// The last part of a path, whichever way its slashes lean.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Whether what the board knows of a part fits an instance: the same part, below the same sheet
/// symbols as far as both say so, and in the same channel.
fn fits(k: &Known, path: &[String], rooms: &[String]) -> (usize, bool) {
    let same = k.path.iter().rev().zip(path.iter().rev()).take_while(|(a, b)| a == b).count();
    let room = rooms.last().is_none_or(|r| k.rooms.split(['/', '\\']).any(|p| p.eq_ignore_ascii_case(r)));
    (same, room)
}

/// Put the sheets of a design together.
pub(crate) fn build(docs: &[Document], settings: &Settings, known: &[Known], name: &str, notes: Notes) -> Result<(Built, Notes), String> {
    let scope = Scope::of(settings.hierarchy, docs);
    let mut cx = Context {
        scope,
        names: Default::default(),
        harness: BTreeMap::new(),
        ids: Default::default(),
        bank: Default::default(),
        power: BTreeSet::new(),
        parameters: settings.parameters.clone(),
        notes,
    };
    for (kind, members) in settings.harness.iter().map(|(k, m)| (k.clone(), m.clone())).chain(docs.iter().flat_map(harness_types)) {
        let list = cx.harness.entry(kind.to_lowercase()).or_default();
        for m in members.iter().map(|m| sheet::member(m)) {
            if !m.is_empty() && !list.iter().any(|l| l.eq_ignore_ascii_case(&m)) {
                list.push(m);
            }
        }
    }

    // Which files are shown by a sheet symbol.
    let by_name: HashMap<String, usize> = docs.iter().enumerate().rev().map(|(i, d)| (d.file.to_lowercase(), i)).collect();
    let find = |file: &str| {
        let f = file_name(file).to_lowercase();
        by_name.get(&f).or_else(|| by_name.get(&format!("{f}.schdoc"))).copied()
    };
    let mut below: HashSet<usize> = HashSet::new();
    for (i, d) in docs.iter().enumerate() {
        below.extend(d.shows().iter().filter_map(|n| find(n)).filter(|c| *c != i));
    }
    let mut roots: Vec<usize> = (0..docs.len()).filter(|i| !below.contains(i)).collect();
    if roots.is_empty() {
        // Sheets that show each other in a circle: start at the first.
        roots.push(0);
        below.remove(&0);
    }

    let mut project = Project::new(name);
    project.sheets.clear();
    if roots.len() > 1 {
        cx.ids.next("s");
        project.sheets.push(Sheet::new("s1", "Main"));
    }
    let mut converted: Vec<Converted> = Vec::new();
    for (i, d) in docs.iter().enumerate() {
        let id = cx.ids.next("s");
        let mut c = sheet::convert(d, &mut cx, id, below.contains(&i));
        if d.cut {
            cx.notes.say(format!("{} is cut off or damaged; what could be read is here.", d.file));
        }
        for sub in &mut c.subs {
            if find(&sub.file) == Some(i) {
                sub.file.clear();
            }
        }
        converted.push(c);
    }

    // Join blocks to their sheets.
    let ids: Vec<Id> = converted.iter().map(|c| c.sheet.id.clone()).collect();
    let mut missing = Vec::new();
    let mut uid_of: HashMap<Id, String> = HashMap::new();
    for c in &mut converted {
        for sub in std::mem::take(&mut c.subs) {
            let child = match find(&sub.file) {
                Some(c) => ids[c].clone(),
                None => {
                    // The sheet is not among the files: an empty one with its ports takes its place.
                    let title = if sub.file.is_empty() { sub.blocks[0].name.clone() } else { file_name(&sub.file).to_string() };
                    missing.push(title.clone());
                    let id = cx.ids.next("s");
                    let mut sheet = Sheet::new(&id, title.rsplit_once('.').map_or(title.as_str(), |t| t.0));
                    for (n, pin) in sub.blocks[0].pins.iter().enumerate() {
                        let y = 100.0 + 20.0 * n as f64;
                        sheet.labels.push(electura_core::Label { id: cx.ids.next("l"), x: 100.0, y, text: pin.name.clone(), kind: electura_core::LabelKind::Port, ..Default::default() });
                    }
                    project.sheets.push(sheet);
                    id
                }
            };
            for mut b in sub.blocks {
                b.sheet = child.clone();
                uid_of.insert(b.id.clone(), sub.uid.clone());
                c.sheet.blocks.push(b);
            }
        }
    }
    cx.notes.about("Sheets that are not among the files, empty here: ", &missing, ".");
    if roots.len() > 1 {
        for (n, r) in roots.iter().enumerate() {
            let block = Block {
                id: cx.ids.next("b"),
                x: 100.0 + 260.0 * (n % 4) as f64,
                y: 100.0 + 140.0 * (n / 4) as f64,
                w: 180.0,
                h: 80.0,
                name: converted[*r].sheet.name.clone(),
                sheet: ids[*r].clone(),
                pins: Vec::new(),
            };
            project.sheets[0].blocks.push(block);
        }
        project.root = "s1".into();
    } else {
        project.root = ids[roots[0]].clone();
    }
    let mut parts_of: HashMap<Id, Vec<(String, String)>> = HashMap::new();
    let first = &converted[roots[0]].parameters;
    project.meta = meta(first);
    for c in converted {
        parts_of.insert(c.sheet.id.clone(), c.parts);
        project.sheets.push(c.sheet);
    }
    order(&mut project.sheets);

    // Every instance of every sheet, and what its parts are called there.
    let mut instances: Vec<Instance> = Vec::new();
    // The blocks on the way to it, their unique ids and their names.
    type Way = (Vec<Id>, Vec<String>, Vec<String>);
    let mut shown: BTreeMap<Id, Vec<Way>> = BTreeMap::new();
    let at: HashMap<Id, usize> = project.sheets.iter().enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
    let mut stack = vec![(at[&project.root], Vec::<Id>::new(), Vec::<String>::new(), Vec::<String>::new(), vec![at[&project.root]])];
    let mut total = 0;
    while let Some((si, blocks, uids, rooms, chain)) = stack.pop() {
        total += 1;
        if total > MAX_INSTANCES {
            return Err(format!("the sheets of this design show each other more than {MAX_INSTANCES} times"));
        }
        for b in project.sheets[si].blocks.iter().rev() {
            let Some(child) = at.get(&b.sheet).copied().filter(|c| !chain.contains(c)) else { continue };
            let with = |list: &[String], more: Option<String>| list.iter().cloned().chain(more).collect::<Vec<_>>();
            let uid = uid_of.get(&b.id).filter(|u| !u.is_empty()).cloned();
            stack.push((child, with(&blocks, Some(b.id.clone())), with(&uids, uid), with(&rooms, Some(b.name.clone())), chain.iter().copied().chain([child]).collect()));
        }
        shown.entry(project.sheets[si].id.clone()).or_default().push((blocks, uids, rooms));
    }
    let mut by_part: HashMap<&str, Vec<&Known>> = HashMap::new();
    for k in known {
        if let Some(last) = k.path.last() {
            by_part.entry(last).or_default().push(k);
        }
    }
    let mut guessed = Vec::new();
    for (sheet, places) in &shown {
        let Some(parts) = parts_of.get(sheet) else { continue };
        let index = at[sheet];
        for (blocks, uids, rooms) in places {
            let key = path_key(blocks);
            let mut refs = BTreeMap::new();
            for (uid, id) in parts {
                let part = project.sheets[index].parts.iter().find(|p| p.id == *id);
                let Some(part) = part else { continue };
                let mut reference = part.reference.clone();
                let path: Vec<String> = uids.iter().cloned().chain([uid.clone()]).collect();
                if places.len() > 1 {
                    let best = by_part.get(uid.as_str()).into_iter().flatten().max_by_key(|k| {
                        let (same, room) = fits(k, &path, rooms);
                        (room, same)
                    });
                    let sure = best.filter(|k| fits(k, &path, rooms).1 || fits(k, &path, rooms).0 == path.len());
                    match (sure, rooms.last()) {
                        (Some(k), _) => reference = k.reference.clone(),
                        (None, Some(room)) if !reference.starts_with('#') => {
                            reference = format!("{reference}_{room}");
                            guessed.push(reference.clone());
                        }
                        _ => {}
                    }
                    refs.insert(id.clone(), reference.clone());
                }
                let source = format!("{key}|{id}");
                instances.push(Instance { source, path, reference });
            }
            if !refs.is_empty() {
                project.instance_refs.insert(key, refs);
            }
        }
    }
    cx.notes.about("Parts on a sheet that is shown several times, named after their part and their sheet because no board gives their references: ", &guessed, ".");
    cx.notes.about("Altium does not look at the case of names, Electura does; spelled as where they came first: ", &cx.names.changed.iter().collect::<Vec<_>>(), ".");

    let Context { bank, power, mut notes, .. } = cx;
    project.symbols = bank.finish(&mut notes.simpler);
    for style in power {
        let s = power::symbol(style);
        project.symbols.insert(s.id.clone(), s);
    }
    Ok((Built { project, instances }, notes))
}

/// Sheets by their ids, which are in the order of the files.
fn order(sheets: &mut [Sheet]) {
    sheets.sort_by_key(|s| s.id[1..].parse::<usize>().unwrap_or(usize::MAX));
}

/// What an entry of a harness is called.
fn harness_entry(p: &Props) -> &str {
    p.get("NAME").unwrap_or_else(|| p.text("TEXT"))
}

/// The harness types that a sheet draws.
fn harness_types(doc: &Document) -> Vec<(String, Vec<String>)> {
    doc.top(kind::HARNESS_CONNECTOR)
        .filter_map(|(i, _)| {
            let name = doc.below(i, kind::HARNESS_TYPE).next()?.props.text("TEXT").to_string();
            Some((name, doc.below(i, kind::HARNESS_ENTRY).map(|e| harness_entry(&e.props).to_string()).collect()))
        })
        .collect()
}

/// What the title block of a sheet says.
fn meta(parameters: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    [("title", "title"), ("revision", "revision"), ("company", "companyname"), ("company", "organization"), ("date", "date")]
        .into_iter()
        .filter_map(|(to, from)| {
            let v = parameters.get(from)?.trim();
            (!v.is_empty() && v != "*" && !v.starts_with('=')).then(|| (to.to_string(), v.to_string()))
        })
        .rev()
        .collect()
}
