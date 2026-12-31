//! An arrangement of the components, what it costs, and what a move would change about that.
//!
//! The cost is in millimetres of connection. Everything else is weighed against them:
//!
//! | Part | Cost |
//! |---|---|
//! | connections | length of the shortest tree over the pads of each net, less for ground and planes |
//! | crossings | [`CROSSING`] for each two connections that cross |
//! | overlap | rises during the search until nothing overlaps; in the end it is forbidden |
//! | room | how far two components are short of the distance they would like |
//! | decoupling | distance from the capacitor to its pin, steep beyond [`CLOSE`] |
//! | edge | distance of connectors to the edge, of mounting holes to a corner |
//! | sheets | how far the components of one sheet are scattered |

use crate::area::{apart, grown, Box4};
use crate::num::{cross, dist};
use crate::problem::{shifted, Problem, Role};
use electura_core::geom::points_box;

/// Two connections that cross need a via or a detour.
const CROSSING: f64 = 2.5;
/// Per millimetre missing between two components.
const ROOM: f64 = 2.5;
/// A capacitor should be closer to its pin than this, in millimetres.
const CLOSE: f64 = 2.6;
/// Beyond this it has missed its purpose; just under the 3 mm that are the aim.
const FAR: f64 = 2.95;
/// Like `CLOSE`, for one that serves a whole part.
const CLOSE_BULK: f64 = 6.0;
/// Per millimetre of scatter and component of a sheet.
const TOGETHER: f64 = 0.25;
/// Two neighbours in line.
const IN_LINE: f64 = 0.5;

#[derive(Clone, Copy, Debug)]
pub struct Move {
    pub item: usize,
    pub at: [f64; 2],
    pub turn: u8,
}

/// One connection still to be made: a straight line between two pins.
#[derive(Clone, Copy, Debug)]
struct Edge {
    a: usize,
    b: usize,
    p: [f64; 2],
    q: [f64; 2],
}

#[derive(Clone, Debug, Default)]
struct NetState {
    length: f64,
    edges: Vec<Edge>,
    bounds: Box4,
}

/// The connections of a net that a move takes away, brings and leaves.
#[derive(Default)]
struct Difference {
    net: usize,
    gone: Vec<Edge>,
    new: Vec<Edge>,
    kept: Vec<Edge>,
}

pub struct Engine {
    pub p: Problem,
    pub at: Vec<[f64; 2]>,
    pub turn: Vec<u8>,
    /// Items that take up room. During clearing up, those without a place yet do not.
    pub on: Vec<bool>,
    pub boxes: Vec<Box4>,
    pins: Vec<[f64; 2]>,
    nets: Vec<NetState>,
    /// What the crossings of each net cost: the most that a change to it can win.
    crossed: Vec<f64>,
    /// Per sheet: sums of x, y and of their squares.
    groups: Vec<[f64; 4]>,
    /// How strongly a connector is drawn to the edge.
    edge_pull: Vec<f64>,
    /// Cost of everything but overlaps and of the overlaps, as of the last [`Engine::recount`] and
    /// followed since.
    pub cost: f64,
    /// What overlap costs.
    pub overlap: f64,
    /// Reward neighbours that are in line.
    pub line_up: bool,
    moving: Vec<bool>,
    affected: Vec<bool>,
}

impl Engine {
    pub fn new(p: Problem) -> Engine {
        let n = p.items.len();
        let edge_pull = p.items.iter().map(|i| 2.0 + 1.2 * i.pins.len().min(20) as f64 * if i.nets.is_empty() { 0.0 } else { 1.0 }).collect();
        let mut e = Engine {
            at: p.items.iter().map(|i| i.home).collect(),
            turn: p.items.iter().map(|i| i.home_turn).collect(),
            on: vec![true; n],
            boxes: vec![[0.0; 4]; n],
            pins: vec![[0.0; 2]; p.pins.len()],
            nets: vec![NetState::default(); p.nets.len()],
            crossed: vec![0.0; p.nets.len()],
            groups: vec![[0.0; 4]; p.groups],
            edge_pull,
            cost: 0.0,
            overlap: 1.0,
            line_up: false,
            moving: vec![false; n],
            affected: vec![false; p.nets.len()],
            p,
        };
        for i in 0..n {
            e.set(i, e.at[i], e.turn[i]);
        }
        e.recount();
        e
    }

