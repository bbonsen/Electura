//! EasyEDA symbol documents -> [`electura_core::Symbol`].
//!
//! EasyEDA symbol coordinates already use 10 mil per unit with y pointing down, so only a
//! translation is needed. See the crate README for the field-by-field format notes.

use crate::svgpath::{self, Piece};
use crate::util::{num, num_or, r3, split_points, value_f64};
use electura_core::{Fill, Graphic, Pin, PinDir, PinType};
use serde_json::Value;

/// One converted unit, still in EasyEDA canvas coordinates.
pub(crate) struct RawUnit {
    pub pins: Vec<RawPin>,
    pub graphics: Vec<Graphic>,
    /// Canvas origin from `dataStr.head.x/y`, if present.
    pub origin: Option<[f64; 2]>,
}

pub(crate) struct RawPin {
    pub pin: Pin,
    pub name_visible: bool,
    pub number_visible: bool,
}

/// EasyEDA electrical pin type: 0 undefined, 1 input, 2 output, 3 bidirectional, 4 power.
pub(crate) fn pin_type(field: &str) -> PinType {
    match field.trim() {
        "1" => PinType::Input,
        "2" => PinType::Output,
        "3" => PinType::Bidirectional,
        "4" => PinType::PowerIn,
        _ => PinType::Unspecified,
    }
}

fn flag(field: Option<&&str>) -> bool {
    matches!(field.map(|s| s.trim()), Some("1") | Some("show") | Some("true") | Some("Y"))
}

fn fill_of(fill: Option<&&str>, stroke: Option<&&str>) -> Fill {
    let f = fill.map(|s| s.trim()).unwrap_or("");
    if f.is_empty() || f.eq_ignore_ascii_case("none") || f.eq_ignore_ascii_case("transparent") {
        return Fill::None;
    }
    let s = stroke.map(|s| s.trim()).unwrap_or("");
    if !s.is_empty() && f.eq_ignore_ascii_case(s) {
        Fill::Solid
    } else {
        Fill::Body
    }
}

/// `P~display~type~spice~x~y~rotation~id~locked ^^ dotx~doty ^^ path~color ^^ name ^^ number ^^
/// bubble ^^ clock`
fn parse_pin(shape: &str) -> Result<RawPin, String> {
    let segs: Vec<Vec<&str>> = shape.split("^^").map(|s| s.split('~').collect()).collect();
    let st = &segs[0];
    if st.len() < 7 {
        return Err("pin: settings segment too short".into());
    }
    let hidden = !flag(st.get(1));
    let declared = pin_type(st[2]);
    let rotation = num_or(st.get(6), 0.0);

    // Connection point: the pin dot; the settings x/y carry the same values.
    let dot = segs.get(1);
    let x = dot.and_then(|d| d.first()).and_then(|s| num(s)).or_else(|| num(st[4])).ok_or("pin: bad x")?;
    let y = dot.and_then(|d| d.get(1)).and_then(|s| num(s)).or_else(|| num(st[5])).ok_or("pin: bad y")?;

    // Fallback direction from the rotation field; normally the pin path decides (below).
    let mut dir = match rotation.rem_euclid(360.0).round() as i64 {
        180 => PinDir::Right,
        90 => PinDir::Down,
        270 => PinDir::Up,
        _ => PinDir::Left,
    };
    let mut length = 10.0;
    if let Some(path) = segs.get(2).and_then(|s| s.first()) {
        if let Ok(subs) = svgpath::parse(path) {
            if let Some((pts, _)) = svgpath::flatten(&subs).into_iter().next() {
                // The path is drawn in either direction; its end nearest the dot is the
                // connection point, the other end touches the body.
                let (mut a, mut b) = (pts[0], pts[pts.len() - 1]);
                if (b[0] - x).hypot(b[1] - y) < (a[0] - x).hypot(a[1] - y) {
                    std::mem::swap(&mut a, &mut b);
                }
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let len = dx.hypot(dy);
                if len > 1e-9 {
                    length = len;
                    dir = if dx.abs() >= dy.abs() {
                        if dx > 0.0 {
                            PinDir::Right
                        } else {
                            PinDir::Left
                        }
                    } else if dy > 0.0 {
                        PinDir::Down
                    } else {
                        PinDir::Up
                    };
                }
            }
        }
    }

    let name_seg = segs.get(3);
    let num_seg = segs.get(4);
    let name = name_seg.and_then(|s| s.get(4)).map(|s| s.trim().to_string()).unwrap_or_default();
    // The number shown on the symbol is the pad number; the settings segment holds the SPICE pin
    // number, which usually but not always matches.
    let number = num_seg
        .and_then(|s| s.get(4))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| st[3].trim().to_string());
    let name_visible = name_seg.map(|s| flag(s.first())).unwrap_or(true);
    let number_visible = num_seg.map(|s| flag(s.first())).unwrap_or(true);
    let inverted = segs.get(5).map(|s| flag(s.first())).unwrap_or(false);
    let clock = segs.get(6).map(|s| flag(s.first())).unwrap_or(false);

    Ok(RawPin {
        pin: Pin { number, name, x, y, length, dir, kind: declared, unit: 0, hidden, inverted, clock },
        name_visible,
        number_visible,
    })
}

