//! One net as a network of resistors: the meshes of its layers, the plated holes between them, and the
//! pins where current enters and leaves.

use crate::capacity::{barrel_area, sheet_resistance, CONDUCTIVITY, PER_KELVIN};
use crate::feeds::{Feed, Kind};
use crate::linear::{Matrix, Solver};
use crate::mesh::{Contact, Element, Mesh, Sizes, Turn, Union};
use electura_core::board::{CopperItem, Owner, PlacedPad, Shape};
use electura_core::clip::{grown, to_nm, Piece, Scene};
use electura_core::pour::PouredZone;
use electura_core::{shape, Board, PadKind};

/// Copper that is this close touches, as in `connectivity.rs`; in millimetres.
const TOUCH: f64 = 2e-6;

/// How deep the flow reaches under a contact before it is in the pin, as a part of the squares there:
/// less than the mesh can tell, so that a finer mesh comes closer to a contact with one voltage.
const DEPTH: f64 = 0.24;

/// A pad with a source or a load.
#[derive(Clone, Debug)]
pub(crate) struct Pin {
    pub reference: String,
    pub number: String,
    pub at: [f64; 2],
    pub layer: usize,
    pub kind: Kind,
    /// Volts, or the amperes of this pad.
    pub value: f64,
    /// Terminal in the network.
    pub terminal: usize,
}

/// A plated hole from one layer to the next.
#[derive(Clone, Debug)]
pub(crate) struct Barrel {
    pub owner: Owner,
    pub at: [f64; 2],
    pub drill: f64,
    pub layers: [usize; 2],
    pub terminals: [usize; 2],
    /// Cross-section of the plating in square millimetres, and its length.
    pub area: f64,
    pub length: f64,
}

/// What a net is made of, before it is cut into triangles.
pub(crate) struct Net {
    /// Per copper layer.
    pub copper: Vec<Vec<Piece>>,
    pub contacts: Vec<Vec<Contact>>,
    pub turns: Vec<Vec<Turn>>,
    pub pins: Vec<Pin>,
    pub barrels: Vec<Barrel>,
    /// Conductance of a square of each layer at 20 °C.
    pub sheet: Vec<f64>,
    pub terminals: usize,
    pub sizes: Sizes,
    /// Width of the contact of each terminal.
    widths: Vec<f64>,
}

/// The copper of a net on one layer: everything that is there, as one drawing.
pub(crate) fn union_of(layer: usize, items: &[&CopperItem], zones: &[&PouredZone]) -> Vec<Piece> {
    let mut scene = Scene::default();
    for item in items.iter().filter(|i| i.on_layer(layer)) {
        scene.add(0, &grown(&item.shape.pts, item.shape.r.max(0.0) + TOUCH));
    }
    for area in zones.iter().filter(|z| z.layer == layer).flat_map(|z| &z.areas) {
        for ring in std::iter::once(&area.outline).chain(&area.holes) {
            scene.add(0, &ring.iter().map(|&p| to_nm(p)).collect::<Vec<_>>());
        }
    }
    scene.combine(|w| w[0] > 0)
}