    fn set(&mut self, i: usize, at: [f64; 2], turn: u8) {
        self.at[i] = at;
        self.turn[i] = turn;
        let geo = &self.p.items[i].geo[turn as usize];
        self.boxes[i] = shifted(&geo.bounds, at);
        for (&pin, q) in self.p.items[i].pins.iter().zip(&geo.pins) {
            self.pins[pin] = [q[0] + at[0], q[1] + at[1]];
        }
    }

    pub fn centre(&self, i: usize) -> [f64; 2] {
        middle(&self.boxes[i])
    }

    /// Where the origin of an item goes for its box to have its middle there.
    pub fn origin_for(&self, i: usize, centre: [f64; 2], turn: u8) -> [f64; 2] {
        let m = middle(&self.p.items[i].geo[turn as usize].bounds);
        [centre[0] - m[0], centre[1] - m[1]]
    }

    pub fn pin(&self, pin: usize) -> [f64; 2] {
        self.pins[pin]
    }

    /// Put everything somewhere else at once.
    pub fn arrange(&mut self, at: &[[f64; 2]], turn: &[u8]) {
        for i in 0..self.at.len() {
            self.set(i, at[i], turn[i]);
        }
        self.recount();
    }

    /// Work the cost out from nothing.
    pub fn recount(&mut self) {
        let mut cost = 0.0;
        for n in 0..self.nets.len() {
            self.nets[n] = self.net_state(n);
            cost += self.nets[n].length * self.p.nets[n].weight;
        }
        self.crossed.fill(0.0);
        for a in 0..self.nets.len() {
            for b in a + 1..self.nets.len() {
                if apart(&self.nets[a].bounds, &self.nets[b].bounds) <= 0.0 {
                    let count: usize = self.nets[a].edges.iter().map(|e| crossings(e, &self.nets[b].edges)).sum();
                    let c = count as f64 * self.crossing(a, b);
                    self.crossed[a] += c;
                    self.crossed[b] += c;
                    cost += c;
                }
            }
        }
        self.groups.iter_mut().for_each(|g| *g = [0.0; 4]);
        for i in 0..self.at.len() {
            if let Some(g) = self.p.items[i].group {
                let c = self.centre(i);
                add(&mut self.groups[g], c, 1.0);
            }
        }
        cost += (0..self.groups.len()).map(|g| self.scatter(&self.groups[g])).sum::<f64>();
        let all: Vec<usize> = self.p.movable.clone();
        self.cost = cost + self.local(&all);
    }

    fn crossing(&self, a: usize, b: usize) -> f64 {
        CROSSING * self.p.nets[a].weight.min(self.p.nets[b].weight)
    }

    fn scatter(&self, s: &[f64; 4]) -> f64 {
        // Pairs of a sheet are counted by the spread around their middle.
        let n = s[3].max(1.0);
        TOGETHER * n * ((s[2] - (s[0] * s[0] + s[1] * s[1]) / n).max(0.0) / n).sqrt()
    }

    /// What the items cost by where they are, each pair once.
    fn local(&mut self, set: &[usize]) -> f64 {
        set.iter().for_each(|&i| self.moving[i] = true);
        let mut cost = 0.0;
        for &i in set {
            cost += self.alone(i);
            for &l in &self.p.items[i].links {
                let link = &self.p.links[l];
                if i == link.cap || !self.moving[link.cap] {
                    cost += self.link(l);
                }
            }
            if !self.on[i] {
                continue;
            }
            let b = self.boxes[i];
            for j in 0..self.boxes.len() {
                if j == i || !self.on[j] || (self.moving[j] && j < i) {
                    continue;
                }
                let o = &self.boxes[j];
                let (dx, dy) = ((b[0] - o[2]).max(o[0] - b[2]), (b[1] - o[3]).max(o[1] - b[3]));
                if dx > 4.5 || dy > 4.5 {
                    continue;
                }
                cost += self.pair(i, j, dx, dy);
            }
        }
        set.iter().for_each(|&i| self.moving[i] = false);
        cost
    }

