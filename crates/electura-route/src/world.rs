//! Everything on the board that a track may meet, where it is, and what distance it asks for.
//!
//! What moves is kept as [`Line`]s (track from one joint to the next) and [`Dot`]s (vias, and joints
//! of tracks). Every change is written down, so that a step of the pointer can be taken back at once.

use crate::curve::*;
use crate::figure::*;
use electura_core::shape::Piece;
use std::cell::RefCell;
use std::collections::HashMap;

/// Number of an [`Item`].
pub type Id = usize;

#[derive(Clone, Debug)]
pub struct Net {
    pub name: String,
    pub clearance: f64,
    /// The other net of its pair, and the gap where that is less than the clearance.
    pub partner: Option<(usize, f64)>,
}

/// A track between two joints.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Its middle; an arc is there as the points the design rule check measures to.
    pub pts: Vec<P>,
    pub bows: Vec<Bow>,
    /// The radius that new corners get.
    pub radius: f64,
    /// The dot at each end, which takes the end along when it moves. None: the end stays.
    pub ends: [Option<Id>; 2],
    /// The tracks of the board it is made of, by their place in the list.
    pub sources: Vec<usize>,
    pub auto: bool,
}

impl Line {
    pub fn path(&self) -> Vec<Piece> {
        path_of(&self.pts, &self.bows)
    }

    pub fn length(&self) -> f64 {
        long(&self.pts, &self.bows)
    }

    /// Whether its corners are to be looked after.
    pub fn round(&self) -> bool {
        !self.bows.is_empty() || self.radius > 0.0
    }
}

/// A via, or a joint of tracks when it has no drill.
#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub p: P,
    pub drill: f64,
    /// Lines that end here, with the end.
    pub lines: Vec<(Id, usize)>,
    pub source: Option<usize>,
    pub auto: bool,
    /// Zones of its net it reaches: it has to stay in them.
    pub zones: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Pad(usize, Figure),
    /// A drilled hole and whether copper of its net may touch it.
    Hole(usize, Figure, bool),
    Edge(Figure),
    Cutout(Figure),
    Keepout { number: usize, figure: Figure, tracks: bool, vias: bool },
    Line(Line),
    Dot(Dot),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// 0: no net.
    pub net: usize,
    pub first: usize,
    pub last: usize,
    /// Half the width, or the radius.
    pub half: f64,
    pub what: What,
    /// Stays where it is.
    pub fixed: bool,
    /// Drawn in this session.
    pub new: bool,
}

impl Item {
    pub fn line(&self) -> Option<&Line> {
        match &self.what {
            What::Line(l) => Some(l),
            _ => None,
        }
    }

    pub fn dot(&self) -> Option<&Dot> {
        match &self.what {
            What::Dot(d) => Some(d),
            _ => None,
        }
    }

    fn figures(&self) -> Vec<Figure> {
        match &self.what {
            What::Pad(_, f) | What::Hole(_, f, _) | What::Edge(f) | What::Cutout(f) | What::Keepout { figure: f, .. } => vec![f.clone()],
            What::Line(l) => {
                let mut out = Vec::with_capacity(l.pts.len());
                let mut i = 0;
                let lines = |out: &mut Vec<Figure>, from: usize, to: usize| out.extend(l.pts[from..=to].windows(2).map(|s| Figure::Line(s[0], s[1])));
                for b in &l.bows {
                    lines(&mut out, i, b.at);
                    // An arc in a few parts, not in all its short lines: those would be many to look at,
                    // and to find ways around.
                    let count = (b.arc.angle.abs() / 50.0).ceil().clamp(1.0, b.n as f64) as usize;
                    out.extend((0..count).map(|k| Figure::Bow(l.pts[b.at + b.n * k / count..=b.at + b.n * (k + 1) / count].into())));
                    i = b.at + b.n;
                }
                lines(&mut out, i, l.pts.len() - 1);
                out
            }
            // The copper of a joint is that of its tracks.
            What::Dot(d) if d.drill <= 0.0 => Vec::new(),
            What::Dot(d) => vec![Figure::Line(d.p, d.p)],
        }
    }
}

/// Copper that is to go somewhere: a piece of track, or a via when it has a drill.
#[derive(Clone, Copy, Debug)]
pub struct Probe {
    /// Its net; two for both tracks of a pair at once.
    pub nets: [usize; 2],
    pub half: f64,
    pub drill: f64,
    pub first: usize,
    pub last: usize,
    /// The item it stands for, if it is on the board already.
    pub who: Option<Id>,
}

