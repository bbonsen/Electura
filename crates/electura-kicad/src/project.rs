//! KiCad project files (`.kicad_pro`) and custom rules (`.kicad_dru`) ⇄ [`DesignRules`].
//!
//! KiCad keeps the design rules and net classes of a board in the project file beside it, and what
//! goes beyond them in a file of custom rules.
//!
//! | Electura | KiCad |
//! |---|---|
//! | clearance | clearance of the class `Default`, or the board's smallest one when that is larger |
//! | track width, via | those of the class `Default` |
//! | smallest track, hole and ring; distance to the edge; distance to silkscreen | constraints of the board |
//! | distance to holes | hole clearance and hole to hole; one number here, so the larger one |
//! | net class | net class with its patterns; the first class by name comes first |
//! | differential pair | a class `Pair <name>` with the width and gap of the pair and its two nets |
//! | distance between components | a custom rule `courtyard_clearance` |
//! | nets of the same length | a custom rule `length`, or `skew` when no length is given |
//!
//! KiCad gives a net the values of every class it is in, each from the class that comes first and
//! has one; here a net is in one class. Where the patterns do not come to the same, the nets are
//! listed one by one, in a class for each combination.
//!
//! The rest of the file (sizes of texts, severities, teardrops …) is kept in
//! [`Board::foreign`](electura_core::Board::foreign) and written back, and so is every value that
//! was not changed here.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Map, Value};

use crate::board::{export_board, import_board, r6, RULES_KEPT};
use crate::kept;
use crate::net_names::{local_name, net_names};
use crate::text::name_to_kicad;
use crate::schematic::{export_schematic, file_safe, import_schematic, ImportResult};
use crate::util::{atom, node, string};
use crate::variants::{configuration, names_in, variants};
use electura_core::board::rules_for;
use electura_core::pour::hole_clearance;
use electura_core::sexpr::{self, Sexpr};
use electura_core::{Board, DesignRules, DiffPair, Layout, LengthRule, NetClass, Project};

/// Class of the nets no other class has.
const DEFAULT: &str = "Default";
/// Name of the class that carries a differential pair, before the name of the pair.
const PAIR: &str = "Pair ";
/// Width and gap KiCad gives the pairs of a new project.
const FACTORY_PAIR: (f64, f64) = (0.2, 0.25);
/// Priority of the class [`DEFAULT`].
const LAST: i64 = 2147483647;
const RULES: &str = "/board/design_settings/rules";
/// Parts of a project file that belong to one computer or one window, or that the export writes.
const NOT_KEPT: [&str; 6] = ["meta", "sheets", "boards", "cvpcb", "libraries", "pcbnew"];

// ---------------------------------------------------------------------------------------------
// Nets

/// The nets of a project under both names.
struct Names {
    /// Electura → KiCad.
    kicad: BTreeMap<String, String>,
    /// KiCad → Electura.
    here: BTreeMap<String, String>,
    /// Nets of copper the schematic does not have. What they were called in KiCad is not known.
    loose: BTreeSet<String>,
}

impl Names {
    fn new(project: &Project) -> Names {
        let mut kicad = net_names(project);
        let mut loose = BTreeSet::new();
        // Copper on nets the schematic does not have.
        if let Some(b) = &project.board {
            for net in b.tracks.iter().map(|t| &t.net).chain(b.vias.iter().map(|v| &v.net)).chain(b.zones.iter().map(|z| &z.net)) {
                if !net.is_empty() && !kicad.contains_key(net) {
                    kicad.insert(net.clone(), net.clone());
                    loose.insert(net.clone());
                }
            }
        }
        let here = kicad.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
        Names { kicad, here, loose }
    }

    /// A net by its name in KiCad; one the project does not have as a label there would give it.
    fn electura_name(&self, name: &str) -> String {
        self.here.get(name).cloned().unwrap_or_else(|| local_name(name))
    }

    fn kicad_name(&self, name: &str) -> String {
        self.kicad.get(name).cloned().unwrap_or_else(|| name.to_string())
    }

    /// KiCad's patterns for exactly these nets; `patterns` as far as they give them.
    fn patterns_for(&self, patterns: &[String], nets: &BTreeSet<&str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in patterns {
            if let Some(name) = self.kicad.get(p) {
                out.push(name.clone());
                continue;
            }
            // Global and local nets differ by the slash in front.
            let both = [name_to_kicad(p), format!("/{}", p.trim_start_matches('/').split('/').map(name_to_kicad).collect::<Vec<_>>().join("/"))];
            let hits = |k: &String| self.kicad.values().any(|n| matches(k, n));
            let found: Vec<String> = both.iter().filter(|k| hits(k)).cloned().collect();
            out.extend(if found.is_empty() { both.to_vec() } else { found });
        }
        let mut seen = BTreeSet::new();
        out.retain(|p| seen.insert(p.clone()));
        let given: BTreeSet<&str> = self.kicad.iter().filter(|(_, k)| out.iter().any(|p| matches(p, k))).map(|(n, _)| n.as_str()).collect();
        if given == *nets {
            out
        } else {
            nets.iter().map(|n| self.kicad_name(n)).collect()
        }
    }
}

