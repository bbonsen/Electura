//! The search, as a job that can be moved on in steps and stopped.
//!
//! Each run goes through three phases:
//!
//! 1. **Arrange.** Simulated annealing with overlaps allowed: they get dearer while the search cools
//!    down, so that components can pass through each other first and part in the end.
//! 2. **Clear up.** What still breaks a rule is put on the nearest place where it does not, large
//!    components first. From here on every arrangement is legal.
//! 3. **Fine-tune.** Annealing at a low temperature with legal moves only.
//!
//! Small boards get several runs, the best one counts. An arrangement that was legal to begin with
//! is only given up for a better one.

use crate::area::{apart, Box4};
use crate::cluster::{self, Node};
use crate::engine::{Engine, Move};
use crate::num::{ln, quarter, tidy, Rng};
use crate::problem::{shifted, Problem, Role};
use crate::report::{self, Placed};
use crate::{Options, Start};
use electura_core::job::{Budget, Job, Progress};
use electura_core::netlist::{netlist, Netlist};
use electura_core::Project;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Moves per component at effort 1, over all runs.
const MOVES: f64 = 20_000.0;
/// Share of the moves that go to the first phase.
const ARRANGE: f64 = 0.65;
const ARRANGE_STAGES: usize = 70;
const TUNE_STAGES: usize = 30;
/// What an overlap costs at the start and at the end of the first phase, and afterwards.
const OVERLAP: (f64, f64) = (2.0, 60.0);
/// The largest group of components that is moved as a whole: a chip with what hangs on its pins.
const CLUSTER: usize = 24;
/// Moves between two looks at the clock.
const PIECE: usize = 8;

/// An arrangement worth keeping.
#[derive(Clone)]
struct Outcome {
    missing: usize,
    cost: f64,
    at: Vec<[f64; 2]>,
    turn: Vec<u8>,
    on: Vec<bool>,
}

impl Outcome {
    fn better_than(&self, other: &Outcome) -> bool {
        self.missing < other.missing || (self.missing == other.missing && self.cost < other.cost - 1e-6)
    }
}

/// Annealing: moves at one temperature after the other.
struct Anneal {
    strict: bool,
    stage: usize,
    stages: usize,
    /// Moves in a stage, moves made and moves accepted in this one.
    moves: usize,
    done: usize,
    accepted: usize,
    temperature: f64,
    cooling: f64,
    /// How far a component moves at most.
    window: f64,
}

/// Putting items on the nearest free place, one after the other.
struct Clearing {
    order: Vec<usize>,
    next: usize,
    /// Distance from where the item should be that is looked at now, in steps.
    ring: usize,
    found: Option<(usize, f64, Move)>,
    /// Places looked at for this item.
    tried: HashSet<(u64, u64, u8)>,
    failed: Vec<usize>,
    /// Where everything should be.
    from: (Vec<[f64; 2]>, Vec<u8>),
    tries: usize,
    best: Option<Outcome>,
    /// The last attempt for what found no place earlier.
    last: bool,
}

enum Phase {
    Begin,
    Arrange(Anneal),
    Clear(Box<Clearing>),
    Tune(Anneal),
    Done,
}

/// Places components; see the module description.
pub struct Placer {
    project: Project,
    netlist: Netlist,
    e: Engine,
    tree: Vec<Node>,
    /// Nodes of the tree that are moved as a whole.
    clusters: Vec<usize>,
    rng: Rng,
    grid: f64,
    phase: Phase,
    run: usize,
    runs: usize,
    /// Moves of one run, and moves made in all.
    moves: usize,
    made: usize,
    start: Option<Outcome>,
    best: Option<Outcome>,
}