impl Probe {
    pub fn track(net: usize, half: f64, layer: usize) -> Probe {
        Probe { nets: [net; 2], half, drill: 0.0, first: layer, last: layer, who: None }
    }
}

struct Entry {
    item: Id,
    figure: Figure,
    bounds: [f64; 4],
}

/// Side of a square of the index, where the board is not huge.
const SQUARE: f64 = 1.25;

struct Index {
    entries: Vec<Entry>,
    free: Vec<usize>,
    squares: Vec<Vec<u32>>,
    side: f64,
    origin: P,
    columns: usize,
    rows: usize,
    /// When an entry was last seen, so that a search meets it once.
    seen: RefCell<(u32, Vec<u32>)>,
}

impl Index {
    fn new(area: [f64; 4]) -> Index {
        let (w, h) = ((area[2] - area[0]).max(1.0), (area[3] - area[1]).max(1.0));
        let side = SQUARE.max((w * h / 100_000.0).sqrt());
        let (columns, rows) = ((w / side) as usize + 1, (h / side) as usize + 1);
        Index { entries: Vec::new(), free: Vec::new(), squares: vec![Vec::new(); columns * rows], side, origin: [area[0], area[1]], columns, rows, seen: Default::default() }
    }

    /// The squares that a figure grown by `reach` lies in. For a long line that is not its whole box.
    fn cover(&self, figure: &Figure, reach: f64, mut found: impl FnMut(usize)) {
        let b = figure.bounds(reach);
        if !b.iter().all(|v| v.is_finite()) {
            return;
        }
        let at = |v: f64, axis: usize, n: usize| ((v - self.origin[axis]) / self.side).clamp(0.0, (n - 1) as f64) as usize;
        let (y1, y2) = (at(b[1], 1, self.rows), at(b[3], 1, self.rows));
        for y in y1..=y2 {
            let (mut left, mut right) = (b[0], b[2]);
            if let Figure::Line(p, q) = figure {
                let d = sub(*q, *p);
                if d[1].abs() > self.side && d[0].abs() > self.side && y1 != y2 {
                    // Only the stretch that passes this row; the outer rows hold what is beyond.
                    let low = if y == 0 { f64::NEG_INFINITY } else { self.origin[1] + y as f64 * self.side - reach };
                    let high = if y + 1 == self.rows { f64::INFINITY } else { self.origin[1] + (y + 1) as f64 * self.side + reach };
                    let (t, u) = ((low - p[1]) / d[1], (high - p[1]) / d[1]);
                    let (t, u) = (t.min(u).clamp(0.0, 1.0), t.max(u).clamp(0.0, 1.0));
                    let (s, e) = (p[0] + d[0] * t, p[0] + d[0] * u);
                    (left, right) = (s.min(e) - reach, s.max(e) + reach);
                }
            }
            for x in at(left, 0, self.columns)..=at(right, 0, self.columns) {
                found(y * self.columns + x);
            }
        }
    }

    fn add(&mut self, item: Id, figure: Figure, half: f64) -> usize {
        let n = self.free.pop().unwrap_or(self.entries.len());
        let mut squares = std::mem::take(&mut self.squares);
        self.cover(&figure, half, |q| squares[q].push(n as u32));
        self.squares = squares;
        let entry = Entry { item, bounds: figure.bounds(half), figure };
        if n == self.entries.len() {
            self.entries.push(entry);
            self.seen.borrow_mut().1.push(0);
        } else {
            self.entries[n] = entry;
        }
        n
    }

    fn remove(&mut self, n: usize, half: f64) {
        let mut squares = std::mem::take(&mut self.squares);
        self.cover(&self.entries[n].figure, half, |q| squares[q].retain(|&e| e != n as u32));
        self.squares = squares;
        self.free.push(n);
    }

    fn near(&self, figure: &Figure, reach: f64, mut found: impl FnMut(&Entry)) {
        let area = figure.bounds(reach);
        let mut hits: Vec<u32> = Vec::new();
        {
            let mut seen = self.seen.borrow_mut();
            seen.0 = seen.0.wrapping_add(1);
            let now = seen.0;
            self.cover(figure, reach, |q| {
                for &n in &self.squares[q] {
                    if std::mem::replace(&mut seen.1[n as usize], now) != now && overlap(&self.entries[n as usize].bounds, &area) {
                        hits.push(n);
                    }
                }
            });
        }
        hits.into_iter().for_each(|n| found(&self.entries[n as usize]));
    }
}