/// Does a pattern of a net class match the whole of a name? KiCad reads it with wildcards and as a
/// regular expression, whichever fits; of the latter `.*`, `.`, `[…]`, `^`, `$` and `|` are known.
fn matches(pattern: &str, name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    let wild: Vec<Glob> = pattern.chars().map(|c| match c { '*' => Glob::Any, '?' => Glob::One, c => Glob::Is(c) }).collect();
    glob(&wild, &name) || pattern.split('|').any(|alt| expression(alt).is_some_and(|e| glob(&e, &name)))
}

enum Glob {
    Any,
    One,
    Is(char),
    /// One of some ranges, or none of them.
    Set(Vec<(char, char)>, bool),
}

fn expression(text: &str) -> Option<Vec<Glob>> {
    let c: Vec<char> = text.trim_start_matches('^').trim_end_matches('$').chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        match c[i] {
            '.' if c.get(i + 1) == Some(&'*') => {
                out.push(Glob::Any);
                i += 1;
            }
            '.' => out.push(Glob::One),
            '[' => {
                let end = i + 1 + c[i + 1..].iter().position(|x| *x == ']')?;
                let not = c.get(i + 1) == Some(&'^');
                let inner = &c[i + 1 + usize::from(not)..end];
                let (mut ranges, mut k) = (Vec::new(), 0);
                while k < inner.len() {
                    let to = if inner.get(k + 1) == Some(&'-') && k + 2 < inner.len() { k + 2 } else { k };
                    ranges.push((inner[k], inner[to]));
                    k = to + 1;
                }
                out.push(Glob::Set(ranges, not));
                i = end;
            }
            '*' | '+' | '?' | '(' | ')' | '{' | '}' | '\\' => return None,
            x => out.push(Glob::Is(x)),
        }
        i += 1;
    }
    Some(out)
}

fn glob(p: &[Glob], t: &[char]) -> bool {
    let (mut pi, mut ti, mut back) = (0, 0, None);
    loop {
        let one = match (p.get(pi), t.get(ti)) {
            (None, None) => return true,
            (Some(Glob::Any), _) => {
                back = Some((pi + 1, ti));
                pi += 1;
                continue;
            }
            (Some(Glob::One), Some(_)) => true,
            (Some(Glob::Is(c)), Some(x)) => c == x,
            (Some(Glob::Set(ranges, not)), Some(x)) => ranges.iter().any(|(a, b)| a <= x && x <= b) != *not,
            _ => false,
        };
        if one {
            (pi, ti) = (pi + 1, ti + 1);
            continue;
        }
        match back {
            Some((after, at)) if at < t.len() => {
                (pi, ti) = (after, at + 1);
                back = Some((after, at + 1));
            }
            _ => return false,
        }
    }
}

/// The other net of a differential pair, as KiCad finds it: the last letter before digits and
/// underscores is `+`, `-`, `P` or `N`. Given for the positive net only.
fn negative_of(name: &str) -> Option<(String, String)> {
    let (i, c) = name.char_indices().rev().find(|(_, c)| !(c.is_ascii_digit() || *c == '_'))?;
    let other = match c {
        '+' => '-',
        'P' => 'N',
        _ => return None,
    };
    let base = name[..i].trim_end_matches('_');
    let base = if base.is_empty() { name } else { base };
    Some((format!("{}{other}{}", &name[..i], &name[i + 1..]), base.to_string()))
}

// ---------------------------------------------------------------------------------------------
// Reading

fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|v| v.is_finite()).map(r6)
}

/// A net class of the project file.
struct Class<'a> {
    name: &'a str,
    value: &'a Value,
    patterns: Vec<&'a str>,
}

impl Class<'_> {
    fn get(&self, key: &str) -> Option<f64> {
        number(self.value.get(key))
    }

    fn has(&self, kicad_net: &str) -> bool {
        self.patterns.iter().any(|p| matches(p, kicad_net))
    }

    /// The nets of a class that is there for a differential pair only.
    fn pair(&self, names: &Names) -> Option<[String; 2]> {
        let only = self.get("clearance").is_none() && self.get("track_width").is_none() && self.get("diff_pair_gap").is_some() && self.get("diff_pair_width").is_some();
        let [a, b] = self.patterns[..] else { return None };
        (only && self.name.starts_with(PAIR)).then(|| [names.electura_name(a), names.electura_name(b)])
    }
}

/// The classes of a project file in the order KiCad uses them, without `Default`.
fn classes(settings: &Value) -> Vec<Class<'_>> {
    let nets = &settings["net_settings"];
    let mut out: Vec<Class> = Vec::new();
    for value in nets["classes"].as_array().into_iter().flatten() {
        let Some(name) = value["name"].as_str().filter(|n| *n != DEFAULT) else { continue };
        let of = |class: &Value| match class {
            Value::Array(list) => list.iter().any(|c| c == name),
            one => one == name,
        };
        let mut patterns: Vec<&str> = nets["netclass_patterns"].as_array().into_iter().flatten().filter(|p| of(&p["netclass"])).filter_map(|p| p["pattern"].as_str()).collect();
        patterns.extend(nets["netclass_assignments"].as_object().into_iter().flatten().filter(|(_, c)| of(c)).map(|(net, _)| net.as_str()));
        // KiCad 6.
        patterns.extend(value["nets"].as_array().into_iter().flatten().filter_map(Value::as_str));
        let mut seen = BTreeSet::new();
        patterns.retain(|p| seen.insert(*p));
        out.push(Class { name, value, patterns });
    }
    out.sort_by_key(|c| c.value["priority"].as_i64().unwrap_or(0));
    out
}

