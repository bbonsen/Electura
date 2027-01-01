//! From voltages to numbers and sentences a person can use.

use crate::capacity::{area_for_current, barrel_area, current_for_rise};
use crate::feeds::{is_ground, Feeds, Kind};
use crate::mesh::Element;
use crate::network::{gradients, Celsius, Network, Pin};
use crate::Options;
use electura_core::board::{bottom_layer, Owner, PlacedPad};
use electura_core::clip::{to_nm, Inside};
use electura_core::geom::{closest_on_segment, Grid};
use electura_core::netlist::Severity;
use electura_core::{Board, PadKind, Track};
use serde::Serialize;
use std::borrow::Cow;

/// A source, with what it has to give.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceResult {
    #[serde(rename = "ref")]
    pub reference: String,
    pub pin: String,
    pub voltage: f64,
    pub current: f64,
    pub x: f64,
    pub y: f64,
}

/// A load, with what reaches it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LoadResult {
    #[serde(rename = "ref")]
    pub reference: String,
    pub pin: String,
    pub current: f64,
    /// Not given: no copper connects it to a source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voltage: Option<f64>,
    /// Below the source that feeds it; negative in a net that takes current back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop: Option<f64>,
    pub x: f64,
    pub y: f64,
}

/// What flows in a track, via or plated pin.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Carrier {
    /// `track`, `via` or `pad`.
    pub kind: &'static str,
    /// Key of the item in the editor: `t:<id>`, `v:<id>` or `c:<ref>`.
    pub item: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<usize>,
    /// Width of a track, drill of a hole.
    pub width: f64,
    /// The largest current through its cross-section. Not given where the track lies in a wider
    /// piece of copper of its net, which shares the current.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    /// The current that warms it up by as much as is allowed.
    pub limit: f64,
    /// Voltage from one end to the other.
    pub drop: f64,
    /// Loss in it, in watts.
    pub power: f64,
    /// Where the current is largest.
    pub x: f64,
    pub y: f64,
}

/// Loss in a poured zone, or in what is neither track nor zone.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LayerLoss {
    pub layer: usize,
    pub power: f64,
}

/// Heat made in a small piece of copper: a source for a thermal analysis. Together they are all of
/// the loss.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Heat {
    pub layer: usize,
    pub x: f64,
    pub y: f64,
    /// Area of the piece in square millimetres.
    pub area: f64,
    /// In watts.
    pub power: f64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub severity: Severity,
    /// Stable machine-readable name, e.g. `track-current`.
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<usize>,
    /// Keys of the items in the editor.
    pub items: Vec<String>,
}

/// The largest difference between a load and the source that feeds it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Drop {
    /// Negative in a net that takes current back: the load is above the source.
    pub volts: f64,
    /// Of the voltage of the source; not given for a source of 0 V.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<f64>,
    /// Pins as `J1 pad 1`.
    pub from: String,
    pub to: String,
}

pub(crate) struct Fields<'a> {
    pub network: &'a Network,
    pub volts: &'a [f64],
    pub celsius: Celsius<'a>,
}

impl Fields<'_> {
    /// Change of the voltage per millimetre in an element, `None` where there is no voltage.
    pub fn slope(&self, layer: usize, i: usize) -> Option<[f64; 2]> {
        let e = &self.network.meshes[layer].elements[i];
        let v = self.network.corners(layer, i).map(|n| self.volts[n]);
        if v.iter().any(|v| v.is_nan()) {
            return None;
        }
        let g = gradients(e);
        // From the first corner, so that small differences keep their digits.
        Some([0, 1].map(|k| (v[1] - v[0]) * g[1][k] + (v[2] - v[0]) * g[2][k]))
    }

    /// Loss in an element in watts.
    pub fn loss(&self, layer: usize, i: usize) -> f64 {
        let e = &self.network.meshes[layer].elements[i];
        self.slope(layer, i).map_or(0.0, |s| self.network.sheet_at(layer, self.celsius, e.centre) * (s[0] * s[0] + s[1] * s[1]) * e.area)
    }

    pub fn elements(&self) -> impl Iterator<Item = (usize, usize, &Element)> {
        self.network.meshes.iter().enumerate().flat_map(|(l, m)| m.elements.iter().enumerate().map(move |(i, e)| (l, i, e)))
    }

    /// Current through every barrel, from its first layer to its second.
    pub fn barrels(&self) -> Vec<f64> {
        let v = |t: usize| self.volts[self.network.terminal(t)];
        let through = |b: &crate::network::Barrel| self.network.barrel_conductance(b, self.celsius) * (v(b.terminals[0]) - v(b.terminals[1]));
        self.network.net.barrels.iter().map(|b| Some(through(b)).filter(|i| !i.is_nan()).unwrap_or(0.0)).collect()
    }
}

