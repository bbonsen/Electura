//! Both tracks of a differential pair at once.
//!
//! The pair is led as one wide track along its middle, so whatever is in the way is gone around, or
//! pushed aside, by both together. At its ends each track leaves the pair for its own pad or via.

use crate::curve::*;
use crate::figure::*;
use crate::path::Way;
use crate::push::Stuck;
use crate::session::*;
use crate::world::*;
use electura_core::board::placed_pads;
use electura_core::netlist::Netlist;
use electura_core::Project;
use std::cell::Cell;

/// The part of a pair on the layer it is being drawn on.
#[derive(Clone, Debug)]
pub(crate) struct Twin {
    heads: [Id; 2],
    /// From where each track began to where the two are side by side.
    leads: [Vec<P>; 2],
    /// The middle of the two from there.
    line: Vec<P>,
    /// The side the first track is on.
    side: f64,
}

/// A place where the pair may come together, with the direction it has there.
struct Gate {
    at: P,
    dir: P,
    cost: f64,
}

/// How far from a point of one net that of the other is looked for, in millimetres.
const NEAR: f64 = 12.0;

const EIGHT: [P; 8] = {
    let d = std::f64::consts::FRAC_1_SQRT_2;
    [[1.0, 0.0], [d, d], [0.0, 1.0], [-d, d], [-1.0, 0.0], [-d, -d], [0.0, -1.0], [d, -d]]
};

impl Session {
    /// Begin both tracks of the pair that `begin.net` belongs to. The other one begins at the nearest
    /// pad, via or end of a track of its net.
    pub fn pair(project: &Project, netlist: &Netlist, begin: &Begin) -> Result<Session, String> {
        let board = project.board.as_ref().ok_or("the project has no board")?;
        let pair = board.rules.pairs.iter().find(|p| p.nets.contains(&begin.net)).ok_or_else(|| format!("'{}' is not part of a differential pair", begin.net))?;
        let other = if pair.nets[0] == begin.net { &pair.nets[1] } else { &pair.nets[0] };
        let width = begin.width.unwrap_or(pair.width);
        if !(width > 0.0 && width < 100.0 && pair.gap > 0.0) {
            return Err(format!("the width and the gap of the pair '{}' have to be more than 0", pair.name));
        }
        let l = begin.layer;
        let pads = placed_pads(project, netlist);
        let pads = pads.iter().filter(|p| p.net == *other && p.first_layer <= l && l <= p.last_layer).map(|p| [p.x, p.y]);
        let vias = board.vias.iter().filter(|v| v.net == *other && v.from.min(v.to) <= l && l <= v.from.max(v.to)).map(|v| [v.x, v.y]);
        let tips = board.tracks.iter().filter(|t| t.net == *other && t.layer == l).flat_map(|t| t.pts.first().into_iter().chain(t.pts.last()).copied());
        let start = tidy(begin.at);
        let twin = pads.chain(vias).chain(tips).filter(|&p| dist(p, start) <= NEAR).min_by(|a, b| dist(*a, start).total_cmp(&dist(*b, start)));
        let twin = twin.ok_or_else(|| format!("there is no pad, via or track of {other} near this point"))?;
        Session::start(project, netlist, Task::Pair { gap: pair.gap }, &[begin.net.clone(), other.clone()], width / 2.0, vec![start, tidy(twin)], l)
    }

    /// Where the two tracks end when the pointer is on a pad, via or track end of one of them.
    fn landing(&self, to: P, layer: usize) -> Option<[P; 2]> {
        let at = |net: usize| {
            self.w.all().filter(move |(_, i)| i.net == net && !i.new && i.first <= layer && layer <= i.last).flat_map(|(_, i)| match &i.what {
                What::Pad(_, f) => {
                    let (n, sum) = f.points().fold((0.0, [0.0, 0.0]), |s, p| (s.0 + 1.0, add(s.1, p, 1.0)));
                    vec![[sum[0] / n, sum[1] / n]]
                }
                What::Dot(d) if d.drill > 0.0 => vec![d.p],
                What::Line(l) => vec![l.pts[0], l.pts[l.pts.len() - 1]],
                _ => Vec::new(),
            })
        };
        let near = |net: usize| at(net).map(|p| (dist(p, to), p)).min_by(|a, b| a.0.total_cmp(&b.0));
        let (a, b) = (near(self.nets[0])?, near(self.nets[1])?);
        let own = |n: usize, d: f64| self.w.all().any(|(_, i)| i.net == self.nets[n] && matches!(&i.what, What::Pad(_, f) if f.distance(to, to) <= i.half + TOUCH)) || d < 1e-3;
        // The one under the pointer is taken where the pointer is.
        if own(0, a.0) && b.0 <= NEAR {
            Some([to, tidy(b.1)])
        } else if own(1, b.0) && a.0 <= NEAR {
            Some([tidy(a.1), to])
        } else {
            None
        }
    }

