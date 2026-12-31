//! The board as columns of small blocks.
//!
//! From above, the board is cut into squares: small under what gives heat, large elsewhere, and next to
//! each other never more than twice as large. Every square is a column with a node at each copper layer
//! and some in the laminate between. The copper in a square is not smeared: it is drawn on a fine raster
//! once, and what two columns pass to each other follows from the pixels between their middles. A plane
//! with a slit in it therefore conducts along the slit and not across, whatever the size of the squares.

use electura_core::board::Shape;
use electura_core::clip::{Piece, Point};
use electura_core::geom::point_shape_distance;

/// No column here: outside the board.
pub(super) const NONE: u32 = u32::MAX;

/// Pixels over the board, `x` and `y` in millimetres at the corner.
#[derive(Clone, Copy, Debug)]
pub(super) struct Raster {
    pub origin: [f64; 2],
    pub pixel: f64,
    pub nx: usize,
    pub ny: usize,
}

impl Raster {
    pub fn index(&self, p: [f64; 2]) -> Option<usize> {
        let (x, y) = ((p[0] - self.origin[0]) / self.pixel, (p[1] - self.origin[1]) / self.pixel);
        (x >= 0.0 && y >= 0.0 && x < self.nx as f64 && y < self.ny as f64).then(|| y as usize * self.nx + x as usize)
    }

    /// The pixels a box reaches: from, to (exclusive) in x and y.
    fn window(&self, b: [f64; 4]) -> [usize; 4] {
        let at = |v: f64, k: usize, most: usize| (((v - self.origin[k]) / self.pixel).max(0.0) as usize).min(most);
        [at(b[0], 0, self.nx), (at(b[2], 0, self.nx) + 1).min(self.nx), at(b[1], 1, self.ny), (at(b[3], 1, self.ny) + 1).min(self.ny)]
    }

    /// How much of every pixel rings cover, from 0 to 1. Outlines run clockwise on screen, holes the
    /// other way. Exact, but for what overlaps.
    pub fn cover<'a>(&self, rings: impl Iterator<Item = &'a Vec<Point>>) -> Vec<f32> {
        let (nx, ny) = (self.nx, self.ny);
        // Per pixel, what the edges in it take away from all that is to the right.
        let mut sums = vec![0.0f64; (nx + 1) * ny];
        let at = |p: Point| [(p[0] as f64 / 1e6 - self.origin[0]) / self.pixel, (p[1] as f64 / 1e6 - self.origin[1]) / self.pixel];
        for ring in rings {
            for i in 0..ring.len() {
                let (a, b) = (at(ring[i]), at(ring[(i + 1) % ring.len()]));
                if a[1] == b[1] {
                    continue;
                }
                let (from, to, sign) = if a[1] < b[1] { (a, b, -1.0) } else { (b, a, 1.0) };
                let slope = (to[0] - from[0]) / (to[1] - from[1]);
                let first = from[1].max(0.0) as usize;
                for row in first..(to[1].ceil().max(0.0) as usize).min(ny) {
                    let (y0, y1) = (from[1].max(row as f64), to[1].min(row as f64 + 1.0));
                    if y1 <= y0 {
                        continue;
                    }
                    let x = |y: f64| from[0] + (y - from[1]) * slope;
                    edge(&mut sums[row * (nx + 1)..(row + 1) * (nx + 1)], x(y0), x(y1), (y1 - y0) * sign);
                }
            }
        }
        let mut out = vec![0.0f32; nx * ny];
        for (row, line) in out.chunks_exact_mut(nx.max(1)).enumerate() {
            let mut sum = 0.0;
            for (x, v) in line.iter_mut().enumerate() {
                sum += sums[row * (nx + 1) + x];
                *v = sum.clamp(0.0, 1.0) as f32;
            }
        }
        out
    }

    pub fn of_pieces(&self, pieces: &[Piece]) -> Vec<f32> {
        self.cover(pieces.iter().flat_map(Piece::rings))
    }

    /// The pixels of a shape with how much of each it covers.
    pub fn of_shape(&self, shape: &Shape) -> Vec<(usize, f64)> {
        let [x0, x1, y0, y1] = self.window(shape.bbox());
        if x1 <= x0 || y1 <= y0 {
            return Vec::new();
        }
        let part = Raster { origin: [self.origin[0] + x0 as f64 * self.pixel, self.origin[1] + y0 as f64 * self.pixel], pixel: self.pixel, nx: x1 - x0, ny: y1 - y0 };
        let ring = electura_core::clip::grown(&shape.pts, shape.r);
        let cover = part.cover(std::iter::once(&ring));
        cover.iter().enumerate().filter(|(_, &c)| c > 1e-6).map(|(i, &c)| ((y0 + i / part.nx) * self.nx + x0 + i % part.nx, c as f64)).collect()
    }
}

