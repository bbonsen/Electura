//! Heat: how warm a board and its parts get.
//!
//! ```text
//! thermal        what gives heat, the equations, and going back and forth between heat and current
//! thermal::grid  the board as columns of small blocks
//! thermal::air   what its surfaces give off
//! thermal::housing  the way through the housing of a flat part
//! thermal::words findings in words, the assumptions
//! ```
//!
//! Heat comes from the parts (their property `power`) and from the current in every net that has a source
//! and a load. It spreads through copper, laminate and plated holes and leaves through both faces of the
//! board. Two things depend on the temperature that is looked for: how much a surface gives off, and the
//! resistance of the copper. So the voltages of all nets and the temperature are solved for in turn,
//! until neither changes any more. The voltage drop that comes with the result is the one of the warm
//! copper.
//!
//! Everything is a rise above the air while it is calculated, and °C in the result.

mod air;
mod grid;
mod housing;
mod words;

use crate::feeds::{parse, set_properties, write};
use crate::linear::{Matrix, Solver};
use crate::network::{union_of, Equations, Network};
use crate::{fans, report, Analyser, Drop, Finding, Heat, Options, Stage as NetStage};
use air::Air;
use electura_core::board::{copper_items, placed_pads, PlacedPad, Shape};
use electura_core::clip::{filled, to_nm, Inside, Piece, Scene};
use electura_core::job::{Budget, Job, Progress};
use electura_core::netlist::{natural_cmp, netlist, Netlist};
use electura_core::pour::pour;
use electura_core::solid::body;
use electura_core::{shape, Board, PadKind, Project};
use grid::{Fine, Grid};
use housing::Housing;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Copper foil, W/(m K). Pure copper has 401, <https://en.wikipedia.org/wiki/List_of_thermal_conductivities>;
/// what is on boards a little less.
pub const COPPER: f64 = 390.0;
/// FR-4 along the glass fibres and through them, W/(m K), <https://en.wikipedia.org/wiki/FR-4>.
pub const LAMINATE_ALONG: f64 = 0.81;
pub const LAMINATE_THROUGH: f64 = 0.29;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Cooling {
    /// Lying in still air, the top side up.
    Flat,
    /// Standing in still air.
    Upright,
    /// Air flows along both sides.
    Flow,
    /// A number the user gives for both sides, radiation included.
    Fixed,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HeatOptions {
    /// Temperature of the air in °C.
    pub air: f64,
    pub cooling: Cooling,
    /// Of the air with [`Cooling::Flow`], in m/s.
    pub speed: f64,
    /// Heat given off with [`Cooling::Fixed`], in W/(m² K).
    pub coefficient: f64,
    /// Heat radiated, as a part of what a black surface does.
    pub emissivity: f64,
    /// Conductivity of the board material along and through it, in W/(m K).
    pub along: f64,
    pub through: f64,
    /// Thickness of the copper in plated holes, in micrometres.
    pub plating: f64,
    /// Warmer than this, in °C, the board is a warning, and the inside of a part.
    pub board_limit: f64,
    pub part_limit: f64,
    /// How fine the blocks are: 2 has them half the size.
    pub fineness: f64,
}

impl Default for HeatOptions {
    fn default() -> HeatOptions {
        HeatOptions {
            air: 25.0,
            cooling: Cooling::Flat,
            speed: 1.0,
            coefficient: 10.0,
            emissivity: 0.9,
            along: LAMINATE_ALONG,
            through: LAMINATE_THROUGH,
            plating: 20.0,
            board_limit: 105.0,
            part_limit: 125.0,
            fineness: 1.0,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Parts that give heat

/// A part with what it dissipates.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeatPart {
    #[serde(rename = "ref")]
    pub reference: String,
    pub value: String,
    /// In watts, all of it.
    pub power: f64,
    /// From the inside to the pads, in K/W.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rth: Option<f64>,
    /// From the inside to the air past the board, through the housing or a heat sink, in K/W.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rair: Option<f64>,
    /// Pins named in the property: those the heat goes through, each entry with its watts.
    pub pins: Vec<(Vec<String>, f64)>,
}

/// All that is said about heat in the parts of a project.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeatParts {
    pub parts: Vec<HeatPart>,
    /// Those that are not fitted: they give no heat.
    pub not_fitted: Vec<HeatPart>,
    pub problems: Vec<crate::Problem>,
}

/// The parts with a property `power` (watts, `1.2`, `800m` or per pins `2,4=1.2`), `rth` or `rair` (K/W).
pub fn heat_parts(netlist: &Netlist) -> HeatParts {
    let mut out = HeatParts::default();
    for c in &netlist.components {
        let text = |key: &str| c.props.get(key).map(|t| t.trim()).filter(|t| !t.is_empty());
        let mut problem = |key: &str, text: &str, why: &str| out.problems.push(crate::Problem { reference: c.reference.clone(), message: format!("The property '{key}' of {} is '{text}', but {why}.", c.reference) });
        let mut resistance = |key: &str| text(key).and_then(|t| match parse(&t.replace("°C", "").replace("K/W", "").replace("/W", ""), 'K').as_deref() {
            Ok([(None, v)]) if *v >= 0.0 => Some(*v),
            _ => {
                problem(key, t, "that is not a thermal resistance in K/W");
                None
            }
        });
        // Nothing passes heat to the air without any resistance: 0 stands for not given.
        let (rth, rair) = (resistance("rth"), resistance("rair").filter(|v| *v > 0.0));
        let Some(given) = text("power") else {
            if rth.is_some() || rair.is_some() {
                let part = HeatPart { reference: c.reference.clone(), value: c.value.clone(), power: 0.0, rth, rair, pins: Vec::new() };
                if c.dnp { out.not_fitted.push(part) } else { out.parts.push(part) }
            }
            continue;
        };
        let entries = match parse(given, 'W') {
            Ok(e) => e,
            Err(why) => {
                problem("power", given, &why);
                continue;
            }
        };
        if entries.iter().any(|e| e.1 < 0.0) {
            problem("power", given, "a part cannot take heat away");
            continue;
        }
        let part = HeatPart {
            reference: c.reference.clone(),
            value: c.value.clone(),
            power: entries.iter().map(|e| e.1).sum(),
            rth,
            rair,
            pins: entries.into_iter().filter_map(|(pins, v)| Some((pins?, v))).collect(),
        };
        if c.dnp { out.not_fitted.push(part) } else { out.parts.push(part) }
    }
    out
}

/// What [`assign_heat`] writes: what is not given stays as it is.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Warmth {
    #[serde(rename = "ref")]
    pub reference: String,
    /// In watts; 0 takes it away.
    #[serde(default)]
    pub power: Option<f64>,
    /// The pins the heat goes through; not given: as [`HeatPart::pins`] was, where that was one entry.
    #[serde(default)]
    pub pins: Option<Vec<String>>,
    /// In K/W; 0 takes it away.
    #[serde(default)]
    pub rth: Option<f64>,
    #[serde(default)]
    pub rair: Option<f64>,
}

/// Write what a part dissipates into its properties. Returns the references of the parts that change with
/// it, as [`crate::assign`] does.
pub fn assign_heat(project: &mut Project, netlist: &Netlist, w: &Warmth) -> Result<Vec<String>, String> {
    let component = netlist.components.iter().find(|c| c.reference == w.reference).ok_or_else(|| format!("There is no part {}.", w.reference))?;
    for (what, v) in [("dissipation", w.power), ("thermal resistance", w.rth), ("thermal resistance to the air", w.rair)] {
        if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
            return Err(format!("The {what} has to be a number that is not below zero."));
        }
    }
    let mut changed: Vec<(&str, String)> = Vec::new();
    let mut set = |key: &'static str, text: String| {
        if component.props.get(key).map_or("", String::as_str) != text {
            changed.push((key, text));
        }
    };
    if let Some(power) = w.power {
        let before = component.props.get("power").and_then(|t| parse(t, 'W').ok()).unwrap_or_default();
        let kept = if let [(Some(pins), _)] = &before[..] { Some(pins.clone()) } else { None };
        let pins = w.pins.clone().or(kept).filter(|p| !p.is_empty());
        if let Some(p) = pins.iter().flatten().find(|p| !netlist.nets.iter().flat_map(|n| &n.nodes).any(|n| n.reference == w.reference && n.pin == **p)) {
            return Err(format!("{} has no pin {p} on a net.", w.reference));
        }
        set("power", if power == 0.0 { String::new() } else { write(&vec![(pins, power)]) });
    }
    for (key, value) in [("rth", w.rth), ("rair", w.rair)] {
        if let Some(v) = value {
            set(key, if v == 0.0 { String::new() } else { v.to_string() });
        }
    }
    Ok(set_properties(project, netlist, component, &changed))
}