/// How something on the board is called, and the key the editor selects it by.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub item: String,
    pub text: String,
}

pub struct World {
    pub nets: Vec<Net>,
    numbers: HashMap<String, usize>,
    items: Vec<Option<Item>>,
    parts: Vec<Vec<usize>>,
    index: Index,
    journal: Vec<(Id, Option<Item>)>,
    /// Reference and number of each pad.
    pub pads: Vec<(String, String)>,
    pub keepouts: Vec<String>,
    pub track_ids: Vec<String>,
    pub via_ids: Vec<String>,
    pub layers: usize,
    pub hole: f64,
    pub edge: f64,
    /// The largest distance anything asks for.
    widest: f64,
    pub outline: Vec<P>,
    pub cutouts: Vec<Vec<P>>,
    pub zones: Vec<(usize, Vec<P>)>,
    /// What was too close already before the session, and how close: `(what moves, what stays)`.
    relaxed: HashMap<(Id, Id), f64>,
}

impl World {
    pub fn new(area: [f64; 4], layers: usize, hole: f64, edge: f64) -> World {
        World {
            nets: vec![Net { name: String::new(), clearance: 0.0, partner: None }],
            numbers: HashMap::from([(String::new(), 0)]),
            items: Vec::new(),
            parts: Vec::new(),
            index: Index::new(area),
            journal: Vec::new(),
            pads: Vec::new(),
            keepouts: Vec::new(),
            track_ids: Vec::new(),
            via_ids: Vec::new(),
            layers,
            hole,
            edge,
            widest: hole.max(edge),
            outline: Vec::new(),
            cutouts: Vec::new(),
            zones: Vec::new(),
            relaxed: HashMap::new(),
        }
    }

    /// The number of a net; `clearance` tells what a new one asks for.
    pub fn net(&mut self, name: &str, clearance: impl FnOnce(&str) -> f64) -> usize {
        if let Some(&n) = self.numbers.get(name) {
            return n;
        }
        let n = self.nets.len();
        let clearance = clearance(name).max(0.0);
        self.widest = self.widest.max(clearance);
        self.nets.push(Net { name: name.into(), clearance, partner: None });
        self.numbers.insert(name.into(), n);
        n
    }

    pub fn number(&self, name: &str) -> Option<usize> {
        self.numbers.get(name).copied()
    }

    // ---- items -----------------------------------------------------------------------------------

    pub fn get(&self, id: Id) -> &Item {
        self.items[id].as_ref().expect("an item that is there")
    }

    pub fn find(&self, id: Id) -> Option<&Item> {
        self.items.get(id)?.as_ref()
    }

    pub fn all(&self) -> impl Iterator<Item = (Id, &Item)> {
        self.items.iter().enumerate().filter_map(|(i, x)| Some((i, x.as_ref()?)))
    }

    pub fn add(&mut self, item: Item) -> Id {
        let id = self.items.len();
        self.items.push(None);
        self.parts.push(Vec::new());
        self.set(id, Some(item));
        id
    }

    /// Put something else in the place of an item, or nothing.
    pub fn set(&mut self, id: Id, item: Option<Item>) {
        let old = self.put(id, item);
        self.journal.push((id, old));
    }

    fn put(&mut self, id: Id, item: Option<Item>) -> Option<Item> {
        if let Some(old) = &self.items[id] {
            for n in std::mem::take(&mut self.parts[id]) {
                self.index.remove(n, old.half);
            }
        }
        if let Some(new) = &item {
            self.parts[id] = new.figures().into_iter().map(|f| self.index.add(id, f, new.half)).collect();
        }
        std::mem::replace(&mut self.items[id], item)
    }

    pub fn reshape(&mut self, id: Id, pts: Vec<P>, bows: Vec<Bow>) {
        let mut item = self.get(id).clone();
        if let What::Line(l) = &mut item.what {
            (l.pts, l.bows) = (pts, bows);
        }
        self.set(id, Some(item));
    }

    pub fn move_dot(&mut self, id: Id, p: P) {
        let mut item = self.get(id).clone();
        if let What::Dot(d) = &mut item.what {
            d.p = p;
        }
        self.set(id, Some(item));
    }

    /// Where the journal is now, for [`World::back_to`].
    pub fn mark(&self) -> usize {
        self.journal.len()
    }

