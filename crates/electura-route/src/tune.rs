//! Making a track longer with meanders, until its net is as long as it has to be.
//!
//! A meander is a bump beside the track: out, along and back, with its corners cut or round. All are as high as
//! each other as far as there is room, and exactly so high that the length comes out.

use crate::curve::*;
use crate::figure::*;
use crate::push::Stuck;
use crate::session::*;
use crate::world::*;
use electura_core::board::rules_for;
use electura_core::netlist::Netlist;
use electura_core::shape::Piece;
use electura_core::Project;
use serde::Deserialize;

/// How a track is to be made longer.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wish {
    /// The length the whole net is to have.
    pub target: f64,
    /// How far a meander may reach from the track, in millimetres. Not given: 2.
    pub height: Option<f64>,
    /// The gap between two legs, copper to copper. Not given: twice the width, or the clearance.
    pub gap: Option<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct Meander {
    line: Id,
    wish: Wish,
    gap: f64,
    /// The length of the net before.
    before: f64,
}

/// A place for one bump on a stretch of the line.
struct Place {
    side: usize,
    at: f64,
    /// +1 or -1: the side of the track.
    up: f64,
    room: f64,
}

/// What cutting both sides of a corner off by 1 mm saves.
const CUT: f64 = 2.0 - std::f64::consts::SQRT_2;
/// What a round corner with a radius of 1 mm saves.
const ROUND: f64 = 2.0 - std::f64::consts::FRAC_PI_2;

/// What a bump of a height adds, its corners cut by `c`, or round with that radius.
fn adds(h: f64, c: f64, round: bool) -> f64 {
    if round {
        return 2.0 * h - 4.0 * ROUND * c.min(h / 2.0);
    }
    if h >= 2.0 * c { 2.0 * h - 4.0 * CUT * c } else { 2.0 * (std::f64::consts::SQRT_2 - 1.0) * h }
}

impl Session {
    /// Begin to make the track with this id longer from a point on.
    pub fn tune(project: &Project, netlist: &Netlist, id: &str, at: P, wish: &Wish) -> Result<Session, String> {
        let board = project.board.as_ref().ok_or("the project has no board")?;
        let n = board.tracks.iter().position(|t| t.id == id).ok_or_else(|| format!("there is no track with the id '{id}'"))?;
        let track = &board.tracks[n];
        if track.locked {
            return Err("the track is locked".into());
        }
        if !wish.target.is_finite() || wish.target <= 0.0 {
            return Err("the length to reach has to be more than 0".into());
        }
        let half = track.width / 2.0;
        let mut s = Session::start(project, netlist, Task::Grab, std::slice::from_ref(&track.net), half, vec![tidy(at)], track.layer)?;
        let near = |i: &Item| i.line().filter(|l| l.sources.contains(&n)).map(|l| nearest(&l.pts, at).2);
        let line = s.w.all().filter_map(|(id, i)| near(i).map(|d| (id, d))).min_by(|a, b| a.1.total_cmp(&b.1)).ok_or("the track has no length")?.0;
        let least = rules_for(&board.rules, &track.net).clearance;
        let gap = wish.gap.unwrap_or((2.0 * track.width).max(least)).max(0.05);
        s.w.relax(line);
        s.task = Task::Tune(Meander { line, wish: wish.clone(), gap, before: s.net_length() });
        Ok(s)
    }

