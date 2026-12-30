//! IC packages whose names carry their dimensions: gull-wing SO packages, QFP, QFN/DFN and DIP.

use crate::draw::{dual_row, num, quad, B};
use crate::name::{count, mm, mm2, same};

/// The parts of `SOIC-16W_7.5x10.3mm_P1.27mm` or `QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm`.
struct IcName {
    family: String,
    n: usize,
    /// Body size along x and y.
    bw: f64,
    bl: f64,
    pitch: f64,
    /// Exposed pad size, for `-1EP` names.
    ep: Option<(f64, f64)>,
}

fn parse(name: &str) -> Option<IcName> {
    let mut tokens = name.split('_');
    let mut head = tokens.next()?.split('-');
    let mut family = head.next()?.to_string();
    let mut pins = head.next()?;
    // `SOIC-16W`: the wide-body marker belongs to the family.
    if let Some(p) = pins.strip_suffix('W') {
        pins = p;
        family.push('W');
    }
    let n = count(pins)?;
    let has_ep = match head.next() {
        None => false,
        Some("1EP") => true,
        Some(_) => return None,
    };
    if head.next().is_some() {
        return None;
    }
    let (bw, bl) = mm2(tokens.next()?, "")?;
    let pitch = mm(tokens.next()?, "P")?;
    let ep = match tokens.next() {
        None => None,
        Some(t) => Some(mm2(t, "EP")?),
    };
    if tokens.next().is_some() || has_ep != ep.is_some() {
        return None;
    }
    Some(IcName { family, n, bw, bl, pitch, ep })
}

/// Adds the exposed pad, numbered after the last pin.
fn exposed_pad(b: &mut B, n: usize, ep: Option<(f64, f64)>) {
    if let Some((w, h)) = ep {
        b.smd_rect(n + 1, 0.0, 0.0, w, h);
        b.paste_windows();
    }
}