/// Add an edge within one row, `share` of the row high: every pixel to its right gets all of `share`, those
/// it crosses a part.
fn edge(row: &mut [f64], a: f64, b: f64, share: f64) {
    let width = (row.len() - 1) as f64;
    let (lo, hi) = (a.min(b).clamp(0.0, width), a.max(b).clamp(0.0, width));
    let (left, right) = (a.min(b), a.max(b));
    if right - left < 1e-12 {
        let i = lo as usize;
        if i < row.len() - 1 {
            let part = 1.0 - (lo - i as f64);
            row[i] += share * part;
            row[i + 1] += share * (1.0 - part);
        }
        return;
    }
    let per = share / (right - left);
    // What lies to the left counts at the border.
    let before = (right.min(0.0) - left.min(0.0)) * per;
    row[0] += before;
    let mut x = lo;
    while x < hi {
        let i = x as usize;
        let end = (i as f64 + 1.0).min(hi);
        let (part, middle) = ((end - x) * per, (x + end) / 2.0 - i as f64);
        row[i] += part * (1.0 - middle);
        row[i + 1] += part * middle;
        x = end;
    }
}

/// A place that needs squares of at most `size` millimetres.
pub(super) struct Fine {
    pub shape: Shape,
    pub size: f64,
}

/// One column: a square of `size` pixels.
#[derive(Clone, Copy, Debug)]
pub(super) struct Column {
    pub x: u32,
    pub y: u32,
    pub size: u32,
    /// Board in it, in square millimetres.
    pub area: f64,
}

pub(super) struct Grid {
    pub raster: Raster,
    pub columns: Vec<Column>,
    /// Per pixel: its column.
    pub of: Vec<u32>,
    /// Board per pixel.
    pub board: Vec<f32>,
}

/// So many pixels at most.
const PIXELS: f64 = 4e6;