// ---------------------------------------------------------------------------------------------
// The result

/// How warm a part gets.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PartResult {
    #[serde(rename = "ref")]
    pub reference: String,
    pub power: f64,
    /// The pads its heat goes through.
    pub pads: Vec<String>,
    /// Mean of these pads, in °C.
    pub board: f64,
    /// Inside, where its thermal resistance is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rth: Option<f64>,
    /// Watts that go to the air past the board, where a way for them is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aside: Option<f64>,
    pub layer: usize,
    pub x: f64,
    pub y: f64,
}

/// What the current in a net gives.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetResult {
    pub net: String,
    /// Loss in its copper in watts.
    pub power: f64,
    /// The largest drop with the copper as warm as it gets, and with all of it as warm as the air.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop: Option<Drop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cold_drop: Option<f64>,
}

/// A track, via or plated pin with current in it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WarmCarrier {
    pub net: String,
    #[serde(flatten)]
    pub carrier: crate::Carrier,
    /// Of its warmest place, in °C; `x` and `y` are there.
    pub temperature: f64,
}

/// A share in the rise of the hottest place.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cause {
    /// A reference or a net.
    pub name: String,
    /// `part` or `net`.
    pub kind: &'static str,
    /// Kelvin of the rise.
    pub rise: f64,
}

/// The hottest place of the board.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hottest {
    pub temperature: f64,
    pub layer: usize,
    pub x: f64,
    pub y: f64,
    /// What makes it warm, the most first. Together they are the rise.
    pub causes: Vec<Cause>,
}

/// Where the heat goes, in watts.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    pub parts: f64,
    pub copper: f64,
    pub top: f64,
    pub bottom: f64,
    /// From the parts to the air, past the board.
    pub aside: f64,
}

/// The temperature of one copper layer, laminate between the copper included.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeatField {
    pub layer: usize,
    /// At each corner of the mesh, in steps of [`HeatAnalysis::step`] above the air.
    pub rises: Vec<i32>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeatAnalysis {
    pub options: HeatOptions,
    pub hottest: Hottest,
    pub parts: Vec<PartResult>,
    pub nets: Vec<NetResult>,
    /// The warmest first.
    pub carriers: Vec<WarmCarrier>,
    pub power: Balance,
    /// Mean of both faces in °C.
    pub mean: f64,
    pub findings: Vec<Finding>,
    pub assumptions: Vec<String>,
    /// Kelvin per step in the fields.
    pub step: f64,
    /// Outline and cut-outs of the board: x, y, x, y, … in micrometres.
    pub outline: Vec<Vec<i32>>,
    /// Corners and triangles, the same for all layers, as in [`crate::LayerField`].
    pub points: Vec<i32>,
    pub fans: Vec<i32>,
    pub fields: Vec<HeatField>,
    /// Squares the board was cut into, seen from above, and the side of the smallest in mm.
    pub columns: usize,
    pub smallest: f64,
    pub rounds: usize,
}

/// Calculate from start to end.
pub fn heat(project: &Project, options: &HeatOptions) -> Result<HeatAnalysis, String> {
    let mut a = HeatAnalyser::new(project, options)?;
    loop {
        if let Some(done) = a.advance()?.1 {
            return Ok(done);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The work

/// Heat that goes into the blocks from one part.
struct Entry {
    part: usize,
    pads: Vec<String>,
    /// Node and share, together 1; empty when no pad is on the board.
    nodes: Vec<(u32, f64)>,
    layer: usize,
    at: [f64; 2],
    way: Option<Way>,
    /// The node of the chip with its housing. All heat then goes in there.
    chip: Option<u32>,
}

/// The second way out of a part: from the chip through housing or heat sink to the air, in K/W, next to
/// the one from the chip to the pads. With `P` watts in the chip and pads `T` above the air, the board gets
/// `(P rair - T) / (rth + rair)`: a source, and a conductance from the pads to the air. Each pad has its
/// share of both, so their sum is exact, and the equations stay symmetric.
#[derive(Clone, Copy)]
struct Way {
    rth: f64,
    rair: f64,
}

impl Way {
    /// From the pads to the air, in W/K.
    fn conductance(self) -> f64 {
        1.0 / (self.rth + self.rair)
    }

    /// The part of the dissipation that goes into pads as warm as the air.
    fn share(self) -> f64 {
        self.rair / (self.rth + self.rair)
    }
}

/// A net with current in it.
struct Loaded {
    name: String,
    options: Options,
    analyser: Analyser,
    network: Option<Network>,
    volts: Vec<f64>,
    /// Heat by node, from the last time.
    heat: Vec<(u32, f64)>,
    power: f64,
    /// Copper off the board, whose heat has nowhere to go.
    lost: f64,
    cold: Option<f64>,
}

/// The blocks and what passes between them.
struct Blocks {
    grid: Grid,
    /// Nodes of a column: height of each in mm below the top, and the copper layer it is on.
    levels: Vec<(f64, Option<usize>)>,
    /// Level of each copper layer.
    level_of: Vec<usize>,
    links: Vec<(u32, u32, f64)>,
    /// From nodes through parts to the air, in W/K.
    aside: Vec<(u32, f64)>,
    /// Board in every column that gives heat to the air, in mm²: on the top, on the bottom.
    open: Vec<[f64; 2]>,
    /// Housings that are warm: surface in mm², and whether on the top side. Their nodes come after all others.
    housings: Vec<(f64, bool)>,
    /// All conductors, layer by layer.
    copper: Vec<Vec<Piece>>,
}

impl Blocks {
    fn node(&self, column: usize, level: usize) -> usize {
        column * self.levels.len() + level
    }

    /// Nodes of the board.
    fn cells(&self) -> usize {
        self.grid.columns.len() * self.levels.len()
    }

    fn count(&self) -> usize {
        self.cells() + self.housings.len()
    }

    fn node_at(&self, layer: usize, at: [f64; 2]) -> Option<usize> {
        Some(self.node(self.grid.column_at(at)?, *self.level_of.get(layer)?))
    }

    /// All that gives heat to the air: its node, whether it is on the top side, and its area in m². First
    /// both faces of every column, then the housings.
    fn surfaces(&self) -> impl Iterator<Item = (usize, bool, f64)> + '_ {
        let last = self.levels.len() - 1;
        let faces = self.open.iter().enumerate().flat_map(move |(c, open)| [(true, 0, open[0]), (false, last, open[1])].map(|(up, level, area)| (self.node(c, level), up, area * 1e-6)));
        faces.chain(self.housings.iter().enumerate().map(|(i, &(area, up))| (self.cells() + i, up, area * 1e-6)))
    }

    /// What each of them gives off in watts, and the watts per kelvin more.
    fn faces<'a>(&'a self, air: &'a Air, rise: &'a [f64]) -> impl Iterator<Item = (usize, bool, f64, f64)> + 'a {
        self.surfaces().map(move |(node, up, area)| {
            let (q, slope) = air.flux(up, rise[node]);
            (node, up, q * area, slope * area)
        })
    }

    /// The equations for how much the temperature still has to change.
    fn correction(&self, air: &Air, rise: &[f64], heat: &[f64]) -> Solver {
        let mut left = heat.to_vec();
        for &(a, b, g) in &self.links {
            let flow = g * (rise[a as usize] - rise[b as usize]);
            left[a as usize] -= flow;
            left[b as usize] += flow;
        }
        let mut ground = vec![0.0; self.count()];
        for &(node, g) in &self.aside {
            left[node as usize] -= g * rise[node as usize];
            ground[node as usize] += g;
        }
        for (node, _, q, slope) in self.faces(air, rise) {
            left[node] -= q;
            ground[node] += slope;
        }
        // What it is off by, the next correction finds.
        self.solver(ground, left, 3e-3)
    }

    fn solver(&self, ground: Vec<f64>, right: Vec<f64>, enough: f64) -> Solver {
        let mut s = Solver::new(Matrix::new(self.count(), &self.links, ground), right);
        s.enough = enough;
        s
    }
}

