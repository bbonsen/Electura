//! What the board gives: nets and pads, the copper that stays, and for every place of the grid
//! which net may pass there.

use crate::space::{tidy, Space, P, TINY};
use electura_core::board::{placed_pads, rules_for, Shape};
use electura_core::geom::{box_gap, clearance, convex_pieces, point_in_polygon, points_box, Grid};
use electura_core::netlist::Netlist;
use electura_core::pour::hole_clearance;
use electura_core::{shape, Board, Id, PadKind, PadShape, Project};
use std::collections::BTreeMap;

/// Nobody may pass, or only one net may: that net's number plus one. 0 is free for all.
pub const CLOSED: u16 = u16::MAX;

pub fn code(net: Option<usize>) -> u16 {
    net.map_or(CLOSED, |n| n as u16 + 1)
}

/// Width and clearance, shared by all nets that have the same ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    /// Half the width of a track.
    pub half: f64,
    pub clearance: f64,
}

pub struct Net {
    pub name: String,
    pub profile: usize,
    /// Clearance as the check asks for it.
    pub clearance: f64,
    pub pads: Vec<usize>,
    /// Copper of the net that stays, as numbers of [`Fixed`].
    pub fixed: Vec<usize>,
}

pub struct Pad {
    pub reference: String,
    pub number: String,
    pub at: P,
    pub shapes: Vec<Shape>,
    pub first: usize,
    pub last: usize,
    pub net: Option<usize>,
    /// Turn of the pad, as the direction of its width; its width and height.
    pub axis: P,
    pub size: P,
    /// Copper of any form, not one convex piece.
    pub free_form: bool,
}

/// What a thing that stays is, to name it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    Pad(usize),
    Track(Id),
    Via(Id),
    Hole(String),
    Edge,
    Cutout,
    Keepout(Id),
}

#[derive(Clone, Copy, Debug)]
pub enum Gap {
    /// Copper: the larger of the two clearances.
    Copper(f64),
    /// The same distance for everybody.
    Set(f64),
}

/// Something tracks and vias keep a distance from, and that stays.
pub struct Fixed {
    pub shape: Shape,
    pub first: usize,
    pub last: usize,
    pub net: Option<usize>,
    pub gap: Gap,
    pub tracks: bool,
    pub vias: bool,
    /// A hole: vias keep the distance between holes from it, whatever their net.
    pub hole: bool,
    pub what: What,
}

/// A piece of poured copper.
pub struct Piece {
    pub net: usize,
    pub layer: usize,
    /// Rings, the outline first. Empty for copper that is not poured because no pad reaches it yet.
    pub rings: Vec<Vec<P>>,
}

pub struct Ground {
    pub space: Space,
    pub nets: Vec<Net>,
    pub pads: Vec<Pad>,
    pub fixed: Vec<Fixed>,
    pub profiles: Vec<Profile>,
    /// Per profile: which net a track may have at a place, and a via at a point.
    pub tracks: Vec<Vec<u16>>,
    pub vias: Vec<Vec<u16>>,
    pub via_radius: f64,
    pub via_drill: f64,
    pub hole_gap: f64,
    pub min_half: f64,
    /// Poured copper: the number of the piece plus one at every place.
    pub poured: Vec<u16>,
    pub pieces: Vec<Piece>,
    area: [f64; 4],
    near: Grid,
    reach: f64,
}

/// At most this many places: more would not fit in a browser.
pub const PLACES: f64 = 7e6;

