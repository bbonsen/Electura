//! The board itself: laminate, copper, solder mask, silkscreen and holes, from what is plotted.
//!
//! What a side looks like is worked out once and for all: where the mask lies on copper, where it lies
//! on laminate, where copper is bare. These areas do not overlap, so each is a plate of its own height
//! and nothing has to be drawn on top of something else.

use super::mesh::Mesh;
use super::{Frame, Loop, Material, Profile, Solid};
use crate::board::bottom_layer;
use crate::clip::{area2, filled, grown, to_mm, to_nm, Piece, Point, Scene};
use crate::board::Shape;
use crate::geom::{clearance, point_in_polygon, point_segment_distance, points_box, Grid};
use crate::{shape, Board};

/// The thickness of mask and print.
const MASK: f64 = 0.02;
const PRINT: f64 = 0.015;

/// Areas as closed lines in board coordinates (y down) that run clockwise on screen, holes in them the
/// other way round. They may overlap.
#[derive(Clone, Debug, Default)]
pub struct Area {
    rings: Vec<Vec<Point>>,
}

/// Board coordinates turned over: y up.
fn up(p: [f64; 2]) -> [f64; 2] {
    [p[0], -p[1]]
}

impl Area {
    /// A figure (a point, a line or a polygon) grown by `r`.
    pub fn grown(&mut self, figure: &[[f64; 2]], r: f64) {
        let figure: Vec<[f64; 2]> = figure.iter().map(|p| up(*p)).collect();
        self.rings.push(grown(&figure, r));
    }

    /// Lines `width` wide from point to point.
    pub fn lines(&mut self, pts: &[[f64; 2]], width: f64) {
        if let [one] = pts {
            return self.grown(&[*one], width / 2.0);
        }
        pts.windows(2).for_each(|w| self.grown(w, width / 2.0));
    }

    /// What `outline` encloses, without the holes.
    pub fn outline(&mut self, outline: &[[f64; 2]], holes: &[Vec<[f64; 2]>]) {
        let ring = |pts: &[[f64; 2]], positive: bool| {
            let mut r: Vec<Point> = pts.iter().map(|p| to_nm(up(*p))).collect();
            if (area2(&r) > 0) != positive {
                r.reverse();
            }
            r
        };
        self.rings.push(ring(outline, true));
        self.rings.extend(holes.iter().map(|h| ring(h, false)));
    }
}

/// A drilled or routed hole, from `a` to `b` where it is a slot.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub d: f64,
    pub plated: bool,
    /// First and last copper layer it reaches.
    pub from: usize,
    pub to: usize,
}

/// What is plotted on a board; the sides are top and bottom.
#[derive(Clone, Debug, Default)]
pub struct Plotted {
    pub copper: Vec<Area>,
    /// Where the solder mask is open.
    pub openings: [Area; 2],
    pub silk: [Area; 2],
    pub holes: Vec<Hole>,
}

/// The board as a mesh for each part of it that can be shown by itself.
#[derive(Clone, Debug, Default)]
pub struct Layers {
    pub laminate: Mesh,
    /// Bare copper on both sides, and what is under the mask when that is not shown.
    pub copper: Mesh,
    pub covered: Mesh,
    pub inner: Mesh,
    pub mask: Mesh,
    pub silk: Mesh,
}

fn scene(a: impl IntoIterator<Item = Vec<Point>>, b: &[Piece]) -> Scene {
    let mut s = Scene::default();
    a.into_iter().for_each(|r| s.add(0, &r));
    b.iter().for_each(|p| s.add_piece(1, p));
    s
}

fn rings(pieces: &[Piece]) -> Vec<Vec<Point>> {
    pieces.iter().flat_map(Piece::rings).cloned().collect()
}

fn common(a: impl IntoIterator<Item = Vec<Point>>, b: &[Piece]) -> Vec<Piece> {
    scene(a, b).combine(|w| w[0] > 0 && w[1] > 0)
}

fn without(a: &[Piece], b: &[Piece]) -> Vec<Piece> {
    if b.is_empty() {
        return a.to_vec();
    }
    scene(rings(a), b).combine(|w| w[0] > 0 && w[1] <= 0)
}

/// The board from above, less its cut-outs and the holes that `through` picks.
fn sheet(board: &Board, holes: &[Hole], through: impl Fn(&Hole) -> bool) -> Vec<Piece> {
    let turned = |ring: &[[f64; 2]]| filled(&ring.iter().map(|p| up(*p)).collect::<Vec<_>>());
    let mut s = scene(rings(&turned(&shape::outline(board))), &[]);
    shape::cutouts(board).iter().flat_map(|c| turned(c)).for_each(|p| s.add_piece(1, &p));
    holes.iter().filter(|h| through(h)).for_each(|h| s.add(1, &grown(&[up(h.a), up(h.b)], h.d / 2.0)));
    s.combine(|w| w[0] > 0 && w[1] <= 0)
}

