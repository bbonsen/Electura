//! The search for a way: A* over the grid, in pieces, so that it can be stopped at any time.
//!
//! Costs are whole numbers, ten for a step to the side, so that the way found does not depend on how a
//! platform rounds.

use crate::access::Access;
use crate::ground::{code, Ground, CLOSED};
use crate::space::{P, STEPS};
use crate::wires::Wires;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// What counts as an obstacle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Tracks of other nets can be crossed at a price: they are taken out and routed again.
    Push,
    /// Tracks of other nets can be crossed at a price, and stay: a place in dispute costs the same for
    /// all, until nobody is in anybody's way.
    Share,
    /// Nothing is crossed.
    Keep,
    /// Everything can be crossed, to find out what is in the way.
    Ask,
}

/// How dear things are, in tenths of a step.
#[derive(Clone, Copy, Debug)]
pub struct Prices {
    /// A via.
    pub via: u32,
    /// More for a step against the direction of a layer, in tenths of the step.
    pub across: u32,
    /// A place that another net has taken.
    pub taken: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// The places from start to end.
    pub places: Vec<usize>,
    pub start: Access,
    /// Not given where it ends in poured copper.
    pub end: Option<Access>,
    pub cost: u32,
}

pub enum State {
    Working,
    Found(Way),
    Nothing,
}

const START: u8 = 255;
/// `from` of a place that was reached by a via from layer `n`: this plus `n`.
const VIA: u8 = 8;
/// Boxes around the goals that are looked at one by one.
const BOXES: usize = 8;

pub struct Search {
    cost: Vec<u32>,
    from: Vec<u8>,
    /// The number of the search that `cost` and `from` are of; the same for places that are goals, and
    /// for points where the net has a hole already.
    seen: Vec<u32>,
    goal: Vec<u32>,
    drilled: Vec<u32>,
    now: u32,
    open: BinaryHeap<Reverse<u64>>,
    net: usize,
    mode: Mode,
    prices: Prices,
    starts: HashMap<usize, Access>,
    goals: HashMap<usize, Access>,
    pieces: Vec<bool>,
    boxes: Vec<[i32; 4]>,
    /// Goals behind a stub that crosses something: the price, and the best way in so far.
    behind: HashMap<usize, u32>,
    /// How often places were in dispute, for a track and for a via.
    pub history: Vec<u16>,
    pub history_via: Vec<u16>,
}

impl Search {
    pub fn new(g: &Ground) -> Search {
        let n = g.places();
        Search {
            cost: vec![0; n],
            from: vec![0; n],
            seen: vec![0; n],
            goal: vec![0; n],
            drilled: vec![0; g.space.per_layer],
            now: 0,
            open: BinaryHeap::new(),
            net: 0,
            mode: Mode::Keep,
            prices: Prices { via: 0, across: 0, taken: 0 },
            starts: HashMap::new(),
            goals: HashMap::new(),
            pieces: Vec::new(),
            boxes: Vec::new(),
            behind: HashMap::new(),
            history: vec![0; n],
            history_via: vec![0; g.space.per_layer],
        }
    }