    pub(crate) fn go_tune(&mut self, to: P, how: &How, m: Meander) -> Result<Stand, Stuck> {
        let (mark, layer, from) = (self.here().mark, self.here().layer, self.here().at[0]);
        let stand = |at: P| Stand::new(mark, vec![at], layer);
        let line = self.w.get(m.line).line().expect("a track is tuned").clone();
        let (pts, bows) = (line.pts, line.bows);
        let along = |p: P| {
            let (k, q, _) = nearest(&pts, p);
            (k, dist(pts[k], q), q)
        };
        let (mut a, mut b) = (along(from), along(to));
        let end = b.2;
        if (b.0, b.1) < (a.0, a.1) {
            std::mem::swap(&mut a, &mut b);
        }
        let need = m.wish.target - m.before;
        if need <= 1e-6 {
            return Ok(stand(end));
        }
        let half = self.w.get(m.line).half;
        let pitch = 2.0 * half + m.gap;
        // Round corners are at most so large that two of them make half a circle.
        let round = how.round() > 0.0;
        let cut = if round { (how.round().min(pitch / 2.0) * 1000.0).floor() / 1000.0 } else { ((pitch * 0.3 * 1000.0).floor() / 1000.0).min(pitch / 2.0) };
        let most = m.wish.height.unwrap_or(2.0).max(0.0);

        let mut places: Vec<Place> = Vec::new();
        let mut have = 0.0;
        'line: for k in (a.0..=b.0).filter(|k| !bows.iter().any(|b| b.at <= *k && *k < b.at + b.n)) {
            let long = dist(pts[k], pts[k + 1]);
            let first = if k == a.0 { a.1 } else { 0.0 };
            let last = if k == b.0 { b.1 } else { long };
            let mut at = first.max(cut);
            let mut up = places.last().map_or(1.0, |p: &Place| -p.up);
            while at + pitch + cut <= last.min(long) + 1e-9 {
                let room = |up: f64| self.room(m.line, &pts, k, at, up, pitch, cut, round, most);
                let (mut r, mut side) = (room(up), up);
                if r < most {
                    let other = room(-up);
                    if other > r + 0.2 * most {
                        (r, side) = (other, -up);
                    }
                }
                if r < 0.02 {
                    at += pitch / 2.0;
                    continue;
                }
                have += adds(r, cut, round);
                places.push(Place { side: k, at, up: side, room: r });
                if have >= need {
                    break 'line;
                }
                // The next one on the other side may begin where this one ends.
                at += pitch + 2.0 * cut;
                up = -side;
            }
        }
        if places.is_empty() {
            return Ok(stand(end));
        }
        // How high they have to be, all of them alike as far as there is room.
        let sum = |h: f64| places.iter().map(|p| adds(p.room.min(h), cut, round)).sum::<f64>();
        let mut height = most;
        if have > need {
            let (mut low, mut high) = (0.0, most);
            for _ in 0..60 {
                let h = (low + high) / 2.0;
                if sum(h) < need { low = h } else { high = h }
            }
            height = high;
        }
        let mut out: Vec<Piece> = Vec::new();
        let mut line = vec![pts[0]];
        let mut k = 0;
        while k + 1 < pts.len() {
            if let Some(b) = bows.iter().find(|b| b.at == k) {
                out.extend(Piece::lines(&std::mem::take(&mut line), false));
                out.push(Piece::Arc(b.arc));
                k += b.n;
                line.push(pts[k]);
                continue;
            }
            for p in places.iter().filter(|p| p.side == k) {
                for piece in bump(&pts, p, height.min(p.room), pitch, cut, round) {
                    match piece {
                        Piece::Arc(_) => {
                            line.push(piece.from());
                            out.extend(Piece::lines(&std::mem::take(&mut line), false));
                            out.push(piece);
                            line.push(piece.to());
                        }
                        Piece::Line(l) => line.extend(l),
                    }
                }
            }
            k += 1;
            line.push(pts[k]);
        }
        out.extend(Piece::lines(&line, false));
        let (out, arcs) = laid(&merged(&out.into_iter().filter(|p| !same(p.from(), p.to())).collect::<Vec<_>>()));
        let before = self.w.touching(m.line);
        let mut item = self.w.get(m.line).clone();
        if let What::Line(l) = &mut item.what {
            (l.pts, l.bows, l.auto) = (out, arcs, false);
        }
        self.w.set(m.line, Some(item));
        let mut by = Vec::new();
        for (probe, a, b) in self.w.probes(m.line) {
            self.w.clashes(&probe, a, b, |id, _| by.push(id));
        }
        let mut now = self.w.touching(m.line);
        now.retain(|n| !before.contains(n));
        by.extend(now);
        if by.is_empty() { Ok(stand(end)) } else { Err(Stuck { root: None, by }) }
    }

    /// How high a bump may be at a place.
    #[allow(clippy::too_many_arguments)]
    fn room(&self, line: Id, pts: &[P], side: usize, at: f64, up: f64, pitch: f64, cut: f64, round: bool, most: f64) -> f64 {
        let probe = self.w.probes(line)[0].0;
        let own = 2.0 * probe.half + (pitch - 2.0 * probe.half) * 0.5;
        // Out of 12 heights the highest that is free together with all below it.
        let mut best = 0.0;
        for step in 1..=12 {
            let h = most * f64::from(step) / 12.0;
            let way = laid(&bump(pts, &Place { side, at, up, room: h }, h, pitch, cut, round)).0;
            let free = way.windows(2).all(|s| {
                let clear = self.w.free(&probe, s[0], s[1], &|_| true) && !self.w.joins(line, s[0], s[1]);
                clear && pts.windows(2).enumerate().all(|(i, o)| i == side || segment_distance(s[0], s[1], o[0], o[1]) >= own)
            });
            if !free {
                break;
            }
            best = h;
        }
        best
    }
}

