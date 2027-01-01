//! KiCad's variants (KiCad 10) ⇄ [`Configuration`]s.
//!
//! A variant says of a symbol or a footprint what is different about it: not fitted, another value,
//! not in the parts list. A configuration says which components are fitted, and which layout it
//! uses. What they have in common is carried over, by the name of the variant; the rest is kept in
//! [`Configuration::foreign`] for the way back and named in a note, because nothing in Electura goes by
//! it. A board file has the variants that are built on it.
//!
//! Variants are written only when the project has configurations: a file with them needs KiCad 10.

use std::collections::{BTreeMap, BTreeSet};

use crate::kept::line;
use crate::util::{node, string, yes_no};
use electura_core::netlist::netlist;
use electura_core::sexpr::{self, Sexpr};
use electura_core::{Configuration, Project};

/// KiCad has this name for the design without a variant.
const RESERVED: &str = "Default";
const INSTEAD: &str = "Default configuration";

/// A configuration as KiCad gets it.
pub(crate) struct Variant {
    pub name: String,
    /// Whether the board of the project is its layout.
    pub on_board: bool,
    /// Component → fitted or not, where that differs from the project as it is, under every key of
    /// [`electura_core::BoardComponent::source`] the component may have.
    pub fitted: BTreeMap<String, bool>,
    /// What else KiCad's file said, see [`Configuration::foreign`].
    pub foreign: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

/// Where what variants say is kept: of a symbol in the schematic, and of a footprint on the board.
pub(crate) const SYMBOL: &str = "kicad";
pub(crate) const ON_BOARD: &str = "kicad-board";

/// From this version on, a schematic file means `in_bom` of a variant as it is written. Of older files,
/// and those of Electura are among them, KiCad takes it for the opposite.
pub(crate) const MARKS_AS_WRITTEN: f64 = 20_260_306.0;

pub(crate) fn variants(project: &Project) -> Vec<Variant> {
    if project.configurations.is_empty() {
        return Vec::new();
    }
    let elsewhere = |c: &Configuration| c.layout.as_ref().is_some_and(|id| project.layouts.iter().any(|l| l.id == *id));
    // The layout a project was resolved for is no longer among the others: then the board is that
    // one, and not the first layout.
    let resolved = project.configurations.iter().any(|c| c.layout.is_some() && !elsewhere(c));
    // KiCad's schematic says what is fitted without looking at a board. What a layout leaves out is
    // therefore a difference of the variants that use it.
    let schematic = Project { board: None, ..project.clone() };
    let base: BTreeMap<String, bool> = netlist(&schematic).components.into_iter().map(|c| (c.reference, c.dnp)).collect();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let one = |c: &Configuration| {
        let wanted = if c.name.trim().eq_ignore_ascii_case(RESERVED) { INSTEAD.to_string() } else { c.name.trim().to_string() };
        let wanted = if wanted.is_empty() { c.id.clone() } else { wanted };
        let mut name = wanted.clone();
        let mut n = 2;
        while !used.insert(name.to_lowercase()) {
            name = format!("{wanted} {n}");
            n += 1;
        }
        let mut seen = project.clone();
        seen.fitting = c.fitted.clone();
        if let Some(layout) = c.layout.as_ref().and_then(|id| project.layouts.iter().find(|l| l.id == *id)) {
            seen.board = Some(layout.board.clone());
        }
        let fitted = netlist(&seen).components.iter().filter(|c| base.get(&c.reference) != Some(&c.dnp)).flat_map(|c| c.sources().into_iter().map(|s| (s, !c.dnp))).collect();
        Variant { name, on_board: if resolved { c.layout.is_some() && !elsewhere(c) } else { c.layout.is_none() }, fitted, foreign: c.foreign.clone() }
    };
    project.configurations.iter().map(one).collect()
}

/// `(variant (name "Lite") (dnp yes))` for each variant that treats a component differently. `sources` are
/// the keys it may have.
pub(crate) fn variant_nodes<'a>(variants: impl Iterator<Item = &'a Variant>, sources: &[String], kind: &str) -> Vec<Sexpr> {
    let one = |v: &Variant| {
        let fitted = sources.iter().find_map(|s| v.fitted.get(s));
        let kept: Vec<Sexpr> = v.foreign.get(kind).and_then(|of| sources.iter().find_map(|s| of.get(s))).into_iter().flatten().filter_map(|t| sexpr::parse(t).ok()).collect();
        if fitted.is_none() && kept.is_empty() {
            return None;
        }
        let mut items = vec![node("name", vec![string(&v.name)])];
        items.extend(fitted.map(|fitted| yes_no("dnp", !fitted)));
        items.extend(kept.iter().map(|k| if kind == SYMBOL { other_mark(k) } else { k.clone() }));
        Some(node("variant", items))
    };
    variants.filter_map(one).collect()
}

/// `in_bom` the other way round, see [`MARKS_AS_WRITTEN`].
fn other_mark(item: &Sexpr) -> Sexpr {
    if item.tag() == Some("in_bom") { yes_no("in_bom", !item.has_flag("yes")) } else { item.clone() }
}

/// What an item of a KiCad file says about one variant.
pub(crate) struct Said {
    pub name: String,
    pub dnp: Option<bool>,
    /// What it says besides.
    pub more: Vec<Sexpr>,
}

