//! Boolean operations and offsets on polygons with holes: what the pouring of zones is made of.
//!
//! Coordinates are whole nanometres ([`Point`]), so that every decision is exact. A [`Scene`]
//! collects closed rings in two groups. [`Scene::combine`] cuts all edges where they meet, finds how
//! often each group goes around every face of the resulting drawing, and returns the boundary of the
//! faces the caller wants to keep: that is every boolean operation in one step, whatever the number
//! of rings.
//!
//! A ring counts +1 for what it encloses when it runs clockwise on screen (positive
//! [`area2`]) and -1 the other way round, so a hole is a ring in the other direction. Coordinates
//! have to stay within ±[`LIMIT`].

/// Whole nanometres.
pub type Point = [i64; 2];

/// Nanometres per millimetre.
pub const NM: f64 = 1e6;

/// The largest coordinate: one metre. It keeps products of two distances within 64 bits.
pub const LIMIT: i64 = 1_000_000_000;

/// How far a chain of short lines may stray from the arc it stands for, in nanometres.
const ARC_ERROR: f64 = 5_000.0;

/// One connected piece: a clockwise outline and the counter-clockwise holes in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub outline: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
}

impl Piece {
    pub fn rings(&self) -> impl Iterator<Item = &Vec<Point>> {
        std::iter::once(&self.outline).chain(&self.holes)
    }

    /// Twice the area, the holes taken off.
    pub fn area2(&self) -> i128 {
        self.rings().map(|r| area2(r)).sum()
    }
}

pub fn to_nm(p: [f64; 2]) -> Point {
    let c = |v: f64| ((v * NM).round() as i64).clamp(-LIMIT, LIMIT);
    [c(p[0]), c(p[1])]
}

pub fn to_mm(p: Point) -> [f64; 2] {
    [p[0] as f64 / NM, p[1] as f64 / NM]
}

/// Twice the signed area of a ring; positive when it runs clockwise on screen (y down).
pub fn area2(ring: &[Point]) -> i128 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            a[0] as i128 * b[1] as i128 - a[1] as i128 * b[0] as i128
        })
        .sum()
}

fn cross(o: Point, a: Point, b: Point) -> i64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

// ---------------------------------------------------------------------------------------------
// Rings for grown shapes

/// The angle between two points of a chain that stands for an arc of radius `r`.
fn arc_step(r: f64) -> f64 {
    2.0 * (1.0 - (ARC_ERROR / r.max(1.0)).min(0.5)).acos()
}

/// Points of an arc around `c` from angle `a` through `sweep` (either sign), the ends left out.
/// `outside`: the chain encloses the arc instead of cutting its corners.
fn arc(out: &mut Vec<Point>, c: [f64; 2], r: f64, a: f64, sweep: f64, outside: bool) {
    let n = (sweep.abs() / arc_step(r)).ceil().max(1.0) as usize;
    let step = sweep / n as f64;
    let (r, first, count) = if outside { (r / (step / 2.0).cos(), 0.5, n) } else { (r, 1.0, n - 1) };
    for k in 0..count {
        let (s, co) = (a + step * (k as f64 + first)).sin_cos();
        out.push([(c[0] + r * co).round() as i64, (c[1] + r * s).round() as i64]);
    }
}

/// The ring around `ring` at distance `delta` (nanometres; negative: inside it). Where the ring is
/// narrower than twice the distance the result overlaps itself; the winding count sorts that out.
/// Works for a hole as well: `delta` always counts away from the copper.
fn offset_ring(ring: &[Point], delta: f64, outside: bool) -> Vec<Point> {
    let mut pts = ring.to_vec();
    pts.dedup();
    while pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
        pts.pop();
    }
    let n = pts.len();
    let mut out = Vec::with_capacity(n * 3);
    if n < 2 {
        return out;
    }
    // Unit normals, pointing away from the inside of a clockwise ring, and lengths.
    let normal: Vec<([f64; 2], f64)> = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let (dx, dy) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64);
            let len = (dx * dx + dy * dy).sqrt();
            ([dy / len, -dx / len], len)
        })
        .collect();
    let at = |p: Point, m: [f64; 2]| [(p[0] as f64 + m[0] * delta).round() as i64, (p[1] as f64 + m[1] * delta).round() as i64];
    for i in 0..n {
        let ((m1, len1), (m2, len2)) = (normal[(i + n - 1) % n], normal[i]);
        let p = pts[i];
        let sin = m1[0] * m2[1] - m1[1] * m2[0];
        let cos = m1[0] * m2[0] + m1[1] * m2[1];
        if sin * delta < 0.0 && cos > 0.0 {
            // An inner corner between sides that are long enough: the shifted sides meet here.
            let back = delta.abs() * sin.abs() / (1.0 + cos);
            if back * 2.0 < len1 && back * 2.0 < len2 {
                out.push(at(p, [(m1[0] + m2[0]) / (1.0 + cos), (m1[1] + m2[1]) / (1.0 + cos)]));
                continue;
            }
        }
        if sin * delta >= 0.0 && cos > 0.9 {
            // A slight outer corner, as in a chain that stands for an arc: one point is enough, where
            // the shifted sides meet or on the arc around the corner.
            let half = ((1.0 + cos) / 2.0).sqrt();
            if delta.abs() * (1.0 / half - 1.0) <= ARC_ERROR / 2.0 {
                let k = if outside { 2.0 * half * half } else { 2.0 * half };
                out.push(at(p, [(m1[0] + m2[0]) / k, (m1[1] + m2[1]) / k]));
                continue;
            }
        }
        out.push(at(p, m1));
        if sin * delta < 0.0 {
            // An inner corner: by way of the corner itself, which leaves only loops that count
            // for nothing.
            out.push(p);
        } else {
            let sweep = sin.atan2(cos).abs() * delta.signum();
            if sweep.abs() > 1e-3 {
                let start = (m1[1] * delta).atan2(m1[0] * delta);
                arc(&mut out, [p[0] as f64, p[1] as f64], delta.abs(), start, sweep, outside);
            }
        }
        out.push(at(p, m2));
    }
    out.dedup();
    out
}