fn default_class(settings: &Value) -> &Value {
    settings["net_settings"]["classes"].as_array().into_iter().flatten().find(|c| c["name"] == DEFAULT).unwrap_or(&Value::Null)
}

/// The rules a project file gives. What it has no place for is as in `current`.
fn read(settings: &Value, names: &Names, current: &DesignRules) -> (DesignRules, Vec<String>) {
    let mut notes = Vec::new();
    // What KiCad takes where the file is silent.
    let limit = |key: &str, or: f64| number(settings.pointer(&format!("{RULES}/{key}"))).unwrap_or(or);
    let base = default_class(settings);
    let of_default = |key: &str, or: f64| number(base.get(key)).unwrap_or(or);
    let least = limit("min_clearance", 0.0);
    let (to_hole, holes) = (limit("min_hole_clearance", 0.25), limit("min_hole_to_hole", 0.25));
    let mut rules = DesignRules {
        clearance: of_default("clearance", 0.2).max(least),
        track_width: of_default("track_width", 0.2),
        min_track_width: limit("min_track_width", 0.0),
        via_diameter: of_default("via_diameter", 0.6),
        via_drill: of_default("via_drill", 0.3),
        min_drill: limit("min_through_hole_diameter", 0.3),
        min_annular_ring: limit("min_via_annular_width", 0.1),
        edge_clearance: limit("min_copper_edge_clearance", 0.5),
        hole_clearance: Some(to_hole.max(holes)),
        silk_clearance: Some(limit("min_silk_clearance", 0.0)),
        component_clearance: current.component_clearance,
        cutter: current.cutter,
        lengths: current.lengths.clone(),
        teardrops: current.teardrops,
        classes: BTreeMap::new(),
        pairs: Vec::new(),
    };
    if to_hole != holes {
        notes.push(format!("KiCad asks for {to_hole} mm between holes and copper and for {holes} mm between two holes. Here it is one rule: {} mm.", to_hole.max(holes)));
    }
    // A rule nobody set stays that way.
    if current.hole_clearance.is_none() && rules.hole_clearance == Some(hole_clearance(current)) {
        rules.hole_clearance = None;
    }
    if current.silk_clearance.is_none() && rules.silk_clearance == Some(0.0) {
        rules.silk_clearance = None;
    }

    let all = classes(settings);
    let (pair_classes, list): (Vec<&Class>, Vec<&Class>) = all.iter().partition(|c| c.pair(names).is_some());

    // --- Classes --------------------------------------------------------------------------------
    let class = |name: &str, nets: Vec<String>, members: &[&Class]| NetClass {
        nets,
        clearance: members.iter().find_map(|c| c.get("clearance")).map(|c| c.max(least)),
        track_width: members.iter().find_map(|c| c.get("track_width")),
        current: current.classes.get(name).and_then(|c| c.current),
        teardrops: current.classes.get(name).and_then(|c| c.teardrops),
    };
    for c in &list {
        let mut nets: Vec<String> = c.patterns.iter().map(|p| names.electura_name(p)).collect();
        let mut seen = BTreeSet::new();
        nets.retain(|n| seen.insert(n.clone()));
        rules.classes.insert(c.name.to_string(), class(c.name, nets, &[c]));
    }
    let members = |net: &str| list.iter().copied().filter(|c| c.has(net) || (names.loose.contains(net) && c.has(&format!("/{net}")))).collect::<Vec<&Class>>();
    let agrees = |rules: &DesignRules, here: &str, there: &str| {
        let (got, want) = (rules_for(rules, here), members(there));
        let made = class("", Vec::new(), &want);
        got.class == want.first().map_or("", |c| c.name) && rules.classes.get(&got.class).is_none_or(|g| (g.clearance, g.track_width) == (made.clearance, made.track_width))
    };
    if !names.kicad.iter().all(|(here, there)| agrees(&rules, here, there)) {
        rules.classes.values_mut().for_each(|c| c.nets.clear());
        for (here, there) in &names.kicad {
            let members = members(there);
            if members.is_empty() {
                continue;
            }
            let name = members.iter().map(|c| c.name).collect::<Vec<_>>().join(", ");
            rules.classes.entry(name.clone()).or_insert_with(|| class(&name, Vec::new(), &members)).nets.push(here.clone());
        }
        notes.push("The nets of the net classes are listed one by one, because KiCad's patterns would not give the same nets here.".to_string());
    }
    let unknown: Vec<&str> = list.iter().flat_map(|c| &c.patterns).filter(|p| p.contains('\\')).copied().collect();
    if !unknown.is_empty() {
        notes.push(format!("Patterns of net classes that are not understood here, so that their nets have no class: {}.", unknown.join(", ")));
    }
    let own = |c: &Class| [("via_diameter", "vias"), ("microvia_diameter", "microvias"), ("tuning_profile", "tuning")].iter().filter(|(k, _)| c.value.get(k).is_some_and(|v| !v.is_null() && *v != "" && Some(v) != base.get(k))).map(|(_, what)| *what).collect::<Vec<_>>();
    for c in &list {
        let own = own(c);
        if !own.is_empty() {
            notes.push(format!("Net class {} has {} of its own in KiCad. They are kept for the way back and not used here.", c.name, own.join(" and ")));
        }
    }

    // --- Pairs ----------------------------------------------------------------------------------
    for c in &pair_classes {
        if let (Some(nets), Some(width), Some(gap)) = (c.pair(names), c.get("diff_pair_width"), c.get("diff_pair_gap")) {
            rules.pairs.push(DiffPair { name: c.name[PAIR.len()..].to_string(), nets, width, gap });
        }
    }
    let mut unnamed: Vec<String> = Vec::new();
    for there in names.kicad.values() {
        let Some((other, base_name)) = negative_of(there).filter(|(other, _)| names.here.contains_key(other)) else { continue };
        let nets = [names.electura_name(there), names.electura_name(&other)];
        if rules.pairs.iter().any(|p| p.nets.iter().any(|n| nets.contains(n))) {
            continue;
        }
        let members = members(there);
        let value = |key: &str, or: f64| (members.iter().find_map(|c| c.get(key)).unwrap_or_else(|| of_default(key, or)), members.iter().any(|c| c.get(key).is_some()));
        let ((width, w), (gap, g)) = (value("diff_pair_width", FACTORY_PAIR.0), value("diff_pair_gap", FACTORY_PAIR.1));
        let base_name = local_name(&base_name);
        let known = current.pairs.iter().find(|p| p.nets == nets);
        if (width, gap) == FACTORY_PAIR && !(w && g && known.is_some()) {
            unnamed.push(base_name);
            continue;
        }
        rules.pairs.push(DiffPair { name: known.map_or(base_name, |p| p.name.clone()), nets, width, gap });
    }
    if !unnamed.is_empty() {
        notes.push(format!("KiCad would take these nets for differential pairs by their names, but no net class gives them a width and gap of their own, so they are not pairs here: {}.", unnamed.join(", ")));
    }
    (rules, notes)
}