fn ep_text(ep: Option<(f64, f64)>) -> String {
    ep.map(|(w, h)| format!(", exposed pad {} x {} mm", num(w), num(h))).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Gull-wing small-outline packages
// ---------------------------------------------------------------------------------------------

/// Land pattern of one lead frame: family, body width, pitch, then pin count and body length
/// when the pattern is specific to one package (0 = any), then the distance of the pad centres
/// from the centre line, the pad length and the pad width.
///
/// The lands are the IPC-7351 nominal patterns for the JEDEC/EIAJ lead frames: narrow SOIC is
/// MS-012 (lead span 6.0 mm), wide SOIC MS-013 (10.3 mm), TSSOP MO-153 (body + 2.0 mm), SSOP
/// 5.3 mm MO-150 (7.8 mm), MSOP MO-187 (4.9 mm).
type SoLand = (&'static str, f64, f64, usize, f64, f64, f64, f64);

const SO_LANDS: &[SoLand] = &[
    ("SOIC", 3.9, 1.27, 0, 0.0, 2.475, 1.95, 0.6),
    ("SOIC", 3.9, 1.0, 0, 0.0, 2.6625, 1.575, 0.6),
    ("SOIC", 5.3, 1.27, 8, 5.3, 3.5875, 1.625, 0.65),
    ("SOIC", 5.3, 1.27, 8, 6.2, 3.5, 1.9, 0.6),
    ("SOIC", 7.5, 1.27, 8, 5.85, 5.325, 1.8, 0.6),
    ("SOIC", 4.55, 1.27, 0, 0.0, 3.25, 1.6, 0.55),
    ("SOICW", 7.5, 1.27, 0, 0.0, 4.65, 2.05, 0.6),
    ("SOICW", 7.5, 1.27, 20, 15.4, 4.625, 2.0, 0.6),
    ("SOICW", 7.5, 1.27, 28, 18.7, 4.8, 1.8, 0.6),
    ("SOICW", 5.3, 1.27, 16, 10.2, 3.25, 2.4, 0.6),
    ("SO", 3.9, 1.27, 0, 0.0, 2.575, 1.75, 0.6),
    ("SO", 3.9, 1.27, 14, 8.65, 2.475, 1.95, 0.6),
    ("SO", 5.3, 1.27, 0, 0.0, 3.4625, 1.975, 0.6),
    ("SSOP", 5.3, 0.65, 0, 0.0, 3.5, 1.9, 0.4),
    ("SSOP", 5.3, 0.65, 16, 6.2, 3.4125, 1.775, 0.5),
    ("SSOP", 3.9, 0.635, 0, 0.0, 2.6, 1.2, 0.4),
    ("SSOP", 3.9, 0.635, 16, 4.9, 2.625, 1.65, 0.4),
    ("SSOP", 4.4, 0.65, 20, 6.5, 2.875, 1.55, 0.4),
    ("SSOP", 7.5, 0.635, 0, 0.0, 4.7, 1.2, 0.4),
    ("QSOP", 3.9, 0.635, 0, 0.0, 2.6375, 1.625, 0.4),
    ("TSSOP", 4.4, 0.65, 0, 0.0, 2.8625, 1.475, 0.4),
    ("TSSOP", 4.4, 0.5, 0, 0.0, 2.8625, 1.475, 0.3),
    ("TSSOP", 4.4, 0.4, 0, 0.0, 2.8625, 1.475, 0.25),
    ("TSSOP", 4.4, 0.5, 44, 11.2, 2.85, 1.1, 0.285),
    ("TSSOP", 6.1, 0.65, 0, 0.0, 3.7125, 1.475, 0.4),
    ("TSSOP", 6.1, 0.5, 0, 0.0, 3.7125, 1.475, 0.3),
    ("TSSOP", 6.1, 0.4, 0, 0.0, 3.7125, 1.475, 0.25),
    ("TSSOP", 8.0, 0.65, 0, 0.0, 4.6625, 1.475, 0.4),
    ("TSSOP", 8.0, 0.5, 0, 0.0, 4.6625, 1.475, 0.3),
    ("TSSOP", 8.0, 0.4, 0, 0.0, 4.6625, 1.475, 0.25),
    ("TSSOP", 3.0, 0.5, 10, 3.0, 2.15, 1.45, 0.3),
    ("TSSOP", 3.0, 0.65, 8, 3.0, 2.15, 1.1, 0.4),
    ("MSOP", 3.0, 0.65, 8, 3.0, 2.1125, 1.625, 0.4),
    ("MSOP", 3.0, 0.5, 10, 3.0, 2.1, 1.5, 0.35),
    ("MSOP", 3.0, 0.65, 12, 4.039, 2.15, 1.45, 0.4),
    ("MSOP", 3.0, 0.5, 16, 4.039, 2.15, 1.45, 0.3),
    ("VSSOP", 3.0, 0.65, 8, 3.0, 2.1125, 1.625, 0.5),
    ("VSSOP", 2.3, 0.5, 8, 2.0, 1.4, 1.25, 0.35),
];

fn so_land(family: &str, n: usize, bw: f64, bl: f64, pitch: f64) -> Option<(f64, f64, f64)> {
    let rows = || SO_LANDS.iter().filter(|r| r.0 == family && same(r.1, bw) && same(r.2, pitch));
    let hit = rows().find(|r| r.3 == n && same(r.4, bl)).or_else(|| rows().find(|r| r.3 == 0))?;
    Some((hit.5, hit.6, hit.7))
}

/// `SOIC-8_3.9x4.9mm_P1.27mm`, `TSSOP-20_4.4x6.5mm_P0.65mm`, `SSOP-28_5.3x10.2mm_P0.65mm`,
/// `MSOP-10_3x3mm_P0.5mm`, `HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3.4x5mm` ...
pub(crate) fn small_outline(name: &str) -> Option<B> {
    let ic = parse(name)?;
    // Thermally enhanced variants share the lead frame of the plain package.
    let family = match ic.family.as_str() {
        "HTSSOP" if ic.ep.is_some() => "TSSOP",
        f => f,
    };
    let (cx, len, wid) = so_land(family, ic.n, ic.bw, ic.bl, ic.pitch)?;
    let per = ic.n / 2;
    let span = (per as f64 - 1.0) * ic.pitch;
    if ic.n < 4 || ic.n % 2 != 0 || span + wid > ic.bl + 0.3 || ic.bl > span + 6.5 {
        return None;
    }
    if let Some((w, h)) = ic.ep {
        if w > 2.0 * (cx - len / 2.0) - 0.3 || h > ic.bl + 0.5 {
            return None;
        }
    }
    let shown = ic.family.trim_end_matches('W');
    let wide = if ic.family.ends_with('W') { " wide" } else { "" };
    let mut b = B::new(format!(
        "{shown}{wide}, {} pins, body {} x {} mm, pitch {} mm{}",
        ic.n,
        num(ic.bw),
        num(ic.bl),
        num(ic.pitch),
        ep_text(ic.ep)
    ));
    dual_row(&mut b, ic.n, ic.pitch, cx, len, wid);
    exposed_pad(&mut b, ic.n, ic.ep);
    b.body_ic(-ic.bw / 2.0, -ic.bl / 2.0, ic.bw / 2.0, ic.bl / 2.0);
    Some(b.done(0.25))
}

// ---------------------------------------------------------------------------------------------
// QFP
// ---------------------------------------------------------------------------------------------

/// Pad width of a gull-wing lead for a pitch.
fn qfp_pad_width(pitch: f64) -> Option<f64> {
    [(0.4, 0.25), (0.5, 0.3), (0.65, 0.4), (0.8, 0.55), (1.0, 0.6)].iter().find(|p| same(p.0, pitch)).map(|p| p.1)
}

/// Packages whose leads differ from the JEDEC MS-026 foot the rule below assumes: family,
/// pins, body, pitch, then distance of the pad centres from the centre and pad length.
const QFP_SPECIAL: &[(&str, usize, f64, f64, f64, f64)] = &[
    ("LQFP", 64, 10.0, 0.5, 5.675, 1.55),
    ("LQFP", 80, 12.0, 0.5, 6.6875, 1.475),
    ("LQFP", 36, 7.0, 0.65, 4.2125, 1.475),
    ("LQFP", 100, 14.0, 0.5, 7.675, 1.6),
    ("LQFP", 80, 14.0, 0.65, 7.675, 1.55),
    ("LQFP", 52, 14.0, 1.0, 7.675, 1.55),
];

/// `LQFP-48_7x7mm_P0.5mm`, `TQFP-32_7x7mm_P0.8mm`, `LQFP-64-1EP_10x10mm_P0.5mm_EP6.5x6.5mm`.
pub(crate) fn qfp(name: &str) -> Option<B> {
    let ic = parse(name)?;
    if !same(ic.bw, ic.bl) || ic.n % 4 != 0 || ic.n < 16 {
        return None;
    }
    let body = ic.bw;
    let wid = qfp_pad_width(ic.pitch)?;
    // MS-026 (LQFP/TQFP): lead span = body + 2.0 mm with a 0.6 mm foot; the nominal land runs
    // from 0.075 mm inside the body edge to 1.4 mm outside.
    if !matches!(ic.family.as_str(), "LQFP" | "TQFP") {
        return None;
    }
    let (mut cx, mut len) = (body / 2.0 + 0.6625, 1.475);
    if ic.ep.is_none() {
        if let Some(s) = QFP_SPECIAL.iter().find(|s| s.0 == ic.family && s.1 == ic.n && same(s.2, body) && same(s.3, ic.pitch)) {
            (cx, len) = (s.4, s.5);
        }
    }
    let per = ic.n / 4;
    let span = (per as f64 - 1.0) * ic.pitch;
    if span + wid > body - 0.3 || span < 0.6 * body {
        return None;
    }
    if let Some((w, h)) = ic.ep {
        if w.max(h) > body - 0.5 {
            return None;
        }
    }
    let mut b = B::new(format!("{}, {} pins, body {} x {} mm, pitch {} mm{}", ic.family, ic.n, num(body), num(body), num(ic.pitch), ep_text(ic.ep)));
    quad(&mut b, per, per, ic.pitch, cx, cx, len, wid);
    exposed_pad(&mut b, ic.n, ic.ep);
    b.body_ic(-body / 2.0, -body / 2.0, body / 2.0, body / 2.0);
    Some(b.done(0.25))
}

// ---------------------------------------------------------------------------------------------
// QFN and DFN
// ---------------------------------------------------------------------------------------------

/// Pad width of a no-lead terminal for a pitch (JEDEC MO-220/MO-229 terminal widths).
fn nolead_pad_width(pitch: f64) -> Option<f64> {
    [(0.4, 0.2), (0.45, 0.25), (0.5, 0.25), (0.65, 0.3), (0.8, 0.35), (0.95, 0.4), (1.0, 0.4)].iter().find(|p| same(p.0, pitch)).map(|p| p.1)
}

/// `QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm`, `VQFN-32-1EP_5x5mm_P0.5mm_EP3.1x3.1mm`.
///
/// The land is the IPC-7351 nominal pattern for a 0.4 mm terminal (JEDEC MO-220): it runs from
/// 0.475 mm inside the body edge to 0.375 mm outside. Packages with longer or shorter terminals
/// share these names; their lands differ by up to about 0.1 mm at the inner end.
pub(crate) fn qfn(name: &str) -> Option<B> {
    let ic = parse(name)?;
    if !matches!(ic.family.as_str(), "QFN" | "VQFN" | "WQFN" | "UQFN" | "TQFN" | "HVQFN") {
        return None;
    }
    if !same(ic.bw, ic.bl) || ic.n % 4 != 0 || ic.n < 12 {
        return None;
    }
    let body = ic.bw;
    let wid = nolead_pad_width(ic.pitch)?;
    let per = ic.n / 4;
    let span = (per as f64 - 1.0) * ic.pitch;
    if span + wid > body - 0.6 || span < 0.3 * body {
        return None;
    }
    let outer = body / 2.0 + 0.375;
    // Keep the end pads of neighbouring sides 0.15 mm apart.
    let inner = (body / 2.0 - 0.475).max(span / 2.0 + wid / 2.0 + 0.15);
    let len = outer - inner;
    if len < 0.5 {
        return None;
    }
    let cx = (outer + inner) / 2.0;
    if let Some((w, h)) = ic.ep {
        if w.max(h) / 2.0 > inner - 0.15 {
            return None;
        }
    }
    let mut b = B::new(format!("{}, {} pins, body {} x {} mm, pitch {} mm{}", ic.family, ic.n, num(body), num(body), num(ic.pitch), ep_text(ic.ep)));
    quad(&mut b, per, per, ic.pitch, cx, cx, len, wid);
    exposed_pad(&mut b, ic.n, ic.ep);
    b.body_ic(-body / 2.0, -body / 2.0, body / 2.0, body / 2.0);
    Some(b.done(0.25))
}

/// `DFN-8-1EP_3x3mm_P0.65mm_EP1.5x2.25mm`: terminals on the left and right sides.
pub(crate) fn dfn(name: &str) -> Option<B> {
    let ic = parse(name)?;
    if !matches!(ic.family.as_str(), "DFN" | "WDFN" | "UDFN" | "TDFN" | "VDFN") {
        return None;
    }
    if ic.n % 2 != 0 || ic.n < 4 || ic.bw < 1.5 {
        return None;
    }
    let wid = nolead_pad_width(ic.pitch)?;
    let per = ic.n / 2;
    let span = (per as f64 - 1.0) * ic.pitch;
    if span + wid > ic.bl || span < 0.3 * ic.bl {
        return None;
    }
    // 0.4 mm terminals on bodies from 2.5 mm, 0.3 mm on smaller ones.
    let (cx, len) = if ic.bw >= 2.5 { (ic.bw / 2.0 - 0.05, 0.85) } else { (ic.bw / 2.0, 0.7) };
    if let Some((w, h)) = ic.ep {
        if w / 2.0 > cx - len / 2.0 - 0.15 || h > ic.bl + 0.2 {
            return None;
        }
    }
    let mut b = B::new(format!("{}, {} pins, body {} x {} mm, pitch {} mm{}", ic.family, ic.n, num(ic.bw), num(ic.bl), num(ic.pitch), ep_text(ic.ep)));
    dual_row(&mut b, ic.n, ic.pitch, cx, len, wid);
    exposed_pad(&mut b, ic.n, ic.ep);
    b.body_ic(-ic.bw / 2.0, -ic.bl / 2.0, ic.bw / 2.0, ic.bl / 2.0);
    Some(b.done(0.25))
}

// ---------------------------------------------------------------------------------------------
// DIP
// ---------------------------------------------------------------------------------------------

/// `DIP-16_W7.62mm`, with the optional suffixes `_LongPads`, `_Socket` and `_Socket_LongPads`.
/// The origin is pin 1, as for all through-hole parts.
pub(crate) fn dip(name: &str) -> Option<B> {
    let mut tokens = name.split('_');
    let n = count(tokens.next()?.strip_prefix("DIP-")?)?;
    let w = mm(tokens.next()?, "W")?;
    let rest: Vec<&str> = tokens.collect();
    let (socket, long) = match rest.as_slice() {
        [] => (false, false),
        ["LongPads"] => (false, true),
        ["Socket"] => (true, false),
        ["Socket", "LongPads"] => (true, true),
        _ => return None,
    };
    if n % 2 != 0 || !(4..=64).contains(&n) || ![7.62, 10.16, 15.24, 22.86, 25.4].iter().any(|v| same(*v, w)) {
        return None;
    }
    let per = n / 2;
    let last = (per as f64 - 1.0) * 2.54;
    let (pw, ph) = if long { (2.4, 1.6) } else { (1.6, 1.6) };
    let mut b = B::new(format!(
        "DIP{}, {n} pins, row spacing {} mm ({} mil), pitch 2.54 mm{}",
        if socket { " socket" } else { "" },
        num(w),
        num((w / 0.0254).round()),
        if long { ", long pads" } else { "" }
    ));
    b.tht_row(1, per, 0.0, 0.0, 0.0, 2.54, pw, ph, 0.8);
    b.tht_row(per + 1, per, w, last, 0.0, -2.54, pw, ph, 0.8);
    // The body is 1.27 mm narrower than the row spacing; a socket frame is wider than the rows.
    let (x0, x1) = if socket { (-1.27, w + 1.27) } else { (0.635, w - 0.635) };
    let (y0, y1) = if socket { (-1.33, last + 1.33) } else { (-1.27, last + 1.27) };
    b.line("fab", &[(x0 + 1.0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0 + 1.0)], true);
    b.silk_box(x0, y0, x1, y1);
    Some(b.done(0.25))
}