/// The ring around a convex figure (one point, a segment or a polygon, in millimetres) grown by
/// `r` millimetres. The arcs are never inside the true ones.
pub fn grown(figure: &[[f64; 2]], r: f64) -> Vec<Point> {
    let mut pts: Vec<Point> = figure.iter().map(|&p| to_nm(p)).collect();
    pts.dedup();
    while pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
        pts.pop();
    }
    let r = r.max(0.0) * NM;
    if pts.len() == 1 {
        let mut out = Vec::new();
        if r >= 1.0 {
            arc(&mut out, [pts[0][0] as f64, pts[0][1] as f64], r, 0.0, std::f64::consts::TAU, true);
        }
        return out;
    }
    if area2(&pts) < 0 {
        pts.reverse();
    }
    if r < 1.0 {
        return pts;
    }
    offset_ring(&pts, r, true)
}

/// The ring around a line of points grown by `r` millimetres: the area of [`grown`] for each of its
/// stretches together, without the round ends in between. It may cross itself, but goes around no
/// place the wrong way.
pub fn stroked(line: &[[f64; 2]], r: f64) -> Vec<Point> {
    let mut pts: Vec<Point> = line.iter().map(|&p| to_nm(p)).collect();
    pts.dedup();
    if pts.len() < 3 || r * NM < 1.0 {
        return grown(line, r);
    }
    let back: Vec<Point> = pts[1..pts.len() - 1].iter().rev().copied().collect();
    pts.extend(back);
    offset_ring(&pts, r * NM, true)
}

/// The area a ring encloses, whichever way it runs and even where it crosses itself.
pub fn filled(ring: &[[f64; 2]]) -> Vec<Piece> {
    let mut scene = Scene::default();
    scene.add(0, &ring.iter().map(|&p| to_nm(p)).collect::<Vec<Point>>());
    scene.combine(|w| w[0] != 0)
}

/// Pieces grown by `delta` nanometres. `outside` says on which side of a true arc its chain of
/// lines runs.
pub fn offset(pieces: &[Piece], delta: f64, outside: bool) -> Vec<Piece> {
    let mut scene = Scene::default();
    for ring in pieces.iter().flat_map(Piece::rings) {
        scene.add(0, &offset_ring(ring, delta, outside));
    }
    scene.combine(|w| w[0] > 0)
}

// ---------------------------------------------------------------------------------------------
// The scene

/// How often each of the two groups goes around a point.
pub type Winding = [i32; 2];

#[derive(Clone, Copy)]
struct Edge {
    /// `a` comes before `b`, by x and then by y.
    a: Point,
    b: Point,
    /// What the winding gains when the edge is crossed from its right to its left, seen with y up.
    w: Winding,
    /// Not compared with every other edge yet.
    new: bool,
}

#[derive(Default)]
pub struct Scene {
    edges: Vec<Edge>,
}

impl Scene {
    pub fn add(&mut self, group: usize, ring: &[Point]) {
        self.add_weighted(group, ring, 1);
    }

    /// Add a ring that counts `weight` times.
    pub fn add_weighted(&mut self, group: usize, ring: &[Point], weight: i32) {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let mut w = [0; 2];
            if a < b {
                w[group] = weight;
                self.edges.push(Edge { a, b, w, new: true });
            } else if b < a {
                w[group] = -weight;
                self.edges.push(Edge { a: b, b: a, w, new: true });
            }
        }
    }

    pub fn add_piece(&mut self, group: usize, piece: &Piece) {
        for ring in piece.rings() {
            self.add(group, ring);
        }
    }

    /// The part of the plane where `keep` says yes, as separate pieces. `keep` must say no far
    /// away from everything.
    pub fn combine(mut self, keep: impl Fn(Winding) -> bool) -> Vec<Piece> {
        // Rounding a crossing to a whole nanometre moves the edges a little, which can make a new
        // crossing right next to it; a few rounds settle that.
        for _ in 0..12 {
            if !split(&mut self.edges) {
                break;
            }
        }
        merge(&mut self.edges);
        Graph::new(self.edges).pieces(keep)
    }
}

/// Cells over the edges: each edge is listed in the cells it runs through.
struct Cells {
    lo: Point,
    cell: i64,
    nx: i64,
    ny: i64,
    starts: Vec<u32>,
    items: Vec<u32>,
}