impl Ground {
    /// `mine` tells of every track and via (`true`) of the board whether it may be replaced.
    pub fn new(project: &Project, netlist: &Netlist, mine: &dyn Fn(&str, bool) -> bool) -> Result<Ground, String> {
        let board = project.board.as_ref().ok_or("The project has no board yet. Update the board from the schematic first.")?;
        let rules = &board.rules;
        let layers = board.stackup.copper.len().max(1);

        // Nets by number: those of the schematic, then what else is on the board.
        let mut names: Vec<String> = netlist.nets.iter().map(|n| n.name.clone()).filter(|n| !n.is_empty()).collect();
        for n in board.tracks.iter().map(|t| &t.net).chain(board.vias.iter().map(|v| &v.net)).chain(board.zones.iter().map(|z| &z.net)) {
            if !n.is_empty() {
                names.push(n.clone());
            }
        }
        names.sort();
        names.dedup();
        if names.len() >= CLOSED as usize - 1 {
            return Err("The board has too many nets to be routed.".into());
        }
        let number: BTreeMap<String, usize> = names.iter().enumerate().map(|(i, n)| (n.clone(), i)).collect();
        let mut profiles: Vec<Profile> = Vec::new();
        let mut nets: Vec<Net> = Vec::new();
        for name in names {
            let r = rules_for(rules, &name);
            let half = r.track_width.max(rules.min_track_width).max(0.01) / 2.0;
            nets.push(Net { name, profile: 0, clearance: r.clearance.max(0.0), pads: Vec::new(), fixed: Vec::new() });
            let p = Profile { half, clearance: r.clearance.max(0.0) };
            let at = profiles.iter().position(|q| *q == p).unwrap_or_else(|| {
                profiles.push(p);
                profiles.len() - 1
            });
            nets.last_mut().expect("just added").profile = at;
        }
        let net_of = |name: &str| number.get(name).copied();

        let mut pads = Vec::new();
        let mut fixed: Vec<Fixed> = Vec::new();
        let base = rules_for(rules, "").clearance.max(0.0);
        let asks = |net: Option<usize>, nets: &[Net]| Gap::Copper(net.map_or(base, |n| nets[n].clearance));
        let hole_gap = hole_clearance(rules);
        let hole = |shape: Shape, first: usize, last: usize, net: Option<usize>, what: What| Fixed { shape, first, last, net, gap: Gap::Set(hole_gap), tracks: true, vias: true, hole: true, what };
        for pad in placed_pads(project, netlist) {
            let net = net_of(&pad.net);
            let plated = pad.kind != PadKind::Npth;
            let what = if plated { What::Pad(pads.len()) } else { What::Hole(pad.reference.clone()) };
            fixed.extend(pad.hole().map(|h| hole(h, 0, layers - 1, net.filter(|_| plated), what.clone())));
            if !plated {
                continue;
            }
            let shapes = pad.outlines();
            for shape in &shapes {
                if let Some(n) = net {
                    nets[n].fixed.push(fixed.len());
                }
                fixed.push(Fixed { shape: shape.clone(), first: pad.first_layer, last: pad.last_layer, net, gap: asks(net, &nets), tracks: true, vias: true, hole: false, what: what.clone() });
            }
            if let Some(n) = net {
                nets[n].pads.push(pads.len());
            }
            let (s, c) = pad.rot.to_radians().sin_cos();
            pads.push(Pad {
                reference: pad.reference.clone(),
                number: pad.number.clone(),
                at: tidy([pad.x, pad.y]),
                shapes,
                first: pad.first_layer,
                last: pad.last_layer,
                net,
                axis: [c, s],
                size: [pad.w, pad.h],
                free_form: pad.shape == PadShape::Polygon,
            });
        }
        for t in board.tracks.iter().filter(|t| t.layer < layers && !mine(&t.id, false)) {
            let net = net_of(&t.net);
            for s in t.points().windows(2) {
                if let Some(n) = net {
                    nets[n].fixed.push(fixed.len());
                }
                fixed.push(Fixed { shape: Shape::capsule(s[0], s[1], t.width / 2.0), first: t.layer, last: t.layer, net, gap: asks(net, &nets), tracks: true, vias: true, hole: false, what: What::Track(t.id.clone()) });
            }
        }
        for v in board.vias.iter().filter(|v| !mine(&v.id, true)) {
            let net = net_of(&v.net);
            let (first, last) = (v.from.min(v.to), v.from.max(v.to));
            if let Some(n) = net {
                nets[n].fixed.push(fixed.len());
            }
            fixed.push(Fixed { shape: Shape::circle(v.x, v.y, v.diameter / 2.0), first, last, net, gap: asks(net, &nets), tracks: true, vias: true, hole: false, what: What::Via(v.id.clone()) });
            if v.drill > 0.0 {
                fixed.push(hole(Shape::circle(v.x, v.y, v.drill / 2.0), first, last, net, What::Via(v.id.clone())));
            }
        }
        let edge = rules.edge_clearance.max(TINY);
        let ring = |ring: &[P], what: What, fixed: &mut Vec<Fixed>| {
            for i in 0..ring.len() {
                let shape = Shape::capsule(ring[i], ring[(i + 1) % ring.len()], 0.0);
                fixed.push(Fixed { shape, first: 0, last: layers - 1, net: None, gap: Gap::Set(edge), tracks: true, vias: true, hole: false, what: what.clone() });
            }
        };
        if board.outline.len() >= 3 {
            ring(&shape::outline(board), What::Edge, &mut fixed);
        }
        shape::cutouts(board).iter().filter(|c| c.len() >= 3).for_each(|c| ring(c, What::Cutout, &mut fixed));
        for k in board.keepouts.iter().filter(|k| k.outline.len() >= 3 && (k.tracks || k.vias)) {
            for pts in convex_pieces(&k.outline) {
                let on: Vec<usize> = if k.layers.is_empty() { (0..layers).collect() } else { k.layers.iter().copied().filter(|&l| l < layers).collect() };
                for l in on {
                    let shape = Shape { pts: pts.clone(), r: 0.0 };
                    fixed.push(Fixed { shape, first: l, last: l, net: None, gap: Gap::Set(0.0), tracks: k.tracks, vias: k.vias, hole: false, what: What::Keepout(k.id.clone()) });
                }
            }
        }

        let area = if board.outline.len() >= 3 {
            shape::bounds(board)
        } else {
            let b = fixed.iter().map(|f| f.shape.bbox()).fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
            if !b[0].is_finite() {
                return Err("There is nothing on the board to connect.".into());
            }
            [b[0] - 5.0, b[1] - 5.0, b[2] + 5.0, b[3] + 5.0]
        };
        let boxes: Vec<[f64; 4]> = fixed.iter().map(|f| f.shape.bbox()).collect();
        let widest = profiles.iter().map(|p| p.clearance).fold(base.max(hole_gap).max(edge), f64::max);
        let drill = rules.via_drill.max(rules.min_drill);
        let mut g = Ground {
            space: Space::new(area, pitch(&nets, &profiles, area, layers), layers),
            area,
            near: Grid::new(&boxes, 0.0),
            reach: widest,
            via_radius: rules.via_diameter.max(drill + 2.0 * rules.min_annular_ring) / 2.0,
            via_drill: drill,
            hole_gap,
            min_half: rules.min_track_width / 2.0,
            nets,
            pads,
            fixed,
            tracks: Vec::new(),
            vias: Vec::new(),
            poured: Vec::new(),
            pieces: Vec::new(),
            profiles,
        };
        g.maps(board);
        g.poured = vec![0; g.places()];
        Ok(g)
    }