    /// Two items whose boxes are `dx` and `dy` apart; negative where they overlap.
    fn pair(&self, i: usize, j: usize, dx: f64, dy: f64) -> f64 {
        let (a, b) = (&self.p.items[i], &self.p.items[j]);
        if a.sides & b.sides == 0 {
            return 0.0;
        }
        let gap = self.p.gap(i, j);
        let mut cost = 0.0;
        let depth = (gap - dx).min(gap - dy);
        if depth > 1e-9 {
            cost += self.overlap * (0.3 + depth);
        }
        let free = if dx <= 0.0 { dy.max(0.0) } else if dy <= 0.0 { dx } else { (dx * dx + dy * dy).sqrt() };
        let room = self.p.room(i, j);
        if free < room {
            cost += ROOM * (room - free);
        }
        if self.line_up && free < 2.5 {
            let (p, q) = (self.centre(i), self.centre(j));
            if (p[0] - q[0]).abs() < 1e-3 || (p[1] - q[1]).abs() < 1e-3 {
                cost -= IN_LINE;
            }
        }
        cost
    }

    /// Off the board, over tracks, away from the edge.
    fn alone(&self, i: usize) -> f64 {
        let item = &self.p.items[i];
        let b = self.boxes[i];
        let mut cost = 0.0;
        if self.on[i] {
            let out = self.p.region.outside(&grown(&b, item.margin.max(0.0)), item.sides);
            if out > 0.0 {
                cost += self.overlap * (0.3 + out / (b[2] - b[0]).max(b[3] - b[1]).max(0.1));
            }
            if self.p.copper.is_some() && self.p.hits_copper(i, self.at[i], self.turn[i]) {
                cost += self.overlap;
            }
        }
        cost += match item.role {
            Role::Part => 0.0,
            Role::Edge(Some(d)) => self.edge_pull[i] * self.p.region.to_edge(&b, (d + self.turn[i]) % 4).abs(),
            Role::Edge(None) => {
                let long = |d: u8| {
                    let (w, h) = (b[2] - b[0], b[3] - b[1]);
                    let (deep, wide) = if d.is_multiple_of(2) { (w, h) } else { (h, w) };
                    if deep > 1.5 * wide { 10.0 } else { 0.0 }
                };
                self.edge_pull[i] * (0..4).map(|d| self.p.region.to_edge(&b, d).abs() + long(d)).fold(f64::INFINITY, f64::min)
            }
            Role::Hole => {
                let near = |c: [f64; 2]| {
                    let (dx, dy) = ((b[0] - c[0]).abs().min((b[2] - c[0]).abs()), (b[1] - c[1]).abs().min((b[3] - c[1]).abs()));
                    dx + dy
                };
                2.0 * self.p.region.outer_corners().into_iter().map(near).fold(f64::INFINITY, f64::min)
            }
        };
        cost
    }

    /// Whether a capacitor that belongs right at its pin is not there.
    pub fn is_far(&self, l: usize) -> bool {
        let link = &self.p.links[l];
        let (cap, part) = (&self.p.items[link.cap], &self.p.items[link.part]);
        let here = self.on[link.cap] && self.on[link.part] && cap.movable && link.weight >= 1.0;
        here && dist(self.pins[cap.pins[link.cap_slot]], self.pins[part.pins[link.part_slot]]) > FAR
    }

    /// A capacitor and its pin.
    fn link(&self, l: usize) -> f64 {
        let link = &self.p.links[l];
        let (cap, part) = (&self.p.items[link.cap], &self.p.items[link.part]);
        let d = dist(self.pins[cap.pins[link.cap_slot]], self.pins[part.pins[link.part_slot]]);
        let limit = if link.weight < 1.0 { CLOSE_BULK } else { CLOSE };
        let mut cost = 1.5 * d + 15.0 * (d - limit).max(0.0) + if d > limit + (FAR - CLOSE) { 25.0 } else { 0.0 };
        if let Some((slot, grounds)) = &link.ground {
            let g = self.pins[cap.pins[*slot]];
            cost += 0.4 * grounds.iter().map(|s| dist(g, self.pins[part.pins[*s]])).fold(f64::INFINITY, f64::min);
        }
        cost * link.weight
    }

