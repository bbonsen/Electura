//! What KiCad calls the nets of an exported project.
//!
//! Both programs take the name of a net from the label with the highest rank, and make one up from
//! a pin where there is none, but not the same one: a local label carries its sheet (`/Power/EN`),
//! and a pin its name (`Net-(U1-PB3)`). Board, net classes and schematic have to agree on it, or
//! KiCad reports every net as changed. `tests/kicad_installed.rs` compares the names with KiCad's
//! own netlist.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::text::{name_from_kicad, name_to_kicad};
use electura_core::netlist::{Net, Netlist};
use electura_core::{LabelKind, Project};

/// KiCad's ranking of what can name a net, lowest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    SheetPin,
    SheetLabel,
    Label,
    Power,
    Global,
}

/// Electura net name → KiCad net name, for every net of the schematic.
pub fn net_names(project: &Project) -> BTreeMap<String, String> {
    kicad_names(project, &electura_core::netlist::netlist(project))
}

/// `/SDA` → `SDA`; the name of a net on another sheet keeps its path.
pub(crate) fn local_name(name: &str) -> String {
    match name.strip_prefix('/') {
        Some(rest) if !rest.contains('/') => name_from_kicad(rest),
        _ => name_from_kicad(name),
    }
}

pub(crate) fn kicad_names(project: &Project, netlist: &Netlist) -> BTreeMap<String, String> {
    // Net → the names it could have: highest rank, then the sheet nearest to the root, then the
    // first in the alphabet.
    type Candidate = (Reverse<Rank>, usize, String);
    let mut best: HashMap<usize, Candidate> = HashMap::new();
    fn better(best: &mut HashMap<usize, Candidate>, net: Option<&usize>, rank: Rank, depth: usize, name: String) {
        if let Some(&net) = net {
            let candidate = (Reverse(rank), depth, name);
            if best.get(&net).is_none_or(|b| candidate < *b) {
                best.insert(net, candidate);
            }
        }
    }
    for instance in &netlist.instances {
        let Some(sheet) = project.sheet(&instance.sheet) else { continue };
        let net = |item: &str| netlist.item_nets.get(&format!("{}|{item}", instance.key));
        let local = |name: &str| format!("{}/{}", instance.name.trim_end_matches('/'), name_to_kicad(name));
        for l in sheet.labels.iter().filter(|l| !l.text.trim().is_empty() && !is_bus(&l.text)) {
            let (rank, name) = match l.kind {
                LabelKind::Global => (Rank::Global, name_to_kicad(&l.text)),
                LabelKind::Local => (Rank::Label, local(&l.text)),
                LabelKind::Port => (Rank::SheetLabel, local(&l.text)),
            };
            better(&mut best, net(&l.id), rank, instance.depth, name);
        }
        for part in &sheet.parts {
            let Some(symbol) = project.symbols.get(&part.symbol).filter(|s| s.power) else { continue };
            for pin in &symbol.pins {
                better(&mut best, net(&format!("{}|{}", part.id, pin.number)), Rank::Power, 0, name_to_kicad(&part.value));
            }
        }
        for b in &sheet.blocks {
            for pin in b.pins.iter().filter(|p| !is_bus(&p.name)) {
                better(&mut best, net(&format!("{}|{}", b.id, pin.name)), Rank::SheetPin, instance.depth, local(&pin.name));
            }
        }
    }

    // Which pins of a symbol share their name, and which devices have several units.
    let units: HashMap<&str, usize> = netlist.components.iter().map(|c| (c.reference.as_str(), project.symbols.get(&c.symbol).map_or(1, |s| s.units.max(1) as usize))).collect();
    let mut names = BTreeMap::new();
    for (i, net) in netlist.nets.iter().enumerate() {
        // Electura's own name counts as a label: a member of a bus has its name from there alone.
        if net.named {
            let path: Vec<String> = net.name.trim_start_matches('/').split('/').map(name_to_kicad).collect();
            let deep = net.name.starts_with('/');
            let (rank, depth, name) = if net.global {
                (Rank::Global, 0, name_to_kicad(&net.name))
            } else if deep {
                (Rank::Label, path.len() - 1, format!("/{}", path.join("/")))
            } else {
                (Rank::Label, 0, format!("/{}", name_to_kicad(&net.name)))
            };
            if !(net.global && best.get(&i).is_some_and(|b| b.0 .0 >= Rank::Power)) {
                better(&mut best, Some(&i), rank, depth, name);
            }
        }
        let name = match best.get(&i) {
            Some((_, _, name)) => name.clone(),
            None => from_pin(project, netlist, net, &units).unwrap_or_else(|| net.name.clone()),
        };
        names.insert(net.name.clone(), name);
    }
    // Two nets with one name would be joined.
    let mut taken = BTreeSet::new();
    for name in names.values_mut() {
        while !taken.insert(name.clone()) {
            name.push('_');
        }
    }
    names
}

fn is_bus(name: &str) -> bool {
    electura_core::bus::members(name).is_some()
}

/// The name of a net without labels: `Net-(U1-PB3)`, `Net-(R1-Pad2)` for a pin without a name of
/// its own, `unconnected-(J1-Pin_1-Pad1)` for a pin that is alone. Names of pins come first.
fn from_pin(project: &Project, netlist: &Netlist, net: &Net, units: &HashMap<&str, usize>) -> Option<String> {
    let alone = net.name.starts_with("unconnected-(");
    let part_of = |path: &str, id: &str| {
        let sheet = netlist.instances.iter().find(|i| i.key == path)?;
        project.sheet(&sheet.sheet)?.parts.iter().find(|p| p.id == id)
    };
    net.nodes
        .iter()
        .map(|n| {
            let plain = n.pin_name.is_empty() || n.pin_name == "~" || n.pin_name == n.pin;
            let name = if plain {
                format!("{}-Pad{}", n.reference, name_to_kicad(&n.pin))
            } else {
                let part = part_of(&n.path, &n.part);
                let symbol = part.and_then(|p| project.symbols.get(&p.symbol));
                let shared = symbol.is_some_and(|s| s.pins.iter().any(|p| p.name == n.pin_name && p.number != n.pin && (p.unit == 0 || p.unit == part.map_or(1, |p| p.unit))));
                let unit = if units.get(n.reference.as_str()).is_some_and(|u| *u > 1) { part.map_or(String::new(), |p| unit_letter(p.unit)) } else { String::new() };
                let pad = if alone || shared { format!("-Pad{}", name_to_kicad(&n.pin)) } else { String::new() };
                format!("{}{unit}-{}{pad}", n.reference, n.pin_name.replace('/', "{slash}"))
            };
            (name.contains("-Pad"), format!("{}-({name})", if alone { "unconnected" } else { "Net" }))
        })
        .min()
        .map(|n| n.1)
}

/// A, B, … Z, AA, …
fn unit_letter(unit: u32) -> String {
    let mut n = unit.max(1);
    let mut out = String::new();
    while n > 0 {
        n -= 1;
        out.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    out
}
