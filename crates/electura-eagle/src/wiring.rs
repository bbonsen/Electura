//! Which lines and pins of a sheet touch, and where a label can stand.
//!
//! An Eagle file says for each line and each pin which net it is on. In Electura that follows from
//! the drawing: a line is connected to what its ends, or the ends of others, touch. So lines that
//! touch a net they are not on have to go, and the pieces of a net that do not touch each other
//! get labels.

use electura_core::geom::{closest_on_segment, point_segment_distance};

/// Points closer than this (schematic units) are the same for the core, whatever way it rounds.
const NEAR: f64 = 0.015;
/// Points further apart than this are not the same for the core.
const APART: f64 = 0.06;

#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub net: usize,
    /// Taken out, because it touches another net.
    pub gone: bool,
}

/// Something with one point: a pin of a part or of a block.
#[derive(Clone, Debug)]
pub(crate) struct Contact {
    pub at: [f64; 2],
    pub net: Option<usize>,
    /// How a label at this point is turned, so that it is not on the symbol.
    pub out: i32,
    /// It gives its net the name already.
    pub names: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Wiring {
    pub lines: Vec<Line>,
    pub contacts: Vec<Contact>,
}

/// What of one net hangs together.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Group {
    pub lines: Vec<usize>,
    pub contacts: Vec<usize>,
}

fn same(a: [f64; 2], b: [f64; 2], reach: f64) -> bool {
    (a[0] - b[0]).abs() < reach && (a[1] - b[1]).abs() < reach
}

impl Line {
    fn has(&self, p: [f64; 2]) -> bool {
        self.reaches(p, NEAR)
    }

    fn reaches(&self, p: [f64; 2], reach: f64) -> bool {
        // The box first: most lines are nowhere near.
        p[0] > self.a[0].min(self.b[0]) - reach
            && p[0] < self.a[0].max(self.b[0]) + reach
            && p[1] > self.a[1].min(self.b[1]) - reach
            && p[1] < self.a[1].max(self.b[1]) + reach
            && point_segment_distance(p, self.a, self.b) < reach
    }

    fn nearest(&self, p: [f64; 2]) -> [f64; 2] {
        let q = closest_on_segment(p, self.a, self.b);
        q.map(|v| crate::shape::round(v, 1e4))
    }