enum Stage {
    /// Cut the copper of the nets with current into triangles.
    Nets(usize),
    /// The copper of the board, layer by layer.
    Copper(Vec<Vec<Piece>>),
    Cut(Vec<Vec<Piece>>),
    /// The voltage of a net at the temperatures there are.
    Volts(Box<Blocks>, usize, Option<Box<Equations>>),
    Warm(Box<Blocks>, Box<Solver>, Vec<f64>),
    /// What the hottest place is warm from.
    Causes(Box<Blocks>, Box<Solver>, usize),
    /// The same board in moving air.
    Fan(Box<Blocks>, Box<Solver>, Box<Wind>),
    Done,
}

/// The comparison with moving air, and what it needs to be put into the result.
struct Wind {
    causes: Vec<Cause>,
    hot: usize,
    air: Air,
    rise: Vec<f64>,
    round: usize,
}

/// Moving air for comparison, in m/s: what a small fan does.
const BREEZE: f64 = 1.0;
/// Temperatures that change less than this, in kelvin, count as settled.
const SETTLED: f64 = 0.02;
const MOST_ROUNDS: usize = 40;
/// From a chip to its pads in K/W where nothing is given: that of a chip on a slab of copper.
const USUAL_RTH: f64 = 1.0;
/// A chip with a housing is no closer to its pads than this, so that the equations can be solved.
const LEAST_RTH: f64 = 0.02;
/// Copper is not taken to be warmer than this, in °C: long before, the board is gone.
const MOST_CELSIUS: f64 = 400.0;

/// The work on one board, in steps.
pub struct HeatAnalyser {
    project: Project,
    netlist: Netlist,
    pads: Vec<PlacedPad>,
    given: HeatParts,
    options: HeatOptions,
    air: Air,
    outline: Vec<Piece>,
    nets: Vec<Loaded>,
    entries: Vec<Entry>,
    /// Rise of every node, from the last round.
    rise: Vec<f64>,
    rounds: usize,
    settled: bool,
    /// The nets have been solved for nearly these temperatures.
    solved_for: Vec<f64>,
    stage: Stage,
}

/// How well a pixel conducts that is covered with foil in part: between foil and laminate side by side and
/// one behind the other, as it is not known which way the edge runs.
fn pixel(slab: f64, covered: f64, foil: f64) -> f64 {
    if slab <= 0.0 || covered <= 0.0 {
        return slab;
    }
    ((slab + covered * foil) / (covered / (slab + foil) + (1.0 - covered) / slab)).sqrt()
}

/// The pads the heat of a part goes through: the ones it names; else, where one pad is much larger than
/// those on other nets, that one with what else is on its net, because the chip sits on it; else all.
fn ways<'a>(pads: &[&'a PlacedPad], pins: &[String]) -> Vec<&'a PlacedPad> {
    let real: Vec<&PlacedPad> = pads.iter().copied().filter(|p| p.kind != PadKind::Npth).collect();
    if !pins.is_empty() {
        return real.into_iter().filter(|p| pins.contains(&p.number)).collect();
    }
    let area = |p: &PlacedPad| p.w * p.h;
    let Some(largest) = real.iter().copied().reduce(|a, b| if area(b) > area(a) { b } else { a }) else { return real };
    let with = |p: &PlacedPad| p.number == largest.number || (!p.net.is_empty() && p.net == largest.net);
    let next = real.iter().filter(|p| !with(p)).map(|p| area(p)).fold(0.0, f64::max);
    if next > 0.0 && area(largest) >= 2.0 * next && largest.kind == PadKind::Smd {
        return real.into_iter().filter(|p| with(p)).collect();
    }
    real
}

