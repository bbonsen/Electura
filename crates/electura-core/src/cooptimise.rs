//! Placement and routing together.
//!
//! A placer does not know which tracks will fit, and a router cannot move what is in its way. Here
//! the two take turns: components without a place get one, everything is routed, and where a
//! connection stays open the components around it are moved a little, one after the other, until it
//! fits. Every attempt starts from the best board so far and is only kept when fewer connections are
//! open after it, so the outcome is never worse than the start.
//!
//! This module knows neither the placer nor the router: it says what they have to offer ([`Places`],
//! [`Routes`]), and `electura-api` connects the two crates to it.
//!
//! What never changes: locked components, tracks and vias, components that are not from the
//! schematic, everything that is neither a component nor a track nor a via, and what a person
//! drew, unless [`Options::drawn`] allows it. A component that such a track leads to stays too.
//!
//! ```text
//! place ─► route ─► route again ─► move something, route ─► … ─► another arrangement ─► …
//!            └───────── stop as soon as nothing is open ─────────┘
//! ```

mod changes;
mod moves;

use crate::board::component_box;
use crate::connectivity::ratsnest;
use crate::drc::{check_with, DrcReport};
use crate::geom::point_in_polygon;
use crate::job::{Budget, Job, Progress};
use crate::netlist::{natural_cmp, netlist, Netlist, Severity};
use crate::proposal::Proposal;
use crate::{Board, BoardComponent, Project};
use moves::{Attempt, Kind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

// ---------------------------------------------------------------------------------------------
// What a placer and a router offer

/// Work under way, moved on in steps like a [`Job`].
pub trait Work<T>: Send {
    /// As [`Job::step`]; only the result is asked for with [`Work::end`].
    fn step(&mut self, budget: &Budget) -> Progress;

    /// The result; before the work is done, the best so far, if there is one worth having.
    fn end(self: Box<Self>) -> Option<T>;
}

/// What to place, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceRequest {
    /// References of the components to place. The others stay where they are.
    pub components: Vec<String>,
    /// How far one may go from where it is, in millimetres; `None`: anywhere.
    pub within: Option<f64>,
    pub seed: u64,
    /// Room between components: 1 is usual, more keeps them further apart.
    pub room: f64,
    pub effort: f64,
}

/// A board with its components in new places. The placer changes nothing else.
#[derive(Clone, Debug)]
pub struct Arrangement {
    pub project: Project,
}

pub trait Places: Send {
    fn place(&self, project: &Project, request: &PlaceRequest) -> Result<Box<dyn Work<Arrangement>>, String>;
}

/// A board on which everything is routed for which there was a way. The router adds and changes only
/// tracks and vias marked `auto` that are not locked, and lays those anew that no longer fit.
#[derive(Clone, Debug)]
pub struct Routing {
    pub project: Project,
    pub open: Vec<Open>,
}

pub trait Routes: Send {
    fn route(&self, project: &Project, effort: f64) -> Result<Box<dyn Work<Routing>>, String>;
}

/// A connection that stayed open.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Open {
    pub net: String,
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub from_item: String,
    pub to_item: String,
    pub from_layer: usize,
    pub to_layer: usize,
    /// Why, in words.
    pub why: String,
    pub blockers: Vec<Blocker>,
}

/// Something in the way of a connection: its key as in a proposal, or `n:<net>` for the tracks of a
/// net, or nothing for the edge of the board.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Blocker {
    pub item: String,
    pub text: String,
    pub at: [f64; 2],
}

// ---------------------------------------------------------------------------------------------
// Options and result

/// Which components get a new place before anything is routed.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// Those that wait beside the board. On a board fresh from the schematic that is all of them.
    #[default]
    Waiting,
    /// All that may move, from nothing.
    All,
    /// None.
    None,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub place: Place,
    /// References of the components that may be placed or moved; not given: all that are not locked.
    pub components: Option<Vec<String>>,
    /// How far a component may be moved to let a track pass, in millimetres. 0: not at all.
    pub within: f64,
    /// Tracks and vias a person drew may be changed as well, unless they are locked.
    pub drawn: bool,
    /// Another number, another arrangement; the same number, the same result.
    pub seed: u64,
    /// Room between components when they are placed: 1 as the parts suggest, 0 to 3.
    pub room: f64,
    /// How long to try when it gets difficult.
    pub effort: f64,
}

