//! The routing itself, as a job.
//!
//! The copper on the board is free of conflicts at all times. One connection after the other is
//! searched for; where the best way crosses tracks the router may change, those are taken out and
//! wait for their turn again, and the places in dispute get dearer. That goes on until everything is
//! routed or nothing gets better any more. So whenever the work is stopped, what is finished counts.

use crate::access::{of_pad, of_part, Access};
use crate::ground::{Ground, PLACES};
use crate::report::{self, Left, Routed};
use crate::search::{Mode, Prices, Search, State, Way};
use crate::space::{dist, key, P, TINY};
use crate::wires::{cut, groups, holds, prune, Base, Groups, Kind, Part, Wire, Wires};
use crate::Options;
use electura_core::job::{Budget, Job, Progress};
use electura_core::netlist::{netlist, Netlist};
use electura_core::Project;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

/// Places looked at in one piece of work.
const PIECE: usize = 1500;
/// How often the zones are poured again to see what the new tracks have cut off.
const POURS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Route,
    /// What is still open is settled among the nets that are in each other's way: see [`Deal`].
    Deal,
    /// Pour the zones and look what is still connected.
    Pour,
    /// Route each net again without disturbing the others, now that it is known where they are.
    Tidy,
    Check,
    /// Find out what is in the way of what is left.
    Explain,
    Done,
}

/// The search that is going on.
struct Going {
    net: usize,
    mode: Mode,
    /// Pads of the group it set out from.
    pads: Vec<usize>,
}

/// A net that is being tidied up.
struct Tidying {
    net: usize,
    before: Vec<Wire>,
    cost: f64,
    open: usize,
}

/// Where several nets need the same few places, taking out one after the other does not help: the one
/// that is out is not seen by the rest. So here tracks may lie over each other for a while. What does is
/// routed again in every round, places in dispute get dearer, and so does lying over each other. The best
/// result without any conflict is kept meanwhile.
struct Deal {
    round: usize,
    /// Nets that are still to be looked at in this round.
    nets: Vec<usize>,
    /// The one at work, and how many more searches it may do.
    now: Option<(usize, usize)>,
    /// Nets that may have narrow tracks here, with the profile they had.
    narrow: Vec<(usize, usize)>,
    /// The pitch of the grid before it was refined.
    pitch: Option<f64>,
}

/// Rounds of a [`Deal`] at most.
const ROUNDS: usize = 18;

pub struct Router {
    pub(crate) project: Project,
    pub(crate) netlist: Netlist,
    pub(crate) g: Ground,
    pub(crate) w: Wires,
    s: Search,
    bases: Vec<Base>,
    /// Whether a net is to be routed, and how many groups of pads it may be left in.
    pub(crate) wanted: Vec<bool>,
    /// Of these, the nets that were named or that everything is wanted of.
    whole: Vec<bool>,
    goal: Vec<usize>,
    /// Pads of the components that were asked for.
    chosen: BTreeSet<usize>,
    /// Groups a net has more than it may.
    open: Vec<usize>,
    /// Per pad: how often a search set out from it.
    tries: Vec<u32>,
    /// What is waiting: tries so far, distance to go in micrometres, net.
    queue: BTreeSet<(u32, u64, usize)>,
    queued: Vec<Option<(u32, u64, usize)>>,
    /// Pads from which there is no way at all.
    dead: BTreeSet<usize>,
    access: HashMap<usize, Vec<Access>>,
    best: (usize, Vec<Wire>),
    pub(crate) begun: usize,
    phase: Phase,
    going: Option<Going>,
    tidying: Option<Tidying>,
    deal: Option<Deal>,
    tidy: Vec<usize>,
    tidied: bool,
    pours: usize,
    searches: usize,
    /// The search that last made it better.
    better: usize,
    patience: usize,
    pub(crate) left: Vec<Left>,
    explained: usize,
    shown: f64,
    changed: bool,
    zones: bool,
    effort: f64,
}

