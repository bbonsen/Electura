//! Cutting an area with holes into triangles.
//!
//! The holes are joined to the outline by a cut each, then corners are cut off one by one. A corner may
//! go when no other corner lies in its triangle, and only corners that point inwards can; those are kept
//! in cells, so that a plane with thousands of corners stays quick. All decisions are made in whole
//! nanometres and therefore exact.

use crate::clip::{area2, Piece, Point};

/// Positive when `c` lies to the left of `a`-`b` with y up.
fn turn(a: Point, b: Point, c: Point) -> i128 {
    (b[0] - a[0]) as i128 * (c[1] - a[1]) as i128 - (b[1] - a[1]) as i128 * (c[0] - a[0]) as i128
}

/// A corner in the ring that is being cut down.
#[derive(Clone, Copy)]
struct Node {
    p: Point,
    /// Its number in the result.
    id: u32,
    prev: usize,
    next: usize,
    alive: bool,
}

struct Ring {
    nodes: Vec<Node>,
}

impl Ring {
    fn turn_at(&self, i: usize) -> i128 {
        let n = &self.nodes[i];
        turn(self.nodes[n.prev].p, n.p, self.nodes[n.next].p)
    }

    fn unlink(&mut self, i: usize) {
        let Node { prev, next, .. } = self.nodes[i];
        self.nodes[prev].next = next;
        self.nodes[next].prev = prev;
        self.nodes[i].alive = false;
    }

    /// Whether the direction from corner `i` to `q` starts out inside the area.
    fn opens_towards(&self, i: usize, q: Point) -> bool {
        let n = &self.nodes[i];
        let (a, b) = (self.nodes[n.prev].p, self.nodes[n.next].p);
        if self.turn_at(i) >= 0 {
            turn(n.p, b, q) > 0 && turn(n.p, q, a) > 0
        } else {
            !(turn(n.p, b, q) <= 0 && turn(n.p, q, a) <= 0)
        }
    }

    fn add(&mut self, ring: &[Point], first_id: u32) -> usize {
        let base = self.nodes.len();
        let n = ring.len();
        for (i, p) in ring.iter().enumerate() {
            self.nodes.push(Node { p: *p, id: first_id + i as u32, prev: base + (i + n - 1) % n, next: base + (i + 1) % n, alive: true });
        }
        base
    }

    /// The corner of the outer ring that can be joined to the leftmost corner of a hole without
    /// crossing anything: along a line to the left, then to the corner nearest to that line that is in
    /// the way.
    fn bridge(&self, outer: usize, hole: usize) -> Option<usize> {
        let m = self.nodes[hole].p;
        let beyond = self.nodes[self.nodes[hole].next].p;
        let mut best: Option<(f64, usize)> = None;
        let mut i = outer;
        loop {
            let (a, b) = (self.nodes[i].p, self.nodes[self.nodes[i].next].p);
            // The hole touches this corner, and lies on the side of it that is inside.
            if a == m && self.opens_towards(i, beyond) {
                return Some(i);
            }
            // With the area on its left, the edge that closes it off on this side runs downwards.
            if a[1] >= m[1] && b[1] <= m[1] && a[1] != b[1] {
                let x = a[0] as f64 + (m[1] - a[1]) as f64 * (b[0] - a[0]) as f64 / (b[1] - a[1]) as f64;
                if x <= m[0] as f64 + 0.5 && best.is_none_or(|(bx, _)| x > bx) {
                    best = Some((x, if a[0] < b[0] { i } else { self.nodes[i].next }));
                }
            }
            i = self.nodes[i].next;
            if i == outer {
                break;
            }
        }
        let (x, mut found) = best?;
        // Corners inside the triangle between the hole, the point that was hit and the corner found
        // stand in the way; the one with the smallest angle to the line does not.
        let hit = [x.round() as i64, m[1]];
        let q = self.nodes[found].p;
        let mut least = f64::INFINITY;
        let slope = |p: Point| (p[1] - m[1]).abs() as f64 / ((m[0] - p[0]) as f64).max(0.5);
        let mut i = outer;
        loop {
            let p = self.nodes[i].p;
            let inside = p[0] <= m[0] && {
                let (a, b, c) = if q[1] < m[1] { (m, hit, q) } else { (m, q, hit) };
                turn(a, b, p) >= 0 && turn(b, c, p) >= 0 && turn(c, a, p) >= 0
            };
            if inside && self.opens_towards(i, m) {
                let s = slope(p);
                let better = s < least || (s == least && p[0] > self.nodes[found].p[0]);
                if better {
                    least = s;
                    found = i;
                }
            }
            i = self.nodes[i].next;
            if i == outer {
                break;
            }
        }
        Some(found)
    }