impl Default for Options {
    fn default() -> Options {
        Options { place: Place::Waiting, components: None, within: 2.0, drawn: false, seed: 1, room: 1.0, effort: 1.0 }
    }
}

/// A component that was moved to let a track pass, or placed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    #[serde(rename = "ref")]
    pub reference: String,
    /// How far, in millimetres.
    pub by: f64,
    /// By how many degrees it was turned.
    pub turned: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Connections made, and those still open.
    pub routed: usize,
    pub open: Vec<Open>,
    /// Components that got a place, and those for which there was no room.
    pub placed: Vec<String>,
    pub unplaced: Vec<String>,
    /// Components that had a place and were moved.
    pub moved: Vec<Moved>,
    /// Length of new and changed tracks in millimetres, and the number of new vias.
    pub length: f64,
    pub vias: usize,
    /// Arrangements that were made, and attempts at moving something out of the way.
    pub arrangements: usize,
    pub attempts: usize,
}

/// The result: a proposal, and its report beside it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Outcome {
    #[serde(flatten)]
    pub proposal: Proposal,
    pub report: Report,
}

// ---------------------------------------------------------------------------------------------
// The work

/// Arrangements to try at most, and attempts to move something for each of them, at effort 1.
const ARRANGEMENTS: usize = 3;
const ATTEMPTS: f64 = 120.0;
/// Share of the effort for a first look at a move. Where there is room now the router finds it soon;
/// only when no move helps that way, each gets the full effort.
const GLANCE: f64 = 0.15;

/// A board with what is known about it.
#[derive(Clone)]
struct State {
    project: Project,
    /// Components beside the board, open connections, and what the copper costs. Less is better, and
    /// what comes first counts first.
    waiting: usize,
    unrouted: usize,
    cost: f64,
    open: Vec<Open>,
}

impl State {
    fn beats(&self, other: &State) -> bool {
        (self.waiting, self.unrouted) < (other.waiting, other.unrouted)
    }
}

enum Phase {
    Placing(Box<dyn Work<Arrangement>>),
    Routing(Box<dyn Work<Routing>>),
    /// Choose the next attempt.
    Next,
    /// A few components are being shifted by the placer, all at once.
    Shifting(Box<dyn Work<Arrangement>>, String),
    /// The routing after a move.
    Trying(Box<dyn Work<Routing>>, String),
    Done,
}

/// Places and routes; see the module description.
pub struct CoOptimiser<P, R> {
    placer: P,
    router: R,
    options: Options,
    netlist: Netlist,
    /// The project as it was given.
    given: Project,
    /// The same with what may be changed marked `auto`.
    start: State,
    /// Faults that were there before.
    known: BTreeSet<Fault>,
    /// Components that get a place first.
    placing: Vec<String>,
    /// Components that may be moved.
    movable: BTreeSet<String>,
    phase: Phase,
    /// Which arrangement this is, from 0, and how many the placer has made.
    arrangement: usize,
    arrangements: usize,
    /// Where the components stood when moving them began: none goes further from there than allowed.
    homes: BTreeMap<String, [f64; 2]>,
    /// The best board of this arrangement, and of all.
    now: Option<State>,
    best: Option<State>,
    /// What to look at meanwhile, and whether that is new.
    picture: Project,
    fresh: bool,
    /// What the check finds about the places of the components of `now`.
    allowed: BTreeSet<Fault>,
    queue: VecDeque<Attempt>,
    /// Boards that a first look did not help with, to be routed with full effort: what was moved, and how
    /// that is told.
    second: VecDeque<(Project, String)>,
    /// Attempts of this arrangement, and in all.
    tried: usize,
    attempts: usize,
    shown: f64,
}

/// A finding of the design rule check: its code and what it is about.
type Fault = (String, Vec<String>);

