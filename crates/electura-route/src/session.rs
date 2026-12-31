//! One track or pair being drawn, one thing being dragged: what the pointer does, step by step.
//!
//! Every step starts from the board as it was after the last click, so what was pushed aside comes
//! back when the pointer does. What a step shows keeps every rule; where that cannot be, it shows
//! nothing new and says what is in the way.

use crate::build::{patch, world, Patch};
use crate::drag::Grip;
use crate::figure::*;
use crate::pair::Twin;
use crate::path::Way;
use crate::push::{Push, Stuck};
use crate::tune::Meander;
use crate::world::*;
use electura_core::board::{bottom_layer, placed_pads, rules_for};
use electura_core::lengths;
use electura_core::netlist::Netlist;
use electura_core::Project;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::BTreeSet;

/// What to do about things that are in the way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Push aside what is not locked, go around the rest.
    #[default]
    Push,
    /// Go around everything.
    Around,
    /// Look at nothing. The design rule check tells what is wrong afterwards.
    Free,
}

/// How the next step is to be made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct How {
    pub mode: Mode,
    pub posture: Posture,
    /// The end is a place that was meant exactly: a pad, a via, a track of the net.
    pub exact: bool,
    /// End in a via.
    pub via: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocked {
    pub why: String,
    pub at: P,
    pub items: Vec<Named>,
}

/// What a step gives.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// What is different from the board as it was at the start, what is being drawn included.
    pub patch: Patch,
    /// Where the track ends now: at the pointer, or as near as it may.
    pub end: P,
    /// Why it does not go there. The patch is then that of the last step that did.
    pub blocked: Option<Blocked>,
    /// The whole length of each net that is being drawn, in millimetres.
    pub lengths: Vec<f64>,
}

/// Looks at the board a single step may take. The slowest steps on the speed board of ARCHITECTURE
/// §10 stay below 16 ms with it.
pub(crate) const WORK: usize = 9_000;

/// A point the drawing has come to.
#[derive(Clone, Debug)]
pub(crate) struct Stand {
    pub mark: usize,
    /// One end, or two for a pair.
    pub at: Vec<P>,
    pub layer: usize,
    /// What a pair has on this layer so far.
    pub pair: Option<Twin>,
}

#[derive(Clone, Debug)]
pub(crate) enum Task {
    Track,
    /// Both tracks of a differential pair, this far apart.
    Pair { gap: f64 },
    /// About to take hold of something that is on the board already.
    Grab,
    Drag(Grip),
    /// Making a track longer.
    Tune(Meander),
}

/// What was laid for a step, before anything makes room for it.
pub(crate) struct Laid {
    pub heads: Vec<Id>,
    /// A via or joint that is to go somewhere else, with its tracks.
    pub moved: Option<(Id, P)>,
    pub stand: Stand,
}

pub struct Session {
    pub(crate) w: World,
    pub(crate) task: Task,
    pub(crate) nets: Vec<usize>,
    pub(crate) half: f64,
    pub(crate) via: (f64, f64),
    pub(crate) stands: Vec<Stand>,
    /// Where the last step that went well leads to.
    pub(crate) next: Option<Stand>,
    last: Step,
    /// What the things that are dragged touched at the start.
    pub(crate) kept: Vec<(Id, Vec<Id>)>,
    /// Length of the nets on the board before anything was drawn, and the depth of each layer.
    base: Vec<f64>,
    depths: Vec<f64>,
}

/// What to begin with.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Begin {
    pub at: P,
    pub layer: usize,
    pub net: String,
    /// Not given: what the rules say for the net.
    pub width: Option<f64>,
}

impl Session {
    /// Begin a track at a point on copper of its net.
    pub fn track(project: &Project, netlist: &Netlist, begin: &Begin) -> Result<Session, String> {
        let board = project.board.as_ref().ok_or("the project has no board")?;
        if begin.layer > bottom_layer(board) {
            return Err(format!("the board has no copper layer {}", begin.layer + 1));
        }
        let width = begin.width.unwrap_or_else(|| rules_for(&board.rules, &begin.net).track_width);
        if !(width > 0.0 && width < 100.0) {
            return Err("the width of the track has to be more than 0".into());
        }
        let at = tidy(begin.at);
        Session::start(project, netlist, Task::Track, std::slice::from_ref(&begin.net), width / 2.0, vec![at], begin.layer)
    }