impl Router {
    pub fn new(project: &Project, options: &Options) -> Result<Router, String> {
        let netlist = netlist(project);
        let board = project.board.as_ref().ok_or("The project has no board yet. Update the board from the schematic first.")?;
        if !(options.effort > 0.0 && options.effort <= 100.0) {
            return Err("effort has to be more than 0".into());
        }
        let ours: BTreeSet<(&str, bool)> = board
            .tracks
            .iter()
            .filter(|t| t.auto && !t.locked)
            .map(|t| (t.id.as_str(), false))
            .chain(board.vias.iter().filter(|v| v.auto && !v.locked).map(|v| (v.id.as_str(), true)))
            .collect();
        let g = Ground::new(project, &netlist, &|id, via| ours.contains(&(id, via)))?;

        // What was asked for.
        let mut wanted = vec![options.nets.is_none() && options.components.is_none(); g.nets.len()];
        for name in options.nets.iter().flatten() {
            let n = g.nets.iter().position(|n| n.name == *name).ok_or_else(|| format!("there is no net '{name}'"))?;
            wanted[n] = true;
        }
        let mut chosen = BTreeSet::new();
        for r in options.components.iter().flatten() {
            if !board.components.iter().any(|c| c.reference == *r) {
                return Err(format!("there is no component '{r}' on the board"));
            }
            chosen.extend((0..g.pads.len()).filter(|&p| g.pads[p].reference == *r));
        }
        let whole = wanted.clone();
        chosen.iter().filter_map(|&p| g.pads[p].net).for_each(|n| wanted[n] = true);

        let nets = g.nets.len();
        let mut r = Router {
            w: Wires::new(&g),
            s: Search::new(&g),
            bases: vec![Base::default(); nets],
            goal: vec![1; nets],
            open: vec![0; nets],
            tries: vec![0; g.pads.len()],
            queue: BTreeSet::new(),
            queued: vec![None; nets],
            dead: BTreeSet::new(),
            access: HashMap::new(),
            best: (0, Vec::new()),
            begun: 0,
            phase: Phase::Route,
            going: None,
            tidying: None,
            deal: None,
            tidy: Vec::new(),
            tidied: false,
            pours: 0,
            searches: 0,
            better: 0,
            patience: 0,
            left: Vec::new(),
            explained: 0,
            shown: 0.0,
            changed: true,
            zones: !board.zones.is_empty(),
            effort: options.effort,
            project: project.clone(),
            netlist,
            wanted,
            whole: whole.clone(),
            chosen,
            g,
        };
        let before = r.load(options.redo, &whole);
        r.pour_again();
        for net in 0..nets {
            let now = groups(&r.g, &r.w, net, &r.bases[net]);
            r.goal[net] = if r.g.nets[net].pads.len() < 2 || !r.wanted[net] {
                now.open().max(1)
            } else if whole[net] {
                1
            } else {
                // Only the connections of the components that were asked for.
                now.open().saturating_sub(r.of_chosen(&now)).max(1)
            };
            r.update(net);
        }
        r.begun = r.open.iter().sum();
        r.best = (r.score(), r.w.all().copied().collect());
        if options.redo {
            // Nothing is given up for less.
            let fresh = std::mem::take(&mut r.best.1);
            r.w.clear();
            before.into_iter().for_each(|w| _ = r.w.add(&r.g, w));
            (0..nets).for_each(|n| r.update(n));
            let known = (r.score(), r.w.all().copied().collect());
            r.w.clear();
            fresh.into_iter().for_each(|w| _ = r.w.add(&r.g, w));
            (0..nets).for_each(|n| r.update(n));
            r.best = known;
        }
        r.patience = ((60 + 2 * r.begun) as f64 * r.effort) as usize;
        Ok(r)
    }

    /// Take over the router's own earlier tracks, as far as they still fit. With `redo` those of the
    /// nets that are to be routed are left out. Gives all of them.
    fn load(&mut self, redo: bool, whole: &[bool]) -> Vec<Wire> {
        let board = self.project.board.as_ref().expect("checked");
        let layers = self.g.space.layers;
        let number: HashMap<&str, usize> = self.g.nets.iter().enumerate().map(|(i, n)| (n.name.as_str(), i)).collect();
        let mut all: Vec<(Wire, bool)> = Vec::new();
        for (i, t) in board.tracks.iter().enumerate().filter(|(_, t)| t.auto && !t.locked && t.layer < layers) {
            let Some(&net) = number.get(t.net.as_str()) else { continue };
            all.extend(t.points().windows(2).map(|s| (Wire { net, kind: Kind::Line { layer: t.layer, a: s[0], b: s[1] }, half: t.width / 2.0, from: Some(i) }, true)));
        }
        for (i, v) in board.vias.iter().enumerate().filter(|(_, v)| v.auto && !v.locked) {
            let Some(&net) = number.get(v.net.as_str()) else { continue };
            let through = v.from.min(v.to) == 0 && v.from.max(v.to) + 1 == layers;
            all.push((Wire { net, kind: Kind::Via { p: [v.x, v.y], drill: v.drill }, half: v.diameter / 2.0, from: Some(board.tracks.len() + i) }, through));
        }
        // Those of other nets first: they are taken as they are.
        all.sort_by_key(|(w, _)| self.wanted[w.net]);
        for (wire, usable) in &all {
            let net = wire.net;
            if self.wanted[net] && (redo && whole[net] || !usable || !self.g.fits(net, &wire.shape(), wire.layer()) || !self.w.against(&self.g, wire).is_empty()) {
                continue;
            }
            self.w.add(&self.g, *wire);
        }
        for net in (0..self.g.nets.len()).filter(|&n| self.wanted[n]) {
            self.bases[net] = Base::new(&self.g, net);
            let ends: Vec<(P, Option<usize>)> = self.w.of[net].iter().map(|&i| self.w.get(i)).flat_map(|w| match w.kind {
                Kind::Line { layer, a, b } => vec![(a, Some(layer)), (b, Some(layer))],
                Kind::Via { p, .. } => vec![(p, None)],
            }).collect();
            for (p, layer) in ends {
                layer.map_or(0..layers, |l| l..l + 1).for_each(|l| cut(&self.g, &mut self.w, net, p, l));
            }
        }
        all.into_iter().map(|(w, _)| w).collect()
    }