fn push_pieces(out: &mut Vec<Graphic>, pieces: Vec<Piece>) {
    for p in pieces {
        out.push(match p {
            Piece::Poly { pts, closed } => Graphic::Line { pts, closed, fill: Fill::None, unit: 0 },
            Piece::Arc { cx, cy, r, a1, a2 } => Graphic::Arc { cx, cy, r, a1, a2, unit: 0 },
            Piece::Circle { cx, cy, r } => Graphic::Circle { cx, cy, r, fill: Fill::None, unit: 0 },
        });
    }
}

fn path_graphics(path: &str, fill: Fill, out: &mut Vec<Graphic>) -> Result<(), String> {
    let subs = svgpath::parse(path)?;
    if fill == Fill::None {
        push_pieces(out, svgpath::pieces(&subs));
    } else {
        // A fill needs one outline per sub-path. A filled sub-path is implicitly closed.
        for (pts, _) in svgpath::flatten(&subs) {
            if pts.len() >= 3 {
                out.push(Graphic::Line { pts, closed: true, fill, unit: 0 });
            } else {
                out.push(Graphic::Line { pts, closed: false, fill: Fill::None, unit: 0 });
            }
        }
    }
    Ok(())
}

/// Font size field (`7pt`, `11.5pt`, empty) -> text height in schematic units. EasyEDA's default
/// 7 pt maps to Electura's default 5 units.
fn text_size(field: Option<&&str>) -> f64 {
    let s = field.map(|s| s.trim().trim_end_matches("pt").trim()).unwrap_or("");
    match s.parse::<f64>() {
        Ok(pt) if pt.is_finite() && pt > 0.0 => r3((pt * 5.0 / 7.0).clamp(2.0, 40.0)),
        _ => 5.0,
    }
}

fn anchor_of(fields: &[&str]) -> String {
    for i in [14usize, 10] {
        if let Some(a) = fields.get(i).map(|s| s.trim()) {
            if matches!(a, "start" | "middle" | "end") {
                return a.to_string();
            }
        }
    }
    "start".to_string()
}