impl Placer {
    /// Check the arguments and set the work up.
    pub fn new(project: &Project, options: &Options) -> Result<Placer, String> {
        let netlist = netlist(project);
        let problem = Problem::new(project, &netlist, options)?;
        let n = problem.movable.len();
        if n == 0 {
            let why = match problem.kept.first() {
                None => "every component of this choice is locked".to_string(),
                Some((r, why)) => format!("{r} stays because {why}{}", if problem.kept.len() > 1 { ", and others likewise" } else { "" }),
            };
            return Err(format!("There is nothing to place: {why}."));
        }
        let from_start = problem.start == Start::Current || problem.within.is_some();
        let runs = if from_start || n > 150 { 1 } else if n > 60 { 2 } else { 3 };
        let moves = (MOVES * options.effort.clamp(0.05, 20.0) * n as f64).clamp(30_000.0, 8_000_000.0) / runs as f64;
        let grid = match problem.within {
            Some(w) if w < 1.0 => 0.05,
            Some(w) if w < 3.0 => 0.1,
            _ => 0.25,
        };
        let mut e = Engine::new(problem);
        e.overlap = OVERLAP.1;
        e.line_up = true;
        e.recount();
        let legal = e.p.movable.iter().all(|&i| e.is_legal(i));
        let mut placer = Placer {
            project: project.clone(),
            netlist,
            e,
            tree: Vec::new(),
            clusters: Vec::new(),
            rng: Rng::new(options.seed),
            grid,
            phase: Phase::Begin,
            run: 0,
            runs,
            moves: moves as usize,
            made: 0,
            start: None,
            best: None,
        };
        placer.start = legal.then(|| placer.outcome());
        Ok(placer)
    }

    /// Work until done.
    pub fn finish(mut self) -> Placed {
        while !matches!(self.phase, Phase::Done) {
            self.piece();
        }
        self.placed()
    }

    fn outcome(&self) -> Outcome {
        Outcome {
            missing: self.e.p.movable.iter().filter(|&&i| !self.e.on[i]).count(),
            cost: self.e.cost,
            at: self.e.at.clone(),
            turn: self.e.turn.clone(),
            on: self.e.on.clone(),
        }
    }

    fn take(&mut self, o: &Outcome) {
        self.e.on.clone_from(&o.on);
        self.e.arrange(&o.at, &o.turn);
    }

    // -----------------------------------------------------------------------------------------
    // Phases

    /// One small piece of work.
    fn piece(&mut self) {
        match std::mem::replace(&mut self.phase, Phase::Done) {
            Phase::Begin => self.begin(),
            Phase::Arrange(a) => {
                self.phase = match self.anneal(a) {
                    Some(a) => Phase::Arrange(a),
                    None => self.clearing(),
                }
            }
            Phase::Clear(c) => self.clear(c),
            Phase::Tune(a) => match self.anneal(a) {
                Some(a) => self.phase = Phase::Tune(a),
                None => self.tuned(),
            },
            Phase::Done => {}
        }
    }

    fn begin(&mut self) {
        if self.tree.is_empty() {
            self.tree = cluster::tree(&self.e.p);
            self.clusters = (0..self.tree.len()).filter(|&k| (2..=CLUSTER).contains(&self.tree[k].items.len())).collect();
        }
        self.e.on.iter_mut().for_each(|on| *on = true);
        let current = self.e.p.start == Start::Current || self.e.p.within.is_some();
        if current {
            if let Some(start) = self.start.clone() {
                // Nothing to clear up: improve what is there.
                self.take(&start);
                self.phase = Phase::Tune(self.tuning(1.0));
                return;
            }
            let homes: Vec<([f64; 2], u8)> = (0..self.e.p.items.len()).map(|i| self.first_place(i)).collect();
            let (at, turn): (Vec<_>, Vec<_>) = homes.into_iter().unzip();
            self.e.arrange(&at, &turn);
        } else {
            let places = cluster::lay_out(&self.e.p, &self.tree, &mut self.rng);
            let (mut at, mut turn) = (self.e.at.clone(), self.e.turn.clone());
            for (i, middle) in places {
                turn[i] = self.e.p.items[i].home_turn;
                at[i] = self.snap(self.e.origin_for(i, middle, turn[i]));
            }
            self.e.arrange(&at, &turn);
        }
        self.e.line_up = false;
        self.e.overlap = OVERLAP.0;
        self.e.recount();
        let b = self.e.p.region.bounds;
        let window = (b[2] - b[0]).max(b[3] - b[1]);
        let (temperature, window) = if current { (1.5, self.e.p.within.unwrap_or(window / 4.0)) } else { (self.typical_change(window) * 0.6, window) };
        let moves = (self.moves as f64 * ARRANGE) as usize / ARRANGE_STAGES;
        self.phase = Phase::Arrange(Anneal {
            strict: false,
            stage: 0,
            stages: ARRANGE_STAGES,
            moves: moves.max(1),
            done: 0,
            accepted: 0,
            temperature,
            cooling: cooling(temperature, 0.1, ARRANGE_STAGES),
            window,
        });
    }

