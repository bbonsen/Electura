//! Plane geometry for the board: distances between copper outlines, containment in the board
//! outline, and a grid that finds the items near each other without comparing everything with
//! everything.
//!
//! Everything works on [`Shape`]: a convex polygon (a ring of points, either winding) grown by a
//! radius. Lengths are millimetres. Outlines given as plain point lists (`poly` arguments: the
//! board outline, a zone) may be any simple polygon, convex or not, in either winding.

use crate::board::Shape;

type P = [f64; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// `f64::hypot` takes half the time of a whole check in WebAssembly, and nothing on a board is so large or
/// small that the difference would matter.
pub(crate) fn length(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

fn dist(a: P, b: P) -> f64 {
    length(a[0] - b[0], a[1] - b[1])
}

// ---------------------------------------------------------------------------------------------
// Points and segments

/// The point of segment `a`-`b` closest to `p`.
pub fn closest_on_segment(p: P, a: P, b: P) -> P {
    let d = sub(b, a);
    let len2 = dot(d, d);
    if len2 <= 0.0 {
        return a;
    }
    let t = (dot(sub(p, a), d) / len2).clamp(0.0, 1.0);
    [a[0] + d[0] * t, a[1] + d[1] * t]
}

/// Distance from `p` to segment `a`-`b`.
pub fn point_segment_distance(p: P, a: P, b: P) -> f64 {
    dist(p, closest_on_segment(p, a, b))
}

/// The closest points of segments `a1`-`a2` and `b1`-`b2` and the distance between them:
/// `(distance, point on a, point on b)`. Crossing segments give 0 and the crossing point.
pub fn segment_closest(a1: P, a2: P, b1: P, b2: P) -> (f64, P, P) {
    let (da, db) = (sub(a2, a1), sub(b2, b1));
    let (d1, d2) = (cross(db, sub(a1, b1)), cross(db, sub(a2, b1)));
    let (d3, d4) = (cross(da, sub(b1, a1)), cross(da, sub(b2, a1)));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        let t = d1 / (d1 - d2);
        let x = [a1[0] + da[0] * t, a1[1] + da[1] * t];
        return (0.0, x, x);
    }
    // Not crossing: the shortest link starts at one of the four ends.
    let mut best = (f64::INFINITY, a1, b1);
    for (p, on_b) in [(a1, true), (a2, true), (b1, false), (b2, false)] {
        let q = if on_b { closest_on_segment(p, b1, b2) } else { closest_on_segment(p, a1, a2) };
        let d = dist(p, q);
        if d < best.0 {
            best = if on_b { (d, p, q) } else { (d, q, p) };
        }
    }
    best
}

/// Distance between segments `a1`-`a2` and `b1`-`b2`; 0 when they cross or touch.
pub fn segment_distance(a1: P, a2: P, b1: P, b2: P) -> f64 {
    segment_closest(a1, a2, b1, b2).0
}

// ---------------------------------------------------------------------------------------------
// Polygons

/// Whether `p` lies inside the polygon (any simple polygon, either winding). Points exactly on
/// the boundary may fall on either side.
pub fn point_in_polygon(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut a = poly[poly.len() - 1];
    for &b in poly {
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
        a = b;
    }
    inside
}

/// Bounding box `[x1, y1, x2, y2]` of a point list.
pub fn points_box(pts: &[[f64; 2]]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in pts {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

/// Gap between two boxes `[x1, y1, x2, y2]`; 0 when they touch or overlap.
pub fn box_gap(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    let dx = (a[0] - b[2]).max(b[0] - a[2]).max(0.0);
    let dy = (a[1] - b[3]).max(b[1] - a[3]).max(0.0);
    length(dx, dy)
}

/// The middle of a point list (the centre of a pad, via or track segment outline).
pub fn centroid(pts: &[[f64; 2]]) -> [f64; 2] {
    if pts.is_empty() {
        return [0.0, 0.0];
    }
    let n = pts.len() as f64;
    [pts.iter().map(|p| p[0]).sum::<f64>() / n, pts.iter().map(|p| p[1]).sum::<f64>() / n]
}

/// The edges of a point list read as a figure: one point is a single zero-length edge, two points
/// one segment, three or more a closed ring.
fn edges(pts: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    let n = match pts.len() {
        0 => 0,
        1 | 2 => 1,
        n => n,
    };
    (0..n).map(move |i| (pts[i], pts[(i + 1) % pts.len()]))
}

/// Distance between two figures (point, segment or filled simple polygon, see [`edges`]) and a
/// closest pair of points. 0 when they touch, cross, or one lies inside the other; the points
/// then coincide somewhere in the overlap.
pub(crate) fn figure_gap(a: &[P], b: &[P]) -> (f64, P, P) {
    if a.is_empty() || b.is_empty() {
        return (f64::INFINITY, [0.0, 0.0], [0.0, 0.0]);
    }
    let mut best = (f64::INFINITY, a[0], b[0]);
    if a.len() == 1 && b.len() == 1 {
        best = (dist(a[0], b[0]), a[0], b[0]);
    } else if a.len() == 1 {
        for (b1, b2) in edges(b) {
            let q = closest_on_segment(a[0], b1, b2);
            let d = dist(a[0], q);
            if d < best.0 {
                best = (d, a[0], q);
            }
        }
    } else if b.len() == 1 {
        for (a1, a2) in edges(a) {
            let q = closest_on_segment(b[0], a1, a2);
            let d = dist(b[0], q);
            if d < best.0 {
                best = (d, q, b[0]);
            }
        }
    } else {
        'outer: for (a1, a2) in edges(a) {
            for (b1, b2) in edges(b) {
                let c = segment_closest(a1, a2, b1, b2);
                if c.0 < best.0 {
                    best = c;
                    if c.0 <= 0.0 {
                        break 'outer;
                    }
                }
            }
        }
    }
    if best.0 > 0.0 {
        // The boundaries do not meet, so one figure is inside the other or they are apart; one
        // point tells which.
        if a.len() >= 3 && point_in_polygon(b[0], a) {
            let c = centroid(b);
            return (0.0, c, c);
        }
        if b.len() >= 3 && point_in_polygon(a[0], b) {
            let c = centroid(a);
            return (0.0, c, c);
        }
    }
    best
}

/// How far two overlapping convex figures would have to move apart to only touch (the smallest
/// such translation). 0 when they only touch or have no area in common to speak of.
fn penetration(a: &[P], b: &[P]) -> f64 {
    let mut depth = f64::INFINITY;
    let mut axis = |n: P| {
        let len = length(n[0], n[1]);
        if len <= 0.0 {
            return;
        }
        let n = [n[0] / len, n[1] / len];
        let span = |pts: &[P]| {
            pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &p| {
                let v = dot(p, n);
                (lo.min(v), hi.max(v))
            })
        };
        let ((a_lo, a_hi), (b_lo, b_hi)) = (span(a), span(b));
        depth = depth.min((a_hi - b_lo).min(b_hi - a_lo));
    };
    for pts in [a, b] {
        for (p, q) in edges(pts) {
            let d = sub(q, p);
            axis([-d[1], d[0]]);
        }
    }
    if depth.is_finite() {
        depth.max(0.0)
    } else {
        0.0
    }
}

/// Twice the signed area of a closed polygon; positive when its points run clockwise on screen.
pub fn signed_area2(pts: &[[f64; 2]]) -> f64 {
    edges(pts).map(|(p, q)| cross(p, q)).sum()
}

/// True when two edges of the closed polygon cross or touch other than at their shared corners.
pub fn self_intersects(pts: &[[f64; 2]]) -> bool {
    let n = pts.len();
    for i in 0..n {
        for j in (i + 1)..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if segment_distance(pts[i], pts[(i + 1) % n], pts[j], pts[(j + 1) % n]) < 1e-9 {
                return true;
            }
        }
    }
    false
}