    /// How many of the shortest links between the groups of a net lead to a chosen component.
    fn of_chosen(&self, now: &Groups) -> usize {
        let points = self.points(now);
        let mut tree = vec![false; points.len()];
        let mut count = 0;
        let Some(first) = points.iter().position(|p| !p.is_empty()) else { return 0 };
        tree[first] = true;
        while let Some((_, (a, b))) = (0..points.len()).filter(|&i| tree[i]).flat_map(|i| (0..points.len()).filter(|&j| !tree[j]).map(move |j| (i, j))).filter_map(|(i, j)| closest(&points[i], &points[j]).map(|c| (c.0, (c.1, c.2), j))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(d, pads, j)| {
            tree[j] = true;
            (d, pads)
        }) {
            count += usize::from(self.chosen.contains(&a) || self.chosen.contains(&b));
        }
        count
    }

    /// The pads of each group of a net.
    fn points(&self, now: &Groups) -> Vec<Vec<(P, usize)>> {
        let mut out = vec![Vec::new(); now.count];
        for (part, group) in now.parts.iter().zip(&now.of) {
            if let Part::Pad(p) = part {
                out[*group].push((self.g.pads[*p].at, *p));
            }
        }
        out
    }

    /// How much is open; what was closed before and is not any more counts double.
    fn score(&self) -> usize {
        self.open.iter().enumerate().map(|(n, o)| if self.wanted[n] { *o } else { 2 * o }).sum()
    }

    fn update(&mut self, net: usize) {
        if let Some(q) = self.queued[net].take() {
            self.queue.remove(&q);
        }
        if self.g.nets[net].pads.len() < 2 {
            return;
        }
        if self.bases[net].parts.is_empty() {
            self.bases[net] = Base::new(&self.g, net);
        }
        let now = groups(&self.g, &self.w, net, &self.bases[net]);
        self.open[net] = now.open().saturating_sub(self.goal[net]);
        if self.open[net] == 0 {
            return;
        }
        if let Some((tries, d, ..)) = self.next(&now) {
            let q = (tries, (d * 1000.0) as u64, net);
            self.queued[net] = Some(q);
            self.queue.insert(q);
        }
    }

    /// The groups to connect next: how often it was tried, how far they are apart, the one to set out
    /// from, and the other. What was tried least comes first, so that a dispute about one place does not
    /// keep the rest waiting.
    fn next(&self, now: &Groups) -> Option<(u32, f64, usize, usize)> {
        let points = self.points(now);
        let alive = |i: usize| !points[i].is_empty() && !points[i].iter().any(|(_, p)| self.dead.contains(p));
        let poured: Vec<bool> = (0..now.count).map(|i| now.parts.iter().zip(&now.of).any(|(p, g)| *g == i && matches!(p, Part::Piece(_)))).collect();
        let tries: Vec<u32> = points.iter().map(|g| g.iter().map(|(_, p)| self.tries[*p]).max().unwrap_or(0)).collect();
        let mut best: Option<(bool, u32, f64, usize, usize)> = None;
        for i in (0..now.count).filter(|&i| alive(i)) {
            for j in (i + 1..now.count).filter(|&j| alive(j)) {
                let Some((d, a, b)) = closest(&points[i], &points[j]) else { continue };
                // Poured copper is never far.
                let d = if poured[i] || poured[j] { d.min(2.0) } else { d };
                let later = !self.chosen.is_empty() && !self.chosen.contains(&a) && !self.chosen.contains(&b);
                // From the smaller one, and rather not from poured copper.
                let (from, to) = if (poured[i], points[i].len()) <= (poured[j], points[j].len()) { (i, j) } else { (j, i) };
                if best.is_none_or(|x| (later, tries[from], d) < (x.0, x.1, x.2)) {
                    best = Some((later, tries[from], d, from, to));
                }
            }
        }
        best.map(|(_, t, d, i, j)| (t, d, i, j))
    }

    fn prices(&self, mode: Mode) -> Prices {
        let mm = 10.0 / self.g.space.pitch;
        match mode {
            Mode::Push => Prices { via: (3.0 * mm) as u32, across: 5, taken: 60 },
            Mode::Share => {
                let round = self.deal.as_ref().map_or(0, |d| d.round);
                Prices { via: (3.0 * mm) as u32, across: 0, taken: (0..round).fold(40, |t, _| (t * 3 / 2).min(6000)) }
            }
            Mode::Keep => Prices { via: (4.0 * mm) as u32, across: 0, taken: 0 },
            Mode::Ask => Prices { via: (3.0 * mm) as u32, across: 0, taken: 100 },
        }
    }