    pub fn back_to(&mut self, mark: usize) {
        while self.journal.len() > mark {
            let Some((id, old)) = self.journal.pop() else { break };
            let gone = old.is_none() && id + 1 == self.items.len();
            self.put(id, old);
            if gone {
                self.items.pop();
                self.parts.pop();
            }
        }
    }

    /// What was changed since a mark, each with what it was then.
    pub fn since(&self, mark: usize) -> Vec<(Id, Option<&Item>)> {
        let mut out: Vec<(Id, Option<&Item>)> = Vec::new();
        for (id, old) in &self.journal[mark..] {
            if !out.iter().any(|o| o.0 == *id) {
                out.push((*id, old.as_ref()));
            }
        }
        out
    }

    // ---- distances -------------------------------------------------------------------------------

    /// What copper of two nets keeps apart. Even without a rule it may not touch.
    fn between(&self, a: usize, b: usize) -> f64 {
        let usual = self.nets[a].clearance.max(self.nets[b].clearance);
        match self.nets[a].partner {
            Some((n, gap)) if n == b => usual.min(gap),
            _ => usual,
        }
        .max(2.0 * TOUCH)
    }

    pub fn clearance(&self, probe: &Probe, net: usize) -> f64 {
        self.between(probe.nets[0], net).max(self.between(probe.nets[1], net))
    }

    /// The distance an item asks for between its outline and that of the probe, if it asks for one.
    pub fn need(&self, probe: &Probe, id: Id) -> Option<f64> {
        if probe.who == Some(id) {
            return None;
        }
        let item = self.get(id);
        if item.first > probe.last || probe.first > item.last {
            return None;
        }
        let own = item.net != 0 && probe.nets.contains(&item.net);
        let via = probe.drill > 0.0;
        // How far the hole of the probe is inside its copper.
        let ring = probe.half - probe.drill / 2.0;
        let need = match &item.what {
            What::Pad(..) | What::Line(_) => {
                if own {
                    return None;
                }
                let gap = self.clearance(probe, item.net);
                if via { gap.max(self.hole - ring) } else { gap }
            }
            What::Dot(d) => {
                let theirs = item.half - d.drill / 2.0;
                let holes = self.hole - ring - theirs;
                match (own, via) {
                    (true, false) => return None,
                    (true, true) => holes,
                    (false, false) => self.clearance(probe, item.net).max(self.hole - theirs),
                    (false, true) => self.clearance(probe, item.net).max(self.hole - theirs).max(self.hole - ring).max(holes),
                }
            }
            What::Hole(_, _, plated) => match (own && *plated, via) {
                (true, false) => return None,
                (true, true) => self.hole - ring,
                (false, _) => self.hole,
            },
            What::Edge(_) | What::Cutout(_) => self.edge,
            What::Keepout { tracks, vias, .. } => {
                if !(if via { *vias } else { *tracks }) {
                    return None;
                }
                // It may touch the area, not reach into it.
                0.0
            }
        };
        match probe.who.and_then(|w| self.relaxed.get(&(w, id))) {
            Some(gap) => Some(need.min(*gap)),
            None => Some(need),
        }
    }

    /// Call `found` with every item near the line `a`-`b` of a probe that asks for more distance than
    /// there is, and the gap there is.
    pub fn clashes(&self, probe: &Probe, a: P, b: P, mut found: impl FnMut(Id, f64)) {
        let line = Figure::Line(a, b);
        self.index.near(&line, probe.half + self.widest, |e| {
            let Some(need) = self.need(probe, e.item) else { return };
            let half = self.get(e.item).half;
            let gap = e.figure.distance(a, b) - half - probe.half;
            if gap < need - 0.9 * TOUCH {
                found(e.item, gap);
            }
        });
    }

    /// Whether none of the items that `solid` picks is in the way.
    pub fn free(&self, probe: &Probe, a: P, b: P, solid: &dyn Fn(Id) -> bool) -> bool {
        let mut free = true;
        self.clashes(probe, a, b, |id, _| free &= !solid(id));
        free
    }

    /// The figures near an area, with the item each belongs to.
    pub fn figures(&self, area: [f64; 4], mut found: impl FnMut(Id, &Figure)) {
        let middle = Figure::new(&[[area[0], area[1]], [area[2], area[1]], [area[2], area[3]], [area[0], area[3]]]);
        self.index.near(&middle, self.widest, |e| found(e.item, &e.figure));
    }