impl Cells {
    /// Cells for the edges that `pick` chooses.
    fn new(edges: &[Edge], pick: impl Fn(&Edge) -> bool) -> Cells {
        let mut lo = [i64::MAX; 2];
        let mut hi = [i64::MIN; 2];
        let mut count = 0;
        for e in edges.iter().filter(|e| pick(e)) {
            count += 1;
            for p in [e.a, e.b] {
                lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                hi = [hi[0].max(p[0]), hi[1].max(p[1])];
            }
        }
        let (w, h) = ((hi[0] - lo[0] + 1) as f64, (hi[1] - lo[1] + 1) as f64);
        let cell = ((w * h / count.max(1) as f64).sqrt()).max(w.max(h) / 1024.0).max(16.0) as i64;
        let (nx, ny) = ((hi[0] - lo[0]) / cell + 1, (hi[1] - lo[1]) / cell + 1);
        let mut cells = Cells { lo, cell, nx, ny, starts: vec![0u32; (nx * ny) as usize + 1], items: Vec::new() };
        let mut starts = std::mem::take(&mut cells.starts);
        for e in edges.iter().filter(|e| pick(e)) {
            cells.visit(e, |c| starts[c + 1] += 1);
        }
        for c in 0..starts.len() - 1 {
            starts[c + 1] += starts[c];
        }
        let mut next = starts.clone();
        let mut items = vec![0u32; starts[starts.len() - 1] as usize];
        for (i, e) in edges.iter().enumerate().filter(|(_, e)| pick(e)) {
            cells.visit(e, |c| {
                items[next[c] as usize] = i as u32;
                next[c] += 1;
            });
        }
        (cells.starts, cells.items) = (starts, items);
        cells
    }

    /// Call `f` for every cell the edge runs through.
    fn visit(&self, e: &Edge, mut f: impl FnMut(usize)) {
        let (lo, cell) = (self.lo, self.cell);
        let (c1, c2) = (((e.a[0] - lo[0]).max(0)) / cell, ((e.b[0] - lo[0]) / cell).min(self.nx - 1));
        if e.b[0] < lo[0] {
            return;
        }
        let whole = (e.a[0] - lo[0]).div_euclid(cell) == (e.b[0] - lo[0]).div_euclid(cell);
        let slope = if e.b[0] > e.a[0] { (e.b[1] - e.a[1]) as f64 / (e.b[0] - e.a[0]) as f64 } else { 0.0 };
        let (ymin, ymax) = (e.a[1].min(e.b[1]), e.a[1].max(e.b[1]));
        for cx in c1..=c2 {
            let (y1, y2) = if whole {
                (ymin, ymax)
            } else {
                let at = |x: i64| e.a[1] as f64 + slope * (x.clamp(e.a[0], e.b[0]) - e.a[0]) as f64;
                let (p, q) = (at(lo[0] + cx * cell), at(lo[0] + (cx + 1) * cell));
                // Room for the rounding, and for edges that pass within a nanometre.
                ((p.min(q) as i64 - 2).max(ymin), (p.max(q) as i64 + 2).min(ymax))
            };
            for cy in (y1 - lo[1]).div_euclid(cell).max(0)..=(y2 - lo[1]).div_euclid(cell).min(self.ny - 1) {
                f((cy * self.nx + cx) as usize);
            }
        }
    }
}

/// The box around an edge; [`LIMIT`] fits 32 bits.
struct Extent {
    x1: i32,
    x2: i32,
    y1: i32,
    y2: i32,
    edge: u32,
    new: bool,
}

impl Extent {
    fn meets(&self, o: &Extent) -> bool {
        o.x1 <= self.x2 && self.x1 <= o.x2 && o.y1 <= self.y2 && self.y1 <= o.y2
    }
}

/// Whether the edge passes through the pixel around `p` (so close that rounding puts it on it).
fn passes(e: &Edge, p: Point) -> bool {
    let (dx, dy) = (e.b[0] - e.a[0], e.b[1] - e.a[1]);
    if p[0] < e.a[0] || p[0] > e.b[0] || p[1] < e.a[1].min(e.b[1]) || p[1] > e.a[1].max(e.b[1]) || p == e.a || p == e.b {
        return false;
    }
    2 * cross(e.a, e.b, p).abs() <= dx.abs() + dy.abs()
}

/// Note where two edges cut each other.
fn cut(edges: &[Edge], i: u32, j: u32, cuts: &mut Vec<(u32, Point)>) {
    let (e, f) = (edges[i as usize], edges[j as usize]);
    let mut touch = false;
    for p in [f.a, f.b] {
        if passes(&e, p) {
            cuts.push((i, p));
            touch = true;
        }
    }
    for p in [e.a, e.b] {
        if passes(&f, p) {
            cuts.push((j, p));
            touch = true;
        }
    }
    if touch || e.a == f.a || e.a == f.b || e.b == f.a || e.b == f.b {
        return;
    }
    let (d1, d2) = (cross(f.a, f.b, e.a), cross(f.a, f.b, e.b));
    let (d3, d4) = (cross(e.a, e.b, f.a), cross(e.a, e.b, f.b));
    if (d1 > 0) != (d2 > 0) && (d3 > 0) != (d4 > 0) {
        let t = d1 as f64 / (d1 as f64 - d2 as f64);
        let x = [e.a[0] + ((e.b[0] - e.a[0]) as f64 * t).round() as i64, e.a[1] + ((e.b[1] - e.a[1]) as f64 * t).round() as i64];
        if x != e.a && x != e.b {
            cuts.push((i, x));
        }
        if x != f.a && x != f.b {
            cuts.push((j, x));
        }
    }
}

