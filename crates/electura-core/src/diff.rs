//! Comparing versions of a project, and merging two that were changed at the same time.
//!
//! What counts is the design, not the text of the file: a part that moved with its wires is one
//! change, two people's new R12 are two components, and a net that got another name because of that is
//! no change at all. The comparison covers everything a project holds: sheets, every layout,
//! configurations, the safety data and the simulation.
//!
//! * [`compare`] says what is different between two versions, in words and as items to draw.
//! * [`merge`] combines two copies that come from the same version. Where only one of them changed
//!   something, its change is taken; where both did, a person chooses. Until then the result has
//!   what `mine` has, so nothing is decided silently.
//!
//! For taking over a proposal of a program there is [`crate::proposal`]; it compares item by item
//! with one version only.

mod align;
mod items;
mod merge;
mod words;

pub use items::Kind;
pub use merge::{Item, Merged, Side, Unit};

use crate::model::Project;
use merge::Comparison;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// What is different between two versions.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub changes: Vec<Unit>,
    /// What became of the connections of parts that both versions have.
    pub connections: Vec<String>,
    /// The most important changes in one line, for a list of versions.
    pub summary: String,
}

/// What has to happen to `before` to make it `after`.
pub fn compare(before: Project, after: Project) -> Difference {
    let c = Comparison::new(Some(before.clone()), before, after);
    let changes = c.changes();
    let connections = c.connections();
    Difference { summary: summary(&changes), changes, connections }
}

fn summary(changes: &[Unit]) -> String {
    let texts: Vec<String> = changes.iter().map(|c| c.text.clone()).collect();
    match texts.len() {
        0 => "No changes".into(),
        n if n <= 3 => texts.join("; "),
        n => format!("{}; and {} more", texts[..2].join("; "), n - 2),
    }
}

/// Combine `mine` and `theirs`, which both come from `base`. `choose` has the decisions, by the id of
/// the change in [`Merged::changes`]; call again with more of them until nothing is open.
pub fn merge(base: Option<Project>, mine: Project, theirs: Project, choose: &BTreeMap<String, Side>) -> Result<Merged, String> {
    Comparison::new(base, mine, theirs).merge(choose)
}

/// What the checks find in the merged project that they find in neither copy. Take the other copy from
/// [`Merged::theirs`], where its parts have the ids they have in the result.
pub fn findings(copies: [&Project; 2], merged: &Project) -> Vec<String> {
    let found = |p: &Project| {
        let mut out: Vec<String> = crate::erc::check(p).issues.into_iter().filter(|i| i.severity != crate::netlist::Severity::Info).map(|i| i.message).collect();
        let boards = p.board.iter().map(|b| (b, "Board")).chain(p.layouts.iter().map(|l| (&l.board, l.id.as_str())));
        for (board, name) in boards {
            let on = if p.layouts.is_empty() { String::new() } else { format!("{}: ", board.name.as_deref().unwrap_or(name)) };
            let one = Project { board: Some(board.clone()), layouts: Vec::new(), configurations: Vec::new(), ..p.clone() };
            out.extend(crate::drc::check(&one).issues.into_iter().filter(|i| i.severity != crate::netlist::Severity::Info).map(|i| format!("{on}{}", i.message)));
        }
        out
    };
    // Nets without a name are called after a pin, and that may be another one in the result.
    let alike = |message: &str| -> String {
        let mut out = String::new();
        let mut rest = message;
        while let Some(i) = rest.find("Net-(").or_else(|| rest.find("unconnected-(")) {
            out += &rest[..i];
            rest = rest[i..].split_once(')').map_or("", |r| r.1);
        }
        out + rest
    };
    let known: HashSet<String> = copies.map(|p| numbered_as(p, merged)).iter().flat_map(found).map(|m| alike(&m)).collect();
    found(merged).into_iter().filter(|m| !known.contains(&alike(m))).collect()
}

/// A copy with the numbers its parts have in the result.
fn numbered_as(copy: &Project, result: &Project) -> Project {
    let mut p = copy.clone();
    for s in &mut p.sheets {
        let there = result.sheet(&s.id);
        for part in &mut s.parts {
            if let Some(same) = there.and_then(|t| t.parts.iter().find(|x| x.id == part.id)) {
                part.reference = same.reference.clone();
            }
        }
    }
    for (path, refs) in &mut p.instance_refs {
        for (part, r) in refs {
            if let Some(same) = result.instance_refs.get(path).and_then(|t| t.get(part)) {
                *r = same.clone();
            }
        }
    }
    let boards = p.board.iter_mut().map(|b| (b, result.board.as_ref()));
    for (b, there) in boards.chain(p.layouts.iter_mut().map(|l| (&mut l.board, result.layouts.iter().find(|x| x.id == l.id).map(|x| &x.board)))) {
        for c in b.components.iter_mut().filter(|c| !c.source.is_empty()) {
            if let Some(same) = there.and_then(|t| t.components.iter().find(|x| x.source == c.source)) {
                c.reference = same.reference.clone();
            }
        }
    }
    p
}