impl Grid {
    /// Cut a board with the bounding box `b` into at most `most` columns, no larger than `open` unless that
    /// alone would be too many.
    pub fn new(b: [f64; 4], outline: &[Piece], fine: &[Fine], open: f64, most: usize) -> Grid {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let open = open.max((w * h / (most as f64 * 0.4)).sqrt());
        let least = fine.iter().map(|f| f.size).fold(open / 4.0, f64::min);
        // Two pixels to the smallest square, so that the edges of copper are finer than the squares. On a
        // large board there are not that many, and one has to do.
        let pixel = (least / 2.0).max((w * h / PIXELS).sqrt());
        let mut deep = 0;
        while deep == 0 || pixel * (2u32 << deep) as f64 <= open * 1.0001 && deep < 8 {
            deep += 1;
        }
        let tile = 1usize << deep;
        let count = |v: f64| ((v / pixel).ceil() as usize).max(1).div_ceil(tile) * tile;
        let (nx, ny) = (count(w), count(h));
        // In the middle, so that a board that is the same on both sides is cut that way too.
        let raster = Raster { origin: [(b[0] + b[2] - nx as f64 * pixel) / 2.0, (b[1] + b[3] - ny as f64 * pixel) / 2.0], pixel, nx, ny };
        let mut wanted = vec![deep as u8; nx * ny];
        for f in fine {
            let level = (0..=deep).rev().find(|&l| pixel * (1u32 << l) as f64 <= f.size * 1.0001).unwrap_or(0) as u8;
            let [x0, x1, y0, y1] = raster.window(f.shape.bbox());
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = [raster.origin[0] + (x as f64 + 0.5) * pixel, raster.origin[1] + (y as f64 + 0.5) * pixel];
                    if wanted[y * nx + x] > level && point_shape_distance(p, &f.shape) <= pixel {
                        wanted[y * nx + x] = level;
                    }
                }
            }
        }
        let board = raster.of_pieces(outline);
        let mut grid = Grid { raster, columns: Vec::new(), of: Vec::new(), board };
        for floor in 0..=deep {
            grid.divide(&wanted, deep, floor);
            if grid.columns.len() <= most {
                break;
            }
        }
        grid
    }

    /// Make the columns, none smaller than the level `floor`.
    fn divide(&mut self, wanted: &[u8], deep: usize, floor: usize) {
        let (nx, ny) = (self.raster.nx, self.raster.ny);
        // Per level, which of its tiles are cut further.
        let mut least = wanted.to_vec();
        let mut cut: Vec<Vec<bool>> = vec![Vec::new()];
        for level in 1..=deep {
            let (w, h) = (nx >> level, ny >> level);
            let mut next = vec![0u8; w * h];
            for y in 0..h {
                for x in 0..w {
                    let i = |dx: usize, dy: usize| least[(2 * y + dy) * 2 * w + 2 * x + dx];
                    next[y * w + x] = i(0, 0).min(i(1, 0)).min(i(0, 1)).min(i(1, 1));
                }
            }
            cut.push(next.iter().map(|&l| (l as usize) < level && level > floor).collect());
            least = next;
        }
        // Two tiles further are at most twice as large.
        for level in 1..deep {
            let (w, h) = (nx >> level, ny >> level);
            for y in 0..h {
                for x in (0..w).filter(|x| cut[level][y * w + x]).collect::<Vec<_>>() {
                    for v in y.saturating_sub(2)..(y + 3).min(h) {
                        for u in x.saturating_sub(2)..(x + 3).min(w) {
                            cut[level + 1][(v / 2) * (w / 2) + u / 2] = true;
                        }
                    }
                }
            }
        }
        self.columns.clear();
        self.of = vec![NONE; nx * ny];
        let mut waiting: Vec<(usize, usize, usize)> = Vec::new();
        let (w, h) = (nx >> deep, ny >> deep);
        for i in (0..w * h).rev() {
            waiting.push((deep, i % w, i / w));
        }
        while let Some((level, x, y)) = waiting.pop() {
            if level > 0 && cut[level][y * (nx >> level) + x] {
                for (dx, dy) in [(1, 1), (0, 1), (1, 0), (0, 0)] {
                    waiting.push((level - 1, 2 * x + dx, 2 * y + dy));
                }
                continue;
            }
            let size = 1usize << level;
            let (x, y) = (x * size, y * size);
            let area: f64 = (y..y + size).map(|v| self.board[v * nx + x..v * nx + x + size].iter().map(|&b| b as f64).sum::<f64>()).sum();
            if area <= 1e-6 {
                continue;
            }
            for v in y..y + size {
                self.of[v * nx + x..v * nx + x + size].fill(self.columns.len() as u32);
            }
            self.columns.push(Column { x: x as u32, y: y as u32, size: size as u32, area: area * self.raster.pixel * self.raster.pixel });
        }
    }

    pub fn column_at(&self, p: [f64; 2]) -> Option<usize> {
        self.raster.index(p).map(|i| self.of[i]).filter(|&c| c != NONE).map(|c| c as usize)
    }

    pub fn centre(&self, c: usize) -> [f64; 2] {
        let k = &self.columns[c];
        let half = k.size as f64 / 2.0;
        [self.raster.origin[0] + (k.x as f64 + half) * self.raster.pixel, self.raster.origin[1] + (k.y as f64 + half) * self.raster.pixel]
    }

    /// Pairs of columns side by side: the two, the pixels between their middles as `x, y, length`
    /// along the line from one to the other, and how many such rows there are. `down` for one below
    /// the other.
    pub fn neighbours(&self, mut each: impl FnMut(usize, usize, bool, [usize; 3])) {
        let nx = self.raster.nx;
        for (i, c) in self.columns.iter().enumerate() {
            let (x, y, size) = (c.x as usize, c.y as usize, c.size as usize);
            for down in [false, true] {
                if if down { y + size >= self.raster.ny } else { x + size >= nx } {
                    continue;
                }
                let mut k = 0;
                while k < size {
                    let next = if down { self.of[(y + size) * nx + x + k] } else { self.of[(y + k) * nx + x + size] };
                    if next == NONE {
                        k += 1;
                        continue;
                    }
                    let other = &self.columns[next as usize];
                    // The other may be larger, and begin before this one.
                    let begin = if down { other.x as usize } else { other.y as usize };
                    let end = (begin + other.size as usize).min(if down { x + size } else { y + size });
                    let from = if down { x + k } else { y + k };
                    each(i, next as usize, down, [from, end - from, if down { y } else { x }]);
                    k += end - from;
                }
            }
        }
    }

    /// What a layer passes between two neighbours per kelvin, given how well each pixel conducts:
    /// between treating the rows as if nothing went from one to the next, and as if everything did.
    pub fn between(&self, sheet: &impl Fn(usize) -> f64, i: usize, j: usize, down: bool, [from, rows, start]: [usize; 3]) -> f64 {
        let nx = self.raster.nx;
        let (a, b) = (self.columns[i].size as usize, self.columns[j].size as usize);
        let edge = start + a;
        // A square of one pixel has its middle inside the pixel.
        let (first, last) = (edge - (a / 2).max(1), edge + (b / 2).max(1));
        let length = |s: usize| if (s < edge && a == 1) || (s >= edge && b == 1) { 0.5 } else { 1.0 };
        let pixel = |s: usize, r: usize| sheet(if down { s * nx + r } else { r * nx + s });
        let mut apart = 0.0;
        for r in from..from + rows {
            let mut resistance = 0.0;
            for s in first..last {
                let g = pixel(s, r);
                if g <= 0.0 {
                    resistance = f64::INFINITY;
                    break;
                }
                resistance += length(s) / g;
            }
            apart += 1.0 / resistance;
        }
        let mut resistance = 0.0;
        for s in first..last {
            let g: f64 = (from..from + rows).map(|r| pixel(s, r)).sum();
            if g <= 0.0 {
                return 0.0;
            }
            resistance += length(s) / g;
        }
        (apart / resistance).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use electura_core::clip::filled;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    }

    #[test]
    fn covered_area_is_exact() {
        let r = Raster { origin: [0.0, 0.0], pixel: 0.5, nx: 20, ny: 20 };
        let sum = |pieces: &[Piece]| r.of_pieces(pieces).iter().map(|&v| v as f64).sum::<f64>() * 0.25;
        assert!((sum(&filled(&rect(1.13, 2.2, 3.0, 0.31))) - 0.93).abs() < 1e-5);
        assert!((sum(&filled(&[[1.0, 1.0], [8.3, 2.0], [4.0, 7.7]])) - 0.5 * (7.3 * 6.7 - 1.0 * 3.0)).abs() < 1e-5);
        // Half outside on every side.
        assert!((sum(&filled(&[[-5.0, 5.0], [5.0, -5.0], [15.0, 5.0], [5.0, 15.0]])) - 100.0).abs() < 1e-4);
        assert!((sum(&filled(&[[-3.0, 5.0], [5.0, -3.0], [13.0, 5.0], [5.0, 13.0]])) - (128.0 - 4.0 * 9.0)).abs() < 1e-4);
        let circle: f64 = r.of_shape(&Shape::circle(5.1, 4.9, 2.0)).iter().map(|p| p.1).sum::<f64>() * 0.25;
        assert!((circle / (std::f64::consts::PI * 4.0) - 1.0).abs() < 5e-3, "{circle}");
        let outside = r.of_shape(&Shape::circle(-5.0, 4.9, 2.0));
        assert!(outside.is_empty(), "{outside:?}");
    }

    #[test]
    fn every_place_has_one_column_and_neighbours_are_alike() {
        let outline = filled(&rect(0.0, 0.0, 50.0, 31.0));
        let fine = [Fine { shape: Shape::circle(20.0, 11.0, 1.0), size: 0.13 }];
        let g = Grid::new([0.0, 0.0, 50.0, 31.0], &outline, &fine, 2.0, 100_000);
        assert!((g.columns.iter().map(|c| c.area).sum::<f64>() - 1550.0).abs() < 0.01);
        assert!(g.columns[g.column_at([20.0, 11.0]).unwrap()].size as f64 * g.raster.pixel <= 0.1301, "{}", g.raster.pixel);
        assert!(g.columns[g.column_at([45.0, 25.0]).unwrap()].size as f64 * g.raster.pixel > 1.0);
        let mut borders = vec![0usize; g.columns.len()];
        g.neighbours(|i, j, _, [_, rows, _]| {
            let (a, b) = (g.columns[i].size, g.columns[j].size);
            assert!(a <= 2 * b && b <= 2 * a, "{a} beside {b}");
            assert_eq!(rows, a.min(b) as usize);
            borders[i] += rows;
            borders[j] += rows;
        });
        let c = g.column_at([20.0, 11.0]).unwrap();
        assert_eq!(borders[c], 4 * g.columns[c].size as usize);
        let coarse = Grid::new([0.0, 0.0, 50.0, 31.0], &outline, &fine, 2.0, 500);
        assert!(coarse.columns.len() <= 500);
    }
}
