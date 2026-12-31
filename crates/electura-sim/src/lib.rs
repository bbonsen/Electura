//! What the copper of a board does to the current in it: voltage, current density and loss, for one
//! net at a time.
//!
//! ```text
//! feeds     sources and loads, kept in the properties of the parts
//! network   the copper of the net per layer, its contacts and plated holes; the equations
//! mesh      one layer of copper cut into triangles
//! linear    solving the equations
//! capacity  how well copper conducts, and how much current is sensible
//! report    what tracks and vias carry, findings in words, the assumptions
//! thermal   heat: from the losses of all nets and the parts through the board into the air
//! ```
//!
//! [`analyse`] does all of it; [`Analyser`] is the same as a job that can be stopped. The result has
//! the voltage at every corner of the mesh, for drawing. For heat, [`Analysis::heat`] has the loss of
//! every small piece of copper with its place.
//!
//! The result depends on the project and the options only: there is no clock here, and the equations
//! are solved with what is exact on every platform.

mod capacity;
mod feeds;
mod linear;
mod mesh;
mod network;
mod report;
mod thermal;

use electura_core::board::{copper_items, placed_pads, PlacedPad};
use electura_core::clip::{Piece, Point};
use electura_core::job::{Budget, Job, Progress};
use electura_core::netlist::{netlist, Netlist};
use electura_core::pour::pour;
use electura_core::{Board, Project};
use mesh::{Mesh, Mesher};
use network::{union_of, Equations, Net, Network};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use capacity::{area_for_current, barrel_area, barrel_resistance, current_for_rise, sheet_resistance, CONDUCTIVITY, PER_KELVIN};
pub use feeds::{assign, feeds, is_ground, Assignment, Feed, Feeds, Kind, Problem};
pub use report::{Carrier, Drop, Finding, Heat, LayerLoss, LoadResult, SourceResult};
pub use thermal::{assign_heat, heat, heat_parts, Cooling, HeatAnalyser, HeatAnalysis, HeatOptions, HeatParts, Warmth};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub net: String,
    /// Temperature of the copper in °C.
    pub temperature: f64,
    /// How much warmer than its surroundings copper may get by the current in it, in kelvin.
    pub rise: f64,
    /// Thickness of the copper in plated holes, in micrometres.
    pub plating: f64,
    /// A larger drop than this part of the supply is a warning, in percent.
    pub drop: f64,
    /// How fine the mesh is: 2 has triangles half the size, and takes a few times as long.
    pub fineness: f64,
}

impl Default for Options {
    fn default() -> Options {
        Options { net: String::new(), temperature: 25.0, rise: 10.0, plating: 20.0, drop: 5.0, fineness: 1.0 }
    }
}

/// The copper of one layer and the voltage in it. A large plane has some hundred thousand triangles,
/// so this is in whole numbers, and most of them are what comes on top of the number before.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LayerField {
    pub layer: usize,
    /// Copper thickness in millimetres.
    pub thickness: f64,
    /// Conductance of a square of this copper in siemens: with the slope of the voltage it gives the
    /// current per millimetre of width.
    pub sheet: f64,
    /// Outlines and holes of the copper: x, y, x, y, … in micrometres.
    pub copper: Vec<Vec<i32>>,
    /// Corners of the mesh in micrometres: x, y of the first, then the way from each to the next.
    pub points: Vec<i32>,
    /// The voltage at each corner, in steps of [`Analysis::step`] from [`Analysis::reference`]; `null`
    /// where no source is connected.
    pub volts: Vec<Option<i32>>,
    /// The triangles, as fans around a corner: how many corners the rim has, the one in the middle,
    /// and the rim in order. Each two that follow each other there make a triangle with the middle.
    /// Corners are given by their number, as the difference from the corner named before. The copper
    /// may cover a triangle in part only.
    pub fans: Vec<i32>,
    /// Where a gap runs through a triangle, each piece of copper in it has a triangle of its own at
    /// the same place, one after the other. These say which is which: the number of the triangle in
    /// the order of the fans, and the middle of its copper in micrometres.
    pub shared: Vec<[i32; 3]>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub options: Options,
    pub sources: Vec<SourceResult>,
    pub loads: Vec<LoadResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop: Option<Drop>,
    /// Loss in all copper of the net, in watts.
    pub power: f64,
    /// Tracks, vias and plated pins.
    pub carriers: Vec<Carrier>,
    /// Loss per layer in zones and pads: what is in none of the tracks.
    pub planes: Vec<LayerLoss>,
    pub findings: Vec<Finding>,
    pub assumptions: Vec<String>,
    /// The voltage the fields count from.
    pub reference: f64,
    /// What the voltages in the fields are counted in.
    pub step: f64,
    pub fields: Vec<LayerField>,
    /// Triangles in the mesh, and rounds it took to solve.
    pub triangles: usize,
    pub rounds: usize,
    /// Loss by place; not in the JSON, where it follows from the fields.
    #[serde(skip)]
    pub heat: Vec<Heat>,
}