    /// Both tracks on to `to`.
    pub(crate) fn go_pair(&mut self, to: P, how: &How, gap: f64) -> Result<Stand, Stuck> {
        let here = self.here().clone();
        let (mark, layer) = (here.mark, here.layer);
        let landing = if how.exact && !how.via { self.landing(to, layer) } else { None };
        let work = Cell::new(WORK);
        let mut points = here.at.clone();
        points.extend(landing.into_iter().flatten());
        let pinned = self.pinned(&points, layer);
        let after = if how.via { self.next_layer(layer) } else { layer };
        let free = how.mode == Mode::Free;
        self.negotiate(how.mode, &pinned, &work, &mut |s: &mut Session, solid: Solid, work: &Cell<usize>| {
            // A pair that has begun is drawn anew as a whole, so that its corner here is right.
            if let Some(t) = &here.pair {
                t.heads.iter().for_each(|h| s.w.set(*h, None));
            }
            // Half of what is between the middles, and one nanometre for rounding.
            let radius = how.round();
            // Arcs are measured along points on them, which may lie a little closer.
            let by = s.half + gap / 2.0 + if radius > 0.0 { electura_core::shape::ERROR / 2.0 } else { 0.0 } + 1e-6;
            // A corner of the pair reaches a little further than its width.
            let wide = Probe { nets: [s.nets[0], s.nets[1]], half: s.half + by * 1.083, drill: 0.0, first: layer, last: layer, who: None };
            let way = Way { w: &s.w, probe: wide, solid, work };
            let vias = how.via.then(|| s.via_spread(gap));

            // Where the pair ends.
            let ends: Vec<Gate> = if let Some(l) = landing {
                gates(l, by, middle(&here.at))
            } else {
                let place = match vias {
                    Some(d) => {
                        let ring = s.via.0 - s.via.1 / 2.0;
                        let half = d / 2.0 + s.via.0;
                        let probe = Probe { half, drill: 2.0 * (half - ring), ..s.via_probe([s.nets[0], s.nets[1]]) };
                        Way { w: &s.w, probe, solid, work }
                    }
                    None => Way { w: &s.w, probe: wide, solid, work },
                };
                let c = if free { to } else { place.place(to, 6.0).ok_or_else(|| Stuck { root: None, by: place.blockers(to, to) })? };
                match vias {
                    Some(d) => EIGHT.iter().map(|&dir| Gate { at: tidy(add(c, dir, -(d / 2.0 - by).max(0.0) - s.via.0)), dir, cost: 0.0 }).collect(),
                    None => vec![Gate { at: c, dir: [0.0, 0.0], cost: 0.0 }],
                }
            };
            // Where it begins.
            let starts: Vec<Gate> = match &here.pair {
                Some(t) => {
                    let n = t.line.len();
                    vec![Gate { at: t.line[n - 1], dir: unit(t.line[n - 2], t.line[n - 1]).unwrap_or([1.0, 0.0]), cost: 0.0 }]
                }
                None => gates([here.at[0], here.at[1]], by, middle(&ends.iter().map(|e| e.at).collect::<Vec<_>>())),
            };
            let turn = |a: P, b: P| if b == [0.0, 0.0] { 0.0 } else { (1.0 - dot(a, b)) * 1.5 };
            let mut tries: Vec<(f64, usize, usize)> = Vec::new();
            for (i, a) in starts.iter().enumerate() {
                for (j, b) in ends.iter().enumerate() {
                    let run = unit(a.at, b.at).unwrap_or(a.dir);
                    tries.push((a.cost + b.cost + dist(a.at, b.at) + turn(run, a.dir) + turn(run, b.dir), i, j));
                }
            }
            tries.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));

            let mut why: Vec<Id> = Vec::new();
            for &(_, i, j) in tries.iter().take(if here.pair.is_some() { 8 } else { 14 }) {
                let a = &starts[i];
                let to = ends[j].at;
                let ways = [Some((to, how.posture)), in_line(a.at, to, by).map(|p| (p, how.posture)), Some((to, how.posture.other()))];
                for (end, posture) in ways.into_iter().flatten() {
                    let middle = if free {
                        bend(a.at, end, posture)
                    } else {
                        match lead(&way, a.at, end, posture) {
                            Ok(l) => l,
                            Err(by) => {
                                if why.is_empty() {
                                    why = by;
                                }
                                continue;
                            }
                        }
                    };
                    let (mut line, leads, sides) = match &here.pair {
                        Some(t) => (t.line.clone(), t.leads.clone(), vec![t.side]),
                        None => (Vec::new(), [vec![here.at[0]], vec![here.at[1]]], vec![1.0, -1.0]),
                    };
                    line.extend(&middle);
                    let line = simplify(&line);
                    if line.len() < 2 || length(&line) < 1e-3 || turns_back(&line) {
                        continue;
                    }
                    let n = line.len();
                    let last = unit(line[n - 2], line[n - 1]).unwrap_or(a.dir);
                    for side in sides {
                        let lines = [beside(&line, side * by), beside(&line, -side * by)];
                        let targets: Option<[P; 2]> = match (landing, vias) {
                            (Some(l), _) => Some(l),
                            (None, Some(d)) => {
                                let c = add(line[n - 1], last, (d / 2.0 - by).max(0.0) + s.via.0);
                                let out = [-last[1] * side * (d / 2.0 + 1e-6), last[0] * side * (d / 2.0 + 1e-6)];
                                Some([tidy(add(c, out, 1.0)), tidy(add(c, out, -1.0))])
                            }
                            _ => None,
                        };
                        if let (Some(t), Some(_), false) = (targets, vias, free) {
                            let probe = |k: usize| Way { w: &s.w, probe: s.via_probe([s.nets[k]; 2]), solid, work };
                            if (0..2).any(|k| !probe(k).free(t[k], t[k])) {
                                continue;
                            }
                        }
                        // Both turn around one point: the one on the inside with a smaller radius.
                        let middle = if radius > 0.0 { rounded(&line, &[], &[], radius, &|a, b| free || way.free(a, b)) } else { Rounded::default() };
                        let wants = [0, 1].map(|k: usize| {
                            let aside = if k == 0 { side * by } else { -side * by };
                            (1..line.len() - 1).map(|i| {
                                let turn = cross(sub(line[i], line[i - 1]), sub(line[i + 1], line[i])).signum();
                                let r = middle.corners.iter().find(|c| same(c.0, line[i])).map_or(0.0, |c| c.1);
                                let r = if r > 0.0 { (r - turn * aside).max(0.0) } else { 0.0 };
                                Want { at: lines[k][i], radius: r, arc: None }
                            }).collect::<Vec<_>>()
                        });
                        let fits = |tracks: &[Vec<P>; 2]| {
                            let track = |k: usize| Way { w: &s.w, probe: Probe::track(s.nets[k], s.half, layer), solid, work };
                            apart(&tracks[0], &tracks[1]) >= 2.0 * s.half + gap - 0.9 * TOUCH && (free || (0..2).all(|k| track(k).all_free(&tracks[k])))
                        };
                        let Some((tracks, leads)) = join_up(&lines, &leads, targets, here.pair.is_some(), &fits) else { continue };
                        let at: Vec<P> = tracks.iter().map(|t| t[t.len() - 1]).collect();
                        let plain = [0, 1].map(|k: usize| Rounded { pts: tracks[k].clone(), ..Default::default() });
                        // With round corners all along, or where the two are side by side only.
                        let new = [radius, 0.0].into_iter().filter(|_| radius > 0.0).map(|other| [0, 1].map(|k: usize| {
                            let track = Way { w: &s.w, probe: Probe::track(s.nets[k], s.half, layer), solid, work };
                            rounded(&tracks[k], &wants[k], &[], other, &|a, b| free || track.free(a, b))
                        })).find(|new| fits(&[new[0].pts.clone(), new[1].pts.clone()])).unwrap_or(plain);
                        let small = if radius > 0.0 { least(&middle.limited) } else { None };
                        let [first, second] = new;
                        let heads = [s.head(s.nets[0], layer, first.pts, first.bows), s.head(s.nets[1], layer, second.pts, second.bows)];
                        let mut all = heads.to_vec();
                        let pair = if vias.is_some() {
                            all.push(s.new_via(s.nets[0], at[0]));
                            all.push(s.new_via(s.nets[1], at[1]));
                            None
                        } else if landing.is_some() {
                            None
                        } else {
                            Some(Twin { heads, leads, line, side })
                        };
                        return Ok(Laid { heads: all, moved: None, stand: Stand { pair, least: small, ..Stand::new(mark, at, after) } });
                    }
                }
            }
            Err(Stuck { root: None, by: why })
        })
    }

    /// Distance between the middles of the two vias of a pair.
    fn via_spread(&self, gap: f64) -> f64 {
        let copper = 2.0 * self.via.0 + self.w.clearance(&self.via_probe([self.nets[0]; 2]), self.nets[1]);
        copper.max(self.via.1 + self.w.hole).max(2.0 * self.half + gap) + 2.0 * TOUCH
    }
}