    /// The shortest tree over the pins of a net.
    fn net_state(&self, n: usize) -> NetState {
        let net = &self.p.nets[n];
        let count = net.pins.len();
        if net.large {
            // Half the way around the box, and more the more pins there are to reach.
            let pts: Vec<[f64; 2]> = net.pins.iter().map(|&p| self.pins[p]).collect();
            let b = points_box(&pts);
            return NetState { length: (b[2] - b[0] + b[3] - b[1]) * (count as f64).sqrt() / 2.0, edges: Vec::new(), bounds: [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY] };
        }
        let mut out = NetState { length: 0.0, edges: Vec::with_capacity(count - 1), bounds: [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY] };
        // Prim's algorithm: `best[k]` is the squared distance of pin k to the tree, and from where.
        let mut rest: Vec<(usize, f64, usize)> = net.pins[1..].iter().map(|&p| (p, f64::INFINITY, 0)).collect();
        let mut newest = net.pins[0];
        while !rest.is_empty() {
            let from = self.pins[newest];
            let island = self.p.pins[newest].island;
            let (mut next, mut least) = (0, f64::INFINITY);
            for (k, (pin, d, by)) in rest.iter_mut().enumerate() {
                let q = self.pins[*pin];
                let (dx, dy) = (q[0] - from[0], q[1] - from[1]);
                let joined = island.is_some() && island == self.p.pins[*pin].island;
                let square = if joined { -1.0 } else { dx * dx + dy * dy };
                if square < *d {
                    (*d, *by) = (square, newest);
                }
                if *d < least {
                    (next, least) = (k, *d);
                }
            }
            let (pin, square, by) = rest.swap_remove(next);
            if square >= 0.0 {
                let (p, q) = (self.pins[by], self.pins[pin]);
                out.length += square.sqrt();
                out.edges.push(Edge { a: by.min(pin), b: by.max(pin), p, q });
                let b = &mut out.bounds;
                *b = [b[0].min(p[0]).min(q[0]), b[1].min(p[1]).min(q[1]), b[2].max(p[0]).max(q[0]), b[3].max(p[1]).max(q[1])];
            }
            newest = pin;
        }
        out
    }

    /// Is everything that rules forbid absent from this place? `set` are the items on the move:
    /// they count with their new places.
    pub fn legal(&self, moves: &[Move]) -> bool {
        moves.iter().enumerate().all(|(k, m)| {
            let item = &self.p.items[m.item];
            let b = shifted(&item.geo[m.turn as usize].bounds, m.at);
            if !self.p.region.allows(&b, item.sides, item.margin) {
                return false;
            }
            let clear = |j: usize, o: &Box4| {
                let other = &self.p.items[j];
                if item.sides & other.sides == 0 {
                    return true;
                }
                let gap = item.gap.max(other.gap);
                let (dx, dy) = ((b[0] - o[2]).max(o[0] - b[2]), (b[1] - o[3]).max(o[1] - b[3]));
                dx >= gap || dy >= gap || (dx > 0.0 && dy > 0.0 && dx * dx + dy * dy >= gap * gap)
            };
            let among = moves[..k].iter().all(|o| clear(o.item, &shifted(&self.p.items[o.item].geo[o.turn as usize].bounds, o.at)));
            among
                && (0..self.boxes.len()).all(|j| !self.on[j] || moves.iter().any(|o| o.item == j) || clear(j, &self.boxes[j]))
                && !self.p.hits_copper(m.item, m.at, m.turn)
        })
    }

    pub fn is_legal(&self, i: usize) -> bool {
        self.legal(&[Move { item: i, at: self.at[i], turn: self.turn[i] }])
    }

    /// Whether a component may go there at all: with its middle on the board, where the way back is
    /// never lost, and no further than allowed.
    fn in_reach(&self, m: &Move) -> bool {
        let (c, b) = (middle(&shifted(&self.p.items[m.item].geo[m.turn as usize].bounds, m.at)), self.p.region.bounds);
        let inside = c[0] >= b[0] && c[0] <= b[2] && c[1] >= b[1] && c[1] <= b[3];
        inside && self.p.within.is_none_or(|w| dist(m.at, self.p.items[m.item].home) <= w + 1e-9)
    }

    /// What a move of one or more items would change, without making it. `None` when it breaks a
    /// rule, with `strict`, goes too far or adds more than `limit`.
    pub fn probe(&mut self, moves: &[Move], strict: bool, limit: f64) -> Option<f64> {
        let mut change = None;
        self.consider(moves, strict, limit, |d| {
            change = Some(d);
            false
        });
        change
    }