impl<P: Places, R: Routes> CoOptimiser<P, R> {
    /// Check the arguments and set the work up.
    pub fn new(placer: P, router: R, project: &Project, options: &Options) -> Result<Self, String> {
        let board = project.board.as_ref().ok_or("The project has no board yet. Update the board from the schematic first.")?;
        if !(options.effort > 0.0 && options.effort <= 100.0) {
            return Err("effort has to be more than 0".into());
        }
        if !(options.within >= 0.0 && options.within.is_finite()) {
            return Err("within is a distance in millimetres".into());
        }
        if let Some(r) = options.components.iter().flatten().find(|r| !board.components.iter().any(|c| c.reference == **r)) {
            return Err(format!("There is no component '{r}' on the board."));
        }
        let netlist = netlist(project);
        let mut start = project.clone();
        if options.drawn {
            let b = start.board.as_mut().expect("just seen");
            b.tracks.iter_mut().filter(|t| !t.locked).for_each(|t| t.auto = true);
            b.vias.iter_mut().filter(|v| !v.locked).for_each(|v| v.auto = true);
        }
        let held = moves::held(&start, &netlist);
        let known_parts: BTreeSet<&str> = netlist.components.iter().map(|c| c.reference.as_str()).collect();
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        board.components.iter().for_each(|c| *count.entry(&c.reference).or_default() += 1);
        let may = |c: &&BoardComponent| {
            !c.locked
                && !c.free
                && known_parts.contains(c.reference.as_str())
                && count[c.reference.as_str()] == 1
                && !held.contains(&c.reference)
                && project.footprints.contains_key(&c.footprint)
                && options.components.as_ref().is_none_or(|l| l.contains(&c.reference))
        };
        let movable: BTreeSet<String> = board.components.iter().filter(may).map(|c| c.reference.clone()).collect();
        let placing = match options.place {
            Place::None => Vec::new(),
            Place::All => movable.iter().cloned().collect(),
            Place::Waiting => waiting(project).into_iter().filter(|r| movable.contains(r)).collect(),
        };
        let report = check_with(&start, &netlist);
        let known = faults(&report);
        let start = state(start, &report, Vec::new());
        let mut job = CoOptimiser {
            known,
            placer,
            router,
            options: options.clone(),
            netlist,
            given: project.clone(),
            start,
            placing,
            movable,
            phase: Phase::Done,
            arrangement: 0,
            arrangements: 0,
            homes: BTreeMap::new(),
            now: None,
            best: None,
            picture: project.clone(),
            fresh: false,
            allowed: BTreeSet::new(),
            queue: VecDeque::new(),
            second: VecDeque::new(),
            tried: 0,
            attempts: 0,
            shown: 0.0,
        };
        job.phase = job.arrange()?;
        Ok(job)
    }

    /// Work until done.
    pub fn finish(mut self) -> Outcome {
        while !self.step(&Budget::pieces(u64::MAX)).done {}
        self.outcome()
    }

    /// The beginning of an arrangement.
    fn arrange(&mut self) -> Result<Phase, String> {
        if self.placing.is_empty() {
            return self.route_first(self.start.project.clone());
        }
        // Another one begins elsewhere, and leaves more room.
        let request = PlaceRequest {
            components: self.placing.clone(),
            within: None,
            seed: self.options.seed.wrapping_add(self.arrangement as u64),
            room: (self.options.room * (1.0 + 0.4 * self.arrangement as f64)).min(3.0),
            effort: self.options.effort,
        };
        let work = self.placer.place(&bare(&self.start.project), &request)?;
        self.arrangements += 1;
        Ok(Phase::Placing(work))
    }

    fn route_first(&mut self, project: Project) -> Result<Phase, String> {
        self.homes = board(&project).components.iter().map(|c| (c.reference.clone(), [c.x, c.y])).collect();
        self.now = None;
        self.tried = 0;
        self.queue.clear();
        self.second.clear();
        let work = self.router.route(&project, self.options.effort)?;
        self.look_at(project);
        Ok(Phase::Routing(work))
    }

    fn look_at(&mut self, project: Project) {
        self.picture = project;
        self.fresh = true;
    }

    /// A board as it came from the router, unless something is wrong with it.
    fn judged(&self, routing: Routing) -> Option<State> {
        let report = check_with(&routing.project, &self.netlist);
        let sound = self.untouched(&routing.project) && faults(&report).is_subset(&self.known);
        sound.then(|| state(routing.project, &report, routing.open))
    }

