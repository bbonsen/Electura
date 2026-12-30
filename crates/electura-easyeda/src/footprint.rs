//! EasyEDA footprint ("package") documents -> [`electura_core::Footprint`].
//!
//! EasyEDA footprint coordinates are in units of 10 mil (0.254 mm) with y pointing down, on a
//! canvas whose origin is given by `dataStr.head.x/y`. See the crate README for the format notes.

use crate::svgpath::{self, Piece};
use crate::util::{num, r4, split_points, value_f64, value_text};
use electura_core::geom::point_in_polygon;
use electura_core::{BoardSide, Fill, Footprint, FootprintGraphic, Graphic, Pad, PadKind, PadShape, MM_PER_UNIT};
use serde_json::Value;
use std::collections::BTreeMap;

/// Courtyard margin around pads and body, millimetres.
const COURTYARD_MARGIN: f64 = 0.25;

/// Canvas -> footprint millimetres.
#[derive(Clone, Copy)]
struct Xf {
    ox: f64,
    oy: f64,
}

impl Xf {
    fn pt(&self, x: f64, y: f64) -> [f64; 2] {
        [r4((x - self.ox) * MM_PER_UNIT), r4((y - self.oy) * MM_PER_UNIT)]
    }
    fn len(&self, v: f64) -> f64 {
        r4(v * MM_PER_UNIT)
    }
}

/// Where an EasyEDA layer goes. `None` = not imported.
fn layer_name(layer: &str) -> Option<&'static str> {
    match layer.trim() {
        "3" => Some("silk"),      // TopSilkLayer
        "10" => Some("edge"),     // BoardOutLine
        "12" => Some("fab"),      // Document
        "13" => Some("fab"),      // TopAssembly
        "15" => Some("fab"),      // Mechanical
        "99" => Some("fab"),      // ComponentShapeLayer: the body outline
        "101" => Some("fab"),     // ComponentPolarityLayer: pin 1 / polarity mark
        _ => None,
    }
}

#[derive(Default)]
struct Skipped {
    counts: BTreeMap<&'static str, usize>,
}

impl Skipped {
    fn add(&mut self, what: &'static str) {
        *self.counts.entry(what).or_insert(0) += 1;
    }
}

/// Classify a layer that [`layer_name`] does not import; `None` = skipped silently.
fn skipped_layer(layer: &str) -> Option<&'static str> {
    match layer.trim() {
        "1" | "2" => Some("copper drawing(s) outside pads"),
        "4" => Some("bottom silkscreen drawing(s)"),
        "11" => Some("multi-layer drawing(s)"),
        // Paste (5, 6) and solder mask (7, 8) openings, bottom assembly (14), the 3D outline (19)
        // and lead shapes (100) carry nothing the footprint model can hold.
        _ => None,
    }
}

struct Bbox([f64; 4]);

impl Bbox {
    fn new() -> Bbox {
        Bbox([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY])
    }
    fn add(&mut self, x: f64, y: f64) {
        self.0[0] = self.0[0].min(x);
        self.0[1] = self.0[1].min(y);
        self.0[2] = self.0[2].max(x);
        self.0[3] = self.0[3].max(y);
    }
    fn add_graphic(&mut self, g: &Graphic) {
        match g {
            Graphic::Line { pts, .. } => pts.iter().for_each(|p| self.add(p[0], p[1])),
            Graphic::Rect { x, y, w, h, .. } => {
                self.add(*x, *y);
                self.add(*x + *w, *y + *h);
            }
            Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => {
                self.add(*cx - *r, *cy - *r);
                self.add(*cx + *r, *cy + *r);
            }
            Graphic::Text { .. } => {}
        }
    }
    fn is_empty(&self) -> bool {
        !self.0[0].is_finite()
    }
}