impl Net {
    pub fn new(board: &Board, name: &str, pads: &[PlacedPad], feeds: &[Feed], plating_um: f64, fineness: f64) -> Net {
        let count = board.stackup.copper.len().max(1);
        let gap = board.stackup.thickness.max(0.0) / (count.max(2) - 1) as f64;
        let mut net = Net {
            copper: vec![Vec::new(); count],
            contacts: vec![Vec::new(); count],
            turns: vec![Vec::new(); count],
            pins: Vec::new(),
            barrels: Vec::new(),
            sheet: board.stackup.copper.iter().map(|l| 1.0 / sheet_resistance(l.thickness_um.max(0.1), 20.0)).collect(),
            terminals: 0,
            sizes: Sizes { least: 0.03125 / fineness, open: 2.0 / fineness, edge: 0.25 / fineness, contact: 0.25 / fineness, turn: 0.25 / fineness },
            widths: Vec::new(),
        };
        for t in board.tracks.iter().filter(|t| t.net == name && t.layer < count) {
            net.turns[t.layer].extend(t.pts.iter().map(|&at| Turn { at, width: t.width }));
            // In a bend that is narrow for its width the current takes the inside, as in a corner.
            for piece in t.path() {
                if let shape::Piece::Arc(a) = piece {
                    if a.radius < t.width {
                        net.turns[t.layer].extend(a.points(shape::ERROR).map(|at| Turn { at, width: t.width }));
                    }
                }
            }
        }
        let mine: Vec<&PlacedPad> = pads.iter().filter(|p| p.net == name && p.kind != PadKind::Npth).collect();
        for pad in &mine {
            let feed = feeds.iter().find(|f| f.net == name && f.reference == pad.reference && f.pins.contains(&pad.number));
            let hole = (pad.kind == PadKind::Through).then(|| pad.hole().unwrap_or(Shape::circle(pad.x, pad.y, pad.w.min(pad.h) / 4.0)));
            let owner = Owner::Pad { reference: pad.reference.clone(), number: pad.number.clone() };
            if let Some(f) = feed {
                // A pin in a hole is soldered over its whole length: one voltage on all layers.
                let terminal = net.terminal(match &hole {
                    Some(h) => 2.0 * h.r,
                    None => pad.w.min(pad.h),
                });
                for layer in pad.first_layer..=pad.last_layer.min(count - 1) {
                    net.contact(layer, terminal, hole.clone().map_or_else(|| pad.outlines(), |h| vec![h]));
                }
                let sharing = mine.iter().filter(|p| p.reference == f.reference && f.pins.contains(&p.number)).count();
                let value = if f.kind == Kind::Load { f.value / sharing as f64 } else { f.value };
                net.pins.push(Pin { reference: f.reference.clone(), number: pad.number.clone(), at: [pad.x, pad.y], layer: pad.first_layer, kind: f.kind, value, terminal });
            } else if let Some(h) = hole {
                net.barrel(owner, h, pad.first_layer, pad.last_layer.min(count - 1), gap, plating_um);
            }
        }
        for via in board.vias.iter().filter(|v| v.net == name && v.drill > 0.0) {
            let hole = Shape::circle(via.x, via.y, via.drill / 2.0);
            net.barrel(Owner::Via { id: via.id.clone() }, hole, via.from.min(via.to), via.from.max(via.to).min(count - 1), gap, plating_um);
        }
        net
    }

    fn terminal(&mut self, width: f64) -> usize {
        self.widths.push(width);
        self.terminals += 1;
        self.terminals - 1
    }

    fn contact(&mut self, layer: usize, terminal: usize, shapes: Vec<Shape>) {
        let width = self.widths[terminal];
        self.contacts[layer].push(Contact { shapes, width, id: terminal });
    }

    fn barrel(&mut self, owner: Owner, hole: Shape, from: usize, to: usize, gap: f64, plating_um: f64) {
        let drill = 2.0 * hole.r;
        let b = hole.bbox();
        let at = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        // The straight sides of a slot count too.
        let straight = match hole.pts[..] {
            [p, q] => ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt(),
            _ => 0.0,
        };
        let area = barrel_area(drill, plating_um) + 2.0 * straight * (plating_um * 1e-3).min(drill / 2.0);
        let mut last = None;
        for layer in from..=to {
            let terminal = self.terminal(drill);
            self.contact(layer, terminal, vec![hole.clone()]);
            if let Some(before) = last.replace(terminal) {
                self.barrels.push(Barrel { owner: owner.clone(), at, drill, layers: [layer - 1, layer], terminals: [before, terminal], area, length: gap });
            }
        }
    }

    /// How firmly a contact holds the copper under it: one over the square of [`DEPTH`].
    fn hold(&self, terminal: usize) -> f64 {
        let depth = self.widths[terminal] * self.sizes.contact * DEPTH;
        1.0 / (depth * depth)
    }
}