impl HeatAnalyser {
    /// Check what is asked for. Says in words what is missing.
    pub fn new(project: &Project, options: &HeatOptions) -> Result<HeatAnalyser, String> {
        let board = project.board.as_ref().ok_or("There is no board yet.")?;
        if board.outline.len() < 3 {
            return Err("The board has no outline yet: draw it first, heat leaves through the area of the board.".into());
        }
        let ranges = [
            ("temperature of the air", options.air, -60.0, 150.0),
            ("speed of the air", options.speed, 0.1, 20.0),
            ("cooling", options.coefficient, 0.5, 5000.0),
            ("emissivity", options.emissivity, 0.0, 1.0),
            ("conductivity along the board", options.along, 0.05, 500.0),
            ("conductivity through the board", options.through, 0.05, 500.0),
            ("plating", options.plating, 1.0, 200.0),
            ("limit for the board", options.board_limit, 0.0, 400.0),
            ("limit for parts", options.part_limit, 0.0, 400.0),
            ("fineness", options.fineness, 0.25, 4.0),
        ];
        for (what, value, least, most) in ranges {
            if !(least..=most).contains(&value) {
                return Err(format!("The {what} has to be from {least} to {most}."));
            }
        }
        let names = netlist(project);
        let given = heat_parts(&names);
        let pads = placed_pads(project, &names);
        let mut nets = Vec::new();
        for net in &names.nets {
            let net_options = Options { net: net.name.clone(), temperature: options.air, plating: options.plating, fineness: options.fineness.min(1.0), ..Default::default() };
            // Without a source or a load no current is known, which is nothing to complain about here.
            if let Ok(analyser) = Analyser::new(project, &net_options) {
                nets.push(Loaded { name: net.name.clone(), options: net_options, analyser, network: None, volts: Vec::new(), heat: Vec::new(), power: 0.0, lost: 0.0, cold: None });
            }
        }
        nets.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        if nets.is_empty() && !given.parts.iter().any(|p| p.power > 0.0) {
            return Err("Nothing on this board gives heat yet: say what a part dissipates, or give a net a source and a load under Voltage drop.".into());
        }
        let mut scene = Scene::default();
        filled(&shape::outline(board)).iter().for_each(|p| scene.add_piece(0, p));
        shape::cutouts(board).iter().flat_map(|c| filled(c)).for_each(|p| scene.add_piece(1, &p));
        let outline = scene.combine(|w| w[0] > 0 && w[1] <= 0);
        let area = outline.iter().map(Piece::area2).sum::<i128>() as f64 / 2e12;
        let b = shape::bounds(board);
        if area < 1.0 {
            return Err("The outline of the board encloses nothing.".into());
        }
        let air = Air::new(options, area, b[2] - b[0], b[3] - b[1]);
        Ok(HeatAnalyser {
            project: project.clone(),
            netlist: names,
            pads,
            given,
            options: options.clone(),
            air,
            outline,
            nets,
            entries: Vec::new(),
            rise: Vec::new(),
            rounds: 0,
            settled: false,
            solved_for: Vec::new(),
            stage: Stage::Nets(0),
        })
    }

    fn board(&self) -> &Board {
        self.project.board.as_ref().expect("checked when it was made")
    }

    /// What has to be looked at closely: tracks with current, and pads that heat goes through.
    fn fine(&self) -> Vec<Fine> {
        let k = self.options.fineness;
        let mut out = Vec::new();
        for t in self.board().tracks.iter().filter(|t| self.nets.iter().any(|n| n.name == t.net)) {
            let size = (t.width / 4.0).clamp(0.05, 0.5) / k;
            out.extend(t.points().windows(2).map(|w| Fine { shape: Shape::capsule(w[0], w[1], t.width / 2.0), size }));
        }
        for part in self.given.parts.iter().filter(|p| p.power > 0.0) {
            let pads: Vec<&PlacedPad> = self.pads.iter().filter(|p| p.reference == part.reference).collect();
            let pins: Vec<String> = part.pins.iter().flat_map(|p| p.0.clone()).collect();
            for pad in ways(&pads, &pins) {
                let size = (pad.w.min(pad.h) / 8.0).clamp(0.05, 0.5) / k;
                out.extend(pad.outlines().into_iter().map(|shape| Fine { shape, size }));
            }
        }
        for h in self.given.parts.iter().filter_map(|p| self.housing(p)) {
            out.push(Fine { shape: h.shape, size: 0.5 / k });
        }
        for v in self.board().vias.iter() {
            out.push(Fine { shape: Shape::circle(v.x, v.y, v.diameter / 2.0), size: 0.5 / k });
        }
        out
    }

    /// Cut the board into blocks and work out what passes between them.
    fn blocks(&self, copper: Vec<Vec<Piece>>) -> Blocks {
        let board = self.board();
        let o = &self.options;
        let bounds = shape::bounds(board);
        let fine = self.fine();

        // A node at every copper layer. In the laminate between, the first is as far from the copper as the
        // smallest squares are wide, and the steps grow from there: that is how heat spreads from a narrow track.
        let count = board.stackup.copper.len().max(1);
        let thickness = board.stackup.thickness.max(0.05);
        let gap = thickness / (count.max(2) - 1) as f64;
        let first = fine.iter().map(|f| f.size).fold(0.5, f64::min).max(gap / 40.0);
        let mut near = Vec::new();
        let (mut at, mut step) = (first, first);
        while at + step / 2.0 < gap / 2.0 {
            near.push(at);
            step *= 1.6;
            at += step;
        }
        let mut between: Vec<f64> = near.clone();
        between.push(gap / 2.0);
        between.extend(near.iter().rev().map(|v| gap - v));
        let mut levels = vec![(0.0, Some(0))];
        for l in 1..count.max(2) {
            levels.extend(between.iter().map(|z| ((l - 1) as f64 * gap + z, None)));
            levels.push((l as f64 * gap, (l < count).then_some(l)));
        }
        let most = (330_000.0 / levels.len() as f64 * o.fineness * o.fineness) as usize;
        let grid = Grid::new(bounds, &self.outline, &fine, 2.0 / o.fineness, most);
        let level_of: Vec<usize> = (0..count).map(|l| levels.iter().position(|v| v.1 == Some(l)).expect("every layer has its level")).collect();
        let n = levels.len();
        let mut b = Blocks { grid, levels, level_of, links: Vec::new(), aside: Vec::new(), open: Vec::new(), housings: Vec::new(), copper };
        b.open = b.grid.columns.iter().map(|c| [c.area; 2]).collect();
        let covered: Vec<Vec<f32>> = b.copper.iter().map(|pieces| b.grid.raster.of_pieces(pieces)).collect();
        let foil: Vec<f64> = board.stackup.copper.iter().map(|l| COPPER * l.thickness_um.max(0.0) * 1e-6).collect();
        let half = |i: usize| -> f64 {
            let above = if i > 0 { b.levels[i].0 - b.levels[i - 1].0 } else { 0.0 };
            let below = if i + 1 < n { b.levels[i + 1].0 - b.levels[i].0 } else { 0.0 };
            (above + below) / 2.0 * 1e-3
        };
        let slab: Vec<f64> = (0..n).map(|i| o.along * half(i)).collect();
        let mut links: Vec<(u32, u32, f64)> = Vec::new();
        b.grid.neighbours(|i, j, down, strip| {
            let plain = b.grid.between(&|p| b.grid.board[p] as f64, i, j, down, strip);
            for (level, &(_, layer)) in b.levels.iter().enumerate() {
                let g = match layer {
                    Some(l) if foil.get(l).is_some_and(|&f| f > 0.0) => {
                        let (cover, foil) = (&covered[l], foil[l]);
                        b.grid.between(&|p| pixel(b.grid.board[p] as f64 * slab[level], cover[p] as f64, foil), i, j, down, strip)
                    }
                    _ => plain * slab[level],
                };
                if g > 0.0 {
                    links.push((b.node(i, level) as u32, b.node(j, level) as u32, g));
                }
            }
        });
        for (c, column) in b.grid.columns.iter().enumerate() {
            for i in 1..n {
                let far = (b.levels[i].0 - b.levels[i - 1].0) * 1e-3;
                links.push((b.node(c, i - 1) as u32, b.node(c, i) as u32, o.through * column.area * 1e-6 / far));
            }
        }
        // Plated holes carry heat from layer to layer, past the laminate.
        let mut hole = |shape: &Shape, from: usize, to: usize| {
            let straight = if let [p, q] = shape.pts[..] { (q[0] - p[0]).hypot(q[1] - p[1]) } else { 0.0 };
            let wall = o.plating * 1e-3;
            let area = crate::barrel_area(2.0 * shape.r, o.plating) + 2.0 * straight * wall.min(shape.r);
            let x = shape.bbox();
            let Some(c) = b.grid.column_at([(x[0] + x[2]) / 2.0, (x[1] + x[3]) / 2.0]) else { return };
            let (Some(&from), Some(&to)) = (b.level_of.get(from), b.level_of.get(to.min(count - 1))) else { return };
            for i in from + 1..=to {
                let far = (b.levels[i].0 - b.levels[i - 1].0) * 1e-3;
                links.push((b.node(c, i - 1) as u32, b.node(c, i) as u32, COPPER * area * 1e-6 / far));
            }
        };
        for v in board.vias.iter().filter(|v| v.drill > 0.0) {
            hole(&Shape::circle(v.x, v.y, v.drill / 2.0), v.from.min(v.to), v.from.max(v.to));
        }
        for p in self.pads.iter().filter(|p| p.kind == PadKind::Through) {
            if let Some(h) = p.hole() {
                hole(&h, p.first_layer, p.last_layer);
            }
        }
        b.links = links;
        b
    }