/// Says what the wall of a hole is made of: plated ones have copper on it.
struct Plating<'a> {
    holes: Vec<&'a Hole>,
    grid: Grid,
}

impl Plating<'_> {
    fn new(holes: &[Hole]) -> Plating<'_> {
        let holes: Vec<&Hole> = holes.iter().filter(|h| h.plated).collect();
        let boxes: Vec<[f64; 4]> = holes.iter().map(|h| points_box(&[up(h.a), up(h.b)])).map(|b| [b[0], b[1], b[2], b[3]]).collect();
        let most = holes.iter().map(|h| h.d / 2.0).fold(0.0, f64::max);
        Plating { grid: Grid::new(&boxes, most + 0.02), holes }
    }

    fn on(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        let mut found = false;
        self.grid.query([a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])], |i| {
            let h = self.holes[i];
            // Both ends on the edge of the hole; the chain runs just outside the true circle.
            found |= [a, b].iter().all(|p| (point_segment_distance(*p, up(h.a), up(h.b)) - h.d / 2.0).abs() < 0.012);
        });
        found
    }
}

/// How high the copper layer `i` lies, counted from the underside of the laminate.
fn level(board: &Board, i: usize) -> f64 {
    let bottom = bottom_layer(board);
    let part = if bottom == 0 { 0.0 } else { i as f64 / bottom as f64 };
    board.stackup.thickness * (1.0 - part)
}

/// Build the board. Empty when it has no outline.
pub fn layers(board: &Board, plotted: &Plotted) -> Layers {
    let mut out = Layers::default();
    let bottom = bottom_layer(board);
    let t = board.stackup.thickness;
    let holes = &plotted.holes;
    let plating = Plating::new(holes);
    let same = |m: Material| move |_: [f64; 2], _: [f64; 2]| m;

    // The laminate in slices between the copper layers, as far as holes that do not go all the way
    // make a difference.
    let passes = |h: &Hole, slice: usize| h.from <= slice && slice < h.to || bottom == 0 || (h.from == 0 && h.to >= bottom);
    let mut slices: Vec<(Vec<Piece>, usize, usize)> = Vec::new();
    for slice in 0..bottom.max(1) {
        let same_holes = slice > 0 && holes.iter().all(|h| passes(h, slice) == passes(h, slice - 1));
        match slices.last_mut() {
            Some(last) if same_holes => last.2 = slice + 1,
            _ => slices.push((sheet(board, holes, |h| passes(h, slice)), slice, slice + 1)),
        }
    }
    let height = |i: usize| if bottom == 0 { t * (1 - i.min(1)) as f64 } else { level(board, i) };
    let wall = |a: [f64; 2], b: [f64; 2]| if plating.on(a, b) { Material::Copper } else { Material::Laminate };
    let last = slices.len() - 1;
    for (i, (pieces, from, to)) in slices.iter().enumerate() {
        let z = [height(*to), height(*from)];
        for p in pieces {
            out.laminate.plate(p, z, [i == last, i == 0], Material::Laminate, wall);
        }
        // Between two slices only what the other one leaves open is to be seen.
        if let Some((below, ..)) = slices.get(i + 1) {
            for p in without(pieces, below) {
                out.laminate.plate(&p, [z[0]; 2], [true, false], Material::Laminate, wall);
            }
            for p in without(below, pieces) {
                out.laminate.plate(&p, [z[0]; 2], [false, true], Material::Laminate, wall);
            }
        }
    }

    for (i, area) in plotted.copper.iter().enumerate().skip(1).take(bottom.saturating_sub(1)) {
        let free = sheet(board, holes, |h| h.from <= i && i < h.to);
        let (z, thick) = (level(board, i), board.stackup.copper[i].thickness_um / 1000.0);
        for p in common(area.rings.iter().cloned(), &free) {
            out.inner.plate(&p, [z, z + thick], [true, true], Material::Copper, same(Material::Copper));
        }
    }

    for side in [0, 1] {
        let layer = if side == 0 { 0 } else { bottom };
        let free = &slices[if side == 0 { 0 } else { last }].0;
        // A board with one copper layer has it on the top.
        let none = side == 1 && bottom == 0;
        let copper = match plotted.copper.get(layer).filter(|_| !none) {
            Some(area) => common(area.rings.iter().cloned(), free),
            None => Vec::new(),
        };
        let thick = board.stackup.copper.get(layer).map_or(0.035, |c| c.thickness_um / 1000.0);
        let open = scene(plotted.openings[side].rings.iter().cloned(), &[]).combine(|w| w[0] > 0);
        let mask = without(free, &open);
        let covered = common(rings(&copper), &mask);
        let bare = without(&copper, &mask);
        let low = without(&mask, &copper);
        let silk = common(plotted.silk[side].rings.iter().cloned(), &mask);

        // From the surface outwards: up on the top, down on the bottom.
        let span = |from: f64, to: f64| if side == 0 { [t + from, t + to] } else { [-to, -from] };
        let outside = [side == 1, side == 0];
        let add = |mesh: &mut Mesh, pieces: &[Piece], from: f64, to: f64, m: Material| pieces.iter().for_each(|p| mesh.plate(p, span(from, to), outside, m, same(m)));
        add(&mut out.copper, &bare, 0.0, thick, Material::Pad);
        add(&mut out.covered, &covered, 0.0, thick, Material::Copper);
        // Mask on laminate and print are too thin for their edges to be seen: only their faces.
        add(&mut out.mask, &low, MASK, MASK, Material::Mask);
        add(&mut out.mask, &covered, 0.0, thick + MASK, Material::MaskOnCopper);
        let print = thick + MASK + PRINT;
        add(&mut out.silk, &silk, print, print, Material::Silk);
    }
    out
}