/// Heat by place: every element, and every hole between two layers with half of its loss on each.
pub(crate) fn heat(f: &Fields) -> Vec<Heat> {
    let mut out: Vec<Heat> = Vec::new();
    for (layer, i, e) in f.elements() {
        let power = f.loss(layer, i);
        if power > 0.0 {
            out.push(Heat { layer, x: e.centre[0], y: e.centre[1], area: e.area, power });
        }
    }
    for (b, i) in f.network.net.barrels.iter().zip(f.barrels()) {
        if i != 0.0 {
            let power = i * i / f.network.barrel_conductance(b, f.celsius) / 2.0;
            let area = std::f64::consts::PI / 4.0 * b.drill * b.drill;
            out.extend(b.layers.map(|layer| Heat { layer, x: b.at[0], y: b.at[1], area, power }));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Tracks and holes

/// A track of the net, by its length.
struct Run<'a> {
    track: &'a Track,
    /// The points its middle goes through.
    pts: Cow<'a, [[f64; 2]]>,
    /// Length up to each of its points.
    far: Vec<f64>,
    bins: usize,
    /// Current per stretch, and whether the track is a conductor of its own there.
    flow: Vec<f64>,
    alone: Vec<bool>,
    power: f64,
    /// Voltage and place of the elements closest to its ends.
    ends: [(f64, f64); 2],
}

/// Length of the stretches of a track in which the current is taken, in millimetres.
const STRETCH: f64 = 1.0;

impl<'a> Run<'a> {
    fn new(track: &'a Track) -> Run<'a> {
        let mut far = vec![0.0];
        let pts = track.points();
        for w in pts.windows(2) {
            far.push(far[far.len() - 1] + ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt());
        }
        let bins = ((far[far.len() - 1] / STRETCH) as usize).clamp(1, 2000);
        Run { track, pts, far, bins, flow: vec![0.0; bins], alone: vec![true; bins], power: 0.0, ends: [(f64::INFINITY, f64::NAN), (f64::NEG_INFINITY, f64::NAN)] }
    }

    fn length(&self) -> f64 {
        self.far[self.far.len() - 1]
    }

    /// Place along the track of a point near segment `around`; its neighbours are looked at too, so
    /// that this does not jump at a corner.
    fn along(&self, p: [f64; 2], around: usize) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        let mut try_segment = |s: usize| {
            let (a, b) = (self.pts[s], self.pts[s + 1]);
            let c = closest_on_segment(p, a, b);
            let d = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
            if d < best.0 {
                best = (d, self.far[s] + ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2)).sqrt());
            }
        };
        let near = |s: usize| s < self.far.len() - 1 && self.far[s] < self.far[around + 1] + 1.0 && self.far[s + 1] > self.far[around] - 1.0;
        try_segment(around);
        (around + 1..self.far.len() - 1).take_while(|&s| near(s)).for_each(&mut try_segment);
        (0..around).rev().take_while(|&s| near(s)).for_each(&mut try_segment);
        best.1
    }

    fn point(&self, s: f64) -> ([f64; 2], [f64; 2]) {
        let i = (1..self.far.len() - 1).find(|&i| self.far[i] > s).unwrap_or(self.far.len() - 1).max(1) - 1;
        let (a, b, l) = (self.pts[i], self.pts[i + 1], self.far[i + 1] - self.far[i]);
        let u = if l > 0.0 { [(b[0] - a[0]) / l, (b[1] - a[1]) / l] } else { [1.0, 0.0] };
        ([a[0] + u[0] * (s - self.far[i]), a[1] + u[1] * (s - self.far[i])], u)
    }
}

