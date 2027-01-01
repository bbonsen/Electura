//! Where on the board a component may be: inside the outline, out of cut-outs and of the
//! keep-outs that forbid components.

use electura_core::board::{bottom_layer, Shape};
use electura_core::geom::{margin_inside, overlaps_polygon, points_box};
use electura_core::{shape, Board};

pub const TOP: u8 = 1;
pub const BOTTOM: u8 = 2;

pub type Box4 = [f64; 4];

pub fn corners(b: &Box4) -> Vec<[f64; 2]> {
    vec![[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]
}

pub fn grown(b: &Box4, by: f64) -> Box4 {
    [b[0] - by, b[1] - by, b[2] + by, b[3] + by]
}

/// A polygon components must stay out of.
struct Hole {
    outline: Vec<[f64; 2]>,
    bounds: Box4,
    /// Sides of the board it applies to.
    sides: u8,
    /// Whether copper has to keep its distance from it, as from the edge of the board.
    edge: bool,
}

pub struct Region {
    pub outline: Vec<[f64; 2]>,
    pub bounds: Box4,
    /// The outline is its own bounding box.
    rect: bool,
    holes: Vec<Hole>,
    /// For the search, which may put a component where it does not fit and has to know how badly:
    /// per side, the blocked area above and to the left of each corner of a raster.
    blocked: [Vec<f64>; 2],
    cell: [f64; 2],
}

const CELLS: usize = 160;

impl Region {
    pub fn new(board: &Board) -> Region {
        let outline = shape::outline(board).into_owned();
        let bounds = points_box(&outline);
        let on_corner = |p: &[f64; 2]| (p[0] == bounds[0] || p[0] == bounds[2]) && (p[1] == bounds[1] || p[1] == bounds[3]);
        let rect = outline.len() == 4 && outline.iter().all(on_corner) && {
            // Four corners in a row, none twice.
            (0..4).all(|i| (outline[i][0] == outline[(i + 1) % 4][0]) != (outline[i][1] == outline[(i + 1) % 4][1]))
        };
        let bottom = bottom_layer(board);
        let mut holes: Vec<Hole> = Vec::new();
        for c in shape::cutouts(board).into_iter().filter(|c| c.len() >= 3) {
            holes.push(Hole { bounds: points_box(&c), outline: c.into_owned(), sides: TOP | BOTTOM, edge: true });
        }
        for k in board.keepouts.iter().filter(|k| k.components && k.outline.len() >= 3) {
            let on = |layer: usize, side: u8| if k.layers.is_empty() || k.layers.contains(&layer) { side } else { 0 };
            holes.push(Hole { outline: k.outline.clone(), bounds: points_box(&k.outline), sides: on(0, TOP) | on(bottom, BOTTOM), edge: false });
        }
        let cell = [(bounds[2] - bounds[0]) / CELLS as f64, (bounds[3] - bounds[1]) / CELLS as f64];
        let mut region = Region { outline, bounds, rect, holes, blocked: [Vec::new(), Vec::new()], cell };
        region.blocked = [region.raster(TOP), region.raster(BOTTOM)];
        region
    }

    fn raster(&self, side: u8) -> Vec<f64> {
        let n = CELLS + 1;
        let mut sum = vec![0.0; n * n];
        let holes: Vec<&Hole> = self.holes.iter().filter(|h| h.sides & side != 0).collect();
        if self.rect && holes.is_empty() {
            return sum;
        }
        for r in 0..CELLS {
            let mut row = 0.0;
            for c in 0..CELLS {
                let p = [self.bounds[0] + (c as f64 + 0.5) * self.cell[0], self.bounds[1] + (r as f64 + 0.5) * self.cell[1]];
                let dot = Shape::circle(p[0], p[1], 0.0);
                let free = (self.rect || electura_core::geom::point_in_polygon(p, &self.outline)) && !holes.iter().any(|h| overlaps_polygon(&dot, &h.outline));
                if !free {
                    row += 1.0;
                }
                sum[(r + 1) * n + c + 1] = sum[r * n + c + 1] + row;
            }
        }
        sum
    }

    /// Blocked area above and to the left of a point.
    fn corner(&self, table: &[f64], x: f64, y: f64) -> f64 {
        let at = |v: f64, lo: f64, cell: f64| ((v - lo) / cell).clamp(0.0, CELLS as f64);
        let (fx, fy) = (at(x, self.bounds[0], self.cell[0]), at(y, self.bounds[1], self.cell[1]));
        let (c, r) = ((fx as usize).min(CELLS - 1), (fy as usize).min(CELLS - 1));
        let (u, v) = (fx - c as f64, fy - r as f64);
        let n = CELLS + 1;
        let (a, b, d, e) = (table[r * n + c], table[r * n + c + 1], table[(r + 1) * n + c], table[(r + 1) * n + c + 1]);
        (a * (1.0 - u) + b * u) * (1.0 - v) + (d * (1.0 - u) + e * u) * v
    }

    /// How much of the box is where it may not be, in square millimetres. Near enough for a
    /// search; [`Region::allows`] decides.
    pub fn outside(&self, b: &Box4, sides: u8) -> f64 {
        let whole = (b[2] - b[0]) * (b[3] - b[1]);
        let i = [b[0].max(self.bounds[0]), b[1].max(self.bounds[1]), b[2].min(self.bounds[2]), b[3].min(self.bounds[3])];
        if i[0] >= i[2] || i[1] >= i[3] {
            return whole;
        }
        let mut out = whole - (i[2] - i[0]) * (i[3] - i[1]);
        if !self.rect || !self.holes.is_empty() {
            let per_side = |side: u8, table: &[f64]| {
                if sides & side == 0 {
                    return 0.0;
                }
                self.corner(table, i[2], i[3]) - self.corner(table, i[0], i[3]) - self.corner(table, i[2], i[1]) + self.corner(table, i[0], i[1])
            };
            out += per_side(TOP, &self.blocked[0]).max(per_side(BOTTOM, &self.blocked[1])) * self.cell[0] * self.cell[1];
        }
        if out < 1e-6 {
            0.0
        } else {
            out
        }
    }

    /// May a component be here? `margin` is what its box has to keep from the edge for its copper to
    /// keep the distance the rules ask for.
    pub fn allows(&self, b: &Box4, sides: u8, margin: f64) -> bool {
        const NEAR: f64 = 1e-6;
        let inside = if self.rect {
            (b[0] - self.bounds[0]).min(b[1] - self.bounds[1]).min(self.bounds[2] - b[2]).min(self.bounds[3] - b[3]) >= margin - NEAR
        } else {
            b[0] >= self.bounds[0] - NEAR
                && b[1] >= self.bounds[1] - NEAR
                && b[2] <= self.bounds[2] + NEAR
                && b[3] <= self.bounds[3] + NEAR
                && margin_inside(&Shape { pts: corners(b), r: 0.0 }, &self.outline) >= margin - NEAR
                // A notch narrower than the box may lie inside it without touching a corner.
                && !self.outline.iter().any(|p| p[0] > b[0] + NEAR && p[0] < b[2] - NEAR && p[1] > b[1] + NEAR && p[1] < b[3] - NEAR)
        };
        inside
            && self.holes.iter().filter(|h| h.sides & sides != 0).all(|h| {
                let m = if h.edge { margin.max(0.0) } else { 0.0 };
                let g = grown(&h.bounds, m);
                b[0] >= g[2] || b[2] <= g[0] || b[1] >= g[3] || b[3] <= g[1] || !overlaps_polygon(&Shape { pts: corners(b), r: m }, &h.outline)
            })
    }

    /// Area of the board where components may be, for one side.
    pub fn free(&self, side: u8) -> f64 {
        let whole = (self.bounds[2] - self.bounds[0]) * (self.bounds[3] - self.bounds[1]);
        let table = &self.blocked[(side == BOTTOM) as usize];
        whole - table[table.len() - 1] * self.cell[0] * self.cell[1]
    }

    /// Distance from the box to the edge of the board, straight out in one of the directions
    /// 0 = right, 1 = down, 2 = left, 3 = up. Negative when it reaches over.
    pub fn to_edge(&self, b: &Box4, dir: u8) -> f64 {
        if self.rect {
            return match dir {
                0 => self.bounds[2] - b[2],
                1 => self.bounds[3] - b[3],
                2 => b[0] - self.bounds[0],
                _ => b[1] - self.bounds[1],
            };
        }
        let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let half = if dir.is_multiple_of(2) { (b[2] - b[0]) / 2.0 } else { (b[3] - b[1]) / 2.0 };
        // Swap and mirror so that the ray always runs to the right.
        let turn = |p: [f64; 2]| {
            let d = [p[0] - c[0], p[1] - c[1]];
            match dir {
                0 => d,
                1 => [d[1], d[0]],
                2 => [-d[0], d[1]],
                _ => [-d[1], d[0]],
            }
        };
        let mut best = f64::INFINITY;
        for i in 0..self.outline.len() {
            let (p, q) = (turn(self.outline[i]), turn(self.outline[(i + 1) % self.outline.len()]));
            if (p[1] > 0.0) != (q[1] > 0.0) {
                let x = p[0] + (q[0] - p[0]) * (0.0 - p[1]) / (q[1] - p[1]);
                if x >= 0.0 {
                    best = best.min(x);
                }
            }
        }
        // Outside the outline there is no telling: count it as far.
        if best.is_finite() { best - half } else { self.bounds[2] - self.bounds[0] + self.bounds[3] - self.bounds[1] }
    }

    /// The corners of the outline, one for each corner of the box around it.
    pub fn outer_corners(&self) -> [[f64; 2]; 4] {
        let b = self.bounds;
        [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].map(|c| {
            let far = |p: &[f64; 2]| (p[0] - c[0]).abs() + (p[1] - c[1]).abs();
            self.outline.iter().copied().min_by(|p, q| far(p).total_cmp(&far(q))).unwrap_or(c)
        })
    }
}

/// Distance between two boxes, 0 when they touch or overlap.
pub fn apart(a: &Box4, b: &Box4) -> f64 {
    let dx = (a[0] - b[2]).max(b[0] - a[2]).max(0.0);
    let dy = (a[1] - b[3]).max(b[1] - a[3]).max(0.0);
    if dx == 0.0 {
        dy
    } else if dy == 0.0 {
        dx
    } else {
        (dx * dx + dy * dy).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use electura_core::Keepout;

    fn l_shape() -> Board {
        Board { outline: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [20.0, 20.0], [20.0, 40.0], [0.0, 40.0]], ..Default::default() }
    }

    #[test]
    fn a_rectangle() {
        let r = Region::new(&Board { outline: vec![[10.0, 0.0], [50.0, 0.0], [50.0, 30.0], [10.0, 30.0]], ..Default::default() });
        assert!(r.rect);
        assert!(r.allows(&[10.0, 0.0, 20.0, 5.0], TOP, 0.0));
        assert!(!r.allows(&[10.0, 0.0, 20.0, 5.0], TOP, 0.1));
        assert!((r.outside(&[5.0, 10.0, 15.0, 12.0], TOP) - 10.0).abs() < 1e-9);
        assert_eq!(r.outside(&[10.0, 10.0, 15.0, 12.0], TOP), 0.0);
        assert_eq!([0, 1, 2, 3].map(|d| r.to_edge(&[20.0, 5.0, 30.0, 9.0], d)), [20.0, 21.0, 10.0, 5.0]);
        assert!((r.free(TOP) - 1200.0).abs() < 1e-9);
    }

    #[test]
    fn a_notch_a_cutout_and_a_keepout() {
        let mut board = l_shape();
        board.cutouts.push(vec![[5.0, 5.0], [10.0, 5.0], [10.0, 10.0], [5.0, 10.0]]);
        board.keepouts.push(Keepout { id: "k".into(), layers: vec![1], outline: vec![[30.0, 0.0], [40.0, 0.0], [40.0, 10.0], [30.0, 10.0]], components: true, ..Default::default() });
        let r = Region::new(&board);
        assert!(!r.rect);
        assert!(!r.allows(&[25.0, 25.0, 30.0, 30.0], TOP, 0.0), "in the notch");
        assert!(!r.allows(&[15.0, 15.0, 25.0, 25.0], TOP, 0.0), "over the inner corner");
        assert!(r.allows(&[21.0, 11.0, 30.0, 20.0], TOP | BOTTOM, 0.0));
        assert!(!r.allows(&[6.0, 6.0, 7.0, 7.0], TOP, 0.0) && !r.allows(&[4.0, 4.0, 12.0, 12.0], TOP, 0.0), "in and around the cut-out");
        assert!(r.allows(&[10.2, 5.0, 12.0, 7.0], TOP, 0.1) && !r.allows(&[10.2, 5.0, 12.0, 7.0], TOP, 0.3));
        assert!(r.allows(&[32.0, 2.0, 36.0, 6.0], TOP, 0.0) && !r.allows(&[32.0, 2.0, 36.0, 6.0], BOTTOM, 0.0), "a keep-out on one side");
        assert!((r.outside(&[20.0, 20.0, 30.0, 30.0], TOP) - 100.0).abs() < 1.0);
        assert!((r.free(TOP) - 1175.0).abs() < 5.0 && (r.free(BOTTOM) - 1075.0).abs() < 5.0);
        let b = [12.0, 24.0, 16.0, 26.0];
        assert!((r.to_edge(&b, 0) - 4.0).abs() < 1e-9);
        assert!((r.to_edge(&b, 2) - 12.0).abs() < 1e-9);
        assert!((r.to_edge(&b, 1) - 14.0).abs() < 1e-9 && (r.to_edge(&b, 3) - 24.0).abs() < 1e-9);
    }
}