/// Everything of a project file that goes back into it: without what belongs to one computer.
fn to_keep(settings: &Value) -> Value {
    fn clean(v: &Value) -> Option<Value> {
        match v {
            Value::String(s) if is_absolute(s) => None,
            Value::Array(list) => Some(list.iter().filter_map(clean).collect()),
            Value::Object(map) => Some(Value::Object(map.iter().filter_map(|(k, v)| Some((k.clone(), clean(v)?))).collect())),
            other => Some(other.clone()),
        }
    }
    let mut out = clean(settings).unwrap_or_default();
    if let Some(map) = out.as_object_mut() {
        NOT_KEPT.iter().for_each(|k| drop(map.remove(*k)));
    }
    for (at, key) in [("/board/design_settings", "drc_exclusions"), ("/erc", "erc_exclusions"), ("/schematic", "top_level_sheets")] {
        if let Some(map) = out.pointer_mut(at).and_then(Value::as_object_mut) {
            map.remove(key);
        }
    }
    out
}

/// A path that leads somewhere on the computer the file comes from. A net name is no such thing,
/// although it starts with a slash as well: it has no folder that exists there.
fn is_absolute(text: &str) -> bool {
    let drive = text.as_bytes().get(1..3).is_some_and(|b| b[0] == b':' && (b[1] == b'\\' || b[1] == b'/'));
    drive || text.starts_with("\\\\") || text.starts_with("~/") || ["/home/", "/Users/", "/root/", "/tmp/", "/var/", "/mnt/", "/media/", "/opt/", "/usr/", "/private/", "/Volumes/"].iter().any(|p| text.starts_with(p))
}

/// Take the design rules, net classes and differential pairs of a KiCad project file (`.kicad_pro`)
/// into the project's board, which is made when there is none. The nets have to be there already:
/// import schematic and board first. Returns notes about what could not be carried over.
pub fn import_project_file(text: &str, project: &mut Project) -> Result<Vec<String>, String> {
    let settings: Value = serde_json::from_str(text).map_err(|e| format!("not a KiCad project file: {e}"))?;
    if settings.get("board").is_none() && settings.get("net_settings").is_none() && settings.get("schematic").is_none() {
        return Err("not a KiCad project file: it has no settings of a board or a schematic".to_string());
    }
    let names = Names::new(project);
    let board = project.board.get_or_insert_with(Board::default);
    let (rules, mut notes) = read(&settings, &names, &board.rules);
    board.rules = rules;
    board.foreign.insert(kept::PROJECT.to_string(), vec![to_keep(&settings).to_string()]);
    let count = |at: &str| settings.pointer(at).and_then(Value::as_array).map_or(0, Vec::len);
    let exclusions = count("/board/design_settings/drc_exclusions") + count("/erc/erc_exclusions");
    if exclusions > 0 {
        notes.push(format!("{exclusions} findings that were set aside in KiCad's checks are not carried over: they will be reported again."));
    }
    if count("/schematic/top_level_sheets") > 1 {
        notes.push("The project has several top sheets in KiCad. Only the one that was opened is here.".to_string());
    }
    notes.push("Settings of KiCad that have no counterpart here (severities of its checks, sizes for new texts, teardrops …) are kept for the way back.".to_string());
    Ok(notes)
}

