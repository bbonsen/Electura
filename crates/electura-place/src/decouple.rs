//! Which capacitor belongs to which supply pin.
//!
//! A decoupling capacitor sits between a supply and ground, and only helps close to the pin it
//! serves. The schematic does not say which pin that is, but it hints: capacitors are drawn beside
//! the part they belong to, or on its sheet. Every part gets one capacitor per supply first, then
//! every further supply pin, then the outputs of regulators, and what is left goes where the
//! schematic puts it.

use electura_core::netlist::{Component, Netlist};
use electura_core::{PinType, Project};
use std::collections::{BTreeMap, BTreeSet};

/// A capacitor and the pin it serves.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub cap: String,
    /// Pads of the capacitor: on the supply, on ground.
    pub pads: [String; 2],
    pub part: String,
    /// Supply pin of the part.
    pub pin: String,
    /// Ground pins of the part, on the capacitor's own ground net.
    pub grounds: Vec<String>,
    pub net: String,
    /// Large enough to be a store for the whole part and not for one pin: close by is enough.
    pub bulk: bool,
}

/// Is this the name of a ground net? The part after the last `/` counts, so a ground of a sub-sheet
/// is one too.
pub fn is_ground(net: &str) -> bool {
    let n = net.rsplit('/').next().unwrap_or(net).to_ascii_uppercase();
    n.starts_with("GND") || n.ends_with("GND") || n.starts_with("VSS") || n == "0V" || n == "EARTH"
}

/// Capacitance from a value such as `100n`, `4u7`, `0.1uF 16V`, `10 µF`.
pub fn farads(value: &str) -> Option<f64> {
    let text = value.trim().replace(',', ".");
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let whole: f64 = text[..end].parse().ok()?;
    let mut rest = text[end..].trim_start().chars();
    let unit = match rest.next()? {
        'p' => 1e-12,
        'n' => 1e-9,
        'u' | 'µ' | 'μ' => 1e-6,
        'm' => 1e-3,
        'F' => 1.0,
        _ => return None,
    };
    // 4u7: the unit stands for the point.
    let after: String = rest.take_while(|c| c.is_ascii_digit()).collect();
    let part = if after.is_empty() || text[..end].contains('.') { 0.0 } else { format!("0.{after}").parse().unwrap_or(0.0) };
    Some((whole + part) * unit)
}

/// Capacitors above this are a store for a whole part.
const BULK: f64 = 2.3e-6;

/// The supply pins of one part on one net.
struct Supply<'a> {
    part: &'a str,
    net: &'a str,
    pins: Vec<&'a str>,
    /// The part makes this supply and does not live on it: a regulator's output.
    source: bool,
    caps: usize,
}