/// Analyse one net, from start to end.
pub fn analyse(project: &Project, options: &Options) -> Result<Analysis, String> {
    let mut a = Analyser::new(project, options)?;
    loop {
        if let Some(done) = a.advance()?.1 {
            return Ok(done);
        }
    }
}

enum Stage {
    /// Pour the zones and take the copper of the net from the board.
    Copper,
    /// Join it into one drawing, layer by layer.
    Unite(Box<Gathered>, usize),
    Mesh(Box<Net>, Vec<Mesh>, Box<Mesher>),
    Equations(Box<Network>),
    Solve(Box<Network>, Box<Equations>),
    Done,
}

/// Work on one net, in steps.
pub struct Analyser {
    project: Project,
    netlist: Netlist,
    pads: Vec<PlacedPad>,
    feeds: Feeds,
    options: Options,
    stage: Stage,
}

struct Gathered {
    net: Net,
    items: Vec<electura_core::board::CopperItem>,
    zones: Vec<electura_core::pour::PouredZone>,
}

impl Analyser {
    /// Check what is asked for. Says in words what is missing.
    pub fn new(project: &Project, options: &Options) -> Result<Analyser, String> {
        let name = &options.net;
        if project.board.is_none() {
            return Err("There is no board yet.".into());
        }
        let ranges = [
            ("temperature", options.temperature, -60.0, 200.0),
            ("rise", options.rise, 1.0, 200.0),
            ("plating", options.plating, 1.0, 200.0),
            ("drop", options.drop, 0.0, 100.0),
            ("fineness", options.fineness, 0.25, 4.0),
        ];
        for (what, value, least, most) in ranges {
            if !(least..=most).contains(&value) {
                return Err(format!("The {what} has to be from {least} to {most}."));
            }
        }
        let netlist = netlist(project);
        if !netlist.nets.iter().any(|n| n.name == *name) {
            return Err(format!("There is no net '{name}'."));
        }
        let feeds = feeds(&netlist);
        let pads = placed_pads(project, &netlist);
        let on_board = |f: &&Feed| f.net == *name && pads.iter().any(|p| p.reference == f.reference && f.pins.contains(&p.number) && p.net == *name);
        for (kind, what) in [(Kind::Source, "source: say which pin supplies it"), (Kind::Load, "load: say which pins draw current from it")] {
            if !feeds.feeds.iter().filter(on_board).any(|f| f.kind == kind) {
                return Err(format!("{name} has no {what}, and how much."));
            }
        }
        Ok(Analyser { project: project.clone(), netlist, pads, feeds, options: options.clone(), stage: Stage::Copper })
    }

    fn board(&self) -> &Board {
        self.project.board.as_ref().expect("checked when it was made")
    }