// ---------------------------------------------------------------------------------------------
// Writing

/// A whole KiCad project: the schematic, the board, and the project file with the design rules and
/// net classes. Every further layout is a board of its own, `<name>-<layout>.kicad_pcb`, with its
/// own project file, because rules belong to a board. `(file name, text)`, all for one folder.
pub fn export_project(project: &Project) -> Result<Vec<(String, String)>, String> {
    let mut files = export_schematic(project)?;
    let root = files[0].0.trim_end_matches(".kicad_sch").to_string();
    if project.board.is_some() {
        files.push((format!("{root}.kicad_pcb"), export_board(project)?));
    }
    let mut used: BTreeSet<String> = files.iter().map(|(name, _)| name.to_lowercase()).collect();
    for layout in &project.layouts {
        let base = file_safe(&format!("{root}-{}", layout.board.name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(&layout.id)), "board");
        let mut stem = base.clone();
        let mut n = 2;
        while !used.insert(format!("{stem}.kicad_pcb").to_lowercase()) {
            stem = format!("{base}_{n}");
            n += 1;
        }
        // As a configuration that uses this layout sees it.
        let others = project.layouts.iter().filter(|l| l.id != layout.id).cloned().collect();
        let own = Project { board: Some(layout.board.clone()), layouts: others, ..project.clone() };
        files.push((format!("{stem}.kicad_pcb"), export_board(&own)?));
        files.extend(custom_rules(&own).map(|text| (format!("{stem}.kicad_dru"), text)));
        files.push((format!("{stem}.kicad_pro"), project_file(&own, &stem, Vec::new())));
    }
    Ok(files)
}

/// A whole KiCad project from its files, by name; `root` is the file of the top sheet.
///
/// The board is the one with the name of the project. Every other board file beside it that has no
/// schematic of its own becomes a further layout, and the configurations of the variants in it use
/// that layout. Files that are of no use here are named in a note.
pub fn import_project(files: &BTreeMap<String, String>, root: &str) -> Result<ImportResult, String> {
    let text = files.get(root).ok_or_else(|| format!("'{root}' is not among the given files"))?;
    let base = |name: &str| name.rsplit(['/', '\\']).next().unwrap_or(name).to_string();
    let stem = |name: &str| base(name).rsplit_once('.').map_or(base(name), |(s, _)| s.to_string());
    let folder = &root[..root.len() - base(root).len()];
    // Sheets are named relative to the folder of the top sheet.
    let read = |path: &str| files.get(&format!("{folder}{path}")).or_else(|| files.iter().find(|(n, _)| base(n) == base(path)).map(|(_, t)| t)).cloned();
    let ImportResult { mut project, mut warnings } = import_schematic(text, &stem(root), &read)?;

    let own = |ending: &str| files.get(&format!("{folder}{}.{ending}", stem(root)));
    let rules = |project: &mut Project, stem: &str, notes: &mut Vec<String>| -> Result<(), String> {
        let of = |ending: &str| files.get(&format!("{folder}{stem}.{ending}"));
        if let Some(text) = of("kicad_pro") {
            notes.extend(import_project_file(text, project)?);
            notes.extend(import_custom_rules(of("kicad_dru").map_or("", String::as_str), project)?);
        }
        Ok(())
    };
    if let Some(text) = own("kicad_pcb") {
        warnings.extend(import_board(text, &mut project)?.into_iter().filter(|n| own("kicad_pro").is_none() || !n.starts_with(RULES_KEPT)));
    }
    rules(&mut project, &stem(root), &mut warnings)?;

    let main = format!("{folder}{}.kicad_pcb", stem(root));
    let further = |n: &str| {
        let beside = n.strip_prefix(folder).and_then(|n| n.strip_suffix(".kicad_pcb")).filter(|s| !s.contains(['/', '\\']) && !s.starts_with("_autosave"));
        n != main && beside.is_some_and(|s| !files.contains_key(&format!("{folder}{s}.kicad_sch")))
    };
    for (name, text) in files.iter().filter(|(n, _)| further(n)) {
        let mut other = Project { board: None, ..project.clone() };
        let mut notes = import_board(text, &mut other)?;
        rules(&mut other, &stem(name), &mut notes)?;
        let title = stem(name);
        let title = title.strip_prefix(&format!("{}-", stem(root))).unwrap_or(&title).to_string();
        let id = (2..).map(|n| format!("board{n}")).find(|id| !project.layouts.iter().any(|l| l.id == *id)).expect("numbers do not end");
        // Its footprints and its configurations are the project's.
        project.footprints = other.footprints;
        project.configurations = other.configurations;
        for variant in names_in(&sexpr::parse(text)?) {
            configuration(&mut project, &variant).layout = Some(id.clone());
        }
        if let Some(mut board) = other.board {
            board.name = Some(title.clone());
            project.layouts.push(Layout { id, board });
        }
        warnings.extend(notes.into_iter().filter(|n| !n.starts_with(RULES_KEPT)).map(|n| format!("{title}: {n}")));
    }
    let variants = own("kicad_pro").and_then(|t| serde_json::from_str::<Value>(t).ok()).map(|v| v["schematic"]["variants"].clone());
    for name in variants.iter().flat_map(|v| v.as_array().into_iter().flatten()).filter_map(|v| v["name"].as_str()).filter(|n| !n.is_empty()) {
        configuration(&mut project, name);
    }
    if !project.configurations.is_empty() {
        warnings.push("The variants are configurations here. KiCad's design without a variant is not one of them; add one if you build it as well.".to_string());
    }
    let useful = |n: &str| [".kicad_sch", ".kicad_pro", ".kicad_dru"].iter().any(|e| n.ends_with(e)) || n == main || further(n);
    let other: Vec<&str> = files.keys().map(String::as_str).filter(|n| !useful(n)).collect();
    if !other.is_empty() {
        warnings.push(format!("Not used: {}.", other.join(", ")));
    }
    Ok(ImportResult { project, warnings })
}