    /// Whether everything is as it was that must be.
    fn untouched(&self, project: &Project) -> bool {
        let same = |p: &Project| {
            let mut p = p.clone();
            let b = p.board.as_mut().expect("has one");
            b.components.iter_mut().filter(|c| self.movable.contains(&c.reference)).for_each(|c| (c.x, c.y, c.rot) = (0.0, 0.0, 0.0));
            b.tracks.retain(|t| !t.auto || t.locked);
            b.vias.retain(|v| !v.auto || v.locked);
            p
        };
        same(project) == same(&self.start.project)
    }

    /// Whether a board is worth proposing instead of the best so far.
    fn note(&mut self, state: &State) {
        let known = self.best.as_ref().unwrap_or(&self.start);
        let same = (state.waiting, state.unrouted) == (known.waiting, known.unrouted);
        // Among boards that are equally complete, less copper decides, if a new arrangement was wanted.
        if state.beats(known) || same && self.options.place == Place::All && state.cost < 0.999 * known.cost {
            self.best = Some(state.clone());
        }
    }

    fn complete(state: &State) -> bool {
        state.waiting == 0 && state.unrouted == 0
    }

    /// What to do when the work that was going on is done.
    fn go_on(&mut self, phase: Phase) -> Result<Phase, String> {
        match phase {
            Phase::Placing(work) => {
                let Some(arrangement) = work.end() else { return Ok(self.next_arrangement()) };
                let project = self.with_places(&self.start.project, &arrangement.project);
                self.route_first(project)
            }
            Phase::Routing(work) => {
                let Some(state) = work.end().and_then(|r| self.judged(r)) else {
                    return Ok(if self.now.is_some() { Phase::Next } else { self.next_arrangement() });
                };
                self.note(&state);
                let better = self.now.as_ref().is_none_or(|n| state.beats(n));
                if better {
                    self.now = Some(state.clone());
                    self.look_at(state.project.clone());
                }
                if Self::complete(&state) {
                    return Ok(Phase::Done);
                }
                if better && state.unrouted > 0 {
                    // The second time it begins with everything else in place, which is often enough.
                    return Ok(Phase::Routing(self.router.route(&state.project, self.options.effort)?));
                }
                self.plan();
                Ok(Phase::Next)
            }
            Phase::Next => self.attempt(),
            Phase::Shifting(work, text) => {
                let now = self.now.as_ref().expect("there is a board to change");
                let Some(shifted) = work.end().map(|a| self.with_places(&now.project, &a.project)).filter(|p| self.near_home(p) && *p != now.project) else { return Ok(Phase::Next) };
                self.glance(shifted, text)
            }
            Phase::Trying(work, _) => {
                let Some(state) = work.end().and_then(|r| self.judged(r)) else { return Ok(Phase::Next) };
                if self.now.as_ref().is_some_and(|n| state.beats(n)) {
                    self.note(&state);
                    if Self::complete(&state) {
                        return Ok(Phase::Done);
                    }
                    self.look_at(state.project.clone());
                    self.now = Some(state);
                    self.plan();
                }
                Ok(Phase::Next)
            }
            Phase::Done => Ok(Phase::Done),
        }
    }

    /// Think of moves that could make room for what is open.
    fn plan(&mut self) {
        self.queue.clear();
        self.second.clear();
        if let Some(now) = &self.now {
            self.allowed = about_places(&now.project, &self.netlist);
            self.queue = moves::plan(&now.project, &now.open, &self.movable, self.options.within).into();
        }
    }

    fn limit(&self) -> usize {
        (ATTEMPTS * self.options.effort).ceil() as usize
    }

    /// Route a board on which something was moved, without spending much on it.
    fn glance(&mut self, project: Project, text: String) -> Result<Phase, String> {
        let work = self.router.route(&project, self.options.effort * GLANCE)?;
        self.second.push_back((project, text.clone()));
        Ok(Phase::Trying(work, text))
    }