    /// Where the search begins for an item that is to be improved: where it is, or, for one that
    /// waits beside the board, among what it is connected to.
    fn first_place(&self, i: usize) -> ([f64; 2], u8) {
        let item = &self.e.p.items[i];
        if !item.movable || item.placed || self.e.p.within.is_some() {
            return (item.home, item.home_turn);
        }
        let (mut sum, mut n) = ([0.0, 0.0], 0.0);
        for &net in item.nets.iter().filter(|&&n| !self.e.p.nets[n].large) {
            for &pin in &self.e.p.nets[net].pins {
                let other = &self.e.p.items[self.e.p.pins[pin].item];
                if other.placed && self.e.p.pins[pin].item != i {
                    let (q, w) = (self.e.pin(pin), 1.0 / self.e.p.nets[net].pins.len() as f64);
                    sum = [sum[0] + w * q[0], sum[1] + w * q[1]];
                    n += w;
                }
            }
        }
        let middle = if n > 0.0 { [sum[0] / n, sum[1] / n] } else { crate::engine::middle(&self.e.p.region.bounds) };
        (self.snap(self.e.origin_for(i, middle, item.home_turn)), item.home_turn)
    }

    /// What a move changes on average: the temperature to begin with follows from it.
    fn typical_change(&mut self, window: f64) -> f64 {
        let (mut sum, mut n) = (0.0, 0);
        for _ in 0..200 {
            let moves = self.propose(window, false);
            if let Some(d) = self.e.probe(&moves, false, f64::INFINITY) {
                sum += d.abs();
                n += 1;
            }
        }
        (sum / n.max(1) as f64).max(0.5)
    }

    fn tuning(&self, temperature: f64) -> Anneal {
        let b = self.e.p.region.bounds;
        let moves = (self.moves as f64 * (1.0 - ARRANGE)) as usize / TUNE_STAGES;
        Anneal {
            strict: true,
            stage: 0,
            stages: TUNE_STAGES,
            moves: moves.max(1),
            done: 0,
            accepted: 0,
            temperature,
            cooling: cooling(temperature, 0.02, TUNE_STAGES),
            window: self.e.p.within.unwrap_or((b[2] - b[0]).max(b[3] - b[1]) / 4.0),
        }
    }

    /// Some moves of an annealing. `None` once it is over.
    fn anneal(&mut self, mut a: Anneal) -> Option<Anneal> {
        for _ in 0..PIECE.min(a.moves - a.done) {
            let moves = self.propose(a.window, a.strict);
            // What makes things worse by d is accepted with probability e^(-d / temperature).
            let limit = -a.temperature * ln(self.rng.unit().max(1e-15));
            a.accepted += self.e.attempt(&moves, a.strict, limit) as usize;
            a.done += 1;
            self.made += 1;
        }
        if a.done < a.moves {
            return Some(a);
        }
        let rate = a.accepted as f64 / a.moves as f64;
        let b = self.e.p.region.bounds;
        // Nearly half of the moves accepted is where a search learns most.
        a.window = (a.window * (0.56 + rate)).clamp(2.0 * self.grid, (b[2] - b[0]).max(b[3] - b[1]));
        a.temperature *= a.cooling;
        a.stage += 1;
        (a.done, a.accepted) = (0, 0);
        if !a.strict {
            let share = a.stage as f64 / a.stages as f64;
            self.e.overlap = OVERLAP.0 + (OVERLAP.1 - OVERLAP.0) * share * share;
        }
        // Also takes away what rounding has added up.
        self.e.recount();
        (a.stage < a.stages).then_some(a)
    }