/// The text of the project file of `project`'s board. `sheets` is KiCad's list of the sheets.
pub(crate) fn project_file(project: &Project, stem: &str, sheets: Vec<Value>) -> String {
    let kept = project.board.as_ref().and_then(|b| b.foreign.get(kept::PROJECT)).and_then(|l| l.first()).and_then(|t| serde_json::from_str::<Value>(t).ok());
    let mut doc = kept.clone().unwrap_or_else(|| json!({ "schematic": { "legacy_lib_dir": "", "legacy_lib_list": [] }, "text_variables": {} }));
    if let Some(board) = &project.board {
        write_rules(&mut doc, project, board, kept.is_none());
    }
    doc["meta"] = json!({ "filename": format!("{stem}.kicad_pro"), "version": 3 });
    doc["sheets"] = Value::Array(sheets);
    let variants: Vec<Value> = variants(project).iter().map(|v| json!({ "name": v.name, "description": "" })).collect();
    if variants.is_empty() {
        object(&mut doc, "/schematic").remove("variants");
    } else {
        doc["schematic"]["variants"] = Value::Array(variants);
    }
    let mut text = serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_string());
    text.push('\n');
    text
}

/// The object at a path like `/board/design_settings`, made where it is missing.
fn object<'a>(doc: &'a mut Value, path: &str) -> &'a mut Map<String, Value> {
    let mut at = doc;
    for key in path.split('/').filter(|k| !k.is_empty()) {
        if !at.is_object() {
            *at = json!({});
        }
        at = &mut at[key];
    }
    if !at.is_object() {
        *at = json!({});
    }
    at.as_object_mut().expect("just made")
}