    /// Join the ring of `hole` into the ring of `at`: there and back along one cut.
    fn join(&mut self, at: usize, hole: usize) {
        let (a, h) = (self.nodes[at], self.nodes[hole]);
        let a2 = self.nodes.len();
        let h2 = a2 + 1;
        self.nodes.push(Node { prev: h2, next: a.next, ..a });
        self.nodes.push(Node { prev: h.prev, next: a2, ..h });
        self.nodes[a.next].prev = a2;
        self.nodes[h.prev].next = h2;
        self.nodes[at].next = hole;
        self.nodes[hole].prev = at;
    }
}

/// The corners that point inwards, by the cell they lie in.
struct Cells {
    lo: Point,
    size: i64,
    nx: i64,
    ny: i64,
    cells: Vec<Vec<u32>>,
}

impl Cells {
    fn new(ring: &Ring) -> Cells {
        let live = || ring.nodes.iter().enumerate().filter(|(_, n)| n.alive);
        let (mut lo, mut hi) = ([i64::MAX; 2], [i64::MIN; 2]);
        for (_, n) in live() {
            for k in 0..2 {
                lo[k] = lo[k].min(n.p[k]);
                hi[k] = hi[k].max(n.p[k]);
            }
        }
        let (w, h) = ((hi[0] - lo[0]).max(1), (hi[1] - lo[1]).max(1));
        let count = ring.nodes.len().max(1) as f64;
        let size = ((w as f64 * h as f64 / count).sqrt().max(w.max(h) as f64 / 256.0) as i64).max(1);
        let (nx, ny) = (w / size + 1, h / size + 1);
        let mut cells = vec![Vec::new(); (nx * ny) as usize];
        for (i, n) in live() {
            if ring.turn_at(i) <= 0 {
                cells[((n.p[1] - lo[1]) / size * nx + (n.p[0] - lo[0]) / size) as usize].push(i as u32);
            }
        }
        Cells { lo, size, nx, ny, cells }
    }

    /// Whether `test` holds for a corner in the box.
    fn any(&self, lo: Point, hi: Point, test: impl Fn(usize) -> bool) -> bool {
        let cell = |v: i64, k: usize, n: i64| ((v - self.lo[k]) / self.size).clamp(0, n - 1);
        for cy in cell(lo[1], 1, self.ny)..=cell(hi[1], 1, self.ny) {
            for cx in cell(lo[0], 0, self.nx)..=cell(hi[0], 0, self.nx) {
                if self.cells[(cy * self.nx + cx) as usize].iter().any(|&i| test(i as usize)) {
                    return true;
                }
            }
        }
        false
    }
}

/// Whether the corner at `i` can be cut off.
fn is_ear(ring: &Ring, cells: &Cells, i: usize) -> bool {
    let n = &ring.nodes[i];
    let (a, b, c) = (ring.nodes[n.prev].p, n.p, ring.nodes[n.next].p);
    if turn(a, b, c) <= 0 {
        return false;
    }
    let lo = [a[0].min(b[0]).min(c[0]), a[1].min(b[1]).min(c[1])];
    let hi = [a[0].max(b[0]).max(c[0]), a[1].max(b[1]).max(c[1])];
    !cells.any(lo, hi, |k| {
        let q = &ring.nodes[k];
        // The ends of a cut are there twice; the twin of a corner of this triangle is not in it.
        q.alive && q.p != a && q.p != b && q.p != c && turn(a, b, q.p) >= 0 && turn(b, c, q.p) >= 0 && turn(c, a, q.p) >= 0 && ring.turn_at(k) <= 0
    })
}

