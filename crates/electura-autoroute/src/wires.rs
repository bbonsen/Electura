//! The copper the router may change: its own tracks and vias, what they cover on the grid, and what
//! hangs together.

use crate::ground::{Fixed, Gap, Ground, Net, What};
use crate::space::{dist, key, P, TINY};
use electura_core::board::Shape;
use electura_core::geom::{box_gap, clearance, point_shape_distance, segment_distance};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Line { layer: usize, a: P, b: P },
    Via { p: P, drill: f64 },
}

/// A straight piece of track, or a via.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    pub net: usize,
    pub kind: Kind,
    /// Half the width, or the radius.
    pub half: f64,
    /// The track or via of the project it is a part of, if it was there before.
    pub from: Option<usize>,
}

impl Wire {
    fn ends(&self) -> (P, P) {
        match self.kind {
            Kind::Line { a, b, .. } => (a, b),
            Kind::Via { p, .. } => (p, p),
        }
    }

    pub fn shape(&self) -> Shape {
        match self.kind {
            Kind::Line { a, b, .. } => Shape::capsule(a, b, self.half),
            Kind::Via { p, .. } => Shape::circle(p[0], p[1], self.half),
        }
    }

    pub fn layer(&self) -> Option<usize> {
        match self.kind {
            Kind::Line { layer, .. } => Some(layer),
            Kind::Via { .. } => None,
        }
    }

    fn bounds(&self) -> [f64; 4] {
        let (a, b) = self.ends();
        [a[0].min(b[0]) - self.half, a[1].min(b[1]) - self.half, a[0].max(b[0]) + self.half, a[1].max(b[1]) + self.half]
    }

    pub fn on(&self, layer: usize) -> bool {
        self.layer().is_none_or(|l| l == layer)
    }

    fn meets(&self, other: &Wire) -> bool {
        self.layer().is_none() || other.layer().is_none() || self.layer() == other.layer()
    }

    pub fn length(&self) -> f64 {
        let (a, b) = self.ends();
        dist(a, b)
    }
}

/// Side of a square of the index, in millimetres.
const SQUARE: f64 = 1.5;

/// A number that no wire has.
const NONE: usize = usize::MAX;

pub struct Wires {
    items: Vec<Option<Wire>>,
    free: Vec<usize>,
    pub of: Vec<Vec<usize>>,
    squares: Vec<Vec<usize>>,
    columns: usize,
    rows: usize,
    origin: P,
    /// Per profile: how many wires are too close for a track at a place, and for a via at a point.
    pub tracks: Vec<Vec<u16>>,
    pub vias: Vec<Vec<u16>>,
}

impl Wires {
    pub fn new(g: &Ground) -> Wires {
        let s = &g.space;
        let (columns, rows) = ((s.w as f64 * s.pitch / SQUARE) as usize + 1, (s.h as f64 * s.pitch / SQUARE) as usize + 1);
        Wires {
            items: Vec::new(),
            free: Vec::new(),
            of: vec![Vec::new(); g.nets.len()],
            squares: vec![Vec::new(); columns * rows],
            columns,
            rows,
            origin: s.point(0, 0),
            tracks: g.profiles.iter().map(|_| vec![0; g.places()]).collect(),
            vias: g.profiles.iter().map(|_| vec![0; s.per_layer]).collect(),
        }
    }

    pub fn get(&self, id: usize) -> &Wire {
        self.items[id].as_ref().expect("a wire that is there")
    }

    pub fn all(&self) -> impl Iterator<Item = &Wire> {
        self.items.iter().flatten()
    }

    fn squares_of(&self, b: [f64; 4]) -> impl Iterator<Item = usize> {
        let at = |v: f64, o: f64, n: usize| ((v - o) / SQUARE).clamp(0.0, (n - 1) as f64) as usize;
        let (x1, x2) = (at(b[0], self.origin[0], self.columns), at(b[2], self.origin[0], self.columns));
        let (y1, y2) = (at(b[1], self.origin[1], self.rows), at(b[3], self.origin[1], self.rows));
        let columns = self.columns;
        (y1..=y2).flat_map(move |y| (x1..=x2).map(move |x| y * columns + x))
    }

    pub fn add(&mut self, g: &Ground, wire: Wire) -> usize {
        let id = self.free.pop().unwrap_or_else(|| {
            self.items.push(None);
            self.items.len() - 1
        });
        self.items[id] = Some(wire);
        for q in self.squares_of(wire.bounds()) {
            self.squares[q].push(id);
        }
        self.of[wire.net].push(id);
        self.cover(g, &wire, true);
        id
    }