    /// The housing of a part that gives heat, where it is a way for the heat. What goes through which pin is
    /// taken as it is given.
    fn housing(&self, given: &HeatPart) -> Option<Housing> {
        if given.power <= 0.0 || given.pins.len() > 1 {
            return None;
        }
        let comp = self.board().components.iter().find(|c| c.reference == given.reference)?;
        let props = self.netlist.components.iter().find(|c| c.reference == given.reference).map(|c| &c.props);
        let height = props.and_then(|p| p.get(body::HEIGHT)).and_then(|t| body::read_height(t));
        Housing::of(comp, self.project.footprints.get(&comp.footprint)?, height)
    }

    /// Put the housing of a part between its heat and the board: a node of its own, as warm as the chip.
    fn house(&self, b: &mut Blocks, e: &mut Entry) {
        let given = &self.given.parts[e.part];
        let Some(h) = self.housing(given).filter(|_| !e.nodes.is_empty()) else { return };
        let chip = b.count() as u32;
        let raster = b.grid.raster;
        // A heat sink or housing that was entered counts instead of the surface.
        b.housings.push((if given.rair.is_some() { 0.0 } else { h.surface }, h.up));
        e.chip = Some(chip);
        let rth = given.rth.unwrap_or(USUAL_RTH).max(LEAST_RTH);
        b.links.extend(e.nodes.iter().map(|&(n, share)| (n, chip, share / rth)));
        let (face, level) = if h.up { (0, 0) } else { (1, b.levels.len() - 1) };
        // Under the pads is solder and no gap.
        let mut soldered: HashMap<usize, f64> = HashMap::new();
        for p in self.pads.iter().filter(|p| p.reference == given.reference) {
            let on: Vec<(usize, f64)> = p.outlines().iter().flat_map(|s| raster.of_shape(s)).filter(|&(pixel, _)| b.grid.of[pixel] != grid::NONE).collect();
            let all: f64 = on.iter().map(|o| o.1).sum();
            for (pixel, share) in on {
                *soldered.entry(pixel).or_default() += share;
                if !e.pads.contains(&p.number) {
                    let node = b.node(b.grid.of[pixel] as usize, b.level_of[p.first_layer]) as u32;
                    b.links.push((node, chip, Housing::lead(p) * share / all));
                }
            }
        }
        for (pixel, share) in raster.of_shape(&h.shape) {
            let c = b.grid.of[pixel];
            if c == grid::NONE {
                continue;
            }
            let area = share * b.grid.board[pixel] as f64 * raster.pixel * raster.pixel;
            let open = &mut b.open[c as usize][face];
            *open = (*open - area).max(0.0);
            let bare = (1.0 - soldered.get(&pixel).copied().unwrap_or(0.0)).max(0.0);
            if bare > 0.0 {
                b.links.push((b.node(c as usize, level) as u32, chip, h.under * area * bare * 1e-6));
            }
        }
    }

    /// Where the heat of each part goes into the board.
    fn enter(&self, b: &Blocks) -> Vec<Entry> {
        let mut out = Vec::new();
        for (part, given) in self.given.parts.iter().enumerate() {
            let pads: Vec<&PlacedPad> = self.pads.iter().filter(|p| p.reference == given.reference).collect();
            let groups = if given.pins.is_empty() { vec![(Vec::new(), 1.0)] } else { given.pins.clone() };
            let all: f64 = groups.iter().map(|g| g.1).sum::<f64>();
            let mut entry = Entry { part, pads: Vec::new(), nodes: Vec::new(), layer: 0, at: [0.0; 2], way: given.rair.map(|rair| Way { rth: given.rth.unwrap_or(0.0), rair }), chip: None };
            let mut nodes: Vec<(u32, f64)> = Vec::new();
            let mut largest = -1.0;
            for (pins, watts) in &groups {
                let mut here: Vec<(u32, f64)> = Vec::new();
                for pad in ways(&pads, pins) {
                    let mut size = 0.0;
                    for layer in pad.first_layer..=pad.last_layer.min(b.level_of.len() - 1) {
                        for (pixel, share) in pad.outlines().iter().flat_map(|s| b.grid.raster.of_shape(s)) {
                            let c = b.grid.of[pixel];
                            if c != grid::NONE {
                                here.push((b.node(c as usize, b.level_of[layer]) as u32, share));
                                size += share;
                            }
                        }
                    }
                    if size > 0.0 && !entry.pads.contains(&pad.number) {
                        entry.pads.push(pad.number.clone());
                    }
                    if size > largest && size > 0.0 {
                        (largest, entry.at, entry.layer) = (size, [pad.x, pad.y], pad.first_layer);
                    }
                }
                let sum: f64 = here.iter().map(|h| h.1).sum();
                let share = if all > 0.0 { watts / all } else { 1.0 / groups.len() as f64 };
                nodes.extend(here.iter().map(|h| (h.0, h.1 / sum * share)));
            }
            nodes.sort_by_key(|n| n.0);
            for (node, share) in nodes {
                match entry.nodes.last_mut() {
                    Some(l) if l.0 == node => l.1 += share,
                    _ => entry.nodes.push((node, share)),
                }
            }
            out.push(entry);
        }
        out
    }