    /// Start the search for the next connection of a net. False when there is none to look for.
    fn begin(&mut self, net: usize, mode: Mode) -> bool {
        self.w.count(&self.g, net, false);
        let now = groups(&self.g, &self.w, net, &self.bases[net]);
        let next = if now.open() > self.goal[net] { self.next(&now) } else { None };
        let Some((.., source, _)) = next else {
            self.w.count(&self.g, net, true);
            return false;
        };
        let per = self.g.space.per_layer;
        let mut starts = Vec::new();
        let mut goals: Vec<Vec<Access>> = vec![Vec::new(); now.count];
        let mut pieces = vec![false; self.g.pieces.len()];
        let mut pads = Vec::new();
        let mut holes = Vec::new();
        for (&part, &group) in now.parts.iter().zip(&now.of) {
            if let Part::Wire(id) = part {
                if let Kind::Via { p, .. } = self.w.get(id).kind {
                    holes.push(p);
                }
            }
            if let Part::Piece(k) = part {
                if group == source {
                    // Every so many places of the copper, where nothing is close.
                    let taken = &self.w.tracks[self.g.nets[net].profile];
                    let from = self.g.pieces[k].layer * per;
                    let some = (0..per).filter(|n| (n % self.g.space.w).is_multiple_of(6) && (n / self.g.space.w).is_multiple_of(6));
                    let half = self.g.nets[net].half(&self.g);
                    starts.extend(some.map(|n| from + n).filter(|&p| self.g.poured[p] == k as u16 + 1 && taken[p] == 0).map(|place| Access { place, stub: Vec::new(), half }));
                } else {
                    pieces[k] = now.pads[group] > 0 || self.g.pieces[k].rings.is_empty();
                }
                continue;
            }
            if group != source && now.pads[group] == 0 {
                continue;
            }
            let (g, access) = (&self.g, &mut self.access);
            let ways = of_part(g, &self.w, net, part, &mut |p| access.entry(p).or_insert_with(|| of_pad(g, net, p)).clone());
            if group == source {
                starts.extend(ways);
                if let Part::Pad(p) = part {
                    pads.push(p);
                }
            } else {
                goals[group].extend(ways);
            }
        }
        if mode == Mode::Push {
            pads.iter().for_each(|&p: &usize| self.tries[p] += 1);
        }
        let prices = self.prices(mode);
        self.s.begin(&self.g, &self.w, net, mode, prices, starts, goals, pieces, &holes);
        self.going = Some(Going { net, mode, pads });
        self.searches += 1;
        true
    }

    /// The wires of a way that was found.
    pub(crate) fn wires_of(&self, net: usize, way: &Way) -> Vec<Wire> {
        let space = &self.g.space;
        let per = space.per_layer;
        let half = self.g.nets[net].half(&self.g);
        let mut out: Vec<Wire> = Vec::new();
        let line = |layer: usize, a: P, b: P, half: f64, out: &mut Vec<Wire>| {
            if key(a) != key(b) {
                out.push(Wire { net, kind: Kind::Line { layer, a, b }, half, from: None });
            }
        };
        let first = way.places[0];
        for s in way.start.stub.windows(2) {
            line(first / per, s[0], s[1], way.start.half, &mut out);
        }
        let mut i = 0;
        while i + 1 < way.places.len() {
            let (a, b) = (way.places[i], way.places[i + 1]);
            if a / per != b / per {
                out.push(Wire { net, kind: Kind::Via { p: space.at(a), drill: self.g.via_drill }, half: self.g.via_radius, from: None });
                i += 1;
                continue;
            }
            // As far as it goes straight on.
            let step = b as i64 - a as i64;
            let mut j = i + 1;
            while j + 1 < way.places.len() && way.places[j + 1] as i64 - way.places[j] as i64 == step && way.places[j + 1] / per == a / per {
                j += 1;
            }
            line(a / per, space.at(a), space.at(way.places[j]), half, &mut out);
            i = j;
        }
        if let (Some(end), Some(&last)) = (&way.end, way.places.last()) {
            for s in end.stub.windows(2).rev() {
                line(last / per, s[1], s[0], end.half, &mut out);
            }
        }
        out
    }