    /// Set the second phase up from where everything is now.
    fn clearing(&mut self) -> Phase {
        let e = &mut self.e;
        e.overlap = OVERLAP.1;
        e.line_up = true;
        let size = |i: usize| {
            let b = e.p.items[i].geo[0].bounds;
            (b[2] - b[0]) * (b[3] - b[1])
        };
        let mut order: Vec<usize> = e.p.movable.clone();
        let edge = |i: usize| matches!(e.p.items[i].role, Role::Part);
        order.sort_by(|&a, &b| edge(a).cmp(&edge(b)).then(size(b).total_cmp(&size(a))).then(a.cmp(&b)));
        // A capacitor takes its place right after the part it serves.
        for link in &e.p.links {
            if !e.p.items[link.cap].movable || link.weight < 1.0 {
                continue;
            }
            let from = order.iter().position(|&i| i == link.cap).expect("movable");
            order.remove(from);
            let to = order.iter().position(|&i| i == link.part).map_or(0, |k| k + 1);
            order.insert(to, link.cap);
        }
        for &i in &e.p.movable {
            e.on[i] = false;
        }
        let from = (e.at.clone(), e.turn.clone());
        Phase::Clear(Box::new(Clearing { order, next: 0, ring: 0, found: None, tried: HashSet::new(), failed: Vec::new(), from, tries: 0, best: None, last: false }))
    }

    /// Look at one ring of places around where an item should be.
    fn clear(&mut self, mut c: Box<Clearing>) {
        let Some(&i) = c.order.get(c.next) else { return self.cleared(c) };
        self.e.on[i] = true;
        let (home, turn) = (c.from.0[i], c.from.1[i]);
        let step = 2.0 * self.grid;
        let b = self.e.p.region.bounds;
        let reach = self.e.p.within.unwrap_or((b[2] - b[0]) + (b[3] - b[1]));
        let mut settled = false;
        if c.ring == 0 && self.e.legal(&[Move { item: i, at: home, turn }]) {
            settled = true;
        } else {
            // Turned around its middle, so that a turn is no detour.
            let middle = crate::engine::middle(&shifted(&self.e.p.items[i].geo[turn as usize].bounds, home));
            let r = c.ring as i64;
            // Far out a coarser look will do; what then finds no place gets a fine one in the end.
            let every = if c.last || r <= 20 { 1 } else if r <= 60 { 2 } else { 4 };
            for (u, v) in ring(r).filter(|(u, v)| u % every == 0 && v % every == 0) {
                let place = [middle[0] + u as f64 * step, middle[1] + v as f64 * step];
                if place[0] < b[0] || place[0] > b[2] || place[1] < b[1] || place[1] > b[3] {
                    continue;
                }
                for t in 0..4u8 {
                    let turned = (turn + t) % 4;
                    let at = self.flush(i, self.snap(self.e.origin_for(i, place, turned)), turned);
                    // Many places lead a connector to the same one at the edge.
                    if !c.tried.insert((at[0].to_bits(), at[1].to_bits(), turned)) {
                        continue;
                    }
                    let m = Move { item: i, at, turn: turned };
                    let best = c.found.as_ref().map_or(f64::INFINITY, |f| f.1);
                    if let Some(change) = self.e.probe(&[m], true, best).filter(|d| *d < best) {
                        let first = c.found.as_ref().map_or(c.ring, |f| f.0);
                        c.found = Some((first, change, m));
                    }
                }
            }
            c.ring += 1;
            // A little further out there may be a better place than the first one.
            let enough = c.found.as_ref().is_some_and(|f| c.ring > f.0 + 4 + f.0 / 2);
            if enough || (c.ring - 1) as f64 * step > reach {
                match c.found.take() {
                    Some((_, _, m)) => {
                        self.e.attempt(&[m], true, f64::INFINITY);
                    }
                    None => {
                        self.e.on[i] = false;
                        c.failed.push(i);
                    }
                }
                settled = true;
            }
        }
        if settled {
            c.next += 1;
            c.ring = 0;
            c.found = None;
            c.tried.clear();
        }
        self.phase = Phase::Clear(c);
    }