/// Cut edges where they cross or touch. Returns whether anything was cut.
fn split(edges: &mut Vec<Edge>) -> bool {
    if edges.is_empty() {
        return false;
    }
    // In order of x, so that a search among the edges of a cell can stop at the first one that
    // starts too far to the right.
    edges.sort_unstable_by_key(|e| key(e.a));
    let extent = |i: usize| {
        let e = &edges[i];
        Extent { x1: e.a[0] as i32, x2: e.b[0] as i32, y1: e.a[1].min(e.b[1]) as i32, y2: e.a[1].max(e.b[1]) as i32, edge: i as u32, new: e.new }
    };
    let mut cuts: Vec<(u32, Point)> = Vec::new();
    if edges.iter().filter(|e| e.new).count() * 8 < edges.len() {
        // Few new edges: only their cells, and every edge against what is in the cells it passes.
        let cells = Cells::new(edges, |e| e.new);
        for i in 0..edges.len() {
            let b = extent(i);
            cells.visit(&edges[i], |c| {
                for &j in &cells.items[cells.starts[c] as usize..cells.starts[c + 1] as usize] {
                    // Two new ones meet twice; once is enough.
                    let o = extent(j as usize);
                    if j as usize != i && !(b.new && j < i as u32) && b.meets(&o) {
                        cut(edges, i as u32, j, &mut cuts);
                    }
                }
            });
        }
    } else {
        let cells = Cells::new(edges, |_| true);
        let mut near: Vec<Extent> = Vec::new();
        for c in cells.starts.windows(2) {
            let list = &cells.items[c[0] as usize..c[1] as usize];
            if list.len() < 2 || !list.iter().any(|&i| edges[i as usize].new) {
                continue;
            }
            near.clear();
            near.extend(list.iter().map(|&i| extent(i as usize)));
            for (k, b) in near.iter().enumerate() {
                for o in &near[k + 1..] {
                    if o.x1 > b.x2 {
                        break;
                    }
                    if (b.new || o.new) && b.meets(o) {
                        cut(edges, b.edge, o.edge, &mut cuts);
                    }
                }
            }
        }
    }
    edges.iter_mut().for_each(|e| e.new = false);
    if cuts.is_empty() {
        return false;
    }
    // In order along each edge.
    let along = |&(i, p): &(u32, Point)| {
        let e = &edges[i as usize];
        (p[0] - e.a[0]) * (e.b[0] - e.a[0]) + (p[1] - e.a[1]) * (e.b[1] - e.a[1])
    };
    cuts.sort_unstable_by(|c, d| c.0.cmp(&d.0).then_with(|| along(c).cmp(&along(d))).then(c.1.cmp(&d.1)));
    cuts.dedup();
    let mut added = Vec::new();
    for group in cuts.chunk_by(|c, d| c.0 == d.0) {
        let e = edges[group[0].0 as usize];
        let mut pieces = Vec::with_capacity(group.len() + 1);
        let mut from = e.a;
        for p in group.iter().map(|c| c.1).chain([e.b]) {
            // A cut that is off the line by a rounding can turn a piece around.
            if from < p {
                pieces.push(Edge { a: from, b: p, w: e.w, new: true });
            } else if p < from {
                pieces.push(Edge { a: p, b: from, w: [-e.w[0], -e.w[1]], new: true });
            }
            from = p;
        }
        edges[group[0].0 as usize] = pieces[0];
        added.extend_from_slice(&pieces[1..]);
    }
    edges.extend(added);
    true
}

/// A point as one number that sorts like the point.
fn key(p: Point) -> u64 {
    (((p[0] + 2 * LIMIT) as u64) << 32) | (p[1] + 2 * LIMIT) as u64
}

/// One edge for all that lie on each other; those that cancel out leave.
fn merge(edges: &mut Vec<Edge>) {
    edges.sort_unstable_by_key(|e| (key(e.a), key(e.b)));
    let mut n: usize = 0;
    for i in 0..edges.len() {
        let e = edges[i];
        if n > 0 && edges[n - 1].a == e.a && edges[n - 1].b == e.b {
            edges[n - 1].w[0] += e.w[0];
            edges[n - 1].w[1] += e.w[1];
        } else {
            if n > 0 && edges[n - 1].w == [0, 0] {
                n -= 1;
            }
            edges[n] = e;
            n += 1;
        }
    }
    if n > 0 && edges[n - 1].w == [0, 0] {
        n -= 1;
    }
    edges.truncate(n);
}

/// The edges as a drawing without crossings. A dart is an edge seen from one of its ends: `2 * edge`
/// leaves `a`, `2 * edge + 1` leaves `b`.
struct Graph {
    edges: Vec<Edge>,
    /// Vertex each dart leaves.
    tail: Vec<u32>,
    /// Darts by vertex, each vertex's in order of their angle.
    fan: Vec<u32>,
    /// `fan[starts[v]..starts[v + 1]]` are the darts of vertex `v`.
    starts: Vec<u32>,
    /// Where each dart is in `fan`.
    place: Vec<u32>,
}