/// `PAD~shape~cx~cy~width~height~layer~net~number~hole radius~points~rotation~id~hole length~
/// hole points~plated~locked~...`
fn parse_pad(f: &[&str], xf: Xf, warnings: &mut Vec<String>) -> Result<Pad, String> {
    if f.len() < 10 {
        return Err("too few fields".into());
    }
    let number = f[8].trim().to_string();
    let label = if number.is_empty() { "unnumbered pad".to_string() } else { format!("pad {number}") };
    let cx = num(f[2]).ok_or("bad centre x")?;
    let cy = num(f[3]).ok_or("bad centre y")?;
    let mut w = num(f[4]).ok_or("bad width")?.abs();
    let mut h = num(f[5]).ok_or("bad height")?.abs();
    let layer = f[6].trim();
    let hole_r = num(f[9]).unwrap_or(0.0).abs();
    let ee_rot = f.get(11).and_then(|s| num(s)).unwrap_or(0.0);
    let hole_len = f.get(13).and_then(|s| num(s)).unwrap_or(0.0).abs();
    let plated = !matches!(f.get(15).map(|s| s.trim()), Some("N") | Some("n"));

    let mut centre = xf.pt(cx, cy);
    // EasyEDA rotates pads counter-clockwise on screen; Electura stores clockwise degrees.
    let mut rot = (360.0 - ee_rot.rem_euclid(360.0)).rem_euclid(360.0);

    let mut polygons = Vec::new();
    let shape = match f[1].trim() {
        "RECT" => PadShape::Rect,
        "OVAL" | "ELLIPSE" => {
            if (w - h).abs() <= 1e-6 * w.max(h).max(1.0) {
                PadShape::Round
            } else {
                PadShape::Oval
            }
        }
        "POLYGON" => {
            // The outline is given in canvas coordinates, rotation already applied.
            let pts = split_points(f.get(10).copied().unwrap_or(""));
            if pts.len() >= 3 {
                let mut bb = Bbox::new();
                pts.iter().for_each(|p| bb.add(p[0], p[1]));
                w = bb.0[2] - bb.0[0];
                h = bb.0[3] - bb.0[1];
                // Tracks start at the pad's position, so it has to be on the copper.
                if hole_r <= 0.0 && !point_in_polygon([cx, cy], &pts) {
                    centre = xf.pt((bb.0[0] + bb.0[2]) / 2.0, (bb.0[1] + bb.0[3]) / 2.0);
                }
                rot = 0.0;
                polygons.push(pts.iter().map(|p| xf.pt(p[0], p[1])).map(|p| [r4(p[0] - centre[0]), r4(p[1] - centre[1])]).collect::<Vec<_>>());
                PadShape::Polygon
            } else {
                warnings.push(format!("footprint: {label} has a polygon shape without an outline; imported as a rectangle"));
                PadShape::Rect
            }
        }
        other => {
            warnings.push(format!("footprint: {label} has unknown shape `{other}`; imported as a rectangle"));
            PadShape::Rect
        }
    };

    // The simple pad shapes are symmetric, so quarter turns are folded into the size.
    let quarter = (rot / 90.0).round();
    if (rot - quarter * 90.0).abs() < 1e-6 {
        if (quarter as i64).rem_euclid(2) == 1 {
            std::mem::swap(&mut w, &mut h);
        }
        rot = 0.0;
    }

    let (kind, side) = if hole_r > 0.0 || layer == "11" {
        if hole_r <= 0.0 {
            warnings.push(format!("footprint: {label} is on the multi-layer but has no hole; imported as a top SMD pad"));
            (PadKind::Smd, BoardSide::Top)
        } else if plated {
            (PadKind::Through, BoardSide::Top)
        } else {
            (PadKind::Npth, BoardSide::Top)
        }
    } else if layer == "2" {
        (PadKind::Smd, BoardSide::Bottom)
    } else {
        if layer != "1" {
            warnings.push(format!("footprint: {label} is on unexpected layer {layer}; imported as a top SMD pad"));
        }
        (PadKind::Smd, BoardSide::Top)
    };

    let mut drill = None;
    let mut slot = None;
    if hole_r > 0.0 {
        let d = 2.0 * hole_r;
        drill = Some(xf.len(d));
        if hole_len > d + 1e-6 {
            slot = Some(xf.len(hole_len));
            // The slot is taken to run along the longer side of the pad. Check that against the
            // slot end points when they are given.
            let ends = f.get(14).map(|s| split_points(s)).unwrap_or_default();
            if ends.len() == 2 && rot == 0.0 {
                let horizontal = (ends[1][0] - ends[0][0]).abs() > (ends[1][1] - ends[0][1]).abs();
                if (w - h).abs() <= 1e-6 * w.max(h).max(1.0) {
                    warnings.push(format!("footprint: {label} has a slot in a pad with equal sides; the slot direction is not recorded"));
                } else if horizontal != (w > h) {
                    warnings.push(format!("footprint: the slot of {label} runs across the short side of the pad; it is recorded along the long side"));
                }
            }
        }
    }

    Ok(Pad {
        number,
        shape,
        kind,
        x: centre[0],
        y: centre[1],
        w: xf.len(w),
        h: xf.len(h),
        rot: r4(rot),
        drill,
        slot,
        radius: None,
        side,
        polygons,
        ..Default::default()
    })
}