    /// Every item has had its turn.
    fn cleared(&mut self, mut c: Box<Clearing>) {
        self.e.recount();
        let now = self.outcome();
        if c.best.as_ref().is_none_or(|b| now.better_than(b)) {
            c.best = Some(now);
        }
        if c.last {
            return self.finish_run();
        }
        if !c.failed.is_empty() && c.tries < 5 {
            // What found no place chooses first the next time.
            let failed = std::mem::take(&mut c.failed);
            c.order.retain(|i| !failed.contains(i));
            c.order.splice(0..0, failed);
            c.tries += 1;
            c.next = 0;
            self.e.p.movable.clone().into_iter().for_each(|i| self.e.on[i] = false);
            self.e.arrange(&c.from.0, &c.from.1);
            self.phase = Phase::Clear(c);
            return;
        }
        let best = c.best.take().expect("set above");
        self.take(&best);
        self.phase = Phase::Tune(self.tuning(1.2));
    }

    /// The third phase is over. What has no place yet may find one now.
    fn tuned(&mut self) {
        let missing: Vec<usize> = self.e.p.movable.iter().copied().filter(|&i| !self.e.on[i]).collect();
        if missing.is_empty() {
            return self.finish_run();
        }
        let from = (self.e.at.clone(), self.e.turn.clone());
        self.phase = Phase::Clear(Box::new(Clearing { order: missing, next: 0, ring: 0, found: None, tried: HashSet::new(), failed: Vec::new(), from, tries: 0, best: None, last: true }));
    }

    fn finish_run(&mut self) {
        let now = self.outcome();
        if self.best.as_ref().is_none_or(|b| now.better_than(b)) {
            self.best = Some(now);
        }
        self.run += 1;
        self.phase = if self.run < self.runs { Phase::Begin } else { Phase::Done };
    }

    // -----------------------------------------------------------------------------------------
    // Moves

    fn snap(&self, at: [f64; 2]) -> [f64; 2] {
        at.map(|v| tidy((v / self.grid).round() * self.grid))
    }

    /// A connector goes right to the edge it faces, whatever the grid says.
    fn flush(&self, i: usize, at: [f64; 2], turn: u8) -> [f64; 2] {
        let item = &self.e.p.items[i];
        let Role::Edge(opening) = item.role else { return at };
        let b = shifted(&item.geo[turn as usize].bounds, at);
        let gap = |d: u8| self.e.p.region.to_edge(&b, d) - item.margin.max(0.0);
        let dir = match opening {
            Some(d) => (d + turn) % 4,
            None => (0..4).min_by(|&a, &b| gap(a).abs().total_cmp(&gap(b).abs())).unwrap_or(0),
        };
        let g = gap(dir);
        // Rounded inwards, never over the edge.
        let g = (g * 1e4).floor() / 1e4;
        match dir {
            0 => [tidy(at[0] + g), at[1]],
            1 => [at[0], tidy(at[1] + g)],
            2 => [tidy(at[0] - g), at[1]],
            _ => [at[0], tidy(at[1] - g)],
        }
    }

    fn moved(&self, i: usize, by: [f64; 2]) -> Move {
        let at = self.snap([self.e.at[i][0] + by[0], self.e.at[i][1] + by[1]]);
        let turn = self.e.turn[i];
        Move { item: i, at: self.flush(i, at, turn), turn }
    }

    /// The item with its middle at a place, turned as given.
    fn put(&self, i: usize, middle: [f64; 2], turn: u8) -> Move {
        let at = self.snap(self.e.origin_for(i, middle, turn));
        Move { item: i, at: self.flush(i, at, turn), turn }
    }

    fn any(&mut self) -> usize {
        // During fine-tuning what has no place is not moved.
        for _ in 0..20 {
            let i = self.e.p.movable[self.rng.below(self.e.p.movable.len())];
            if self.e.on[i] {
                return i;
            }
        }
        self.e.p.movable.iter().copied().find(|&i| self.e.on[i]).unwrap_or(self.e.p.movable[0])
    }