impl Graph {
    fn new(edges: Vec<Edge>) -> Graph {
        // Number the vertices by means of an open hash table.
        let size = (edges.len() * 4).next_power_of_two().max(16);
        let mut table: Vec<(u64, u32)> = vec![(u64::MAX, 0); size];
        let mut count = 0u32;
        let mut number = |p: Point| {
            let k = key(p);
            let mut at = (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize & (size - 1);
            while table[at].0 != k {
                if table[at].0 == u64::MAX {
                    table[at] = (k, count);
                    count += 1;
                    break;
                }
                at = (at + 1) & (size - 1);
            }
            table[at].1
        };
        let mut tail = Vec::with_capacity(edges.len() * 2);
        for e in &edges {
            tail.push(number(e.a));
            tail.push(number(e.b));
        }
        let mut starts = vec![0u32; count as usize + 1];
        for &v in &tail {
            starts[v as usize + 1] += 1;
        }
        for v in 0..count as usize {
            starts[v + 1] += starts[v];
        }
        let mut next = starts.clone();
        let mut fan = vec![0u32; tail.len()];
        for (d, &v) in tail.iter().enumerate() {
            fan[next[v as usize] as usize] = d as u32;
            next[v as usize] += 1;
        }
        let mut g = Graph { edges, tail, fan, starts, place: Vec::new() };
        let mut fan = std::mem::take(&mut g.fan);
        for v in 0..count as usize {
            // From just past straight down (y up) the long way round, so that everything that
            // leaves the leftmost vertex of a drawing comes first.
            fan[g.starts[v] as usize..g.starts[v + 1] as usize].sort_unstable_by(|&c, &d| {
                let (c, d) = (g.direction(c), g.direction(d));
                let half = |p: Point| !(p[0] > 0 || (p[0] == 0 && p[1] > 0));
                half(c).cmp(&half(d)).then_with(|| 0.cmp(&(c[0] * d[1] - c[1] * d[0])))
            });
        }
        g.place = vec![0; fan.len()];
        for (i, &d) in fan.iter().enumerate() {
            g.place[d as usize] = i as u32;
        }
        g.fan = fan;
        g
    }

    fn direction(&self, dart: u32) -> Point {
        let e = &self.edges[dart as usize / 2];
        let d = [e.b[0] - e.a[0], e.b[1] - e.a[1]];
        if dart & 1 == 0 {
            d
        } else {
            [-d[0], -d[1]]
        }
    }

    fn point(&self, dart: u32) -> Point {
        let e = &self.edges[dart as usize / 2];
        if dart & 1 == 0 {
            e.a
        } else {
            e.b
        }
    }

    /// The winding on the left (seen with y up) of every edge.
    fn windings(&self) -> Vec<Winding> {
        let rows = Rows::new(self.edges.iter().map(|e| (e.a, e.b)));
        let mut left: Vec<Winding> = vec![[0; 2]; self.edges.len()];
        let mut done = vec![false; self.starts.len() - 1];
        let mut stack: Vec<(u32, u32, Winding)> = Vec::new();
        // The edges are sorted, so the first one that is not done yet starts at the leftmost
        // vertex of its connected drawing.
        for i in 0..self.edges.len() {
            let v = self.tail[2 * i];
            if done[v as usize] {
                continue;
            }
            let p = self.edges[i].a;
            let mut around: Winding = [0; 2];
            rows.left_of(p, |j| {
                let e = &self.edges[j];
                let up = e.b[1] > e.a[1];
                for g in 0..2 {
                    around[g] += if up { -e.w[g] } else { e.w[g] };
                }
            });
            done[v as usize] = true;
            stack.push((v, self.starts[v as usize], around));
            while let Some((v, first, before)) = stack.pop() {
                // `before` is the winding just before dart `first` of the fan.
                let (from, to) = (self.starts[v as usize], self.starts[v as usize + 1]);
                let mut w = before;
                for k in (first..to).chain(from..first) {
                    let dart = self.fan[k as usize];
                    let e = &self.edges[dart as usize / 2];
                    let sign = if dart & 1 == 0 { 1 } else { -1 };
                    let after = [w[0] + sign * e.w[0], w[1] + sign * e.w[1]];
                    left[dart as usize / 2] = if dart & 1 == 0 { after } else { w };
                    let twin = dart ^ 1;
                    let u = self.tail[twin as usize];
                    if !done[u as usize] {
                        done[u as usize] = true;
                        // Seen from the other end, left and right change places.
                        stack.push((u, self.place[twin as usize], after));
                    }
                    w = after;
                }
            }
        }
        left
    }

    fn pieces(&self, keep: impl Fn(Winding) -> bool) -> Vec<Piece> {
        let left = self.windings();
        // The dart of each edge that has the wanted area on its left, if just one side is wanted.
        let bound: Vec<Option<u32>> = self
            .edges
            .iter()
            .zip(&left)
            .enumerate()
            .map(|(i, (e, l))| match (keep(*l), keep([l[0] - e.w[0], l[1] - e.w[1]])) {
                (true, false) => Some(2 * i as u32),
                (false, true) => Some(2 * i as u32 + 1),
                _ => None,
            })
            .collect();

        // Follow the boundary with the area on the left, turning into it as sharply as possible,
        // so that areas that only meet in a point stay apart. A ring that passes a vertex twice is
        // cut in two there.
        let mut used = vec![false; self.edges.len()];
        let mut on_path: Vec<u32> = vec![u32::MAX; self.starts.len() - 1];
        let mut outlines: Vec<Vec<Point>> = Vec::new();
        let mut holes: Vec<Vec<Point>> = Vec::new();
        for start in bound.iter().flatten() {
            if used[*start as usize / 2] {
                continue;
            }
            let mut path: Vec<u32> = Vec::new();
            let mut dart = *start;
            loop {
                let v = self.tail[dart as usize] as usize;
                if on_path[v] != u32::MAX {
                    let ring: Vec<Point> = path.drain(on_path[v] as usize..).map(|d| {
                        on_path[self.tail[d as usize] as usize] = u32::MAX;
                        self.point(d)
                    }).collect();
                    let ring = tidy(ring);
                    if ring.len() >= 3 {
                        if area2(&ring) > 0 { &mut outlines } else { &mut holes }.push(ring);
                    }
                }
                if used[dart as usize / 2] {
                    break;
                }
                used[dart as usize / 2] = true;
                on_path[v] = path.len() as u32;
                path.push(dart);
                let twin = dart ^ 1;
                let u = self.tail[twin as usize] as usize;
                let (from, to) = (self.starts[u], self.starts[u + 1]);
                let mut k = self.place[twin as usize];
                loop {
                    k = if k == from { to - 1 } else { k - 1 };
                    let d = self.fan[k as usize];
                    if bound[d as usize / 2] == Some(d) && (!used[d as usize / 2] || d == *start) {
                        dart = d;
                        break;
                    }
                    if d == twin {
                        // Cannot happen in a closed drawing; give up on the ring rather than hang.
                        dart = *start;
                        break;
                    }
                }
            }
            for d in path {
                on_path[self.tail[d as usize] as usize] = u32::MAX;
            }
        }
        nest(outlines, holes)
    }
}

/// Drop the points that lie on the line between their neighbours, give or take a rounding.
fn tidy(ring: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(ring.len());
    let straight = |a: Point, b: Point, c: Point| {
        let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
        let ahead = (b[0] - a[0]) * dx + (b[1] - a[1]) * dy;
        let len2 = dx * dx + dy * dy;
        ahead >= 0 && ahead <= len2 && (cross(a, b, c) as f64).powi(2) <= 2.25 * len2 as f64
    };
    for p in ring {
        while out.len() >= 2 && straight(out[out.len() - 2], out[out.len() - 1], p) {
            out.pop();
        }
        out.push(p);
    }
    while out.len() >= 3 && straight(out[out.len() - 2], out[out.len() - 1], out[0]) {
        out.pop();
    }
    while out.len() >= 3 && straight(out[out.len() - 1], out[0], out[1]) {
        out.remove(0);
    }
    out
}

/// Give every hole to the outline it lies in.
fn nest(outlines: Vec<Vec<Point>>, holes: Vec<Vec<Point>>) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = outlines.into_iter().map(|outline| Piece { outline, holes: Vec::new() }).collect();
    if holes.is_empty() {
        return pieces;
    }
    if pieces.len() == 1 {
        pieces[0].holes = holes;
        return pieces;
    }
    let sizes: Vec<i128> = pieces.iter().map(|p| area2(&p.outline)).collect();
    // Twice the coordinates, so that the middle of a hole's edge is a whole number too. No vertex
    // of an outline lies there.
    let double = |p: Point| [2 * p[0], 2 * p[1]];
    let mut owner = Vec::new();
    let mut lines = Vec::new();
    for (k, p) in pieces.iter().enumerate() {
        for i in 0..p.outline.len() {
            owner.push(k);
            lines.push((double(p.outline[i]), double(p.outline[(i + 1) % p.outline.len()])));
        }
    }
    let rows = Rows::new(lines.into_iter());
    let mut odd = vec![false; pieces.len()];
    for hole in holes {
        let middle = [hole[0][0] + hole[1][0], hole[0][1] + hole[1][1]];
        let mut hit: Vec<usize> = Vec::new();
        rows.left_of(middle, |j| {
            odd[owner[j]] ^= true;
            hit.push(owner[j]);
        });
        let home = hit.iter().copied().filter(|&k| odd[k]).min_by_key(|&k| sizes[k]);
        hit.iter().for_each(|&k| odd[k] = false);
        if let Some(k) = home {
            pieces[k].holes.push(hole);
        }
    }
    pieces
}

