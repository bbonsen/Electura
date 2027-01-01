//! Pushing aside what is in the way.
//!
//! One thing after the other finds its place: first what was drawn, then what that is too close to,
//! then what this in turn is too close to. Each keeps clear of all that have their place already and
//! of what is fixed, so nothing is ever pushed in circles. If one finds no place, those that took it
//! have to wait and come after it, a few times at most.

use crate::curve::*;
use crate::figure::*;
use crate::path::Way;
use crate::world::*;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

/// Nothing gave way.
#[derive(Debug, Default)]
pub struct Stuck {
    /// The first in the row, the one that what was drawn is too close to.
    pub root: Option<Id>,
    /// What stands in the way in the end.
    pub by: Vec<Id>,
}

pub struct Push<'a> {
    pub w: &'a mut World,
    /// Things that may not be moved this time, though they are not fixed.
    pub hard: &'a BTreeSet<Id>,
    pub work: &'a Cell<usize>,
    heads: Vec<Id>,
    settled: HashSet<Id>,
    /// Changed, and not looked at since.
    dirty: HashSet<Id>,
    roots: HashMap<Id, Id>,
    waited: HashMap<Id, usize>,
    /// What each thing that was changed touched before.
    touched: BTreeMap<Id, Vec<Id>>,
    /// The shape of each track before anything pushed it. One that has to look for a way twice
    /// starts from there again.
    shapes: HashMap<Id, (Vec<P>, Vec<Bow>)>,
    queue: VecDeque<Id>,
}

/// How far a via may be moved, in millimetres.
const REACH: f64 = 6.0;