    /// Add one unless there is copper of the net all along it.
    pub fn lay(&mut self, g: &Ground, wire: Wire) {
        let on = |p: P, a: P, b: P| electura_core::geom::point_segment_distance(p, a, b) <= 1e-4;
        let there = self.of[wire.net].iter().map(|&i| self.get(i)).any(|w| match (w.kind, wire.kind) {
            (Kind::Line { layer: l, a, b }, Kind::Line { layer: m, a: c, b: d }) => l == m && w.half >= wire.half - TINY && on(c, a, b) && on(d, a, b),
            (Kind::Via { p, .. }, Kind::Via { p: q, .. }) => key(p) == key(q),
            _ => false,
        });
        if !there {
            self.add(g, wire);
        }
    }

    pub fn remove(&mut self, g: &Ground, id: usize) -> Wire {
        let wire = self.items[id].take().expect("a wire that is there");
        for q in self.squares_of(wire.bounds()) {
            self.squares[q].retain(|&i| i != id);
        }
        self.of[wire.net].retain(|&i| i != id);
        self.free.push(id);
        self.cover(g, &wire, false);
        wire
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.free.clear();
        self.of.iter_mut().chain(&mut self.squares).for_each(Vec::clear);
        self.tracks.iter_mut().chain(&mut self.vias).for_each(|m| m.fill(0));
    }

    /// Count the wires of a net on the grid, or stop counting them while the net is being routed.
    pub fn count(&mut self, g: &Ground, net: usize, on: bool) {
        for id in self.of[net].clone() {
            let wire = *self.get(id);
            self.cover(g, &wire, on);
        }
    }

    fn cover(&mut self, g: &Ground, wire: &Wire, on: bool) {
        let change = |c: &mut u16| *c = if on { c.saturating_add(1) } else { c.saturating_sub(1) };
        let shape = wire.shape();
        let own = g.nets[wire.net].clearance;
        for (i, p) in g.profiles.iter().enumerate() {
            let gap = own.max(p.clearance);
            let layers = wire.layer().map_or(0..g.space.layers, |l| l..l + 1);
            for l in layers {
                let from = l * g.space.per_layer;
                g.space.cover(&shape, gap + p.half, |n| change(&mut self.tracks[i][from + n]));
            }
            let between = match wire.kind {
                Kind::Line { .. } => (g.via_drill / 2.0 + g.hole_gap).max(g.via_radius + gap),
                Kind::Via { drill, .. } => (g.via_radius + gap).max(g.via_drill / 2.0 + drill / 2.0 + g.hole_gap - wire.half),
            };
            g.space.cover(&shape, between, |n| change(&mut self.vias[i][n]));
        }
    }

    /// Wires of other nets that are too close to one.
    pub fn against(&self, g: &Ground, wire: &Wire) -> Vec<usize> {
        let mut out = Vec::new();
        let reach = g.profiles.iter().map(|p| p.clearance).fold(g.hole_gap, f64::max);
        let b = wire.bounds();
        let wide = [b[0] - reach, b[1] - reach, b[2] + reach, b[3] + reach];
        for q in self.squares_of(wide) {
            for &id in &self.squares[q] {
                let other = self.get(id);
                if other.net == wire.net || !wire.meets(other) || out.contains(&id) {
                    continue;
                }
                let gap = g.nets[wire.net].clearance.max(g.nets[other.net].clearance);
                if too_close(g, wire, other, gap) {
                    out.push(id);
                }
            }
        }
        out.sort_unstable();
        out
    }
}

fn too_close(g: &Ground, a: &Wire, b: &Wire, gap: f64) -> bool {
    let ((a1, a2), (b1, b2)) = (a.ends(), b.ends());
    let d = segment_distance(a1, a2, b1, b2);
    let mut need = a.half + b.half + gap;
    match (a.kind, b.kind) {
        (Kind::Via { drill: x, .. }, Kind::Via { drill: y, .. }) => need = need.max((x + y) / 2.0 + g.hole_gap),
        (Kind::Via { drill, .. }, Kind::Line { .. }) => need = need.max(drill / 2.0 + g.hole_gap + b.half),
        (Kind::Line { .. }, Kind::Via { drill, .. }) => need = need.max(drill / 2.0 + g.hole_gap + a.half),
        _ => {}
    }
    d < need - TINY
}

// ---------------------------------------------------------------------------------------------
// What hangs together

/// A part of a net's copper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Pad(usize),
    /// Number of a [`Fixed`].
    Fixed(usize),
    /// Number of a [`crate::ground::Piece`].
    Piece(usize),
    Wire(usize),
}

/// The copper of a net that does not change, and how it is joined.
#[derive(Clone, Default)]
pub struct Base {
    pub parts: Vec<Part>,
    root: Vec<usize>,
}

pub struct Groups {
    pub parts: Vec<Part>,
    /// The group of each part.
    pub of: Vec<usize>,
    pub count: usize,
    /// Per group: how many pads it has.
    pub pads: Vec<usize>,
}

