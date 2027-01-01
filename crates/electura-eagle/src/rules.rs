//! Design rules, copper layers and net classes.
//!
//! | Eagle | Electura |
//! |---|---|
//! | `mdWireWire` | clearance |
//! | `msWidth`, `msDrill` | least track width, least drill |
//! | `mdCopperDimension`, `mdDrill` | distance to the edge, distance of holes |
//! | `rlMinViaOuter` | least annular ring |
//! | net class 0 | the usual track width and via drill |
//! | other net classes | net classes |
//! | `layerSetup`, `mtCopper`, `mtIsolate` | the copper layers and the thickness of the board |
//!
//! The whole set travels with the board and goes back into an Eagle file, with what was changed.

use crate::notes::Notes;
use crate::shape::{number, r6, round};
use crate::xml::{self, Element};
use electura_core::{Board, CopperLayer, DesignRules, NetClass, Stackup};
use std::collections::BTreeMap;

/// Key in [`Board::foreign`] of the rules as Eagle has them.
pub(crate) const RULES: &str = "eagle-rules";

/// The values of `<designrules>` by name, with Eagle's own where the file has none.
#[derive(Clone, Debug, Default)]
pub(crate) struct Drc(BTreeMap<String, String>);

/// `8mil`, `0.2mm`, `10mic`, `0.1inch` in millimetres; a number without a unit as it is.
fn length(text: &str) -> Option<f64> {
    let text = text.trim();
    let end = text.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(text.len());
    let v: f64 = text[..end].trim().parse().ok()?;
    let per = match &text[end..] {
        "mil" => 0.0254,
        "mic" => 0.001,
        "inch" | "in" => 25.4,
        _ => 1.0,
    };
    Some(r6(v * per)).filter(|v| v.is_finite() && v.abs() < 1e4)
}

