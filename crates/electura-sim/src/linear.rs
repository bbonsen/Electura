//! Systems of linear equations: large, symmetric, and with few numbers per row.
//!
//! Conjugate gradients with algebraic multigrid. Alone, the first needs more rounds the further the
//! current goes, thousands on a large plane. Multigrid adds coarser and coarser copies of the network,
//! in which groups of nodes that are strongly connected are one node, and settles in each of them what
//! goes over that distance; a few dozen rounds do then, whatever the size. The groups and how a coarse
//! node acts on the fine ones follow smoothed aggregation (Vaněk, Mandel, Brezina 1996).
//!
//! Nothing but `+ - * /` and `sqrt`, always in the same order, so the result is the same on every
//! platform.

/// A sparse matrix by rows.
#[derive(Clone, Default)]
pub(crate) struct Matrix {
    columns_count: usize,
    starts: Vec<u32>,
    columns: Vec<u32>,
    values: Vec<f64>,
}

/// Sorts entries by row, counting. `each` calls its argument with the row of every entry.
fn starts_of(rows: usize, each: impl Fn(&mut dyn FnMut(usize))) -> Vec<u32> {
    let mut starts = vec![0u32; rows + 1];
    each(&mut |r| starts[r + 1] += 1);
    for i in 0..rows {
        starts[i + 1] += starts[i];
    }
    starts
}

impl Matrix {
    /// The matrix of `n` nodes with a conductance between each pair in `links` and one from node to
    /// ground in `ground`. A pair may come up several times. The diagonal comes first in every row.
    pub fn new(n: usize, links: &[(u32, u32, f64)], ground: Vec<f64>) -> Matrix {
        let mut diagonal = ground;
        let real = || links.iter().filter(|l| l.0 != l.1);
        let starts = starts_of(n, |count| real().for_each(|l| { count(l.0 as usize); count(l.1 as usize) }));
        let mut next = starts.clone();
        let mut loose = vec![(0u32, 0.0f64); starts[n] as usize];
        for &(a, b, g) in real() {
            for (r, c) in [(a, b), (b, a)] {
                diagonal[r as usize] += g;
                loose[next[r as usize] as usize] = (c, -g);
                next[r as usize] += 1;
            }
        }
        let mut m = Matrix { columns_count: n, starts: vec![0], ..Matrix::default() };
        for i in 0..n {
            m.columns.push(i as u32);
            m.values.push(diagonal[i]);
            let row = &mut loose[starts[i] as usize..starts[i + 1] as usize];
            // Stable, so that equal pairs are added up in the order they came in.
            row.sort_by_key(|e| e.0);
            let mut last = u32::MAX;
            for &(c, v) in row.iter() {
                if c == last {
                    *m.values.last_mut().expect("the pair before") += v;
                } else {
                    m.columns.push(c);
                    m.values.push(v);
                    last = c;
                }
            }
            m.starts.push(m.columns.len() as u32);
        }
        m
    }

    fn rows(&self) -> usize {
        self.starts.len() - 1
    }

    fn row(&self, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let r = self.starts[i] as usize..self.starts[i + 1] as usize;
        self.columns[r.clone()].iter().map(|&c| c as usize).zip(self.values[r].iter().copied())
    }

    /// The first entry of a row, which is the diagonal in every matrix that is solved here.
    fn diagonal(&self, i: usize) -> f64 {
        self.values[self.starts[i] as usize]
    }

    fn times(&self, x: &[f64], out: &mut [f64]) {
        for (i, o) in out.iter_mut().enumerate() {
            *o = self.row(i).map(|(j, v)| v * x[j]).sum();
        }
    }

    fn transposed(&self) -> Matrix {
        let starts = starts_of(self.columns_count, |count| self.columns.iter().for_each(|&c| count(c as usize)));
        let mut next = starts.clone();
        let mut m = Matrix { columns_count: self.rows(), columns: vec![0; self.columns.len()], values: vec![0.0; self.values.len()], starts };
        for i in 0..self.rows() {
            for (j, v) in self.row(i) {
                let at = &mut next[j];
                m.columns[*at as usize] = i as u32;
                m.values[*at as usize] = v;
                *at += 1;
            }
        }
        m
    }