/// Convert one non-pin shape string and append the result to `out`.
fn parse_graphic(shape: &str, out: &mut Vec<Graphic>) -> Result<(), String> {
    let f: Vec<&str> = shape.split('~').collect();
    match f[0] {
        // R~x~y~rx~ry~w~h~stroke~stroke width~stroke style~fill~id~locked (rx/ry may be empty)
        "R" => {
            if f.len() < 7 {
                return Err("rectangle: too few fields".into());
            }
            let (x, y) = (num(f[1]).ok_or("rectangle: bad x")?, num(f[2]).ok_or("rectangle: bad y")?);
            let (w, h) = (num(f[5]).ok_or("rectangle: bad width")?, num(f[6]).ok_or("rectangle: bad height")?);
            let (x, w) = if w < 0.0 { (x + w, -w) } else { (x, w) };
            let (y, h) = if h < 0.0 { (y + h, -h) } else { (y, h) };
            out.push(Graphic::Rect { x, y, w, h, fill: fill_of(f.get(10), f.get(7)), unit: 0 });
        }
        // E~cx~cy~rx~ry~stroke~stroke width~stroke style~fill~id~locked
        "E" => {
            if f.len() < 5 {
                return Err("ellipse: too few fields".into());
            }
            let (cx, cy) = (num(f[1]).ok_or("ellipse: bad cx")?, num(f[2]).ok_or("ellipse: bad cy")?);
            let (rx, ry) = (num(f[3]).ok_or("ellipse: bad rx")?.abs(), num(f[4]).ok_or("ellipse: bad ry")?.abs());
            let fill = fill_of(f.get(8), f.get(5));
            if (rx - ry).abs() <= 1e-6 * rx.max(ry).max(1.0) {
                out.push(Graphic::Circle { cx, cy, r: rx, fill, unit: 0 });
            } else {
                let n = 36;
                let pts = (0..n)
                    .map(|i| {
                        let t = std::f64::consts::TAU * i as f64 / n as f64;
                        [cx + rx * t.cos(), cy + ry * t.sin()]
                    })
                    .collect();
                out.push(Graphic::Line { pts, closed: true, fill, unit: 0 });
            }
        }
        // C~cx~cy~r~stroke~stroke width~stroke style~fill~id~locked
        "C" => {
            if f.len() < 4 {
                return Err("circle: too few fields".into());
            }
            let (cx, cy) = (num(f[1]).ok_or("circle: bad cx")?, num(f[2]).ok_or("circle: bad cy")?);
            let r = num(f[3]).ok_or("circle: bad radius")?.abs();
            out.push(Graphic::Circle { cx, cy, r, fill: fill_of(f.get(7), f.get(4)), unit: 0 });
        }
        // PL~points~stroke~stroke width~stroke style~fill~id~locked ; PG is the closed variant
        "PL" | "PG" => {
            let pts = split_points(f.get(1).copied().unwrap_or(""));
            if pts.len() < 2 {
                return Err("polyline: fewer than two points".into());
            }
            let fill = fill_of(f.get(5), f.get(2));
            let closed = f[0] == "PG";
            if closed || (fill != Fill::None && pts.len() >= 3) {
                let mut pts = pts;
                if pts.len() > 2 && pts[0] == pts[pts.len() - 1] {
                    pts.pop();
                }
                out.push(Graphic::Line { pts, closed: true, fill, unit: 0 });
            } else {
                out.push(Graphic::Line { pts, closed: false, fill: Fill::None, unit: 0 });
            }
        }
        // A~path~helper dots~stroke~stroke width~stroke style~fill~id~locked
        "A" => path_graphics(f.get(1).copied().unwrap_or(""), fill_of(f.get(6), f.get(3)), out).map_err(|e| format!("arc: {e}"))?,
        // PT~path~stroke~stroke width~stroke style~fill~id~locked
        "PT" => path_graphics(f.get(1).copied().unwrap_or(""), fill_of(f.get(5), f.get(2)), out).map_err(|e| format!("path: {e}"))?,
        // T~mark~x~y~rotation~color~font~size~stroke width~baseline~anchor~role~text~display~anchor~id~locked
        "T" => {
            let text = f.get(12).map(|s| s.trim()).unwrap_or("");
            let shown = f.get(13).map(|s| !matches!(s.trim(), "0" | "none" | "hide")).unwrap_or(true);
            if text.is_empty() || !shown {
                return Ok(());
            }
            let x = f.get(2).and_then(|s| num(s)).ok_or("text: bad x")?;
            let y = f.get(3).and_then(|s| num(s)).ok_or("text: bad y")?;
            out.push(Graphic::Text { x, y, text: text.to_string(), size: text_size(f.get(7)), anchor: anchor_of(&f), unit: 0 });
        }
        other => return Err(format!("unsupported symbol shape `{other}`")),
    }
    Ok(())
}

/// Read one symbol document (`{ dataStr: { head, shape } }`).
pub(crate) fn parse_unit(doc: &Value, warnings: &mut Vec<String>) -> Result<RawUnit, String> {
    let data = doc.get("dataStr").ok_or("symbol document has no dataStr")?;
    let shapes = data.get("shape").and_then(|s| s.as_array()).ok_or("symbol document has no shape list")?;
    let head = data.get("head");
    let origin = match (head.and_then(|h| h.get("x")).and_then(value_f64), head.and_then(|h| h.get("y")).and_then(value_f64)) {
        (Some(x), Some(y)) => Some([x, y]),
        _ => None,
    };
    let mut unit = RawUnit { pins: Vec::new(), graphics: Vec::new(), origin };
    for s in shapes {
        let Some(s) = s.as_str() else { continue };
        if s.starts_with("P~") {
            match parse_pin(s) {
                Ok(p) => unit.pins.push(p),
                Err(e) => warnings.push(format!("symbol: skipped a pin ({e})")),
            }
        } else if let Err(e) = parse_graphic(s, &mut unit.graphics) {
            warnings.push(format!("symbol: skipped a shape ({e})"));
        }
    }
    Ok(unit)
}

