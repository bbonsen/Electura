//! A design against the library: what is not from it, and what is no longer as the library has it.
//!
//! A part is compared with what the library says now. That shows both a library that went on since the
//! part was placed and a part that somebody changed in the design; which of the two it was does not
//! matter for what to do, and nothing has to be kept in the project for it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use electura_core::netlist::{natural_cmp, Component, Netlist, Severity};
use electura_core::proposal::{Change, Proposal};
use electura_core::{Footprint, Project, Symbol};
use serde::{Deserialize, Serialize};

use super::{Approved, NUMBER};
use crate::part::plain;

/// What the ids of symbols from the library's own folder begin with.
pub const OWN: &str = "team:";

/// Drawings the host has at hand, by what the library calls them (`Approved::symbol`, `::footprint`).
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Drawings {
    pub symbols: BTreeMap<String, Symbol>,
    /// Only those from the library's own folder: others do not change with the library.
    pub footprints: BTreeMap<String, Footprint>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    pub refs: Vec<String>,
    /// The parts on their sheets, as `<path>|<part id>`.
    pub sources: Vec<String>,
    /// The number in the library it is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// [`take`] can put it right.
    pub can_take: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub findings: Vec<Finding>,
    /// Fitted components, and how many of them are as the library has them.
    pub parts: usize,
    pub good: usize,
}

struct Shelf<'a> {
    by_number: HashMap<String, &'a Approved>,
    /// By the maker's number; nothing where several have the same.
    by_mpn: HashMap<String, Option<&'a Approved>>,
}

impl<'a> Shelf<'a> {
    fn new(parts: &'a [Approved]) -> Shelf<'a> {
        let mut by_mpn: HashMap<String, Option<&Approved>> = HashMap::new();
        for p in parts.iter().filter(|p| p.approved) {
            if let Some(mpn) = p.props.get("mpn").map(|m| plain(m)).filter(|m| !m.is_empty()) {
                by_mpn.entry(mpn).and_modify(|e| *e = None).or_insert(Some(p));
            }
        }
        Shelf { by_number: parts.iter().map(|p| (plain(&p.number), p)).collect(), by_mpn }
    }
}

fn prop<'c>(c: &'c Component, key: &str) -> &'c str {
    c.props.get(key).map_or("", |v| v.trim())
}

fn looked_at(netlist: &Netlist) -> impl Iterator<Item = &Component> {
    netlist.components.iter().filter(|c| !c.dnp && !c.reference.starts_with('#'))
}

/// `Package_SO:SO-8` and `kicad:Package_SO:SO-8` are one footprint.
fn bare(footprint: &str) -> &str {
    footprint.trim().strip_prefix("kicad:").unwrap_or(footprint.trim())
}

fn same_footprint(a: &str, b: &str) -> bool {
    let (a, b) = (bare(a), bare(b));
    a == b || (a.contains(':') != b.contains(':') && a.rsplit(':').next() == b.rsplit(':').next())
}

fn same_drawing(a: &Footprint, b: &Footprint) -> bool {
    a.pads == b.pads && a.graphics == b.graphics
}

fn pins(s: &Symbol) -> BTreeSet<&str> {
    s.pins.iter().map(|p| p.number.as_str()).collect()
}

/// What is to become of a symbol.
enum SymbolNow {
    Same,
    /// It was drawn anew in the library.
    Drawn,
    /// The design uses one with other pins.
    Other,
}

fn symbol_now(project: &Project, c: &Component, p: &Approved, drawings: &Drawings) -> SymbolNow {
    let (Some(theirs), Some(ours)) = (drawings.symbols.get(&p.symbol), project.symbols.get(&c.symbol)) else { return SymbolNow::Same };
    if theirs.id == ours.id {
        let same = ours.pins == theirs.pins && ours.graphics == theirs.graphics && ours.units == theirs.units;
        // One that comes with the app or with KiCad may change without the library.
        return if same || !theirs.id.starts_with(OWN) { SymbolNow::Same } else { SymbolNow::Drawn };
    }
    if pins(ours) == pins(theirs) { SymbolNow::Same } else { SymbolNow::Other }
}