/// Tells in which of many pieces a point lies.
pub struct Inside {
    rows: Rows,
    owner: Vec<u32>,
}

impl Inside {
    pub fn new(pieces: &[Piece]) -> Inside {
        let mut owner = Vec::new();
        let mut lines = Vec::new();
        for (k, ring) in pieces.iter().enumerate().flat_map(|(k, p)| p.rings().map(move |r| (k, r))) {
            for i in 0..ring.len() {
                owner.push(k as u32);
                lines.push((ring[i], ring[(i + 1) % ring.len()]));
            }
        }
        Inside { rows: Rows::new(lines.into_iter()), owner }
    }

    /// The piece that has the point in its copper. Points on a boundary may count either way.
    pub fn piece_at(&self, p: Point) -> Option<usize> {
        // Pieces do not overlap, so at most one of them is crossed an odd number of times.
        let mut odd: Vec<u32> = Vec::new();
        self.rows.left_of(p, |j| match odd.iter().position(|&k| k == self.owner[j]) {
            Some(i) => drop(odd.swap_remove(i)),
            None => odd.push(self.owner[j]),
        });
        odd.first().map(|&k| k as usize)
    }
}

/// Edges by the horizontal strips they run through, to find what lies to the left of a point.
struct Rows {
    lines: Vec<(Point, Point)>,
    y0: i64,
    height: i64,
    starts: Vec<u32>,
    items: Vec<u32>,
}

