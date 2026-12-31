//! Reference numbers in the order in which the components lie on the board.
//!
//! Who looks for R17 on a finished board reads it like a page: rows from top to bottom, each from
//! left to right, first the top side and then the bottom as seen from below. [`renumber`] numbers
//! the components that way and takes the numbers back to the schematic, which owns them. The result
//! is a proposal of a single change: half a renumbering would leave two components with one number.

use crate::annotate::split_ref;
use crate::board::{bottom_layer, follow_nets};
use crate::model::*;
use crate::netlist::{instances, natural_cmp, netlist, Component};
use crate::proposal::{between, Change, Proposal};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Components whose centres are less than this apart in height are in one row, in mm.
pub const ROW: f64 = 2.5;

/// Renumber the components on the board, and with them the schematic. Components that are not on
/// the board come after those that are; what does not come from the schematic keeps its number.
///
/// `before` is the whole project as it is saved, `project` the same as the configuration sees it
/// whose layout counts, and `store` leads back from there. Without configurations: twice the same
/// project and no change.
pub fn renumber(before: &Project, project: &Project, store: impl FnOnce(Project) -> Result<Project, String>) -> Result<Proposal, String> {
    let Some(board) = &project.board else { return Err("The project has no board yet, so there is no order to number by.".into()) };
    let list = netlist(project);
    let renamed = new_references(board, &list.components);
    let mut after = project.clone();
    rename_parts(&mut after, &list.components, &renamed);

    // The board follows, and the other layouts do as well: they show the same components.
    let mut fresh: BTreeMap<String, String> = BTreeMap::new();
    for c in &list.components {
        if let Some(new) = renamed.get(&c.reference) {
            fresh.extend(c.sources().into_iter().map(|s| (s, new.clone())));
        }
    }
    let nets = netlist(&after);
    for board in after.board.iter_mut().chain(after.layouts.iter_mut().map(|l| &mut l.board)) {
        for c in board.components.iter_mut().filter(|c| !c.free) {
            if let Some(new) = fresh.get(&c.source).or_else(|| renamed.get(&c.reference)) {
                c.reference = new.clone();
            }
        }
        follow_nets(board, &nets, &renamed);
    }

    let count = renamed.len();
    let title = if count == 1 { "Renumber 1 component".to_string() } else { format!("Renumber {count} components") };
    let mut proposal = between(&title, "", before, store(after)?);
    if count == 0 {
        proposal.changes.clear();
        proposal.title = "Renumber components".into();
        proposal.summary = "The components are already numbered in the order they lie on the board.".into();
        return Ok(proposal);
    }
    let mut order: Vec<(&String, &String)> = renamed.iter().collect();
    order.sort_by(|a, b| natural_cmp(a.0, b.0));
    let examples: Vec<String> = order.iter().take(8).map(|(a, b)| format!("{a} → {b}")).collect();
    let more = if count > 8 { format!(" and {} more", count - 8) } else { String::new() };
    proposal.summary = "Numbers follow the board from top to bottom and left to right, in the schematic as well. This is one change, because half of it would give two components the same number.".into();
    let items = proposal.changes.drain(..).flat_map(|c| c.items).collect();
    proposal.changes.push(Change { id: "renumber".into(), kind: "change".into(), text: format!("Renumber {}{more}", examples.join(", ")), items });
    Ok(proposal)
}

/// Old to new reference, for the components that get another one.
fn new_references(board: &Board, components: &[Component]) -> BTreeMap<String, String> {
    let bottom = bottom_layer(board);
    let known: HashMap<&str, &Component> = components.iter().map(|c| (c.reference.as_str(), c)).collect();
    let numbered = |r: &str| split_ref(r).1.is_some() && !r.contains('?');
    let mut placed: Vec<&BoardComponent> = board.components.iter().filter(|c| !c.free && known.contains_key(c.reference.as_str()) && numbered(&c.reference)).collect();
    let side = |c: &BoardComponent| usize::from(c.side == BoardSide::Bottom && bottom > 0);
    placed.sort_by(|a, b| side(a).cmp(&side(b)).then(a.y.total_cmp(&b.y)).then(a.x.total_cmp(&b.x)));
    // Rows: whatever lies less than ROW below the first component of the row.
    let mut row = 0;
    let mut rows: Vec<(usize, &BoardComponent)> = Vec::new();
    for (i, c) in placed.iter().enumerate() {
        if side(c) != side(placed[row]) || c.y - placed[row].y >= ROW {
            row = i;
        }
        rows.push((row, c));
    }
    rows.sort_by(|(ra, a), (rb, b)| {
        // From below, left and right change places.
        let across = if side(a) == 1 { b.x.total_cmp(&a.x) } else { a.x.total_cmp(&b.x) };
        ra.cmp(rb).then(across).then(a.y.total_cmp(&b.y))
    });

    // Numbers that stay: those of components that are not from the schematic.
    let mut taken: BTreeSet<String> = board.components.iter().filter(|c| c.free).map(|c| c.reference.clone()).collect();
    let mut order: Vec<&str> = Vec::new();
    let mut seen = BTreeSet::new();
    order.extend(rows.iter().map(|(_, c)| c.reference.as_str()).filter(|r| seen.insert(*r)));
    let mut rest: Vec<&str> = components.iter().map(|c| c.reference.as_str()).filter(|r| numbered(r) && !seen.contains(r)).collect();
    rest.sort_by(|a, b| natural_cmp(a, b));
    order.extend(rest);

    let mut next: HashMap<&str, u32> = HashMap::new();
    let mut out = BTreeMap::new();
    for old in order {
        let prefix = split_ref(old).0;
        let n = next.entry(prefix).or_insert(1);
        let new = loop {
            let candidate = format!("{prefix}{n}");
            *n += 1;
            if taken.insert(candidate.clone()) {
                break candidate;
            }
        };
        if new != old {
            out.insert(old.to_string(), new);
        }
    }
    out
}

/// Give the parts in the schematic their new references: on the part itself, or for this instance
/// where a sheet is used more than once.
fn rename_parts(project: &mut Project, components: &[Component], renamed: &BTreeMap<String, String>) {
    let mut uses: HashMap<Id, usize> = HashMap::new();
    for i in instances(project, &mut Vec::new()) {
        *uses.entry(project.sheets[i.sheet].id.clone()).or_default() += 1;
    }
    for c in components {
        let new = renamed.get(&c.reference).unwrap_or(&c.reference);
        for u in &c.units {
            let shared = uses.get(&u.sheet).is_some_and(|n| *n > 1);
            let own = project.instance_refs.get_mut(&u.path).and_then(|m| m.get_mut(&u.part));
            match own {
                Some(r) => *r = new.clone(),
                // The part's own reference serves the first use of the sheet only, and every use
                // is getting a number of its own here.
                None if shared => drop(project.instance_refs.entry(u.path.clone()).or_default().insert(u.part.clone(), new.clone())),
                None => {
                    let part = project.sheet_mut(&u.sheet).and_then(|s| s.parts.iter_mut().find(|p| p.id == u.part));
                    if let Some(part) = part {
                        part.reference = new.clone();
                    }
                }
            }
        }
    }
}