    fn length(&self) -> f64 {
        (self.a[0] - self.b[0]).hypot(self.a[1] - self.b[1])
    }
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Wiring {
    /// Take out the lines that touch a pin or a line of another net. Returns how many.
    pub fn separate(&mut self) -> usize {
        for c in &self.contacts {
            for l in self.lines.iter_mut().filter(|l| Some(l.net) != c.net) {
                l.gone |= l.reaches(c.at, APART);
            }
        }
        for i in 0..self.lines.len() {
            let (a, b, net) = (self.lines[i].a, self.lines[i].b, self.lines[i].net);
            if !self.lines[i].gone && self.lines.iter().any(|o| o.net != net && !o.gone && (o.reaches(a, APART) || o.reaches(b, APART))) {
                self.lines[i].gone = true;
            }
        }
        self.lines.iter().filter(|l| l.gone).count()
    }

    /// The pieces of each of `nets` nets.
    pub fn groups(&self, nets: usize) -> Vec<Vec<Group>> {
        let mut lines: Vec<Vec<usize>> = vec![Vec::new(); nets];
        let mut contacts: Vec<Vec<usize>> = vec![Vec::new(); nets];
        for (i, l) in self.lines.iter().enumerate().filter(|(_, l)| !l.gone) {
            lines[l.net].push(i);
        }
        for (i, c) in self.contacts.iter().enumerate() {
            if let Some(n) = c.net {
                contacts[n].push(i);
            }
        }
        lines.into_iter().zip(contacts).map(|(l, c)| self.pieces(l, c)).collect()
    }

    fn pieces(&self, mut lines: Vec<usize>, mut contacts: Vec<usize>) -> Vec<Group> {
        let mut out = Vec::new();
        loop {
            let mut group = Group::default();
            let mut ends: Vec<[f64; 2]> = Vec::new();
            if let Some(i) = lines.pop() {
                group.lines.push(i);
                ends.extend([self.lines[i].a, self.lines[i].b]);
            } else if let Some(i) = contacts.pop() {
                group.contacts.push(i);
                ends.push(self.contacts[i].at);
            } else {
                break;
            }
            // Everything that touches what is in the group already, until nothing does.
            let mut fresh = group.lines.clone();
            while !ends.is_empty() || !fresh.is_empty() {
                let (from, around) = (std::mem::take(&mut ends), std::mem::take(&mut fresh));
                lines.retain(|i| {
                    let l = &self.lines[*i];
                    let touches = from.iter().any(|p| l.has(*p)) || around.iter().any(|o| self.lines[*o].has(l.a) || self.lines[*o].has(l.b));
                    if touches {
                        group.lines.push(*i);
                        fresh.push(*i);
                        ends.extend([l.a, l.b]);
                    }
                    !touches
                });
                contacts.retain(|i| {
                    let at = self.contacts[*i].at;
                    let touches = from.iter().any(|p| same(*p, at, NEAR)) || around.iter().any(|o| self.lines[*o].has(at));
                    if touches {
                        group.contacts.push(*i);
                        ends.push(at);
                    }
                    !touches
                });
            }
            group.lines.sort_unstable();
            group.contacts.sort_unstable();
            out.push(group);
        }
        out.reverse();
        out
    }

    /// True when nothing of another net is at the point.
    fn is_free(&self, p: [f64; 2], net: usize) -> bool {
        !self.lines.iter().any(|l| l.net != net && !l.gone && l.reaches(p, APART)) && !self.contacts.iter().any(|c| c.net != Some(net) && same(c.at, p, APART))
    }

    /// The place on the net nearest to where its label stands in Eagle, and the group it is in.
    pub fn label_at(&self, groups: &[Group], net: usize, wanted: [f64; 2]) -> Option<(usize, [f64; 2])> {
        let mut spots: Vec<(f64, usize, [f64; 2])> = Vec::new();
        for (g, group) in groups.iter().enumerate() {
            for l in group.lines.iter().map(|i| &self.lines[*i]) {
                for p in [l.nearest(wanted), l.a, l.b, middle(l)] {
                    spots.push((distance(p, wanted), g, p));
                }
            }
            spots.extend(group.contacts.iter().map(|i| self.contacts[*i].at).map(|p| (distance(p, wanted), g, p)));
        }
        spots.sort_by(|a, b| a.0.total_cmp(&b.0));
        spots.into_iter().find(|(_, _, p)| self.is_free(*p, net)).map(|(_, g, p)| (g, p))
    }

    /// The ends of lines where nothing is, and how a label there is turned.
    fn loose_ends(&self, group: &Group) -> Vec<([f64; 2], i32)> {
        let mut out = Vec::new();
        let ends = |p: [f64; 2]| group.lines.iter().filter(|i| self.lines[**i].has(p)).count();
        for l in group.lines.iter().map(|i| &self.lines[*i]) {
            for (p, from) in [(l.a, l.b), (l.b, l.a)] {
                if ends(p) == 1 && !group.contacts.iter().any(|c| same(self.contacts[*c].at, p, NEAR)) {
                    let angle = (p[1] - from[1]).atan2(p[0] - from[0]).to_degrees();
                    out.push((p, ((angle / 90.0).round() as i32).rem_euclid(4) * 90));
                }
            }
        }
        out
    }

    /// The loose end nearest to a label. In Eagle a label stands beside its line; here it is what the
    /// line ends in.
    pub fn end_near(&self, group: &Group, net: usize, label: [f64; 2]) -> Option<([f64; 2], i32)> {
        let mut ends = self.loose_ends(group);
        ends.retain(|(p, _)| self.is_free(*p, net));
        ends.into_iter().min_by(|a, b| distance(a.0, label).total_cmp(&distance(b.0, label)))
    }

    /// A place for a label Eagle does not show, and how it is turned: at a loose end, on the
    /// longest line, or at a pin.
    pub fn new_label(&self, group: &Group, net: usize) -> Option<([f64; 2], i32)> {
        let mut spots = self.loose_ends(group);
        let mut lines: Vec<&Line> = group.lines.iter().map(|i| &self.lines[*i]).collect();
        lines.sort_by(|a, b| b.length().total_cmp(&a.length()));
        let upright = |l: &Line| if (l.a[0] - l.b[0]).abs() < NEAR { 270 } else { 0 };
        spots.extend(lines.iter().map(|l| (middle(l), upright(l))));
        spots.extend(lines.iter().flat_map(|l| [(l.a, upright(l)), (l.b, upright(l))]));
        spots.extend(group.contacts.iter().map(|i| &self.contacts[*i]).map(|c| (c.at, c.out)));
        spots.into_iter().find(|(p, _)| self.is_free(*p, net))
    }
}

/// The middle of a line, on a step of the grid when there is one near.
fn middle(l: &Line) -> [f64; 2] {
    let m = [(l.a[0] + l.b[0]) / 2.0, (l.a[1] + l.b[1]) / 2.0];
    let snapped = [(m[0] / 5.0).round() * 5.0, (m[1] / 5.0).round() * 5.0];
    if l.has(snapped) { snapped } else { l.nearest(m) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(net: usize, a: [f64; 2], b: [f64; 2]) -> Line {
        Line { a, b, net, gone: false }
    }
    fn pin(net: Option<usize>, at: [f64; 2]) -> Contact {
        Contact { at, net, out: 180, names: false }
    }

    #[test]
    fn a_line_that_touches_another_net_goes() {
        let mut w = Wiring {
            lines: vec![line(0, [0.0, 0.0], [100.0, 0.0]), line(1, [50.0, 0.0], [50.0, 40.0]), line(1, [50.0, 40.0], [90.0, 40.0]), line(2, [20.0, -10.0], [20.0, 10.0]), line(3, [0.0, 80.0], [9.0, 80.0])],
            contacts: vec![pin(Some(0), [0.0, 0.0]), pin(Some(1), [90.0, 40.0]), pin(None, [5.0, 80.0])],
        };
        // The end of net 1 is on net 0; net 2 only crosses it; a pin without a net is on net 3.
        assert_eq!(w.separate(), 2);
        assert_eq!(w.lines.iter().map(|l| l.gone).collect::<Vec<_>>(), [false, true, false, false, true]);
    }

    #[test]
    fn a_line_through_a_foreign_pin_goes_and_the_pin_stays() {
        let mut w = Wiring { lines: vec![line(0, [0.0, 0.0], [100.0, 0.0]), line(1, [50.0, 0.0], [50.0, 40.0])], contacts: vec![pin(Some(1), [50.0, 0.0])] };
        assert_eq!(w.separate(), 1);
        assert!(w.lines[0].gone && !w.lines[1].gone);
    }

    #[test]
    fn pieces_of_a_net() {
        let w = Wiring {
            lines: vec![line(0, [0.0, 0.0], [10.0, 0.0]), line(0, [5.0, 0.0], [5.0, 9.0]), line(0, [20.0, 0.0], [30.0, 0.0]), line(1, [0.0, 5.0], [90.0, 5.0])],
            contacts: vec![pin(Some(0), [5.0, 9.0]), pin(Some(0), [40.0, 0.0]), pin(Some(0), [40.0, 0.0]), pin(Some(0), [7.0, 0.0])],
        };
        let g = w.groups(2);
        assert_eq!(g[1].len(), 1);
        let mut found: Vec<(Vec<usize>, Vec<usize>)> = g[0].iter().map(|g| (g.lines.clone(), g.contacts.clone())).collect();
        found.sort();
        assert_eq!(found, [(vec![], vec![1, 2]), (vec![0, 1], vec![0, 3]), (vec![2], vec![])]);
    }

    #[test]
    fn a_label_stays_clear_of_other_nets() {
        let w = Wiring { lines: vec![line(0, [0.0, 0.0], [100.0, 0.0]), line(1, [50.0, -20.0], [50.0, 20.0])], contacts: vec![pin(Some(0), [0.0, 0.0])] };
        let g = w.groups(2);
        assert_eq!(w.label_at(&g[0], 0, [30.0, -4.0]), Some((0, [30.0, 0.0])));
        // Right above the crossing it moves to an end.
        assert_eq!(w.label_at(&g[0], 0, [50.0, -4.0]).unwrap().1[0] % 100.0, 0.0);
        assert_eq!(w.new_label(&g[0][0], 0), Some(([100.0, 0.0], 0)));
        assert_eq!(w.new_label(&g[1][0], 1), Some(([50.0, -20.0], 270)));
    }
}
