//! Dragging what is there: a stretch of a track, a corner, a via, a place where tracks meet.

use crate::curve::*;
use crate::figure::*;
use crate::path::Way;
use crate::push::{follow, Stuck};
use crate::session::*;
use crate::world::*;
use electura_core::netlist::Netlist;
use electura_core::shape::{Arc, Piece};
use electura_core::Project;
use std::cell::Cell;

/// Where something is held.
#[derive(Clone, Debug)]
pub(crate) enum Grip {
    /// A stretch of a line, by its number where all its corners are sharp: it goes along beside itself.
    Side(Id, usize),
    Corner(Id, usize),
    /// An arc of a line, by its number.
    Bow(Id, usize),
    Dot(Id),
}

impl Session {
    /// Begin to drag the via or track with this id at a point.
    pub fn drag(project: &Project, netlist: &Netlist, id: &str, at: P) -> Result<Session, String> {
        let board = project.board.as_ref().ok_or("the project has no board")?;
        let via = board.vias.iter().position(|v| v.id == id);
        let track = board.tracks.iter().position(|t| t.id == id);
        let (net, layer, half, locked) = match (via, track) {
            (Some(v), _) => (&board.vias[v].net, board.vias[v].from, board.vias[v].diameter / 2.0, board.vias[v].locked),
            (_, Some(t)) => (&board.tracks[t].net, board.tracks[t].layer, board.tracks[t].width / 2.0, board.tracks[t].locked),
            _ => return Err(format!("there is no track or via with the id '{id}'")),
        };
        if locked {
            return Err(format!("the {} is locked", if via.is_some() { "via" } else { "track" }));
        }
        let mut s = Session::start(project, netlist, Task::Grab, std::slice::from_ref(net), half, vec![tidy(at)], layer)?;
        let grip = if let Some(v) = via {
            let found = s.w.all().find(|(_, i)| i.dot().is_some_and(|d| d.source == Some(v))).map(|(id, i)| (id, i.fixed));
            match found {
                Some((_, true)) => return Err("the via stays where it is: it sits on a pad, a locked track or another via".into()),
                Some((id, _)) => Grip::Dot(id),
                None => return Err("the via is not on the board".into()),
            }
        } else {
            let t = track.expect("one of both was found");
            let near = |i: &Item| i.line().filter(|l| l.sources.contains(&t)).map(|l| nearest(&l.pts, at));
            let line = s.w.all().filter_map(|(id, i)| near(i).map(|n| (id, n))).min_by(|a, b| a.1.2.total_cmp(&b.1.2));
            let Some((id, (side, p, _))) = line else { return Err("the track has no length".into()) };
            let l = s.w.get(id).line().expect("a line was found");
            let close = |q: P| dist(q, p) <= (half * 0.8).max(0.05);
            let last = l.pts.len() - 1;
            let sharp = sharpen(&l.path(), &|_, _| true);
            if let Some(d) = l.ends[0].filter(|_| close(l.pts[0])).or(l.ends[1].filter(|_| close(l.pts[last]))).filter(|d| !s.w.get(*d).fixed) {
                Grip::Dot(d)
            } else if let Some(b) = l.bows.iter().position(|b| b.at <= side && side < b.at + b.n) {
                Grip::Bow(id, b)
            } else if let Some(c) = (1..sharp.pts.len() - 1).find(|&c| close(sharp.pts[c])) {
                Grip::Corner(id, c)
            } else {
                Grip::Side(id, nearest(&sharp.pts, p).0)
            }
        };
        let held: Vec<Id> = match &grip {
            Grip::Side(id, _) | Grip::Corner(id, _) | Grip::Bow(id, _) => vec![*id],
            Grip::Dot(id) => std::iter::once(*id).chain(s.w.get(*id).dot().into_iter().flat_map(|d| d.lines.iter().map(|l| l.0))).collect(),
        };
        for id in held {
            s.w.relax(id);
            let touching = s.w.touching(id);
            s.kept.push((id, touching));
        }
        s.task = Task::Drag(grip);
        Ok(s)
    }