/// `on_board` are the references that take part, with the number of different pads they have.
pub fn pairs(project: &Project, netlist: &Netlist, on_board: &BTreeMap<&str, usize>) -> Vec<Pair> {
    let mut supplies: Vec<Supply> = Vec::new();
    let mut nets_of: BTreeMap<&str, BTreeMap<&str, &str>> = BTreeMap::new();
    let mut grounds: BTreeSet<&str> = BTreeSet::new();
    for net in &netlist.nets {
        for node in &net.nodes {
            nets_of.entry(&node.reference).or_default().insert(&node.pin, &net.name);
        }
        if is_ground(&net.name) {
            grounds.insert(&net.name);
            continue;
        }
        for node in &net.nodes {
            let part = node.reference.as_str();
            // A connector that brings a supply in is not a part that needs a capacitor.
            let active = on_board.get(part).is_some_and(|pads| *pads >= 3) && !crate::problem::is_connector(part, "");
            if !active || !matches!(node.pin_type, PinType::PowerIn | PinType::PowerOut) {
                continue;
            }
            match supplies.iter_mut().find(|s| s.part == part && s.net == net.name) {
                Some(s) => s.pins.push(&node.pin),
                None => supplies.push(Supply { part, net: &net.name, pins: vec![&node.pin], source: node.pin_type == PinType::PowerOut, caps: 0 }),
            }
        }
    }

    struct Cap<'a> {
        comp: &'a Component,
        supply: (&'a str, &'a str),
        ground: (&'a str, &'a str),
        bulk: bool,
    }
    let mut caps: Vec<Cap> = Vec::new();
    for comp in &netlist.components {
        let reference = comp.reference.as_str();
        let symbol = project.symbols.get(&comp.symbol).map_or("", |s| s.prefix.as_str());
        if on_board.get(reference) != Some(&2) || !(symbol == "C" || reference.starts_with('C') && reference[1..].starts_with(|c: char| c.is_ascii_digit())) {
            continue;
        }
        let Some(nets) = nets_of.get(reference) else { continue };
        let ends: Vec<(&str, &str)> = nets.iter().map(|(pin, net)| (*pin, *net)).collect();
        let [a, b] = ends.as_slice() else { continue };
        let supplied = |net: &str| supplies.iter().any(|s| s.net == net);
        // Between two supplies, as at an amplifier with a positive and a negative one, either will do.
        let (supply, ground) = match (grounds.contains(a.1), grounds.contains(b.1)) {
            (false, true) if supplied(a.1) => (*a, *b),
            (true, false) if supplied(b.1) => (*b, *a),
            (false, false) if supplied(a.1) && supplied(b.1) && a.1 != b.1 => (*a, *b),
            _ => continue,
        };
        caps.push(Cap { comp, supply, ground, bulk: farads(&comp.value).is_some_and(|f| f > BULK) });
    }

    // How far apart the schematic draws them: on one sheet by distance, else far.
    let place = |c: &Component| -> Vec<(String, f64, f64)> {
        c.units
            .iter()
            .filter_map(|u| {
                let part = project.sheet(&u.sheet)?.parts.iter().find(|p| p.id == u.part)?;
                Some((u.path.clone(), part.x, part.y))
            })
            .collect()
    };
    let places: BTreeMap<&str, Vec<(String, f64, f64)>> = netlist.components.iter().map(|c| (c.reference.as_str(), place(c))).collect();
    let drawn = |a: &str, b: &str| -> f64 {
        let mut best: f64 = 1e5;
        for p in places.get(a).into_iter().flatten() {
            for q in places.get(b).into_iter().flatten().filter(|q| q.0 == p.0) {
                best = best.min(crate::num::dist([p.1, p.2], [q.1, q.2]));
            }
        }
        best
    };

    let mut left: Vec<usize> = (0..caps.len()).collect();
    // Small ones first: they are the ones a pin depends on.
    left.sort_by_key(|&i| caps[i].bulk);
    let mut found: Vec<(usize, usize, usize)> = Vec::new();
    let mut hand_out = |left: &mut Vec<usize>, supplies: &mut Vec<Supply>, small_only: bool, wants: &dyn Fn(&Supply) -> bool| loop {
        let mut best: Option<(f64, usize, usize)> = None;
        for (k, &c) in left.iter().enumerate() {
            if small_only && caps[c].bulk {
                continue;
            }
            for (s, supply) in supplies.iter().enumerate() {
                if supply.net != caps[c].supply.1 || !wants(supply) {
                    continue;
                }
                // What is served already draws a little less.
                let d = drawn(&caps[c].comp.reference, supply.part) + 60.0 * (supply.caps / supply.pins.len()) as f64;
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, k, s));
                }
            }
        }
        let Some((_, k, s)) = best else { break };
        let c = left.remove(k);
        found.push((c, s, supplies[s].caps % supplies[s].pins.len()));
        supplies[s].caps += 1;
    };
    hand_out(&mut left, &mut supplies, true, &|s| s.caps == 0 && !s.source);
    hand_out(&mut left, &mut supplies, true, &|s| s.caps < s.pins.len() && !s.source);
    hand_out(&mut left, &mut supplies, false, &|s| s.caps == 0);
    hand_out(&mut left, &mut supplies, false, &|_| true);

    found.sort();
    let pair = |(c, s, pin): (usize, usize, usize)| {
        let (cap, supply) = (&caps[c], &supplies[s]);
        let own = nets_of.get(supply.part).into_iter().flatten();
        Pair {
            cap: cap.comp.reference.clone(),
            pads: [cap.supply.0.into(), cap.ground.0.into()],
            part: supply.part.into(),
            pin: supply.pins[pin].into(),
            grounds: own.filter(|(_, net)| **net == cap.ground.1).map(|(pin, _)| pin.to_string()).collect(),
            net: supply.net.into(),
            bulk: cap.bulk,
        }
    };
    found.into_iter().map(pair).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_names() {
        let close = |v: &str, f: f64| assert!(farads(v).is_some_and(|x| (x / f - 1.0).abs() < 1e-9), "{v}: {:?}", farads(v));
        close("100n", 1e-7);
        close("0.1uF", 1e-7);
        close("0,1 µF 16V", 1e-7);
        close("4u7", 4.7e-6);
        close("10uF/25V", 1e-5);
        close("22p", 2.2e-11);
        close("1n5", 1.5e-9);
        assert_eq!(farads("C"), None);
        assert_eq!(farads(""), None);
        assert!(["GND", "AGND", "GNDA", "/Power/GND", "VSS", "0V", "gnd"].iter().all(|n| is_ground(n)));
        assert!(!["VCC", "+3V3", "SDA", "/GND/OUT"].iter().any(|n| is_ground(n)));
    }
}