/// What every track, via and plated pin carries, and what is lost in the rest of each layer.
pub(crate) fn carriers(f: &Fields, board: &Board, options: &Options) -> (Vec<Carrier>, Vec<LayerLoss>) {
    let net = &f.network.net;
    let bottom = bottom_layer(board);
    let mut out = Vec::new();
    let mut rest = Vec::new();
    for (layer, mesh) in f.network.meshes.iter().enumerate() {
        let name = &options.net;
        let mut runs: Vec<Run> = board.tracks.iter().filter(|t| t.net == *name && t.layer == layer && t.pts.len() > 1).map(Run::new).collect();
        let segments: Vec<(usize, usize)> = runs.iter().enumerate().flat_map(|(r, run)| (0..run.pts.len() - 1).map(move |s| (r, s))).collect();
        let boxes: Vec<[f64; 4]> = segments
            .iter()
            .map(|&(r, s)| electura_core::board::Shape::capsule(runs[r].pts[s], runs[r].pts[s + 1], runs[r].track.width / 2.0).bbox())
            .collect();
        let grid = Grid::new(&boxes, 1e-3);
        // Where the copper goes on beside the track, it is not the track alone that conducts.
        let inside = Inside::new(&net.copper[layer]);
        for run in &mut runs {
            for k in 0..run.bins {
                let (p, u) = run.point(run.length() * (k as f64 + 0.5) / run.bins as f64);
                let beside = run.track.width / 2.0 + 0.03;
                run.alone[k] = ![1.0, -1.0].iter().any(|s| inside.piece_at(to_nm([p[0] - u[1] * beside * s, p[1] + u[0] * beside * s])).is_some());
            }
        }
        let mut other = 0.0;
        let mut hits: Vec<(usize, usize, f64)> = Vec::new();
        for (i, e) in mesh.elements.iter().enumerate() {
            let Some(slope) = f.slope(layer, i) else { continue };
            hits.clear();
            grid.query([e.centre[0], e.centre[1], e.centre[0], e.centre[1]], |k| {
                let (r, s) = segments[k];
                let c = closest_on_segment(e.centre, runs[r].pts[s], runs[r].pts[s + 1]);
                let d = ((e.centre[0] - c[0]).powi(2) + (e.centre[1] - c[1]).powi(2)).sqrt();
                if d <= runs[r].track.width / 2.0 + 1e-3 {
                    hits.push((r, s, d));
                }
            });
            let loss = f.loss(layer, i);
            if hits.is_empty() {
                other += loss;
                continue;
            }
            // Once per track, by the segment it is closest to.
            hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.total_cmp(&b.2)).then(a.1.cmp(&b.1)));
            hits.dedup_by_key(|h| h.0);
            runs[hits[0].0].power += loss;
            let g = gradients(e);
            let sheet = f.network.sheet_at(layer, f.celsius, e.centre) * e.area;
            let volts = f.volts[f.network.corners(layer, i)[0]];
            for &(r, s, _) in &hits {
                let run = &mut runs[r];
                let at = e.at.map(|p| run.along(p, s));
                let centre = run.along(e.centre, s);
                if centre < run.ends[0].0 {
                    run.ends[0] = (centre, volts);
                }
                if centre > run.ends[1].0 {
                    run.ends[1] = (centre, volts);
                }
                // The current across a stretch: with a function that rises from 0 to 1 along it the
                // balance of the equations gives it exactly, however coarse the triangles are.
                let one = run.length() / run.bins as f64;
                let (lo, hi) = (at[0].min(at[1]).min(at[2]), at[0].max(at[1]).max(at[2]));
                let from = (lo / one) as usize;
                let to = ((hi / one) as usize).min(run.bins - 1);
                for (k, flow) in run.flow.iter_mut().enumerate().take(to + 1).skip(from) {
                    let rise = at.map(|s| ((s - k as f64 * one) / one).clamp(0.0, 1.0));
                    let up = [0, 1].map(|d| (0..3).map(|c| rise[c] * g[c][d]).sum::<f64>());
                    *flow -= sheet * (slope[0] * up[0] + slope[1] * up[1]);
                }
            }
        }
        for run in runs {
            let largest = (0..run.bins).filter(|&k| run.alone[k]).max_by(|&a, &b| run.flow[a].abs().total_cmp(&run.flow[b].abs()).then(b.cmp(&a)));
            let (at, _) = run.point(run.length() * (largest.unwrap_or(run.bins / 2) as f64 + 0.5) / run.bins as f64);
            let thickness = board.stackup.copper.get(layer).map_or(35.0, |l| l.thickness_um) * 1e-3;
            let drop = (run.ends[0].1 - run.ends[1].1).abs();
            out.push(Carrier {
                kind: "track",
                item: format!("t:{}", run.track.id),
                layer: Some(layer),
                width: run.track.width,
                current: largest.map(|k| run.flow[k].abs()),
                limit: current_for_rise(run.track.width * thickness, options.rise, layer == 0 || layer == bottom),
                drop: if drop.is_nan() { 0.0 } else { drop },
                power: run.power,
                x: at[0],
                y: at[1],
            });
        }
        rest.push(LayerLoss { layer, power: other });
    }
    // The barrels of one hole lie one after the other.
    let flows = f.barrels();
    let mut last: Option<&Owner> = None;
    for (b, i) in net.barrels.iter().zip(flows) {
        let across = i / f.network.barrel_conductance(b, f.celsius);
        if last == Some(&b.owner) {
            let c = out.last_mut().expect("the barrel before");
            c.current = c.current.map(|c| c.max(i.abs()));
            c.drop += across.abs();
            c.power += (across * i).abs();
            continue;
        }
        last = Some(&b.owner);
        let (kind, item) = match &b.owner {
            Owner::Via { id } => ("via", format!("v:{id}")),
            other => ("pad", format!("c:{}", other.item())),
        };
        out.push(Carrier {
            kind,
            item,
            layer: None,
            width: b.drill,
            current: Some(i.abs()),
            limit: current_for_rise(b.area, options.rise, true),
            drop: across.abs(),
            power: (across * i).abs(),
            x: b.at[0],
            y: b.at[1],
        });
    }
    (out, rest)
}