fn find(root: &mut [usize], mut a: usize) -> usize {
    while root[a] != a {
        root[a] = root[root[a]];
        a = root[a];
    }
    a
}

fn join(root: &mut [usize], a: usize, b: usize) {
    let (a, b) = (find(root, a), find(root, b));
    root[a.max(b)] = a.min(b);
}

impl Base {
    pub fn new(g: &Ground, net: usize) -> Base {
        let n: &Net = &g.nets[net];
        let mut parts: Vec<Part> = n.pads.iter().map(|&p| Part::Pad(p)).collect();
        parts.extend(n.fixed.iter().filter(|&&f| !matches!(g.fixed[f].what, What::Pad(_))).map(|&f| Part::Fixed(f)));
        parts.extend((0..g.pieces.len()).filter(|&p| g.pieces[p].net == net).map(Part::Piece));
        let shapes = |part: Part| -> (Vec<&Shape>, usize, usize) {
            match part {
                Part::Pad(p) => (g.pads[p].shapes.iter().collect(), g.pads[p].first, g.pads[p].last),
                Part::Fixed(f) => (vec![&g.fixed[f].shape], g.fixed[f].first, g.fixed[f].last),
                Part::Piece(p) => (Vec::new(), g.pieces[p].layer, g.pieces[p].layer),
                Part::Wire(_) => (Vec::new(), 1, 0),
            }
        };
        let mut root: Vec<usize> = (0..parts.len()).collect();
        for i in 0..parts.len() {
            let (a, a1, a2) = shapes(parts[i]);
            let boxes: Vec<[f64; 4]> = a.iter().map(|s| s.bbox()).collect();
            for j in i + 1..parts.len() {
                let (b, b1, b2) = shapes(parts[j]);
                if a1 > b2 || b1 > a2 || find(&mut root, i) == find(&mut root, j) {
                    continue;
                }
                let touch = match (parts[i], parts[j]) {
                    (Part::Piece(_), Part::Piece(_)) => pieces_meet(g, parts[i], parts[j]),
                    (_, Part::Piece(p)) => a.iter().any(|s| g.touches(s, &g.pieces[p])),
                    _ => a.iter().zip(&boxes).any(|(s, bs)| b.iter().any(|t| box_gap(bs, &t.bbox()) <= TINY && clearance(s, t) <= TINY)),
                };
                if touch {
                    join(&mut root, i, j);
                }
            }
        }
        Base { parts, root }
    }
}

/// Two zones of one net on one layer may lie over each other.
fn pieces_meet(g: &Ground, a: Part, b: Part) -> bool {
    let (Part::Piece(a), Part::Piece(b)) = (a, b) else { return false };
    let (a, b) = (&g.pieces[a], &g.pieces[b]);
    let line = |r: &[P], i: usize| Shape::capsule(r[i], r[(i + 1) % r.len()], 0.0);
    let (Some(x), Some(y)) = (a.rings.first(), b.rings.first()) else { return false };
    box_gap(&electura_core::geom::points_box(x), &electura_core::geom::points_box(y)) <= 0.0
        && (a.rings.iter().any(|r| (0..r.len()).any(|i| g.touches(&line(r, i), b))) || b.rings.iter().any(|r| (0..r.len()).any(|i| g.touches(&line(r, i), a))))
}

/// Whether a point lies on the copper of a part.
pub fn holds(g: &Ground, wires: &Wires, part: Part, p: P, layer: usize) -> bool {
    match part {
        Part::Pad(i) => g.pads[i].first <= layer && layer <= g.pads[i].last && g.pads[i].shapes.iter().any(|s| point_shape_distance(p, s) <= TINY),
        Part::Fixed(i) => g.fixed[i].first <= layer && layer <= g.fixed[i].last && point_shape_distance(p, &g.fixed[i].shape) <= TINY,
        Part::Piece(i) => g.pieces[i].layer == layer && g.space.nearest(p).is_some_and(|n| g.poured[layer * g.space.per_layer + n] == i as u16 + 1),
        Part::Wire(i) => {
            let w = wires.get(i);
            let (a, b) = w.ends();
            w.on(layer) && electura_core::geom::point_segment_distance(p, a, b) <= 1e-4
        }
    }
}

