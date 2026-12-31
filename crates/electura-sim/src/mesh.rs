//! The copper of one layer, cut into triangles.
//!
//! A tree of squares lies over the copper: small where its boundary or a contact is, large in the
//! middle of a plane, and neighbours never differ by more than a factor of two. Each square is a fan
//! of triangles around its centre. Where copper fills a triangle only in part, the triangle conducts
//! by that part; where it holds several pieces of copper that do not touch in it, each piece gets a
//! triangle of its own. So two things hold whatever the size of the squares:
//!
//! * an even flow in a strip is met exactly, at any angle and any width, because it is a linear
//!   voltage, which triangles represent, and the balance at every corner is the divergence theorem;
//! * copper is connected in the mesh where it is connected on the board, and nowhere else.
//!
//! What the size of the squares decides is how well a flow that spreads or turns is met.
//!
//! Every decision is made on whole numbers. The copper lies on whole nanometres and the corners of the
//! squares between them, so no corner of the copper is ever on a side of a triangle.

use electura_core::board::Shape;
use electura_core::clip::{Piece, Point};
use electura_core::geom::{point_shape_distance, Grid};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Quarter nanometres in a millimetre.
const Q: f64 = 4e6;

/// How fine the squares are, in millimetres.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    /// The smallest square there may be; the others are this times a power of two.
    pub least: f64,
    /// In the middle of a plane.
    pub open: f64,
    /// Where the boundary of the copper runs.
    pub edge: f64,
    /// Under a contact, as a part of its width.
    pub contact: f64,
    /// Where the flow turns, as a part of the width of the track.
    pub turn: f64,
}

/// A place where a track turns, ends or meets another: `at`, and its width.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Turn {
    pub at: [f64; 2],
    pub width: f64,
}

/// Where current enters or leaves a layer: a pad with a source or load, or a plated hole.
#[derive(Clone, Debug)]
pub(crate) struct Contact {
    pub shapes: Vec<Shape>,
    /// The width of the smallest of the shapes, which says how fine the squares have to be.
    pub width: f64,
    /// Whoever reads the mesh knows by this which contact it was.
    pub id: usize,
}

/// A triangle with one connected piece of copper.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Element {
    /// Its corners in millimetres, clockwise on screen.
    pub at: [[f64; 2]; 3],
    /// Area of the copper in it, in square millimetres.
    pub area: f64,
    /// Centre of that copper.
    pub centre: [f64; 2],
}

/// The part of an element that lies under a contact.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Touch {
    pub element: u32,
    pub contact: u32,
    pub area: f64,
}

#[derive(Default)]
pub(crate) struct Mesh {
    pub elements: Vec<Element>,
    /// Corner `k` of element `i` is node `nodes[3 * i + k]`.
    pub nodes: Vec<u32>,
    pub node_count: usize,
    pub touches: Vec<Touch>,
}

// ---------------------------------------------------------------------------------------------
// Whole numbers

/// The boundary of the copper from `a` to `b`, copper to the side where [`side`] is positive.
struct Edge {
    a: Point,
    b: Point,
    /// The edge that starts where this one ends.
    next: u32,
}

/// Whether `c` lies on the copper's side of the line through `a` and `b`. On the line itself counts
/// as yes: seen from this line the corner is then in the same place for every triangle around it.
fn side(a: Point, b: Point, c: Point) -> bool {
    let d = |i: usize, p: Point, o: Point| (p[i] - o[i]) as f64;
    let (m, n) = (d(0, b, a) * d(1, c, a), d(1, b, a) * d(0, c, a));
    let det = m - n;
    if det.abs() > 1e-15 * (m.abs() + n.abs()) {
        return det > 0.0;
    }
    let d = |i: usize, p: Point, o: Point| (p[i] - o[i]) as i128;
    d(0, b, a) * d(1, c, a) >= d(1, b, a) * d(0, c, a)
}

fn crosses(e: &Edge, a: Point, b: Point) -> bool {
    side(e.a, e.b, a) != side(e.a, e.b, b) && side(a, b, e.a) != side(a, b, e.b)
}