fn translate(g: &mut Graphic, dx: f64, dy: f64) {
    match g {
        Graphic::Line { pts, .. } => {
            for p in pts.iter_mut() {
                *p = [r3(p[0] - dx), r3(p[1] - dy)];
            }
        }
        Graphic::Rect { x, y, w, h, .. } => {
            *x = r3(*x - dx);
            *y = r3(*y - dy);
            *w = r3(*w);
            *h = r3(*h);
        }
        Graphic::Circle { cx, cy, r, .. } => {
            *cx = r3(*cx - dx);
            *cy = r3(*cy - dy);
            *r = r3(*r);
        }
        Graphic::Arc { cx, cy, r, a1, a2, .. } => {
            *cx = r3(*cx - dx);
            *cy = r3(*cy - dy);
            *r = r3(*r);
            *a1 = r3(*a1);
            *a2 = r3(*a2);
        }
        Graphic::Text { x, y, .. } => {
            *x = r3(*x - dx);
            *y = r3(*y - dy);
        }
    }
}

fn set_unit(g: &mut Graphic, n: u32) {
    match g {
        Graphic::Line { unit, .. }
        | Graphic::Rect { unit, .. }
        | Graphic::Circle { unit, .. }
        | Graphic::Arc { unit, .. }
        | Graphic::Text { unit, .. } => *unit = n,
    }
}

/// Extent of a graphic, for centring. Text is left out: its extent is not known here.
fn extend_bbox(g: &Graphic, bb: &mut [f64; 4]) {
    let mut add = |x: f64, y: f64| {
        bb[0] = bb[0].min(x);
        bb[1] = bb[1].min(y);
        bb[2] = bb[2].max(x);
        bb[3] = bb[3].max(y);
    };
    match g {
        Graphic::Line { pts, .. } => pts.iter().for_each(|p| add(p[0], p[1])),
        Graphic::Rect { x, y, w, h, .. } => {
            add(*x, *y);
            add(*x + *w, *y + *h);
        }
        Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => {
            add(*cx - *r, *cy - *r);
            add(*cx + *r, *cy + *r);
        }
        Graphic::Text { .. } => {}
    }
}

/// Choose the translation along one axis: near `centre`, with as many pins as possible on the
/// 10-unit grid, and among the two grid-compatible choices the one that centres the pins best.
fn axis_origin(pins: &[f64], centre: f64) -> f64 {
    if pins.is_empty() {
        return centre;
    }
    // Most common pin residue relative to the centre.
    let rel: Vec<f64> = pins.iter().map(|v| v - centre).collect();
    let mut best: Option<(usize, f64)> = None;
    for v in &rel {
        let r = v.rem_euclid(10.0);
        let count = rel.iter().filter(|o| !off_grid(**o - r)).count();
        if best.map(|b| count > b.0).unwrap_or(true) {
            best = Some((count, r));
        }
    }
    let r = best.map(|b| b.1).unwrap_or(0.0);
    // Shifting by r or by r - 10 both put those pins on the grid.
    let score = |shift: f64| -> (f64, f64) { (rel.iter().map(|v| (v - shift).abs()).sum::<f64>(), shift.abs()) };
    let (a, b) = (r, r - 10.0);
    let (sa, sb) = (score(a), score(b));
    let shift = if r.abs() < 1e-9 {
        0.0
    } else if (sa.0 - sb.0).abs() > 1e-6 {
        if sa.0 < sb.0 {
            a
        } else {
            b
        }
    } else if sa.1 <= sb.1 {
        a
    } else {
        b
    };
    centre + shift
}

fn off_grid(v: f64) -> bool {
    let r = v.rem_euclid(10.0);
    r.min(10.0 - r) > 1e-6
}