/// A bump that begins `at` along a stretch.
fn bump(pts: &[P], p: &Place, h: f64, pitch: f64, cut: f64, round: bool) -> Vec<Piece> {
    let u = unit(pts[p.side], pts[p.side + 1]).unwrap_or([1.0, 0.0]);
    let n = [-u[1] * p.up, u[0] * p.up];
    let place = |x: f64, y: f64| tidy(add(add(pts[p.side], u, p.at + x), n, y));
    if round {
        let c = cut.min(h / 2.0);
        let corners = [
            [place(-c, 0.0), place(0.0, c)],
            [place(0.0, h - c), place(c, h)],
            [place(pitch - c, h), place(pitch, h - c)],
            [place(pitch, c), place(pitch + c, 0.0)],
        ];
        let mut out: Vec<Piece> = Vec::new();
        for ([from, to], turn) in corners.into_iter().zip([1.0, -1.0, -1.0, 1.0]) {
            if let Some(last) = out.last().map(Piece::to).filter(|l| !same(*l, from)) {
                out.push(Piece::Line([last, from]));
            }
            out.push(Piece::new(from, to, 90.0 * turn * p.up));
        }
        return out;
    }
    if h < 2.0 * cut {
        let c = h / 2.0;
        return Piece::lines(&[place(-c, 0.0), place(c, h), place(pitch - c, h), place(pitch + c, 0.0)], false);
    }
    let corners = [
        place(-cut, 0.0),
        place(0.0, cut),
        place(0.0, h - cut),
        place(cut, h),
        place(pitch - cut, h),
        place(pitch, h - cut),
        place(pitch, cut),
        place(pitch + cut, 0.0),
    ];
    Piece::lines(&corners, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bump_adds_what_is_counted_for_it() {
        let pts = [[0.0, 0.0], [10.0, 0.0]];
        for (h, round) in [0.01, 0.2, 0.36, 0.5, 1.7].into_iter().flat_map(|h| [(h, false), (h, true)]) {
            for up in [1.0, -1.0] {
                let way = bump(&pts, &Place { side: 0, at: 3.0, up, room: 9.0 }, h, 0.6, 0.18, round);
                let (from, to) = (way[0].from(), way[way.len() - 1].to());
                let long = way.iter().map(Piece::length).sum::<f64>() - dist(from, to);
                assert!((long - adds(h, 0.18, round)).abs() < 1e-5, "{h} {round}");
                assert!(way.windows(2).all(|w| w[0].to() == w[1].from()));
                // Round corners bulge into the bump, not out of it.
                assert!(laid(&way).0.iter().all(|p| p[1] * up > -1e-5 && p[1] * up < h + 1e-5 && p[0] > 2.8 && p[0] < 3.8), "{way:?}");
            }
        }
    }
}