impl<'a> Push<'a> {
    pub fn new(w: &'a mut World, hard: &'a BTreeSet<Id>, work: &'a Cell<usize>) -> Push<'a> {
        Push {
            w,
            hard,
            work,
            heads: Vec::new(),
            settled: HashSet::new(),
            dirty: HashSet::new(),
            roots: HashMap::new(),
            waited: HashMap::new(),
            touched: BTreeMap::new(),
            shapes: HashMap::new(),
            queue: VecDeque::new(),
        }
    }

    /// Say what something touched that was changed already.
    pub fn was_touching(&mut self, id: Id, touching: Vec<Id>) {
        self.touched.insert(id, touching);
    }

    /// Say that something was changed by hand before the pushing begins. Call it before the change.
    pub fn about_to_change(&mut self, id: Id) {
        if !self.touched.contains_key(&id) && !self.w.get(id).new {
            self.w.relax(id);
            let touching = self.w.touching(id);
            self.touched.insert(id, touching);
        }
    }

    fn solid(&self, id: Id) -> bool {
        self.w.get(id).fixed || self.hard.contains(&id) || self.settled.contains(&id)
    }

    /// Make room for `heads`, which stay as they are.
    pub fn run(&mut self, heads: &[Id]) -> Result<(), Stuck> {
        self.heads = heads.to_vec();
        self.settled.extend(heads);
        // What was changed by hand comes first.
        let changed = std::mem::take(&mut self.queue);
        for &h in heads {
            self.call(h);
        }
        for id in changed.into_iter().rev() {
            self.roots.entry(id).or_insert(id);
            self.queue.push_front(id);
        }
        let mut turns = 0;
        while let Some(id) = self.queue.pop_front() {
            turns += 1;
            if self.settled.contains(&id) {
                continue;
            }
            if turns > 400 || self.work.get() == 0 {
                return Err(self.stuck(id, vec![id]));
            }
            if !self.dirty.contains(&id) && !self.pressed(id) {
                continue;
            }
            if self.w.get(id).fixed || self.hard.contains(&id) {
                return Err(self.stuck(id, vec![id]));
            }
            match self.w.get(id).what {
                What::Dot(_) => self.settle_dot(id)?,
                _ => self.settle_line(id)?,
            }
        }
        self.confirm()
    }

    fn stuck(&self, id: Id, by: Vec<Id>) -> Stuck {
        Stuck { root: Some(self.roots.get(&id).copied().unwrap_or(id)), by }
    }

    /// Whether something that has its place is too close.
    fn pressed(&self, id: Id) -> bool {
        let mut pressed = false;
        for (probe, a, b) in self.w.probes(id) {
            self.w.clashes(&probe, a, b, |o, _| pressed |= self.settled.contains(&o) || self.hard.contains(&o));
        }
        pressed
    }

    /// Everything that is too close to `id` and has no place yet is to find one, the first along it first.
    fn call(&mut self, id: Id) {
        let root = self.roots.get(&id).copied();
        let mut found: Vec<(f64, Id)> = Vec::new();
        let mut along = 0.0;
        for (probe, a, b) in self.w.probes(id) {
            self.w.clashes(&probe, a, b, |o, _| {
                if self.solid(o) {
                    return;
                }
                let at = match &self.w.get(o).what {
                    What::Line(l) => l.pts.windows(2).map(|s| {
                        let (_, p, _) = electura_core::geom::segment_closest(a, b, s[0], s[1]);
                        (segment_distance(a, b, s[0], s[1]), dist(a, p))
                    }).min_by(|x, y| x.0.total_cmp(&y.0)).map_or(0.0, |x| x.1),
                    What::Dot(d) => dist(a, electura_core::geom::closest_on_segment(d.p, a, b)),
                    _ => 0.0,
                };
                found.push((along + at, o));
            });
            along += dist(a, b);
        }
        found.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        for (_, o) in found {
            self.roots.entry(o).or_insert(root.unwrap_or(o));
            if !self.queue.contains(&o) {
                self.queue.push_back(o);
            }
        }
    }

    /// Let those of `by` that can wait come after `id`.
    fn yield_to(&mut self, id: Id, by: Vec<Id>) -> Result<(), Stuck> {
        let waiting: Vec<Id> = by.iter().copied().filter(|b| self.settled.contains(b) && !self.heads.contains(b) && !self.w.get(*b).fixed && self.waited.get(b).is_none_or(|n| *n < 3)).collect();
        if waiting.is_empty() {
            return Err(self.stuck(id, by));
        }
        for &b in waiting.iter().rev() {
            *self.waited.entry(b).or_default() += 1;
            self.settled.remove(&b);
            self.dirty.insert(b);
            self.queue.push_front(b);
        }
        self.dirty.insert(id);
        self.queue.push_front(id);
        Ok(())
    }

    fn settle_line(&mut self, id: Id) -> Result<(), Stuck> {
        self.about_to_change(id);
        let probe = self.w.probes(id).first().map(|p| p.0);
        let (Some(mut line), Some(probe)) = (self.w.get(id).line().cloned(), probe) else { return Ok(()) };
        let now = line.pts.clone();
        let (shape, bows) = self.shapes.entry(id).or_insert_with(|| (now.clone(), line.bows.clone()));
        if same(shape[0], now[0]) && same(shape[shape.len() - 1], now[now.len() - 1]) {
            line.pts.clone_from(shape);
            line.bows.clone_from(bows);
        } else {
            shape.clone_from(&now);
            bows.clone_from(&line.bows);
        }
        let tips = [line.pts[0], line.pts[line.pts.len() - 1]];
        let result = {
            let solid = |o: Id| self.solid(o);
            let way = Way { w: self.w, probe, solid: &solid, work: self.work };
            // An end that is pressed has to move first, with what holds it.
            let pressed = (0..2).find(|&e| !way.free(tips[e], tips[e]));
            match pressed {
                Some(e) => Err((Some(e), way.blockers(tips[e], tips[e]))),
                None if line.round() => {
                    let sharp = sharpen(&line.path(), &|a, b| way.free(a, b));
                    let found = way.around(&sharp.pts).map_err(|by| (None, by));
                    found.map(|pts| {
                        let pts = whole_corners(pts, &sharp.wants, line.radius, &|a, b| way.free(a, b));
                        let plain = Rounded { bows: laid(&recover(&pts, &sharp.rest)).1, pts: pts.clone(), ..Default::default() };
                        (way.rounded(&pts, &sharp.wants, &sharp.rest, line.radius), Some(plain))
                    })
                }
                None => way.around(&line.pts).map(|pts| (Rounded { pts, ..Default::default() }, None)).map_err(|by| (None, by)),
            }
        };
        match result {
            Err((Some(e), by)) => match line.ends[e] {
                Some(d) if !self.settled.contains(&d) && !self.hard.contains(&d) && !self.w.get(d).fixed => {
                    let root = self.roots.get(&id).copied().unwrap_or(id);
                    self.roots.entry(d).or_insert(root);
                    self.dirty.insert(d);
                    self.dirty.insert(id);
                    self.queue.push_front(id);
                    self.queue.push_front(d);
                    Ok(())
                }
                _ => self.yield_to(id, by),
            },
            Err((None, by)) => self.yield_to(id, by),
            Ok((new, plain)) => {
                // Looking at what is near costs more for the many points of arcs.
                if !new.bows.is_empty() {
                    self.work.set(self.work.get().saturating_sub(new.pts.len()));
                }
                if new.pts != now {
                    self.w.reshape(id, new.pts, new.bows);
                    // A round corner may leave what the sharp one touched.
                    if let (Some(plain), Some(before)) = (plain, self.touched.get(&id)) {
                        let touching = self.w.touching(id);
                        if before.iter().any(|b| !touching.contains(b)) {
                            self.w.reshape(id, plain.pts, plain.bows);
                        }
                    }
                }
                self.dirty.remove(&id);
                self.settled.insert(id);
                self.call(id);
                Ok(())
            }
        }
    }

    fn settle_dot(&mut self, id: Id) -> Result<(), Stuck> {
        self.about_to_change(id);
        let Some(dot) = self.w.get(id).dot().cloned() else { return Ok(()) };
        let probe = self.w.probes(id)[0].0;
        let place = {
            let solid = |o: Id| self.solid(o);
            let way = Way { w: self.w, probe, solid: &solid, work: self.work };
            match way.place(dot.p, REACH) {
                Some(p) => Ok(p),
                None => Err(way.blockers(dot.p, dot.p)),
            }
        };
        let p = match place {
            Ok(p) => p,
            Err(by) => return self.yield_to(id, by),
        };
        let in_zones = dot.zones.iter().all(|&z| electura_core::geom::point_in_polygon(p, &self.w.zones[z].1));
        if !in_zones || dot.lines.iter().any(|l| self.hard.contains(&l.0) || self.heads.contains(&l.0)) && !same(p, dot.p) {
            return Err(self.stuck(id, vec![id]));
        }
        self.settled.insert(id);
        self.dirty.remove(&id);
        if !same(p, dot.p) {
            self.move_dot(id, p)?;
        }
        self.call(id);
        Ok(())
    }

    /// Put a via or joint somewhere else, with the ends of its tracks.
    pub fn move_dot(&mut self, id: Id, p: P) -> Result<(), Stuck> {
        self.about_to_change(id);
        let Some(dot) = self.w.get(id).dot().cloned() else { return Ok(()) };
        let by = sub(p, dot.p);
        for &(line, _) in &dot.lines {
            self.about_to_change(line);
        }
        self.w.move_dot(id, p);
        for &(line, end) in dot.lines.iter().rev() {
            let times = self.waited.entry(line).or_default();
            *times += 1;
            if *times > 8 {
                return Err(self.stuck(id, vec![line]));
            }
            let l = self.w.get(line).line().expect("dots hold lines");
            let tip = if end == 0 { l.pts[0] } else { l.pts[l.pts.len() - 1] };
            let to = tidy(add(tip, by, 1.0));
            let (pts, bows) = if l.round() {
                let sharp = sharpen(&l.path(), &|_, _| true);
                let new = rounded(&follow(&sharp.pts, end, to), &sharp.wants, &sharp.rest, l.radius, &|_, _| true);
                (new.pts, new.bows)
            } else {
                (follow(&l.pts, end, to), Vec::new())
            };
            self.w.reshape(line, pts, bows);
            self.settled.remove(&line);
            self.dirty.insert(line);
            self.queue.push_front(line);
        }
        Ok(())
    }

    /// Nothing that was changed is too close to anything, and all that was joined still is.
    fn confirm(&self) -> Result<(), Stuck> {
        let changed: Vec<Id> = self.touched.keys().copied().chain(self.heads.iter().copied()).collect();
        for id in changed {
            let mut by = Vec::new();
            for (probe, a, b) in self.w.probes(id) {
                self.w.clashes(&probe, a, b, |o, _| by.push(o));
            }
            // A joint has no copper of its own.
            let copper = self.w.get(id).dot().is_none_or(|d| d.drill > 0.0);
            if copper && !by.is_empty() {
                return Err(self.stuck(id, by));
            }
        }
        for (&id, before) in &self.touched {
            let now = self.w.touching(id);
            if before.iter().any(|b| !now.contains(b)) {
                return Err(self.stuck(id, vec![id]));
            }
        }
        Ok(())
    }
}

/// A line whose end goes to `to`: its last stretch keeps its direction where it can.
pub fn follow(pts: &[P], end: usize, to: P) -> Vec<P> {
    let mut line = pts.to_vec();
    if end == 0 {
        line.reverse();
    }
    let n = line.len();
    let mut ways: Vec<Vec<P>> = Vec::new();
    let mut offer = |keep: usize, tail: &[P]| {
        let mut way = line[..keep].to_vec();
        way.extend(tail);
        ways.push(simplify(&way));
    };
    if n >= 3 {
        let (a, b, c) = (line[n - 3], line[n - 2], line[n - 1]);
        if let Some(q) = crossing(a, sub(b, a), to, sub(c, b)) {
            if dot(sub(q, a), sub(b, a)) > 0.0 && dot(sub(to, q), sub(c, b)) > 0.0 && dist(b, q) <= 4.0 * dist(c, to) {
                offer(n - 2, &[tidy(q), to]);
            }
        }
        for posture in [Posture::Straight, Posture::Diagonal] {
            offer(n - 2, &bend(b, to, posture));
            offer(n - 3, &bend(a, to, posture));
        }
    } else {
        for posture in [Posture::Straight, Posture::Diagonal] {
            offer(0, &bend(line[0], to, posture));
        }
    }
    // Short, and without sharp corners.
    let price = |w: &[P]| {
        let sharp = w.windows(3).filter(|s| matches!((unit(s[1], s[0]), unit(s[1], s[2])), (Some(u), Some(v)) if dot(u, v) > -0.1)).count();
        length(w) + sharp as f64 * 1.0 + w.len() as f64 * 0.01
    };
    let mut best = ways.into_iter().min_by(|a, b| price(a).total_cmp(&price(b))).unwrap_or(line);
    if end == 0 {
        best.reverse();
    }
    best
}