/// Cut a simple polygon into convex pieces: triangles by ear clipping, then joined again wherever
/// the result stays convex. A polygon that cannot be cut (its edges cross) gives its convex hull,
/// which never understates the copper.
pub fn convex_pieces(poly: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    const EPS: f64 = 1e-12;
    // Drop repeated points, go round in one direction.
    let mut pts: Vec<P> = Vec::with_capacity(poly.len());
    for &p in poly {
        if pts.last().is_none_or(|&q| dist(p, q) > 1e-9) {
            pts.push(p);
        }
    }
    while pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) <= 1e-9 {
        pts.pop();
    }
    if pts.len() < 3 {
        return Vec::new();
    }
    if signed_area2(&pts) < 0.0 {
        pts.reverse();
    }
    let turn = |a: P, b: P, c: P| cross(sub(b, a), sub(c, b));
    let convex = |ring: &[P]| (0..ring.len()).all(|i| turn(ring[i], ring[(i + 1) % ring.len()], ring[(i + 2) % ring.len()]) >= -EPS);
    if self_intersects(&pts) {
        return vec![convex_hull(&pts)];
    }
    if convex(&pts) {
        return vec![pts];
    }

    let mut rest = pts.clone();
    let mut pieces: Vec<Vec<P>> = Vec::new();
    while rest.len() > 3 {
        let n = rest.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (rest[(i + n - 1) % n], rest[i], rest[(i + 1) % n]);
            turn(a, b, c) > EPS
                && (0..n).all(|k| {
                    let p = rest[k];
                    p == a || p == b || p == c || !(turn(a, b, p) >= -EPS && turn(b, c, p) >= -EPS && turn(c, a, p) >= -EPS)
                })
        });
        match ear {
            Some(i) => {
                pieces.push(vec![rest[(i + n - 1) % n], rest[i], rest[(i + 1) % n]]);
                rest.remove(i);
            }
            // Only corners without area are left over.
            None => match (0..n).find(|&i| turn(rest[(i + n - 1) % n], rest[i], rest[(i + 1) % n]).abs() <= EPS) {
                Some(i) => {
                    rest.remove(i);
                }
                None => return vec![convex_hull(&pts)],
            },
        }
    }
    if signed_area2(&rest) > EPS {
        pieces.push(rest);
    }

    // Join two pieces across a shared edge while the result is convex.
    let mut i = 0;
    while i < pieces.len() {
        let mut joined = None;
        'search: for j in (i + 1)..pieces.len() {
            let (a, b) = (&pieces[i], &pieces[j]);
            for ka in 0..a.len() {
                for kb in 0..b.len() {
                    // The shared edge runs the other way round in the other piece.
                    if a[ka] == b[(kb + 1) % b.len()] && a[(ka + 1) % a.len()] == b[kb] {
                        let mut ring: Vec<P> = (0..a.len()).map(|k| a[(ka + 1 + k) % a.len()]).collect();
                        ring.extend((0..b.len() - 2).map(|k| b[(kb + 2 + k) % b.len()]));
                        if convex(&ring) {
                            joined = Some((j, ring));
                            break 'search;
                        }
                    }
                }
            }
        }
        match joined {
            Some((j, ring)) => {
                pieces[i] = ring;
                pieces.remove(j);
            }
            None => i += 1,
        }
    }
    pieces
}