    /// Make a move of one or more items if it adds no more than `limit` to the cost. With `strict`, a
    /// move that breaks a rule is not even considered.
    pub fn attempt(&mut self, moves: &[Move], strict: bool, limit: f64) -> bool {
        self.consider(moves, strict, limit, |_| true)
    }

    fn consider(&mut self, moves: &[Move], strict: bool, limit: f64, take: impl FnOnce(f64) -> bool) -> bool {
        if !moves.iter().all(|m| self.in_reach(m)) || (strict && !self.legal(moves)) {
            return false;
        }
        let set: Vec<usize> = moves.iter().map(|m| m.item).collect();
        let mut delta = -self.local(&set);
        let old: Vec<Move> = set.iter().map(|&i| Move { item: i, at: self.at[i], turn: self.turn[i] }).collect();
        let centres: Vec<[f64; 2]> = set.iter().map(|&i| self.centre(i)).collect();
        for m in moves {
            self.set(m.item, m.at, m.turn);
        }
        delta += self.local(&set);

        // Sheets.
        let mut groups: Vec<(usize, [f64; 4])> = Vec::new();
        for (&i, &c) in set.iter().zip(&centres) {
            let Some(g) = self.p.items[i].group else { continue };
            let k = groups.iter().position(|x| x.0 == g).unwrap_or_else(|| {
                groups.push((g, self.groups[g]));
                groups.len() - 1
            });
            add(&mut groups[k].1, c, -1.0);
            add(&mut groups[k].1, self.centre(i), 1.0);
        }
        for (g, sums) in &groups {
            delta += self.scatter(sums) - self.scatter(&self.groups[*g]);
        }

        // Nets.
        let mut states: Vec<(usize, NetState)> = Vec::new();
        for &i in &set {
            for k in 0..self.p.items[i].nets.len() {
                let n = self.p.items[i].nets[k];
                if !self.affected[n] {
                    self.affected[n] = true;
                    let state = self.net_state(n);
                    delta += (state.length - self.nets[n].length) * self.p.nets[n].weight;
                    states.push((n, state));
                }
            }
        }
        // Counting crossings is most of the work. Often it is clear before that a move is no good:
        // it cannot win more than all the crossings its nets have now.
        const SLACK: f64 = 1e-6;
        let mut changes: Vec<(usize, usize, f64)> = Vec::new();
        let most: f64 = states.iter().map(|(n, _)| self.crossed[*n]).sum();
        let mut good = delta - most <= limit + SLACK;
        if good {
            set.iter().for_each(|&i| self.moving[i] = true);
            let differences: Vec<Difference> = states.iter().map(|(n, s)| self.difference(*n, s)).collect();
            set.iter().for_each(|&i| self.moving[i] = false);
            delta -= self.crossings_of(&differences, |d| &d.gone, -1.0, &mut changes);
            good = delta <= limit + SLACK;
            if good {
                delta += self.crossings_of(&differences, |d| &d.new, 1.0, &mut changes);
                good = delta <= limit;
            }
        }
        states.iter().for_each(|(n, _)| self.affected[*n] = false);

        if good && take(delta) {
            for (a, b, c) in changes {
                self.crossed[a] += c;
                self.crossed[b] += c;
            }
            self.cost += delta;
            for (n, state) in states {
                self.nets[n] = state;
            }
            for (g, sums) in groups {
                self.groups[g] = sums;
            }
            true
        } else {
            for m in &old {
                self.set(m.item, m.at, m.turn);
            }
            false
        }
    }

    fn difference(&self, n: usize, now: &NetState) -> Difference {
        let still = |e: &Edge| !self.moving[self.p.pins[e.a].item] && !self.moving[self.p.pins[e.b].item];
        let has = |list: &[Edge], e: &Edge| list.iter().any(|o| o.a == e.a && o.b == e.b);
        let before = &self.nets[n].edges;
        let mut d = Difference { net: n, ..Default::default() };
        for e in &now.edges {
            if still(e) && has(before, e) {
                d.kept.push(*e);
            } else {
                d.new.push(*e);
            }
        }
        d.gone = before.iter().filter(|e| !(still(e) && has(&now.edges, e))).copied().collect();
        d
    }