/// How far along `a` to `b` the edge crosses, from 0 to 1.
fn crossing(e: &Edge, a: Point, b: Point) -> f64 {
    let far = |c: Point| (e.b[0] - e.a[0]) as f64 * (c[1] - e.a[1]) as f64 - (e.b[1] - e.a[1]) as f64 * (c[0] - e.a[0]) as f64;
    let (da, db) = (far(a), far(b));
    if da == db { 0.5 } else { (da / (da - db)).clamp(0.0, 1.0) }
}

#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_u64(b as u64));
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(23) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

type Map<V> = HashMap<u64, V, BuildHasherDefault<Mix>>;

pub(crate) struct Union(Vec<u32>);

impl Union {
    pub fn new(count: usize) -> Union {
        Union((0..count as u32).collect())
    }

    pub fn add(&mut self) -> u32 {
        self.0.push(self.0.len() as u32);
        self.0.len() as u32 - 1
    }

    pub fn find(&mut self, mut a: u32) -> u32 {
        while self.0[a as usize] != a {
            self.0[a as usize] = self.0[self.0[a as usize] as usize];
            a = self.0[a as usize];
        }
        a
    }

    pub fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        // The smaller number stays, so the result does not depend on the order of the visits.
        self.0[a.max(b) as usize] = a.min(b);
    }

    /// A number for every set, counted from 0 in the order of their first members.
    pub fn numbers(&mut self) -> (Vec<u32>, usize) {
        let mut out = vec![0; self.0.len()];
        let mut count = 0;
        for i in 0..out.len() as u32 {
            let root = self.find(i);
            // The root is the smallest member, so it has its number already.
            if root == i {
                out[i as usize] = count;
                count += 1;
            } else {
                out[i as usize] = out[root as usize];
            }
        }
        (out, count as usize)
    }
}

// ---------------------------------------------------------------------------------------------
// The tree of squares

#[derive(Clone)]
struct Square {
    /// 0 is the whole; each level halves the side.
    level: u32,
    x: u32,
    y: u32,
    /// Edges that may run through it.
    edges: Vec<u32>,
    /// Whether its corner at the top left is in copper.
    inside: bool,
}

fn key(level: u32, x: u32, y: u32) -> u64 {
    ((level as u64) << 56) | ((x as u64) << 28) | y as u64
}

/// Makes the mesh of one layer, a piece of work at a time.
pub(crate) struct Mesher {
    origin: [f64; 2],
    edges: Vec<Edge>,
    contacts: Vec<Contact>,
    /// Contact shapes by place: `(contact, shape)`.
    shapes: Vec<(u32, u32)>,
    near: Grid,
    turns: Vec<Turn>,
    near_turns: Grid,
    sizes: Sizes,
    /// Side of the whole in quarter nanometres, and its deepest level.
    whole: i64,
    deepest: u32,
    waiting: Vec<Square>,
    squares: Vec<Square>,
    index: Map<u32>,
    stage: Stage,
    /// Per side of a triangle: the elements on it, in order from its first end.
    sides: Map<Vec<(u32, [u8; 2])>>,
    union: Union,
    pub mesh: Mesh,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Divide,
    Balance(u32),
    Cut(usize),
    Done,
}