impl Rows {
    fn new(lines: impl Iterator<Item = (Point, Point)>) -> Rows {
        let lines: Vec<(Point, Point)> = lines.collect();
        let (mut y0, mut y1) = (i64::MAX, i64::MIN);
        for (a, b) in &lines {
            y0 = y0.min(a[1]).min(b[1]);
            y1 = y1.max(a[1]).max(b[1]);
        }
        if lines.is_empty() {
            (y0, y1) = (0, 0);
        }
        let count = (lines.len() / 8).clamp(1, 2048) as i64;
        let height = (y1 - y0) / count + 1;
        let mut rows = Rows { lines, y0, height, starts: vec![0; count as usize + 1], items: Vec::new() };
        // Level lines are never crossed by a level ray.
        let span = |l: &(Point, Point)| (l.0[1] != l.1[1]).then(|| ((l.0[1].min(l.1[1]) - y0) / height, (l.0[1].max(l.1[1]) - y0) / height));
        for (a, b) in rows.lines.iter().filter_map(span) {
            for r in a..=b {
                rows.starts[r as usize + 1] += 1;
            }
        }
        for r in 0..count as usize {
            rows.starts[r + 1] += rows.starts[r];
        }
        let mut next = rows.starts.clone();
        rows.items = vec![0; rows.starts[count as usize] as usize];
        for (i, l) in rows.lines.iter().enumerate() {
            let Some((a, b)) = span(l) else { continue };
            for r in a..=b {
                rows.items[next[r as usize] as usize] = i as u32;
                next[r as usize] += 1;
            }
        }
        rows
    }