    /// The product with another matrix. With `square`, the diagonal comes first in every row.
    fn product(&self, other: &Matrix, square: bool) -> Matrix {
        let mut m = Matrix { columns_count: other.columns_count, starts: vec![0], ..Matrix::default() };
        // Where in the row being made each column stands.
        let mut place = vec![u32::MAX; other.columns_count];
        for i in 0..self.rows() {
            let from = m.columns.len();
            if square {
                place[i] = from as u32;
                m.columns.push(i as u32);
                m.values.push(0.0);
            }
            for (k, v) in self.row(i) {
                for (j, w) in other.row(k) {
                    if place[j] == u32::MAX {
                        place[j] = m.columns.len() as u32;
                        m.columns.push(j as u32);
                        m.values.push(v * w);
                    } else {
                        m.values[place[j] as usize] += v * w;
                    }
                }
            }
            m.columns[from..].iter().for_each(|&c| place[c as usize] = u32::MAX);
            m.starts.push(m.columns.len() as u32);
        }
        m
    }
}

// ---------------------------------------------------------------------------------------------
// Multigrid

/// A node hangs on another when the conductance between them is at least this part of the largest it
/// has. Measured by its own connections: a sliver of copper hangs on what it touches, however little
/// that is for the other side.
const STRONG: f64 = 0.25;
/// How far the values of a coarse node are smoothed into the fine ones: two thirds is right for the
/// matrix of a network, whose scaled eigenvalues are never above 2.
const SMOOTH: f64 = 2.0 / 3.0;
/// A node with more neighbours than this is not smoothed: it would tie every one of them to every other on
/// the next level. The housing of a part is one. That changes how fast the answer is reached, not the answer.
const HUB: usize = 200;
/// From this size on the equations are solved outright.
const SMALL: usize = 120;

/// Group the nodes: every group is a node with its strong neighbours, or what is left between groups.
/// Nodes without any strong connection are in none: smoothing settles them.
fn groups(a: &Matrix) -> (Vec<u32>, usize) {
    const NONE: u32 = u32::MAX;
    let n = a.rows();
    let largest: Vec<f64> = (0..n).map(|i| a.row(i).skip(1).map(|e| e.1).fold(0.0, f64::min)).collect();
    // A node held firmly by what is outside the equations needs no group.
    let strong = |i: usize| {
        let least = if largest[i] < -1e-3 * a.diagonal(i) { STRONG * largest[i] } else { f64::NEG_INFINITY };
        a.row(i).skip(1).filter(move |&(_, v)| v < 0.0 && v <= least)
    };
    let mut group = vec![NONE; n];
    let mut count = 0;
    for i in 0..n {
        if group[i] == NONE && strong(i).all(|(j, _)| group[j] == NONE) && strong(i).next().is_some() {
            group[i] = count;
            strong(i).for_each(|(j, _)| group[j] = count);
            count += 1;
        }
    }
    // What touches a group joins the one it is most firmly connected to.
    let made = group.clone();
    for i in (0..n).filter(|&i| made[i] == NONE) {
        let best = strong(i).filter(|&(j, _)| made[j] != NONE).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((j, _)) = best {
            group[i] = made[j];
        }
    }
    for i in 0..n {
        if group[i] == NONE && strong(i).next().is_some() {
            group[i] = count;
            for (j, _) in strong(i) {
                if group[j] == NONE {
                    group[j] = count;
                }
            }
            count += 1;
        }
    }
    (group, count as usize)
}

/// How the values of the groups act on the nodes: the same for all nodes of a group, then smoothed.
fn spreading(a: &Matrix, group: &[u32], count: usize) -> Matrix {
    let mut p = Matrix { columns_count: count, starts: vec![0], ..Matrix::default() };
    let mut row: Vec<(u32, f64)> = Vec::new();
    for i in 0..a.rows() {
        row.clear();
        let mut add = |g: u32, v: f64| {
            if g != u32::MAX {
                match row.iter_mut().find(|e| e.0 == g) {
                    Some(e) => e.1 += v,
                    None => row.push((g, v)),
                }
            }
        };
        if group[i] != u32::MAX {
            add(group[i], 1.0);
            if a.row(i).nth(HUB).is_none() {
                let scale = SMOOTH / a.diagonal(i);
                a.row(i).for_each(|(j, v)| add(group[j], -scale * v));
            }
        }
        p.columns.extend(row.iter().map(|e| e.0));
        p.values.extend(row.iter().map(|e| e.1));
        p.starts.push(p.columns.len() as u32);
    }
    p
}