    /// Put a way on the board. False when it does not fit after all.
    fn commit(&mut self, net: usize, way: &Way, mode: Mode) -> bool {
        let new = self.wires_of(net, way);
        let mut hit: BTreeSet<usize> = BTreeSet::new();
        let mut fits = true;
        for w in &new {
            fits &= self.g.fits(net, &w.shape(), w.layer());
            hit.extend(self.w.against(&self.g, w));
        }
        if !fits || mode == Mode::Keep && !hit.is_empty() {
            // The grid says yes and the rules say no, by a hair: not this way again.
            for &p in &way.places {
                self.s.history[p] = self.s.history[p].saturating_add(200);
            }
            return false;
        }
        let per = self.g.space.per_layer;
        if mode == Mode::Share {
            hit.clear();
        }
        let taken = &self.w.tracks[self.g.nets[net].profile];
        let mut passed = way.places.clone();
        for access in std::iter::once(&way.start).chain(&way.end) {
            let from = access.place - access.place % per;
            passed.extend(access.stub.windows(2).flat_map(|s| self.g.space.along(s[0], s[1])).map(|(n, _)| from + n));
        }
        passed.sort_unstable();
        passed.dedup();
        for p in passed.into_iter().filter(|&p| mode == Mode::Push && taken[p] > 0) {
            self.s.history[p] = (self.s.history[p] + 12).min(4000);
        }
        let taken = &self.w.vias[self.g.nets[net].profile];
        for n in way.places.windows(2).filter(|p| p[0] / per != p[1] / per).map(|p| p[0] % per).filter(|&n| mode == Mode::Push && taken[n] > 0) {
            self.s.history_via[n] = (self.s.history_via[n] + 12).min(4000);
        }
        let mut disturbed = BTreeSet::new();
        for id in hit {
            let gone = self.w.remove(&self.g, id);
            disturbed.insert(gone.net);
            // A via that was in the way learns too, or it would come back to the same point.
            if let Kind::Via { p, .. } = gone.kind {
                let s = &mut self.s;
                self.g.space.cover(&electura_core::board::Shape::circle(p[0], p[1], 0.0), 1.5 * self.g.space.pitch, |n| s.history_via[n] = (s.history_via[n] + 12).min(4000));
            }
        }
        for &n in &disturbed {
            prune(&self.g, &mut self.w, n, &self.bases[n]);
        }
        for (access, place) in [(Some(&way.start), way.places[0]), (way.end.as_ref(), way.places[way.places.len() - 1])] {
            let Some(access) = access else { continue };
            let p = access.stub.first().copied().unwrap_or_else(|| self.g.space.at(place));
            cut(&self.g, &mut self.w, net, p, place / per);
        }
        for w in new {
            self.w.lay(&self.g, w);
        }
        for n in disturbed {
            self.update(n);
        }
        self.update(net);
        self.changed = true;
        true
    }

    fn restore(&mut self, wires: Vec<Wire>) {
        self.w.clear();
        for w in wires {
            self.w.add(&self.g, w);
        }
        (0..self.g.nets.len()).for_each(|n| self.update(n));
        self.changed = true;
    }

    /// Whether a result is worth more than the best one so far.
    fn note(&mut self) {
        let score = self.score();
        if score < self.best.0 {
            self.better = self.searches;
        }
        if score <= self.best.0 {
            self.best = (score, self.w.all().copied().collect());
        }
    }

    /// Pour the zones for the copper as it is now.
    fn pour_again(&mut self) {
        if self.zones {
            let now = report::with_wires(self).0;
            let Router { g, w, .. } = self;
            let profiles: Vec<usize> = g.nets.iter().map(|n| n.profile).collect();
            g.pour(&now, &|net, place| w.tracks[profiles[net]][place] > 0);
        }
        for net in 0..self.g.nets.len() {
            self.bases[net] = Base::new(&self.g, net);
        }
    }

    // -----------------------------------------------------------------------------------------
    // One piece of work

    fn piece(&mut self) {
        if let Some(going) = self.going.take() {
            match self.s.run(&self.g, &self.w, PIECE) {
                State::Working => self.going = Some(going),
                State::Nothing => {
                    self.w.count(&self.g, going.net, true);
                    self.finished(going, None);
                }
                State::Found(way) => {
                    self.w.count(&self.g, going.net, true);
                    self.finished(going, Some(way));
                }
            }
            return;
        }
        match self.phase {
            Phase::Route => {
                let next = self.queue.first().copied();
                let tired = self.searches - self.better > self.patience;
                match next {
                    Some(q) if !tired => {
                        self.queue.remove(&q);
                        self.queued[q.2] = None;
                        if !self.begin(q.2, Mode::Push) {
                            self.open[q.2] = 0;
                            self.update(q.2);
                        }
                    }
                    _ => {
                        if self.score() > self.best.0 {
                            let best = self.best.1.clone();
                            self.restore(best);
                        }
                        self.phase = if self.score() > 0 { Phase::Deal } else { Phase::Pour };
                    }
                }
            }
            Phase::Deal => self.settle(),
            Phase::Pour => self.look_at_zones(),
            Phase::Tidy => self.tidy_next(),
            Phase::Check => {
                if !report::check(self) {
                    self.left = report::left(self);
                    self.phase = if self.left.is_empty() { Phase::Done } else { Phase::Explain };
                }
            }
            Phase::Explain => {
                if self.explained < self.left.len() {
                    let i = self.explained;
                    self.explained += 1;
                    report::explain(self, i);
                } else {
                    self.phase = Phase::Done;
                }
            }
            Phase::Done => {}
        }
    }

    fn finished(&mut self, going: Going, way: Option<Way>) {
        let net = going.net;
        if self.phase == Phase::Tidy {
            let done = way.is_some_and(|w| self.commit(net, &w, Mode::Keep));
            if !(done && self.begin(net, Mode::Keep)) {
                self.tidied_up();
            }
            return;
        }
        if self.phase == Phase::Deal {
            match way {
                Some(way) => _ = self.commit(net, &way, Mode::Share),
                None => self.dead.extend(going.pads),
            }
            self.update(net);
            return;
        }
        match way {
            Some(way) => {
                if !self.commit(net, &way, going.mode) {
                    self.update(net);
                }
                self.note();
            }
            None => {
                self.dead.extend(going.pads);
                self.update(net);
            }
        }
    }