    pub(crate) fn go_drag(&mut self, to: P, how: &How, grip: Grip) -> Result<Stand, Stuck> {
        let (mark, layer, from) = (self.here().mark, self.here().layer, self.here().at[0]);
        let work = Cell::new(WORK);
        let stand = |at: P| Stand::new(mark, vec![at], layer);
        let free = how.mode == Mode::Free;
        self.negotiate(how.mode, &Default::default(), &work, &mut |s: &mut Session, solid: Solid, work: &Cell<usize>| {
            let id = match grip {
                Grip::Dot(id) => {
                    let item = s.w.get(id);
                    let probe = s.w.probes(id)[0].0;
                    // It is held where the pointer took it, not in its middle.
                    let p = tidy(add(item.dot().expect("a via or joint is dragged").p, sub(to, from), 1.0));
                    let way = Way { w: &s.w, probe, solid, work };
                    let place = if free { p } else { way.place(p, 6.0).ok_or_else(|| Stuck { root: None, by: way.blockers(p, p) })? };
                    return Ok(Laid { heads: vec![id], moved: Some((id, place)), stand: stand(place) });
                }
                Grip::Corner(id, _) | Grip::Side(id, _) | Grip::Bow(id, _) => id,
            };
            let line = s.w.get(id).line().expect("a line is dragged");
            let sharp = sharpen(&line.path(), &|_, _| true);
            let probe = s.w.probes(id)[0].0;
            let way = Way { w: &s.w, probe, solid, work };
            // The ways to have it `part` of the way to the pointer.
            let shifted = |part: f64| {
                let by = [(to[0] - from[0]) * part, (to[1] - from[1]) * part];
                let lines = match grip {
                    Grip::Dot(_) => Vec::new(),
                    Grip::Corner(_, c) => corner(&sharp.pts, c, by),
                    Grip::Side(_, k) => side(&sharp.pts, k, by),
                    Grip::Bow(_, b) => return vec![bow(line, &sharp, b, by)],
                };
                lines.iter().map(|pts| {
                    // The corners that moved keep their radius.
                    let wants: Vec<Want> = if pts.len() == sharp.pts.len() {
                        (1..pts.len() - 1).zip(wanted(&sharp.pts, &sharp.wants, 0.0)).map(|(i, w)| Want { at: pts[i], ..w }).collect()
                    } else {
                        sharp.wants.clone()
                    };
                    rounded(pts, &wants, &sharp.rest, line.radius, &|a, b| free || way.free(a, b))
                }).collect::<Vec<_>>()
            };
            let offers = shifted(1.0);
            let clear = |offers: &[Rounded]| offers.iter().find(|o| way.all_free(&o.pts)).cloned();
            let new = if free {
                offers.first().cloned().unwrap_or_default()
            } else if let Some(new) = clear(&offers) {
                new
            } else {
                let mut found = Err(Vec::new());
                for o in offers.iter().filter(|_| !matches!(grip, Grip::Bow(..))) {
                    let sharp = sharpen(&path_of(&o.pts, &o.bows), &|a, b| way.free(a, b));
                    found = way.around(&sharp.pts).map(|pts| {
                        let pts = whole_corners(pts, &sharp.wants, line.radius, &|a, b| way.free(a, b));
                        way.rounded(&pts, &sharp.wants, &sharp.rest, line.radius)
                    });
                    if found.is_ok() {
                        break;
                    }
                }
                // Around what is in the way, or up to it: what stays nearest to the pointer.
                let off = |pts: &[P]| nearest(pts, to).2;
                if !found.as_ref().is_ok_and(|new| off(&new.pts) <= 2.0 * probe.half) {
                    let (mut near, mut far, mut best) = (0.0, 1.0, None);
                    for _ in 0..10 {
                        let part = (near + far) / 2.0;
                        match clear(&shifted(part)) {
                            Some(new) => (near, best) = (part, Some(new)),
                            None => far = part,
                        }
                    }
                    if let Some(new) = best.filter(|b| !found.as_ref().is_ok_and(|f| off(&f.pts) <= off(&b.pts))) {
                        found = Ok(new);
                    }
                }
                found.map_err(|by| Stuck { root: None, by })?
            };
            if new.pts.len() < 2 {
                return Err(Stuck::default());
            }
            let mut stand = stand(to);
            stand.least = least(&new.limited);
            let mut item = s.w.get(id).clone();
            if let What::Line(l) = &mut item.what {
                (l.pts, l.bows, l.auto) = (new.pts, new.bows, false);
            }
            s.w.set(id, Some(item));
            Ok(Laid { heads: vec![id], moved: None, stand })
        })
    }
}