struct Level {
    a: Matrix,
    /// From the next level to this one.
    p: Matrix,
    x: Vec<f64>,
    b: Vec<f64>,
}

/// The last level: a dense Cholesky factor.
struct Dense {
    n: usize,
    l: Vec<f64>,
}

impl Dense {
    fn new(a: &Matrix) -> Dense {
        let n = a.rows();
        let mut l = vec![0.0; n * n];
        for i in 0..n {
            a.row(i).for_each(|(j, v)| l[i * n + j] = v);
        }
        for i in 0..n {
            for j in 0..=i {
                let sum = l[i * n + j] - (0..j).map(|k| l[i * n + k] * l[j * n + k]).sum::<f64>();
                l[i * n + j] = if i == j { sum.max(a.diagonal(i) * 1e-13).max(f64::MIN_POSITIVE).sqrt() } else { sum / l[j * n + j] };
            }
        }
        Dense { n, l }
    }

    fn solve(&self, b: &[f64], x: &mut [f64]) {
        let n = self.n;
        for i in 0..n {
            x[i] = (b[i] - (0..i).map(|k| self.l[i * n + k] * x[k]).sum::<f64>()) / self.l[i * n + i];
        }
        for i in (0..n).rev() {
            x[i] = (x[i] - (i + 1..n).map(|k| self.l[k * n + i] * x[k]).sum::<f64>()) / self.l[i * n + i];
        }
    }
}

/// One round of Gauss-Seidel, in one direction or the other.
fn smooth(a: &Matrix, b: &[f64], x: &mut [f64], back: bool) {
    let n = x.len();
    for k in 0..n {
        let i = if back { n - 1 - k } else { k };
        let rest: f64 = a.row(i).skip(1).map(|(j, v)| v * x[j]).sum();
        x[i] = (b[i] - rest) / a.diagonal(i);
    }
}

#[derive(Default)]
struct Grids {
    levels: Vec<Level>,
    /// The matrix that has no coarser one yet, while the levels are being made.
    next: Option<Matrix>,
    last: Option<Dense>,
}

impl Grids {
    /// Make one more level. Returns whether that was the last.
    fn grow(&mut self) -> bool {
        let Some(a) = self.next.take() else { return true };
        let (group, count) = groups(&a);
        // Where nothing can be put together any more, the smoother does the rest.
        if a.rows() <= SMALL || count == 0 || count * 10 > a.rows() * 9 {
            if a.rows() <= 4 * SMALL {
                self.last = Some(Dense::new(&a));
            }
            let n = a.rows();
            self.levels.push(Level { a, p: Matrix::default(), x: vec![0.0; n], b: vec![0.0; n] });
            return true;
        }
        let p = spreading(&a, &group, count);
        let r = p.transposed();
        self.next = Some(r.product(&a.product(&p, false), true));
        let n = a.rows();
        self.levels.push(Level { a, p, x: vec![0.0; n], b: vec![0.0; n] });
        false
    }