fn write_rules(doc: &mut Value, project: &Project, board: &Board, fresh: bool) {
    let names = Names::new(project);
    let rules = &board.rules;
    let was = read(doc, &names, rules).0;
    let differ = |a: f64, b: f64| fresh || (a - b).abs() > 1e-6;

    // --- Constraints ----------------------------------------------------------------------------
    let limits = object(doc, RULES);
    for (key, is, was) in [
        ("min_track_width", rules.min_track_width, was.min_track_width),
        ("min_through_hole_diameter", rules.min_drill, was.min_drill),
        ("min_via_annular_width", rules.min_annular_ring, was.min_annular_ring),
        ("min_copper_edge_clearance", rules.edge_clearance, was.edge_clearance),
        ("min_hole_clearance", hole_clearance(rules), hole_clearance(&was)),
        ("min_hole_to_hole", hole_clearance(rules), hole_clearance(&was)),
        ("min_silk_clearance", rules.silk_clearance.unwrap_or(0.0), was.silk_clearance.unwrap_or(0.0)),
    ] {
        if differ(is, was) {
            limits.insert(key.to_string(), json!(r6(is)));
        }
    }
    if fresh {
        limits.insert("min_via_diameter".to_string(), json!(r6(rules.min_drill + 2.0 * rules.min_annular_ring)));
    }
    let lowest = rules.classes.values().filter_map(|c| c.clearance).fold(rules.clearance, f64::min);
    if fresh || number(limits.get("min_clearance")).is_some_and(|v| v > lowest + 1e-6) {
        limits.insert("min_clearance".to_string(), json!(if fresh { 0.0 } else { r6(lowest) }));
    }

    // --- Net classes ----------------------------------------------------------------------------
    let same = |a: &NetClass, b: &NetClass| (&a.nets, a.clearance, a.track_width) == (&b.nets, b.clearance, b.track_width);
    let classes_same = !fresh && rules.classes.len() == was.classes.len() && rules.classes.iter().all(|(n, c)| was.classes.get(n).is_some_and(|w| same(c, w)));
    let close = |a: &DiffPair, b: &DiffPair| a.nets == b.nets && !differ(a.width, b.width) && !differ(a.gap, b.gap);
    let pairs_same = !fresh && rules.pairs.len() == was.pairs.len() && rules.pairs.iter().all(|p| was.pairs.iter().any(|w| close(p, w)));
    let default_changes: Vec<(&str, f64)> = [
        ("clearance", rules.clearance, was.clearance),
        ("track_width", rules.track_width, was.track_width),
        ("via_diameter", rules.via_diameter, was.via_diameter),
        ("via_drill", rules.via_drill, was.via_drill),
    ]
    .into_iter()
    .filter(|(_, is, was)| differ(*is, *was))
    .map(|(k, is, _)| (k, r6(is)))
    .collect();
    if classes_same && pairs_same && default_changes.is_empty() {
        return;
    }

    let nets = object(doc, "/net_settings");
    let of_class = |v: &Value, name: &str| match v {
        Value::Array(list) => list.iter().any(|c| c == name),
        one => one == name,
    };
    let old: Vec<Value> = nets.get("classes").and_then(Value::as_array).cloned().unwrap_or_default();
    let old_names: Vec<String> = classes(&json!({ "net_settings": nets.clone() })).iter().map(|c| c.name.to_string()).collect();
    let old_class = |name: &str| old.iter().find(|c| c["name"] == name).cloned();
    let is_pair_class = |name: &str| name.starts_with(PAIR) && old_class(name).is_some_and(|c| c.get("clearance").is_none() && c.get("track_width").is_none());

    let mut patterns: Vec<Value> = nets.get("netclass_patterns").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut assigned: Map<String, Value> = nets.get("netclass_assignments").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut order: Vec<Value> = Vec::new();

    // Pairs first: what they say about width and gap goes before the class of the nets.
    let drop_class = |name: &str, patterns: &mut Vec<Value>| patterns.retain(|p| !of_class(&p["netclass"], name));
    if pairs_same {
        order.extend(old_names.iter().filter(|n| is_pair_class(n)).filter_map(|n| old_class(n)));
    } else {
        old_names.iter().filter(|n| is_pair_class(n)).for_each(|n| drop_class(n, &mut patterns));
        // What the names and classes of the nets give by themselves needs no class.
        let by_name = |p: &DiffPair| was.pairs.iter().any(|w| close(p, w)) && !old_names.iter().any(|n| is_pair_class(n) && n[PAIR.len()..] == p.name);
        for p in rules.pairs.iter().filter(|p| fresh || !by_name(p)) {
            let name = format!("{PAIR}{}", p.name);
            order.push(json!({ "name": name, "diff_pair_width": r6(p.width), "diff_pair_gap": r6(p.gap) }));
            patterns.extend(p.nets.iter().map(|n| json!({ "netclass": name, "pattern": names.kicad_name(n) })));
        }
    }
    if classes_same {
        order.extend(old_names.iter().filter(|n| !is_pair_class(n)).filter_map(|n| old_class(n)));
    } else {
        old_names.iter().filter(|n| !is_pair_class(n)).for_each(|n| drop_class(n, &mut patterns));
        assigned.clear();
        for (name, class) in rules.classes.iter().filter(|(n, _)| *n != DEFAULT) {
            let mut value = old_class(name).unwrap_or_else(|| json!({ "name": name }));
            for (key, v) in [("clearance", class.clearance), ("track_width", class.track_width)] {
                match (v, value.as_object_mut()) {
                    (Some(v), Some(map)) => drop(map.insert(key.to_string(), json!(r6(v)))),
                    (None, Some(map)) => drop(map.remove(key)),
                    _ => {}
                }
            }
            if let Some(map) = value.as_object_mut() {
                map.remove("nets");
            }
            order.push(value);
            let mine: BTreeSet<&str> = names.kicad.keys().filter(|n| rules_for(rules, n).class == *name).map(String::as_str).collect();
            patterns.extend(names.patterns_for(&class.nets, &mine).into_iter().map(|p| json!({ "netclass": name, "pattern": p })));
        }
    }
    for (i, class) in order.iter_mut().enumerate() {
        class["priority"] = json!(i);
    }
    let mut default = old_class(DEFAULT).unwrap_or_else(|| json!({ "name": DEFAULT, "diff_pair_width": FACTORY_PAIR.0, "diff_pair_gap": FACTORY_PAIR.1 }));
    default["priority"] = json!(LAST);
    default_changes.iter().for_each(|(k, v)| default[*k] = json!(v));
    order.insert(0, default);
    nets.insert("classes".to_string(), Value::Array(order));
    nets.insert("netclass_patterns".to_string(), Value::Array(patterns));
    nets.insert("netclass_assignments".to_string(), if assigned.is_empty() { Value::Null } else { Value::Object(assigned) });
    nets.insert("meta".to_string(), json!({ "version": 4 }));
}

// ---------------------------------------------------------------------------------------------
// Custom rules

/// The rules of a `.kicad_dru` file, each as its own text.
fn split_rules(text: &str) -> Vec<String> {
    let (mut out, mut depth, mut start, mut quoted, mut comment) = (Vec::new(), 0usize, 0, false, false);
    for (i, c) in text.char_indices() {
        match c {
            '\n' => comment = false,
            _ if comment => {}
            '"' => quoted = !quoted,
            _ if quoted => {}
            '#' if depth == 0 || text[..i].ends_with(char::is_whitespace) => comment = true,
            '(' => {
                if depth == 0 {
                    start = i;
                }
                depth += 1;
            }
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    out.push(text[start..=i].to_string());
                }
            }
            _ => {}
        }
    }
    out
}

/// A length like `0.25mm` or `10mil`.
fn length(text: &str) -> Option<f64> {
    let at = text.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(text.len());
    let v: f64 = text[..at].trim().parse().ok()?;
    let scale = match text[at..].trim() {
        "mm" | "" => 1.0,
        "um" => 1e-3,
        "mil" | "mils" => 0.0254,
        "in" => 25.4,
        "cm" => 10.0,
        _ => return None,
    };
    Some(r6(v * scale))
}