/// A line with its arc number `b` taken along with the pointer: where it rounds off a corner it gets
/// another radius, else its ends stay and it gets flatter or rounder.
fn bow(line: &Line, sharp: &Sharp, b: usize, by: P) -> Rounded {
    let path = line.path();
    let arc = line.bows[b].arc;
    let k = path.iter().position(|p| *p == Piece::Arc(arc)).expect("the arc is in its line");
    // How close the two sides come to the arc as its tangents.
    let corner = sharp.wants.iter().position(|w| w.arc == Some(arc)).filter(|_| {
        let straight = |p: Option<&Piece>| matches!(p, Some(Piece::Line(_)));
        straight(k.checked_sub(1).and_then(|i| path.get(i))) && straight(path.get(k + 1)) && sharp.pts.len() == path.len() + 1 - line.bows.len()
    });
    if let Some(c) = corner {
        let at = sharp.wants[c].at;
        let Some(u) = unit(at, arc.centre) else { return Rounded::default() };
        // From the corner to the arc is this part of the radius.
        let part = 1.0 / (arc.angle.to_radians().abs() / 2.0).cos() - 1.0;
        let radius = (arc.radius + dot(by, u) / part).max(0.0);
        let mut wants = sharp.wants.clone();
        wants[c] = Want { at, radius: (radius * 1000.0).round() / 1000.0, arc: None };
        return rounded(&sharp.pts, &wants, &sharp.rest, 0.0, &|_, _| true);
    }
    let through = tidy(add(arc.middle(), by, 1.0));
    let new = Arc::through(arc.from, through, arc.to).map(|a| Piece::new(a.from, a.to, (a.angle.clamp(-330.0, 330.0) * 1e4).round() / 1e4));
    let mut path = path;
    path[k] = new.unwrap_or(Piece::Line([arc.from, arc.to]));
    let (pts, bows) = laid(&path);
    Rounded { pts, bows, ..Default::default() }
}

/// Ways to have corner `c` of a line somewhere else.
fn corner(pts: &[P], c: usize, by: P) -> Vec<Vec<P>> {
    let to = tidy(add(pts[c], by, 1.0));
    let first = follow(&pts[..=c], 1, to);
    let second = follow(&pts[c..], 0, to);
    let mut out = first;
    out.extend(&second[1..]);
    vec![simplify(&out)]
}

/// Ways to have stretch `k` of a line further aside, the best first.
fn side(pts: &[P], k: usize, by: P) -> Vec<Vec<P>> {
    let (a, b) = (pts[k], pts[k + 1]);
    let Some(u) = unit(a, b) else { return Vec::new() };
    let n = [-u[1], u[0]];
    let shift = dot(by, n);
    if shift.abs() < 2.0 * TOUCH {
        return vec![pts.to_vec()];
    }
    let (at, far) = (add(a, n, shift), shift.abs());
    // Where the stretch may begin, and what is left of the line before it. `back` points away.
    let meet = |line: &[P], back: P| -> Vec<Vec<P>> {
        let mut out = Vec::new();
        let mut keep = line.len() - 1;
        while keep > 0 {
            let (p, q) = (line[keep - 1], line[keep]);
            let Some(x) = crossing(p, sub(q, p), at, u) else { break };
            if dot(sub(x, p), sub(q, p)) <= 0.0 {
                // It is past this stretch altogether.
                keep -= 1;
                continue;
            }
            // On the stretch before, or further on in its direction.
            if keep < line.len() - 1 || dist(x, q) <= 4.0 * far {
                let mut way = line[..keep].to_vec();
                way.push(tidy(x));
                out.push(way);
            }
            break;
        }
        // From the last corner that stays, at 45 degrees.
        let end = line[keep];
        let foot = add(at, back, dot(sub(end, at), back));
        for lead in [-dist(end, foot), 0.0] {
            let mut way = line[..=keep].to_vec();
            way.push(tidy(add(foot, back, lead)));
            out.push(way);
        }
        out
    };
    let ahead = meet(&pts[..=k], [-u[0], -u[1]]);
    let mut rest = pts[k + 1..].to_vec();
    rest.reverse();
    let behind = meet(&rest, u);
    let mut out: Vec<Vec<P>> = Vec::new();
    for first in &ahead {
        for second in &behind {
            let (x, y) = (first[first.len() - 1], second[second.len() - 1]);
            if dot(sub(y, x), u) < -TOUCH {
                continue;
            }
            let mut way = first.clone();
            way.extend(second.iter().rev());
            out.push(simplify(&way));
        }
    }
    if out.is_empty() {
        // It has become shorter than nothing: straight to the pointer and on.
        let to = tidy(add([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], n, shift));
        let mut way = pts[..=k].to_vec();
        way.push(to);
        way.extend(&pts[k + 1..]);
        out.push(simplify(&way));
    }
    out
}