impl Mesher {
    pub fn new(copper: &[Piece], contacts: Vec<Contact>, turns: Vec<Turn>, sizes: Sizes) -> Mesher {
        let (mut lo, mut hi) = ([i64::MAX; 2], [i64::MIN; 2]);
        for p in copper.iter().flat_map(|c| &c.outline) {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        if copper.is_empty() {
            (lo, hi) = ([0; 2], [0; 2]);
        }
        // Squares of whole, even numbers of nanometres: their centres are whole then, too.
        let least = ((sizes.least * 5e5).round() as i64).max(1) * 2;
        let lo = lo.map(|v| v - least / 2);
        let mut deepest = 0;
        while (least << deepest) < (hi[0] - lo[0]).max(hi[1] - lo[1]) + least {
            deepest += 1;
        }
        let mut edges = Vec::new();
        for ring in copper.iter().flat_map(Piece::rings) {
            let first = edges.len() as u32;
            // Half and a quarter of a nanometre off the grid of the squares.
            let at = |p: Point| [(p[0] - lo[0]) * 4 + 2, (p[1] - lo[1]) * 4 + 1];
            for i in 0..ring.len() {
                let next = if i + 1 < ring.len() { first + i as u32 + 1 } else { first };
                edges.push(Edge { a: at(ring[i]), b: at(ring[(i + 1) % ring.len()]), next });
            }
        }
        let shapes: Vec<(u32, u32)> = contacts.iter().enumerate().flat_map(|(c, k)| (0..k.shapes.len()).map(move |s| (c as u32, s as u32))).collect();
        let boxes: Vec<[f64; 4]> = shapes.iter().map(|&(c, s)| contacts[c as usize].shapes[s as usize].bbox()).collect();
        let whole = Square { level: 0, x: 0, y: 0, edges: (0..edges.len() as u32).collect(), inside: false };
        Mesher {
            origin: lo.map(|v| v as f64 / 1e6),
            waiting: if edges.is_empty() { Vec::new() } else { vec![whole] },
            edges,
            contacts,
            shapes,
            near: Grid::new(&boxes, 1e-6),
            near_turns: Grid::new(&turns.iter().map(|t| Shape::circle(t.at[0], t.at[1], t.width * 0.6).bbox()).collect::<Vec<_>>(), 0.0),
            turns,
            sizes,
            whole: (least << deepest) * 4,
            deepest,
            squares: Vec::new(),
            index: Map::default(),
            stage: Stage::Divide,
            sides: Map::default(),
            union: Union::new(0),
            mesh: Mesh::default(),
        }
    }

    fn mm(&self, p: Point) -> [f64; 2] {
        [self.origin[0] + p[0] as f64 / Q, self.origin[1] + p[1] as f64 / Q]
    }

    fn side_of(&self, s: &Square) -> i64 {
        self.whole >> s.level
    }

    fn corner(&self, s: &Square) -> Point {
        let a = self.side_of(s);
        [s.x as i64 * a, s.y as i64 * a]
    }

    /// Whether a square has to be divided further.
    fn too_large(&self, s: &Square) -> bool {
        if s.level >= self.deepest {
            return false;
        }
        let size = self.side_of(s) as f64 / Q;
        if size > self.sizes.open * 1.001 || (!s.edges.is_empty() && size > self.sizes.edge * 1.001) {
            return true;
        }
        let lo = self.mm(self.corner(s));
        let area = [lo[0], lo[1], lo[0] + size, lo[1] + size];
        let square = Shape { pts: vec![lo, [area[2], lo[1]], [area[2], area[3]], [lo[0], area[3]]], r: 0.0 };
        let mut large = false;
        // Only what the flow has to go around matters: nothing turns in the middle of a plane.
        if !s.edges.is_empty() {
            self.near_turns.query(area, |i| large = large || size > self.turns[i].width * self.sizes.turn * 1.001);
        }
        self.near.query(area, |i| {
            let (c, k) = self.shapes[i];
            let contact = &self.contacts[c as usize];
            large = large || (size > contact.width * self.sizes.contact * 1.001 && electura_core::geom::clearance(&square, &contact.shapes[k as usize]) <= 0.0);
        });
        large
    }

    /// The quarters of a square that have copper in them.
    fn divide(&self, s: &Square, mut found: impl FnMut(Square)) {
        let (at, half) = (self.corner(s), self.side_of(s) / 2);
        let point = |i: i64, j: i64| [at[0] + i * half, at[1] + j * half];
        let odd = |a: Point, b: Point| s.edges.iter().filter(|&&e| crosses(&self.edges[e as usize], a, b)).count() % 2 == 1;
        let right = s.inside != odd(point(0, 0), point(1, 0));
        let below = s.inside != odd(point(0, 0), point(0, 1));
        let middle = right != odd(point(1, 0), point(1, 1));
        for (i, j, inside) in [(0, 0, s.inside), (1, 0, right), (0, 1, below), (1, 1, middle)] {
            let (lo, hi) = (point(i, j), point(i + 1, j + 1));
            let through = |e: &Edge| {
                if e.a[0].max(e.b[0]) < lo[0] || e.a[0].min(e.b[0]) > hi[0] || e.a[1].max(e.b[1]) < lo[1] || e.a[1].min(e.b[1]) > hi[1] {
                    return false;
                }
                let first = side(e.a, e.b, lo);
                [[hi[0], lo[1]], hi, [lo[0], hi[1]]].iter().any(|&c| side(e.a, e.b, c) != first)
            };
            let edges: Vec<u32> = s.edges.iter().copied().filter(|&e| through(&self.edges[e as usize])).collect();
            if inside || !edges.is_empty() {
                found(Square { level: s.level + 1, x: s.x * 2 + i as u32, y: s.y * 2 + j as u32, edges, inside });
            }
        }
    }

    fn keep(&mut self, s: Square) {
        self.index.insert(key(s.level, s.x, s.y), self.squares.len() as u32);
        self.squares.push(s);
    }

    /// Do a piece of the work. Returns how far it is, from 0 to 1; 1 only when it is done.
    pub fn step(&mut self) -> f64 {
        match self.stage {
            Stage::Divide => {
                for _ in 0..200 {
                    let Some(s) = self.waiting.pop() else {
                        self.stage = Stage::Balance(self.deepest);
                        break;
                    };
                    if self.too_large(&s) {
                        let mut quarters = Vec::with_capacity(4);
                        self.divide(&s, |q| quarters.push(q));
                        // Taken from the end: this keeps what is close together close in the list.
                        self.waiting.extend(quarters.into_iter().rev());
                    } else {
                        self.keep(s);
                    }
                }
                0.0
            }
            Stage::Balance(level) => {
                self.balance(level);
                self.stage = if level > 1 {
                    Stage::Balance(level - 1)
                } else {
                    // Divided ones are left out, and what is near comes together again.
                    let old = std::mem::take(&mut self.squares);
                    self.index.clear();
                    let deepest = self.deepest;
                    let mut old: Vec<Square> = old.into_iter().filter(|s| s.level != u32::MAX).collect();
                    old.sort_by_cached_key(|s| spread((s.x as u64) << (deepest - s.level)) | (spread((s.y as u64) << (deepest - s.level)) << 1));
                    old.into_iter().for_each(|s| self.keep(s));
                    Stage::Cut(0)
                };
                0.3
            }
            Stage::Cut(from) => {
                let to = (from + 100).min(self.squares.len());
                for i in from..to {
                    self.cut(i);
                }
                self.stage = Stage::Cut(to);
                if to == self.squares.len() {
                    self.finish();
                    self.stage = Stage::Done;
                    return 1.0;
                }
                0.3 + 0.69 * to as f64 / self.squares.len() as f64
            }
            Stage::Done => 1.0,
        }
    }

    fn at(&self, level: u32, x: u32, y: u32) -> Option<u32> {
        self.index.get(&key(level, x, y)).copied()
    }

    /// Divide what lies next to a square of this level and is more than twice as large.
    fn balance(&mut self, level: u32) {
        for i in 0..self.squares.len() {
            let (x, y) = (self.squares[i].x as i64, self.squares[i].y as i64);
            if self.squares[i].level != level {
                continue;
            }
            for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if nx < 0 || ny < 0 || nx >= 1 << level || ny >= 1 << level {
                    continue;
                }
                // From the coarsest that would do, one division after the other.
                while let Some(large) = (2..=level).find_map(|up| self.at(level - up, nx as u32 >> up, ny as u32 >> up)) {
                    let s = self.squares[large as usize].clone();
                    self.index.remove(&key(s.level, s.x, s.y));
                    self.squares[large as usize].level = u32::MAX;
                    let mut quarters = Vec::with_capacity(4);
                    self.divide(&s, |q| quarters.push(q));
                    quarters.into_iter().for_each(|q| self.keep(q));
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Triangles

    fn cut(&mut self, i: usize) {
        let s = &self.squares[i];
        let (level, x, y) = (s.level, s.x, s.y);
        let (o, half) = (self.corner(s), self.side_of(s) / 2);
        // The points around the square, with the middle of a side where smaller squares meet it.
        let mut around: Vec<Point> = Vec::with_capacity(8);
        let finer = |a: (i64, i64), b: (i64, i64)| {
            [a, b].iter().any(|&(x, y)| x >= 0 && y >= 0 && x < 2 << level && y < 2 << level && self.at(level + 1, x as u32, y as u32).is_some())
        };
        let (fx, fy) = (x as i64 * 2, y as i64 * 2);
        let point = |i: i64, j: i64| [o[0] + i * half, o[1] + j * half];
        for (corner, middle, a, b) in [
            (point(0, 0), point(1, 0), (fx, fy - 1), (fx + 1, fy - 1)),
            (point(2, 0), point(2, 1), (fx + 2, fy), (fx + 2, fy + 1)),
            (point(2, 2), point(1, 2), (fx, fy + 2), (fx + 1, fy + 2)),
            (point(0, 2), point(0, 1), (fx - 1, fy), (fx - 1, fy + 1)),
        ] {
            around.push(corner);
            if finer(a, b) {
                around.push(middle);
            }
        }
        let centre = point(1, 1);
        let list = std::mem::take(&mut self.squares[i].edges);
        let inside = self.squares[i].inside;
        let n = around.len();
        // Where the boundary crosses the sides of the fan, in order from the lower end of each.
        let cuts = |a: Point, b: Point| -> Vec<(f64, u32)> {
            let (a, b) = (a.min(b), a.max(b));
            let mut out: Vec<(f64, u32)> = list.iter().filter(|&&e| crosses(&self.edges[e as usize], a, b)).map(|&e| (crossing(&self.edges[e as usize], a, b), e)).collect();
            out.sort_by(|p, q| p.0.total_cmp(&q.0).then(p.1.cmp(&q.1)));
            out
        };
        let rim: Vec<Vec<(f64, u32)>> = (0..n).map(|k| cuts(around[k], around[(k + 1) % n])).collect();
        let spokes: Vec<Vec<(f64, u32)>> = (0..n).map(|k| cuts(around[k], centre)).collect();
        // Whether the points around are in copper, one after the other.
        let mut wet = vec![inside; n + 1];
        for k in 1..n {
            wet[k] = wet[k - 1] != (rim[k - 1].len() % 2 == 1);
        }
        wet[n] = wet[0] != (spokes[0].len() % 2 == 1);
        // Pieces on the spokes, which only this square knows.
        let mut first: Vec<Vec<(u32, [u8; 2])>> = vec![Vec::new(); n];
        for k in 0..n {
            let l = (k + 1) % n;
            let triangle = Triangle { at: [around[k], around[l], centre], wet: [wet[k], wet[l], wet[n]], cuts: [&rim[k], &spokes[l], &spokes[k]] };
            let pieces = if list.is_empty() {
                if inside { triangle.full(self) } else { Pieces::default() }
            } else {
                triangle.pieces(self, &list)
            };
            let base = self.mesh.elements.len() as u32;
            for p in &pieces.areas {
                self.mesh.elements.push(Element { at: triangle.at.map(|p| self.mm(p)), area: p.0, centre: p.1 });
                for _ in 0..3 {
                    self.union.add();
                }
            }
            self.find_contacts(base);
            for (e, on) in pieces.on.iter().enumerate() {
                // Which corners of the triangle the side runs between, the lower one first.
                let (a, b) = (e, (e + 1) % 3);
                let ends = if triangle.at[a] <= triangle.at[b] { [a as u8, b as u8] } else { [b as u8, a as u8] };
                let mine: Vec<(u32, [u8; 2])> = on.iter().map(|&p| (base + p, ends)).collect();
                match e {
                    0 => {
                        let (lo, hi) = (around[k].min(around[l]), around[k].max(around[l]));
                        let unit = self.whole >> self.deepest >> 1;
                        let across = (hi[0] > lo[0]) as u64;
                        let place = (across << 60) | (((lo[0] / unit) as u64) << 30) | (lo[1] / unit) as u64;
                        // A side of another length starts at the same point only where nothing meets.
                        match self.sides.remove(&place) {
                            Some(other) => self.join(&mine, &other),
                            None => drop(self.sides.insert(place, mine)),
                        }
                    }
                    1 if l == 0 => {
                        let other = std::mem::take(&mut first[0]);
                        self.join(&mine, &other);
                    }
                    1 => first[l] = mine,
                    _ if k == 0 => first[0] = mine,
                    _ => {
                        let other = std::mem::take(&mut first[k]);
                        self.join(&mine, &other);
                    }
                }
            }
        }
    }

    /// The same copper on both sides of a line.
    fn join(&mut self, a: &[(u32, [u8; 2])], b: &[(u32, [u8; 2])]) {
        debug_assert_eq!(a.len(), b.len());
        for ((i, p), (j, q)) in a.iter().zip(b) {
            for k in 0..2 {
                self.union.join(i * 3 + p[k] as u32, j * 3 + q[k] as u32);
            }
        }
    }

    /// Which contacts the elements from `base` on lie under: the triangle is sampled.
    fn find_contacts(&mut self, base: u32) {
        let count = self.mesh.elements.len() as u32 - base;
        if count == 0 {
            return;
        }
        let at = self.mesh.elements[base as usize].at;
        let area = [
            at[0][0].min(at[1][0]).min(at[2][0]),
            at[0][1].min(at[1][1]).min(at[2][1]),
            at[0][0].max(at[1][0]).max(at[2][0]),
            at[0][1].max(at[1][1]).max(at[2][1]),
        ];
        let mut hits: Vec<(u32, u32)> = Vec::new();
        self.near.query(area, |i| hits.push(self.shapes[i]));
        if hits.is_empty() {
            return;
        }
        hits.sort_unstable();
        const N: usize = 6;
        let mut contacts: Vec<(u32, usize)> = Vec::new();
        for i in 0..2 * N * N {
            // The centres of the small triangles that N lines each way cut it into.
            let (row, column) = (i / (2 * N), i % (2 * N));
            if column >= 2 * (N - row) - 1 {
                continue;
            }
            let third = if column % 2 == 0 { 1.0 / 3.0 } else { 2.0 / 3.0 };
            let (u, v) = ((row as f64 + third) / N as f64, ((column / 2) as f64 + third) / N as f64);
            let p = [0, 1].map(|k| at[0][k] + u * (at[1][k] - at[0][k]) + v * (at[2][k] - at[0][k]));
            let mut last = u32::MAX;
            for &(c, s) in &hits {
                // Overlapping shapes of one contact count once.
                if c != last && point_shape_distance(p, &self.contacts[c as usize].shapes[s as usize]) <= 0.0 {
                    last = c;
                    match contacts.iter_mut().find(|x| x.0 == c) {
                        Some(x) => x.1 += 1,
                        None => contacts.push((c, 1)),
                    }
                }
            }
        }
        let twice = (at[1][0] - at[0][0]) * (at[2][1] - at[0][1]) - (at[1][1] - at[0][1]) * (at[2][0] - at[0][0]);
        for (c, samples) in contacts {
            let covered = twice / 2.0 * samples as f64 / (N * N) as f64;
            let under = |e: &u32| self.contacts[c as usize].shapes.iter().map(|s| point_shape_distance(self.mesh.elements[*e as usize].centre, s)).fold(f64::INFINITY, f64::min);
            // Of several pieces of copper it is the one that is under the contact, or closest to it.
            let Some(element) = (base..base + count).min_by(|a, b| under(a).total_cmp(&under(b))) else { continue };
            self.mesh.touches.push(Touch { element, contact: self.contacts[c as usize].id as u32, area: covered.min(self.mesh.elements[element as usize].area) });
        }
    }

    fn finish(&mut self) {
        (self.mesh.nodes, self.mesh.node_count) = self.union.numbers();
        self.sides = Map::default();
        self.squares = Vec::new();
        self.index = Map::default();
        self.union = Union::new(0);
        self.edges = Vec::new();
    }
}

/// The bits of a number with a gap after each.
fn spread(n: u64) -> u64 {
    let mut n = n & 0xffff_ffff;
    for (shift, mask) in [(16, 0x0000_ffff_0000_ffff), (8, 0x00ff_00ff_00ff_00ff), (4, 0x0f0f_0f0f_0f0f_0f0f), (2, 0x3333_3333_3333_3333), (1, 0x5555_5555_5555_5555)] {
        n = (n | (n << shift)) & mask;
    }
    n
}

struct Triangle<'a> {
    at: [Point; 3],
    /// Whether each corner is in copper.
    wet: [bool; 3],
    /// Crossings of the sides 0-1, 1-2 and 2-0, each from its lower end.
    cuts: [&'a [(f64, u32)]; 3],
}

/// The separate pieces of copper in a triangle.
#[derive(Default)]
struct Pieces {
    /// Area in square millimetres and centre.
    areas: Vec<(f64, [f64; 2])>,
    /// Per side: the piece of every stretch of copper on it, from its lower end.
    on: [Vec<u32>; 3],
}

impl Triangle<'_> {
    fn full(&self, m: &Mesher) -> Pieces {
        let [a, b, c] = self.at.map(|p| m.mm(p));
        let twice = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        Pieces { areas: vec![(twice / 2.0, [0, 1].map(|k| (a[k] + b[k] + c[k]) / 3.0))], on: [vec![0], vec![0], vec![0]] }
    }

    fn holds(&self, p: Point) -> bool {
        (0..3).all(|k| side(self.at[k], self.at[(k + 1) % 3], p))
    }

    /// The pieces are found by going along what bounds them: stretches of copper on the sides, and
    /// chains of the copper's own boundary between them.
    fn pieces(&self, m: &Mesher, list: &[u32]) -> Pieces {
        let o = self.at[0];
        let place = |p: Point| [(p[0] - o[0]) as f64 / Q, (p[1] - o[1]) as f64 / Q];
        let ends = |k: usize| {
            let (a, b) = (self.at[k], self.at[(k + 1) % 3]);
            (a.min(b), a.max(b), a <= b)
        };
        let on_side = |k: usize, t: f64| {
            let (lo, hi, _) = ends(k);
            let (lo, hi) = (place(lo), place(hi));
            [lo[0] + t * (hi[0] - lo[0]), lo[1] + t * (hi[1] - lo[1])]
        };
        // Edges with a part in the triangle, and where they enter and leave it.
        struct Part {
            edge: u32,
            from: Option<[f64; 2]>,
            to: Option<[f64; 2]>,
        }
        let mut parts: Vec<Part> = Vec::new();
        for &e in list {
            let edge = &m.edges[e as usize];
            let (from, to) = (self.holds(edge.a), self.holds(edge.b));
            let mut hits: Vec<[f64; 2]> = Vec::new();
            for (k, cuts) in self.cuts.iter().enumerate() {
                hits.extend(cuts.iter().filter(|c| c.1 == e).map(|c| on_side(k, c.0)));
            }
            if !from && !to && hits.is_empty() {
                continue;
            }
            // In the direction of the edge.
            let along = |p: &[f64; 2]| p[0] * (edge.b[0] - edge.a[0]) as f64 + p[1] * (edge.b[1] - edge.a[1]) as f64;
            hits.sort_by(|p, q| along(p).total_cmp(&along(q)));
            let mut hits = hits.into_iter();
            let from = if from { Some(place(edge.a)) } else { hits.next() };
            let to = if to { Some(place(edge.b)) } else { hits.next() };
            parts.push(Part { edge: e, from, to });
        }
        let mut union = Union::new(parts.len());
        let part_of = |e: u32| parts.binary_search_by_key(&e, |p| p.edge).ok();
        for (i, p) in parts.iter().enumerate() {
            let edge = &m.edges[p.edge as usize];
            if self.holds(edge.b) {
                if let Some(j) = part_of(edge.next) {
                    union.join(i as u32, j as u32);
                }
            }
        }
        // Stretches of copper on the sides.
        struct Stretch {
            side: usize,
            from: f64,
            to: f64,
            id: u32,
        }
        let mut stretches: Vec<Stretch> = Vec::new();
        // Per corner of the triangle: the stretch that ends at it on either side.
        let mut corner: [[Option<u32>; 2]; 3] = [[None; 2]; 3];
        for k in 0..3 {
            let (_, _, forward) = ends(k);
            let (low, high) = if forward { (k, (k + 1) % 3) } else { ((k + 1) % 3, k) };
            let mut wet = self.wet[low];
            let mut from = 0.0;
            let mut before: Option<u32> = None;
            for i in 0..=self.cuts[k].len() {
                let cut = self.cuts[k].get(i);
                let to = cut.map_or(1.0, |c| c.0);
                if wet {
                    let id = union.add();
                    stretches.push(Stretch { side: k, from, to, id });
                    for e in [before, cut.map(|c| c.1)].into_iter().flatten() {
                        if let Some(j) = part_of(e) {
                            union.join(id, j as u32);
                        }
                    }
                    if i == 0 {
                        corner[low][(low != k) as usize] = Some(id);
                    }
                    if i == self.cuts[k].len() {
                        corner[high][(high != k) as usize] = Some(id);
                    }
                }
                (from, before, wet) = (to, cut.map(|c| c.1), !wet);
            }
        }
        for pair in corner {
            if let [Some(a), Some(b)] = pair {
                union.join(a, b);
            }
        }
        // The area each of them encloses, and its first moments.
        let (number, count) = union.numbers();
        let mut sums = vec![[0.0f64; 3]; count];
        let mut on_rim = vec![false; count];
        let mut line = |set: u32, a: [f64; 2], b: [f64; 2]| {
            let c = a[0] * b[1] - a[1] * b[0];
            let s = &mut sums[set as usize];
            s[0] += c / 2.0;
            s[1] += c * (a[0] + b[0]) / 6.0;
            s[2] += c * (a[1] + b[1]) / 6.0;
        };
        for (i, p) in parts.iter().enumerate() {
            if let (Some(a), Some(b)) = (p.from, p.to) {
                line(number[i], a, b);
            }
        }
        for s in &stretches {
            let (a, b) = (on_side(s.side, s.from), on_side(s.side, s.to));
            let (a, b) = if ends(s.side).2 { (a, b) } else { (b, a) };
            line(number[s.id as usize], a, b);
            on_rim[number[s.id as usize] as usize] = true;
        }
        // Closed rings inside the triangle: an island is a piece of its own, a hole is taken from
        // the piece around it. Squares are small where the boundary runs, so holes this small in a
        // triangle with several pieces are as good as never there; the largest one gets them then.
        let largest = (0..count).filter(|&i| on_rim[i]).max_by(|&a, &b| sums[a][0].total_cmp(&sums[b][0]).then(b.cmp(&a)));
        for i in 0..count {
            if let (false, Some(l), true) = (on_rim[i], largest, sums[i][0] < 0.0) {
                (0..3).for_each(|k| sums[l][k] += sums[i][k]);
            }
        }
        let least = 1e-12;
        let mut out = Pieces::default();
        let mut name = vec![u32::MAX; count];
        for i in 0..count {
            if on_rim[i] || sums[i][0] > least {
                name[i] = out.areas.len() as u32;
                // Rounding can leave a sliver with no area at all; it still connects.
                let area = sums[i][0].max(least);
                let centre = if sums[i][0] > least { [sums[i][1] / area, sums[i][2] / area] } else { place(self.at[2]) };
                let o = m.mm(o);
                out.areas.push((area, [o[0] + centre[0], o[1] + centre[1]]));
            }
        }
        for s in &stretches {
            out.on[s.side].push(name[number[s.id as usize] as usize]);
        }
        out
    }
}