    /// The tracks and vias of a net that others are too close to.
    fn disputed(&self, net: usize) -> Vec<usize> {
        self.w.of[net].iter().copied().filter(|&i| !self.w.against(&self.g, self.w.get(i)).is_empty()).collect()
    }

    /// One step of a [`Deal`].
    fn settle(&mut self) {
        let Some(mut deal) = self.deal.take() else {
            self.s.history.fill(0);
            self.s.history_via.fill(0);
            let nets = (0..self.g.nets.len()).filter(|&n| self.queued[n].is_some()).rev().collect();
            self.deal = Some(Deal { round: 0, nets, now: None, narrow: Vec::new(), pitch: None });
            return;
        };
        if let Some((net, more)) = deal.now.take() {
            if more > 0 && self.open[net] > 0 {
                deal.now = Some((net, more - 1));
                self.deal = Some(deal);
                if !self.begin(net, Mode::Share) {
                    self.deal.as_mut().expect("just set").now = None;
                }
                return;
            }
        }
        if let Some(net) = deal.nets.pop() {
            let bad = self.disputed(net);
            if !bad.is_empty() {
                bad.into_iter().for_each(|i| _ = self.w.remove(&self.g, i));
                prune(&self.g, &mut self.w, net, &self.bases[net]);
                self.update(net);
            }
            deal.now = Some((net, self.open[net] + 4));
            self.deal = Some(deal);
            return;
        }
        // The end of a round.
        let mut nets = Vec::new();
        for net in 0..self.g.nets.len() {
            let bad = self.disputed(net);
            if !bad.is_empty() {
                self.remember(net, &bad);
                nets.push(net);
            }
        }
        if nets.is_empty() {
            self.note();
        }
        deal.round += 1;
        if nets.is_empty() || deal.round >= (ROUNDS as f64 * self.effort.sqrt()) as usize {
            // Everybody who had to do with it once more, with narrow tracks on a finer grid: a gap that
            // is just wide enough may lie between two lines of the usual one. Then that is it.
            let last = !deal.narrow.is_empty();
            nets.extend((0..self.g.nets.len()).filter(|&n| self.open[n] > 0));
            self.widen(&mut deal);
            if self.score() > self.best.0 || !self.fine() {
                let best = self.best.1.clone();
                self.restore(best);
            }
            if last || self.score() == 0 {
                self.phase = Phase::Pour;
                return;
            }
            nets.extend((0..self.g.nets.len()).filter(|&n| self.queued[n].is_some()));
            nets.sort_unstable();
            nets.dedup();
            let board = self.project.board.as_ref().expect("checked");
            deal.narrow = nets.iter().map(|&n| (n, self.g.narrow(board, n))).collect();
            let pitch = self.g.space.pitch;
            if (self.g.places() * 4) as f64 <= PLACES {
                deal.pitch = Some(pitch);
            }
            self.regrid(if deal.pitch.is_some() { pitch / 2.0 } else { pitch });
            deal.round = 0;
        }
        // Another one begins every time.
        let turn = deal.round % nets.len();
        nets.rotate_left(turn);
        deal.nets = nets;
        self.deal = Some(deal);
    }

    /// Whether nothing is in anything's way.
    fn fine(&self) -> bool {
        (0..self.g.nets.len()).all(|n| self.disputed(n).is_empty())
    }

    /// Go on with another grid.
    fn regrid(&mut self, pitch: f64) {
        self.g.regrid(self.project.board.as_ref().expect("checked"), pitch);
        let wires: Vec<Wire> = self.w.all().copied().collect();
        self.w = Wires::new(&self.g);
        self.s = Search::new(&self.g);
        self.access.clear();
        self.dead.clear();
        wires.into_iter().for_each(|w| _ = self.w.add(&self.g, w));
        self.pour_again();
        (0..self.g.nets.len()).for_each(|n| self.update(n));
        self.changed = true;
    }

    /// The end of narrow tracks: each gets its width back where there is room for it.
    fn widen(&mut self, deal: &mut Deal) {
        for (net, profile) in deal.narrow.drain(..) {
            self.g.nets[net].profile = profile;
            let full = self.g.profiles[profile].half;
            for id in self.w.of[net].clone() {
                let was = *self.w.get(id);
                if was.from.is_some() || was.layer().is_none() || was.half >= full - TINY {
                    continue;
                }
                self.w.remove(&self.g, id);
                let steps = ((full - was.half) / 0.025).ceil() as usize;
                let wider = (0..steps).map(|i| Wire { half: full - 0.025 * i as f64, ..was }).find(|w| self.g.fits(net, &w.shape(), w.layer()) && self.w.against(&self.g, w).is_empty());
                self.w.add(&self.g, wider.unwrap_or(was));
            }
        }
        if let Some(pitch) = deal.pitch.take() {
            self.regrid(pitch);
        }
        self.access.clear();
    }

