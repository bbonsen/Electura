//! What the temperatures mean, in sentences, and everything they rest on.

use super::*;
use crate::feeds::feeds;
use crate::report::{digits, layer_name, mm, with_unit};
use electura_core::netlist::Severity;

pub(super) struct Facts<'a> {
    pub work: &'a HeatAnalyser,
    pub blocks: &'a Blocks,
    pub hottest: &'a Hottest,
    pub parts: &'a [PartResult],
    pub nets: &'a [NetResult],
    pub carriers: &'a [WarmCarrier],
    /// Mean of the board in °C.
    pub mean: f64,
    /// The hottest place with moving air, in °C.
    pub breeze: Option<f64>,
}

/// Warmer than this the numbers say only that it cannot work.
const BURNT: f64 = 250.0;
/// Copper of so many mm² spreads the heat of a part well: more adds little.
const LARGE: f64 = 600.0;

/// The copper at the pads of a part, in mm².
#[derive(Default)]
struct Spread {
    /// All of it, each piece once.
    all: f64,
    /// At the pad that has most, and what a pad has on average when no more than [`LARGE`] counts.
    most: f64,
    usual: f64,
    vias: usize,
}

/// At most this many findings of one kind are listed.
const MOST: usize = 12;

/// Whole degrees, or tenths of small differences.
fn degrees(v: f64) -> String {
    if v.abs() < 10.0 { digits((v * 10.0).round() / 10.0) } else { format!("{v:.0}") }
}

/// `R1`, `R1 and R2`, `R1, R2 and 7 more`.
fn some(names: &[String]) -> String {
    const FEW: usize = 6;
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [front @ .., last] if names.len() <= FEW => format!("{} and {last}", front.join(", ")),
        _ => format!("{} and {} more", names[..FEW - 1].join(", "), names.len() - FEW + 1),
    }
}

