//! KiCad's variants (KiCad 10) ⇄ [`Configuration`]s.
//!
//! A variant says of a symbol or a footprint what is different about it: not fitted, another value,
//! not in the parts list. A configuration says which components are fitted, and which layout it
//! uses. What they have in common is carried over, by the name of the variant; the rest is named in
//! a note. A board file has the variants that are built on it.
//!
//! Variants are written only when the project has configurations: a file with them needs KiCad 10.

use std::collections::{BTreeMap, BTreeSet};

use crate::util::{node, string, yes_no};
use electura_core::netlist::netlist;
use electura_core::sexpr::Sexpr;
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
}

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
        Variant { name, on_board: if resolved { c.layout.is_some() && !elsewhere(c) } else { c.layout.is_none() }, fitted }
    };
    project.configurations.iter().map(one).collect()
}

/// `(variant (name "Lite") (dnp yes))` for each variant that treats a component differently.
pub(crate) fn variant_nodes<'a>(variants: impl Iterator<Item = &'a Variant>, source: &str) -> Vec<Sexpr> {
    let one = |v: &Variant| v.fitted.get(source).map(|fitted| node("variant", vec![node("name", vec![string(&v.name)]), yes_no("dnp", !fitted)]));
    variants.filter_map(one).collect()
}

/// What an item of a KiCad file says about one variant.
pub(crate) struct Said {
    pub name: String,
    pub dnp: Option<bool>,
    /// It says something else as well.
    pub more: bool,
}

pub(crate) fn said(item: &Sexpr) -> Vec<Said> {
    let one = |v: &Sexpr| {
        Some(Said {
            name: v.child_text("name").filter(|n| !n.is_empty())?.to_string(),
            dnp: v.child_text("dnp").map(|d| d == "yes"),
            more: v.args().iter().any(|a| !matches!(a.tag(), Some("name" | "dnp"))),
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
    let listed = board.children("variants").flat_map(said).map(|v| v.name);
    let used = board.children("footprint").flat_map(said).map(|v| v.name);
    let mut seen = BTreeSet::new();
    listed.chain(used).filter(|n| seen.insert(n.clone())).collect()
}

/// The note about what variants say beyond fitting; `of` are the references concerned.
pub(crate) fn note(of: &BTreeSet<String>) -> Option<String> {
    let names: Vec<&str> = of.iter().take(8).map(String::as_str).collect();
    let more = if of.len() > names.len() { " …" } else { "" };
    (!names.is_empty()).then(|| format!("Variants give these parts another value, footprint or place in the parts list. A configuration only says what is fitted, so that is not carried over: {}{more}.", names.join(", ")))
}