    /// Put the loss of a net into the blocks. A piece of copper larger than a column is spread over the
    /// square it takes up.
    fn deposit(b: &Blocks, heat: &[Heat], into: &mut Loaded) {
        let mut sums: HashMap<u32, f64> = HashMap::new();
        into.lost = 0.0;
        into.power = 0.0;
        for h in heat {
            into.power += h.power;
            let size = b.grid.column_at([h.x, h.y]).map_or(f64::INFINITY, |c| b.grid.columns[c].size as f64 * b.grid.raster.pixel);
            let side = h.area.sqrt();
            let n = ((side / size).ceil() as usize).clamp(1, 16);
            let places = (0..n * n).map(|i| [0, 1].map(|k| ([i % n, i / n][k] as f64 + 0.5) / n as f64 - 0.5)).map(|p| [h.x + p[0] * side, h.y + p[1] * side]);
            let found: Vec<usize> = places.filter_map(|p| b.node_at(h.layer, p)).collect();
            for node in &found {
                *sums.entry(*node as u32).or_default() += h.power / found.len() as f64;
            }
            if found.is_empty() {
                into.lost += h.power;
            }
        }
        into.heat = sums.into_iter().collect();
        into.heat.sort_by_key(|h| h.0);
    }

    /// What a part gives into pads as warm as the air, in watts.
    fn for_pads(&self, e: &Entry) -> f64 {
        self.given.parts[e.part].power * e.way.map_or(1.0, Way::share)
    }

    /// The nodes the heat of a part goes into, with the watts.
    fn into<'b>(&'b self, e: &'b Entry) -> impl Iterator<Item = (u32, f64)> + 'b {
        let pads = e.nodes.iter().filter(|_| e.chip.is_none()).map(|&(n, share)| (n, share * self.for_pads(e)));
        pads.chain(e.chip.map(|n| (n, self.given.parts[e.part].power)))
    }

    /// Heat into every node.
    fn sources(&self, b: &Blocks) -> Vec<f64> {
        let mut q = vec![0.0; b.count()];
        for e in &self.entries {
            self.into(e).for_each(|(n, watts)| q[n as usize] += watts);
        }
        for (n, p) in self.nets.iter().flat_map(|n| &n.heat) {
            q[*n as usize] += p;
        }
        q
    }

    fn celsius(&self, b: &Blocks, layer: usize, at: [f64; 2]) -> f64 {
        (self.air.celsius + b.node_at(layer, at).map_or(0.0, |n| self.rise[n])).min(MOST_CELSIUS)
    }

    /// One piece of work. Returns how far it is with what it is doing, and in the end the result.
    fn advance(&mut self) -> Result<((f64, String), Option<HeatAnalysis>), String> {
        let says = |at: f64, what: String| Ok(((at, what), None));
        match std::mem::replace(&mut self.stage, Stage::Done) {
            Stage::Nets(i) => {
                if i == self.nets.len() {
                    self.stage = Stage::Copper(Vec::new());
                    return says(0.3, "Taking the copper from the board".into());
                }
                let count = self.nets.len() as f64;
                let net = &mut self.nets[i];
                let ((at, _), _) = net.analyser.advance()?;
                let what = format!("Taking the copper of {} from the board", net.name);
                if matches!(net.analyser.stage, NetStage::Equations(_)) {
                    if let NetStage::Equations(network) = std::mem::replace(&mut net.analyser.stage, NetStage::Done) {
                        net.network = Some(*network);
                    }
                    self.stage = Stage::Nets(i + 1);
                    return says(0.3 * (i + 1) as f64 / count, what);
                }
                self.stage = Stage::Nets(i);
                // A net counts from 0 to 0.4 until its equations are set up.
                says(0.3 * (i as f64 + (at / 0.4).min(1.0)) / count, what)
            }
            Stage::Copper(mut copper) => {
                let layers = self.board().stackup.copper.len().max(1);
                let (items, zones) = (copper_items(&self.project, &self.netlist), pour(&self.project));
                copper.push(union_of(copper.len(), &items.iter().collect::<Vec<_>>(), &zones.iter().collect::<Vec<_>>()));
                let at = 0.3 + 0.05 * copper.len() as f64 / layers as f64;
                self.stage = if copper.len() < layers { Stage::Copper(copper) } else { Stage::Cut(copper) };
                says(at, "Taking the copper from the board".into())
            }
            Stage::Cut(copper) => {
                let mut b = self.blocks(copper);
                let mut entries = self.enter(&b);
                entries.iter_mut().for_each(|e| self.house(&mut b, e));
                for (e, way) in entries.iter().filter_map(|e| Some((e, e.way?))) {
                    match e.chip {
                        Some(chip) => b.aside.push((chip, 1.0 / way.rair)),
                        None => b.aside.extend(e.nodes.iter().map(|&(n, share)| (n, share * way.conductance()))),
                    }
                }
                self.entries = entries;
                self.rise = vec![0.0; b.count()];
                self.stage = Stage::Volts(Box::new(b), 0, None);
                says(0.4, "Dividing the board".into())
            }
            Stage::Volts(b, i, None) => {
                let nearly = self.solved_for.len() == self.rise.len() && self.solved_for.iter().zip(&self.rise).all(|(a, b)| (a - b).abs() < SETTLED);
                if i == self.nets.len() || nearly {
                    if !nearly {
                        self.solved_for = self.rise.clone();
                    }
                    let heat = self.sources(&b);
                    let solver = b.correction(&self.air, &self.rise, &heat);
                    self.stage = Stage::Warm(b, Box::new(solver), heat);
                    return says(self.far(0.5), "Solving for the temperature".into());
                }
                let network = self.nets[i].network.as_ref().expect("made in the first stage");
                let equations = network.equations(&|layer, at| self.celsius(&b, layer, at));
                self.stage = Stage::Volts(b, i, Some(Box::new(equations)));
                says(self.far(0.0), format!("Solving for the voltage on {}", self.nets[i].name))
            }
            Stage::Volts(b, i, Some(mut equations)) => {
                let what = format!("Solving for the voltage on {}", self.nets[i].name);
                if equations.solver.round() < 1.0 {
                    self.stage = Stage::Volts(b, i, Some(equations));
                    return says(self.far(0.5 * i as f64 / self.nets.len() as f64), what);
                }
                if !equations.solver.settled() {
                    return Err(format!("The equations of {} did not settle. Please report this board as an error in Electura.", self.nets[i].name));
                }
                let volts = equations.volts();
                let celsius = |layer: usize, at: [f64; 2]| self.celsius(&b, layer, at);
                let fields = report::Fields { network: self.nets[i].network.as_ref().expect("made in the first stage"), volts: &volts, celsius: &celsius };
                let heat = report::heat(&fields);
                if self.rounds == 0 {
                    self.nets[i].cold = self.drop_of(&self.nets[i], &fields).0.map(|d| d.volts);
                }
                self.nets[i].volts = volts;
                Self::deposit(&b, &heat, &mut self.nets[i]);
                self.stage = Stage::Volts(b, i + 1, None);
                says(self.far(0.5 * (i + 1) as f64 / self.nets.len() as f64), what)
            }
            Stage::Warm(b, mut solver, heat) => {
                let part = solver.round();
                if part < 1.0 {
                    self.stage = Stage::Warm(b, solver, heat);
                    return says(self.far(0.5 + 0.5 * part), "Solving for the temperature".into());
                }
                let most = self.take(&solver);
                self.rounds += 1;
                self.settled = most < SETTLED;
                if !self.settled && self.rounds < MOST_ROUNDS {
                    self.stage = Stage::Volts(b, 0, None);
                    return says(self.far(0.0), "Solving for the temperature".into());
                }
                // Heat goes both ways alike: what one watt at the hottest place would do to each other place
                // is what one watt there does to this one.
                let hot = (0..b.cells()).filter(|n| b.levels[n % b.levels.len()].1.is_some()).max_by(|&x, &y| self.rise[x].total_cmp(&self.rise[y]).then(y.cmp(&x))).expect("a board has copper layers");
                let mut ground = vec![0.0; b.count()];
                b.aside.iter().for_each(|&(n, g)| ground[n as usize] += g);
                b.surfaces().for_each(|(n, up, area)| ground[n] += self.air.coefficient(up, self.rise[n]) * area);
                let mut one = vec![0.0; b.count()];
                one[hot] = 1.0;
                let solver = b.solver(ground, one, 1e-5);
                self.stage = Stage::Causes(b, Box::new(solver), hot);
                says(0.9, "Looking for the causes".into())
            }
            Stage::Causes(b, mut solver, hot) => {
                let part = solver.round();
                if part < 1.0 {
                    self.stage = Stage::Causes(b, solver, hot);
                    return says(0.9 + 0.04 * part, "Looking for the causes".into());
                }
                let causes = self.causes(&solver.x);
                if matches!(self.options.cooling, Cooling::Flat | Cooling::Upright) {
                    let wind = Wind { causes, hot, air: self.air.moving(BREEZE), rise: self.rise.clone(), round: 0 };
                    let solver = b.correction(&wind.air, &wind.rise, &self.sources(&b));
                    self.stage = Stage::Fan(b, Box::new(solver), Box::new(wind));
                    return says(0.94, "Comparing with moving air".into());
                }
                Ok(((1.0, "Done".into()), Some(self.result(&b, hot, causes, None))))
            }
            Stage::Fan(b, mut solver, mut wind) => {
                let part = solver.round();
                if part < 1.0 {
                    self.stage = Stage::Fan(b, solver, wind);
                    return says(0.95 + 0.04 * part, "Comparing with moving air".into());
                }
                wind.rise.iter_mut().zip(&solver.x).for_each(|(r, d)| *r = (*r + d).max(0.0));
                wind.round += 1;
                // A first look: two rounds are good to a part in a hundred.
                if wind.round < 2 {
                    let solver = b.correction(&wind.air, &wind.rise, &self.sources(&b));
                    self.stage = Stage::Fan(b, Box::new(solver), wind);
                    return says(0.99, "Comparing with moving air".into());
                }
                let best = wind.rise.iter().fold(0.0f64, |m, v| m.max(*v));
                Ok(((1.0, "Done".into()), Some(self.result(&b, wind.hot, wind.causes, Some(best)))))
            }
            Stage::Done => Err("This analysis is over.".into()),
        }
    }