    pub(crate) fn start(project: &Project, netlist: &Netlist, task: Task, names: &[String], half: f64, at: Vec<P>, layer: usize) -> Result<Session, String> {
        let board = project.board.as_ref().ok_or("the project has no board")?;
        if at.iter().flatten().any(|v| !v.is_finite()) {
            return Err("the start is not a place on the board".into());
        }
        // Tracks that something new begins on stay where they are.
        let pins: Vec<(P, usize)> = if matches!(task, Task::Grab) { Vec::new() } else { at.iter().map(|&p| (p, layer)).collect() };
        let mut w = world(project, netlist, &pins)?;
        let nets: Vec<usize> = names.iter().map(|n| w.net(n, |n| rules_for(&board.rules, n).clearance)).collect();
        let pads = placed_pads(project, netlist);
        let base = names.iter().map(|n| lengths::of_net(board, &pads, n)).collect();
        let depths = (0..w.layers).map(|l| lengths::depth(&board.stackup, 0, l)).collect();
        let mark = w.mark();
        let stand = Stand { mark, at, layer, pair: None };
        Ok(Session { w, task, nets, half, via: (board.rules.via_diameter / 2.0, board.rules.via_drill), stands: vec![stand], next: None, last: Step::default(), kept: Vec::new(), base, depths })
    }

    pub(crate) fn here(&self) -> &Stand {
        self.stands.last().expect("there is always a start")
    }

    /// Where the drawing stands: its ends and the layer.
    pub fn position(&self) -> (&[P], usize) {
        (&self.here().at, self.here().layer)
    }

    pub fn placed(&self) -> usize {
        self.stands.len() - 1
    }

    /// Another width from here on.
    pub fn set_width(&mut self, width: f64) {
        if width > 0.0 && width < 100.0 {
            self.half = width / 2.0;
        }
    }

    /// Show what it would be like to go on to `to`.
    pub fn step(&mut self, to: P, how: &How) -> Step {
        self.next = None;
        if matches!(self.task, Task::Drag(_) | Task::Tune(_)) {
            // What is dragged or made longer always begins from what it was.
            self.stands.truncate(1);
        }
        let mark = self.here().mark;
        self.w.back_to(mark);
        let to = tidy(to);
        if !to.iter().all(|v| v.is_finite() && v.abs() < 1e5) {
            return self.refuse(Stuck::default(), to);
        }
        let made = match &self.task {
            Task::Track | Task::Grab => self.go(to, how),
            &Task::Pair { gap } => self.go_pair(to, how, gap),
            Task::Drag(grip) => self.go_drag(to, how, grip.clone()),
            Task::Tune(meander) => self.go_tune(to, meander.clone()),
        };
        match made {
            Ok(next) => {
                let step = Step { patch: patch(&self.w, self.stands[0].mark), end: middle(&next.at), blocked: None, lengths: self.lengths() };
                self.next = Some(next);
                self.last = step.clone();
                step
            }
            Err(stuck) => self.refuse(stuck, to),
        }
    }

    fn refuse(&mut self, stuck: Stuck, to: P) -> Step {
        let blocked = self.explain(&stuck, to);
        self.w.back_to(self.here().mark);
        if self.last.lengths.is_empty() {
            self.last = Step { end: middle(&self.here().at), lengths: self.lengths(), ..Default::default() };
        }
        Step { blocked: Some(blocked), ..self.last.clone() }
    }

    fn explain(&self, stuck: &Stuck, at: P) -> Blocked {
        let mut items: Vec<Named> = Vec::new();
        for id in stuck.by.iter().chain(&stuck.root).copied().filter(|&i| self.w.find(i).is_some_and(|x| !x.new)) {
            let named = self.w.named(id);
            if !items.contains(&named) {
                items.push(named);
            }
        }
        items.truncate(3);
        let why = match &items[..] {
            [] => "There is no room for it here.".into(),
            [a, ..] => format!("{} is in the way.", capital(&a.text)),
        };
        Blocked { why, at, items }
    }

    /// Keep what the last step showed. False when it was blocked.
    pub fn place(&mut self) -> bool {
        let Some(mut next) = self.next.take() else { return false };
        next.mark = self.w.mark();
        self.stands.push(next);
        true
    }

    /// Take back what was placed last. False when nothing is.
    pub fn back(&mut self) -> bool {
        self.next = None;
        let mark = self.here().mark;
        self.w.back_to(mark);
        if self.stands.len() < 2 {
            return false;
        }
        self.stands.pop();
        let mark = self.here().mark;
        self.w.back_to(mark);
        self.last = Step { patch: patch(&self.w, self.stands[0].mark), end: middle(&self.here().at), blocked: None, lengths: self.lengths() };
        true
    }