/// The point next to `to` that is straight or at 45 degrees from `from`, when it is so close to that
/// line that the inner track of a corner would have no room to turn.
fn in_line(from: P, to: P, by: f64) -> Option<P> {
    let d = sub(to, from);
    let dir = EIGHT.into_iter().find(|&dir| dot(dir, d) > 0.0 && cross(dir, d).abs() < by && dot(dir, d) > by)?;
    (cross(dir, d).abs() > 1e-6).then(|| tidy(add(from, dir, dot(dir, d))))
}

/// Where a pair that starts at two points may be side by side, for each direction it can take.
fn gates(points: [P; 2], by: f64, toward: P) -> Vec<Gate> {
    let c = middle(&points);
    let arm = sub(points[0], c);
    let ahead = unit(c, toward).unwrap_or([1.0, 0.0]);
    let mut out = Vec::new();
    for dir in EIGHT {
        let (aside, along) = (cross(dir, arm).abs(), dot(dir, arm).abs());
        // The tracks come in from both sides, or one of them has to go around its neighbour.
        for more in [0.0, 0.5] {
            let far = (aside - by).abs() + along + more * (aside + by);
            let at = tidy(add(c, dir, far.max(0.01)));
            out.push(Gate { at, dir, cost: far + (1.0 - dot(dir, ahead)) + if aside < by { 2.0 * (by - aside) + along } else { along } });
        }
    }
    out
}