/// The groups of connected copper of a net.
pub fn groups(g: &Ground, wires: &Wires, net: usize, base: &Base) -> Groups {
    let mut parts = base.parts.clone();
    let mut root = base.root.clone();
    for &id in &wires.of[net] {
        root.push(parts.len());
        parts.push(Part::Wire(id));
    }
    let first = base.parts.len();
    // What lies at the ends of the new ones, and the ends of what was there on them.
    let boxes: Vec<[f64; 4]> = parts.iter().map(|p| match *p {
        Part::Pad(i) => around(g.pads[i].shapes.iter().map(|s| s.bbox())),
        Part::Fixed(i) => g.fixed[i].shape.bbox(),
        Part::Piece(_) => [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY],
        Part::Wire(i) => wires.get(i).bounds(),
    }).collect();
    let far = |b: &[f64; 4], p: P| p[0] < b[0] - 1e-4 || p[0] > b[2] + 1e-4 || p[1] < b[1] - 1e-4 || p[1] > b[3] + 1e-4;
    for i in first..parts.len() {
        let Part::Wire(id) = parts[i] else { continue };
        let wire = wires.get(id);
        let (a, b) = wire.ends();
        for j in 0..parts.len() {
            if j == i || j > i && matches!(parts[j], Part::Wire(_)) && find(&mut root, i) == find(&mut root, j) {
                continue;
            }
            let ends = [a, b];
            for &p in &ends[..if a == b { 1 } else { 2 }] {
                if !far(&boxes[j], p) && layers_of(g, wire).any(|l| holds(g, wires, parts[j], p, l)) {
                    join(&mut root, i, j);
                }
            }
            // A fixed track may end on one of ours.
            if let Part::Fixed(f) = parts[j] {
                if meets_fixed(&g.fixed[f], wire) {
                    join(&mut root, i, j);
                }
            }
        }
    }
    let mut number = vec![NONE; parts.len()];
    let mut of = Vec::with_capacity(parts.len());
    let mut pads = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let r = find(&mut root, i);
        if number[r] == NONE {
            number[r] = pads.len();
            pads.push(0);
        }
        of.push(number[r]);
        pads[number[r]] += usize::from(matches!(part, Part::Pad(_)));
    }
    Groups { parts, of, count: pads.len(), pads }
}

fn meets_fixed(f: &Fixed, wire: &Wire) -> bool {
    let (Gap::Copper(_), Some(l)) = (f.gap, wire.layer()) else { return false };
    let (a, b) = wire.ends();
    f.first <= l && l <= f.last && [f.shape.pts.first(), f.shape.pts.last()].into_iter().flatten().any(|p| electura_core::geom::point_segment_distance(*p, a, b) <= wire.half)
}

fn layers_of(g: &Ground, wire: &Wire) -> std::ops::Range<usize> {
    wire.layer().map_or(0..g.space.layers, |l| l..l + 1)
}

fn around(boxes: impl Iterator<Item = [f64; 4]>) -> [f64; 4] {
    boxes.fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
}

impl Groups {
    /// Groups with a pad: one means the net is routed.
    pub fn open(&self) -> usize {
        self.pads.iter().filter(|&&n| n > 0).count()
    }
}

/// Take away tracks that end in nothing and vias that join nothing, until none is left. Gives what
/// was taken away.
pub fn prune(g: &Ground, wires: &mut Wires, net: usize, base: &Base) -> Vec<Wire> {
    let mut gone = Vec::new();
    loop {
        let loose = wires.of[net].iter().copied().find(|&id| {
            let wire = wires.get(id);
            let held = |p: P, l: usize| {
                base.parts.iter().any(|&part| holds(g, wires, part, p, l)) || wires.of[net].iter().any(|&o| o != id && holds(g, wires, Part::Wire(o), p, l))
            };
            match wire.kind {
                Kind::Line { layer, a, b } => !held(a, layer) || !held(b, layer) || key(a) == key(b),
                Kind::Via { p, .. } => {
                    let at = |l: usize| base.parts.iter().any(|&part| holds(g, wires, part, p, l)) || wires.of[net].iter().any(|&o| o != id && wires.get(o).layer() == Some(l) && holds(g, wires, Part::Wire(o), p, l));
                    (0..g.space.layers).filter(|&l| at(l)).count() < 2
                }
            }
        });
        let Some(id) = loose else { return gone };
        gone.push(wires.remove(g, id));
    }
}

/// Cut a track of a net where a point lies on it, so that what is beyond can go by itself.
pub fn cut(g: &Ground, wires: &mut Wires, net: usize, p: P, layer: usize) {
    let hit = wires.of[net].iter().copied().find(|&id| {
        let w = wires.get(id);
        let (a, b) = w.ends();
        w.layer() == Some(layer) && key(a) != key(p) && key(b) != key(p) && electura_core::geom::point_segment_distance(p, a, b) <= 1e-4
    });
    let Some(id) = hit else { return };
    let w = wires.remove(g, id);
    let (a, b) = w.ends();
    wires.add(g, Wire { kind: Kind::Line { layer, a, b: p }, ..w });
    wires.add(g, Wire { kind: Kind::Line { layer, a: p, b }, ..w });
}