    fn attempt(&mut self) -> Result<Phase, String> {
        if self.tried >= self.limit() || self.now.is_none() {
            return Ok(self.next_arrangement());
        }
        let Some(attempt) = self.queue.pop_front() else {
            let Some((project, text)) = self.second.pop_front() else { return Ok(self.next_arrangement()) };
            (self.tried, self.attempts) = (self.tried + 1, self.attempts + 1);
            return Ok(Phase::Trying(self.router.route(&project, self.options.effort)?, text));
        };
        let now = self.now.as_ref().expect("just seen");
        match &attempt.kind {
            Kind::Move { reference, by, turn } => {
                let mut project = now.project.clone();
                let c = component_mut(&mut project, reference);
                (c.x, c.y) = (round(c.x + by[0]), round(c.y + by[1]));
                c.rot = round((c.rot + turn).rem_euclid(360.0));
                // Where the component may not stand, nobody has to route.
                if !self.near_home(&project) || !about_places(&project, &self.netlist).is_subset(&self.allowed) {
                    return Ok(Phase::Next);
                }
                (self.tried, self.attempts) = (self.tried + 1, self.attempts + 1);
                self.glance(project, attempt.text)
            }
            Kind::Shift(request) => {
                let request = PlaceRequest { seed: request.seed.wrapping_add(self.options.seed), effort: request.effort * self.options.effort, ..request.clone() };
                (self.tried, self.attempts) = (self.tried + 1, self.attempts + 1);
                // A placer that has nothing to move here says so; that is no reason to stop.
                Ok(self.placer.place(&bare(&now.project), &request).map_or(Phase::Next, |work| Phase::Shifting(work, attempt.text)))
            }
        }
    }

    /// This arrangement leads no further.
    fn next_arrangement(&mut self) -> Phase {
        self.arrangement += 1;
        let all = if self.placing.len() < 2 { 1 } else { ((ARRANGEMENTS as f64 * self.options.effort) as usize).clamp(1, 20) };
        if self.arrangement >= all {
            return Phase::Done;
        }
        self.arrange().unwrap_or(Phase::Done)
    }

    /// `project` with the components of `places` where they are there.
    fn with_places(&self, project: &Project, places: &Project) -> Project {
        let at: BTreeMap<&str, &BoardComponent> = board(places).components.iter().map(|c| (c.reference.as_str(), c)).collect();
        let mut out = project.clone();
        for c in &mut out.board.as_mut().expect("has one").components {
            if let (true, Some(new)) = (self.movable.contains(&c.reference), at.get(c.reference.as_str())) {
                (c.x, c.y, c.rot) = (new.x, new.y, new.rot);
            }
        }
        out
    }

    /// Whether no component is further from its place than allowed.
    fn near_home(&self, project: &Project) -> bool {
        let near = |c: &BoardComponent| self.homes.get(&c.reference).is_none_or(|h| (c.x - h[0]).hypot(c.y - h[1]) <= self.options.within + 1e-6);
        board(project).components.iter().all(near)
    }

    fn outcome(&self) -> Outcome {
        let state = self.best.as_ref().unwrap_or(&self.start);
        // Where nothing was gained, the reasons are those the router found for the board as it was.
        let open = match (&self.best, &self.now) {
            (None, Some(now)) if self.placing.is_empty() => &now.open,
            _ => &state.open,
        };
        let open = if open.len() == state.unrouted { open.clone() } else { unexplained(&state.project, &self.netlist) };
        let unplaced = waiting(&state.project).into_iter().filter(|r| self.placing.contains(r)).collect();
        let report = Report { open, unplaced, arrangements: self.arrangements, attempts: self.attempts, ..Default::default() };
        changes::outcome(&self.given, &state.project, &self.netlist, report, &self.placing, self.options.within)
    }

    fn progress(&mut self, inner: f64) -> f64 {
        // Every further arrangement takes half of what is left.
        let all = self.placing.len() >= 2;
        let (from, span) = if all { (1.0 - 0.5f64.powi(self.arrangement as i32), 0.5f64.powi(self.arrangement as i32 + 1)) } else { (0.0, 1.0) };
        let within = match &self.phase {
            Phase::Placing(_) => 0.25 * inner,
            Phase::Routing(_) if self.now.is_none() => 0.25 + 0.35 * inner,
            Phase::Routing(_) => 0.6 + 0.05 * inner,
            _ => 0.65 + 0.35 * self.tried as f64 / self.limit() as f64,
        };
        self.shown = self.shown.max((from + span * within).min(0.999));
        self.shown
    }