    /// Progress within the rounds; how many there will be is not known, four to six as a rule.
    fn far(&self, part: f64) -> f64 {
        let r = self.rounds as f64 + part;
        0.4 + 0.5 * r / (r + 2.0)
    }

    /// Take over a correction; returns the largest change.
    fn take(&mut self, solver: &Solver) -> f64 {
        let mut most = 0.0f64;
        for (r, d) in self.rise.iter_mut().zip(&solver.x) {
            let next = (*r + d).max(0.0);
            most = most.max((next - *r).abs());
            *r = next;
        }
        most
    }

    /// What everything adds to the hottest place, given what one watt anywhere does to it.
    fn causes(&self, response: &[f64]) -> Vec<Cause> {
        let of = |nodes: &mut dyn Iterator<Item = (u32, f64)>| nodes.map(|(n, w)| response[n as usize] * w).sum::<f64>();
        let mut out: Vec<Cause> = self.entries.iter().map(|e| Cause { name: self.given.parts[e.part].reference.clone(), kind: "part", rise: of(&mut self.into(e)) }).collect();
        out.extend(self.nets.iter().map(|n| Cause { name: n.name.clone(), kind: "net", rise: of(&mut n.heat.iter().copied()) }));
        out.retain(|c| c.rise > 0.0);
        out.sort_by(|a, b| b.rise.total_cmp(&a.rise).then_with(|| natural_cmp(&a.name, &b.name)));
        out
    }

    /// The largest drop on a net and its tracks and vias, at the temperatures of these fields.
    fn drop_of(&self, net: &Loaded, fields: &report::Fields) -> (Option<Drop>, Vec<crate::Carrier>) {
        let a = &net.analyser;
        let (carriers, _) = report::carriers(fields, self.board(), &net.options);
        let v = report::verdict(&report::Facts { fields, board: self.board(), pads: &a.pads, feeds: &a.feeds, options: &net.options, carriers: &carriers, power: net.power });
        (v.drop, carriers)
    }

    fn result(&self, b: &Blocks, hot: usize, causes: Vec<Cause>, breeze: Option<f64>) -> HeatAnalysis {
        let celsius = |layer: usize, at: [f64; 2]| self.celsius(b, layer, at);
        let air = self.air.celsius;
        let mut nets = Vec::new();
        let mut carriers = Vec::new();
        for n in &self.nets {
            let fields = report::Fields { network: n.network.as_ref().expect("made in the first stage"), volts: &n.volts, celsius: &celsius };
            let (drop, list) = self.drop_of(n, &fields);
            carriers.extend(list.into_iter().map(|c| self.warmest(b, &n.name, c)));
            nets.push(NetResult { net: n.name.clone(), power: n.power, drop, cold_drop: n.cold });
        }
        carriers.sort_by(|a, b| b.temperature.total_cmp(&a.temperature).then_with(|| a.carrier.item.cmp(&b.carrier.item)));
        let mut parts: Vec<PartResult> = self
            .entries
            .iter()
            .filter(|e| !e.nodes.is_empty())
            .map(|e| {
                let given = &self.given.parts[e.part];
                let rise = e.nodes.iter().map(|&(n, share)| self.rise[n as usize] * share).sum::<f64>();
                let chip = e.chip.map(|n| self.rise[n as usize]);
                let aside = e.way.map(|w| chip.map_or_else(|| given.power - self.for_pads(e) + rise * w.conductance(), |t| t / w.rair));
                let inside = given.rth.map(|r| air + chip.unwrap_or_else(|| rise + r * (given.power - aside.unwrap_or(0.0))));
                PartResult { reference: given.reference.clone(), power: given.power, pads: e.pads.clone(), board: air + rise, inside, rth: given.rth, aside, layer: e.layer, x: e.at[0], y: e.at[1] }
            })
            .collect();
        parts.sort_by(|a, b| b.inside.unwrap_or(b.board).total_cmp(&a.inside.unwrap_or(a.board)).then_with(|| natural_cmp(&a.reference, &b.reference)));

        let mut power = Balance { parts: self.entries.iter().filter(|e| !e.nodes.is_empty()).map(|e| self.given.parts[e.part].power).sum(), copper: self.nets.iter().map(|n| n.power - n.lost).sum(), aside: parts.iter().filter_map(|p| p.aside).sum(), ..Default::default() };
        let (mut sum, mut area) = (0.0, 0.0);
        for (i, (node, up, q, _)) in b.faces(&self.air, &self.rise).enumerate() {
            *(if up { &mut power.top } else { &mut power.bottom }) += q;
            let a = b.grid.columns.get(i / 2).map_or(0.0, |c| c.area);
            sum += self.rise[node] * a;
            area += a;
        }
        let at = b.grid.centre(hot / b.levels.len());
        let hottest = Hottest { temperature: air + self.rise[hot], layer: b.levels[hot % b.levels.len()].1.unwrap_or(0), x: at[0], y: at[1], causes };
        let facts = words::Facts { work: self, blocks: b, hottest: &hottest, parts: &parts, nets: &nets, carriers: &carriers, mean: air + sum / area, breeze: breeze.map(|r| air + r) };
        let (findings, assumptions, smallest) = (facts.findings(), facts.assumptions(), facts.smallest());
        let (points, fans, corners) = mesh(&b.grid);
        let step = (self.rise.iter().fold(0.0f64, |m, v| m.max(*v)) / 1e5).max(1e-6);
        let um = |v: i64| (v as f64 / 1e3).round() as i32;
        HeatAnalysis {
            options: self.options.clone(),
            mean: facts.mean,
            hottest,
            parts,
            nets,
            carriers,
            power,
            findings,
            assumptions,
            step,
            outline: self.outline.iter().flat_map(Piece::rings).map(|r| r.iter().flatten().map(|&v| um(v)).collect()).collect(),
            points,
            fans,
            fields: b.level_of.iter().enumerate().map(|(layer, &level)| HeatField { layer, rises: corners.values(&b.grid, |c| self.rise[b.node(c, level)]).iter().map(|v| (v / step).round() as i32).collect() }).collect(),
            columns: b.grid.columns.len(),
            smallest,
            rounds: self.rounds,
        }
    }