impl Drc {
    pub fn read(rules: Option<&Element>) -> Drc {
        Drc(rules.map(|r| r.all("param").map(|p| (p.get("name").to_string(), p.get("value").to_string())).collect()).unwrap_or_default())
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// A length in millimetres, or a number.
    pub fn get(&self, name: &str, usual: f64) -> f64 {
        self.text(name).and_then(length).unwrap_or(usual)
    }

    fn list(&self, name: &str) -> Vec<f64> {
        self.text(name).unwrap_or("").split_whitespace().filter_map(length).collect()
    }

    /// The width of a copper ring that is not given: a part of the drill within limits.
    fn ring(&self, drill: f64, what: &str) -> f64 {
        let (part, min, max) = if what == "Pad" { ("rvPadTop", "rlMinPadTop", "rlMaxPadTop") } else { ("rvViaOuter", "rlMinViaOuter", "rlMaxViaOuter") };
        let (min, max) = (self.get(min, if what == "Pad" { 0.254 } else { 0.2032 }), self.get(max, 0.508));
        r6(drill + 2.0 * (drill * self.get(part, 0.25)).min(max).max(min))
    }

    pub fn pad_diameter(&self, drill: f64) -> f64 {
        self.ring(drill, "Pad")
    }

    pub fn via_diameter(&self, drill: f64) -> f64 {
        self.ring(drill, "Via")
    }

    /// The corner radius of an SMD pad as a part of its shorter side.
    pub fn corner(&self, short: f64, roundness: f64) -> f64 {
        let own = if short > 0.0 { (short * self.get("srRoundness", 0.0)).min(self.get("srMaxRoundness", 0.0)).max(self.get("srMinRoundness", 0.0)) / short } else { 0.0 };
        round((roundness / 200.0).max(own).clamp(0.0, 0.5), 1e4)
    }

    /// The numbers of the copper layers in `(1*2+15*16)`.
    fn setup(&self) -> Vec<u32> {
        let mut out: Vec<u32> = self.text("layerSetup").unwrap_or("").split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).filter(|n| (1..=16).contains(n)).collect();
        out.extend([1, 16]);
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The copper layers of a board: Eagle numbers them 1 (top) to 16 (bottom).
#[derive(Clone, Debug)]
pub(crate) struct Copper(pub Vec<u32>);

impl Copper {
    /// The layers the rules name, and those that have tracks all the same.
    pub fn read(drc: &Drc, board: &Element) -> Copper {
        let mut layers = drc.setup();
        for s in board.items("signals", "signal") {
            layers.extend(s.children.iter().filter(|c| c.name != "via").filter_map(|c| c.get("layer").parse::<u32>().ok()).filter(|n| (1..=16).contains(n)));
        }
        layers.sort_unstable();
        layers.dedup();
        Copper(layers)
    }

    pub fn index(&self, layer: &str) -> Option<usize> {
        let n: u32 = layer.parse().ok()?;
        self.0.iter().position(|l| *l == n)
    }

    /// The numbers for the layers of a board: those it had in Eagle, or 1, 2, … and 16.
    pub fn numbers(board: &Board) -> Copper {
        let count = board.stackup.copper.len().clamp(2, 16);
        let old = Drc::read(kept(board).as_ref()).setup();
        Copper(if old.len() == count { old } else { (1..count as u32).chain([16]).collect() })
    }

    pub fn stackup(&self, drc: &Drc, names: &BTreeMap<u32, String>) -> Stackup {
        let (copper, isolation) = (drc.list("mtCopper"), drc.list("mtIsolate"));
        let sensible = |v: &&f64| **v > 0.0 && **v < 10.0;
        let layers: Vec<CopperLayer> = self
            .0
            .iter()
            .map(|n| CopperLayer {
                name: names.get(n).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| format!("Layer {n}")),
                thickness_um: r6(copper.get(*n as usize - 1).filter(sensible).unwrap_or(&0.035) * 1000.0),
            })
            .collect();
        let gaps: Vec<f64> = isolation.iter().take(self.0.len() - 1).filter(sensible).copied().collect();
        let total = gaps.iter().sum::<f64>() + layers.iter().map(|l| l.thickness_um / 1000.0).sum::<f64>();
        let whole = gaps.len() == self.0.len() - 1 && (0.1..=10.0).contains(&total);
        Stackup { copper: layers, thickness: if whole { round(total, 1e3) } else { 1.6 } }
    }
}

/// Eagle's values beyond which nothing is set.
const DISTANCES: [&str; 7] = ["mdWireVia", "mdWirePad", "mdViaVia", "mdViaPad", "mdPadPad", "mdSmdPad", "mdSmdSmd"];

/// The design rules, without net classes. `classes` holds class 0.
pub(crate) fn rules(drc: &Drc, classes: &[Class], notes: &mut Notes) -> DesignRules {
    let mut out = DesignRules::default();
    if !drc.0.is_empty() {
        out.clearance = drc.get("mdWireWire", out.clearance);
        out.min_track_width = drc.get("msWidth", out.min_track_width);
        out.min_drill = drc.get("msDrill", out.min_drill);
        out.min_annular_ring = drc.get("rlMinViaOuter", out.min_annular_ring).min(drc.get("rlMinPadTop", f64::INFINITY));
        out.edge_clearance = drc.get("mdCopperDimension", out.edge_clearance);
        out.hole_clearance = drc.text("mdDrill").and_then(length);
        if DISTANCES.iter().any(|n| (drc.get(n, out.clearance) - out.clearance).abs() > 1e-6) {
            notes.say("Eagle has a distance of its own for tracks, vias and pads against each other. Electura has one: that between two tracks is taken.");
        }
    }
    out.track_width = out.track_width.max(out.min_track_width);
    if let Some(usual) = classes.iter().find(|c| c.number == 0) {
        out.track_width = if usual.width > 0.0 { usual.width.max(out.min_track_width) } else { out.track_width };
        out.clearance = out.clearance.max(usual.clearance);
        out.via_drill = if usual.drill > 0.0 { usual.drill } else { out.via_drill };
    }
    out.via_drill = out.via_drill.max(out.min_drill);
    out.via_diameter = if drc.0.is_empty() { out.via_diameter } else { drc.via_diameter(out.via_drill) };
    out
}

/// A net class of the file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Class {
    pub number: u32,
    pub name: String,
    pub width: f64,
    pub drill: f64,
    pub clearance: f64,
}

pub(crate) fn classes(of: &Element, notes: &mut Notes) -> Vec<Class> {
    let mut out: Vec<Class> = Vec::new();
    for c in of.items("classes", "class") {
        let Ok(number) = c.get("number").parse::<u32>() else { continue };
        let own = |e: &&Element| e.get("class").parse::<u32>().ok() == Some(number);
        let clearance = c.all("clearance").find(own).map_or(0.0, |e| e.n("value"));
        if c.all("clearance").any(|e| !own(&e) && e.n("value") > 0.0) {
            notes.say("Eagle has distances between two net classes. Electura has one distance for each class: only that of a class to itself is taken.");
        }
        let name = if c.get("name").trim().is_empty() { format!("Class {number}") } else { c.get("name").trim().to_string() };
        if !out.iter().any(|o| o.number == number) {
            out.push(Class { number, name, width: c.n("width"), drill: c.n("drill"), clearance });
        }
    }
    out
}