/// How people call a property.
fn called(key: &str) -> &str {
    match key {
        "mpn" => "part number of the maker",
        "lcsc" => "LCSC number",
        "mouser" => "Mouser number",
        "digikey" => "Digi-Key number",
        k => k,
    }
}

fn short(text: &str) -> String {
    if text.chars().count() > 60 { text.chars().take(57).collect::<String>() + "…" } else { text.to_string() }
}

/// What differs, in words. What the library says nothing about is for the design to choose.
fn differences(project: &Project, c: &Component, p: &Approved, drawings: &Drawings) -> Vec<String> {
    let mut out = Vec::new();
    let mut compare = |what: &str, here: &str, there: &str| {
        out.push(if here.is_empty() { format!("{what} {} is missing here", short(there)) } else { format!("{what} is {} here and {} there", short(here), short(there)) });
    };
    if !p.value.is_empty() && c.value.trim() != p.value {
        compare("value", c.value.trim(), &p.value);
    }
    if !p.footprint.is_empty() && !same_footprint(&c.footprint, &p.footprint) {
        compare("footprint", &c.footprint, &p.footprint);
    }
    for (k, v) in p.props.iter().filter(|(k, v)| !v.is_empty() && prop(c, k) != v.as_str()) {
        compare(called(k), prop(c, k), v);
    }
    match symbol_now(project, c, p, drawings) {
        SymbolNow::Same => {}
        SymbolNow::Drawn => out.push("its symbol was drawn anew".into()),
        SymbolNow::Other => out.push("its symbol has other pins than the one in the library".into()),
    }
    if let (Some(theirs), Some(ours)) = (drawings.footprints.get(&p.footprint), project.footprints.get(&c.footprint)) {
        if same_footprint(&c.footprint, &p.footprint) && !same_drawing(ours, theirs) {
            out.push("its footprint was drawn anew".into());
        }
    }
    out
}

/// `R1, R2, R3 and 7 more`.
fn names(refs: &[String]) -> String {
    const SHOWN: usize = 5;
    match refs {
        [] => String::new(),
        [one] => one.clone(),
        _ if refs.len() <= SHOWN => format!("{} and {}", refs[..refs.len() - 1].join(", "), refs[refs.len() - 1]),
        _ => format!("{} and {} more", refs[..SHOWN].join(", "), refs.len() - SHOWN),
    }
}

/// Hold a design against the library. The netlist is that of the configuration: what is not fitted is
/// not looked at. `parts` may be the whole library or those with the numbers of the design.
pub fn check(project: &Project, netlist: &Netlist, parts: &[Approved], drawings: &Drawings) -> Checked {
    let shelf = Shelf::new(parts);
    let mut out = Checked::default();
    // What is said of several parts in the same words is said once.
    let mut said: BTreeMap<(Severity, &'static str, String, Option<String>), Vec<&Component>> = BTreeMap::new();
    for c in looked_at(netlist) {
        out.parts += 1;
        let number = prop(c, NUMBER);
        let mut say = |severity, code, text: String, number: Option<&str>| said.entry((severity, code, text, number.map(String::from))).or_default().push(c);
        if number.is_empty() {
            match shelf.by_mpn.get(&plain(prop(c, "mpn"))).copied().flatten() {
                Some(p) => say(Severity::Info, "without-number", format!("in the library as {}, but without that number here.", p.number), Some(&p.number)),
                None => say(Severity::Warning, "not-in-library", [c.value.trim(), prop(c, "mpn")].into_iter().find(|t| !t.is_empty()).map_or_else(String::new, |t| format!(" ({})", short(t))), None),
            }
            continue;
        }
        let Some(p) = shelf.by_number.get(&plain(number)) else {
            say(Severity::Warning, "unknown-number", format!("the number {}, which the library does not have or no longer has.", short(number)), None);
            continue;
        };
        if !p.approved {
            say(Severity::Warning, "not-approved", format!("{}, which the library calls \"{}\".", p.number, p.status), None);
            continue;
        }
        match &differences(project, c, p, drawings)[..] {
            [] => out.good += 1,
            list => say(Severity::Warning, "differs", format!("{}: {}.", p.number, list.join("; ")), Some(&p.number)),
        }
    }
    for ((severity, code, text, number), mut parts) in said {
        parts.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));
        let refs: Vec<String> = parts.iter().map(|c| c.reference.clone()).collect();
        let (who, one) = (names(&refs), refs.len() == 1);
        let message = match code {
            "without-number" => format!("{who} {} {text}", if one { "is" } else { "are" }),
            "not-in-library" => format!("{who}{text} {} not from the library.", if one { "is" } else { "are" }),
            "unknown-number" => format!("{who} {} {text}", if one { "has" } else { "have" }),
            "not-approved" => format!("{who} {} {text}", if one { "is" } else { "are" }),
            _ => format!("{who} {} from {text}", if one { "differs" } else { "differ" }),
        };
        out.findings.push(Finding { severity, code, message, sources: parts.iter().flat_map(|c| c.sources()).collect(), refs, can_take: number.is_some(), number });
    }
    out.findings.sort_by(|a, b| a.severity.cmp(&b.severity).then_with(|| natural_cmp(&a.refs[0], &b.refs[0])));
    out
}