    /// Think of a change.
    fn propose(&mut self, window: f64, strict: bool) -> Vec<Move> {
        if strict && self.rng.unit() < 0.05 {
            if let Some(moves) = self.make_way() {
                return moves;
            }
        }
        let i = self.any();
        let kind = self.rng.unit();
        let shift = [self.rng.signed() * window, self.rng.signed() * window];
        if matches!(self.e.p.items[i].role, Role::Edge(_)) && kind < 0.2 {
            // Somewhere along the edge of the board.
            let b: Box4 = self.e.p.region.bounds;
            let middle = [b[0] + self.rng.unit() * (b[2] - b[0]), b[1] + self.rng.unit() * (b[3] - b[1])];
            let turn = self.rng.below(4) as u8;
            return vec![self.put(i, middle, turn)];
        }
        if kind < 0.42 {
            return vec![self.moved(i, shift)];
        }
        if kind < 0.56 {
            let turn = (self.e.turn[i] + 1 + self.rng.below(3) as u8) % 4;
            let c = self.e.centre(i);
            let by = if self.rng.unit() < 0.5 { [0.0, 0.0] } else { shift };
            return vec![self.put(i, [c[0] + by[0], c[1] + by[1]], turn)];
        }
        if kind < 0.70 {
            let j = self.any();
            if j != i {
                let (a, b) = (self.e.centre(i), self.e.centre(j));
                return vec![self.put(i, b, self.e.turn[i]), self.put(j, a, self.e.turn[j])];
            }
        } else if kind < 0.88 {
            if let Some(m) = self.pull(i, window) {
                return vec![m];
            }
        } else if kind < 0.94 && !self.clusters.is_empty() {
            return self.cluster_move(shift);
        } else if strict {
            if let Some(m) = self.line_up(i) {
                return vec![m];
            }
        }
        vec![self.moved(i, shift)]
    }

    /// Shift a whole group, turn it around its middle, or let two groups change places.
    fn cluster_move(&mut self, shift: [f64; 2]) -> Vec<Move> {
        let node = self.clusters[self.rng.below(self.clusters.len())];
        let kind = self.rng.unit();
        let items = &self.tree[node].items;
        if kind < 0.4 {
            let by = self.snap(shift);
            return items.iter().filter(|&&k| self.e.on[k]).map(|&k| self.moved(k, by)).collect();
        }
        if kind < 0.75 {
            let quarters = 1 + self.rng.below(3) as u8;
            let by = if self.rng.unit() < 0.5 { [0.0, 0.0] } else { shift };
            return self.carried(node, by, quarters);
        }
        let other = self.clusters[self.rng.below(self.clusters.len())];
        if self.tree[other].items.iter().any(|i| self.tree[node].items.contains(i)) {
            return self.carried(node, shift, 0);
        }
        let (a, b) = (self.middle_of(node), self.middle_of(other));
        let mut moves = self.carried(node, [b[0] - a[0], b[1] - a[1]], 0);
        moves.extend(self.carried(other, [a[0] - b[0], a[1] - b[1]], 0));
        moves
    }

    fn middle_of(&self, node: usize) -> [f64; 2] {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for &i in &self.tree[node].items {
            let o = &self.e.boxes[i];
            b = [b[0].min(o[0]), b[1].min(o[1]), b[2].max(o[2]), b[3].max(o[3])];
        }
        crate::engine::middle(&b)
    }

    /// A group as it is, somewhere else and turned as a whole.
    fn carried(&self, node: usize, by: [f64; 2], quarters: u8) -> Vec<Move> {
        let m = self.middle_of(node);
        let place = |&i: &usize| {
            let c = self.e.centre(i);
            let d = quarter([c[0] - m[0], c[1] - m[1]], quarters);
            self.put(i, [m[0] + d[0] + by[0], m[1] + d[1] + by[1]], (self.e.turn[i] + quarters) % 4)
        };
        self.tree[node].items.iter().filter(|&&i| self.e.on[i]).map(place).collect()
    }

    /// Bring one pin of the item close to a pin it is connected to.
    fn pull(&mut self, i: usize, window: f64) -> Option<Move> {
        let turn = self.rng.below(4) as u8;
        let item = &self.e.p.items[i];
        let own = item.links.iter().map(|&l| &self.e.p.links[l]).find(|l| l.cap == i);
        let (slot, target, reach) = match own {
            Some(link) if self.rng.unit() < 0.8 => (link.cap_slot, self.e.p.items[link.part].pins[link.part_slot], 3.0),
            _ => {
                if item.nets.is_empty() {
                    return None;
                }
                let net = &self.e.p.nets[item.nets[self.rng.below(item.nets.len())]];
                let slot = (0..item.pins.len()).find(|&s| net.pins.contains(&item.pins[s]))?;
                let target = net.pins[self.rng.below(net.pins.len())];
                if self.e.p.pins[target].item == i {
                    return None;
                }
                (slot, target, 3.0 + 0.3 * window)
            }
        };
        let q = self.e.pin(target);
        let o = item.geo[turn as usize].pins[slot];
        let at = [q[0] - o[0] + self.rng.signed() * reach, q[1] - o[1] + self.rng.signed() * reach];
        let at = self.snap(at);
        Some(Move { item: i, at: self.flush(i, at, turn), turn })
    }