    /// Make the places dearer at which tracks of a net and of others are too close.
    fn remember(&mut self, net: usize, bad: &[usize]) {
        self.w.count(&self.g, net, false);
        let (space, profile) = (&self.g.space, self.g.nets[net].profile);
        for &id in bad {
            match self.w.get(id).kind {
                Kind::Line { layer, a, b } => {
                    for (n, _) in space.along(a, b) {
                        let place = layer * space.per_layer + n;
                        if self.w.tracks[profile][place] > 0 {
                            self.s.history[place] = (self.s.history[place] + 10).min(4000);
                        }
                    }
                }
                Kind::Via { p, .. } => {
                    if let Some(n) = space.nearest(p) {
                        self.s.history_via[n] = (self.s.history_via[n] + 40).min(4000);
                    }
                }
            }
        }
        self.w.count(&self.g, net, true);
    }

    fn look_at_zones(&mut self) {
        for net in (0..self.g.nets.len()).filter(|&n| self.wanted[n]) {
            prune(&self.g, &mut self.w, net, &self.bases[net]);
        }
        let again = self.zones && self.pours < POURS;
        if again {
            self.pours += 1;
            self.pour_again();
            (0..self.g.nets.len()).for_each(|n| self.update(n));
            self.best = (self.score(), self.w.all().copied().collect());
            self.better = self.searches;
            if !self.queue.is_empty() {
                self.phase = Phase::Route;
                return;
            }
        }
        if self.tidied {
            self.phase = Phase::Check;
            return;
        }
        self.tidied = true;
        self.phase = Phase::Tidy;
        // Twice: what one net gives up, another can use.
        let mut nets: Vec<usize> = (0..self.g.nets.len()).filter(|&n| self.w.of[n].iter().any(|&i| self.w.get(i).from.is_none())).collect();
        nets.sort_by_key(|&n| (self.w.of[n].len(), n));
        self.tidy = nets.iter().chain(&nets).rev().copied().collect();
    }

    fn cost(&self, net: usize) -> f64 {
        let via = 4.0;
        self.w.of[net].iter().map(|&i| self.w.get(i)).map(|w| if w.layer().is_some() { w.length() + 0.02 } else { via }).sum()
    }

    fn tidy_next(&mut self) {
        let Some(net) = self.tidy.pop() else {
            self.phase = if self.zones { Phase::Pour } else { Phase::Check };
            return;
        };
        let before: Vec<Wire> = self.w.of[net].iter().map(|&i| *self.w.get(i)).collect();
        let cost = self.cost(net);
        let open = groups(&self.g, &self.w, net, &self.bases[net]).open();
        for id in self.w.of[net].clone() {
            if self.w.get(id).from.is_none() {
                self.w.remove(&self.g, id);
            }
        }
        prune(&self.g, &mut self.w, net, &self.bases[net]);
        self.tidying = Some(Tidying { net, before, cost, open });
        if !self.begin(net, Mode::Keep) {
            self.tidied_up();
        }
    }

    fn tidied_up(&mut self) {
        let Some(t) = self.tidying.take() else { return };
        prune(&self.g, &mut self.w, t.net, &self.bases[t.net]);
        let open = groups(&self.g, &self.w, t.net, &self.bases[t.net]).open();
        if open > t.open || open == t.open && self.cost(t.net) >= t.cost - 1e-6 {
            for id in self.w.of[t.net].clone() {
                self.w.remove(&self.g, id);
            }
            for w in t.before {
                self.w.add(&self.g, w);
            }
        }
        self.update(t.net);
        self.changed = true;
    }

    // -----------------------------------------------------------------------------------------

    /// Work to the end.
    pub fn finish(mut self) -> Routed {
        while self.phase != Phase::Done {
            self.piece();
        }
        report::routed(&self)
    }

    /// End the work with what there is.
    fn wind_up(&mut self) {
        if let Some(going) = self.going.take() {
            self.w.count(&self.g, going.net, true);
        }
        if self.tidying.is_some() {
            self.tidied_up();
        }
        let deal = self.deal.take();
        let dealt = deal.is_some();
        if let Some(mut deal) = deal {
            self.widen(&mut deal);
        }
        if dealt || matches!(self.phase, Phase::Route | Phase::Pour) && self.score() > self.best.0 {
            let best = self.best.1.clone();
            self.restore(best);
        }
        for net in (0..self.g.nets.len()).filter(|&n| self.wanted[n]) {
            prune(&self.g, &mut self.w, net, &self.bases[net]);
        }
        while report::check(self) {}
        self.left = report::left(self);
        for i in 0..self.left.len() {
            self.left[i].why = "Stopped before its turn came.".into();
        }
        self.phase = Phase::Done;
    }

    fn progress(&mut self) -> f64 {
        let total = self.begun.max(1) as f64;
        let now = match self.phase {
            Phase::Route | Phase::Deal | Phase::Pour => 0.8 * (1.0 - self.best.0 as f64 / total).clamp(0.0, 1.0),
            Phase::Tidy => 0.8 + 0.15 * (1.0 - self.tidy.len() as f64 / (2 * self.g.nets.len()).max(1) as f64),
            Phase::Check => 0.96,
            Phase::Explain => 0.97,
            Phase::Done => 1.0,
        };
        self.shown = self.shown.max(now);
        self.shown
    }