/// Put nets into their classes. `nets` gives the class number and the name of a net.
pub(crate) fn assign(rules: &mut DesignRules, classes: &[Class], nets: impl IntoIterator<Item = (u32, String)>) {
    let mut members: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for (class, net) in nets {
        members.entry(class).or_default().push(net);
    }
    for c in classes.iter().filter(|c| c.number != 0) {
        let mut nets = members.remove(&c.number).unwrap_or_default();
        nets.sort();
        nets.dedup();
        if nets.is_empty() && c.width == 0.0 && c.clearance == 0.0 {
            continue;
        }
        let set = |v: f64| (v > 0.0).then_some(v);
        rules.classes.insert(c.name.clone(), NetClass { nets, clearance: set(c.clearance), track_width: set(c.width), ..Default::default() });
    }
}

/// The rules a board came with.
fn kept(board: &Board) -> Option<Element> {
    board.foreign.get(RULES).and_then(|l| l.first()).and_then(|t| xml::parse(t).ok())
}

/// `<designrules>` of a board: those it came with, with what Electura has now. `pads` are the drill
/// and the smallest size of the pads with a hole.
pub(crate) fn element(board: &Board, pads: &[(f64, f64)]) -> Element {
    let mut e = kept(board).unwrap_or_else(|| Element::new("designrules").with("name", "Electura"));
    let r = &board.rules;
    let size = |v: f64| format!("{}mm", number(v));
    let old = Drc::read(Some(&e));
    let numbers = Copper::numbers(board).0;
    let mut wanted: Vec<(&str, String)> = Vec::new();
    // Only what differs is written, so that a rule given in mils stays that way.
    let mut want = |name: &'static str, v: f64| {
        if old.text(name).and_then(length).is_none_or(|o| (o - v).abs() > 1e-6) {
            wanted.push((name, size(v)));
        }
    };
    let clearance_changed = (old.get("mdWireWire", -1.0) - r.clearance).abs() > 1e-6;
    want("mdWireWire", r.clearance);
    if clearance_changed {
        DISTANCES.iter().for_each(|n| want(n, r.clearance));
    }
    want("msWidth", r.min_track_width);
    want("msDrill", r.min_drill);
    want("mdCopperDimension", r.edge_clearance);
    if let Some(hole) = r.hole_clearance {
        want("mdDrill", hole);
    }
    if old.0.is_empty() || (old.get("rlMinViaOuter", 0.2032).min(old.get("rlMinPadTop", f64::INFINITY)) - r.min_annular_ring).abs() > 1e-6 {
        for name in ["rlMinPadTop", "rlMinPadInner", "rlMinPadBottom", "rlMinViaOuter", "rlMinViaInner"] {
            want(name, r.min_annular_ring);
        }
    }
    if old.setup() != numbers || old.0.is_empty() {
        wanted.push(("layerSetup", format!("({})", numbers.iter().map(u32::to_string).collect::<Vec<_>>().join("*"))));
    }
    let same_stack = Copper(numbers.clone()).stackup(&old, &BTreeMap::new());
    let thicknesses = |s: &Stackup| s.copper.iter().map(|c| c.thickness_um).collect::<Vec<_>>();
    if thicknesses(&same_stack) != thicknesses(&board.stackup) || (same_stack.thickness - board.stackup.thickness).abs() > 1e-6 || old.0.is_empty() {
        let mut copper = [0.035; 16];
        for (n, l) in numbers.iter().zip(&board.stackup.copper) {
            copper[*n as usize - 1] = l.thickness_um / 1000.0;
        }
        let gaps = numbers.len() - 1;
        let gap = ((board.stackup.thickness - board.stackup.copper.iter().map(|c| c.thickness_um / 1000.0).sum::<f64>()) / gaps as f64).max(0.01);
        let list = |v: &[f64]| v.iter().map(|v| size(*v)).collect::<Vec<_>>().join(" ");
        let mut isolation = [0.2; 15];
        isolation[..gaps].fill(gap);
        wanted.push(("mtCopper", list(&copper)));
        wanted.push(("mtIsolate", list(&isolation)));
    }
    let set = |e: &mut Element, name: &str, value: String| match e.children.iter_mut().find(|p| p.name == "param" && p.get("name") == name) {
        Some(p) => p.attrs = vec![("name".into(), name.into()), ("value".into(), value)],
        None => e.children.push(Element::new("param").with("name", name).with("value", value)),
    };
    for (name, value) in wanted {
        set(&mut e, name, value);
    }
    // Eagle has no size for vias, but the part of the drill that the ring is.
    let ring = (r.via_diameter - r.via_drill) / 2.0;
    if r.via_drill > 0.0 && ring > 0.0 && (Drc::read(Some(&e)).via_diameter(r.via_drill) - r.via_diameter).abs() > 1e-6 {
        set(&mut e, "rvViaOuter", number(ring / r.via_drill));
        if Drc::read(Some(&e)).get("rlMaxViaOuter", 0.508) < ring {
            set(&mut e, "rlMaxViaOuter", size(ring));
        }
    }
    // Eagle makes a pad or a via larger when its ring is smaller than by these rules: then they give way.
    let vias: Vec<(f64, f64)> = board.vias.iter().map(|v| (v.drill, v.diameter)).collect();
    for (what, part, least, items) in [("Pad", "rvPadTop", "rlMinPadTop", pads), ("Via", "rvViaOuter", "rlMinViaOuter", &vias[..])] {
        let now = Drc::read(Some(&e));
        if items.iter().any(|(drill, size)| now.ring(*drill, what) > size + 1e-6) {
            let smallest = items.iter().map(|(drill, size)| (size - drill) / 2.0).fold(f64::INFINITY, f64::min).max(0.0);
            set(&mut e, part, "0".to_string());
            if now.get(least, f64::INFINITY) > smallest {
                set(&mut e, least, size(r6(smallest)));
            }
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(list: &[(&str, &str)]) -> Element {
        Element::new("designrules").with("name", "x").inside(list.iter().map(|(n, v)| Element::new("param").with("name", *n).with("value", *v)))
    }

    #[test]
    fn lengths_have_units() {
        assert_eq!(["8mil", "0.2mm", "10mic", "0.1inch", "0.25", "x", ""].map(length), [Some(0.2032), Some(0.2), Some(0.01), Some(2.54), Some(0.25), None, None]);
    }

    #[test]
    fn layers_and_thickness() {
        let e = params(&[("layerSetup", "(1+2*15+16)"), ("mtCopper", "0.035mm 0.017mm 0.035mm"), ("mtIsolate", "0.2mm 1.1mm 0.2mm 9mm")]);
        let drc = Drc::read(Some(&e));
        let copper = Copper::read(&drc, &Element::new("board"));
        assert_eq!(copper.0, [1, 2, 15, 16]);
        assert_eq!((copper.index("15"), copper.index("3"), copper.index("x")), (Some(2), None, None));
        let s = copper.stackup(&drc, &BTreeMap::from([(1, "Top".to_string())]));
        assert_eq!(s.copper.iter().map(|l| (l.name.as_str(), l.thickness_um)).collect::<Vec<_>>(), [("Top", 35.0), ("Layer 2", 17.0), ("Layer 15", 35.0), ("Layer 16", 35.0)]);
        assert_eq!(s.thickness, 1.622);
    }

    #[test]
    fn rings_and_corners_within_their_limits() {
        let drc = Drc::default();
        assert_eq!(drc.pad_diameter(0.8), 1.308);
        assert_eq!(drc.pad_diameter(1.6), 2.4);
        assert_eq!(drc.pad_diameter(4.0), 5.016);
        assert_eq!((drc.corner(1.0, 0.0), drc.corner(1.0, 100.0), drc.corner(1.0, 30.0)), (0.0, 0.5, 0.15));
    }

    #[test]
    fn unchanged_rules_go_back_as_they_were() {
        let e = params(&[("mdWireWire", "8mil"), ("mdWireVia", "10mil"), ("msWidth", "6mil"), ("msDrill", "0.3mm"), ("mdCopperDimension", "10mil"), ("rlMinPadTop", "8mil"), ("rlMinViaOuter", "8mil"),
            ("layerSetup", "(1*16)"), ("mtCopper", "0.035mm 0.035mm"), ("mtIsolate", "1.5mm"), ("psTop", "-1")]);
        let mut notes = Notes::default();
        let drc = Drc::read(Some(&e));
        let mut board = Board { rules: rules(&drc, &[], &mut notes), stackup: Copper(vec![1, 16]).stackup(&drc, &BTreeMap::new()), ..Default::default() };
        assert_eq!((board.rules.clearance, board.rules.min_track_width), (0.2032, 0.1524));
        assert_eq!(notes.done().len(), 1);
        board.foreign.insert(RULES.into(), vec![xml::to_text(&e)]);
        assert_eq!(element(&board, &[]), e);
        board.rules.clearance = 0.3;
        let changed = Drc::read(Some(&element(&board, &[])));
        assert_eq!([changed.text("mdWireWire"), changed.text("mdWireVia"), changed.text("msWidth")], [Some("0.3mm"), Some("0.3mm"), Some("6mil")]);
        // A board that never was in Eagle gives rules that say the same.
        let fresh = Board::default();
        let drc = Drc::read(Some(&element(&fresh, &[])));
        let back = rules(&drc, &[], &mut Notes::default());
        assert_eq!((back.clearance, back.min_drill, back.edge_clearance, back.min_annular_ring), (fresh.rules.clearance, fresh.rules.min_drill, fresh.rules.edge_clearance, fresh.rules.min_annular_ring));
        assert_eq!(Copper(vec![1, 16]).stackup(&drc, &BTreeMap::new()).thickness, 1.6);
    }
}
