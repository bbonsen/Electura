//! Teardrops in a `.kicad_pcb`.
//!
//! KiCad keeps two things: on every pad and via whether its tracks get teardrops and of what size, and
//! the copper itself as zones of a kind of their own, which it makes again when something near them is
//! edited. Here they follow from the design rules ([`electura_core::teardrop`]), so the settings become a
//! rule, and the other way round both are written.

use std::collections::{BTreeMap, BTreeSet};

use super::r6;
use crate::util::{atom, node, num, nums, string, yes_no};
use electura_core::sexpr::Sexpr;
use electura_core::teardrop::{settings, Teardrop};
use electura_core::{DesignRules, Teardrops};

/// The settings on a pad or via. Without any it has no teardrops, as with `(enabled no)`.
fn read(item: &Sexpr) -> Option<Teardrops> {
    let t = item.child("teardrops")?;
    if t.child_text("enabled") == Some("no") {
        return None;
    }
    let usual = Teardrops::default();
    let of = |tag: &str, usual: f64| t.child_f64(tag).filter(|v| *v > 0.0).map_or(usual, r6);
    Some(Teardrops {
        off: false,
        length: of("best_length_ratio", usual.length),
        max_length: of("max_length", usual.max_length),
        width: of("best_width_ratio", usual.width),
        max_width: of("max_width", usual.max_width),
        // Before version 9 the number of points on a curve, where 0 is straight.
        curved: t.child_text("curved_edges") == Some("yes") || t.child_f64("curve_points").is_some_and(|n| n > 0.0),
    })
}

/// What a pad or via says about its teardrops.
pub(super) fn write(how: Option<&Teardrops>) -> Option<Sexpr> {
    let t = how?;
    Some(node(
        "teardrops",
        vec![
            nums("best_length_ratio", &[r6(t.length)]),
            nums("max_length", &[r6(t.max_length)]),
            nums("best_width_ratio", &[r6(t.width)]),
            nums("max_width", &[r6(t.max_width)]),
            nums("curve_points", &[if t.curved { 5.0 } else { 0.0 }]),
            nums("filter_ratio", &[0.9]),
            yes_no("enabled", true),
            yes_no("allow_two_segments", true),
            yes_no("prefer_zone_connections", false),
        ],
    ))
}

/// A pad with these settings in place of what it said before.
pub(super) fn on_pad(pad: Sexpr, how: Option<&Teardrops>) -> Sexpr {
    if how.is_none() && pad.child("teardrops").is_none() {
        return pad;
    }
    let mut items: Vec<Sexpr> = pad.items().iter().filter(|i| i.tag() != Some("teardrops")).cloned().collect();
    // The id comes last.
    let at = items.iter().position(|i| i.tag() == Some("uuid")).unwrap_or(items.len());
    items.splice(at..at, write(how));
    Sexpr::List(items)
}

/// The copper of a teardrop: a zone that is filled already.
pub(super) fn zone(drop: &Teardrop, net: [Sexpr; 2], layer: &str, number: usize, uuid: Sexpr) -> Sexpr {
    let pts = || node("pts", drop.outline.iter().map(|p| nums("xy", &[r6(p[0]), r6(p[1])])).collect());
    let [code, name] = net;
    node(
        "zone",
        vec![
            code,
            name,
            node("layer", vec![string(layer)]),
            uuid,
            node("name", vec![string("$teardrop_padvia$")]),
            node("hatch", vec![atom("full"), num(0.1)]),
            nums("priority", &[(30_000 + number) as f64]),
            node("attr", vec![node("teardrop", vec![node("type", vec![atom("padvia")])])]),
            node("connect_pads", vec![atom("yes"), nums("clearance", &[0.0])]),
            nums("min_thickness", &[0.0254]),
            yes_no("filled_areas_thickness", false),
            node("fill", vec![atom("yes"), nums("thermal_gap", &[0.5]), nums("thermal_bridge_width", &[0.5]), nums("island_removal_mode", &[1.0]), nums("island_area_min", &[10.0])]),
            node("polygon", vec![pts()]),
            node("filled_polygon", vec![node("layer", vec![string(layer)]), pts()]),
        ],
    )
}

pub(super) fn is_zone(item: &Sexpr) -> bool {
    item.child("attr").is_some_and(|a| a.child("teardrop").is_some())
}

/// What a board file says about teardrops, by net.
#[derive(Default)]
pub(super) struct Seen {
    nets: BTreeMap<String, Vec<Teardrops>>,
}

impl Seen {
    /// A pad or via.
    pub fn joint(&mut self, item: &Sexpr, net: &str) {
        if let Some(t) = read(item) {
            self.nets.entry(net.to_string()).or_default().push(t);
        }
    }

    pub fn copper(&mut self, net: &str) {
        self.nets.entry(net.to_string()).or_default();
    }

    /// Make the rules say the same for the nets that have tracks. Gives a note where they cannot.
    /// `name` is what a net of the file is called here.
    pub fn rule(self, rules: &mut DesignRules, tracked: &BTreeSet<String>, mut name: impl FnMut(&str) -> String) -> Option<String> {
        let nets: BTreeMap<String, Option<Vec<Teardrops>>> = tracked.iter().map(|n| (name(n), self.nets.get(n).cloned())).collect();
        let all: Vec<Teardrops> = nets.values().flatten().flatten().copied().collect();
        let agrees = |rules: &DesignRules| {
            nets.iter().all(|(net, seen)| match (settings(rules, net), seen) {
                (None, None) => true,
                (Some(here), Some(there)) => there.iter().all(|t| t == here),
                _ => false,
            })
        };
        if agrees(rules) {
            return None;
        }
        rules.classes.values_mut().for_each(|c| c.teardrops = None);
        let with = nets.values().filter(|s| s.is_some()).count();
        if with == 0 {
            rules.teardrops = None;
            return None;
        }
        // The sizes most of them have.
        let count = |t: &Teardrops| all.iter().filter(|o| *o == t).count();
        let usual = all.iter().fold(None, |best: Option<&Teardrops>, t| if best.is_none_or(|b| count(t) > count(b)) { Some(t) } else { best }).copied().unwrap_or_default();
        rules.teardrops = Some(usual);
        if with < nets.len() {
            return Some(format!("Teardrops: {with} of {} nets with tracks have them in KiCad. Here all nets have them; switch them off in the net classes that should have none.", nets.len()));
        }
        (!agrees(rules)).then(|| "Teardrops: their sizes differ in KiCad. Here all have the size that is used most.".to_string())
    }
}
