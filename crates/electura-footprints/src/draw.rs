//! The footprint builder the package generators draw with: pads, the fabrication outline, a
//! silkscreen outline that keeps clear of the pads, the pin-1 mark and the courtyard.

use electura_core::{BoardSide, Fill, Footprint, FootprintGraphic, Graphic, Pad, PadKind, PadShape, Paste};

/// Distance of the silkscreen outline from the body outline.
const SILK_OFFSET: f64 = 0.11;
/// Clearance kept between silkscreen and copper.
const SILK_CLEARANCE: f64 = 0.2;
/// Silkscreen segments shorter than this are left out.
const SILK_MIN: f64 = 0.3;
/// Radius of the pin-1 dot.
const DOT_R: f64 = 0.15;

/// Round to 0.1 µm and normalise `-0.0`.
pub(crate) fn r4(v: f64) -> f64 {
    let r = (v * 10_000.0).round() / 10_000.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// A number as it is written in descriptions: at most three decimals, no trailing zeros.
pub(crate) fn num(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// An axis-aligned box `(x0, y0, x1, y1)`.
pub(crate) type Bx = (f64, f64, f64, f64);

fn grow(b: Bx, x0: f64, y0: f64, x1: f64, y1: f64) -> Bx {
    (b.0.min(x0), b.1.min(y0), b.2.max(x1), b.3.max(y1))
}

const EMPTY: Bx = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);

/// Footprint under construction.
#[derive(Default)]
pub(crate) struct B {
    pub pads: Vec<Pad>,
    pub graphics: Vec<FootprintGraphic>,
    pub description: String,
}

impl B {
    pub fn new(description: impl Into<String>) -> B {
        B { description: description.into(), ..Default::default() }
    }

    // ---- pads -------------------------------------------------------------------------------

    fn push(&mut self, number: impl ToString, shape: PadShape, kind: PadKind, at: (f64, f64), size: (f64, f64), drill: Option<f64>) {
        let radius = (shape == PadShape::RoundRect).then(|| r4((0.25 / size.0.min(size.1)).min(0.25)));
        self.pads.push(Pad {
            number: number.to_string(),
            shape,
            kind,
            x: r4(at.0),
            y: r4(at.1),
            w: r4(size.0),
            h: r4(size.1),
            rot: 0.0,
            drill: drill.map(r4),
            slot: None,
            radius,
            side: BoardSide::Top,
            ..Default::default()
        });
    }

    /// Surface-mount pad with rounded corners (radius 25 % of the short side, at most 0.25 mm).
    pub fn smd(&mut self, number: impl ToString, x: f64, y: f64, w: f64, h: f64) {
        self.push(number, PadShape::RoundRect, PadKind::Smd, (x, y), (w, h), None);
    }

    /// Surface-mount pad with square corners.
    pub fn smd_rect(&mut self, number: impl ToString, x: f64, y: f64, w: f64, h: f64) {
        self.push(number, PadShape::Rect, PadKind::Smd, (x, y), (w, h), None);
    }

    /// Split the paste of the last pad, the thermal pad under a chip, into windows of about 1.5 mm
    /// that together cover 65 % of it, so that the part does not float on the solder.
    pub fn paste_windows(&mut self) {
        if let Some(p) = self.pads.last_mut() {
            let count = |v: f64| (v / 1.5).ceil().max(1.0) as u32;
            p.paste = Some(Paste { coverage: 0.65, cols: count(p.w), rows: count(p.h) });
        }
    }

    /// Free-form surface-mount pad at `(x, y)`; the outline is relative to that point.
    pub fn smd_polygon(&mut self, number: impl ToString, x: f64, y: f64, outline: &[(f64, f64)]) {
        self.push(number, PadShape::Polygon, PadKind::Smd, (x, y), (0.0, 0.0), None);
        if let Some(p) = self.pads.last_mut() {
            p.polygons.push(outline.iter().map(|q| [r4(q.0), r4(q.1)]).collect());
            p.fit_polygons();
            (p.w, p.h) = (r4(p.w), r4(p.h));
        }
    }

    /// Round surface-mount pad.
    pub fn smd_round(&mut self, number: impl ToString, x: f64, y: f64, d: f64) {
        self.push(number, PadShape::Round, PadKind::Smd, (x, y), (d, d), None);
    }

    /// Plated through-hole pad: round when `w == h`, oval otherwise; `square` makes it
    /// rectangular (the pin-1 pad).
    #[allow(clippy::too_many_arguments)]
    pub fn tht(&mut self, number: impl ToString, x: f64, y: f64, w: f64, h: f64, drill: f64, square: bool) {
        let shape = if square {
            PadShape::Rect
        } else if (w - h).abs() < 1e-9 {
            PadShape::Round
        } else {
            PadShape::Oval
        };
        self.push(number, shape, PadKind::Through, (x, y), (w, h), Some(drill));
    }

    /// A row of through-hole pads numbered `first`, `first + 1`, ... starting at `(x, y)` and
    /// stepping by `(dx, dy)`; pad `1` is square.
    #[allow(clippy::too_many_arguments)]
    pub fn tht_row(&mut self, first: usize, count: usize, x: f64, y: f64, dx: f64, dy: f64, w: f64, h: f64, drill: f64) {
        for i in 0..count {
            let n = first + i;
            self.tht(n, x + dx * i as f64, y + dy * i as f64, w, h, drill, n == 1);
        }
    }

    /// Oval through-hole pad with a slotted hole `drill` wide and `slot` long, along the longer
    /// side of the pad.
    #[allow(clippy::too_many_arguments)]
    pub fn tht_slot(&mut self, number: impl ToString, x: f64, y: f64, w: f64, h: f64, drill: f64, slot: f64) {
        self.push(number, PadShape::Oval, PadKind::Through, (x, y), (w, h), Some(drill));
        if let Some(p) = self.pads.last_mut() {
            p.slot = Some(r4(slot));
        }
    }

    /// Non-plated hole (no pad number).
    pub fn npth(&mut self, x: f64, y: f64, d: f64) {
        self.push("", PadShape::Round, PadKind::Npth, (x, y), (d, d), Some(d));
    }

    // ---- drawing ----------------------------------------------------------------------------

    fn add(&mut self, layer: &str, shape: Graphic) {
        self.graphics.push(FootprintGraphic::new(layer, shape));
    }

    pub fn line(&mut self, layer: &str, pts: &[(f64, f64)], closed: bool) {
        let pts = pts.iter().map(|p| [r4(p.0), r4(p.1)]).collect();
        self.add(layer, Graphic::Line { pts, closed, fill: Fill::None, unit: 0 });
    }

    pub fn rect(&mut self, layer: &str, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.add(layer, Graphic::Rect { x: r4(x0.min(x1)), y: r4(y0.min(y1)), w: r4((x1 - x0).abs()), h: r4((y1 - y0).abs()), fill: Fill::None, unit: 0 });
    }

    pub fn circle(&mut self, layer: &str, cx: f64, cy: f64, r: f64) {
        self.add(layer, Graphic::Circle { cx: r4(cx), cy: r4(cy), r: r4(r), fill: Fill::None, unit: 0 });
    }

    /// Rectangular body outline on the fabrication layer.
    pub fn fab_box(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect("fab", x0, y0, x1, y1);
    }

    /// Body outline of an IC on the fabrication layer: a rectangle with the pin-1 corner
    /// (top left) cut off.
    pub fn fab_ic(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let c = ((x1 - x0).min(y1 - y0) / 4.0).min(1.0);
        self.line("fab", &[(x0 + c, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0 + c)], true);
    }

    /// Body with silkscreen: the fabrication outline plus a silkscreen outline around it.
    pub fn body(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.fab_box(x0, y0, x1, y1);
        self.silk_box(x0, y0, x1, y1);
    }

    /// IC body (pin-1 corner cut off) with silkscreen.
    pub fn body_ic(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.fab_ic(x0, y0, x1, y1);
        self.silk_box(x0, y0, x1, y1);
    }

    /// Round body with silkscreen (radial capacitors, LEDs).
    pub fn body_round(&mut self, cx: f64, cy: f64, r: f64) {
        self.circle("fab", cx, cy, r);
        let rs = r + SILK_OFFSET;
        // The silkscreen circle is only drawn when no pad reaches it.
        let clear = self.pads.iter().all(|p| {
            let reach = (p.x - cx).hypot(p.y - cy) + p.w.hypot(p.h) / 2.0;
            reach + SILK_CLEARANCE < rs
        });
        if clear {
            self.circle("silk", cx, cy, rs);
        }
    }

    /// Copper boxes of all pads, grown by `margin`.
    fn pad_boxes(&self, margin: f64) -> Vec<Bx> {
        self.pads.iter().map(Pad::extent).map(|e| (e[0] - margin, e[1] - margin, e[2] + margin, e[3] + margin)).collect()
    }

    /// Silkscreen segment from `a` to `b` (axis-aligned), cut where it would run over a pad.
    pub fn silk_seg(&mut self, a: (f64, f64), b: (f64, f64)) {
        let horizontal = (a.1 - b.1).abs() < 1e-9;
        let (fixed, lo, hi) = if horizontal { (a.1, a.0.min(b.0), a.0.max(b.0)) } else { (a.0, a.1.min(b.1), a.1.max(b.1)) };
        let mut blocked: Vec<(f64, f64)> = self
            .pad_boxes(SILK_CLEARANCE)
            .into_iter()
            .filter_map(|bx| {
                let (c0, c1, s0, s1) = if horizontal { (bx.1, bx.3, bx.0, bx.2) } else { (bx.0, bx.2, bx.1, bx.3) };
                (fixed > c0 && fixed < c1 && s1 > lo && s0 < hi).then_some((s0, s1))
            })
            .collect();
        blocked.sort_by(|p, q| p.0.total_cmp(&q.0));
        let mut at = lo;
        let mut free: Vec<(f64, f64)> = Vec::new();
        for (s0, s1) in blocked {
            if s0 > at {
                free.push((at, s0));
            }
            at = at.max(s1);
        }
        if at < hi {
            free.push((at, hi));
        }
        for (s0, s1) in free {
            if s1 - s0 >= SILK_MIN {
                if horizontal {
                    self.line("silk", &[(s0, fixed), (s1, fixed)], false);
                } else {
                    self.line("silk", &[(fixed, s0), (fixed, s1)], false);
                }
            }
        }
    }

    /// Silkscreen outline just outside the body `x0..x1`, `y0..y1`, interrupted at the pads.
    pub fn silk_box(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let (x0, y0, x1, y1) = (x0 - SILK_OFFSET, y0 - SILK_OFFSET, x1 + SILK_OFFSET, y1 + SILK_OFFSET);
        self.silk_seg((x0, y0), (x1, y0));
        self.silk_seg((x0, y1), (x1, y1));
        self.silk_seg((x0, y0), (x0, y1));
        self.silk_seg((x1, y0), (x1, y1));
    }

    /// Extent of pads and/or the drawings on a layer.
    fn extent(&self, pads: bool, layer: Option<&str>) -> Bx {
        let mut b = EMPTY;
        if pads {
            for bx in self.pad_boxes(0.0) {
                b = grow(b, bx.0, bx.1, bx.2, bx.3);
            }
        }
        for g in self.graphics.iter().filter(|g| Some(g.layer.as_str()) == layer) {
            match &g.shape {
                Graphic::Line { pts, .. } => {
                    for p in pts {
                        b = grow(b, p[0], p[1], p[0], p[1]);
                    }
                }
                Graphic::Rect { x, y, w, h, .. } => b = grow(b, *x, *y, x + w, y + h),
                Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => b = grow(b, cx - r, cy - r, cx + r, cy + r),
                Graphic::Text { .. } => {}
            }
        }
        b
    }

    /// The silkscreen pin-1 dot: next to pad 1 (the first pad), outside the body and clear of
    /// all pads.
    pub fn pin1(&mut self) {
        let Some(p) = self.pads.iter().find(|p| p.number == "1").or(self.pads.first()).cloned() else { return };
        let fab = self.extent(false, Some("fab"));
        let has_fab = fab.0 < fab.2;
        let step = SILK_CLEARANCE + DOT_R + 0.05;
        let in_x = has_fab && p.x > fab.0 && p.x < fab.2;
        let in_y = has_fab && p.y > fab.1 && p.y < fab.3;
        let up = if in_x { (p.y - p.h / 2.0).min(fab.1) } else { p.y - p.h / 2.0 } - step;
        let down = if in_x { (p.y + p.h / 2.0).max(fab.3) } else { p.y + p.h / 2.0 } + step;
        let left = if in_y { (p.x - p.w / 2.0).min(fab.0) } else { p.x - p.w / 2.0 } - step;
        let right = if in_y { (p.x + p.w / 2.0).max(fab.2) } else { p.x + p.w / 2.0 } + step;
        let mid = if has_fab { ((fab.0 + fab.2) / 2.0, (fab.1 + fab.3) / 2.0) } else { (p.x, p.y + 1.0) };
        // Prefer the side facing away from the body centre.
        let mut candidates = if p.y <= mid.1 { vec![(p.x, up), (left, p.y), (right, p.y), (p.x, down)] } else { vec![(p.x, down), (left, p.y), (right, p.y), (p.x, up)] };
        if p.x > mid.0 {
            candidates.swap(1, 2);
        }
        let boxes = self.pad_boxes(SILK_CLEARANCE + DOT_R - 0.01);
        let spot = candidates.iter().find(|c| boxes.iter().all(|b| c.0 <= b.0 || c.0 >= b.2 || c.1 <= b.1 || c.1 >= b.3)).copied();
        if let Some((x, y)) = spot {
            self.silk_dot(x, y);
        }
    }

    /// A solid silkscreen dot.
    pub fn silk_dot(&mut self, x: f64, y: f64) {
        self.add("silk", Graphic::Circle { cx: r4(x), cy: r4(y), r: DOT_R, fill: Fill::Solid, unit: 0 });
    }

    /// Courtyard rectangle `margin` outside the body outline and all pads, on a 0.01 mm grid.
    pub fn courtyard(&mut self, margin: f64) {
        let fab = self.extent(true, Some("fab"));
        if fab.0 > fab.2 {
            return;
        }
        let out = |v: f64, sign: f64| ((v + sign * margin) * 100.0 * sign - 1e-6).ceil() * sign / 100.0;
        self.rect("courtyard", out(fab.0, -1.0), out(fab.1, -1.0), out(fab.2, 1.0), out(fab.3, 1.0));
    }

    /// Round courtyard (mounting holes, round test points).
    pub fn courtyard_round(&mut self, cx: f64, cy: f64, r: f64) {
        self.circle("courtyard", cx, cy, r);
    }

    /// Pin-1 dot and courtyard: the usual last step.
    pub fn done(mut self, margin: f64) -> B {
        self.pin1();
        self.courtyard(margin);
        self
    }

    pub fn finish(self, id: &str, name: &str) -> Footprint {
        Footprint { id: id.to_string(), name: name.to_string(), description: self.description, pads: self.pads, graphics: self.graphics, ..Default::default() }
    }
}

// ---- pad arrangements shared by the IC generators -------------------------------------------

/// Two rows of SMD pads, numbered down the left side and up the right side. `cx` is the distance
/// of the pad centres from the centre line, `len` × `wid` the pad.
pub(crate) fn dual_row(b: &mut B, n: usize, pitch: f64, cx: f64, len: f64, wid: f64) {
    let per = n / 2;
    let y0 = -(per as f64 - 1.0) / 2.0 * pitch;
    for i in 0..per {
        b.smd(i + 1, -cx, y0 + i as f64 * pitch, len, wid);
    }
    for i in 0..per {
        b.smd(per + i + 1, cx, -y0 - i as f64 * pitch, len, wid);
    }
}

/// Four rows of SMD pads, numbered counter-clockwise from the top of the left side: `ny` pads
/// on the left and right sides (centres `cx` from the centre), `nx` on the bottom and top
/// (centres `cy` from the centre).
#[allow(clippy::too_many_arguments)]
pub(crate) fn quad(b: &mut B, nx: usize, ny: usize, pitch: f64, cx: f64, cy: f64, len: f64, wid: f64) {
    let y0 = -(ny as f64 - 1.0) / 2.0 * pitch;
    let x0 = -(nx as f64 - 1.0) / 2.0 * pitch;
    let mut n = 0;
    let mut next = || {
        n += 1;
        n
    };
    for i in 0..ny {
        b.smd(next(), -cx, y0 + i as f64 * pitch, len, wid);
    }
    for i in 0..nx {
        b.smd(next(), x0 + i as f64 * pitch, cy, wid, len);
    }
    for i in 0..ny {
        b.smd(next(), cx, -y0 - i as f64 * pitch, len, wid);
    }
    for i in 0..nx {
        b.smd(next(), -x0 - i as f64 * pitch, -cy, wid, len);
    }
}