/// The meshes of all layers, joined by contacts and holes.
pub(crate) struct Network {
    pub net: Net,
    pub meshes: Vec<Mesh>,
    /// Number of the first node of each layer; the terminals come after the last.
    first: Vec<usize>,
    nodes: usize,
    /// Per node: which connected piece of copper it belongs to.
    pub part: Vec<u32>,
    pub parts: usize,
}

/// Where it conducts and how well, at some temperature.
pub(crate) type Celsius<'a> = &'a dyn Fn(usize, [f64; 2]) -> f64;

/// Equations to solve, and which node each unknown is.
pub(crate) struct Equations {
    pub solver: Solver,
    /// Per node: the number of its unknown, or `u32::MAX`.
    unknown: Vec<u32>,
    /// Per node: the voltage where it is given; not a number where it cannot be told.
    given: Vec<f64>,
    /// Added to every unknown.
    level: f64,
}

/// Gradients of the three corner functions of a triangle, per millimetre.
pub(crate) fn gradients(e: &Element) -> [[f64; 2]; 3] {
    let [a, b, c] = e.at;
    let twice = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    [[(b[1] - c[1]) / twice, (c[0] - b[0]) / twice], [(c[1] - a[1]) / twice, (a[0] - c[0]) / twice], [(a[1] - b[1]) / twice, (b[0] - a[0]) / twice]]
}

impl Network {
    pub fn new(net: Net, meshes: Vec<Mesh>) -> Network {
        let mut first = Vec::new();
        let mut nodes = 0;
        for m in &meshes {
            first.push(nodes);
            nodes += m.node_count;
        }
        let mut n = Network { nodes: nodes + net.terminals, net, meshes, first, part: Vec::new(), parts: 0 };
        let mut union = Union::new(n.nodes);
        for layer in 0..n.meshes.len() {
            for i in 0..n.meshes[layer].elements.len() {
                let [a, b, c] = n.corners(layer, i);
                union.join(a as u32, b as u32);
                union.join(a as u32, c as u32);
            }
            for t in &n.meshes[layer].touches {
                union.join(n.corners(layer, t.element as usize)[0] as u32, n.terminal(t.contact as usize) as u32);
            }
        }
        for b in &n.net.barrels {
            union.join(n.terminal(b.terminals[0]) as u32, n.terminal(b.terminals[1]) as u32);
        }
        (n.part, n.parts) = union.numbers();
        n
    }

    pub fn terminal(&self, i: usize) -> usize {
        self.nodes - self.net.terminals + i
    }

    /// The nodes at the corners of an element.
    pub fn corners(&self, layer: usize, element: usize) -> [usize; 3] {
        let nodes = &self.meshes[layer].nodes;
        [0, 1, 2].map(|k| self.first[layer] + nodes[3 * element + k] as usize)
    }

    /// Conductance of a square of copper at a place.
    pub fn sheet_at(&self, layer: usize, celsius: Celsius, at: [f64; 2]) -> f64 {
        self.net.sheet[layer] / (1.0 + PER_KELVIN * (celsius(layer, at) - 20.0))
    }

    /// Conductance of a barrel; its temperature is that of the middle between its layers.
    pub fn barrel_conductance(&self, b: &Barrel, celsius: Celsius) -> f64 {
        let warm = b.layers.map(|l| celsius(l, b.at)).iter().sum::<f64>() / 2.0;
        // Two layers with nothing between them are one.
        CONDUCTIVITY * (b.area * 1e-6) / (b.length.max(1e-6) * 1e-3) / (1.0 + PER_KELVIN * (warm - 20.0))
    }