    /// What the crossings of the connections cost that a move takes away, or brings: with those that
    /// stay and among themselves. `changes` gets them net by net, times `sign`.
    fn crossings_of(&self, differences: &[Difference], which: impl Fn(&Difference) -> &Vec<Edge>, sign: f64, changes: &mut Vec<(usize, usize, f64)>) -> f64 {
        let mut total = 0.0;
        let mut note = |a: usize, b: usize, count: usize| {
            if count > 0 {
                let c = count as f64 * self.crossing(a, b);
                changes.push((a, b, sign * c));
                total += c;
            }
        };
        for (k, d) in differences.iter().enumerate() {
            let edges = which(d);
            if edges.is_empty() {
                continue;
            }
            let area = bounds_of(edges);
            for (m, state) in self.nets.iter().enumerate() {
                if !self.affected[m] && apart(&area, &state.bounds) <= 0.0 {
                    note(d.net, m, edges.iter().map(|e| crossings(e, &state.edges)).sum());
                }
            }
            for (l, o) in differences.iter().enumerate() {
                if l != k {
                    note(d.net, o.net, edges.iter().map(|e| crossings(e, &o.kept)).sum());
                }
                if l > k {
                    note(d.net, o.net, edges.iter().map(|e| crossings(e, which(o))).sum());
                }
            }
        }
        total
    }

    /// Length of the connections, for showing how the work goes.
    pub fn length(&self) -> f64 {
        self.nets.iter().map(|n| n.length).sum()
    }
}

pub fn middle(b: &Box4) -> [f64; 2] {
    [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
}

fn add(sums: &mut [f64; 4], c: [f64; 2], sign: f64) {
    sums[0] += sign * c[0];
    sums[1] += sign * c[1];
    sums[2] += sign * (c[0] * c[0] + c[1] * c[1]);
    sums[3] += sign;
}

fn bounds_of(edges: &[Edge]) -> Box4 {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for e in edges {
        b = [b[0].min(e.p[0]).min(e.q[0]), b[1].min(e.p[1]).min(e.q[1]), b[2].max(e.p[0]).max(e.q[0]), b[3].max(e.p[1]).max(e.q[1])];
    }
    b
}

fn crossings(e: &Edge, list: &[Edge]) -> usize {
    list.iter().filter(|o| cross(e.p, e.q, o.p, o.q)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::num::Rng;

    /// The cost followed move by move is the cost worked out from nothing.
    #[test]
    fn the_change_of_a_move_is_the_difference_of_the_costs() {
        let project = crate::tests_support::ring(14, 6);
        let netlist = electura_core::netlist::netlist(&project);
        let problem = Problem::new(&project, &netlist, &crate::Options::default()).unwrap();
        let mut e = Engine::new(problem);
        e.overlap = 5.0;
        e.line_up = true;
        e.recount();
        let mut rng = Rng::new(3);
        let mut made = 0;
        for round in 0..600 {
            let n = 1 + round % 3;
            let mut moves: Vec<Move> = Vec::new();
            for _ in 0..n {
                let item = e.p.movable[rng.below(e.p.movable.len())];
                if !moves.iter().any(|m| m.item == item) {
                    let snap = |v: f64| (v * 2.0).round() / 2.0;
                    moves.push(Move { item, at: [snap(rng.unit() * 40.0), snap(rng.unit() * 30.0)], turn: rng.below(4) as u8 });
                }
            }
            let before = e.cost;
            let change = e.probe(&moves, false, f64::INFINITY).unwrap();
            let limit = if rng.unit() < 0.5 { f64::INFINITY } else { 20.0 };
            let taken = e.attempt(&moves, false, limit);
            assert_eq!(taken, change <= limit, "round {round}");
            assert!((e.cost - before - if taken { change } else { 0.0 }).abs() < 1e-6);
            made += taken as usize;
            let (followed, crossed) = (e.cost, e.crossed.clone());
            e.recount();
            assert!((followed - e.cost).abs() < 1e-6, "round {round}: followed {followed}, counted {}", e.cost);
            assert!(crossed.iter().zip(&e.crossed).all(|(a, b)| (a - b).abs() < 1e-6), "round {round}");
        }
        assert!(made > 200);
    }
}