/// What becomes of the parts that share the same items.
struct Taken {
    refs: Vec<String>,
    what: String,
    /// The pins of the new symbol are in other places.
    moved: bool,
}

/// Properties that say what to buy: those of another part would order the wrong one.
const BUYING: &[&str] = &["mpn", "manufacturer", "datasheet", "lcsc", "mouser", "digikey"];

/// Make parts of a design what the library says, as a proposal. `assign` says by reference which number a
/// part gets; the others keep theirs, and those without one get it when the maker's number tells. With
/// `refs`, only those are looked at.
pub fn take(project: &Project, netlist: &Netlist, parts: &[Approved], drawings: &Drawings, refs: Option<&[String]>, assign: &BTreeMap<String, String>) -> Result<Proposal, String> {
    let shelf = Shelf::new(parts);
    if let Some(r) = assign.keys().find(|r| !netlist.components.iter().any(|c| c.reference == **r)) {
        return Err(format!("There is no part {r} in the design."));
    }
    let mut after = project.clone();
    // Several references can be one part on a sheet that is used more than once.
    let mut changes: BTreeMap<Vec<String>, Taken> = BTreeMap::new();
    let mut left = Vec::new();
    for c in looked_at(netlist).filter(|c| refs.is_none_or(|r| r.contains(&c.reference))) {
        let chosen = assign.get(&c.reference);
        if !assign.is_empty() && chosen.is_none() {
            continue;
        }
        let old = prop(c, NUMBER);
        let p = match chosen.map(String::as_str).unwrap_or(old) {
            "" => shelf.by_mpn.get(&plain(prop(c, "mpn"))).copied().flatten(),
            n => shelf.by_number.get(&plain(n)).copied(),
        };
        let p = match (p, chosen) {
            (Some(p), _) if p.approved => p,
            (_, Some(n)) => return Err(format!("The library has no approved part {n}.")),
            _ => continue,
        };
        let different = differences(project, c, p, drawings);
        if different.is_empty() && plain(old) == plain(&p.number) {
            continue;
        }
        let mut items: Vec<String> = c.units.iter().map(|u| format!("s:{}/{}", u.sheet, u.part)).collect();
        let now = symbol_now(project, c, p, drawings);
        let symbol = match now { SymbolNow::Same => None, _ => drawings.symbols.get(&p.symbol) };
        if let Some(s) = symbol.filter(|s| c.units.iter().any(|u| u.unit > s.units.max(1))) {
            left.push(format!("{}: the symbol {} has fewer units than are drawn.", c.reference, s.name));
            continue;
        }
        let mut moved = false;
        if let Some(s) = symbol {
            let places = |s: &Symbol| s.pins.iter().map(|p| (p.number.clone(), p.x.to_bits(), p.y.to_bits(), p.unit)).collect::<BTreeSet<_>>();
            moved = project.symbols.get(&c.symbol).is_none_or(|old| places(old) != places(s));
            after.symbols.insert(s.id.clone(), s.clone());
            items.push(format!("sym:{}", s.id));
        }
        // The name the project has it under stays, so that the board keeps it.
        let footprint = if p.footprint.is_empty() || (same_footprint(&c.footprint, &p.footprint) && !c.footprint.is_empty()) { c.footprint.clone() } else { p.footprint.clone() };
        if let Some(f) = drawings.footprints.get(&p.footprint).filter(|f| project.footprints.get(&footprint).is_none_or(|old| !same_drawing(old, f))) {
            after.footprints.insert(footprint.clone(), Footprint { id: footprint.clone(), ..f.clone() });
            items.push(format!("fp:{footprint}"));
        }
        let other = plain(old) != plain(&p.number) && plain(prop(c, "mpn")) != p.props.get("mpn").map_or_else(String::new, |m| plain(m));
        for u in &c.units {
            let Some(part) = after.sheets.iter_mut().find(|s| s.id == u.sheet).and_then(|s| s.parts.iter_mut().find(|x| x.id == u.part)) else { continue };
            if let Some(s) = symbol {
                part.symbol.clone_from(&s.id);
            }
            if !p.value.is_empty() {
                part.value.clone_from(&p.value);
            }
            if other {
                // One the symbol has would come back, so it is written over with nothing.
                let from_symbol = after.symbols.get(&part.symbol).map(|s| s.props.clone()).unwrap_or_default();
                for k in BUYING {
                    part.props.remove(*k);
                    if from_symbol.contains_key(*k) {
                        part.props.insert(k.to_string(), String::new());
                    }
                }
            }
            part.props.extend(p.for_part());
            if !footprint.is_empty() {
                part.props.insert("footprint".into(), footprint.clone());
            }
        }
        items.sort();
        items.dedup();
        let what = if plain(old) != plain(&p.number) {
            // Another value or footprint is what one must not overlook.
            let was = |what: &str, here: &str, same: bool| if same || here.is_empty() { String::new() } else { format!("; its {what} was {}", short(here)) };
            let value = was("value", c.value.trim(), p.value.is_empty() || c.value.trim() == p.value);
            let pads = was("footprint", &c.footprint, p.footprint.is_empty() || same_footprint(&c.footprint, &p.footprint));
            format!("becomes {} ({}){value}{pads}", p.number, short(&p.name))
        } else {
            format!("as {} is now: {}", p.number, different.join("; "))
        };
        changes.entry(items).or_insert_with(|| Taken { refs: vec![], what, moved }).refs.push(c.reference.clone());
    }
    let mut list: Vec<(Vec<String>, Taken)> = changes.into_iter().collect();
    for (_, t) in &mut list {
        t.refs.sort_by(|a, b| natural_cmp(a, b));
    }
    list.sort_by(|a, b| natural_cmp(&a.1.refs[0], &b.1.refs[0]));
    let count: usize = list.iter().map(|(_, t)| t.refs.len()).sum();
    let moved = list.iter().any(|(_, t)| t.moved);
    let note = |moved| if moved { ". Its pins are in other places: look at the wires" } else { "" };
    let changes: Vec<Change> = list.into_iter().map(|(items, t)| Change { id: t.refs[0].clone(), kind: "change".into(), text: format!("{} {}{}", names(&t.refs), t.what, note(t.moved)), items }).collect();
    let mut summary = match changes.len() {
        0 => "There is nothing to take over from the library.".to_string(),
        _ => "Value, footprint, numbers and fields as the library has them. The board follows when it is updated from the schematic.".to_string(),
    };
    if moved {
        summary += " Where pins have moved, wires may no longer reach them.";
    }
    for l in left {
        summary += &format!(" {l}");
    }
    Ok(Proposal { title: format!("{count} {} from the library", if count == 1 { "part" } else { "parts" }), summary, project: after, changes })
}