    /// Set up the equations. A part of the net with no source, or where no current flows, is not in
    /// them.
    pub fn equations(&self, celsius: Celsius) -> Equations {
        let mut given = vec![f64::NAN; self.nodes];
        let mut voltage: Vec<Option<f64>> = vec![None; self.parts];
        let mut flows = vec![false; self.parts];
        for p in &self.net.pins {
            let node = self.terminal(p.terminal);
            let part = self.part[node] as usize;
            match p.kind {
                Kind::Source => {
                    given[node] = p.value;
                    flows[part] |= voltage[part].is_some_and(|v| v != p.value);
                    voltage[part] = voltage[part].or(Some(p.value));
                }
                Kind::Load => flows[part] |= p.value != 0.0,
            }
        }
        let level = self.net.pins.iter().find(|p| p.kind == Kind::Source).map_or(0.0, |p| p.value);
        let mut unknown = vec![u32::MAX; self.nodes];
        let mut count = 0;
        for i in 0..self.nodes {
            let part = self.part[i] as usize;
            match voltage[part] {
                Some(_) if flows[part] && given[i].is_nan() => {
                    unknown[i] = count;
                    count += 1;
                }
                Some(v) if !flows[part] => given[i] = v,
                _ => {}
            }
        }
        let mut links: Vec<(u32, u32, f64)> = Vec::new();
        let mut ground = vec![0.0; count as usize];
        let mut right = vec![0.0; count as usize];
        let mut link = |a: usize, b: usize, g: f64| match (unknown[a], unknown[b]) {
            (u32::MAX, u32::MAX) => {}
            (u32::MAX, i) | (i, u32::MAX) => {
                let v = if unknown[a] == u32::MAX { given[a] } else { given[b] };
                ground[i as usize] += g;
                right[i as usize] += g * (v - level);
            }
            (i, j) => links.push((i, j, g)),
        };
        for (layer, mesh) in self.meshes.iter().enumerate() {
            for (i, e) in mesh.elements.iter().enumerate() {
                let at = self.corners(layer, i);
                if unknown[at[0]] == u32::MAX && unknown[at[1]] == u32::MAX && unknown[at[2]] == u32::MAX {
                    continue;
                }
                let g = gradients(e);
                let sheet = self.sheet_at(layer, celsius, e.centre) * e.area;
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    let between = -(g[a][0] * g[b][0] + g[a][1] * g[b][1]) * sheet;
                    // The triangles have no obtuse angle, so this is never less than nothing.
                    if between > 0.0 {
                        link(at[a], at[b], between);
                    }
                }
            }
            for t in &mesh.touches {
                let e = &mesh.elements[t.element as usize];
                let g = self.sheet_at(layer, celsius, e.centre) * t.area * self.net.hold(t.contact as usize) / 3.0;
                for node in self.corners(layer, t.element as usize) {
                    link(node, self.terminal(t.contact as usize), g);
                }
            }
        }
        for b in &self.net.barrels {
            link(self.terminal(b.terminals[0]), self.terminal(b.terminals[1]), self.barrel_conductance(b, celsius));
        }
        for p in self.net.pins.iter().filter(|p| p.kind == Kind::Load) {
            if let Some(r) = right.get_mut(unknown[self.terminal(p.terminal)] as usize) {
                *r -= p.value;
            }
        }
        Equations { solver: Solver::new(Matrix::new(count as usize, &links, ground), right), unknown, given, level }
    }

    /// Current into the net through a pin that is held at a voltage.
    pub fn current_from(&self, terminal: usize, volts: &[f64], celsius: Celsius) -> f64 {
        let node = self.terminal(terminal);
        let mut sum = 0.0;
        for (layer, mesh) in self.meshes.iter().enumerate() {
            for t in mesh.touches.iter().filter(|t| t.contact as usize == terminal) {
                let g = self.sheet_at(layer, celsius, mesh.elements[t.element as usize].centre) * t.area * self.net.hold(terminal) / 3.0;
                sum += self.corners(layer, t.element as usize).iter().map(|&n| g * (volts[node] - volts[n])).sum::<f64>();
            }
        }
        sum
    }
}

impl Equations {
    /// The voltage of every node; not a number where no source is connected.
    pub fn volts(&self) -> Vec<f64> {
        self.unknown.iter().zip(&self.given).map(|(&u, &v)| if u == u32::MAX { v } else { self.level + self.solver.x[u as usize] }).collect()
    }
}