    /// Set out from `starts` to any of `goals` or a piece of poured copper in `pieces`. `goals` come in
    /// groups that are near each other. `holes` are the vias the net has already. The wires of the net
    /// are not to be counted on the grid meanwhile.
    #[allow(clippy::too_many_arguments)]
    pub fn begin(&mut self, g: &Ground, wires: &Wires, net: usize, mode: Mode, prices: Prices, starts: Vec<Access>, goals: Vec<Vec<Access>>, pieces: Vec<bool>, holes: &[P]) {
        self.now += 1;
        (self.net, self.mode, self.prices, self.pieces) = (net, mode, prices, pieces);
        self.open.clear();
        self.starts.clear();
        self.goals.clear();
        self.behind.clear();
        for h in holes {
            let hole = electura_core::board::Shape::circle(h[0], h[1], g.via_drill / 2.0);
            g.space.cover(&hole, g.via_drill / 2.0 + g.hole_gap, |n| self.drilled[n] = self.now);
        }
        self.boxes = goals.iter().filter(|v| !v.is_empty()).map(|v| self.around(g, v.iter().map(|a| a.place % g.space.per_layer))).collect();
        for (k, _) in self.pieces.iter().enumerate().filter(|(_, on)| **on) {
            let ring = g.pieces[k].rings.first();
            self.boxes.push(match ring {
                Some(r) => {
                    let b = electura_core::geom::points_box(r);
                    let corner = |p: P| g.space.nearest(p);
                    match (corner([b[0], b[1]]), corner([b[2], b[3]])) {
                        (Some(a), Some(c)) => self.around(g, [a, c].into_iter()),
                        _ => [0, 0, g.space.w as i32, g.space.h as i32],
                    }
                }
                None => [0, 0, g.space.w as i32, g.space.h as i32],
            });
        }
        if self.boxes.len() > BOXES {
            self.boxes = vec![self.boxes.iter().fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])];
        }
        for a in goals.into_iter().flatten() {
            let Some(price) = self.stub_price(g, wires, &a) else { continue };
            let known = self.behind.get(&a.place).copied();
            if known.is_none_or(|k| price < k) {
                self.behind.insert(a.place, price);
                self.goal[a.place] = self.now;
                self.goals.insert(a.place, a);
            }
        }
        for a in starts {
            let Some(price) = self.stub_price(g, wires, &a) else { continue };
            if self.seen[a.place] == self.now && self.cost[a.place] <= price {
                continue;
            }
            self.reach(g, a.place, price, START);
            self.starts.insert(a.place, a);
        }
    }

    fn around(&self, g: &Ground, points: impl Iterator<Item = usize>) -> [i32; 4] {
        let w = g.space.w;
        points.fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |b, n| {
            let (x, y) = ((n % w) as i32, (n / w) as i32);
            [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
        })
    }

    /// What it costs to use a stub, or `None` when it cannot be used.
    fn stub_price(&self, g: &Ground, wires: &Wires, a: &Access) -> Option<u32> {
        let layer = a.place - a.place % g.space.per_layer;
        let taken = &wires.tracks[g.nets[self.net].profile];
        let mut price = 0;
        let mut length = 0.0;
        for s in a.stub.windows(2) {
            length += crate::space::dist(s[0], s[1]);
            // The last point is on the grid and counts by itself.
            for (n, _) in g.space.along(s[0], s[1]) {
                if layer + n != a.place {
                    price += self.more(layer + n, taken);
                }
            }
        }
        price += self.more(a.place, taken);
        if self.mode == Mode::Keep && taken[a.place] > 0 {
            return None;
        }
        Some(price + (length / g.space.pitch * 10.0) as u32)
    }

    /// What a place costs on top because another net has taken it, or because it was in dispute.
    fn more(&self, place: usize, taken: &[u16]) -> u32 {
        match self.mode {
            Mode::Push if taken[place] > 0 => self.prices.taken + 4 * self.history[place] as u32,
            Mode::Push => self.history[place] as u32 / 4,
            Mode::Share => self.history[place] as u32 + if taken[place] > 0 { self.prices.taken } else { 0 },
            Mode::Ask if taken[place] > 0 => self.prices.taken,
            _ => 0,
        }
    }

    fn rest(&self, g: &Ground, place: usize) -> u32 {
        let n = place % g.space.per_layer;
        let (x, y) = ((n % g.space.w) as i32, (n / g.space.w) as i32);
        let to = |b: &[i32; 4]| {
            let (dx, dy) = ((b[0] - x).max(x - b[2]).max(0) as u32, (b[1] - y).max(y - b[3]).max(0) as u32);
            10 * dx.max(dy) + 4 * dx.min(dy)
        };
        self.boxes.iter().map(to).min().unwrap_or(0)
    }

    fn reach(&mut self, g: &Ground, place: usize, cost: u32, from: u8) {
        if self.seen[place] == self.now && self.cost[place] <= cost {
            return;
        }
        self.seen[place] = self.now;
        self.cost[place] = cost;
        self.from[place] = from;
        let rest = self.rest(g, place);
        self.open.push(Reverse(((cost + rest) as u64) << 32 | place as u64));
    }

    /// Look at up to `count` places.
    pub fn run(&mut self, g: &Ground, wires: &Wires, count: usize) -> State {
        let per = g.space.per_layer;
        let (w, h) = (g.space.w as i32, g.space.h as i32);
        let profile = g.nets[self.net].profile;
        let (fixed, fixed_via) = (&g.tracks[profile], &g.vias[profile]);
        let (taken, taken_via) = (&wires.tracks[profile], &wires.vias[profile]);
        let own = code(Some(self.net));
        let (mode, prices, now) = (self.mode, self.prices, self.now);
        for _ in 0..count {
            let Some(Reverse(next)) = self.open.pop() else { return State::Nothing };
            let (f, place) = ((next >> 32) as u32, (next & 0xFFFF_FFFF) as usize);
            if place >= g.places() {
                // The far end of a stub.
                return State::Found(self.way(g, place - g.places(), f));
            }
            let cost = self.cost[place];
            if f > cost + self.rest(g, place) {
                continue;
            }
            if self.goal[place] == now {
                match self.behind.get(&place).copied().unwrap_or(0) {
                    0 => return State::Found(self.way(g, place, cost)),
                    more => self.open.push(Reverse(((cost + more) as u64) << 32 | (g.places() + place) as u64)),
                }
            }
            let piece = g.poured[place];
            if piece > 0 && self.pieces.get(piece as usize - 1) == Some(&true) && taken[place] == 0 {
                return State::Found(self.way(g, place, cost));
            }

            let (layer, n) = (place / per, place % per);
            let (x, y) = (n as i32 % w, n as i32 / w);
            let from = self.from[place];
            for (d, &(dx, dy)) in STEPS.iter().enumerate() {
                let (u, v) = (x + dx, y + dy);
                if u < 0 || v < 0 || u >= w || v >= h {
                    continue;
                }
                let to = layer * per + (v * w + u) as usize;
                let who = fixed[to];
                let mut price = if d % 2 == 0 { 10 } else { 14 };
                if who != 0 && who != own {
                    if mode != Mode::Ask {
                        continue;
                    }
                    price += 300;
                }
                // Even layers go to the sides, odd ones up and down.
                let turned = (d + if layer % 2 == 0 { 0 } else { 2 }) % 4;
                price += match turned {
                    0 => 0,
                    2 => prices.across,
                    _ => prices.across / 2,
                };
                if taken[to] > 0 && mode == Mode::Keep {
                    continue;
                }
                price += self.more(to, taken);
                let over = g.poured[to];
                if over > 0 && g.pieces[over as usize - 1].net != self.net {
                    // A track cuts the poured copper. On an inner layer that is mostly a whole plane.
                    price += if layer == 0 || layer + 1 == g.space.layers { 4 } else { 40 };
                }
                if from < VIA {
                    price += match (d as i32 - from as i32).rem_euclid(8) {
                        0 => 0,
                        1 | 7 => 3,
                        2 | 6 => 12,
                        _ => 80,
                    };
                }
                self.reach(g, to, cost + price, d as u8);
            }

            if from >= VIA && from != START || g.space.layers < 2 {
                continue;
            }
            let who = fixed_via[n];
            let mut price = prices.via;
            if who != 0 && who != own || self.drilled[n] == now {
                if mode != Mode::Ask || who == CLOSED && self.drilled[n] == now {
                    continue;
                }
                price += 2000;
            }
            if taken_via[n] > 0 {
                if mode == Mode::Keep {
                    continue;
                }
                price += if mode == Mode::Share { 2 * prices.taken + self.history_via[n] as u32 } else { 6 * prices.taken + 4 * self.history_via[n] as u32 };
            } else if matches!(mode, Mode::Push | Mode::Share) {
                price += self.history_via[n] as u32;
            }
            for l in (0..g.space.layers).filter(|&l| l != layer) {
                let to = l * per + n;
                let who = fixed[to];
                if who != 0 && who != own && mode != Mode::Ask {
                    continue;
                }
                let more = self.more(to, taken);
                self.reach(g, to, cost + price + more, VIA + layer as u8);
            }
        }
        State::Working
    }

    fn way(&self, g: &Ground, end: usize, cost: u32) -> Way {
        let mut places = vec![end];
        let mut at = end;
        loop {
            let from = self.from[at];
            at = match from {
                START => break,
                d if d < VIA => {
                    let (dx, dy) = STEPS[d as usize];
                    (at as i64 - (dy as i64 * g.space.w as i64 + dx as i64)) as usize
                }
                l => at % g.space.per_layer + (l - VIA) as usize * g.space.per_layer,
            };
            places.push(at);
        }
        places.reverse();
        let end = if self.goal[end] == self.now { self.goals.get(&end).cloned() } else { None };
        Way { start: self.starts[&at].clone(), places, end, cost }
    }
}
