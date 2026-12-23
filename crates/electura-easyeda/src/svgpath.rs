//! A small SVG path-data reader, enough for the paths EasyEDA stores in symbols and footprints.
//!
//! Supported commands, absolute and relative: `M L H V Z A C S Q T`. The result is either a list of
//! [`Piece`]s that keeps circular arcs as arcs ([`pieces`]) or plain polylines ([`flatten`]).
//!
//! Coordinates are returned untouched (the caller translates and scales them). Angles follow the
//! Electura / HTML canvas convention: degrees from the +x axis toward +y, which is clockwise on
//! screen because y points down. That is also the convention of the SVG arc parameterisation, so a
//! path with `sweep-flag = 1` runs in the direction of increasing angle.

use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Line { to: [f64; 2] },
    Arc { rx: f64, ry: f64, rot: f64, large: bool, sweep: bool, to: [f64; 2] },
    Cubic { c1: [f64; 2], c2: [f64; 2], to: [f64; 2] },
    Quad { c: [f64; 2], to: [f64; 2] },
}

impl Seg {
    fn to(&self) -> [f64; 2] {
        match self {
            Seg::Line { to } | Seg::Arc { to, .. } | Seg::Cubic { to, .. } | Seg::Quad { to, .. } => *to,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubPath {
    pub start: [f64; 2],
    pub segs: Vec<Seg>,
    pub closed: bool,
}

/// A drawable piece of a path.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Poly { pts: Vec<[f64; 2]>, closed: bool },
    /// Circular arc drawn from `a1` to `a2` (degrees) with increasing angle; `0 <= a1 < 360`,
    /// `a1 < a2 <= a1 + 360`.
    Arc { cx: f64, cy: f64, r: f64, a1: f64, a2: f64 },
    Circle { cx: f64, cy: f64, r: f64 },
}

// ---------------------------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------------------------

struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn skip_sep(&mut self) {
        while self.i < self.s.len() && (self.s[self.i].is_ascii_whitespace() || self.s[self.i] == b',') {
            self.i += 1;
        }
    }

    fn peek_command(&mut self) -> Option<u8> {
        self.skip_sep();
        let c = *self.s.get(self.i)?;
        if c.is_ascii_alphabetic() && c != b'e' && c != b'E' {
            Some(c)
        } else {
            None
        }
    }

    fn at_number(&mut self) -> bool {
        self.skip_sep();
        matches!(self.s.get(self.i), Some(c) if c.is_ascii_digit() || *c == b'-' || *c == b'+' || *c == b'.')
    }

    fn number(&mut self) -> Result<f64, String> {
        self.skip_sep();
        let start = self.i;
        if matches!(self.s.get(self.i), Some(b'-') | Some(b'+')) {
            self.i += 1;
        }
        let mut digits = 0;
        while matches!(self.s.get(self.i), Some(c) if c.is_ascii_digit()) {
            self.i += 1;
            digits += 1;
        }
        if self.s.get(self.i) == Some(&b'.') {
            self.i += 1;
            while matches!(self.s.get(self.i), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            return Err(format!("expected a number at offset {start}"));
        }
        if matches!(self.s.get(self.i), Some(b'e') | Some(b'E')) {
            let save = self.i;
            self.i += 1;
            if matches!(self.s.get(self.i), Some(b'-') | Some(b'+')) {
                self.i += 1;
            }
            let mut exp_digits = 0;
            while matches!(self.s.get(self.i), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
                exp_digits += 1;
            }
            if exp_digits == 0 {
                self.i = save;
            }
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).map_err(|e| e.to_string())?;
        let v: f64 = text.parse().map_err(|_| format!("bad number `{text}`"))?;
        if v.is_finite() {
            Ok(v)
        } else {
            Err(format!("number out of range `{text}`"))
        }
    }

    /// An arc flag: a single `0` or `1`, which may be glued to the next number.
    fn flag(&mut self) -> Result<bool, String> {
        self.skip_sep();
        match self.s.get(self.i) {
            Some(b'0') => {
                self.i += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.i += 1;
                Ok(true)
            }
            _ => Err(format!("expected an arc flag at offset {}", self.i)),
        }
    }
}

/// Parse SVG path data into sub-paths with absolute coordinates.
pub fn parse(d: &str) -> Result<Vec<SubPath>, String> {
    let mut c = Cursor { s: d.as_bytes(), i: 0 };
    let mut out: Vec<SubPath> = Vec::new();
    let mut cur = [0.0, 0.0];
    let mut start = [0.0, 0.0];
    let mut open = false; // is the last sub-path in `out` still being built?
    let mut last_ctrl: Option<([f64; 2], u8)> = None; // previous control point, for S and T
    let mut cmd: u8 = 0;

    loop {
        if let Some(k) = c.peek_command() {
            c.i += 1;
            cmd = k;
            if k == b'Z' || k == b'z' {
                if open {
                    if let Some(sp) = out.last_mut() {
                        sp.closed = true;
                    }
                }
                cur = start;
                open = false;
                last_ctrl = None;
                continue;
            }
        } else if !c.at_number() {
            c.skip_sep();
            if c.i >= c.s.len() {
                break;
            }
            return Err(format!("unexpected character at offset {} in path", c.i));
        } else if cmd == 0 {
            return Err("path data must start with a command".into());
        } else if cmd == b'Z' || cmd == b'z' {
            return Err("numbers after a close-path command".into());
        }

        let rel = cmd.is_ascii_lowercase();
        let base = if rel { cur } else { [0.0, 0.0] };
        let upper = cmd.to_ascii_uppercase();

        if upper == b'M' {
            let p = [base[0] + c.number()?, base[1] + c.number()?];
            out.push(SubPath { start: p, segs: Vec::new(), closed: false });
            cur = p;
            start = p;
            open = true;
            last_ctrl = None;
            // Further coordinate pairs after a moveto are implicit linetos.
            cmd = if rel { b'l' } else { b'L' };
            continue;
        }

        if !open {
            // Drawing after `Z` (or without a leading `M`) starts a new sub-path at the current point.
            out.push(SubPath { start: cur, segs: Vec::new(), closed: false });
            start = cur;
            open = true;
        }
        let mut ctrl = None;
        let seg = match upper {
            b'L' => Seg::Line { to: [base[0] + c.number()?, base[1] + c.number()?] },
            b'H' => Seg::Line { to: [base[0] + c.number()?, cur[1]] },
            b'V' => Seg::Line { to: [cur[0], base[1] + c.number()?] },
            b'A' => {
                let rx = c.number()?.abs();
                let ry = c.number()?.abs();
                let rot = c.number()?;
                let large = c.flag()?;
                let sweep = c.flag()?;
                let to = [base[0] + c.number()?, base[1] + c.number()?];
                Seg::Arc { rx, ry, rot, large, sweep, to }
            }
            b'C' => {
                let c1 = [base[0] + c.number()?, base[1] + c.number()?];
                let c2 = [base[0] + c.number()?, base[1] + c.number()?];
                let to = [base[0] + c.number()?, base[1] + c.number()?];
                ctrl = Some((c2, b'C'));
                Seg::Cubic { c1, c2, to }
            }
            b'S' => {
                let c1 = match last_ctrl {
                    Some((p, b'C')) => [2.0 * cur[0] - p[0], 2.0 * cur[1] - p[1]],
                    _ => cur,
                };
                let c2 = [base[0] + c.number()?, base[1] + c.number()?];
                let to = [base[0] + c.number()?, base[1] + c.number()?];
                ctrl = Some((c2, b'C'));
                Seg::Cubic { c1, c2, to }
            }
            b'Q' => {
                let q = [base[0] + c.number()?, base[1] + c.number()?];
                let to = [base[0] + c.number()?, base[1] + c.number()?];
                ctrl = Some((q, b'Q'));
                Seg::Quad { c: q, to }
            }
            b'T' => {
                let q = match last_ctrl {
                    Some((p, b'Q')) => [2.0 * cur[0] - p[0], 2.0 * cur[1] - p[1]],
                    _ => cur,
                };
                let to = [base[0] + c.number()?, base[1] + c.number()?];
                ctrl = Some((q, b'Q'));
                Seg::Quad { c: q, to }
            }
            other => return Err(format!("unsupported path command `{}`", other as char)),
        };
        cur = seg.to();
        last_ctrl = ctrl;
        if let Some(sp) = out.last_mut() {
            sp.segs.push(seg);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Arc geometry
// ---------------------------------------------------------------------------------------------

/// Centre form of an SVG elliptical arc. Angles are in radians; `dtheta > 0` means increasing
/// angle (sweep flag set).
#[derive(Clone, Copy, Debug)]
pub struct ArcCenter {
    pub cx: f64,
    pub cy: f64,
    pub rx: f64,
    pub ry: f64,
    /// Rotation of the ellipse x axis, radians.
    pub phi: f64,
    pub theta1: f64,
    pub dtheta: f64,
}

impl ArcCenter {
    pub fn point(&self, theta: f64) -> [f64; 2] {
        let (sp, cp) = self.phi.sin_cos();
        let (st, ct) = theta.sin_cos();
        [
            self.cx + cp * self.rx * ct - sp * self.ry * st,
            self.cy + sp * self.rx * ct + cp * self.ry * st,
        ]
    }

    pub fn is_circular(&self) -> bool {
        (self.rx - self.ry).abs() <= 1e-6 * self.rx.max(self.ry).max(1.0)
    }
}

const COINCIDENT: f64 = 1e-9;

/// Convert the end-point form of an arc to its centre form (SVG implementation notes, F.6.5).
/// Returns `None` when the arc degenerates to a straight line (a zero radius) or to nothing
/// (identical end points).
pub fn arc_center(p0: [f64; 2], rx: f64, ry: f64, rot_deg: f64, large: bool, sweep: bool, p1: [f64; 2]) -> Option<ArcCenter> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-12 || ry < 1e-12 {
        return None;
    }
    if (p0[0] - p1[0]).abs() < COINCIDENT && (p0[1] - p1[1]).abs() < COINCIDENT {
        return None;
    }
    let phi = rot_deg.to_radians();
    let (sp, cp) = phi.sin_cos();
    let dx = (p0[0] - p1[0]) / 2.0;
    let dy = (p0[1] - p1[1]) / 2.0;
    let x1 = cp * dx + sp * dy;
    let y1 = -sp * dx + cp * dy;
    // Scale the radii up when they are too small to span the end points.
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut coef = if den.abs() < 1e-300 { 0.0 } else { (num / den).max(0.0).sqrt() };
    if large == sweep {
        coef = -coef;
    }
    let cxp = coef * rx * y1 / ry;
    let cyp = -coef * ry * x1 / rx;
    let cx = cp * cxp - sp * cyp + (p0[0] + p1[0]) / 2.0;
    let cy = sp * cxp + cp * cyp + (p0[1] + p1[1]) / 2.0;
    let theta1 = ((y1 - cyp) / ry).atan2((x1 - cxp) / rx);
    let theta2 = ((-y1 - cyp) / ry).atan2((-x1 - cxp) / rx);
    let mut dtheta = theta2 - theta1;
    if sweep && dtheta < 0.0 {
        dtheta += 2.0 * PI;
    } else if !sweep && dtheta > 0.0 {
        dtheta -= 2.0 * PI;
    }
    Some(ArcCenter { cx, cy, rx, ry, phi, theta1, dtheta })
}

/// What an `A` segment turns into.
enum ArcKind {
    Arc(ArcCenter),
    /// `M x y A r r 0 1 1 x y`: start and end coincide. SVG renders nothing for this, but the
    /// EasyEDA library uses it for small full circles (relay contacts). The centre is not encoded;
    /// the observed convention is that the start point is the top of the circle.
    FullCircle { cx: f64, cy: f64, r: f64 },
    Line,
    Nothing,
}

fn classify_arc(from: [f64; 2], seg: &Seg) -> ArcKind {
    let Seg::Arc { rx, ry, rot, large, sweep, to } = seg else {
        return ArcKind::Line;
    };
    if rx.abs() < 1e-12 || ry.abs() < 1e-12 {
        return ArcKind::Line;
    }
    if (from[0] - to[0]).abs() < COINCIDENT && (from[1] - to[1]).abs() < COINCIDENT {
        if *large {
            return ArcKind::FullCircle { cx: from[0], cy: from[1] + ry.abs(), r: rx.abs().max(ry.abs()) };
        }
        return ArcKind::Nothing;
    }
    match arc_center(from, *rx, *ry, *rot, *large, *sweep, *to) {
        Some(a) => ArcKind::Arc(a),
        None => ArcKind::Line,
    }
}

fn arc_steps(dtheta: f64) -> usize {
    ((dtheta.abs() / (PI / 18.0)).ceil() as usize).clamp(2, 72)
}

fn push_pt(pts: &mut Vec<[f64; 2]>, p: [f64; 2]) {
    if let Some(last) = pts.last() {
        if (last[0] - p[0]).abs() < 1e-9 && (last[1] - p[1]).abs() < 1e-9 {
            return;
        }
    }
    pts.push(p);
}

fn flatten_seg(from: [f64; 2], seg: &Seg, pts: &mut Vec<[f64; 2]>) {
    match seg {
        Seg::Line { to } => push_pt(pts, *to),
        Seg::Arc { to, .. } => match classify_arc(from, seg) {
            ArcKind::Arc(a) => {
                let n = arc_steps(a.dtheta);
                for i in 1..n {
                    push_pt(pts, a.point(a.theta1 + a.dtheta * i as f64 / n as f64));
                }
                push_pt(pts, *to);
            }
            ArcKind::FullCircle { cx, cy, r } => {
                for i in 1..36 {
                    let t = -PI / 2.0 + 2.0 * PI * i as f64 / 36.0;
                    push_pt(pts, [cx + r * t.cos(), cy + r * t.sin()]);
                }
                push_pt(pts, *to);
            }
            ArcKind::Line => push_pt(pts, *to),
            ArcKind::Nothing => {}
        },
        Seg::Cubic { c1, c2, to } => {
            const N: usize = 12;
            for i in 1..=N {
                let t = i as f64 / N as f64;
                let u = 1.0 - t;
                let b = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                push_pt(
                    pts,
                    [
                        b[0] * from[0] + b[1] * c1[0] + b[2] * c2[0] + b[3] * to[0],
                        b[0] * from[1] + b[1] * c1[1] + b[2] * c2[1] + b[3] * to[1],
                    ],
                );
            }
        }
        Seg::Quad { c, to } => {
            const N: usize = 8;
            for i in 1..=N {
                let t = i as f64 / N as f64;
                let u = 1.0 - t;
                push_pt(
                    pts,
                    [
                        u * u * from[0] + 2.0 * u * t * c[0] + t * t * to[0],
                        u * u * from[1] + 2.0 * u * t * c[1] + t * t * to[1],
                    ],
                );
            }
        }
    }
}

/// Turn every sub-path into one polyline, approximating arcs and curves. A closed sub-path does
/// not repeat its first point.
pub fn flatten(subs: &[SubPath]) -> Vec<(Vec<[f64; 2]>, bool)> {
    let mut out = Vec::new();
    for sp in subs {
        let mut pts = vec![sp.start];
        let mut cur = sp.start;
        for seg in &sp.segs {
            flatten_seg(cur, seg, &mut pts);
            cur = seg.to();
        }
        if sp.closed && pts.len() > 1 {
            let (first, last) = (pts[0], pts[pts.len() - 1]);
            if (first[0] - last[0]).abs() < 1e-9 && (first[1] - last[1]).abs() < 1e-9 {
                pts.pop();
            }
        }
        if pts.len() >= 2 {
            out.push((pts, sp.closed));
        }
    }
    out
}

fn arc_piece(a: &ArcCenter) -> Piece {
    let (lo, span) = if a.dtheta >= 0.0 { (a.theta1, a.dtheta) } else { (a.theta1 + a.dtheta, -a.dtheta) };
    let a1 = lo.to_degrees().rem_euclid(360.0);
    Piece::Arc { cx: a.cx, cy: a.cy, r: (a.rx + a.ry) / 2.0, a1, a2: a1 + span.to_degrees() }
}

/// Is this sub-path a full circle drawn with circular arcs around one centre?
fn full_circle(sp: &SubPath) -> Option<Piece> {
    if sp.segs.is_empty() {
        return None;
    }
    let mut cur = sp.start;
    let mut first: Option<ArcCenter> = None;
    let mut total = 0.0;
    for seg in &sp.segs {
        let ArcKind::Arc(a) = classify_arc(cur, seg) else {
            return None;
        };
        if !a.is_circular() {
            return None;
        }
        if let Some(f) = first {
            let tol = 1e-3 * f.rx.max(1.0);
            if (f.cx - a.cx).abs() > tol || (f.cy - a.cy).abs() > tol || (f.rx - a.rx).abs() > tol {
                return None;
            }
        } else {
            first = Some(a);
        }
        total += a.dtheta;
        cur = seg.to();
    }
    let f = first?;
    let back_at_start = (cur[0] - sp.start[0]).abs() < 1e-6 * f.rx.max(1.0) && (cur[1] - sp.start[1]).abs() < 1e-6 * f.rx.max(1.0);
    if back_at_start && (total.abs() - 2.0 * PI).abs() < 1e-3 {
        Some(Piece::Circle { cx: f.cx, cy: f.cy, r: f.rx })
    } else {
        None
    }
}

/// Turn sub-paths into drawable pieces, keeping circular arcs as arcs. Use this for stroked,
/// unfilled paths; use [`flatten`] when a single closed outline is needed (fills).
pub fn pieces(subs: &[SubPath]) -> Vec<Piece> {
    let mut out = Vec::new();
    for sp in subs {
        if let Some(c) = full_circle(sp) {
            out.push(c);
            continue;
        }
        let has_arc = sp.segs.iter().any(|s| matches!(s, Seg::Arc { .. }));
        if !has_arc {
            out.extend(flatten(std::slice::from_ref(sp)).into_iter().map(|(pts, closed)| Piece::Poly { pts, closed }));
            continue;
        }
        let mut run = vec![sp.start];
        let mut cur = sp.start;
        let flush = |run: &mut Vec<[f64; 2]>, out: &mut Vec<Piece>, restart: [f64; 2]| {
            if run.len() >= 2 {
                out.push(Piece::Poly { pts: std::mem::take(run), closed: false });
            }
            run.clear();
            run.push(restart);
        };
        for seg in &sp.segs {
            match classify_arc(cur, seg) {
                ArcKind::Arc(a) if matches!(seg, Seg::Arc { .. }) && a.is_circular() => {
                    flush(&mut run, &mut out, seg.to());
                    out.push(arc_piece(&a));
                }
                ArcKind::FullCircle { cx, cy, r } if matches!(seg, Seg::Arc { .. }) => {
                    flush(&mut run, &mut out, seg.to());
                    out.push(Piece::Circle { cx, cy, r });
                }
                _ => flatten_seg(cur, seg, &mut run),
            }
            cur = seg.to();
        }
        if sp.closed {
            push_pt(&mut run, sp.start);
        }
        if run.len() >= 2 {
            out.push(Piece::Poly { pts: run, closed: false });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn parses_compact_relative_pin_path() {
        let p = parse("M355,270h10").unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].start, [355.0, 270.0]);
        assert_eq!(p[0].segs, vec![Seg::Line { to: [365.0, 270.0] }]);
        let p = parse("M 370 290 v -20").unwrap();
        assert_eq!(p[0].segs, vec![Seg::Line { to: [370.0, 270.0] }]);
    }

    #[test]
    fn parses_lines_absolute_and_relative() {
        let p = parse("M 0 0 L 10 0 l 0 10 H 0 v-5 h2.5.5 Z").unwrap();
        assert_eq!(p.len(), 1);
        assert!(p[0].closed);
        let pts = &flatten(&p)[0].0;
        assert_eq!(pts, &vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 5.0], [2.5, 5.0], [3.0, 5.0]]);
    }

    #[test]
    fn implicit_lineto_after_moveto_and_two_subpaths() {
        let p = parse("M0 0 10 0 10 10z m 20 0 l5,0").unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].segs.len(), 2);
        assert!(p[0].closed);
        // After Z the current point is the start of the first sub-path.
        assert_eq!(p[1].start, [20.0, 0.0]);
        assert_eq!(p[1].segs, vec![Seg::Line { to: [25.0, 0.0] }]);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("10 10").is_err());
        assert!(parse("M 0 0 X 5").is_err());
        assert!(parse("M 0 0 L 5").is_err());
        assert!(parse("").unwrap().is_empty());
    }

    #[test]
    fn arc_flags_may_be_glued() {
        let p = parse("M0,0A5,5 0 0110,0").unwrap();
        assert_eq!(p[0].segs, vec![Seg::Arc { rx: 5.0, ry: 5.0, rot: 0.0, large: false, sweep: true, to: [10.0, 0.0] }]);
    }

    #[test]
    fn sweep_one_is_increasing_angle() {
        // From the left of a circle around (5,0) to its right with sweep=1: with y down that
        // passes over the top (y < 0), i.e. angles 180 -> 270 -> 360.
        let p = parse("M 0 0 A 5 5 0 0 1 10 0").unwrap();
        match &pieces(&p)[0] {
            Piece::Arc { cx, cy, r, a1, a2 } => {
                assert!(close(*cx, 5.0) && close(*cy, 0.0) && close(*r, 5.0));
                assert!(close(*a1, 180.0) && close(*a2, 360.0), "{a1} {a2}");
            }
            other => panic!("{other:?}"),
        }
        let mid = &flatten(&p)[0].0;
        let m = mid[mid.len() / 2];
        assert!(m[1] < -4.9, "midpoint {m:?} should be above the chord");
    }

    #[test]
    fn sweep_zero_is_decreasing_angle() {
        // Same end points with sweep=0 pass below (y > 0): angles 180 -> 90 -> 0, stored 0..180.
        let p = parse("M 0 0 A 5 5 0 0 0 10 0").unwrap();
        match &pieces(&p)[0] {
            Piece::Arc { a1, a2, .. } => assert!(close(*a1, 0.0) && close(*a2, 180.0), "{a1} {a2}"),
            other => panic!("{other:?}"),
        }
        let mid = &flatten(&p)[0].0;
        assert!(mid[mid.len() / 2][1] > 4.9);
    }

    #[test]
    fn large_arc_flag_picks_the_long_way() {
        let p = parse("M 0 0 A 10 10 0 1 1 10 10").unwrap();
        match &pieces(&p)[0] {
            Piece::Arc { cx, cy, a1, a2, .. } => {
                assert!(close(*cx, 10.0) && close(*cy, 0.0), "{cx} {cy}");
                assert!(close(*a2 - *a1, 270.0));
                assert!(close(*a1, 180.0));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn radii_too_small_are_scaled_up() {
        let a = arc_center([0.0, 0.0], 1.0, 1.0, 0.0, false, true, [10.0, 0.0]).unwrap();
        assert!(close(a.rx, 5.0) && close(a.cx, 5.0) && close(a.cy, 0.0));
    }

    #[test]
    fn two_half_arcs_make_a_circle() {
        let p = parse("M 387.5984 300 A 12.4016 12.4016 0 1 1 412.4016 300 A 12.4016 12.4016 0 1 1 387.5984 300 Z").unwrap();
        match &pieces(&p)[..] {
            [Piece::Circle { cx, cy, r }] => assert!(close(*cx, 400.0) && close(*cy, 300.0) && close(*r, 12.4016)),
            other => panic!("{other:?}"),
        }
        let f = flatten(&p);
        assert!(f[0].1);
        assert!(f[0].0.len() > 30);
    }

    #[test]
    fn coincident_end_points_with_large_flag_are_a_circle_below_the_start() {
        let p = parse("M 17 59 A 1 1 0 1 1 17 59").unwrap();
        assert_eq!(pieces(&p), vec![Piece::Circle { cx: 17.0, cy: 60.0, r: 1.0 }]);
    }

    #[test]
    fn elliptical_arcs_become_polylines() {
        let p = parse("M20.222 -7.667 A9,10 0 0 0 19.747,7.193").unwrap();
        match &pieces(&p)[..] {
            [Piece::Poly { pts, closed: false }] => {
                assert!(pts.len() > 4);
                assert!(close(pts[0][0], 20.222) && close(pts[pts.len() - 1][1], 7.193));
                // sweep=0 from top to bottom bulges to the left of the chord.
                assert!(pts.iter().all(|p| p[0] <= 20.3));
                assert!(pts[pts.len() / 2][0] < 19.0);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn curves_are_flattened_through_their_end_points() {
        let p = parse("M0 0 C 0 10 10 10 10 0 S 20 -10 20 0 Q 25 5 30 0 T 40 0").unwrap();
        let pts = &flatten(&p)[0].0;
        assert_eq!(pts[0], [0.0, 0.0]);
        assert!(pts.contains(&[10.0, 0.0]) && pts.contains(&[20.0, 0.0]) && pts.contains(&[30.0, 0.0]));
        assert_eq!(pts[pts.len() - 1], [40.0, 0.0]);
        // The reflected control point of `T` mirrors (25,5) to (35,-5): the last curve bends up.
        assert!(pts.iter().any(|p| p[0] > 30.0 && p[1] < -1.0));
    }

    #[test]
    fn mixed_path_keeps_lines_and_arcs_apart() {
        let p = parse("M 0 0 L 10 0 A 5 5 0 0 1 10 10 L 0 10 Z").unwrap();
        let ps = pieces(&p);
        assert_eq!(ps.len(), 3);
        assert!(matches!(&ps[0], Piece::Poly { pts, .. } if pts.len() == 2));
        assert!(matches!(&ps[1], Piece::Arc { a1, a2, .. } if close(*a1, 270.0) && close(*a2, 450.0)));
        assert!(matches!(&ps[2], Piece::Poly { pts, closed: false } if pts == &vec![[10.0, 10.0], [0.0, 10.0], [0.0, 0.0]]));
    }
}