    pub fn places(&self) -> usize {
        self.space.per_layer * self.space.layers
    }

    /// Another grid over the same board. What is poured has to be found again.
    pub fn regrid(&mut self, board: &Board, pitch: f64) {
        self.space = Space::new(self.area, pitch, self.space.layers);
        self.tracks.clear();
        self.vias.clear();
        self.maps(board);
        self.poured = vec![0; self.places()];
        self.pieces.clear();
    }

    /// Tracks of a net are to be as narrow as the rules allow from now on. Gives the profile it had.
    pub fn narrow(&mut self, board: &Board, net: usize) -> usize {
        let was = self.nets[net].profile;
        let p = Profile { half: self.min_half.clamp(0.02, self.profiles[was].half), ..self.profiles[was] };
        self.nets[net].profile = self.profiles.iter().position(|q| *q == p).unwrap_or_else(|| {
            self.profiles.push(p);
            self.maps(board);
            self.profiles.len() - 1
        });
        was
    }

    /// Fill in who may pass where, for the profiles that have no map yet.
    fn maps(&mut self, board: &Board) {
        let space = &self.space;
        let mark = |cell: &mut u16, who: u16| *cell = if *cell == 0 || *cell == who { who } else { CLOSED };
        let mut outside = Vec::new();
        if board.outline.len() >= 3 {
            let mut inside = vec![false; space.per_layer];
            fill(space, &[shape::outline(board).into_owned()], |n| inside[n] = true);
            outside.extend((0..space.per_layer).filter(|&n| !inside[n]));
        }
        shape::cutouts(board).into_iter().filter(|c| c.len() >= 3).for_each(|c| fill(space, &[c.into_owned()], |n| outside.push(n)));

        // A step between two free points may come a little closer to a corner than both of them.
        let step = space.pitch * std::f64::consts::SQRT_2;
        let dip = |radius: f64| if radius > step { step * step / (8.0 * radius) } else { 0.3 * step };
        for p in self.profiles.iter().skip(self.tracks.len()) {
            let mut tracks = vec![0u16; space.per_layer * space.layers];
            let mut vias = vec![0u16; space.per_layer];
            for f in &self.fixed {
                let who = code(f.net);
                if f.tracks {
                    let gap = p.half + self.gap(f, p.clearance);
                    let gap = gap + dip(gap + f.shape.r);
                    for l in f.first..=f.last.min(space.layers - 1) {
                        space.cover(&f.shape, gap, |n| mark(&mut tracks[l * space.per_layer + n], who));
                    }
                }
                if f.vias {
                    space.cover(&f.shape, self.via_radius + self.gap(f, p.clearance), |n| mark(&mut vias[n], who));
                }
                if f.hole {
                    space.cover(&f.shape, self.via_drill / 2.0 + self.hole_gap, |n| vias[n] = CLOSED);
                }
            }
            // No via in a small pad to be soldered: the solder would run into it.
            for pad in self.pads.iter().filter(|p| (p.first, p.last) != (0, space.layers - 1) && p.size[0].min(p.size[1]) < 4.0 * self.via_radius) {
                pad.shapes.iter().for_each(|s| space.cover(s, self.via_radius + 0.05, |n| vias[n] = CLOSED));
            }
            for &n in &outside {
                vias[n] = CLOSED;
                (0..space.layers).for_each(|l| tracks[l * space.per_layer + n] = CLOSED);
            }
            if space.layers < 2 {
                vias.fill(CLOSED);
            }
            self.tracks.push(tracks);
            self.vias.push(vias);
        }
    }