/// The convex hull of a point list, clockwise on screen.
pub fn convex_hull(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut p = pts.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let half = |points: &mut dyn Iterator<Item = P>| {
        let mut out: Vec<P> = Vec::new();
        for q in points {
            while out.len() >= 2 && cross(sub(out[out.len() - 1], out[out.len() - 2]), sub(q, out[out.len() - 1])) <= 0.0 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        out
    };
    let mut hull = half(&mut p.iter().copied());
    hull.extend(half(&mut p.iter().rev().copied()));
    hull
}

// ---------------------------------------------------------------------------------------------
// Shapes

/// Gap between the outlines of two shapes; 0 or negative when they touch or overlap.
///
/// A negative value is how deep they overlap: the distance one would have to move for them to
/// only touch. A shape that lies completely inside the other overlaps it.
pub fn clearance(a: &Shape, b: &Shape) -> f64 {
    let (ra, rb) = (a.r.max(0.0), b.r.max(0.0));
    let (d, _, _) = figure_gap(&a.pts, &b.pts);
    if d > 0.0 {
        d - ra - rb
    } else {
        -(penetration(&a.pts, &b.pts) + ra + rb)
    }
}

/// Distance from a point to the outline of a shape, negative inside it (where it says no more than
/// that the point is inside).
pub fn point_shape_distance(p: [f64; 2], shape: &Shape) -> f64 {
    figure_gap(&[p], &shape.pts).0 - shape.r.max(0.0)
}

/// The two closest points (one on each outline), for placing a marker.
///
/// For shapes that are apart these are the ends of the shortest link between them. When the
/// shapes overlap, both points lie in the overlap, which is where the marker belongs.
pub fn closest_points(a: &Shape, b: &Shape) -> ([f64; 2], [f64; 2]) {
    let (d, pa, pb) = figure_gap(&a.pts, &b.pts);
    if !d.is_finite() || d <= 1e-12 {
        return (pa, pb);
    }
    let u = [(pb[0] - pa[0]) / d, (pb[1] - pa[1]) / d];
    // Along the shortest link between the two cores, never past the other core's end of it.
    let (ta, tb) = (a.r.max(0.0).min(d), b.r.max(0.0).min(d));
    ([pa[0] + u[0] * ta, pa[1] + u[1] * ta], [pb[0] - u[0] * tb, pb[1] - u[1] * tb])
}

/// Whether any part of the shape lies inside or on the polygon.
pub fn overlaps_polygon(shape: &Shape, poly: &[[f64; 2]]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    figure_gap(&shape.pts, poly).0 <= shape.r.max(0.0)
}

/// Distance from a shape's outline to a polygon's boundary, measured inside the polygon:
/// positive = the shape is inside by that margin, negative or zero = it crosses or is outside.
///
/// A negative value tells how far the shape reaches outside. A polygon of fewer than three
/// points has no inside: the result is then negative.
pub fn margin_inside(shape: &Shape, poly: &[[f64; 2]]) -> f64 {
    let r = shape.r.max(0.0);
    let to_boundary = |p: P| edges(poly).map(|(a, b)| point_segment_distance(p, a, b)).fold(f64::INFINITY, f64::min);
    // How far the corners that are outside reach out.
    let mut out = f64::NEG_INFINITY;
    for &p in &shape.pts {
        if !point_in_polygon(p, poly) {
            out = out.max(to_boundary(p));
        }
    }
    if shape.pts.is_empty() || out > f64::NEG_INFINITY {
        return if out.is_finite() { -(out + r) } else { f64::NEG_INFINITY };
    }
    // Every corner is inside: the margin is the distance between the two boundaries (0 when an
    // edge still cuts through a notch of the polygon).
    let mut d = f64::INFINITY;
    for (a1, a2) in edges(&shape.pts) {
        for (b1, b2) in edges(poly) {
            d = d.min(segment_distance(a1, a2, b1, b2));
        }
    }
    d - r
}

// ---------------------------------------------------------------------------------------------
// Neighbour search

/// A uniform grid over bounding boxes that answers "what is near this?" without looking at
/// everything. Boxes are `[x1, y1, x2, y2]`; boxes with a coordinate that is not a finite number
/// are left out and never reported.
#[derive(Clone, Debug)]
pub struct Grid {
    boxes: Vec<[f64; 4]>,
    x0: f64,
    y0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
    /// Cell `c` holds `entries[starts[c]..starts[c + 1]]`.
    starts: Vec<u32>,
    entries: Vec<u32>,
}

impl Grid {
    /// Index `boxes`, each grown by `pad` on all sides. Two boxes whose gap is below `2 * pad`
    /// then count as overlapping.
    pub fn new(boxes: &[[f64; 4]], pad: f64) -> Grid {
        let pad = pad.max(0.0);
        let boxes: Vec<[f64; 4]> = boxes.iter().map(|b| [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad]).collect();
        let usable = |b: &[f64; 4]| b.iter().all(|v| v.is_finite()) && b[0] <= b[2] && b[1] <= b[3];
        let mut all = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut count = 0usize;
        for b in boxes.iter().filter(|b| usable(b)) {
            all = [all[0].min(b[0]), all[1].min(b[1]), all[2].max(b[2]), all[3].max(b[3])];
            count += 1;
        }
        let mut grid = Grid { boxes, x0: 0.0, y0: 0.0, cell: 1.0, nx: 1, ny: 1, starts: vec![0, 0], entries: Vec::new() };
        if count == 0 {
            return grid;
        }
        let (w, h) = ((all[2] - all[0]).max(1e-9), (all[3] - all[1]).max(1e-9));
        grid.x0 = all[0];
        grid.y0 = all[1];
        // About one cell per box to start with; coarser while long boxes would fill the grid.
        grid.cell = (w * h / count as f64).sqrt().max(w.max(h) / 4096.0).max(1e-9);
        loop {
            grid.nx = ((w / grid.cell).floor() as usize + 1).min(8192);
            grid.ny = ((h / grid.cell).floor() as usize + 1).min(8192);
            let filled: usize = grid.boxes.iter().filter(|b| usable(b)).map(|b| grid.span(b)).map(|(a, b, c, d)| (c - a + 1) * (d - b + 1)).sum();
            if filled <= 8 * count + 64 || grid.nx * grid.ny <= 1 {
                break;
            }
            grid.cell *= 2.0;
        }
        let cells = grid.nx * grid.ny;
        let mut counts = vec![0u32; cells + 1];
        for b in grid.boxes.iter().filter(|b| usable(b)) {
            let (cx1, cy1, cx2, cy2) = grid.span(b);
            for cy in cy1..=cy2 {
                for cx in cx1..=cx2 {
                    counts[cy * grid.nx + cx + 1] += 1;
                }
            }
        }
        for c in 0..cells {
            counts[c + 1] += counts[c];
        }
        let mut next = counts.clone();
        let mut entries = vec![0u32; counts[cells] as usize];
        for (i, b) in grid.boxes.iter().enumerate().filter(|(_, b)| usable(b)) {
            let (cx1, cy1, cx2, cy2) = grid.span(b);
            for cy in cy1..=cy2 {
                for cx in cx1..=cx2 {
                    let c = cy * grid.nx + cx;
                    entries[next[c] as usize] = i as u32;
                    next[c] += 1;
                }
            }
        }
        grid.starts = counts;
        grid.entries = entries;
        grid
    }

    fn cell_of(&self, x: f64, y: f64) -> (usize, usize) {
        let cx = ((x - self.x0) / self.cell).floor().clamp(0.0, (self.nx - 1) as f64) as usize;
        let cy = ((y - self.y0) / self.cell).floor().clamp(0.0, (self.ny - 1) as f64) as usize;
        (cx, cy)
    }

    /// The cells a box covers: `(first column, first row, last column, last row)`.
    fn span(&self, b: &[f64; 4]) -> (usize, usize, usize, usize) {
        let (cx1, cy1) = self.cell_of(b[0], b[1]);
        let (cx2, cy2) = self.cell_of(b[2], b[3]);
        (cx1, cy1, cx2, cy2)
    }

    fn in_cell(&self, cx: usize, cy: usize) -> &[u32] {
        let c = cy * self.nx + cx;
        &self.entries[self.starts[c] as usize..self.starts[c + 1] as usize]
    }

    /// Call `found` once for every indexed box (grown by the pad) that overlaps or touches `area`.
    pub fn query(&self, area: [f64; 4], mut found: impl FnMut(usize)) {
        if self.entries.is_empty() || !area.iter().all(|v| v.is_finite()) {
            return;
        }
        let (cx1, cy1, cx2, cy2) = self.span(&area);
        for cy in cy1..=cy2 {
            for cx in cx1..=cx2 {
                for &i in self.in_cell(cx, cy) {
                    let b = &self.boxes[i as usize];
                    if b[0] > area[2] || area[0] > b[2] || b[1] > area[3] || area[1] > b[3] {
                        continue;
                    }
                    // A box in several of the cells is reported from the first one it shares.
                    if self.cell_of(b[0].max(area[0]), b[1].max(area[1])) == (cx, cy) {
                        found(i as usize);
                    }
                }
            }
        }
    }

    /// Every pair `(i, j)`, `i < j`, of boxes that (grown by the pad) overlap or touch, in order.
    pub fn pairs(&self) -> Vec<(usize, usize)> {
        let mut pairs = Vec::new();
        for cy in 0..self.ny {
            for cx in 0..self.nx {
                let items = self.in_cell(cx, cy);
                for (k, &i) in items.iter().enumerate() {
                    let a = &self.boxes[i as usize];
                    for &j in &items[k + 1..] {
                        let b = &self.boxes[j as usize];
                        if a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3] {
                            continue;
                        }
                        if self.cell_of(a[0].max(b[0]), a[1].max(b[1])) == (cx, cy) {
                            pairs.push((i.min(j) as usize, i.max(j) as usize));
                        }
                    }
                }
            }
        }
        pairs.sort_unstable();
        pairs
    }
}