// ---------------------------------------------------------------------------------------------
// Sentences

/// A number with three digits that count, and a unit with the prefix that suits it.
pub(crate) fn with_unit(value: f64, unit: &str) -> String {
    let size = value.abs();
    let (scale, prefix) = match size {
        s if s >= 0.9995 || s == 0.0 => (1.0, ""),
        s if s >= 0.9995e-3 => (1e3, "m"),
        s if s >= 0.9995e-6 => (1e6, "µ"),
        _ => (1e9, "n"),
    };
    format!("{} {prefix}{unit}", digits(value * scale))
}

/// Three digits that count, without zeros at the end.
pub(crate) fn digits(v: f64) -> String {
    let size = v.abs();
    let places = if size >= 99.95 { 0 } else if size >= 9.995 { 1 } else { 2 };
    let text = format!("{v:.places$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

pub(crate) fn mm(v: f64) -> String {
    format!("{} mm", (v * 100.0).round() / 100.0)
}

fn name(p: &Pin) -> String {
    format!("{} pad {}", p.reference, p.number)
}

pub(crate) struct Facts<'a> {
    pub fields: &'a Fields<'a>,
    pub board: &'a Board,
    pub pads: &'a [PlacedPad],
    pub feeds: &'a Feeds,
    pub options: &'a Options,
    pub carriers: &'a [Carrier],
    pub power: f64,
}

pub(crate) struct Verdict {
    pub sources: Vec<SourceResult>,
    pub loads: Vec<LoadResult>,
    pub drop: Option<Drop>,
    pub findings: Vec<Finding>,
}

/// At most this many findings of one kind are listed.
const MOST: usize = 12;

pub(crate) fn verdict(f: &Facts) -> Verdict {
    let Facts { fields, board, options, .. } = f;
    let network = fields.network;
    let net = &network.net;
    let part = |p: &Pin| network.part[network.terminal(p.terminal)];
    let volts = |p: &Pin| fields.volts[network.terminal(p.terminal)];
    let mut findings: Vec<Finding> = Vec::new();
    let mut add = |severity, code: &str, message: String, at: Option<([f64; 2], Option<usize>)>, items: Vec<String>| {
        findings.push(Finding { severity, code: code.into(), message, x: at.map(|a| a.0[0]), y: at.map(|a| a.0[1]), layer: at.and_then(|a| a.1), items });
    };

    let sources: Vec<(&Pin, f64)> = net.pins.iter().filter(|p| p.kind == Kind::Source).map(|p| (p, network.current_from(p.terminal, fields.volts, fields.celsius))).map(|(p, i)| (p, if i.is_nan() { 0.0 } else { i })).collect();
    // The source that feeds a piece of copper: the one that gives most.
    let feeding = |p: &Pin| {
        let mut best: Option<(&Pin, f64)> = None;
        for &(s, i) in sources.iter().filter(|(s, _)| part(s) == part(p)) {
            if best.is_none_or(|(_, b)| i.abs() > b * 1.0001) {
                best = Some((s, i.abs()));
            }
        }
        best.map(|b| b.0)
    };
    let mut loads = Vec::new();
    let mut worst: Option<(f64, &Pin, &Pin)> = None;
    let mut cut_off: Vec<&Pin> = Vec::new();
    for p in net.pins.iter().filter(|p| p.kind == Kind::Load) {
        let source = feeding(p);
        let drop = source.map(|s| s.value - volts(p));
        if let (Some(d), Some(s)) = (drop, source) {
            if worst.is_none_or(|w| d.abs() > w.0.abs()) {
                worst = Some((d, s, p));
            }
        } else {
            cut_off.push(p);
        }
        loads.push(LoadResult { reference: p.reference.clone(), pin: p.number.clone(), current: p.value, voltage: source.map(|_| volts(p)), drop, x: p.at[0], y: p.at[1] });
    }

    cut_off.sort_by(|a, b| b.value.abs().total_cmp(&a.value.abs()));
    for p in cut_off.iter().take(MOST) {
        add(
            Severity::Error,
            "load-not-connected",
            format!("No copper connects {} to a source on {}: its {} are not in the result. Route the connection, or give this part of the net a source.", name(p), options.net, with_unit(p.value.abs(), "A")),
            Some((p.at, Some(p.layer))),
            vec![format!("c:{}", p.reference)],
        );
    }
    if let Some(more) = cut_off.get(MOST..).filter(|l| !l.is_empty()) {
        let current = with_unit(more.iter().map(|p| p.value.abs()).sum(), "A");
        let mut items: Vec<String> = more.iter().map(|p| format!("c:{}", p.reference)).collect();
        items.sort_unstable();
        items.dedup();
        add(Severity::Error, "load-not-connected", format!("{} more pads with a load, {current} together, are not connected to a source either.", more.len()), None, items);
    }

    // The largest drop, and what makes most of it.
    let drop = worst.map(|(d, s, p)| {
        let percent = (s.value != 0.0).then(|| (d / s.value * 100.0).abs());
        let much = percent.is_some_and(|x| x > options.drop);
        let share = percent.map_or(String::new(), |x| format!(" ({} %)", digits(x)));
        let mut message = if p.value < 0.0 || d < 0.0 {
            format!("{} at {} is {} away from {}: that much is added to the voltage {} works from.", options.net, name(p), with_unit(d.abs(), "V"), name(s), p.reference)
        } else {
            format!("{} loses {}{share} between {} and {}: {} are left there.", options.net, with_unit(d, "V"), name(s), name(p), with_unit(volts(p), "V"))
        };
        let largest = f.carriers.iter().filter(|c| c.kind != "pad").max_by(|a, b| a.power.total_cmp(&b.power));
        if let Some(c) = largest.filter(|c| f.power > 0.0 && c.power > 0.25 * f.power) {
            let part = (c.power / f.power * 100.0).round();
            message += &match c.layer {
                Some(l) => format!(" {part} % of the loss is in the {} wide track on {} at ({:.1}, {:.1}): twice the width halves that.", mm(c.width), layer_name(board, l), c.x, c.y),
                None => format!(" {part} % of the loss is in the via at ({:.1}, {:.1}): a second one beside it halves that.", c.x, c.y),
            };
        }
        let items = [s, p].map(|x| format!("c:{}", x.reference)).into_iter().chain(largest.filter(|c| c.power > 0.25 * f.power).map(|c| c.item.clone())).collect();
        add(if much { Severity::Warning } else { Severity::Info }, "largest-drop", message, Some((p.at, Some(p.layer))), items);
        Drop { volts: d, percent, from: name(s), to: name(p) }
    });

    // What carries too much, the worst first.
    let mut over: Vec<(&Carrier, f64)> = f.carriers.iter().filter(|c| c.kind != "pad").filter_map(|c| Some((c, c.current?))).filter(|(c, i)| *i > c.limit * 1.005).collect();
    over.sort_by(|a, b| (b.1 / b.0.limit).total_cmp(&(a.1 / a.0.limit)).then(a.0.item.cmp(&b.0.item)));
    for (kind, code) in [("track", "track-current"), ("via", "via-current")] {
        let of_kind: Vec<_> = over.iter().filter(|o| o.0.kind == kind).collect();
        for (c, i) in of_kind.iter().take(MOST) {
            let rise = digits(options.rise);
            let message = match c.layer {
                Some(l) => {
                    let outer = l == 0 || l == bottom_layer(board);
                    let thickness = board.stackup.copper.get(l).map_or(35.0, |x| x.thickness_um) * 1e-3;
                    let wide = (area_for_current(*i, options.rise, outer) / thickness * 20.0).ceil() / 20.0;
                    format!("The {} wide track on {} at ({:.1}, {:.1}) carries {}. Above {} it gets more than {rise} K warmer than the air around it; {} wide would do.", mm(c.width), layer_name(board, l), c.x, c.y, with_unit(*i, "A"), with_unit(c.limit, "A"), mm(wide))
                }
                None => {
                    // Vias side by side share the current.
                    let count = (i / c.limit).ceil();
                    format!("The via at ({:.1}, {:.1}) carries {}. Its {} hole has {:.3} mm² of plating, which gets more than {rise} K warmer above {}; {count} of them side by side would do.", c.x, c.y, with_unit(*i, "A"), mm(c.width), barrel_area(c.width, options.plating), with_unit(c.limit, "A"))
                }
            };
            add(Severity::Warning, code, message, Some(([c.x, c.y], c.layer)), vec![c.item.clone()]);
        }
        if of_kind.len() > MOST {
            add(Severity::Warning, code, format!("{} more {kind}s carry more than is sensible.", of_kind.len() - MOST), None, of_kind[MOST..].iter().map(|o| o.0.item.clone()).collect());
        }
    }

    // Sources that work against each other.
    for &(s, i) in &sources {
        let against = net.pins.iter().find(|o| o.kind == Kind::Source && part(o) == part(s) && o.value != s.value);
        if let Some(o) = against.filter(|o| o.value < s.value) {
            add(Severity::Warning, "sources-differ", format!("{} holds {} at {} and {} at {}: what flows between them ({} out of {}) is limited by the copper only.", options.net, with_unit(s.value, "V"), name(s), with_unit(o.value, "V"), name(o), with_unit(i.abs(), "A"), s.reference), Some((s.at, Some(s.layer))), vec![format!("c:{}", s.reference), format!("c:{}", o.reference)]);
        }
    }

    // What was asked for and could not be done.
    for feed in f.feeds.feeds.iter().filter(|x| x.net == options.net) {
        let missing: Vec<&str> = feed.pins.iter().filter(|p| !f.pads.iter().any(|q| q.reference == feed.reference && q.number == **p && q.kind != PadKind::Npth)).map(String::as_str).collect();
        if !missing.is_empty() {
            let what = if feed.kind == Kind::Source { "source" } else { "load" };
            add(Severity::Error, "pin-not-on-board", format!("{} is a {what} on pin {}, which has no pad on the board.", feed.reference, missing.join(", ")), None, vec![format!("c:{}", feed.reference)]);
        }
    }
    for feed in f.feeds.not_fitted.iter().filter(|x| x.net == options.net) {
        add(Severity::Info, "not-fitted", format!("{} is not fitted, so its {} on {} is left out.", feed.reference, if feed.kind == Kind::Source { "supply" } else { "current" }, options.net), None, vec![format!("c:{}", feed.reference)]);
    }
    for p in &f.feeds.problems {
        add(Severity::Warning, "property", p.message.clone(), None, vec![format!("c:{}", p.reference)]);
    }
    findings.sort_by_key(|x| x.severity);

    let sources = sources.into_iter().map(|(p, current)| SourceResult { reference: p.reference.clone(), pin: p.number.clone(), voltage: p.value, current, x: p.at[0], y: p.at[1] }).collect();
    Verdict { sources, loads, drop, findings }
}

pub(crate) fn layer_name(board: &Board, i: usize) -> String {
    board.stackup.copper.get(i).map(|l| l.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("layer {}", i + 1))
}

/// Everything the numbers rest on, to be shown with them.
pub(crate) fn assumptions(board: &Board, options: &Options) -> Vec<String> {
    let layers: Vec<String> = board.stackup.copper.iter().enumerate().map(|(i, l)| format!("{} {} µm", layer_name(board, i), digits(l.thickness_um))).collect();
    let t = digits(options.temperature);
    let mut out = vec![
        format!("Direct current in {} alone. Every load draws the current you gave it, whatever voltage is left. {}", options.net, if is_ground(&options.net) { "Current that parts return to it has a minus sign." } else { "What the way back through ground costs comes on top." }),
        format!("Copper at {t} °C all over, 58 MS/m at 20 °C (100 % IACS) and 0.393 % less per kelvin. Warming by the current itself is not included."),
        format!("Thickness of the copper: {}. Holes are plated with {} µm inside the drilled diameter and not filled; the layers lie at equal distances in {} mm.", layers.join(", "), digits(options.plating), digits(board.stackup.thickness)),
        "The pins of one load share its current equally. A soldered pad has one voltage all over, and so has a pin in a hole on every layer.".to_string(),
        format!("Sensible current: what warms copper up by {} K by the curve fit to IPC-2221, I = k ΔT^0.44 A^0.725 with k = 0.048 outside, 0.024 inside, for vias as outside. Taken from public calculators, not from the standard, and made for up to 35 A, 10 to 100 K and long tracks; the newer IPC-2152 has other numbers.", digits(options.rise)),
        format!("A drop above {} % of the supply counts as a warning: a rule of thumb, not a standard.", digits(options.drop)),
        "The calculation itself is good to about 2 %. A finished board differs more: etching and plating change width and thickness.".to_string(),
    ];
    if options.rise < 10.0 || options.rise > 100.0 {
        out.push("The curves behind the sensible current start at 10 K and end at 100 K; outside that it is a guess.".to_string());
    }
    out
}