impl Facts<'_> {
    /// Side of the smallest squares in mm.
    pub fn smallest(&self) -> f64 {
        self.blocks.grid.columns.iter().map(|c| c.size).min().unwrap_or(1) as f64 * self.blocks.grid.raster.pixel
    }

    fn air(&self) -> f64 {
        self.work.air.celsius
    }

    /// What makes the hottest place warm, in half a sentence per cause.
    fn why(&self) -> String {
        let rise: f64 = self.hottest.causes.iter().map(|c| c.rise).sum();
        let one = |c: &Cause| match c.kind {
            "part" => format!("{} K from {}", degrees(c.rise), c.name),
            _ => format!("{} K from the current in {}", degrees(c.rise), c.name),
        };
        let mut said: Vec<String> = self.hottest.causes.iter().take(3).filter(|c| c.rise > 0.03 * rise).map(one).collect();
        let rest = rise - self.hottest.causes.iter().take(said.len()).map(|c| c.rise).sum::<f64>();
        if rest > 0.03 * rise {
            said.push(format!("{} K from all others", degrees(rest)));
        }
        match said.len() {
            0 => String::new(),
            1 => said.remove(0),
            _ => format!("{} and {}", said[..said.len() - 1].join(", "), said[said.len() - 1]),
        }
    }

    /// What would bring the temperature down where it is highest.
    fn help(&self) -> String {
        let board = self.work.board();
        let rise = self.hottest.temperature - self.air();
        let mut out = String::new();
        let Some(first) = self.hottest.causes.first() else { return out };
        if self.mean - self.air() > 0.6 * rise {
            out += &format!(" The whole board is warm, {} °C on average, so more copper would change little: less dissipation, a larger board or moving air would help.", degrees(self.mean));
        } else if let Some(e) = self.work.entries.iter().find(|e| first.kind == "part" && self.work.given.parts[e.part].reference == first.name) {
            let c = self.copper_at(e);
            out += &if c.most < LARGE {
                format!(" The copper at its pads has {} mm² to spread the heat: a larger area there helps, and vias to an area on another layer.", digits(c.all))
            } else if c.usual < LARGE / 2.0 {
                " Only some of its pads are on a large area of copper: more copper at the others would help.".to_string()
            } else if c.vias < 5 && e.pads.iter().all(|n| self.pads_of(e).any(|p| p.number == *n && p.kind == PadKind::Smd)) {
                " It has enough copper at its pads but hardly any vias in it: some close to the pads, to an area on another layer, would help.".to_string()
            } else {
                " It has large areas of copper at its pads already: thicker copper, more vias right at the pads, a heat sink or less dissipation would help.".to_string()
            };
        } else if let Some(c) = self.carriers.iter().filter(|c| c.net == first.name && c.carrier.kind != "pad").max_by(|a, b| a.carrier.power.total_cmp(&b.carrier.power)) {
            let current = c.carrier.current.map_or(String::new(), |i| format!(" with {} in it", with_unit(i, "A")));
            out += &match c.carrier.layer {
                Some(l) => format!(" Most of it is lost in the {} wide track on {}{current}: twice the width halves that.", mm(c.carrier.width), layer_name(board, l)),
                None => format!(" Most of it is lost in the via at ({:.1}, {:.1}){current}: a second one beside it halves that.", c.carrier.x, c.carrier.y),
            };
        }
        if let Some(b) = self.breeze.filter(|b| self.hottest.temperature - b > 0.1 * rise) {
            out += &format!(" Air moving at {} m/s would bring it to {} °C.", digits(BREEZE), degrees(b));
        }
        out
    }

    /// The pads the heat of a part goes through.
    fn pads_of<'b>(&'b self, e: &'b Entry) -> impl Iterator<Item = &'b PlacedPad> + 'b {
        let part = &self.work.given.parts[e.part].reference;
        self.work.pads.iter().filter(move |p| p.reference == *part && e.pads.contains(&p.number))
    }

    /// The copper these pads are on, all layers together.
    fn copper_at(&self, e: &Entry) -> Spread {
        let mut found: Vec<(usize, usize)> = Vec::new();
        let mut out = Spread::default();
        let mut pads = 0.0;
        for p in self.pads_of(e) {
            let mut here = 0.0;
            for layer in p.first_layer..=p.last_layer {
                let Some((area, piece)) = self.work.conductor(self.blocks, layer, [p.x, p.y]) else { continue };
                here += area;
                if !found.contains(&(layer, piece)) {
                    found.push((layer, piece));
                    out.all += area;
                }
            }
            pads += 1.0;
            out.most = out.most.max(here);
            out.usual += here.min(LARGE);
        }
        out.usual /= f64::max(pads, 1.0);
        let insides: Vec<Inside> = self.blocks.copper.iter().map(|c| Inside::new(c)).collect();
        // The middle of a via is a hole, so a point on its ring.
        let has = |v: &electura_core::Via, layer: usize| insides.get(layer).and_then(|i| i.piece_at(to_nm([v.x + (v.diameter + v.drill) / 4.0, v.y])));
        out.vias = self.work.board().vias.iter().filter(|v| found.iter().any(|&(layer, piece)| has(v, layer) == Some(piece))).count();
        out
    }

    pub fn findings(&self) -> Vec<Finding> {
        let o = &self.work.options;
        let board = self.work.board();
        let mut out: Vec<Finding> = Vec::new();
        let mut add = |severity, code: &str, message: String, at: Option<([f64; 2], usize)>, items: Vec<String>| {
            out.push(Finding { severity, code: code.into(), message, x: at.map(|a| a.0[0]), y: at.map(|a| a.0[1]), layer: at.map(|a| a.1), items });
        };
        let h = self.hottest;
        let place = ([h.x, h.y], h.layer);
        let items: Vec<String> = h.causes.first().filter(|c| c.kind == "part").map(|c| format!("c:{}", c.name)).into_iter().collect();
        let on = layer_name(board, h.layer);
        // At whose pads it is, if at any.
        let under = self.work.pads.iter().filter(|p| p.kind != PadKind::Npth && (p.first_layer..=p.last_layer).contains(&h.layer)).find(|p| p.outlines().iter().any(|s| electura_core::geom::point_shape_distance([h.x, h.y], s) <= 0.05));
        let at = under.map_or_else(|| format!("at ({:.1}, {:.1}) on {on}", h.x, h.y), |p| format!("at the pads of {}", p.reference));
        if h.temperature > BURNT || !self.work.settled {
            add(Severity::Error, "burnt", format!("The board does not survive this: {at} it would pass {BURNT:.0} °C, far more than solder and laminate stand. The numbers say no more than that. The heat comes from {}.", some(&h.causes.iter().map(|c| c.name.clone()).collect::<Vec<_>>())), Some(place), items);
        } else {
            let over = h.temperature > o.board_limit;
            let limit = if over { format!(" That is above the {} °C set as the limit for the board.", digits(o.board_limit)) } else { String::new() };
            add(
                if over { Severity::Warning } else { Severity::Info },
                "hottest",
                format!("The board gets warmest {at}: {} °C, {} K above the air. Of that comes {}.{limit}{}", degrees(h.temperature), degrees(h.temperature - self.air()), self.why(), self.help()),
                Some(place),
                items,
            );
        }

        let hot: Vec<&PartResult> = self.parts.iter().filter(|p| p.inside.is_some_and(|t| t > o.part_limit)).collect();
        for p in hot.iter().take(MOST) {
            let (inside, rth) = (p.inside.expect("filtered"), p.rth.unwrap_or(0.0));
            let own = inside - p.board;
            // Through a housing less goes into the pads than the part turns into heat.
            let housed = self.work.entries.iter().any(|e| e.chip.is_some() && self.work.given.parts[e.part].reference == p.reference);
            let through = if housed { own / rth.max(LEAST_RTH) } else { p.power - p.aside.unwrap_or(0.0) };
            let better = if own > p.board - self.air() {
                "Most of that arises within the part: a package with a lower thermal resistance or less dissipation would help."
            } else {
                "Most of that is the board beneath it: a cooler board would help."
            };
            add(Severity::Warning, "part-hot", format!("Inside, {} reaches {} °C: {} °C at its pads and {} K from {} through {} K/W. The limit is set to {} °C. {better}", p.reference, degrees(inside), degrees(p.board), degrees(own), with_unit(through, "W"), digits(rth), digits(o.part_limit)), Some(([p.x, p.y], p.layer)), vec![format!("c:{}", p.reference)]);
        }
        if hot.len() > MOST {
            add(Severity::Warning, "part-hot", format!("{} more parts are warmer inside than {} °C.", hot.len() - MOST, digits(o.part_limit)), None, hot[MOST..].iter().map(|p| format!("c:{}", p.reference)).collect());
        }

        for e in self.work.entries.iter().filter(|e| e.nodes.is_empty() && self.work.given.parts[e.part].power > 0.0) {
            let p = &self.work.given.parts[e.part];
            add(Severity::Error, "part-not-on-board", format!("{} has no pads inside the outline of the board, or none of the pins its heat is to go through: its {} are left out. Place it on the board.", p.reference, with_unit(p.power, "W")), None, vec![format!("c:{}", p.reference)]);
        }
        for n in self.work.nets.iter().filter(|n| n.lost > 0.01 * n.power) {
            add(Severity::Warning, "copper-off-board", format!("Part of the copper of {} lies outside the board: {} of its loss are left out.", n.name, with_unit(n.lost, "W")), None, Vec::new());
        }
        for n in self.nets {
            let (Some(warm), Some(cold)) = (n.drop.as_ref(), n.cold_drop) else { continue };
            if (warm.volts - cold).abs() > 0.02 * cold.abs() {
                add(Severity::Info, "warm-drop", format!("{} loses {} between {} and {} once the copper is warm; with all of it at {} °C it would be {}.", n.net, with_unit(warm.volts.abs(), "V"), warm.from, warm.to, digits(self.air()), with_unit(cold.abs(), "V")), None, Vec::new());
            }
        }
        let unknown: Vec<String> = self.parts.iter().filter(|p| p.rth.is_none() && p.power > 0.0).map(|p| p.reference.clone()).collect();
        if !unknown.is_empty() {
            add(Severity::Info, "inside-unknown", format!("How warm {} {} inside is not known: that takes the thermal resistance from the chip to the pads, from the datasheet.", some(&unknown), if unknown.len() == 1 { "gets" } else { "get" }), None, unknown.iter().map(|r| format!("c:{r}")).collect());
        }
        for p in self.work.given.not_fitted.iter().filter(|p| p.power > 0.0) {
            add(Severity::Info, "not-fitted", format!("{} is not fitted, so its {} are left out.", p.reference, with_unit(p.power, "W")), None, vec![format!("c:{}", p.reference)]);
        }
        for p in &self.work.given.problems {
            add(Severity::Warning, "property", p.message.clone(), None, vec![format!("c:{}", p.reference)]);
        }
        out.sort_by_key(|f| f.severity);
        out
    }

    /// Everything the numbers rest on, to be shown with them.
    pub fn assumptions(&self) -> Vec<String> {
        let w = self.work;
        let o = &w.options;
        let board = w.board();
        let rise = self.hottest.temperature - self.air();
        let up = self.hottest.layer != electura_core::board::bottom_layer(board) || board.stackup.copper.len() < 2;
        let (convection, radiation) = (w.air.convection(up, rise), w.air.radiation(rise));
        let gives = format!("At the hottest place that makes {} W/(m² K)", digits(convection + radiation));
        let radiated = format!("{} by radiation with an emissivity of {} (solder mask has 0.9, bare metal far less)", digits(radiation), digits(o.emissivity));
        let mut out = vec![
            "Everything has been switched on for so long that no temperature changes any more, some ten minutes or more.".to_string(),
            match o.cooling {
                Cooling::Flat => format!("The board lies flat in still air of {} °C, top side up, free on all sides, without an enclosure. {gives}, {radiated}.", digits(o.air)),
                Cooling::Upright => format!("The board stands upright in still air of {} °C, free on all sides, without an enclosure. {gives}, {radiated}.", digits(o.air)),
                Cooling::Flow => format!("Air of {} °C flows along both sides at {} m/s. {gives}, {radiated}. Nothing stands in the way of the air.", digits(o.air), digits(o.speed)),
                Cooling::Fixed => format!("Both sides give off {} W/(m² K) to air of {} °C, as entered, radiation included.", digits(o.coefficient), digits(o.air)),
            },
        ];
        if o.cooling != Cooling::Fixed {
            out.push("What leaves with the air follows textbook formulas for plates, with the size of the whole board.".into());
        }
        let layers: Vec<String> = board.stackup.copper.iter().enumerate().map(|(i, l)| format!("{} {} µm", layer_name(board, i), digits(l.thickness_um))).collect();
        out.push(format!("Copper conducts {} W/(m K), the board material {} along and {} through the board; FR-4 has 0.81 and 0.29. Copper: {}, at equal distances in {} mm. Holes are plated with {} µm and not filled.", digits(COPPER), digits(o.along), digits(o.through), layers.join(", "), digits(board.stackup.thickness), digits(o.plating)));
        if w.given.parts.iter().any(|p| p.power > 0.0) {
            let given: Vec<&Entry> = w.entries.iter().filter(|e| !e.nodes.is_empty() && w.given.parts[e.part].power > 0.0).collect();
            let names = |housed: bool| -> Vec<String> { given.iter().filter(|e| e.chip.is_some() == housed).map(|e| w.given.parts[e.part].reference.clone()).collect() };
            out.push("The heat of a part goes into the board through its pads: through a pad much larger than the others and what is on its net, else through all by their area.".into());
            let (housed, plain) = (names(true), names(false));
            if !housed.is_empty() {
                out.push(format!("{} also {} heat through the housing: to the board beneath it, to the other leads and from its top to the air. For that the housing counts as warm as the chip, of a plastic with {} W/(m K), {} mm above the board.", some(&housed), if housed.len() == 1 { "gives" } else { "give" }, digits(housing::PLASTIC), digits(housing::GAP)));
                let unknown: Vec<String> = given.iter().filter(|e| e.chip.is_some()).map(|e| &w.given.parts[e.part]).filter(|p| p.rth.is_none()).map(|p| p.reference.clone()).collect();
                if !unknown.is_empty() {
                    out.push(format!("What lies between chip and pads is not given for {} and counts as {} K/W. The less it is taken to be, the less goes through the housing.", some(&unknown), digits(USUAL_RTH)));
                }
            }
            if !plain.is_empty() {
                out.push(format!("For {} nothing goes through the housing: it is no flat part, its footprint has no drawing of the body, or its heat is given per pin. The board beneath counts as bare.", some(&plain)));
            }
            let without: Vec<String> = w.given.parts.iter().filter(|p| p.power > 0.0 && p.rair.is_none()).map(|p| p.reference.clone()).collect();
            if !without.is_empty() {
                out.push(format!("No other way out is given for {}: with a heat sink, or standing up from the board, {} much too warm here until the resistance from chip to air is entered.", some(&without), if without.len() == 1 { "it comes out" } else { "they come out" }));
            }
        }
        for p in w.given.parts.iter().filter(|p| p.rair.is_some()) {
            let unknown = if p.rth.is_none() && !w.entries.iter().any(|e| e.chip.is_some() && w.given.parts[e.part].reference == p.reference) { " What lies between its chip and pads is not given and counts as nothing." } else { "" };
            out.push(format!("{} also gives heat to the air past the board, through {} K/W as entered: housing or heat sink alone, whatever its temperature and however the air moves.{unknown}", p.reference, digits(p.rair.expect("filtered"))));
        }
        if self.parts.iter().any(|p| p.rth.is_some()) {
            out.push("Inside a part it is as warm as its pads plus what goes into them times thermal resistance. That has to be the resistance from the chip to the pads or the case beneath; the one from the chip to the air has a board in it already.".into());
        }
        let silent: Vec<String> = w.netlist.components.iter().filter(|c| !c.dnp && !w.given.parts.iter().any(|p| p.reference == c.reference && p.power > 0.0)).map(|c| c.reference.clone()).collect();
        if !silent.is_empty() {
            out.push(format!("No dissipation is given for {}: {} as giving no heat.", some(&silent), if silent.len() == 1 { "it counts" } else { "they count" }));
        }
        let warm: Vec<String> = self.nets.iter().map(|n| n.net.clone()).collect();
        let mut other: Vec<String> = feeds(&w.netlist).feeds.into_iter().map(|f| f.net).filter(|n| !warm.contains(n)).collect();
        other.sort_by(|a, b| natural_cmp(a, b));
        other.dedup();
        let mut copper = if warm.is_empty() {
            "The copper gives no heat: no net has both a source and a load, which are entered under Voltage drop.".to_string()
        } else {
            format!("The copper gives heat in {} only, where a source and a load are known, and for direct current. Its resistance follows its temperature: 0.393 % more per kelvin.", some(&warm))
        };
        if !other.is_empty() {
            copper += &format!(" {} {} a source or a load on the board.", some(&other), if other.len() == 1 { "lacks" } else { "lack" });
        }
        out.push(copper);
        out.push(format!("The limits of {} °C for the board and {} °C inside parts are common values, not a standard: the datasheets decide.", digits(o.board_limit), digits(o.part_limit)));
        let narrow = w.nets.iter().flat_map(|n| board.tracks.iter().filter(move |t| t.net == n.name)).map(|t| t.width).fold(f64::INFINITY, f64::min);
        if narrow < 3.0 * self.smallest() {
            out.push(format!("On a board of this size the calculation sees nothing smaller than {} mm, which is coarse for tracks of {} mm: their own warming comes out up to a tenth too small.", mm(self.smallest()), mm(narrow)));
        }
        out.push("How good this is: within 5 % where a formula gives the answer. Against published boards in still air, the rise of the chip came out: SOT-223 between 24 % too low and 26 % too high, SO-8 between 20 % too low and 8 % too high, SOT-23 1 to 3 % too low, a WSON with a pad beneath 2 to 21 % too high, TO-252 between 18 % too low and 34 % too high. One report on SOT-223 (TI SNVA036B) is not met, its values come out 21 to 38 % too high here; other measurements with the same areas of copper contradict it.".into());
        out.push("Which way it is off depends on the copper: with hardly any it mostly comes out too high, with large areas mostly too low, by up to a quarter, and once, for a TO-252 on four full planes, by 44 %. Leave a margin, and measure what matters.".into());
        out
    }
}