    fn message(&self, inner: String) -> String {
        let open = self.now.as_ref().map_or(0, |n| n.unrouted);
        let left = format!("{open} still open");
        let what = match &self.phase {
            Phase::Shifting(_, text) | Phase::Trying(_, text) => format!("{left}: {text}"),
            Phase::Routing(_) if self.now.is_some() => format!("{left}: looking again"),
            Phase::Next => format!("{left}: looking what could move"),
            Phase::Placing(_) if inner.is_empty() => "Placing".into(),
            Phase::Routing(_) if inner.is_empty() => "Routing".into(),
            _ => inner,
        };
        if self.arrangement > 0 { format!("Arrangement {}. {what}", self.arrangement + 1) } else { what }
    }

    /// `{components: [[ref, x, y, rot]], lines: [[layer, width, x1, y1, x2, y2]], vias: [[x, y, diameter]]}`:
    /// what is not where it was, and new tracks. What is only being tried is not shown.
    fn preview(&mut self, inner: Option<Value>) -> Option<Value> {
        let fresh = std::mem::take(&mut self.fresh);
        let live = inner.filter(|_| matches!(self.phase, Phase::Placing(_)) || matches!(self.phase, Phase::Routing(_)) && self.now.is_none());
        if live.is_none() && !fresh {
            return None;
        }
        let (old, new) = (board(&self.given), board(&self.picture));
        let mut components: Vec<Value> = old.components.iter().zip(&new.components).filter(|(a, b)| a != b).map(|(_, c)| json!([c.reference, c.x, c.y, c.rot])).collect();
        let mut lines: Vec<Value> = new.tracks.iter().filter(|t| !old.tracks.iter().any(|o| o.id == t.id && o.pts == t.pts)).flat_map(|t| t.pts.windows(2).map(|s| json!([t.layer, t.width, s[0][0], s[0][1], s[1][0], s[1][1]]))).collect();
        let mut vias: Vec<Value> = new.vias.iter().filter(|v| !old.vias.iter().any(|o| o.id == v.id && [o.x, o.y] == [v.x, v.y])).map(|v| json!([v.x, v.y, v.diameter])).collect();
        if let Some(mut live) = live {
            let mut more = |key: &str| live[key].as_array_mut().map(std::mem::take).unwrap_or_default();
            if matches!(self.phase, Phase::Placing(_)) {
                components = more("components");
            }
            lines.extend(more("lines"));
            vias.extend(more("vias"));
        }
        Some(json!({ "components": components, "lines": lines, "vias": vias }))
    }
}

impl<P: Places, R: Routes> Job for CoOptimiser<P, R> {
    fn step(&mut self, budget: &Budget) -> Progress {
        loop {
            let inner = match &mut self.phase {
                Phase::Placing(work) | Phase::Shifting(work, _) => work.step(budget),
                Phase::Routing(work) | Phase::Trying(work, _) => work.step(budget),
                Phase::Next | Phase::Done => Progress { done: true, ..Default::default() },
            };
            if inner.done {
                let phase = std::mem::replace(&mut self.phase, Phase::Done);
                // Whatever goes wrong now, what was found so far stands.
                self.phase = self.go_on(phase).unwrap_or(Phase::Done);
            }
            if matches!(self.phase, Phase::Done) {
                let result = serde_json::to_value(self.outcome()).unwrap_or(Value::Null);
                return Progress { done: true, progress: 1.0, message: "Placed and routed".into(), preview: None, result: Some(result) };
            }
            if budget.spent() {
                let (progress, inner) = if inner.done { (0.0, Progress::default()) } else { (inner.progress, inner) };
                return Progress { done: false, progress: self.progress(progress), message: self.message(inner.message), preview: self.preview(inner.preview), result: None };
            }
        }
    }