    fn mesher(&self, net: &mut Net, layer: usize) -> Mesher {
        Mesher::new(&net.copper[layer], std::mem::take(&mut net.contacts[layer]), std::mem::take(&mut net.turns[layer]), net.sizes)
    }

    /// One piece of work. Returns how far it is with what it is doing, and in the end the result.
    fn advance(&mut self) -> Result<((f64, String), Option<Analysis>), String> {
        let name = self.options.net.clone();
        let layers = self.board().stackup.copper.len().max(1);
        let says = |at: f64, what: String| Ok(((at, what), None));
        match std::mem::replace(&mut self.stage, Stage::Done) {
            Stage::Copper => {
                let zones = pour(&self.project).into_iter().filter(|z| z.net == name).collect();
                let items = copper_items(&self.project, &self.netlist).into_iter().filter(|i| i.net == name).collect();
                let net = Net::new(self.board(), &name, &self.pads, &self.feeds.feeds, self.options.plating, self.options.fineness);
                self.stage = Stage::Unite(Box::new(Gathered { net, items, zones }), 0);
                says(0.1, format!("Taking the copper of {name} from the board"))
            }
            Stage::Unite(mut g, layer) => {
                if layer < layers {
                    g.net.copper[layer] = union_of(layer, &g.items.iter().collect::<Vec<_>>(), &g.zones.iter().collect::<Vec<_>>());
                    self.stage = Stage::Unite(g, layer + 1);
                } else {
                    let mesher = self.mesher(&mut g.net, 0);
                    self.stage = Stage::Mesh(Box::new(g.net), Vec::new(), Box::new(mesher));
                }
                says(0.1 + 0.1 * layer as f64 / layers as f64, format!("Taking the copper of {name} from the board"))
            }
            Stage::Mesh(mut net, mut meshes, mut mesher) => {
                let mut part = mesher.step();
                if part >= 1.0 {
                    meshes.push(std::mem::take(&mut mesher.mesh));
                    part = 0.0;
                    if meshes.len() == layers {
                        self.stage = Stage::Equations(Box::new(Network::new(*net, meshes)));
                        return says(0.4, "Setting up the equations".into());
                    }
                    *mesher = self.mesher(&mut net, meshes.len());
                }
                let at = (meshes.len() as f64 + part) / layers as f64;
                let on = report::layer_name(self.board(), meshes.len());
                self.stage = Stage::Mesh(net, meshes, mesher);
                says(0.2 + 0.2 * at, format!("Dividing the copper on {on}"))
            }
            Stage::Equations(network) => {
                let t = self.options.temperature;
                let equations = network.equations(&|_, _| t);
                self.stage = Stage::Solve(network, Box::new(equations));
                says(0.4, "Setting up the equations".into())
            }
            Stage::Solve(network, mut equations) => {
                let part = equations.solver.round();
                if part < 1.0 {
                    self.stage = Stage::Solve(network, equations);
                    return says(0.4 + 0.59 * part, format!("Solving for the voltage on {name}"));
                }
                if !equations.solver.settled() {
                    return Err("The equations of this net did not settle. Please report this board as an error in Electura.".into());
                }
                Ok(((1.0, "Done".into()), Some(self.result(&network, &equations))))
            }
            Stage::Done => Err("This analysis is over.".into()),
        }
    }