/// The bare board as exact solids, one for each piece it consists of, with these holes in it. A hole
/// that stands by itself is a true cylinder; where holes run into each other or over the edge, their
/// outline is followed in short lines.
pub fn plate(board: &Board, holes: &[Hole]) -> Vec<Solid> {
    const APART: f64 = 0.02;
    let shape = |h: &Hole| Shape { pts: if h.a == h.b { vec![h.a] } else { vec![h.a, h.b] }, r: h.d / 2.0 };
    let shapes: Vec<Shape> = holes.iter().map(shape).collect();
    let mut alone = vec![true; holes.len()];
    let boxes: Vec<[f64; 4]> = shapes.iter().map(Shape::bbox).collect();
    for (i, j) in Grid::new(&boxes, APART).pairs() {
        if clearance(&shapes[i], &shapes[j]) < APART {
            (alone[i], alone[j]) = (false, false);
        }
    }
    for ring in std::iter::once(shape::outline(board)).chain(shape::cutouts(board)).filter(|r| r.len() > 2) {
        for (k, a) in ring.iter().enumerate() {
            let edge = Shape { pts: vec![*a, ring[(k + 1) % ring.len()]], r: 0.0 };
            shapes.iter().zip(&mut alone).filter(|(s, _)| clearance(s, &edge) < APART).for_each(|(_, a)| *a = false);
        }
    }
    let joined: Vec<Hole> = holes.iter().zip(&alone).filter(|x| !x.1).map(|x| x.0.clone()).collect();
    let ring = |r: &Vec<Point>| r.iter().map(|p| to_mm(*p)).collect::<Vec<_>>();
    // Round corners and arcs become true cylinders again.
    let over = |a: shape::Arc| shape::Arc { from: up(a.from), to: up(a.to), centre: up(a.centre), angle: -a.angle, ..a };
    let arcs: Vec<shape::Arc> = std::iter::once(shape::outline_ring(board)).chain(shape::cutout_rings(board)).flat_map(|r| r.arcs()).map(over).collect();
    let closed = |pts: Vec<[f64; 2]>| {
        if arcs.is_empty() {
            return Loop::Points(pts);
        }
        match shape::traced(&pts, &arcs) {
            shape::Traced::Circle { centre, radius } => Loop::Circle { at: centre, r: radius },
            shape::Traced::Path(path) => Loop::Path(path),
        }
    };
    sheet(board, &joined, |_| true)
        .iter()
        .map(|piece| {
            let outline = ring(&piece.outline);
            let mut cut: Vec<Vec<[f64; 2]>> = piece.holes.iter().map(ring).collect();
            let inside = |p: [f64; 2]| point_in_polygon(p, &outline) && !cut.iter().any(|c| point_in_polygon(p, c));
            let round: Vec<Loop> = holes
                .iter()
                .zip(&alone)
                .filter(|(h, alone)| **alone && inside(up(h.a)))
                .map(|(h, _)| if h.a == h.b { Loop::Circle { at: up(h.a), r: h.d / 2.0 } } else { Loop::Slot { a: up(h.a), b: up(h.b), r: h.d / 2.0 } })
                .collect();
            let holes = cut.drain(..).map(closed).chain(round).collect();
            Solid { frame: Frame::level(0.0), profile: Profile { outline: closed(outline), holes }, length: board.stackup.thickness, material: Material::Mask }
        })
        .collect()
}