    fn message(&self) -> String {
        match self.phase {
            Phase::Route => format!("{} of {} connections routed", self.begun.saturating_sub(self.best.0), self.begun),
            Phase::Deal => format!("{} of {} connections routed, making room for the rest", self.begun.saturating_sub(self.best.0), self.begun),
            Phase::Pour => "Pouring the copper zones".into(),
            Phase::Tidy => "Tidying up".into(),
            Phase::Check => "Checking against the design rules".into(),
            Phase::Explain => "Looking what is in the way".into(),
            Phase::Done => "Routed".into(),
        }
    }

    /// What is on the board now: `[layer, width, x1, y1, x2, y2]` of each new line, `[x, y, diameter]`
    /// of each new via.
    fn preview(&mut self) -> Option<Value> {
        if !std::mem::take(&mut self.changed) {
            return None;
        }
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        let (mut lines, mut vias) = (Vec::new(), Vec::new());
        for w in self.w.all().filter(|w| w.from.is_none()) {
            match w.kind {
                Kind::Line { layer, a, b } => lines.push(json!([layer, round(2.0 * w.half), round(a[0]), round(a[1]), round(b[0]), round(b[1])])),
                Kind::Via { p, .. } => vias.push(json!([round(p[0]), round(p[1]), round(2.0 * w.half)])),
            }
        }
        Some(json!({ "lines": lines, "vias": vias }))
    }

    /// Search from one place to another through everything, and give the wires of that way.
    pub(crate) fn ask(&mut self, net: usize, from: usize, to: usize) -> Option<Vec<Wire>> {
        self.w.count(&self.g, net, false);
        let half = self.g.nets[net].half(&self.g);
        let at = |place: usize| Access { place, stub: Vec::new(), half };
        let prices = self.prices(Mode::Ask);
        self.s.begin(&self.g, &self.w, net, Mode::Ask, prices, vec![at(from)], vec![vec![at(to)]], Vec::new(), &[]);
        let found = loop {
            match self.s.run(&self.g, &self.w, 1 << 20) {
                State::Working => {}
                State::Nothing => break None,
                State::Found(way) => break Some(self.wires_of(net, &way)),
            }
        };
        self.w.count(&self.g, net, true);
        found
    }

    /// Take away new wires, and what then hangs loose. Tells whether there were any.
    pub(crate) fn take_back(&mut self, which: &dyn Fn(&Wire) -> bool) -> bool {
        let mut any = false;
        for net in 0..self.g.nets.len() {
            let bad: Vec<usize> = self.w.of[net].iter().copied().filter(|&i| self.w.get(i).from.is_none() && which(self.w.get(i))).collect();
            if bad.is_empty() {
                continue;
            }
            any = true;
            bad.into_iter().for_each(|i| _ = self.w.remove(&self.g, i));
            prune(&self.g, &mut self.w, net, &self.bases[net]);
            self.update(net);
        }
        any
    }

    /// The pad nearest to a point on the copper of a net, of those that hang together with it.
    pub(crate) fn pad_at(&self, net: usize, p: P, layer: usize) -> Option<usize> {
        let now = groups(&self.g, &self.w, net, &self.bases[net]);
        let here = now.parts.iter().position(|&part| holds(&self.g, &self.w, part, p, layer))?;
        let points = &self.points(&now)[now.of[here]];
        points.iter().min_by(|a, b| dist(a.0, p).total_cmp(&dist(b.0, p))).map(|(_, pad)| *pad)
    }

    /// Whether a connection between two pads is one of those to be routed.
    pub(crate) fn asked_for(&self, net: usize, pads: [Option<usize>; 2]) -> bool {
        self.chosen.is_empty() || self.whole[net] || pads.iter().flatten().any(|p| self.chosen.contains(p))
    }
}

/// The closest two points of two lists: distance and the pads they belong to.
fn closest(a: &[(P, usize)], b: &[(P, usize)]) -> Option<(f64, usize, usize)> {
    let mut best: Option<(f64, usize, usize)> = None;
    for (p, i) in a {
        for (q, j) in b {
            let d = dist(*p, *q);
            if best.is_none_or(|x| d < x.0) {
                best = Some((d, *i, *j));
            }
        }
    }
    best
}

impl Job for Router {
    fn step(&mut self, budget: &Budget) -> Progress {
        loop {
            self.piece();
            if self.phase == Phase::Done {
                let result = serde_json::to_value(report::routed(self)).unwrap_or(Value::Null);
                return Progress { done: true, progress: 1.0, message: self.message(), preview: None, result: Some(result) };
            }
            if budget.spent() {
                return Progress { done: false, progress: self.progress(), message: self.message(), preview: self.preview(), result: None };
            }
        }
    }

    fn cancel(&mut self, keep: bool) -> Option<Value> {
        if !keep {
            return None;
        }
        self.wind_up();
        let routed = report::routed(self);
        (!routed.proposal.changes.is_empty()).then(|| serde_json::to_value(routed).unwrap_or(Value::Null))
    }
}