/// The two tracks from their first to their last points: leads, side by side, leads.
#[allow(clippy::type_complexity)]
fn join_up(lines: &[Vec<P>; 2], leads: &[Vec<P>; 2], targets: Option<[P; 2]>, begun: bool, fits: &dyn Fn(&[Vec<P>; 2]) -> bool) -> Option<([Vec<P>; 2], [Vec<P>; 2])> {
    let both = [Posture::Straight, Posture::Diagonal];
    let starts: Vec<[Vec<P>; 2]> = if begun {
        vec![leads.clone()]
    } else {
        both.iter().flat_map(|&p| both.map(|q| [bend(leads[0][0], lines[0][0], p), bend(leads[1][0], lines[1][0], q)])).collect()
    };
    let tip = |k: usize| lines[k][lines[k].len() - 1];
    let ends: Vec<[Vec<P>; 2]> = match targets {
        None => vec![[Vec::new(), Vec::new()]],
        Some(t) => both.iter().flat_map(|&p| both.map(|q| [bend(tip(0), t[0], p), bend(tip(1), t[1], q)])).collect(),
    };
    let mut best: Option<(f64, [Vec<P>; 2], [Vec<P>; 2])> = None;
    for start in &starts {
        for end in &ends {
            let tracks = [0, 1].map(|k| {
                let mut all = start[k].clone();
                all.extend(&lines[k]);
                all.extend(&end[k]);
                simplify(&all)
            });
            let price = tracks.iter().map(|t| length(t) + 0.2 * sharp(t) as f64).sum::<f64>();
            if best.as_ref().is_none_or(|b| price < b.0 - 1e-9) && !tracks.iter().any(|t| turns_back(t)) && fits(&tracks) {
                best = Some((price, tracks, start.clone()));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

fn sharp(pts: &[P]) -> usize {
    pts.windows(3).filter(|s| matches!((unit(s[1], s[0]), unit(s[1], s[2])), (Some(u), Some(v)) if dot(u, v) > -0.1)).count()
}

/// Whether a line goes back over itself.
fn turns_back(pts: &[P]) -> bool {
    pts.windows(3).any(|s| matches!((unit(s[1], s[0]), unit(s[1], s[2])), (Some(u), Some(v)) if dot(u, v) > 0.1))
}

fn apart(a: &[P], b: &[P]) -> f64 {
    let sides = a.windows(2).flat_map(|s| b.windows(2).map(move |t| segment_distance(s[0], s[1], t[0], t[1])));
    sides.fold(f64::INFINITY, f64::min)
}