    /// Put a capacitor that is too far from its pin close to it, and what stands there in the place
    /// that it leaves or a little aside.
    fn make_way(&mut self) -> Option<Vec<Move>> {
        let far: Vec<usize> = (0..self.e.p.links.len()).filter(|&l| self.e.is_far(l)).collect();
        if far.is_empty() {
            return None;
        }
        let l = far[self.rng.below(far.len())];
        let cap = self.e.p.links[l].cap;
        let left = self.e.centre(cap);
        let m = self.beside(l);
        let item = &self.e.p.items[cap];
        let b = shifted(&item.geo[m.turn as usize].bounds, m.at);
        let blocks = |j: &usize| {
            let o = &self.e.p.items[*j];
            *j != cap && self.e.on[*j] && o.sides & item.sides != 0 && apart(&b, &self.e.boxes[*j]) < item.gap.max(o.gap)
        };
        let blocking: Vec<usize> = (0..self.e.boxes.len()).filter(blocks).collect();
        if blocking.len() > 3 || blocking.iter().any(|&j| !self.e.p.items[j].movable) {
            return None;
        }
        let mut moves = vec![m];
        for j in blocking {
            let aside = [self.rng.signed() * 4.0, self.rng.signed() * 4.0];
            moves.push(if self.rng.unit() < 0.4 {
                let turn = self.rng.below(4) as u8;
                self.put(j, left, turn)
            } else {
                self.moved(j, aside)
            });
        }
        Some(moves)
    }

    /// A capacitor right against its part, on any side of it, with its pad next to the pin.
    fn beside(&mut self, l: usize) -> Move {
        let turn = self.rng.below(4) as u8;
        let side = self.rng.below(4);
        let along = 1 - side % 2;
        let slack = self.rng.signed() * 1.5;
        let link = &self.e.p.links[l];
        let (cap, part) = (&self.e.p.items[link.cap], &self.e.p.items[link.part]);
        let (b, pad) = (cap.geo[turn as usize].bounds, cap.geo[turn as usize].pins[link.cap_slot]);
        let (o, pin) = (self.e.boxes[link.part], self.e.pin(part.pins[link.part_slot]));
        let gap = cap.gap.max(part.gap);
        let mut at = [0.0; 2];
        at[along] = ((pin[along] - pad[along] + slack) / self.grid).round() * self.grid;
        let across = side % 2;
        // Rounded away from the part.
        at[across] = if side < 2 { ((o[across + 2] + gap - b[across]) / self.grid).ceil() } else { ((o[across] - gap - b[across + 2]) / self.grid).floor() } * self.grid;
        Move { item: link.cap, at: at.map(tidy), turn }
    }

    /// Bring the item in line with a neighbour.
    fn line_up(&mut self, i: usize) -> Option<Move> {
        let c = self.e.centre(i);
        let near = |j: &usize| {
            let o = self.e.centre(*j);
            *j != i && self.e.on[*j] && (o[0] - c[0]).abs() < 6.0 && (o[1] - c[1]).abs() < 6.0
        };
        let others: Vec<usize> = (0..self.e.at.len()).filter(near).collect();
        if others.is_empty() {
            return None;
        }
        let o = self.e.centre(others[self.rng.below(others.len())]);
        let mut at = self.e.at[i];
        let axis = self.rng.below(2);
        at[axis] = tidy(at[axis] + o[axis] - c[axis]);
        Some(Move { item: i, at: self.flush(i, at, self.e.turn[i]), turn: self.e.turn[i] })
    }

    // -----------------------------------------------------------------------------------------
    // Result

