//! Design rules. Altium has rules with a query for what they are about; Electura has one set for
//! the board and exceptions for classes of nets.

use super::raw::Pcb;
use crate::notes::Notes;
use crate::record::Props;
use electura_core::{DesignRules, DiffPair, NetClass, Thermal};
use std::collections::BTreeMap;

/// What a query is about.
#[derive(PartialEq)]
enum About<'a> {
    All,
    Class(&'a str),
    Net(&'a str),
    Polygons,
    Polygon(&'a str),
    Other,
}

fn about(query: &str) -> About<'_> {
    let q = query.trim();
    // `InNetClass('Power')`, in brackets or not.
    let q = q.strip_prefix('(').and_then(|q| q.strip_suffix(')')).filter(|q| !q.starts_with('(')).unwrap_or(q);
    let name = |f: &str| {
        let rest = q.get(..f.len()).filter(|h| h.eq_ignore_ascii_case(f)).map(|_| q[f.len()..].trim())?;
        let inner = rest.strip_prefix('(')?.strip_suffix(')')?.trim();
        let inner = inner.trim_matches('\'');
        (!inner.contains(['(', ')', '\''])).then_some(inner)
    };
    if q.is_empty() || q.eq_ignore_ascii_case("All") {
        About::All
    } else if let Some(c) = name("InNetClass") {
        About::Class(c)
    } else if let Some(n) = name("InNet") {
        About::Net(n)
    } else if let Some(n) = name("InNamedPolygon") {
        About::Polygon(n)
    } else if ["InPolygon", "InPoly", "IsPolygon", "IsPoly"].iter().any(|p| q.eq_ignore_ascii_case(p)) {
        About::Polygons
    } else {
        About::Other
    }
}

/// The smallest distance a rule asks for between tracks, pads and vias, and the one around polygons.
/// Newer rules have a distance for every two kinds of copper, where it is another than the usual one.
fn gaps(r: &Props) -> Option<(f64, f64)> {
    let usual = r.mm("GAP").or_else(|| r.mm("GENERICCLEARANCE")).filter(|g| *g >= 0.0)?;
    let (mut lines, mut polygons) = (usual, usual);
    for entry in r.text("OBJECTCLEARANCES").split(';') {
        let Some((kinds, value)) = entry.split_once(':') else { continue };
        let Some((a, b)) = kinds.split_once('-') else { continue };
        // In ten thousandths of a mil.
        let Some(gap) = value.trim().parse::<f64>().ok().map(|v| v * 2.54e-6).filter(|g| (0.0..100.0).contains(g)) else { continue };
        let is = |k: &str, list: &[&str]| list.contains(&k.trim().trim_start_matches("ClearanceObj_"));
        let line = |k: &str| is(k, &["Arc", "Track", "SMDPad", "THPad", "Via"]);
        if line(a) && line(b) {
            lines = lines.min(gap);
        } else if (line(a) || is(a, &["Poly"])) && (line(b) || is(b, &["Poly"])) {
            polygons = polygons.min(gap);
        }
    }
    Some((lines, polygons))
}

/// A distance as Electura checks it. Places are on a grid in Altium and rounded here, so that copper
/// right at the limit can be some millionths of a millimetre closer: a ten thousandth less is asked.
fn limit(mm: f64) -> f64 {
    (((mm - 1e-4) * 1e4).round() / 1e4).max(0.0)
}

/// The rules, and what they say about polygons: their distance and how pads are joined to them.
pub struct Read {
    pub rules: DesignRules,
    pub polygon_clearance: Option<f64>,
    pub thermal: Option<Thermal>,
    /// The same for polygons with a rule of their own, by name.
    pub named: BTreeMap<String, (Option<f64>, Option<Thermal>)>,
}

/// `net` gives the name in Electura of a net of the board.
pub fn read(pcb: &Pcb, notes: &mut Notes, mut net: impl FnMut(&str) -> String) -> Read {
    let mut out = Read { rules: DesignRules::default(), polygon_clearance: None, thermal: None, named: BTreeMap::new() };
    // Classes of nets.
    for c in pcb.classes.iter().filter(|c| c.int("KIND") == 0 && !c.yes("SUPERCLASS")) {
        let members = (0..100_000).map_while(|i| c.get(&format!("M{i}")));
        let nets: Vec<String> = members.map(&mut net).filter(|n| !n.is_empty()).collect();
        let name = c.text("NAME").trim();
        if !name.is_empty() && !nets.is_empty() {
            out.rules.classes.insert(name.to_string(), NetClass { nets, ..Default::default() });
        }
    }
    // The first rule of a kind that fits counts: 1 is the highest priority.
    let mut rules: Vec<&Props> = pcb.rules.iter().filter(|r| r.get("ENABLED").is_none_or(|e| e.eq_ignore_ascii_case("TRUE"))).collect();
    rules.sort_by_key(|r| r.int("PRIORITY"));
    let mut done: Vec<String> = Vec::new();
    let (mut pair_gap, mut pair_width) = (None, None);
    let (mut narrowest, mut by_kind) = (f64::INFINITY, false);
    let mut left: Vec<String> = Vec::new();
    for r in rules {
        let kind = r.text("RULEKIND");
        let (one, two) = (about(r.text("SCOPE1EXPRESSION")), about(r.text("SCOPE2EXPRESSION")));
        let mm = |k: &str| r.mm(k).filter(|v| *v > 0.0);
        let first = |done: &mut Vec<String>, key: &str| {
            let new = !done.iter().any(|d| d == key);
            if new {
                done.push(key.to_string());
            }
            new
        };
        let known = match kind {
            "Clearance" => {
                let gap = gaps(r);
                let usual = gap.map_or(0.0, |g| g.1);
                match (&one, &two, gap) {
                    (About::All, About::All, Some((g, p))) if first(&mut done, "clearance") => {
                        out.rules.clearance = limit(g);
                        if p - g > 1e-4 {
                            by_kind = true;
                            out.polygon_clearance.get_or_insert(limit(p));
                        }
                        true
                    }
                    (About::Polygons, About::All, Some(_)) | (About::All, About::Polygons, Some(_)) if first(&mut done, "polygons") => {
                        out.polygon_clearance = Some(limit(usual));
                        true
                    }
                    (About::Polygon(n), About::All, Some(_)) | (About::All, About::Polygon(n), Some(_)) => {
                        out.named.entry(n.to_string()).or_default().0.get_or_insert(limit(usual));
                        true
                    }
                    (About::Class(c), About::All, Some((g, _))) | (About::All, About::Class(c), Some((g, _))) => class(&mut out.rules, c).is_some_and(|c| {
                        c.clearance.get_or_insert(limit(g));
                        true
                    }),
                    _ => false,
                }
            }
            "Width" => {
                narrowest = narrowest.min(mm("MINLIMIT").unwrap_or(f64::INFINITY));
                let width = mm("PREFERREDWIDTH").or_else(|| mm("PREFEREDWIDTH")).or_else(|| mm("MINLIMIT"));
                match (&one, width) {
                    (About::All, Some(w)) if first(&mut done, "width") => {
                        out.rules.track_width = w;
                        out.rules.min_track_width = mm("MINLIMIT").unwrap_or(w).min(w);
                        true
                    }
                    (About::Class(c), Some(w)) => class(&mut out.rules, c).is_some_and(|c| {
                        c.track_width.get_or_insert(w);
                        true
                    }),
                    (About::Net(n), Some(w)) => {
                        let nets = vec![net(n)];
                        out.rules.classes.entry(format!("{n} width")).or_insert(NetClass { nets, track_width: Some(w), ..Default::default() });
                        true
                    }
                    _ => false,
                }
            }
            "RoutingVias" if one == About::All && first(&mut done, "vias") => {
                out.rules.via_diameter = mm("WIDTH").unwrap_or(out.rules.via_diameter);
                out.rules.via_drill = mm("HOLEWIDTH").unwrap_or(out.rules.via_drill);
                true
            }
            "HoleSize" if one == About::All && first(&mut done, "holes") => {
                out.rules.min_drill = mm("MINLIMIT").unwrap_or(out.rules.min_drill);
                true
            }
            "MinimumAnnularRing" if one == About::All && first(&mut done, "ring") => {
                out.rules.min_annular_ring = mm("MINIMUMRING").unwrap_or(out.rules.min_annular_ring);
                true
            }
            "HoleToHoleClearance" if one == About::All && first(&mut done, "hole gap") => {
                out.rules.hole_clearance = mm("GAP");
                true
            }
            "BoardOutlineClearance" if one == About::All && first(&mut done, "edge") => {
                out.rules.edge_clearance = mm("GAP").or_else(|| mm("GENERICCLEARANCE")).unwrap_or(out.rules.edge_clearance);
                true
            }
            "ComponentClearance" if one == About::All && first(&mut done, "components") => {
                out.rules.component_clearance = mm("GAP").unwrap_or(out.rules.component_clearance);
                true
            }
            "SilkToSolderMaskClearance" if one == About::All && first(&mut done, "silk") => {
                out.rules.silk_clearance = mm("MINSILKSCREENTOMASKGAP");
                true
            }
            "PolygonConnect" if one == About::All && (matches!(two, About::Polygon(_)) || two == About::All && first(&mut done, "connect")) => {
                let (gap, bridge) = (mm("AIRGAPWIDTH").unwrap_or(0.254), mm("RELIEFCONDUCTORWIDTH").unwrap_or(0.254));
                let how = match r.text("CONNECTSTYLE") {
                    "Direct" => Thermal { gap: 0.0, bridge: 0.0 },
                    "NoConnect" => Thermal { gap, bridge: 0.0 },
                    _ => Thermal { gap, bridge },
                };
                match two {
                    About::Polygon(n) => {
                        out.named.entry(n.to_string()).or_default().1.get_or_insert(how);
                    }
                    _ => out.thermal = Some(how),
                }
                true
            }
            "DiffPairsRouting" if one == About::All && first(&mut done, "pairs") => {
                pair_gap = mm("PREFERREDGAP").or_else(|| mm("PREFEREDGAP")).or_else(|| mm("GAP")).or_else(|| mm("MINLIMIT"));
                pair_width = mm("PREFERREDWIDTH").or_else(|| mm("PREFEREDWIDTH")).or_else(|| mm("MINWIDTH"));
                true
            }
            // Settings for making and checking the board that ask nothing of a design, or that
            // everything here does anyway.
            "ShortCircuit" | "UnRoutedNet" | "RoutingTopology" | "RoutingPriority" | "RoutingLayers" | "RoutingCorners" | "FanoutControl" | "PlaneConnect" | "PlaneClearance"
            | "PasteMaskExpansion" | "SolderMaskExpansion" | "Testpoint" | "TestPointUsage" | "AssemblyTestPointStyle" | "AssemblyTestPointUsage" | "FabricationTestPointStyle"
            | "FabricationTestPointUsage" | "LayerPairs" | "Height" | "ConfinementConstraint" | "NetAntennae" | "UnpouredPolygon" | "SupplyNets" => true,
            _ => false,
        };
        if !known {
            let name = r.text("NAME").trim();
            left.push(if name.is_empty() { kind.to_string() } else { name.to_string() });
        }
    }
    out.rules.via_drill = out.rules.via_drill.min(out.rules.via_diameter);
    // There is one smallest width for the board here; a rule for some nets may allow less.
    out.rules.min_track_width = out.rules.min_track_width.min(narrowest);
    if by_kind {
        notes.say(format!(
            "The distance between copper differs by what it is in Altium. Here {:.2} mm, the smallest for tracks, pads and vias, counts for all of them, and {:.2} mm for polygons.",
            out.rules.clearance,
            out.polygon_clearance.unwrap_or(out.rules.clearance)
        ));
    }
    let usual = [("ring", "annular ring", out.rules.min_annular_ring), ("edge", "distance to the board edge", out.rules.edge_clearance)];
    let usual: Vec<String> = usual.iter().filter(|u| !done.iter().any(|d| d == u.0)).map(|u| format!("{} ({} mm)", u.1, u.2)).collect();
    if !pcb.rules.is_empty() {
        notes.about("The design has no rule for these, so Electura's usual value is checked: ", &usual, ".");
    }
    left.dedup();
    notes.about("Design rules without a counterpart here: ", &left, ".");

    let mut odd = Vec::new();
    for p in &pcb.pairs {
        let nets = [net(p.text("POSITIVENETNAME")), net(p.text("NEGATIVENETNAME"))];
        let name = p.text("NAME").trim().to_string();
        if nets.iter().any(String::is_empty) {
            odd.push(name);
            continue;
        }
        out.rules.pairs.push(DiffPair { name, nets, width: pair_width.unwrap_or(out.rules.track_width), gap: pair_gap.unwrap_or(out.rules.clearance) });
    }
    notes.about("Differential pairs without two nets: ", &odd, ".");
    out
}

fn class<'a>(rules: &'a mut DesignRules, name: &str) -> Option<&'a mut NetClass> {
    if name.eq_ignore_ascii_case("All Nets") {
        return None;
    }
    let key = rules.classes.keys().find(|k| k.eq_ignore_ascii_case(name))?.clone();
    rules.classes.get_mut(&key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_are_understood() {
        assert!(about("All") == About::All && about("InNetClass('Power')") == About::Class("Power"));
        assert!(about("(InNet('GND'))") == About::Net("GND") && about("inpolygon") == About::Polygons);
        let r = Props::parse(b"|GAP=10mil|OBJECTCLEARANCES=ClearanceObj_Track-ClearanceObj_Via:59055;ClearanceObj_Track-ClearanceObj_Hole:0;ClearanceObj_Poly-ClearanceObj_Via:80000;x:1;-:;a-b:z");
        let (lines, polygons) = gaps(&r).unwrap();
        assert!((lines - 0.15).abs() < 1e-5 && (polygons - 0.2032).abs() < 1e-9);
        assert_eq!((limit(0.1778), limit(0.0)), (0.1777, 0.0));
        assert!(about("InNet('A') And OnLayer('Top')") == About::Other && about("Ähm") == About::Other);
    }
}