fn piece_graphic(p: Piece, xf: Xf, fill: Fill) -> Graphic {
    match p {
        Piece::Poly { pts, closed } => Graphic::Line {
            pts: pts.iter().map(|p| xf.pt(p[0], p[1])).collect(),
            closed,
            fill: if closed { fill } else { Fill::None },
            unit: 0,
        },
        Piece::Arc { cx, cy, r, a1, a2 } => {
            let c = xf.pt(cx, cy);
            Graphic::Arc { cx: c[0], cy: c[1], r: xf.len(r), a1: r4(a1), a2: r4(a2), unit: 0 }
        }
        Piece::Circle { cx, cy, r } => {
            let c = xf.pt(cx, cy);
            Graphic::Circle { cx: c[0], cy: c[1], r: xf.len(r), fill, unit: 0 }
        }
    }
}

/// Convert `result.packageDetail`.
pub(crate) fn convert_footprint(pkg: &Value, warnings: &mut Vec<String>) -> Result<Footprint, String> {
    let data = pkg.get("dataStr").ok_or("package has no dataStr")?;
    let shapes = data.get("shape").and_then(|s| s.as_array()).ok_or("package has no shape list")?;
    let head = data.get("head");
    let name = pkg
        .get("title")
        .and_then(value_text)
        .or_else(|| head.and_then(|h| h.get("c_para")).and_then(|c| c.get("package")).and_then(value_text))
        .ok_or("package has no name")?;

    // Origin: head.x/y; the canvas string repeats it in fields 16 and 17.
    let canvas: Vec<&str> = data.get("canvas").and_then(|c| c.as_str()).unwrap_or("").split('~').collect();
    let ox = head.and_then(|h| h.get("x")).and_then(value_f64).or_else(|| canvas.get(16).and_then(|s| num(s)));
    let oy = head.and_then(|h| h.get("y")).and_then(value_f64).or_else(|| canvas.get(17).and_then(|s| num(s)));
    let origin_known = ox.is_some() && oy.is_some();
    let mut xf = Xf { ox: ox.unwrap_or(0.0), oy: oy.unwrap_or(0.0) };
    if !origin_known {
        // No origin given: centre on the pads.
        let mut bb = Bbox::new();
        for s in shapes.iter().filter_map(|s| s.as_str()).filter(|s| s.starts_with("PAD~")) {
            let f: Vec<&str> = s.split('~').collect();
            if let (Some(x), Some(y)) = (f.get(2).and_then(|s| num(s)), f.get(3).and_then(|s| num(s))) {
                bb.add(x, y);
            }
        }
        if !bb.is_empty() {
            xf = Xf { ox: (bb.0[0] + bb.0[2]) / 2.0, oy: (bb.0[1] + bb.0[3]) / 2.0 };
        }
        warnings.push("footprint: no origin in the package data; centred on the pads".into());
    }

    let mut fp = Footprint {
        id: format!("lcsc:{name}"),
        name: name.clone(),
        description: format!("{name} (EasyEDA/LCSC library)"),
        pads: Vec::new(),
        graphics: Vec::new(),
    };
    let mut skipped = Skipped::default();
    let mut body = Bbox::new();

    for s in shapes {
        let Some(s) = s.as_str() else { continue };
        let f: Vec<&str> = s.split('~').collect();
        let mut emit = |layer_field: &str, g: Vec<Graphic>, skipped: &mut Skipped, fp: &mut Footprint| {
            match layer_name(layer_field) {
                Some(layer) => {
                    for shape in g {
                        if layer_field.trim() == "99" {
                            body.add_graphic(&shape);
                        }
                        fp.graphics.push(FootprintGraphic::new(layer, shape));
                    }
                }
                None => {
                    if let Some(what) = skipped_layer(layer_field) {
                        skipped.add(what);
                    }
                }
            }
        };
        match f[0] {
            "PAD" => match parse_pad(&f, xf, warnings) {
                Ok(p) => fp.pads.push(p),
                Err(e) => warnings.push(format!("footprint: skipped a pad ({e})")),
            },
            // HOLE~cx~cy~radius~id~locked : a non-plated hole
            "HOLE" => {
                let (Some(x), Some(y), Some(r)) = (f.get(1).and_then(|s| num(s)), f.get(2).and_then(|s| num(s)), f.get(3).and_then(|s| num(s))) else {
                    warnings.push("footprint: skipped a hole (bad fields)".into());
                    continue;
                };
                let c = xf.pt(x, y);
                let d = xf.len(2.0 * r.abs());
                fp.pads.push(Pad {
                    number: String::new(),
                    shape: PadShape::Round,
                    kind: PadKind::Npth,
                    x: c[0],
                    y: c[1],
                    w: d,
                    h: d,
                    rot: 0.0,
                    drill: Some(d),
                    slot: None,
                    radius: None,
                    side: BoardSide::Top,
                    ..Default::default()
                });
            }
            // TRACK~stroke width~layer~net~points~id~locked
            "TRACK" => {
                let pts = split_points(f.get(4).copied().unwrap_or(""));
                if pts.len() < 2 {
                    continue;
                }
                let pts = pts.iter().map(|p| xf.pt(p[0], p[1])).collect();
                emit(f.get(2).copied().unwrap_or(""), vec![Graphic::Line { pts, closed: false, fill: Fill::None, unit: 0 }], &mut skipped, &mut fp);
            }
            // CIRCLE~cx~cy~radius~stroke width~layer~id~locked
            "CIRCLE" => {
                let (Some(x), Some(y), Some(r)) = (f.get(1).and_then(|s| num(s)), f.get(2).and_then(|s| num(s)), f.get(3).and_then(|s| num(s))) else {
                    warnings.push("footprint: skipped a circle (bad fields)".into());
                    continue;
                };
                let c = xf.pt(x, y);
                emit(f.get(5).copied().unwrap_or(""), vec![Graphic::Circle { cx: c[0], cy: c[1], r: xf.len(r.abs()), fill: Fill::None, unit: 0 }], &mut skipped, &mut fp);
            }
            // ARC~stroke width~layer~net~path~helper dots~id~locked
            "ARC" => match svgpath::parse(f.get(4).copied().unwrap_or("")) {
                Ok(subs) => {
                    let g = svgpath::pieces(&subs).into_iter().map(|p| piece_graphic(p, xf, Fill::None)).collect();
                    emit(f.get(2).copied().unwrap_or(""), g, &mut skipped, &mut fp);
                }
                Err(e) => warnings.push(format!("footprint: skipped an arc ({e})")),
            },
            // RECT~x~y~width~height~layer~id~locked~stroke width~fill~...
            "RECT" => {
                let (Some(x), Some(y), Some(w), Some(h)) =
                    (f.get(1).and_then(|s| num(s)), f.get(2).and_then(|s| num(s)), f.get(3).and_then(|s| num(s)), f.get(4).and_then(|s| num(s)))
                else {
                    warnings.push("footprint: skipped a rectangle (bad fields)".into());
                    continue;
                };
                let p = xf.pt(x.min(x + w), y.min(y + h));
                let filled = f.get(9).map(|s| !matches!(s.trim(), "" | "none")).unwrap_or(false);
                let g = Graphic::Rect { x: p[0], y: p[1], w: xf.len(w.abs()), h: xf.len(h.abs()), fill: if filled { Fill::Solid } else { Fill::None }, unit: 0 };
                emit(f.get(5).copied().unwrap_or(""), vec![g], &mut skipped, &mut fp);
            }
            // SOLIDREGION~layer~net~path~type~id~~~~locked ; type is solid, cutout or npth
            "SOLIDREGION" => {
                let layer_field = f.get(1).copied().unwrap_or("");
                let kind = f.get(4).map(|s| s.trim()).unwrap_or("solid");
                let subs = match svgpath::parse(f.get(3).copied().unwrap_or("")) {
                    Ok(s) => s,
                    Err(e) => {
                        warnings.push(format!("footprint: skipped a solid region ({e})"));
                        continue;
                    }
                };
                if kind == "npth" {
                    // A board cut-out (non-plated slot of arbitrary shape).
                    for (pts, _) in svgpath::flatten(&subs) {
                        let pts = pts.iter().map(|p| xf.pt(p[0], p[1])).collect();
                        fp.graphics.push(FootprintGraphic::new("edge", Graphic::Line { pts, closed: true, fill: Fill::None, unit: 0 }));
                    }
                    continue;
                }
                if kind != "solid" {
                    continue;
                }
                // The body outline is drawn as a line; other regions are filled areas.
                let fill = if layer_field.trim() == "99" { Fill::None } else { Fill::Solid };
                let mut g = Vec::new();
                for sp in &subs {
                    let one = std::slice::from_ref(sp);
                    match &svgpath::pieces(one)[..] {
                        [Piece::Circle { cx, cy, r }] => g.push(piece_graphic(Piece::Circle { cx: *cx, cy: *cy, r: *r }, xf, fill)),
                        _ => {
                            for (pts, _) in svgpath::flatten(one) {
                                if pts.len() >= 3 {
                                    g.push(piece_graphic(Piece::Poly { pts, closed: true }, xf, fill));
                                }
                            }
                        }
                    }
                }
                emit(layer_field, g, &mut skipped, &mut fp);
            }
            // TEXT~type~x~y~stroke width~rotation~mirror~layer~net~font size~text~path~display~id~locked
            "TEXT" => {
                let kind = f.get(1).map(|s| s.trim()).unwrap_or("");
                let text = f.get(10).map(|s| s.trim()).unwrap_or("");
                let shown = f.get(12).map(|s| s.trim() != "none").unwrap_or(true);
                // P = designator and N = name placeholders, which Electura draws itself.
                if kind == "P" || kind == "N" || text.is_empty() || !shown {
                    continue;
                }
                let (Some(x), Some(y)) = (f.get(2).and_then(|s| num(s)), f.get(3).and_then(|s| num(s))) else { continue };
                let p = xf.pt(x, y);
                let size = f.get(9).and_then(|s| num(s)).map(|v| xf.len(v.abs())).filter(|v| *v > 0.0).unwrap_or(1.0);
                let g = Graphic::Text { x: p[0], y: p[1], text: text.to_string(), size, anchor: "start".into(), unit: 0 };
                emit(f.get(7).copied().unwrap_or(""), vec![g], &mut skipped, &mut fp);
            }
            "VIA" => skipped.add("via(s)"),
            // The 3D model outline.
            "SVGNODE" => {}
            _ => skipped.add("shape(s) of an unsupported kind"),
        }
    }

    for (what, n) in &skipped.counts {
        warnings.push(format!("footprint: ignored {n} {what}"));
    }
    if fp.pads.is_empty() {
        warnings.push("footprint: the package has no pads".into());
    }

    // Courtyard: pads and body outline plus a margin. EasyEDA has no courtyard layer.
    let mut bb = Bbox::new();
    for p in &fp.pads {
        let (s, c) = p.rot.to_radians().sin_cos();
        let hx = (p.w / 2.0 * c).abs() + (p.h / 2.0 * s).abs();
        let hy = (p.w / 2.0 * s).abs() + (p.h / 2.0 * c).abs();
        bb.add(p.x - hx, p.y - hy);
        bb.add(p.x + hx, p.y + hy);
    }
    if !body.is_empty() {
        bb.add(body.0[0], body.0[1]);
        bb.add(body.0[2], body.0[3]);
    }
    if !bb.is_empty() {
        let grow = |v: f64, up: bool| {
            let v = if up { (v + COURTYARD_MARGIN) * 100.0 } else { (v - COURTYARD_MARGIN) * 100.0 };
            (if up { (v - 1e-6).ceil() } else { (v + 1e-6).floor() }) / 100.0
        };
        let (x0, y0, x1, y1) = (grow(bb.0[0], false), grow(bb.0[1], false), grow(bb.0[2], true), grow(bb.0[3], true));
        fp.graphics.push(FootprintGraphic::new(
            "courtyard",
            Graphic::Rect { x: x0, y: y0, w: r4(x1 - x0), h: r4(y1 - y0), fill: Fill::None, unit: 0 },
        ));
    }
    Ok(fp)
}