    /// An estimate of the solution for the right-hand side in `levels[0].b`, into `levels[0].x`.
    fn cycle(&mut self) {
        let count = self.levels.len();
        for k in 0..count {
            let (this, rest) = self.levels[k..].split_first_mut().expect("counted");
            this.x.fill(0.0);
            let Some(next) = rest.first_mut() else {
                match &self.last {
                    Some(d) => d.solve(&this.b, &mut this.x),
                    None => (0..8).for_each(|i| smooth(&this.a, &this.b, &mut this.x, i >= 4)),
                }
                break;
            };
            smooth(&this.a, &this.b, &mut this.x, false);
            // What is left goes to the next level.
            next.b.fill(0.0);
            for i in 0..this.x.len() {
                let left = this.b[i] - this.a.row(i).map(|(j, v)| v * this.x[j]).sum::<f64>();
                this.p.row(i).for_each(|(j, v)| next.b[j] += v * left);
            }
        }
        for k in (0..count - 1).rev() {
            let (this, rest) = self.levels[k..].split_first_mut().expect("counted");
            for i in 0..this.x.len() {
                this.x[i] += this.p.row(i).map(|(j, v)| v * rest[0].x[j]).sum::<f64>();
            }
            smooth(&this.a, &this.b, &mut this.x, true);
        }
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// A solution on its way.
pub(crate) struct Solver {
    grids: Grids,
    ready: bool,
    pub x: Vec<f64>,
    r: Vec<f64>,
    p: Vec<f64>,
    q: Vec<f64>,
    rz: f64,
    first: f64,
    pub rounds: usize,
    /// How small what is left has to get, as a part of what it was.
    pub enough: f64,
}

/// The usual [`Solver::enough`].
const ENOUGH: f64 = 1e-8;
const MOST_ROUNDS: usize = 2_000;

impl Solver {
    pub fn new(a: Matrix, b: Vec<f64>) -> Solver {
        let n = b.len();
        let grids = Grids { next: Some(a), ..Default::default() };
        Solver { grids, ready: false, x: vec![0.0; n], r: b, p: vec![0.0; n], q: vec![0.0; n], rz: 0.0, first: 0.0, rounds: 0, enough: ENOUGH }
    }

    /// `z` for the remainder `r`, in the first level.
    fn estimate(&mut self) -> f64 {
        self.grids.levels[0].b.copy_from_slice(&self.r);
        self.grids.cycle();
        dot(&self.r, &self.grids.levels[0].x)
    }

    /// A piece of the work: a level of the grids, or a round. Returns how far it is, 1 when it is there.
    pub fn round(&mut self) -> f64 {
        if self.x.is_empty() {
            return 1.0;
        }
        if !self.ready {
            if self.grids.grow() {
                self.rz = self.estimate();
                self.first = self.rz;
                self.p.copy_from_slice(&self.grids.levels[0].x);
                self.ready = true;
            }
            return 0.02 * self.grids.levels.len().min(10) as f64;
        }
        if self.first.is_nan() || self.first <= 0.0 || self.rz <= self.first * self.enough * self.enough || self.rounds >= MOST_ROUNDS {
            return 1.0;
        }
        self.rounds += 1;
        self.grids.levels[0].a.times(&self.p, &mut self.q);
        let step = self.rz / dot(&self.p, &self.q);
        for i in 0..self.x.len() {
            self.x[i] += step * self.p[i];
            self.r[i] -= step * self.q[i];
        }
        let rz = self.estimate();
        let keep = rz / self.rz;
        self.rz = rz;
        let z = &self.grids.levels[0].x;
        for i in 0..self.p.len() {
            self.p[i] = z[i] + keep * self.p[i];
        }
        // The remainder falls evenly on a logarithmic scale, more or less.
        let mut left = self.rz / self.first;
        let mut halvings = 0.0f64;
        while left < 1.0 && halvings < 53.0 {
            left *= 2.0;
            halvings += 1.0;
        }
        0.2 + 0.79 * halvings / 53.2
    }

    /// Whether it got there within the rounds allowed.
    pub fn settled(&self) -> bool {
        self.rounds < MOST_ROUNDS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ladder of resistors solved by hand: 1 A into the far end of n resistors of 1 Ω in series.
    #[test]
    fn a_chain_of_resistors() {
        let n = 50;
        let links: Vec<(u32, u32, f64)> = (1..n as u32).map(|i| (i, i - 1, 1.0)).collect();
        let mut ground = vec![0.0; n];
        ground[0] = 1.0;
        let mut b = vec![0.0; n];
        b[n - 1] = 1.0;
        let mut s = Solver::new(Matrix::new(n, &links, ground), b);
        while s.round() < 1.0 {}
        for (i, x) in s.x.iter().enumerate() {
            assert!((x - (i + 1) as f64).abs() < 1e-9, "{i}: {x}");
        }
        assert!(s.rounds <= 2, "so few are solved outright");
    }

    #[test]
    fn a_grid_balances_at_every_node() {
        let n = 40u32;
        let at = |x: u32, y: u32| (x * 7 + y * n * 11) % (n * n);
        let mut links = Vec::new();
        for x in 0..n {
            for y in 0..n {
                if x > 0 {
                    links.push((at(x, y), at(x - 1, y), 1.0 + (x % 3) as f64));
                }
                if y > 0 {
                    // The same pair twice counts as both.
                    links.push((at(x, y), at(x, y - 1), 0.5));
                    links.push((at(x, y - 1), at(x, y), 0.25));
                }
            }
        }
        let count = (n * n) as usize;
        let mut seen: Vec<u32> = (0..n).flat_map(|x| (0..n).map(move |y| at(x, y))).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), count);
        let mut ground = vec![0.0; count];
        ground[5] = 2.0;
        let mut b = vec![0.0; count];
        b[800] = 3.0;
        let mut s = Solver::new(Matrix::new(count, &links, ground), b.clone());
        while s.round() < 1.0 {}
        let mut out: Vec<f64> = b.iter().map(|v| -v).collect();
        out[5] += 2.0 * s.x[5];
        for (a, b, g) in links {
            let i = g * (s.x[a as usize] - s.x[b as usize]);
            out[a as usize] += i;
            out[b as usize] -= i;
        }
        assert!(s.settled() && out.iter().all(|v| v.abs() < 1e-7), "{out:?}");
        assert!((s.x[5] - 1.5).abs() < 1e-8);
    }

    /// The chip over a board: one node linked to a quarter of all others. It must not link everything with
    /// everything in the coarse equations, and the answer stays exact.
    #[test]
    fn a_node_with_links_to_very_many() {
        let n = 60u32;
        let hub = n * n;
        let at = |x: u32, y: u32| x + y * n;
        let mut links: Vec<(u32, u32, f64)> = (0..n).flat_map(|x| (1..n).flat_map(move |y| [(at(x, y), at(x, y - 1), 1.0), (at(y, x), at(y - 1, x), 1.0)])).collect();
        links.extend((0..n / 2).flat_map(|x| (0..n / 2).map(move |y| (at(x, y), hub, 0.01))));
        let count = hub as usize + 1;
        let mut ground = vec![0.001; count];
        ground[count - 1] = 0.0;
        let mut b = vec![0.0; count];
        b[count - 1] = 1.0;
        let a = Matrix::new(count, &links, ground.clone());
        let group: Vec<u32> = (0..count as u32).map(|i| i / 9).collect();
        let p = spreading(&a, &group, count / 9 + 1);
        assert_eq!(p.row(count - 1).count(), 1);
        let mut s = Solver::new(a, b.clone());
        while s.round() < 1.0 {}
        let mut out: Vec<f64> = s.x.iter().zip(&ground).zip(&b).map(|((x, g), b)| x * g - b).collect();
        for (a, b, g) in links {
            let i = g * (s.x[a as usize] - s.x[b as usize]);
            out[a as usize] += i;
            out[b as usize] -= i;
        }
        assert!(s.settled() && out.iter().all(|v| v.abs() < 1e-7));
        assert!(s.rounds < 40, "{}", s.rounds);
    }

    /// Ten times as many nodes take about as many rounds: the reason for all of the above.
    #[test]
    fn the_rounds_hardly_grow_with_the_size() {
        let rounds = |n: u32| {
            let at = |x: u32, y: u32| x + y * n;
            let links: Vec<(u32, u32, f64)> = (0..n).flat_map(|x| (1..n).flat_map(move |y| [(at(x, y), at(x, y - 1), 1.0), (at(y, x), at(y - 1, x), 1.0)])).collect();
            let mut ground = vec![0.0; (n * n) as usize];
            ground[0] = 1.0;
            let mut b = ground.clone();
            b[0] = 0.0;
            *b.last_mut().unwrap() = 1.0;
            let mut s = Solver::new(Matrix::new(ground.len(), &links, ground), b);
            while s.round() < 1.0 {}
            s.rounds
        };
        let (small, large) = (rounds(40), rounds(130));
        assert!(small < 30 && large < 40, "{small} and {large}");
    }
}