    fn placed(&mut self) -> Placed {
        let best = match (self.best.take(), self.start.take()) {
            (Some(b), Some(s)) if !b.better_than(&s) => s,
            (Some(b), _) => b,
            (None, Some(s)) => s,
            (None, None) => self.outcome(),
        };
        self.take(&best);
        report::placed(&self.project, &self.netlist, &self.e)
    }

    fn result(&mut self) -> Value {
        serde_json::to_value(self.placed()).unwrap_or(Value::Null)
    }

    fn progress(&self) -> f64 {
        (self.made as f64 / (self.moves * self.runs) as f64).min(0.999)
    }

    fn message(&self) -> String {
        let what = match self.phase {
            Phase::Begin | Phase::Arrange(_) => "Arranging",
            Phase::Clear(_) => "Making room",
            Phase::Tune(_) | Phase::Done => "Fine-tuning",
        };
        let round = if self.runs > 1 { format!(", round {} of {}", (self.run + 1).min(self.runs), self.runs) } else { String::new() };
        format!("{what}{round}: {:.0} mm of connections", self.e.length())
    }

    /// Where everything is at the moment: `[reference, x, y, rotation]` of what moves.
    fn preview(&self) -> Value {
        let one = |&i: &usize| {
            let item = &self.e.p.items[i];
            json!([item.reference, self.e.at[i][0], self.e.at[i][1], tidy((item.base + 90.0 * self.e.turn[i] as f64) % 360.0)])
        };
        json!({ "components": self.e.p.movable.iter().map(one).collect::<Vec<_>>() })
    }
}

impl Job for Placer {
    fn step(&mut self, budget: &Budget) -> Progress {
        loop {
            self.piece();
            if matches!(self.phase, Phase::Done) {
                let result = self.result();
                return Progress { done: true, progress: 1.0, message: "Placed".into(), preview: None, result: Some(result) };
            }
            if budget.spent() {
                return Progress { done: false, progress: self.progress(), message: self.message(), preview: Some(self.preview()), result: None };
            }
        }
    }

    fn cancel(&mut self, keep: bool) -> Option<Value> {
        if !keep {
            return None;
        }
        // An arrangement in the making is brought to one that keeps the rules.
        match std::mem::replace(&mut self.phase, Phase::Done) {
            Phase::Begin => {}
            Phase::Arrange(_) if self.best.is_some() => {}
            Phase::Arrange(_) => {
                self.phase = self.clearing();
                self.clear_up();
            }
            Phase::Clear(c) => {
                self.phase = Phase::Clear(c);
                self.clear_up();
            }
            Phase::Tune(_) => self.finish_run(),
            Phase::Done => return None,
        }
        // Whoever asks for the result once more gets this one, not a further run.
        self.phase = Phase::Done;
        if self.best.is_none() && self.start.is_none() {
            // Stopped before anything was done.
            return None;
        }
        Some(self.result())
    }
}

impl Placer {
    /// Go through the second phase to its end and take what it leads to.
    fn clear_up(&mut self) {
        while matches!(self.phase, Phase::Clear(_)) {
            self.piece();
        }
        if matches!(self.phase, Phase::Tune(_)) {
            self.finish_run();
        }
    }
}

/// The factor per stage that leads from one temperature to the other.
fn cooling(from: f64, to: f64, stages: usize) -> f64 {
    // The root by halving: powers are not the same everywhere.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..60 {
        let f = (lo + hi) / 2.0;
        let end = (1..stages).fold(from, |t, _| t * f);
        if end > to {
            hi = f;
        } else {
            lo = f;
        }
    }
    hi
}

/// The points of a square ring, `r` steps from its middle.
fn ring(r: i64) -> impl Iterator<Item = (i64, i64)> {
    (-r..=r).flat_map(move |u| (-r..=r).filter(move |v| u.abs() == r || v.abs() == r).map(move |v| (u, v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(ring(0).collect::<Vec<_>>(), [(0, 0)]);
        assert_eq!(ring(2).count(), 16);
        let f = cooling(10.0, 0.1, 21);
        assert!(((0..20).fold(10.0, |t, _| t * f) - 0.1).abs() < 1e-6);
    }
}