    /// Everything that was placed, as a change to the board.
    pub fn finish(&mut self) -> Patch {
        self.next = None;
        let mark = self.here().mark;
        self.w.back_to(mark);
        patch(&self.w, self.stands[0].mark)
    }

    pub(crate) fn net_length(&self) -> f64 {
        self.base.first().copied().unwrap_or(0.0)
    }

    fn lengths(&self) -> Vec<f64> {
        let mut out = self.base.clone();
        for (id, before) in self.w.since(self.stands[0].mark) {
            let Some(item) = self.w.find(id) else { continue };
            let Some(n) = self.nets.iter().position(|n| *n == item.net) else { continue };
            match &item.what {
                What::Line(l) => out[n] += length(&l.pts) - before.and_then(|b| b.line()).map_or(0.0, |l| length(&l.pts)),
                What::Dot(d) if item.new && d.drill > 0.0 => {
                    // A new via joins the layer it was drawn on and the one the track goes on on.
                    let layers = d.lines.iter().map(|l| l.1);
                    if let (Some(a), Some(b)) = (layers.clone().min(), layers.max()) {
                        out[n] += self.depths[b] - self.depths[a];
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The layer a track goes on on after a via: the other side, or the next one inside.
    pub fn next_layer(&self, layer: usize) -> usize {
        let bottom = self.w.layers - 1;
        if layer == 0 {
            bottom
        } else if layer == bottom {
            0
        } else {
            layer + 1
        }
    }

    pub(crate) fn head(&mut self, net: usize, layer: usize, pts: Vec<P>) -> Id {
        let line = Line { pts, ends: [None; 2], sources: Vec::new(), auto: false };
        self.w.add(Item { net, first: layer, last: layer, half: self.half, what: What::Line(line), fixed: true, new: true })
    }

    /// A via of the net being drawn. It keeps the layers it joins in the place of its lines.
    pub(crate) fn new_via(&mut self, net: usize, p: P, layers: [usize; 2]) -> Id {
        let dot = Dot { p, drill: self.via.1, lines: layers.iter().map(|&l| (0, l)).collect(), source: None, auto: false, zones: Vec::new() };
        self.w.add(Item { net, first: 0, last: self.w.layers - 1, half: self.via.0, what: What::Dot(dot), fixed: true, new: true })
    }

    /// Things of the nets being drawn that lie at a point stay there: something ends on them.
    pub(crate) fn pinned(&self, at: &[P], layer: usize) -> BTreeSet<Id> {
        let mut out = BTreeSet::new();
        for (id, item) in self.w.all().filter(|(_, i)| !i.fixed && self.nets.contains(&i.net) && i.net != 0) {
            let held = |p: P| match &item.what {
                What::Line(l) => item.first == layer && nearest(&l.pts, p).2 <= item.half + self.half,
                What::Dot(d) => item.first <= layer && layer <= item.last && dist(d.p, p) <= item.half + self.half,
                _ => false,
            };
            if at.iter().any(|&p| held(p)) {
                out.insert(id);
            }
        }
        out
    }

    pub(crate) fn via_probe(&self, nets: [usize; 2]) -> Probe {
        Probe { nets, half: self.via.0, drill: self.via.1, first: 0, last: self.w.layers - 1, who: None }
    }

    /// One track from where the drawing stands to `to`.
    fn go(&mut self, to: P, how: &How) -> Result<Stand, Stuck> {
        let (net, layer, from) = (self.nets[0], self.here().layer, self.here().at[0]);
        let mark = self.here().mark;
        let work = Cell::new(WORK);
        let pinned = self.pinned(&[from, to], layer);
        let after = if how.via { self.next_layer(layer) } else { layer };
        self.negotiate(how.mode, &pinned, &work, &mut |s: &mut Session, solid: Solid, work: &Cell<usize>| {
            let probe = Probe::track(net, s.half, layer);
            let (end, pts) = {
                let way = Way { w: &s.w, probe, solid, work };
                let end = if how.mode == Mode::Free {
                    to
                } else if how.via {
                    let place = Way { w: &s.w, probe: s.via_probe([net; 2]), solid, work };
                    place.place(to, 6.0).ok_or_else(|| Stuck { root: None, by: place.blockers(to, to) })?
                } else if how.exact {
                    to
                } else {
                    way.place(to, 6.0).ok_or_else(|| Stuck { root: None, by: way.blockers(to, to) })?
                };
                (end, lead(&way, from, end, how.posture).map_err(|by| Stuck { root: None, by })?)
            };
            let mut heads = Vec::new();
            if pts.len() >= 2 {
                heads.push(s.head(net, layer, pts));
            }
            if how.via {
                heads.push(s.new_via(net, end, [layer, after]));
            }
            Ok(Laid { heads, moved: None, stand: Stand { mark, at: vec![end], layer: after, pair: None } })
        })
    }

    /// Lay something with `draw` and push aside what is in its way. What cannot be pushed is gone
    /// around instead, as long as `draw` finds a way.
    pub(crate) fn negotiate(&mut self, mode: Mode, pinned: &BTreeSet<Id>, work: &Cell<usize>, draw: Draw) -> Result<Stand, Stuck> {
        let mark = self.w.mark();
        if mode == Mode::Free {
            return draw(self, &|_| false, work).and_then(|laid| {
                if let Some((dot, p)) = laid.moved {
                    Push::new(&mut self.w, pinned, work).move_dot(dot, p)?;
                }
                Ok(laid.stand)
            });
        }
        let mut hard = pinned.clone();
        let mut last = Stuck::default();
        if mode == Mode::Push {
            for _ in 0..6 {
                self.w.back_to(mark);
                let fixed: BTreeSet<Id> = hard.clone();
                let world_fixed: Vec<bool> = self.fixed_flags();
                let solid = |id: Id| fixed.contains(&id) || world_fixed.get(id).copied().unwrap_or(true);
                let laid = match draw(self, &solid, work) {
                    Ok(laid) => laid,
                    Err(s) => {
                        last = s;
                        break;
                    }
                };
                match self.make_room(&laid, &hard, work) {
                    Ok(()) => return Ok(laid.stand),
                    Err(s) => {
                        let again = s.root.is_some_and(|r| hard.insert(r));
                        last = s;
                        if !again || work.get() == 0 {
                            break;
                        }
                    }
                }
            }
        }
        // Around everything.
        self.w.back_to(mark);
        let spare = Cell::new(WORK / 3);
        let laid = match draw(self, &|_| true, &spare) {
            Ok(laid) => laid,
            Err(s) => return Err(if last.by.is_empty() { s } else { last }),
        };
        // All but the tracks that are held by what is dragged.
        let held: Vec<Id> = laid.moved.iter().flat_map(|m| self.w.get(m.0).dot().into_iter().flat_map(|d| d.lines.iter().map(|l| l.0))).collect();
        let hard: BTreeSet<Id> = self.w.all().filter(|(id, i)| !i.fixed && !held.contains(id) && !laid.heads.contains(id)).map(|(id, _)| id).collect();
        self.make_room(&laid, &hard, &spare).map(|()| laid.stand)
    }

    fn make_room(&mut self, laid: &Laid, hard: &BTreeSet<Id>, work: &Cell<usize>) -> Result<(), Stuck> {
        let mut push = Push::new(&mut self.w, hard, work);
        for (id, touching) in &self.kept {
            push.was_touching(*id, touching.clone());
        }
        if let Some((dot, p)) = laid.moved {
            push.move_dot(dot, p)?;
        }
        push.run(&laid.heads)
    }

    fn fixed_flags(&self) -> Vec<bool> {
        let mut out = Vec::new();
        for (id, item) in self.w.all() {
            out.resize(id + 1, true);
            out[id] = item.fixed;
        }
        out
    }
}

pub(crate) type Solid<'a> = &'a dyn Fn(Id) -> bool;
pub(crate) type Draw<'a> = &'a mut dyn FnMut(&mut Session, Solid, &Cell<usize>) -> Result<Laid, Stuck>;

/// From one point to another with one corner, the other way round if only that is free, else around
/// what is in the way.
pub(crate) fn lead(way: &Way, from: P, to: P, posture: Posture) -> Result<Vec<P>, Vec<Id>> {
    if same(from, to) {
        let by = way.blockers(from, from);
        return if by.is_empty() { Ok(vec![from]) } else { Err(by) };
    }
    let (first, second) = (bend(from, to, posture), bend(from, to, posture.other()));
    if way.all_free(&first) {
        return Ok(first);
    }
    if way.all_free(&second) {
        return Ok(second);
    }
    way.around(&first).or_else(|by| way.around(&second).map_err(|_| by))
}

pub(crate) fn middle(at: &[P]) -> P {
    let n = at.len().max(1) as f64;
    [at.iter().map(|p| p[0]).sum::<f64>() / n, at.iter().map(|p| p[1]).sum::<f64>() / n]
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