    fn cancel(&mut self, keep: bool) -> Option<Value> {
        if !keep {
            return None;
        }
        match std::mem::replace(&mut self.phase, Phase::Done) {
            Phase::Placing(work) => {
                if let Some(arrangement) = work.end() {
                    let project = self.with_places(&self.start.project, &arrangement.project);
                    let routing = Routing { open: unexplained(&project, &self.netlist), project };
                    self.judged(routing).inspect(|s| self.note(s));
                }
            }
            Phase::Routing(work) | Phase::Trying(work, _) => {
                let routing = work.end().unwrap_or_else(|| Routing { project: self.picture.clone(), open: unexplained(&self.picture, &self.netlist) });
                self.judged(routing).inspect(|s| self.note(s));
            }
            _ => {}
        }
        let outcome = self.outcome();
        (!outcome.proposal.changes.is_empty()).then(|| serde_json::to_value(outcome).unwrap_or(Value::Null))
    }
}

// ---------------------------------------------------------------------------------------------
// Boards

fn board(project: &Project) -> &Board {
    project.board.as_ref().expect("checked when the work began")
}

fn component_mut<'a>(project: &'a mut Project, reference: &str) -> &'a mut BoardComponent {
    let all = &mut project.board.as_mut().expect("has one").components;
    all.iter_mut().find(|c| c.reference == reference).expect("a component of this board")
}

fn round(v: f64) -> f64 {
    let r = (v * 1e4).round() / 1e4;
    if r == 0.0 { 0.0 } else { r }
}

fn state(project: Project, report: &DrcReport, open: Vec<Open>) -> State {
    let b = board(&project);
    let length: f64 = b.tracks.iter().flat_map(|t| t.pts.windows(2)).map(|s| (s[0][0] - s[1][0]).hypot(s[0][1] - s[1][1])).sum();
    let cost = length + 4.0 * b.vias.len() as f64;
    State { waiting: waiting(&project).len(), unrouted: report.ratsnest.unrouted, cost, open, project }
}

/// The board without what the router may lay anew.
fn bare(project: &Project) -> Project {
    let mut p = project.clone();
    if let Some(b) = &mut p.board {
        b.tracks.retain(|t| !t.auto || t.locked);
        b.vias.retain(|v| !v.auto || v.locked);
    }
    p
}

/// Errors, without open connections.
fn faults(report: &DrcReport) -> BTreeSet<Fault> {
    report.issues.iter().filter(|i| i.severity == Severity::Error && i.code != "unrouted").map(|i| (i.code.clone(), i.items.clone())).collect()
}

/// Everything the check has to say about the places of the components, warnings too.
fn about_places(project: &Project, netlist: &Netlist) -> BTreeSet<Fault> {
    let others = ["unrouted", "length", "track-dangling", "thermal", "zone-empty"];
    check_with(&bare(project), netlist).issues.iter().filter(|i| !others.contains(&i.code.as_str())).map(|i| (i.code.clone(), i.items.clone())).collect()
}

/// Components that lie beside the board as a whole.
fn waiting(project: &Project) -> Vec<String> {
    let b = board(project);
    let outline = crate::shape::outline(b);
    if outline.len() < 3 {
        return Vec::new();
    }
    let beside = |c: &&BoardComponent| {
        let Some([x1, y1, x2, y2]) = project.footprints.get(&c.footprint).and_then(|fp| component_box(c, fp)) else { return false };
        let points = [[x1, y1], [x2, y1], [x2, y2], [x1, y2], [(x1 + x2) / 2.0, (y1 + y2) / 2.0]];
        !points.iter().any(|p| point_in_polygon(*p, &outline))
    };
    let mut out: Vec<String> = b.components.iter().filter(beside).map(|c| c.reference.clone()).collect();
    out.sort_by(|a, b| natural_cmp(a, b));
    out
}

/// What is open, when nobody has looked for the reasons.
fn unexplained(project: &Project, netlist: &Netlist) -> Vec<Open> {
    let wires = ratsnest(project, netlist).airwires;
    wires
        .into_iter()
        .map(|a| Open { net: a.net, from: a.from, to: a.to, from_item: a.from_item, to_item: a.to_item, from_layer: a.from_layer, to_layer: a.to_layer, why: "Stopped before its turn came.".into(), blockers: Vec::new() })
        .collect()
}