    fn gap(&self, f: &Fixed, clearance: f64) -> f64 {
        match f.gap {
            Gap::Copper(c) => c.max(clearance),
            Gap::Set(d) => d,
        }
    }

    /// Everything that stays and is too close to copper of a net: a track on one layer, or a via
    /// (`layer: None`).
    pub fn in_the_way(&self, net: usize, shape: &Shape, layer: Option<usize>, mut found: impl FnMut(&Fixed)) {
        let b = shape.bbox();
        let r = self.reach;
        let own = self.nets[net].clearance;
        self.near.query([b[0] - r, b[1] - r, b[2] + r, b[3] + r], |i| {
            let f = &self.fixed[i];
            let applies = match layer {
                Some(l) => f.tracks && f.first <= l && l <= f.last,
                None => f.vias,
            };
            if !applies {
                return;
            }
            let mut need = if f.net == Some(net) { f64::NEG_INFINITY } else { self.gap(f, own) };
            if f.hole && layer.is_none() {
                need = need.max(self.via_drill / 2.0 + self.hole_gap - self.via_radius);
            }
            if need > f64::NEG_INFINITY && clearance(shape, &f.shape) < need - TINY {
                found(f);
            }
        });
    }

    pub fn fits(&self, net: usize, shape: &Shape, layer: Option<usize>) -> bool {
        let mut free = true;
        self.in_the_way(net, shape, layer, |_| free = false);
        free
    }

    /// Take over the copper of the zones as it is poured for a project. `taken` tells whether a
    /// track of another net is close to a place.
    pub fn pour(&mut self, project: &Project, taken: &dyn Fn(usize, usize) -> bool) {
        let Some(board) = &project.board else { return };
        self.poured.fill(0);
        self.pieces.clear();
        if board.zones.is_empty() {
            return;
        }
        let space = &self.space;
        let net_of = |name: &str| self.nets.iter().position(|n| n.name == name);
        for zone in electura_core::pour::pour(project) {
            let Some(net) = net_of(&zone.net).filter(|_| zone.layer < space.layers) else { continue };
            for area in zone.areas {
                let rings: Vec<Vec<P>> = std::iter::once(area.outline).chain(area.holes).collect();
                self.pieces.push(Piece { net, layer: zone.layer, rings });
                let number = self.pieces.len() as u16;
                let from = zone.layer * space.per_layer;
                fill(space, &self.pieces[number as usize - 1].rings, |n| self.poured[from + n] = number);
            }
        }
        // Where a zone would have copper if a pad reached it, as a whole layer of ground does before
        // the first via: large areas that nothing covers.
        let enough = (2.0 / space.pitch / space.pitch) as usize;
        for zone in board.zones.iter().filter(|z| z.outline.len() >= 3 && z.layer < space.layers) {
            let Some(net) = net_of(&zone.net) else { continue };
            let from = zone.layer * space.per_layer;
            let map = &self.tracks[self.nets[net].profile];
            let kept: Vec<&Vec<P>> = board.keepouts.iter().filter(|k| k.copper && (k.layers.is_empty() || k.layers.contains(&zone.layer))).map(|k| &k.outline).collect();
            let mut open = vec![false; space.per_layer];
            fill(space, std::slice::from_ref(&zone.outline), |n| {
                open[n] = self.poured[from + n] == 0 && (map[from + n] == 0 || map[from + n] == code(Some(net))) && !taken(net, from + n) && !kept.iter().any(|k| point_in_polygon(space.at(n), k));
            });
            for n in 0..space.per_layer {
                if !open[n] {
                    continue;
                }
                let mut area = vec![n];
                open[n] = false;
                let mut at = 0;
                while at < area.len() {
                    let m = area[at];
                    at += 1;
                    let x = m % space.w;
                    for (there, k) in [(x > 0, m.wrapping_sub(1)), (x + 1 < space.w, m + 1), (m >= space.w, m.wrapping_sub(space.w)), (m + space.w < space.per_layer, m + space.w)] {
                        if there && std::mem::take(&mut open[k]) {
                            area.push(k);
                        }
                    }
                }
                if area.len() >= enough && self.pieces.len() + 1 < CLOSED as usize {
                    self.pieces.push(Piece { net, layer: zone.layer, rings: Vec::new() });
                    let number = self.pieces.len() as u16;
                    area.into_iter().for_each(|m| self.poured[from + m] = number);
                }
            }
        }
    }