/// `old_marks`: the file is from before [`MARKS_AS_WRITTEN`].
pub(crate) fn said(item: &Sexpr, old_marks: bool) -> Vec<Said> {
    let one = |v: &Sexpr| {
        Some(Said {
            name: v.child_text("name").filter(|n| !n.is_empty())?.to_string(),
            dnp: v.child_text("dnp").map(|d| d == "yes"),
            more: v.args().iter().filter(|a| a.tag().is_some_and(|t| !matches!(t, "name" | "dnp"))).map(|a| if old_marks { other_mark(a) } else { a.clone() }).collect(),
        })
    };
    item.children("variant").filter_map(one).collect()
}

fn name_here(variant: &str) -> &str {
    if variant == INSTEAD { RESERVED } else { variant }
}

pub(crate) fn has_configuration(project: &Project, variant: &str) -> bool {
    project.configurations.iter().any(|c| c.name == name_here(variant))
}

/// The configuration of a variant, made when the project has none of that name.
pub(crate) fn configuration<'a>(project: &'a mut Project, variant: &str) -> &'a mut Configuration {
    let name = name_here(variant);
    let at = project.configurations.iter().position(|c| c.name == name).unwrap_or_else(|| {
        let id = (1..).map(|n| format!("c{n}")).find(|id| !project.configurations.iter().any(|c| c.id == *id)).expect("numbers do not end");
        project.configurations.push(Configuration { id, name: name.to_string(), ..Default::default() });
        project.configurations.len() - 1
    });
    &mut project.configurations[at]
}

/// The names of the variants a board file has.
pub(crate) fn names_in(board: &Sexpr) -> Vec<String> {
    let listed = board.children("variants").flat_map(|i| said(i, false)).map(|v| v.name);
    let used = board.children("footprint").flat_map(|i| said(i, false)).map(|v| v.name);
    let mut seen = BTreeSet::new();
    listed.chain(used).filter(|n| seen.insert(n.clone())).collect()
}

/// What variants say beyond fitting: variant → component → KiCad's text, and how to say it.
#[derive(Default)]
pub(crate) struct Further {
    kept: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// variant → reference → component and words
    named: BTreeMap<String, BTreeMap<String, (String, String)>>,
}

impl Further {
    pub(crate) fn add(&mut self, said: &Said, source: String, reference: &str) {
        if said.more.is_empty() {
            return;
        }
        self.kept.entry(said.name.clone()).or_default().insert(source.clone(), said.more.iter().map(line).collect());
        self.named.entry(said.name.clone()).or_default().entry(reference.to_string()).or_insert_with(|| (source, in_words(reference, &said.more)));
    }

    /// Keep it in the configurations. The note says what it is, for the person to decide about.
    pub(crate) fn store(self, project: &mut Project, kind: &str) -> Option<String> {
        for (name, kept) in self.kept {
            configuration(project, &name).foreign.insert(kind.to_string(), kept);
        }
        let mut all: Vec<String> = Vec::new();
        for (name, of) in &self.named {
            // A board says it again for what the schematic has said already.
            let before = configuration(project, name).foreign.get(SYMBOL).filter(|_| kind != SYMBOL);
            all.extend(of.values().filter(|(source, _)| !before.is_some_and(|b| b.contains_key(source))).map(|(_, words)| format!("in {} {words}", name_here(name))));
        }
        if all.is_empty() {
            return None;
        }
        let more = if all.len() > 8 { format!("; and {} more", all.len() - 8) } else { String::new() };
        Some(format!(
            "KiCad's variants change more than what is fitted: {}{more}. Electura has the same value and part number in every configuration, also in the parts list. What the file says is kept and goes back to KiCad.",
            all[..all.len().min(8)].join("; ")
        ))
    }
}

/// `R2 has the value 4k7 and is not in the parts list`
fn in_words(reference: &str, more: &[Sexpr]) -> String {
    let yes = |m: &Sexpr| m.has_flag("yes");
    let one = |m: &Sexpr| match m.tag().unwrap_or("") {
        "field" => {
            let (name, value) = (m.child_text("name").unwrap_or("?"), m.child_text("value").unwrap_or(""));
            match name {
                "Value" => format!("has the value {value}"),
                _ if value.is_empty() => format!("has no {name}"),
                _ => format!("has the {name} {value}"),
            }
        }
        "in_bom" => if yes(m) { "is in the parts list" } else { "is not in the parts list" }.into(),
        "exclude_from_bom" => if yes(m) { "is not in the parts list" } else { "is in the parts list" }.into(),
        "on_board" => if yes(m) { "is on the board" } else { "is not on the board" }.into(),
        "in_pos_files" => if yes(m) { "is in the placement file" } else { "is not in the placement file" }.into(),
        "exclude_from_pos_files" => if yes(m) { "is not in the placement file" } else { "is in the placement file" }.into(),
        "exclude_from_sim" => if yes(m) { "is not simulated" } else { "is simulated" }.into(),
        other => format!("has another {}", other.replace('_', " ")),
    };
    let all: Vec<String> = more.iter().map(one).collect();
    match all.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{reference} {} and {last}", rest.join(", ")),
        _ => format!("{reference} {}", all.join("")),
    }
}