enum Rule {
    Components(f64),
    Length(LengthRule),
}

/// A custom rule that has a counterpart here.
fn known_rule(text: &str, names: &Names) -> Option<Rule> {
    let item = sexpr::parse(text).ok()?;
    let constraint = item.child("constraint").filter(|_| item.children("constraint").count() == 1)?;
    if item.args().iter().skip(1).any(|a| !matches!(a.tag(), Some("constraint" | "condition"))) {
        return None;
    }
    let bound = |key: &str| constraint.child_text(key).and_then(length);
    let bounds: Vec<&str> = constraint.args().iter().filter_map(|a| a.tag()).filter(|t| *t != "opt").collect();
    let Some(condition) = item.child("condition") else {
        return (constraint.arg_text(0) == Some("courtyard_clearance") && bounds == ["min"]).then(|| bound("min").map(Rule::Components)).flatten();
    };
    // `A.NetName == '/D0' || A.NetName == '/D1'`
    let nets: Vec<String> = condition
        .arg_text(0)?
        .split("||")
        .map(|t| {
            let (left, right) = t.split_once("==")?;
            let name = right.trim().strip_prefix('\'')?.strip_suffix('\'')?;
            (left.trim() == "A.NetName" && !name.contains(['*', '?', '\'', '&'])).then(|| names.electura_name(name))
        })
        .collect::<Option<_>>()?;
    let rule = match (constraint.arg_text(0)?, &bounds[..]) {
        ("length", ["min", "max"] | ["max", "min"]) => {
            let (min, max) = (bound("min")?, bound("max")?);
            LengthRule { nets, target: Some(r6((min + max) / 2.0)), tolerance: r6((max - min) / 2.0) }
        }
        ("skew", ["max"]) => LengthRule { nets, target: None, tolerance: bound("max")? },
        _ => return None,
    };
    Some(Rule::Length(rule))
}

/// Take the custom rules of a `.kicad_dru` file into the project's board: the distance between
/// components and nets of the same length. The others are kept as they are. An empty text stands
/// for a project without such a file. Returns notes.
pub fn import_custom_rules(text: &str, project: &mut Project) -> Result<Vec<String>, String> {
    let names = Names::new(project);
    let board = project.board.get_or_insert_with(Board::default);
    // Without a rule KiCad lets courtyards touch.
    board.rules.component_clearance = 0.0;
    board.rules.lengths.clear();
    let mut other: Vec<String> = Vec::new();
    for rule in split_rules(text) {
        match known_rule(&rule, &names) {
            Some(Rule::Components(v)) => board.rules.component_clearance = v,
            Some(Rule::Length(l)) => board.rules.lengths.push(l),
            None if rule.starts_with("(version") => {}
            None => other.push(rule),
        }
    }
    let notes = match other.len() {
        0 => Vec::new(),
        1 => vec!["1 custom rule is kept for the way back to KiCad. The checks here do not know it.".to_string()],
        n => vec![format!("{n} custom rules are kept for the way back to KiCad. The checks here do not know them.")],
    };
    if other.is_empty() {
        board.foreign.remove(kept::RULES);
    } else {
        board.foreign.insert(kept::RULES.to_string(), other);
    }
    Ok(notes)
}

/// The text of the `.kicad_dru` file of the project's board; `None` when it needs none.
pub(crate) fn custom_rules(project: &Project) -> Option<String> {
    let board = project.board.as_ref()?;
    let names = Names::new(project);
    let mm = |v: f64| atom(&format!("{}mm", r6(v)));
    let rule = |name: &str, condition: Option<String>, kind: &str, bounds: &[(&str, f64)]| {
        let mut constraint = vec![atom(kind)];
        constraint.extend(bounds.iter().map(|(k, v)| node(k, vec![mm(*v)])));
        let mut items: Vec<Sexpr> = vec![string(name)];
        items.extend(condition.map(|c| node("condition", vec![string(&c)])));
        items.push(node("constraint", constraint));
        sexpr::to_string(&node("rule", items))
    };
    let mut out: Vec<String> = Vec::new();
    if board.rules.component_clearance > 0.0 {
        out.push(rule("Distance between components", None, "courtyard_clearance", &[("min", board.rules.component_clearance)]));
    }
    for (i, l) in board.rules.lengths.iter().filter(|l| !l.nets.is_empty()).enumerate() {
        let condition = l.nets.iter().map(|n| format!("A.NetName == '{}'", names.kicad_name(n))).collect::<Vec<_>>().join(" || ");
        let (kind, bounds) = match l.target {
            Some(t) => ("length", vec![("min", (t - l.tolerance).max(0.0)), ("max", t + l.tolerance)]),
            None => ("skew", vec![("max", l.tolerance)]),
        };
        out.push(rule(&format!("Same length {}", i + 1), Some(condition), kind, &bounds));
    }
    // The last rule that applies counts, so those of the project come after ours.
    out.extend(board.foreign.get(kept::RULES).into_iter().flatten().map(|r| format!("{r}\n")));
    (!out.is_empty()).then(|| format!("(version 1)\n{}", out.concat()))
}