    /// Whether a shape touches a piece of poured copper.
    pub fn touches(&self, shape: &Shape, piece: &Piece) -> bool {
        let Some(&first) = shape.pts.first() else { return false };
        if piece.rings.iter().filter(|r| point_in_polygon(first, r)).count() % 2 == 1 {
            return true;
        }
        let b = shape.bbox();
        piece.rings.iter().any(|ring| {
            (0..ring.len()).any(|i| {
                let line = [ring[i], ring[(i + 1) % ring.len()]];
                box_gap(&points_box(&line), &b) <= TINY && clearance(shape, &Shape::capsule(line[0], line[1], 0.0)) <= TINY
            })
        })
    }

    /// How a message names a pad.
    pub fn pad_name(&self, pad: usize) -> String {
        let p = &self.pads[pad];
        format!("{} pad {}", p.reference, p.number)
    }
}

/// Points of the grid inside rings, those inside a hole left out.
fn fill(space: &Space, rings: &[Vec<P>], mut found: impl FnMut(usize)) {
    let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); space.h];
    let top = space.point(0, 0)[1];
    for ring in rings {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let (lo, hi) = if a[1] < b[1] { (a, b) } else { (b, a) };
            let first = ((lo[1] - top) / space.pitch).floor().max(0.0) as usize;
            for (y, row) in crossings.iter_mut().enumerate().skip(first) {
                let py = space.point(0, y)[1];
                if py >= hi[1] {
                    break;
                }
                if py >= lo[1] {
                    row.push(lo[0] + (py - lo[1]) / (hi[1] - lo[1]) * (hi[0] - lo[0]));
                }
            }
        }
    }
    let left = space.point(0, 0)[0];
    for (y, row) in crossings.iter_mut().enumerate() {
        row.sort_by(f64::total_cmp);
        for pair in row.as_chunks::<2>().0 {
            let from = ((pair[0] - left) / space.pitch).ceil().max(0.0) as usize;
            for x in from..space.w {
                if space.point(x, y)[0] >= pair[1] {
                    break;
                }
                found(y * space.w + x);
            }
        }
    }
}

/// The distance between the points of the grid: a whole part of the distance at which two of the
/// usual tracks lie side by side, about a tenth of a millimetre, more on a large board.
fn pitch(nets: &[Net], profiles: &[Profile], area: [f64; 4], layers: usize) -> f64 {
    // The profile most pads have.
    let mut pads = vec![0usize; profiles.len()];
    nets.iter().filter(|n| n.pads.len() > 1).for_each(|n| pads[n.profile] += n.pads.len());
    let usual = (0..profiles.len()).max_by_key(|&i| (pads[i], usize::MAX - i)).map_or(0.45, |i| 2.0 * profiles[i].half + profiles[i].clearance);
    let usual = usual.max(0.05);
    let size = (area[2] - area[0]).max(1.0) * (area[3] - area[1]).max(1.0) * layers as f64;
    let least = (size / PLACES).sqrt().max(0.04);
    let mut parts = (usual / 0.115).round().max(2.0);
    while parts > 1.0 && usual / parts < least {
        parts -= 1.0;
    }
    // An even number of tenths of a micrometre, so that a grid twice as fine has all the points of it.
    ((usual / parts).max(least) * 5e3 - 1e-6).ceil() / 5e3
}