    /// Call `found` for every line that a level ray from `p` to the left crosses.
    fn left_of(&self, p: Point, mut found: impl FnMut(usize)) {
        if p[1] < self.y0 {
            return;
        }
        let r = ((p[1] - self.y0) / self.height) as usize;
        if r + 1 >= self.starts.len() {
            return;
        }
        for &i in &self.items[self.starts[r] as usize..self.starts[r + 1] as usize] {
            let (a, b) = self.lines[i as usize];
            if (a[1] > p[1]) == (b[1] > p[1]) || a[0].min(b[0]) > p[0] {
                continue;
            }
            // Left of `p`: `p` is on the right of the line as it goes up.
            let (lo, hi) = if a[1] < b[1] { (a, b) } else { (b, a) };
            let c = (hi[0] - lo[0]) as i128 * (p[1] - lo[1]) as i128 - (hi[1] - lo[1]) as i128 * (p[0] - lo[0]) as i128;
            if c < 0 {
                found(i as usize);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i64, y: i64, w: i64, h: i64) -> Vec<Point> {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    }

    fn total(pieces: &[Piece]) -> f64 {
        pieces.iter().map(|p| p.area2() as f64 / 2.0).sum()
    }

    fn boolean(a: &[Vec<Point>], b: &[Vec<Point>], keep: fn(Winding) -> bool) -> Vec<Piece> {
        let mut s = Scene::default();
        a.iter().for_each(|r| s.add(0, r));
        b.iter().for_each(|r| s.add(1, r));
        s.combine(keep)
    }

    const OR: fn(Winding) -> bool = |w| w[0] > 0 || w[1] > 0;
    const MINUS: fn(Winding) -> bool = |w| w[0] > 0 && w[1] <= 0;

    #[test]
    fn two_rectangles() {
        let (a, b) = (rect(0, 0, 100, 100), rect(50, 50, 100, 100));
        let union = boolean(std::slice::from_ref(&a), std::slice::from_ref(&b), OR);
        assert_eq!((union.len(), total(&union)), (1, 17_500.0));
        assert_eq!(union[0].outline.len(), 8);
        let cut = boolean(std::slice::from_ref(&a), std::slice::from_ref(&b), MINUS);
        assert_eq!((cut.len(), total(&cut)), (1, 7_500.0));
        let both = boolean(&[a], &[b], |w| w[0] > 0 && w[1] > 0);
        assert_eq!((both.len(), total(&both)), (1, 2_500.0));
    }

    #[test]
    fn holes_and_islands_find_their_place() {
        // A plate with a hole, in the hole an island, and next to it a second plate with a hole.
        let a = [rect(0, 0, 1000, 1000), rect(400, 400, 200, 200), rect(2000, 0, 500, 500)];
        let b = [rect(200, 200, 600, 600), rect(2100, 100, 100, 100)];
        let mut s = Scene::default();
        s.add(0, &a[0]);
        s.add(1, &b[0]);
        s.add_weighted(1, &a[1], -1);
        s.add(0, &a[2]);
        s.add(1, &b[1]);
        let mut p = s.combine(MINUS);
        p.sort_by_key(|p| p.outline.iter().min().copied());
        assert_eq!(p.iter().map(|p| p.holes.len()).collect::<Vec<_>>(), [1, 0, 1]);
        assert_eq!(p.iter().map(|p| p.area2() / 2).collect::<Vec<_>>(), [640_000, 40_000, 240_000]);
        assert!(p.iter().all(|p| area2(&p.outline) > 0 && p.holes.iter().all(|h| area2(h) < 0)));
    }

    #[test]
    fn areas_that_meet_in_a_point_stay_apart() {
        let p = boolean(&[rect(0, 0, 100, 100), rect(100, 100, 100, 100)], &[], OR);
        assert_eq!(p.len(), 2);
        // Two cuts that meet in a corner make two holes.
        let p = boolean(&[rect(0, 0, 400, 400)], &[rect(100, 100, 100, 100), rect(200, 200, 100, 100)], MINUS);
        assert_eq!((p.len(), p[0].holes.len(), total(&p)), (1, 2, 140_000.0));
        // A cut that touches the edge from inside in one point is still a hole.
        let p = boolean(&[rect(0, 0, 400, 400)], &[vec![[0, 200], [100, 100], [100, 300]]], MINUS);
        assert_eq!((p.len(), total(&p)), (1, 150_000.0));
    }

    #[test]
    fn shared_and_overlapping_edges() {
        let p = boolean(&[rect(0, 0, 100, 100), rect(100, 0, 100, 100), rect(50, 100, 100, 50)], &[], OR);
        assert_eq!((p.len(), total(&p)), (1, 25_000.0));
        assert!(p[0].holes.is_empty());
        assert!(boolean(&[rect(0, 0, 100, 100)], &[rect(0, 0, 100, 100)], MINUS).is_empty());
    }

    #[test]
    fn growing_and_shrinking() {
        let mm = NM as i64;
        let plate = vec![Piece { outline: rect(0, 0, 20 * mm, 10 * mm), holes: vec![rect(8 * mm, 4 * mm, 2 * mm, 2 * mm).into_iter().rev().collect()] }];
        let big = offset(&plate, 1.0 * NM, false);
        assert_eq!((big.len(), big[0].holes.len()), (1, 0), "a hole of 2 mm closes when 1 mm grows from all sides");
        let exact = 20.0 * 10.0 + 2.0 * 30.0 + std::f64::consts::PI;
        assert!((total(&big) / NM / NM - exact).abs() < 0.03, "{}", total(&big) / NM / NM);
        let small = offset(&plate, -NM, false);
        // 18 x 8 less the hole grown to 4 x 4 with round corners.
        let exact = 18.0 * 8.0 - (2.0 * 2.0 + 4.0 * 2.0 + std::f64::consts::PI);
        assert!((total(&small) / NM / NM - exact).abs() < 0.03, "{}", total(&small) / NM / NM);
        assert!(offset(&plate, -5.1 * NM, false).is_empty());
    }

    #[test]
    fn shapes_grow_outward() {
        let circle = grown(&[[1.0, 1.0]], 0.5);
        assert!(circle.iter().all(|p| ((p[0] as f64 / NM - 1.0).hypot(p[1] as f64 / NM - 1.0)) >= 0.5 - 1e-6));
        let a = area2(&circle) as f64 / 2.0 / NM / NM;
        assert!((std::f64::consts::PI * 0.25..std::f64::consts::PI * 0.25 * 1.02).contains(&a), "{a}");
        let capsule = grown(&[[0.0, 0.0], [10.0, 0.0]], 1.0);
        let a = area2(&capsule) as f64 / 2.0 / NM / NM;
        assert!((20.0 + std::f64::consts::PI..20.2 + std::f64::consts::PI).contains(&a), "{a}");
        // Any direction of the points gives the same.
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        let turned: Vec<[f64; 2]> = square.iter().rev().copied().collect();
        assert_eq!(area2(&grown(&square, 0.3)), area2(&grown(&turned, 0.3)));
    }

    /// Hundreds of random triangles and capsules: the areas have to add up, and a point is in the
    /// result exactly when it is in the rings it was made from.
    #[test]
    fn random_drawings_agree_with_counting() {
        let mut seed = 7u64;
        let mut next = |n: i64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as i64).rem_euclid(n)
        };
        for round in 0..200 {
            // Small numbers make many exact coincidences, large ones many tiny roundings.
            let size = [60, 1000, 100_000, 40_000_000][round % 4];
            let ring = |next: &mut dyn FnMut(i64) -> i64| {
                let mut r: Vec<Point> = (0..3).map(|_| [next(size), next(size)]).collect();
                if area2(&r) < 0 {
                    r.reverse();
                }
                r
            };
            let a: Vec<Vec<Point>> = (0..12).map(|_| ring(&mut next)).collect();
            let b: Vec<Vec<Point>> = (0..12).map(|_| ring(&mut next)).collect();
            let inside = |rings: &[Vec<Point>], p: [f64; 2]| {
                rings.iter().any(|r| crate::geom::point_in_polygon(p, &r.iter().map(|q| [q[0] as f64, q[1] as f64]).collect::<Vec<_>>()))
            };
            let result = boolean(&a, &b, MINUS);
            for _ in 0..400 {
                // Next to an edge the rounding may decide either way.
                let p = [next(size * 8) as f64 / 8.0 + 0.013, next(size * 8) as f64 / 8.0 + 0.029];
                let near = a.iter().chain(&b).any(|r| {
                    (0..r.len()).any(|i| {
                        let f = |q: Point| [q[0] as f64, q[1] as f64];
                        crate::geom::point_segment_distance(p, f(r[i]), f(r[(i + 1) % 3])) < 4.0
                    })
                });
                if near {
                    continue;
                }
                let want = inside(&a, p) && !inside(&b, p);
                let got = result.iter().any(|piece| {
                    let f = |r: &Vec<Point>| r.iter().map(|q| [q[0] as f64, q[1] as f64]).collect::<Vec<_>>();
                    crate::geom::point_in_polygon(p, &f(&piece.outline)) && !piece.holes.iter().any(|h| crate::geom::point_in_polygon(p, &f(h)))
                });
                assert_eq!(got, want, "round {round}, {p:?}");
            }
            let (all, minus, other) = (boolean(&a, &b, OR), result, boolean(&b, &[], OR));
            assert!((total(&all) - total(&minus) - total(&other)).abs() <= size as f64 * 60.0, "round {round}");
        }
    }
}