    /// Whether a point is on the board: inside the outline, if there is one, and in no cut-out.
    pub fn on_board(&self, p: P) -> bool {
        let inside = electura_core::geom::point_in_polygon;
        (self.outline.len() < 3 || inside(p, &self.outline)) && !self.cutouts.iter().any(|c| inside(p, c))
    }

    /// What an item that is about to move is too close to already may stay as close.
    pub fn relax(&mut self, id: Id) {
        let mut close: Vec<(Id, f64)> = Vec::new();
        for (probe, a, b) in self.probes(id) {
            self.clashes(&probe, a, b, |other, gap| {
                if self.get(other).fixed && !self.get(other).new {
                    close.push((other, gap));
                }
            });
        }
        for (other, gap) in close {
            let e = self.relaxed.entry((id, other)).or_insert(gap);
            *e = e.min(gap);
        }
    }

    /// The pieces of an item as probes with their middle lines.
    pub fn probes(&self, id: Id) -> Vec<(Probe, P, P)> {
        let item = self.get(id);
        let probe = Probe { nets: [item.net; 2], half: item.half, drill: item.dot().map_or(0.0, |d| d.drill), first: item.first, last: item.last, who: Some(id) };
        match &item.what {
            What::Line(l) => l.pts.windows(2).map(|s| (probe, s[0], s[1])).collect(),
            What::Dot(d) => vec![(probe, d.p, d.p)],
            _ => Vec::new(),
        }
    }

    /// Items of the same net that touch this one.
    pub fn touching(&self, id: Id) -> Vec<Id> {
        let item = self.get(id);
        let mut out = Vec::new();
        for f in item.figures() {
            self.index.near(&f, item.half + 2.0 * TOUCH, |e| {
                let other = self.get(e.item);
                let copper = matches!(other.what, What::Pad(..) | What::Line(_) | What::Dot(_));
                if e.item == id || !copper || other.net != item.net || other.first > item.last || item.first > other.last || out.contains(&e.item) {
                    return;
                }
                let d = match &f {
                    Figure::Line(a, b) => e.figure.distance(*a, *b),
                    Figure::Bow(pts) => pts.windows(2).map(|s| e.figure.distance(s[0], s[1])).fold(f64::INFINITY, f64::min),
                    Figure::Area(_) => return,
                };
                if d <= item.half + other.half + TOUCH {
                    out.push(e.item);
                }
            });
        }
        out
    }

    /// Whether a stretch as wide as a line would touch other copper of its net.
    pub fn joins(&self, line: Id, a: P, b: P) -> bool {
        let item = self.get(line);
        let mut joins = false;
        self.index.near(&Figure::Line(a, b), item.half + 2.0 * TOUCH, |e| {
            let other = self.get(e.item);
            let copper = matches!(other.what, What::Pad(..) | What::Line(_) | What::Dot(_));
            if e.item != line && copper && other.net == item.net && other.first <= item.last && item.first <= other.last {
                joins |= e.figure.distance(a, b) <= item.half + other.half + TOUCH;
            }
        });
        joins
    }

    pub fn named(&self, id: Id) -> Named {
        let item = self.get(id);
        let net = &self.nets[item.net].name;
        let on = |what: &str| if net.is_empty() { format!("{what} without a net") } else { format!("{what} on {net}") };
        let locked = if item.fixed && !item.new { "locked " } else { "" };
        let named = |item: String, text: String| Named { item, text };
        match &item.what {
            What::Pad(n, _) => named(format!("c:{}", self.pads[*n].0), format!("{} pad {}", self.pads[*n].0, self.pads[*n].1)),
            What::Hole(n, ..) => named(format!("c:{}", self.pads[*n].0), format!("the hole of {}", self.pads[*n].0)),
            What::Edge(_) => named("outline".into(), "the board edge".into()),
            What::Cutout(_) => named(String::new(), "a cut-out".into()),
            What::Keepout { number, .. } => named(format!("k:{}", self.keepouts[*number]), "an area that is kept free".into()),
            What::Line(l) => named(l.sources.first().map_or(String::new(), |s| format!("t:{}", self.track_ids[*s])), on(&format!("a {locked}track"))),
            What::Dot(d) => named(d.source.map_or(String::new(), |s| format!("v:{}", self.via_ids[s])), on(&format!("a {locked}via"))),
        }
    }
}
