//! Reference designator numbering.

use crate::model::*;
use crate::netlist::{instances, effective_ref};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Split `R12` into (`R`, Some(12)); `R?` and `R` give (`R`, None).
pub fn split_ref(reference: &str) -> (&str, Option<u32>) {
    let trimmed = reference.trim_end_matches('?');
    let digits = trimmed.len() - trimmed.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (prefix, num) = trimmed.split_at(trimmed.len() - digits);
    (prefix, num.parse().ok())
}

/// Number every part that has no reference number yet, resolve duplicate references, and give
/// each instance of a sheet that is used more than once its own references.
///
/// With `reset`, all existing numbers are discarded first. Returns how many references changed.
pub fn annotate(project: &mut Project, reset: bool) -> usize {
    let mut scratch = Vec::new();
    let insts = instances(project, &mut scratch);
    let mut changed = 0;

    let mut uses: HashMap<usize, usize> = HashMap::new();
    for i in &insts {
        *uses.entry(i.sheet).or_default() += 1;
    }
    // Forget references of instances and parts that no longer exist.
    let live: HashSet<&str> = insts.iter().map(|i| i.key.as_str()).collect();
    let mut refs = std::mem::take(&mut project.instance_refs);
    refs.retain(|key, _| live.contains(key.as_str()));
    for i in &insts {
        if let Some(map) = refs.get_mut(&i.key) {
            let sheet = &project.sheets[i.sheet];
            map.retain(|part, _| sheet.parts.iter().any(|p| &p.id == part));
            if uses[&i.sheet] < 2 {
                // Single-use sheets keep references on the parts themselves.
                let map = map.clone();
                for p in project.sheets[i.sheet].parts.iter_mut() {
                    if let Some(r) = map.get(&p.id) {
                        p.reference = r.clone();
                    }
                }
            }
        }
    }
    refs.retain(|key, map| !map.is_empty() && insts.iter().any(|i| &i.key == key && uses[&i.sheet] > 1));
    project.instance_refs = refs;

    // Pass 1: which references are taken, and which (instance, part) need a new one.
    // A reference may be shared by different units of the same symbol in the same instance.
    struct Holder {
        inst: usize,
        symbol: String,
        units: HashSet<u32>,
    }
    let mut taken: HashMap<String, Holder> = HashMap::new();
    let mut pending: Vec<(usize, usize)> = Vec::new();
    let mut seen_plain: HashSet<(usize, usize)> = HashSet::new();
    for (ii, inst) in insts.iter().enumerate() {
        let sheet = &project.sheets[inst.sheet];
        for (pi, part) in sheet.parts.iter().enumerate() {
            let Some(sym) = project.symbols.get(&part.symbol) else { continue };
            if sym.power {
                continue;
            }
            let shared = uses[&inst.sheet] > 1;
            let has_override = project.instance_refs.get(&inst.key).map_or(false, |m| m.contains_key(&part.id));
            // In a sheet used several times only the first instance may rely on the part's own
            // reference; the others need one of their own.
            let first_use = seen_plain.insert((inst.sheet, pi));
            let current = effective_ref(project, &inst.key, part).to_string();
            let (_, number) = split_ref(&current);
            let usable = !reset && number.is_some() && (!shared || has_override || first_use);
            if !usable {
                pending.push((ii, pi));
                continue;
            }
            match taken.get_mut(&current) {
                None => {
                    taken.insert(current, Holder { inst: ii, symbol: part.symbol.clone(), units: HashSet::from([part.unit]) });
                }
                Some(h) if h.inst == ii && h.symbol == part.symbol && sym.units > 1 && !h.units.contains(&part.unit) => {
                    h.units.insert(part.unit);
                }
                Some(_) => pending.push((ii, pi)),
            }
        }
    }

    // Pass 2: hand out the lowest free numbers.
    let mut next: BTreeMap<String, u32> = BTreeMap::new();
    let mut assign: Vec<(usize, usize, String)> = Vec::new();
    for &(ii, pi) in &pending {
        let inst = &insts[ii];
        let part = &project.sheets[inst.sheet].parts[pi];
        let sym = &project.symbols[&part.symbol];
        let (prefix, _) = split_ref(&part.reference);
        let prefix = if prefix.is_empty() { sym.prefix.as_str() } else { prefix };
        let prefix = if prefix.is_empty() { "U" } else { prefix }.to_string();
        // A unit of a multi-unit device joins a device of the same symbol in the same instance
        // that still lacks this unit, when that device was numbered in this run.
        let mut chosen = None;
        if sym.units > 1 {
            for (_, _, r) in assign.iter().filter(|(ai, _, _)| *ai == ii) {
                if let Some(h) = taken.get_mut(r) {
                    if h.inst == ii && h.symbol == part.symbol && !h.units.contains(&part.unit) {
                        h.units.insert(part.unit);
                        chosen = Some(r.clone());
                        break;
                    }
                }
            }
        }
        let reference = chosen.unwrap_or_else(|| {
            let n = next.entry(prefix.clone()).or_insert(1);
            loop {
                let candidate = format!("{prefix}{n}");
                *n += 1;
                if !taken.contains_key(&candidate) {
                    taken.insert(
                        candidate.clone(),
                        Holder { inst: ii, symbol: part.symbol.clone(), units: HashSet::from([part.unit]) },
                    );
                    break candidate;
                }
            }
        });
        assign.push((ii, pi, reference));
    }

    for (ii, pi, reference) in assign {
        let inst = &insts[ii];
        let shared = uses[&inst.sheet] > 1;
        let part_id = project.sheets[inst.sheet].parts[pi].id.clone();
        if shared {
            let old = project.instance_refs.entry(inst.key.clone()).or_default().insert(part_id, reference.clone());
            if old.as_deref() != Some(&reference) {
                changed += 1;
            }
        } else {
            let part = &mut project.sheets[inst.sheet].parts[pi];
            if part.reference != reference {
                part.reference = reference;
                changed += 1;
            }
        }
    }

    // Sheets used several times: record every instance's references explicitly so they stay put
    // when blocks are added or removed.
    for inst in &insts {
        if uses[&inst.sheet] < 2 {
            continue;
        }
        let sheet = &project.sheets[inst.sheet];
        let mut add = Vec::new();
        for part in &sheet.parts {
            let is_power = project.symbols.get(&part.symbol).map_or(true, |s| s.power);
            let has = project.instance_refs.get(&inst.key).map_or(false, |m| m.contains_key(&part.id));
            if !is_power && !has {
                add.push((part.id.clone(), part.reference.clone()));
            }
        }
        if !add.is_empty() {
            project.instance_refs.entry(inst.key.clone()).or_default().extend(add);
        }
    }
    changed
}