/// The triangles of a piece as numbers of its corners, the outline first and then hole after hole.
/// They run the way [`area2`] counts as positive.
pub fn triangulate(piece: &Piece) -> Vec<[u32; 3]> {
    let mut ring = Ring { nodes: Vec::new() };
    if piece.outline.len() < 3 {
        return Vec::new();
    }
    debug_assert!(area2(&piece.outline) > 0);
    let outer = ring.add(&piece.outline, 0);
    let mut first = piece.outline.len() as u32;
    let mut holes: Vec<usize> = Vec::new();
    for h in &piece.holes {
        if h.len() >= 3 {
            let base = ring.add(h, first);
            holes.push((base..base + h.len()).min_by_key(|&i| ring.nodes[i].p).unwrap_or(base));
        }
        first += h.len() as u32;
    }
    // From left to right, so that whatever a hole can hit is part of the outline by then.
    holes.sort_by_key(|&i| ring.nodes[i].p);
    for h in holes {
        if let Some(at) = ring.bridge(outer, h) {
            ring.join(at, h);
        }
    }

    let mut left = {
        let (mut n, mut i) = (1, ring.nodes[outer].next);
        while i != outer {
            n += 1;
            i = ring.nodes[i].next;
        }
        n
    };
    // Rings that could not be joined are not part of what follows.
    let mut reached = vec![false; ring.nodes.len()];
    let mut i = outer;
    for _ in 0..left {
        reached[i] = true;
        i = ring.nodes[i].next;
    }
    for (n, r) in ring.nodes.iter_mut().zip(&reached) {
        n.alive = *r;
    }

    let cells = Cells::new(&ring);
    let mut out = Vec::with_capacity(left);
    let mut i = outer;
    let mut idle = 0;
    while left > 3 {
        let Node { prev, next, .. } = ring.nodes[i];
        let flat = ring.turn_at(i) == 0;
        // A corner on a straight line, or a spike without any width, has no area of its own; it may go
        // once nothing else can. Its place on the line stays with the triangles next to it.
        let stuck = idle > left;
        if is_ear(&ring, &cells, i) || (stuck && (flat || (idle > 2 * left && ring.turn_at(i) > 0))) {
            if !flat {
                out.push([ring.nodes[prev].id, ring.nodes[i].id, ring.nodes[next].id]);
            }
            ring.unlink(i);
            left -= 1;
            idle = 0;
            // Not the next one but the one after: that gives fewer thin triangles.
            i = ring.nodes[next].next;
            continue;
        }
        idle += 1;
        if idle > 3 * left + 3 {
            break;
        }
        i = next;
    }
    if left == 3 && ring.turn_at(i) > 0 {
        out.push([ring.nodes[ring.nodes[i].prev].id, ring.nodes[i].id, ring.nodes[ring.nodes[i].next].id]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{grown, Scene};

    fn check(piece: &Piece) {
        let points: Vec<Point> = piece.rings().flatten().copied().collect();
        let triangles = triangulate(piece);
        let mut sum = 0;
        for t in &triangles {
            let a = turn(points[t[0] as usize], points[t[1] as usize], points[t[2] as usize]);
            assert!(a > 0, "a triangle the wrong way round");
            sum += a;
        }
        // None overlap when none is turned over and together they are as large as the piece.
        assert_eq!(sum, piece.area2(), "{} corners, {} triangles", points.len(), triangles.len());
        assert!(triangles.len() <= points.len() + 2 * piece.holes.len());
    }

    fn ring(pts: &[[i64; 2]]) -> Vec<Point> {
        pts.to_vec()
    }

    #[test]
    fn simple_and_bent_shapes() {
        check(&Piece { outline: ring(&[[0, 0], [10, 0], [10, 10], [0, 10]]), holes: vec![] });
        check(&Piece { outline: ring(&[[0, 0], [10, 0], [10, 10], [5, 1], [0, 10]]), holes: vec![] });
        // Corners on straight lines.
        check(&Piece { outline: ring(&[[0, 0], [5, 0], [10, 0], [10, 10], [5, 10], [0, 10], [0, 5]]), holes: vec![] });
        let comb: Vec<Point> = (0..20).flat_map(|i| [[10 * i, 100], [10 * i + 5, 3]]).rev().chain([[0, 0], [195, 0]]).collect();
        check(&Piece { outline: comb, holes: vec![] });
    }

    #[test]
    fn holes_side_by_side_and_behind_each_other() {
        let square = |x: i64, y: i64, s: i64| ring(&[[x, y], [x, y + s], [x + s, y + s], [x + s, y]]);
        let holes = (0..8).flat_map(|i| (0..8).map(move |j| square(10 + 10 * i, 10 + 10 * j, 5))).collect();
        check(&Piece { outline: ring(&[[0, 0], [100, 0], [100, 100], [0, 100]]), holes });
    }

    #[test]
    fn a_hole_that_touches_the_outline() {
        check(&Piece { outline: ring(&[[0, 0], [100, 0], [100, 100], [0, 100]]), holes: vec![ring(&[[0, 50], [30, 70], [30, 30]])] });
        check(&Piece { outline: ring(&[[0, 0], [100, 0], [100, 100], [0, 100]]), holes: vec![ring(&[[10, 50], [30, 70], [30, 30]]), ring(&[[30, 70], [40, 80], [50, 60]])] });
    }

    /// Whatever the boolean operations give: circles and bars cut out of a plate at random.
    #[test]
    fn pieces_of_random_drawings() {
        let mut seed = 7u64;
        let mut random = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for round in 0..60 {
            let mut scene = Scene::default();
            scene.add(0, &grown(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], 0.0));
            for _ in 0..5 + round * 4 {
                let at = |r: &mut dyn FnMut(u64) -> u64| [r(4200) as f64 / 100.0 - 1.0, r(3200) as f64 / 100.0 - 1.0];
                let a = at(&mut random);
                let b = if random(2) == 0 { [a[0] + random(500) as f64 / 100.0, a[1] + random(300) as f64 / 100.0] } else { a };
                scene.add(1, &grown(&[a, b], 0.1 + random(100) as f64 / 100.0));
            }
            for piece in scene.combine(|w| w[0] > 0 && w[1] <= 0) {
                check(&piece);
            }
        }
    }
}