/// Translate a unit so it is centred near the origin with its pins on the 10-unit grid, tag
/// everything with `unit_no` (0 for a single-unit symbol) and append to the outputs.
pub(crate) fn place_unit(
    mut raw: RawUnit,
    unit_no: u32,
    label: &str,
    pins: &mut Vec<Pin>,
    graphics: &mut Vec<Graphic>,
    warnings: &mut Vec<String>,
) {
    // Centre of the drawing (pins and graphics); the head origin is only a fallback. The EasyEDA
    // origin is usually the same point, but not always on the pin axis of two-pin parts.
    let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for g in &raw.graphics {
        extend_bbox(g, &mut bb);
    }
    for p in &raw.pins {
        bb[0] = bb[0].min(p.pin.x);
        bb[1] = bb[1].min(p.pin.y);
        bb[2] = bb[2].max(p.pin.x);
        bb[3] = bb[3].max(p.pin.y);
    }
    let centre = if bb[0].is_finite() { [(bb[0] + bb[2]) / 2.0, (bb[1] + bb[3]) / 2.0] } else { raw.origin.unwrap_or([0.0, 0.0]) };
    let xs: Vec<f64> = raw.pins.iter().map(|p| p.pin.x).collect();
    let ys: Vec<f64> = raw.pins.iter().map(|p| p.pin.y).collect();
    let dx = axis_origin(&xs, centre[0]);
    let dy = axis_origin(&ys, centre[1]);

    let mut lengthened = 0;
    let mut stray = Vec::new();
    for rp in raw.pins.iter_mut() {
        let p = &mut rp.pin;
        p.x = r3(p.x - dx);
        p.y = r3(p.y - dy);
        p.length = r3(p.length);
        p.unit = unit_no;
        // A pin that is off the grid along its own axis is moved outward to the next grid line
        // and made longer by the same amount; the body end stays where it was.
        match p.dir {
            PinDir::Right if off_grid(p.x) => {
                let nx = (p.x / 10.0).floor() * 10.0;
                p.length = r3(p.length + (p.x - nx));
                p.x = nx;
                lengthened += 1;
            }
            PinDir::Left if off_grid(p.x) => {
                let nx = (p.x / 10.0).ceil() * 10.0;
                p.length = r3(p.length + (nx - p.x));
                p.x = nx;
                lengthened += 1;
            }
            PinDir::Down if off_grid(p.y) => {
                let ny = (p.y / 10.0).floor() * 10.0;
                p.length = r3(p.length + (p.y - ny));
                p.y = ny;
                lengthened += 1;
            }
            PinDir::Up if off_grid(p.y) => {
                let ny = (p.y / 10.0).ceil() * 10.0;
                p.length = r3(p.length + (ny - p.y));
                p.y = ny;
                lengthened += 1;
            }
            _ => {}
        }
        if off_grid(p.x) || off_grid(p.y) {
            stray.push(p.number.clone());
        }
    }
    if lengthened > 0 {
        warnings.push(format!("{label}: lengthened {lengthened} pin(s) to reach the 10-unit grid"));
    }
    if !stray.is_empty() {
        // Some library symbols are drawn on a 5-unit grid; those pins still snap in the editor.
        let half = raw.pins.iter().filter(|rp| off_grid(rp.pin.x) || off_grid(rp.pin.y)).all(|rp| !off_grid(rp.pin.x * 2.0) && !off_grid(rp.pin.y * 2.0));
        let grid = if half { "are on the 5-unit half grid, not the 10-unit grid" } else { "are off the 10-unit grid" };
        warnings.push(format!("{label}: pin(s) {} {grid}", stray.join(", ")));
    }

    for g in raw.graphics.iter_mut() {
        translate(g, dx, dy);
        set_unit(g, unit_no);
    }
    body_fill(&mut raw.graphics, &raw.pins);

    pins.extend(raw.pins.into_iter().map(|p| p.pin));
    graphics.append(&mut raw.graphics);
}

/// The EasyEDA library draws IC bodies as unfilled rectangles. Give the body rectangle (the
/// largest rectangle that a pin ends on) the body fill and draw it first, so the symbol matches
/// the look of Electura's own libraries.
fn body_fill(graphics: &mut Vec<Graphic>, pins: &[RawPin]) {
    let mut best: Option<(usize, f64)> = None;
    for (i, g) in graphics.iter().enumerate() {
        if let Graphic::Rect { x, y, w, h, fill: Fill::None, .. } = g {
            let on_border = pins.iter().any(|rp| {
                let p = &rp.pin;
                let (ex, ey) = match p.dir {
                    PinDir::Right => (p.x + p.length, p.y),
                    PinDir::Left => (p.x - p.length, p.y),
                    PinDir::Down => (p.x, p.y + p.length),
                    PinDir::Up => (p.x, p.y - p.length),
                };
                let inside = ex >= *x - 0.5 && ex <= *x + *w + 0.5 && ey >= *y - 0.5 && ey <= *y + *h + 0.5;
                let near_edge = (ex - *x).abs() <= 0.5 || (ex - (*x + *w)).abs() <= 0.5 || (ey - *y).abs() <= 0.5 || (ey - (*y + *h)).abs() <= 0.5;
                inside && near_edge
            });
            let area = *w * *h;
            if on_border && best.map(|b| area > b.1).unwrap_or(true) {
                best = Some((i, area));
            }
        }
    }
    if let Some((i, _)) = best {
        let mut g = graphics.remove(i);
        if let Graphic::Rect { fill, .. } = &mut g {
            *fill = Fill::Body;
        }
        graphics.insert(0, g);
    }
}