    fn result(&self, network: &Network, equations: &Equations) -> Analysis {
        let volts = equations.volts();
        let t = self.options.temperature;
        let celsius = |_: usize, _: [f64; 2]| t;
        let fields = report::Fields { network, volts: &volts, celsius: &celsius };
        let heat = report::heat(&fields);
        // A sum of nothing is a negative zero.
        let power = heat.iter().map(|h| h.power).sum::<f64>() + 0.0;
        let (carriers, planes) = report::carriers(&fields, self.board(), &self.options);
        let v = report::verdict(&report::Facts { fields: &fields, board: self.board(), pads: &self.pads, feeds: &self.feeds, options: &self.options, carriers: &carriers, power });
        let reference = v.sources.first().map_or(0.0, |s| s.voltage);
        // Seven digits: the slope across the smallest triangles is still good to a part in a hundred.
        let furthest = volts.iter().filter(|v| !v.is_nan()).fold(0.0f64, |m, v| m.max((v - reference).abs()));
        let step = if furthest > 0.0 { furthest / 5e6 } else { 1.0 };
        Analysis {
            options: self.options.clone(),
            sources: v.sources,
            loads: v.loads,
            drop: v.drop,
            power,
            carriers,
            planes,
            findings: v.findings,
            assumptions: report::assumptions(self.board(), &self.options),
            reference,
            step,
            fields: (0..network.meshes.len()).filter(|&l| !network.meshes[l].elements.is_empty()).map(|l| self.field(network, &volts, l, reference, step)).collect(),
            triangles: network.meshes.iter().map(|m| m.elements.len()).sum(),
            rounds: equations.solver.rounds,
            heat,
        }
    }

    fn field(&self, network: &Network, volts: &[f64], layer: usize, reference: f64, step: f64) -> LayerField {
        let mesh = &network.meshes[layer];
        let um = |v: f64| (v * 1e3).round() as i32;
        let mut points = vec![0; mesh.node_count * 2];
        let mut values = vec![None; mesh.node_count];
        for (i, e) in mesh.elements.iter().enumerate() {
            for (k, node) in network.corners(layer, i).into_iter().enumerate() {
                let n = mesh.nodes[3 * i + k] as usize;
                points[2 * n] = um(e.at[k][0]);
                points[2 * n + 1] = um(e.at[k][1]);
                values[n] = Some(volts[node]).filter(|v| !v.is_nan()).map(|v| ((v - reference) / step).round() as i32);
            }
        }
        for i in (2..points.len()).rev() {
            points[i] -= points[i - 2];
        }
        let ring = |r: &Vec<Point>| r.iter().flatten().map(|&v| (v as f64 / 1e3).round() as i32).collect();
        LayerField {
            layer,
            thickness: self.board().stackup.copper.get(layer).map_or(35.0, |l| l.thickness_um) * 1e-3,
            sheet: network.sheet_at(layer, &|_, _| self.options.temperature, [0.0; 2]),
            copper: network.net.copper[layer].iter().flat_map(Piece::rings).map(ring).collect(),
            points,
            volts: values,
            fans: fans(&mesh.nodes),
            shared: (0..mesh.elements.len())
                .filter(|&i| [i.wrapping_sub(1), i + 1].iter().any(|&o| mesh.elements.get(o).is_some_and(|o| o.at == mesh.elements[i].at)))
                .map(|i| [i as i32, um(mesh.elements[i].centre[0]), um(mesh.elements[i].centre[1])])
                .collect(),
        }
    }
}

/// Triangles, whose middle is their third corner, as [`LayerField::fans`].
fn fans(nodes: &[u32]) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    let mut before = 0;
    // Where the count of the fan being made stands, its middle and its last corner.
    let mut fan: Option<(usize, u32, u32)> = None;
    for t in nodes.as_chunks::<3>().0 {
        let goes_on = fan.filter(|f| f.1 == t[2] && f.2 == t[0]);
        let count = goes_on.map_or(out.len(), |f| f.0);
        if goes_on.is_none() {
            out.push(1);
        }
        let new: &[u32] = if goes_on.is_some() { &t[1..2] } else { &[t[2], t[0], t[1]] };
        for &n in new {
            out.push(n as i32 - before);
            before = n as i32;
        }
        out[count] += 1;
        fan = Some((count, t[2], t[1]));
    }
    out
}

impl Job for Analyser {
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

    /// Half an analysis says nothing, so nothing is kept.
    fn cancel(&mut self, _keep: bool) -> Option<Value> {
        self.stage = Stage::Done;
        None
    }
}