    /// A track, via or pin with the temperature of its warmest place, which is where it is said to be.
    fn warmest(&self, b: &Blocks, net: &str, mut carrier: crate::Carrier) -> WarmCarrier {
        let mut best = f64::NEG_INFINITY;
        let mut place = [carrier.x, carrier.y];
        let mut look = |layer: usize, at: [f64; 2]| {
            let t = self.celsius(b, layer, at);
            if t > best {
                (best, place) = (t, at);
            }
        };
        let track = carrier.item.strip_prefix("t:").and_then(|id| self.board().tracks.iter().find(|t| t.id == id));
        if let (Some(layer), Some(t)) = (carrier.layer, track) {
            for w in t.points().windows(2) {
                let steps = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]).ceil() as usize).clamp(1, 1000);
                (0..=steps).for_each(|i| look(layer, [0, 1].map(|k| w[0][k] + (w[1][k] - w[0][k]) * i as f64 / steps as f64)));
            }
        } else {
            (0..b.level_of.len()).for_each(|l| look(l, [carrier.x, carrier.y]));
        }
        [carrier.x, carrier.y] = place;
        WarmCarrier { net: net.to_string(), carrier, temperature: best }
    }

    /// The conductor at a place, with its area in mm² and which of the pieces of the layer it is.
    fn conductor(&self, b: &Blocks, layer: usize, at: [f64; 2]) -> Option<(f64, usize)> {
        let pieces = b.copper.get(layer)?;
        let i = Inside::new(pieces).piece_at(to_nm(at))?;
        Some((pieces[i].area2() as f64 / 2e12, i))
    }
}

/// Corners of the columns, for a mesh to draw: the middle of every column with the corners around it.
struct Corners {
    /// Per corner: the columns that meet there, or the one whose middle it is.
    around: Vec<Vec<u32>>,
}

impl Corners {
    /// A value per column as one per corner: between the middles of columns around it, the closer the
    /// more.
    fn values(&self, grid: &Grid, of: impl Fn(usize) -> f64) -> Vec<f64> {
        self.around
            .iter()
            .map(|a| {
                let (sum, weight) = a.iter().fold((0.0, 0.0), |(s, w), &c| {
                    let part = 1.0 / grid.columns[c as usize].size as f64;
                    (s + of(c as usize) * part, w + part)
                });
                sum / weight
            })
            .collect()
    }
}

/// The columns as a mesh in the form of [`crate::LayerField`]: points, fans, and what is at each point.
fn mesh(grid: &Grid) -> (Vec<i32>, Vec<i32>, Corners) {
    let mut numbers: HashMap<(u32, u32), u32> = HashMap::new();
    let mut places: Vec<[f64; 2]> = Vec::new();
    let mut around: Vec<Vec<u32>> = Vec::new();
    for (i, c) in grid.columns.iter().enumerate() {
        for (x, y) in [(c.x, c.y), (c.x + c.size, c.y), (c.x + c.size, c.y + c.size), (c.x, c.y + c.size)] {
            let n = *numbers.entry((x, y)).or_insert_with(|| {
                places.push([x as f64, y as f64]);
                around.push(Vec::new());
                places.len() as u32 - 1
            });
            around[n as usize].push(i as u32);
        }
    }
    let mut nodes: Vec<u32> = Vec::new();
    for (i, c) in grid.columns.iter().enumerate() {
        let half = c.size / 2;
        let (x, y, s) = (c.x, c.y, c.size);
        let middle = places.len() as u32;
        places.push([x as f64 + s as f64 / 2.0, y as f64 + s as f64 / 2.0]);
        around.push(vec![i as u32]);
        let rim: Vec<u32> = [(0, 0), (half, 0), (s, 0), (s, half), (s, s), (half, s), (0, s), (0, half)]
            .iter()
            .enumerate()
            // Between two corners only where a smaller neighbour has its corner.
            .filter_map(|(k, &(dx, dy))| if k % 2 == 1 && half == 0 { None } else { numbers.get(&(x + dx, y + dy)).map(|&n| (k, n)) })
            .map(|(k, n)| {
                if k % 2 == 1 {
                    around[n as usize].push(i as u32);
                }
                n
            })
            .collect();
        for k in 0..rim.len() {
            nodes.extend([rim[k], rim[(k + 1) % rim.len()], middle]);
        }
    }
    let mut points = Vec::with_capacity(places.len() * 2);
    let mut last = [0i32; 2];
    for p in &places {
        for k in 0..2 {
            let v = ((grid.raster.origin[k] + p[k] * grid.raster.pixel) * 1e3).round() as i32;
            points.push(v - last[k]);
            last[k] = v;
        }
    }
    (points, fans(&nodes), Corners { around })
}

impl Job for HeatAnalyser {
    fn step(&mut self, budget: &Budget) -> Progress {
        loop {
            match self.advance() {
                Ok(((progress, message), result)) => {
                    let done = result.is_some();
                    if done || budget.spent() {
                        return Progress { done, progress, message, preview: None, result: result.map(|r| serde_json::to_value(r).expect("plain data")) };
                    }
                }
                // A job has no way to fail but in its result.
                Err(why) => {
                    return Progress { done: true, progress: 1.0, message: why.clone(), preview: None, result: Some(serde_json::json!({ "failed": why })) };
                }
            }
        }
    }

    /// Half of it says nothing, so nothing is kept.
    fn cancel(&mut self, _keep: bool) -> Option<Value> {
        self.stage = Stage::Done;
        None
    }
}
