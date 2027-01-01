//! A board as a `.PcbDoc` file.
//!
//! The lengths of the records and the numbers in front of the rules follow what AltiumSharp (MIT)
//! has found in files that Altium wrote.

use super::records::{block, text_block, Bin, List};
use super::schematic::{part_id, unique_id, unique_path, Names};
use crate::board::footprint::seen_from_behind;
use crate::board::raw::layer;
use crate::cfb::Builder;
use crate::notes::Notes;
use crate::text::to_altium;
use electura_core::board::{footprint_box, pad_nets, wildcard_match};
use electura_core::geom::{point_in_polygon, points_box};
use electura_core::netlist::netlist;
use electura_core::pour::THERMAL;
use electura_core::shape::{self, Piece, Ring};
use electura_core::{Board, BoardComponent, BoardSide, Fill, Footprint, Graphic, Pad, PadKind, PadShape, Project, Thermal};
use std::collections::BTreeMap;

type P = [f64; 2];

const NONE: u16 = 0xFFFF;
const TOP_ASSEMBLY: u8 = 69;
const TOP_COURTYARD: u8 = 71;
/// The board starts this far from the corner of Altium's work space.
const MARGIN: f64 = 25.4;

/// The name of a footprint in Altium from its id here.
pub fn pattern(id: &str) -> String {
    id.rsplit(':').next().unwrap_or(id).trim().to_string()
}

/// How a layer is called in lists of properties.
fn layer_name(l: u8) -> String {
    match l {
        layer::TOP => "TOP".into(),
        layer::BOTTOM => "BOTTOM".into(),
        2..=31 => format!("MID{}", l - 1),
        layer::TOP_SILK => "TOPOVERLAY".into(),
        layer::BOTTOM_SILK => "BOTTOMOVERLAY".into(),
        layer::KEEPOUT => "KEEPOUT".into(),
        layer::FIRST_MECHANICAL..=layer::LAST_MECHANICAL => format!("MECHANICAL{}", l - layer::FIRST_MECHANICAL + 1),
        _ => "MULTILAYER".into(),
    }
}

/// The number that newer versions have for a layer.
fn new_number(l: u8) -> u32 {
    match l {
        layer::BOTTOM => 0x0100_FFFF,
        1..=31 => 0x0100_0000 + u32::from(l),
        33..=38 => 0x0103_0006 + u32::from(l - 33),
        layer::KEEPOUT => 0x0103_000D,
        layer::FIRST_MECHANICAL..=layer::LAST_MECHANICAL => 0x0102_0001 + u32::from(l - layer::FIRST_MECHANICAL),
        _ => 0x0103_000F,
    }
}

/// The number before a rule says its kind a second time; Altium does not take one that is wrong.
fn rule_number(kind: &str) -> u16 {
    match kind {
        "Width" => 2,
        "RoutingVias" => 11,
        "MinimumAnnularRing" => 19,
        "PolygonConnect" => 20,
        "ComponentClearance" => 24,
        "HoleSize" => 42,
        "DiffPairsRouting" => 51,
        "HoleToHoleClearance" => 52,
        "SilkToSolderMaskClearance" => 54,
        "BoardOutlineClearance" => 63,
        _ => 0,
    }
}

/// What several things have in common.
#[derive(Clone, Copy)]
struct Head {
    layer: u8,
    net: u16,
    component: u16,
    locked: bool,
    keepout: bool,
    /// As [`crate::board::raw::Item::keeps`].
    keeps: u8,
}

impl Head {
    fn on(layer: u8) -> Head {
        Head { layer, net: NONE, component: NONE, locked: false, keepout: false, keeps: 31 }
    }

    fn bin(self) -> Bin {
        let flags = 0x08 | if self.locked { 0 } else { 0x04 } | if self.keepout { 0x200 } else { 0 };
        Bin::default().u8(self.layer).u16(flags).u16(self.net).u16(NONE).u16(self.component).u32(u32::MAX)
    }
}

/// Everything in one stream.
#[derive(Default)]
struct Stream {
    count: u32,
    data: Vec<u8>,
}

impl Stream {
    fn add(&mut self, record: Vec<u8>) {
        self.count += 1;
        self.data.extend(record);
    }
}

struct Writer<'a> {
    nets: Vec<String>,
    names: &'a mut Names,
    streams: BTreeMap<&'static str, Stream>,
    texts: u32,
    copper: usize,
    shift: P,
    notes: &'a mut Notes,
}

/// Where an arc begins and ends as Altium counts: counter-clockwise, with y up.
fn angles(a: &shape::Arc) -> [f64; 2] {
    let at = |p: P| (-(p[1] - a.centre[1])).atan2(p[0] - a.centre[0]).to_degrees().rem_euclid(360.0);
    if a.angle > 0.0 { [at(a.to), at(a.from)] } else { [at(a.from), at(a.to)] }
}

/// A number the way Altium writes angles: ` 9.00000000000000E+0001`.
fn long(v: f64) -> String {
    let text = format!("{v:.14E}");
    let (digits, power) = text.split_once('E').unwrap_or((&text, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    format!(" {digits}E{}{:04}", if power < 0 { '-' } else { '+' }, power.abs())
}

pub fn board(p: &Project, b: &Board, find: &dyn Fn(&str) -> Option<Footprint>, names: &mut Names, notes: &mut Notes) -> Vec<u8> {
    // Altium counts from the lower left corner and has no places below nothing.
    let mut all = shape::outline(b).into_owned();
    all.extend(b.components.iter().map(|c| [c.x, c.y]));
    all.extend(b.zones.iter().flat_map(|z| z.outline.iter().copied()));
    all.extend(b.tracks.iter().flat_map(|t| t.points().into_owned()));
    let r = if all.is_empty() { [0.0; 4] } else { points_box(&all) };
    let shift = [MARGIN - r[0], -MARGIN - r[3]];
    let copper = b.stackup.copper.len().clamp(2, 32);
    let mut w = Writer { nets: Vec::new(), names, streams: BTreeMap::new(), texts: 0, copper, shift, notes };
    if b.stackup.copper.len() > 32 {
        w.notes.say("Altium has 32 copper layers; what is on further ones is on the last.");
    }

    let list = netlist(p);
    let of_pad = pad_nets(&list);
    let all_nets: std::collections::BTreeSet<&str> =
        of_pad.values().chain(b.tracks.iter().map(|t| &t.net)).chain(b.vias.iter().map(|v| &v.net)).chain(b.zones.iter().map(|z| &z.net)).map(String::as_str).filter(|n| !n.is_empty()).collect();
    for n in all_nets {
        w.nets.push(n.to_string());
        let name = to_altium(&w.names.get(n));
        let l = common("TOP", false).set("NAME", name).bool("VISIBLE", true).set("COLOR", 65_535).bool("LOOPREMOVAL", true).set("UNIQUEID", unique_id(&format!("net {n}")));
        w.list("Nets6", l);
    }

    for (i, c) in b.components.iter().enumerate() {
        let part = list.components.iter().find(|k| k.reference == c.reference);
        let fp = p.footprints.get(&c.footprint).cloned().or_else(|| find(&c.footprint));
        let id = part.and_then(|k| k.units.first()).and_then(|u| unique_path(p, u)).unwrap_or_default();
        w.component(i as u16, c, fp.as_ref(), part.map_or("", |k| k.value.as_str()), &id, &of_pad);
        if fp.is_none() {
            w.notes.lost.add("pads of components whose footprint is not there");
        }
    }
    w.notes.lost.many("teardrops", electura_core::teardrop::teardrops(p, &list).len());
    w.routing(b);
    w.areas(b);
    for d in &b.drawings {
        let on = match d.layer.as_str() {
            "silk-top" | "silk" => layer::TOP_SILK,
            "silk-bottom" => layer::BOTTOM_SILK,
            "fab" => TOP_ASSEMBLY,
            _ => {
                w.notes.lost.add("drawings on layers that Altium's board has no place for");
                continue;
            }
        };
        let back = on == layer::BOTTOM_SILK;
        let shape = if back { seen_from_behind(d.shape.clone()) } else { d.shape.clone() };
        w.graphic(&shape, Head::on(on), d.line_width(), &|x, y| [x, y], back);
    }
    w.rules(b);
    w.finish(b)
}

/// What every list of properties of a board begins with.
fn common(on: &str, locked: bool) -> List {
    List::default().bool("SELECTION", false).set("LAYER", on).bool("LOCKED", locked).bool("POLYGONOUTLINE", false).bool("USERROUTED", true).bool("KEEPOUT", false).set("UNIONINDEX", 0)
}

impl Writer<'_> {
    fn list(&mut self, stream: &'static str, l: List) {
        self.streams.entry(stream).or_default().add(l.block());
    }

    fn record(&mut self, stream: &'static str, r: Vec<u8>) {
        self.streams.entry(stream).or_default().add(r);
    }

    fn net(&self, name: &str) -> u16 {
        self.nets.iter().position(|n| n == name).map_or(NONE, |i| i.min(usize::from(NONE)) as u16)
    }

    /// The number of a copper layer.
    fn layer(&self, i: usize) -> u8 {
        if i + 1 >= self.copper { layer::BOTTOM } else { i as u8 + 1 }
    }

    /// A place on the board in the file.
    fn to(&self, p: P) -> P {
        [p[0] + self.shift[0], p[1] + self.shift[1]]
    }

    // --- components --------------------------------------------------------------------------------

    fn component(&mut self, index: u16, c: &BoardComponent, fp: Option<&Footprint>, value: &str, id: &str, nets: &BTreeMap<(String, String), String>) {
        let bottom = c.side == BoardSide::Bottom;
        let at = self.to([c.x, c.y]);
        let l = common(if bottom { "BOTTOM" } else { "TOP" }, c.locked)
            .bool("PRIMITIVELOCK", true)
            .mm("X", at[0])
            .mm("Y", -at[1])
            .set("PATTERN", pattern(&c.footprint))
            .bool("NAMEON", true)
            .bool("COMMENTON", false)
            .set("GROUPNUM", 0)
            .set("COUNT", 0)
            .set("ROTATION", (-c.rot).rem_euclid(360.0))
            .set("NAMEAUTOPOSITION", 0)
            .set("COMMENTAUTOPOSITION", 0)
            .set("CHANNELOFFSET", index)
            .set("SOURCEDESIGNATOR", &c.reference)
            .set("SOURCEUNIQUEID", id)
            .set("SOURCEFOOTPRINTLIBRARY", "Electura.PcbLib")
            .set("UNIQUEID", part_id("board", &c.reference));
        self.list("Components6", l);

        let head = Head { component: index, ..Head::on(layer::TOP) };
        let silk = if bottom { layer::BOTTOM_SILK } else { layer::TOP_SILK };
        let place = |x: f64, y: f64| <[f64; 2]>::from(c.transform(x, y));
        // Its name above it, and its value, which is not shown.
        let r = fp.and_then(footprint_box).unwrap_or([-0.5; 4].map(|v| v * 2.0));
        let corners = points_box(&[place(r[0], r[1]), place(r[2], r[1]), place(r[2], r[3]), place(r[0], r[3])]);
        let mid = (corners[0] + corners[2]) / 2.0;
        self.text(&c.reference, [mid, corners[1] - 0.8], 1.0, 0.15, 0.0, Head { layer: silk, ..head }, bottom, Role::Designator);
        self.text(value, [mid, corners[3] + 0.8], 1.0, 0.15, 0.0, Head { layer: silk, ..head }, bottom, Role::Comment);

        let Some(fp) = fp else { return };
        for pad in &fp.pads {
            let net = nets.get(&(c.reference.clone(), pad.number.clone())).map_or(NONE, |n| self.net(n));
            self.pad(pad, c, Head { net, ..head });
        }
        for g in &fp.graphics {
            let on = match g.layer.as_str() {
                "silk" | "silk-top" => silk,
                "silk-bottom" => if bottom { layer::TOP_SILK } else { layer::BOTTOM_SILK },
                "fab" => TOP_ASSEMBLY + u8::from(bottom),
                "courtyard" => TOP_COURTYARD + u8::from(bottom),
                _ => {
                    self.notes.lost.add("edges of the board that are drawn in a footprint");
                    continue;
                }
            };
            self.graphic(&g.shape, Head { layer: on, ..head }, g.line_width(), &place, bottom);
        }
    }

    fn pad(&mut self, pad: &Pad, c: &BoardComponent, head: Head) {
        let bottom = c.side == BoardSide::Bottom;
        let through = pad.kind != PadKind::Smd;
        let on = match (through, bottom != (pad.side == BoardSide::Bottom)) {
            (true, _) => layer::MULTI,
            (false, true) => layer::BOTTOM,
            (false, false) => layer::TOP,
        };
        let hole = if through { pad.drill.unwrap_or(0.0) } else { 0.0 };
        let (mut w, mut h) = (pad.w, pad.h);
        let at = <[f64; 2]>::from(c.transform(pad.x, pad.y));
        let mut shape = match pad.shape {
            PadShape::Rect | PadShape::Polygon => 2,
            PadShape::Round | PadShape::Oval => 1,
            PadShape::RoundRect => 9,
        };
        if pad.shape == PadShape::Polygon && !pad.polygons.is_empty() {
            // A small pad to connect to, and its copper as areas around it.
            let inside = pad.polygons.iter().any(|q| point_in_polygon([0.0, 0.0], q));
            let side = pad.w.min(pad.h) * if inside { 0.3 } else { 0.1 };
            (w, h, shape) = if through { (hole, hole, 1) } else { (side.max(0.05), side.max(0.05), 1) };
            let (s, k) = pad.rot.to_radians().sin_cos();
            let sides = if through { vec![layer::TOP, layer::BOTTOM] } else { vec![on] };
            for q in &pad.polygons {
                let pts: Vec<P> = q.iter().map(|p| c.transform(pad.x + p[0] * k - p[1] * s, pad.y + p[0] * s + p[1] * k).into()).collect();
                sides.iter().for_each(|l| self.region(&pts, Head { layer: *l, ..head }, 0, false));
            }
            if through && self.copper > 2 {
                self.notes.simpler.add("free-form pads with a hole (their form is on the outer layers only)");
            }
        }
        if pad.kind == PadKind::Npth && shape != 2 {
            (w, h) = (w.max(hole), h.max(hole));
        }
        let radius = (pad.radius.unwrap_or(0.25) * 200.0).round().clamp(0.0, 100.0) as u8;
        let long = pad.slot.filter(|s| *s > hole + 1e-6);
        let turn = (-c.rotation_of(pad.rot)).rem_euclid(360.0);
        // How far paste and mask reach, where the pad says so itself.
        let paste = pad.paste.filter(|_| !through).map(|q| {
            // The same distance on all sides, with the area that is asked for.
            let (sum, area) = (w + h, w * h * (1.0 - q.coverage.clamp(0.0, 1.0)));
            if q.coverage <= 0.0 { -w.max(h) } else { -(sum - (sum * sum - 4.0 * area).max(0.0).sqrt()) / 4.0 }
        });
        if pad.paste.is_some_and(|q| q.cols * q.rows > 1) {
            self.notes.simpler.add("solder paste in several windows (one smaller window in Altium)");
        }
        let base = if shape == 9 { 2 } else { shape };
        let size = |b: Bin| b.mm(w).mm(h);
        let to = self.to(at);
        let main = size(size(size(Head { layer: on, ..head }.bin().at(to))))
            .mm(hole)
            .u8(base)
            .u8(base)
            .u8(base)
            .f64(turn)
            .u8(u8::from(pad.kind != PadKind::Npth))
            .up_to(67)
            .u8(1) // joined to planes by bridges
            .mm(0.254)
            .u16(4)
            .mm(0.254)
            .mm(0.508)
            .mm(0.508)
            .mm(paste.unwrap_or(0.0))
            .mm(pad.mask_margin.unwrap_or(0.1016))
            .up_to(101)
            .u8(if paste.is_some() { 2 } else { 1 })
            .u8(if pad.mask_margin.is_some() { 2 } else { 1 })
            .up_to(114)
            .u32(new_number(on))
            .up_to(162)
            .u32(i32::MAX as u32)
            .u32(i32::MAX as u32)
            .up_to(172)
            .u8(18)
            .up_to(185)
            .u8(if on == layer::MULTI { 1 } else { 3 })
            .up_to(194);
        let more = if shape == 9 || long.is_some() {
            let mut m = Bin::default();
            m = (0..29).fold(m, |m, _| m.mm(w));
            m = (0..29).fold(m, |m, _| m.mm(h));
            m = (0..29).fold(m, |m, _| m.u8(base));
            m = m.u8(0).u8(if long.is_some() { 2 } else { 0 }).mm(long.unwrap_or(0.0)).f64(if h > w { 90.0 } else { 0.0 }).zeros(8 * 32);
            let round = shape == 9;
            m = m.u8(u8::from(round));
            m = (0..32).fold(m, |m, _| m.u8(if round { 9 } else { 1 }));
            (0..32).fold(m, |m, _| m.u8(if round { radius } else { 0 })).0
        } else {
            Vec::new()
        };
        let all = [vec![2], text_block(&pad.number), text_block(""), text_block("|&|0"), block(&[0]), block(&main.0), block(&more)].concat();
        self.record("Pads6", all);
    }

    // --- things drawn ------------------------------------------------------------------------------

    fn track(&mut self, a: P, b: P, width: f64, head: Head) {
        let r = head.bin().at(self.to(a)).at(self.to(b)).mm(width).up_to(41).u32(new_number(head.layer)).up_to(49).record(4);
        self.record("Tracks6", r);
    }

    /// Angles are counter-clockwise with y up.
    fn arc(&mut self, c: P, r: f64, from: f64, to: f64, width: f64, head: Head) {
        let r = head.bin().at(self.to(c)).mm(r).f64(from).f64(to).mm(width).up_to(52).u32(new_number(head.layer)).up_to(60).record(1);
        self.record("Arcs6", r);
    }

    /// An area. `kind` 1 keeps the copper of polygons out.
    fn region(&mut self, pts: &[P], head: Head, kind: i64, cutout: bool) {
        self.region_in(Ring::new(pts, &Default::default()), head, kind, cutout);
    }

    fn region_in(&mut self, ring: Ring, head: Head, kind: i64, cutout: bool) {
        let pts = ring.points();
        if pts.len() < 3 {
            return;
        }
        let mut props = List::default().set("V7_LAYER", layer_name(head.layer)).set("NAME", " ");
        if head.keepout {
            props = props.bool("KEEPOUT", true).set("KEEPOUTRESTRICTIONS", head.keeps);
        }
        if cutout {
            props = props.bool("ISBOARDCUTOUT", true);
        }
        let props = props.set("KIND", kind).set("SUBPOLYINDEX", -1).set("UNIONINDEX", 0).set("ARCRESOLUTION", "0.5mil").bool("ISSHAPEBASED", false).set("CAVITYHEIGHT", "0mil").block();
        let start = || {
            let mut b = head.bin().zeros(5);
            b.0.extend(&props);
            b
        };
        let pts: Vec<P> = pts.iter().map(|p| self.to(*p)).collect();
        let unit = |v: f64| (v / crate::record::MM).round();
        let plain = pts.iter().fold(start().u32(pts.len() as u32), |b, p| b.f64(unit(p[0])).f64(unit(-p[1]))).record(11);
        self.record("Regions6", plain);
        // The same once more, in the form that has arcs; its first corner comes again at the end.
        let path = ring.path();
        let round = path.iter().chain(&path[..1]).fold(start().u32(path.len() as u32), |b, p| match p {
            Piece::Line([a, _]) => b.u8(0).at(self.to(*a)).zeros(28),
            Piece::Arc(a) => {
                let [from, to] = angles(a);
                b.u8(1).at(self.to(a.from)).at(self.to(a.centre)).mm(a.radius).f64(from).f64(to)
            }
        });
        let round = round.record(11);
        self.record("ShapeBasedRegions6", round);
    }

    /// A text on the middle `at` of its line, `along` which it runs: 0 with its middle there.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, at: P, size: f64, stroke: f64, along: f64, head: Head, mirrored: bool, role: Role) {
        // Altium's letters are some 0.8 of their height wide, and the place is where the text starts.
        let width = text.chars().count() as f64 * size * 0.8;
        let left = at[0] - width / 2.0 + along * width / 2.0;
        let start = self.to([if mirrored { left + width } else { left }, at[1] + size / 2.0]);
        let mut b = head.bin().at(start).mm(size).u16(1).f64(0.0).u8(u8::from(mirrored)).mm(stroke);
        b = b.u8(u8::from(role == Role::Comment)).u8(u8::from(role == Role::Designator)).up_to(46);
        b = "Arial".encode_utf16().fold(b, Bin::u16).up_to(115).u32(self.texts).up_to(226).u32(new_number(head.layer)).up_to(252);
        let r = [b.record(5), text_block(text)].concat();
        self.record("Texts6", r);
        let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        self.record("WideStrings6", [&self.texts.to_le_bytes()[..], &block(&wide)].concat());
        self.texts += 1;
    }

    fn graphic(&mut self, g: &Graphic, head: Head, width: f64, at: &dyn Fn(f64, f64) -> P, mirrored: bool) {
        let mut lines = |pts: Vec<P>, closed: bool, fill: Fill| {
            if closed && fill == Fill::Solid {
                self.region(&pts, head, 0, false);
                return;
            }
            let last = closed.then(|| [pts[pts.len() - 1], pts[0]]);
            pts.windows(2).map(|w| [w[0], w[1]]).chain(last).for_each(|[a, b]| self.track(a, b, width, head));
        };
        match g {
            Graphic::Line { pts, closed, fill, .. } if pts.len() >= 2 => lines(pts.iter().map(|p| at(p[0], p[1])).collect(), *closed && pts.len() > 2, *fill),
            Graphic::Line { .. } => {}
            Graphic::Rect { x, y, w, h, fill, .. } => lines(vec![at(*x, *y), at(x + w, *y), at(x + w, y + h), at(*x, y + h)], true, *fill),
            Graphic::Circle { cx, cy, r, fill, .. } => {
                let c = at(*cx, *cy);
                if *fill == Fill::Solid {
                    // A dot: a circle of half the size, drawn with a line that fills it.
                    self.arc(c, r / 2.0, 0.0, 360.0, *r, head);
                } else {
                    self.arc(c, *r, 0.0, 360.0, width, head);
                }
            }
            Graphic::Arc { cx, cy, r, a1, a2, .. } => {
                let c = at(*cx, *cy);
                let angle = |a: f64| {
                    let (s, k) = a.to_radians().sin_cos();
                    let p = at(cx + 100.0 * k, cy + 100.0 * s);
                    (c[1] - p[1]).atan2(p[0] - c[0]).to_degrees().rem_euclid(360.0)
                };
                let (from, to) = if mirrored { (angle(*a1), angle(*a2)) } else { (angle(*a2), angle(*a1)) };
                self.arc(c, *r, from, to, width, head);
            }
            Graphic::Text { x, y, text, size, anchor, .. } => {
                let p = at(*x, *y);
                let ahead = (at(x + 1.0, *y)[0] - p[0]).round();
                let along = match anchor.as_str() {
                    "start" => ahead,
                    "end" => -ahead,
                    _ => 0.0,
                };
                self.text(text, p, *size, width.max(size * 0.1), along, head, mirrored, Role::Text);
            }
        }
    }

    // --- copper ------------------------------------------------------------------------------------

    fn routing(&mut self, b: &Board) {
        for t in &b.tracks {
            let head = Head { net: self.net(&t.net), locked: t.locked, ..Head::on(self.layer(t.layer)) };
            for piece in t.path() {
                match &piece {
                    Piece::Line([p, q]) => self.track(*p, *q, t.width, head),
                    Piece::Arc(a) => {
                        let [from, to] = angles(a);
                        self.arc(a.centre, a.radius, from, to, t.width, head);
                    }
                }
            }
        }
        for v in &b.vias {
            let (from, to) = (self.layer(v.from.min(v.to)), if v.from.max(v.to) == 0 { layer::BOTTOM } else { self.layer(v.from.max(v.to)) });
            let head = Head { net: self.net(&v.net), locked: v.locked, ..Head::on(layer::MULTI) };
            let r = head
                .bin()
                .at(self.to([v.x, v.y]))
                .mm(v.diameter)
                .mm(v.drill)
                .u8(from)
                .u8(to)
                .u8(1)
                .mm(0.254)
                .u16(4)
                .mm(0.254)
                .mm(0.508)
                .mm(0.508)
                .mm(0.0)
                .mm(0.1016)
                .up_to(66)
                .u8(1)
                .up_to(75);
            let r = (0..32).fold(r, |r, _| r.mm(v.diameter)).u8(15).u8(0).u8(3).u8(1).up_to(242).mm(0.1016).up_to(291).u32(i32::MAX as u32).u32(i32::MAX as u32).up_to(321).record(3);
            self.record("Vias6", r);
        }
    }

    fn areas(&mut self, b: &Board) {
        // The first that is poured gets the copper: here the highest number does.
        let mut order: Vec<usize> = (0..b.zones.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(b.zones[*i].priority));
        for (rank, i) in order.into_iter().enumerate() {
            let z = &b.zones[i];
            let l = common(&layer_name(self.layer(z.layer)), z.locked)
                .bool("PRIMITIVELOCK", true)
                .set("POLYGONTYPE", "Polygon")
                .bool("POUROVER", true)
                .bool("REMOVEDEAD", true)
                .set("GRIDSIZE", "10mil")
                .set("TRACKWIDTH", "8mil")
                .set("HATCHSTYLE", "Solid")
                .bool("USEOCTAGONS", false)
                .set("MINPRIMLENGTH", "3mil");
            let l = self.outline(l, Ring::new(&z.outline, &Default::default())).bool("SHELVED", false).set("ARCRESOLUTION", "0.5mil").bool("REMOVEISLANDSBYAREA", true).set("AREATHRESHOLD", "250000000000.000000");
            let l = l.bool("REMOVENECKS", true).set("NECKWIDTHTHRESHOLD", "5mil").set("POUROVERSTYLE", 1).set("NAME", codes(&polygon_name(&z.id))).set("POURINDEX", rank).bool("IGNOREVIOLATIONS", false);
            let net = self.net(&z.net);
            self.list("Polygons6", if net == NONE { l } else { l.set("NET", net) });
        }
        if !b.zones.is_empty() {
            self.notes.say("Areas of copper are written as polygons that are not poured yet: in Altium, choose Tools > Polygon Pours > Repour All.");
        }
        for c in shape::cutout_rings(b) {
            self.region_in(c, Head::on(layer::MULTI), 0, true);
        }
        for k in &b.keepouts {
            if k.components {
                self.notes.lost.add("areas that keep components out");
            }
            if !(k.tracks || k.vias || k.copper) {
                continue;
            }
            // What only keeps polygons out is a cut-out of polygons.
            let only_copper = k.copper && !k.tracks && !k.vias;
            let kinds = u8::from(k.vias) | u8::from(k.tracks) << 1 | u8::from(k.copper) << 2;
            // Pads are not spoken of in Electura; they stay out where everything else does.
            let keeps = if kinds == 7 { 31 } else { kinds };
            let layers: Vec<u8> = match (&k.layers[..], only_copper) {
                ([], true) => vec![layer::MULTI],
                ([], false) => vec![layer::KEEPOUT],
                (some, _) => some.iter().map(|l| self.layer(*l)).collect(),
            };
            for l in layers {
                self.region(&k.outline, Head { keepout: !only_copper, keeps, ..Head::on(l) }, i64::from(only_copper), false);
            }
        }
    }

    fn outline(&self, l: List, ring: Ring) -> List {
        let path = ring.path();
        // The first corner comes again at the end.
        path.iter().chain(path.first()).enumerate().fold(l, |l, (i, piece)| {
            let p = self.to(piece.from());
            let arc = if let Piece::Arc(a) = piece { Some(a) } else { None };
            let l = l.set(&format!("KIND{i}"), u8::from(arc.is_some())).mm(&format!("VX{i}"), p[0]).mm(&format!("VY{i}"), -p[1]);
            if let Some(a) = arc {
                let (c, [from, to]) = (self.to(a.centre), angles(a));
                let l = l.mm(&format!("CX{i}"), c[0]).mm(&format!("CY{i}"), -c[1]);
                return l.set(&format!("SA{i}"), long(from)).set(&format!("EA{i}"), long(to)).mm(&format!("R{i}"), a.radius);
            }
            l.set(&format!("CX{i}"), "0mil").set(&format!("CY{i}"), "0mil").set(&format!("SA{i}"), " 0.00000000000000E+0000").set(&format!("EA{i}"), " 0.00000000000000E+0000").set(&format!("R{i}"), "0mil")
        })
    }

    // --- rules -------------------------------------------------------------------------------------

    fn rules(&mut self, b: &Board) {
        let r = &b.rules;
        let class_name = |n: &str| n.replace(['\'', '(', ')'], "_");
        for (name, c) in &r.classes {
            let l = common("TOP", false).set("NAME", class_name(name)).set("KIND", 0).bool("SUPERCLASS", false);
            let members: Vec<String> = self.nets.iter().filter(|n| c.nets.iter().any(|p| wildcard_match(p, n))).cloned().collect();
            let l = members.iter().enumerate().fold(l, |l, (i, n)| l.set(&format!("M{i}"), to_altium(&self.names.get(n))));
            self.list("Classes6", l.set("UNIQUEID", unique_id(&format!("class {name}"))));
            if c.current.is_some() {
                self.notes.lost.add("currents of net classes");
            }
        }
        for d in &r.pairs {
            let l = common("TOP", false).set("POSITIVENETNAME", to_altium(&self.names.get(&d.nets[0]))).set("NEGATIVENETNAME", to_altium(&self.names.get(&d.nets[1])));
            self.list("DifferentialPairs6", l.set("NAME", class_name(&d.name)).bool("GATHERCONTROL", false).set("UNIQUEID", unique_id(&format!("pair {}", d.name))));
        }
        self.notes.lost.many("rules for nets of equal length", r.lengths.len());

        let all = "All";
        let mut list: Vec<(&str, String, String, String, List)> = Vec::new();
        let mut add = |kind: &'static str, name: &str, one: &str, two: &str, l: List| list.push((kind, name.to_string(), one.to_string(), two.to_string(), l));
        let gap = |g: f64| List::default().mm("GAP", g).mm("GENERICCLEARANCE", g).bool("IGNOREPADTOPADCLEARANCEINFOOTPRINT", false);
        let width = |min: f64, w: f64| List::default().mm("MAXLIMIT", w.max(min) * 10.0).mm("MINLIMIT", min.min(w)).mm("PREFEREDWIDTH", w).mm("PREFERREDWIDTH", w);
        let connect = |t: Thermal| {
            let style = if t.gap == 0.0 && t.bridge == 0.0 { "Direct" } else if t.bridge == 0.0 { "NoConnect" } else { "Relief" };
            List::default().set("CONNECTSTYLE", style).mm("RELIEFCONDUCTORWIDTH", t.bridge.max(0.1)).set("RELIEFENTRIES", 4).set("POLYGONRELIEFANGLE", "90 Angle").mm("AIRGAPWIDTH", t.gap.max(0.1))
        };
        // The special ones first: the first that fits counts.
        for z in &b.zones {
            let scope = format!("InNamedPolygon('{}')", polygon_name(&z.id));
            if let Some(c) = z.clearance {
                add("Clearance", &format!("Clearance_{}", z.id), &scope, all, gap(c));
            }
            if let Some(t) = z.thermal {
                add("PolygonConnect", &format!("PolygonConnect_{}", z.id), all, &scope, connect(t));
            }
        }
        for (name, c) in &r.classes {
            let (name, scope) = (class_name(name), format!("InNetClass('{}')", class_name(name)));
            if let Some(g) = c.clearance {
                add("Clearance", &format!("Clearance_{name}"), &scope, all, gap(g));
            }
            if let Some(w) = c.track_width {
                add("Width", &format!("Width_{name}"), &scope, all, width(r.min_track_width, w));
            }
        }
        for d in &r.pairs {
            let l = List::default().mm("MAXLIMIT", d.gap * 10.0).mm("MINLIMIT", d.gap).mm("MOSTFREQGAP", d.gap).mm("PREFEREDGAP", d.gap).mm("PREFERREDGAP", d.gap);
            let l = l.mm("MINWIDTH", d.width).mm("MAXWIDTH", d.width * 10.0).mm("PREFEREDWIDTH", d.width).mm("PREFERREDWIDTH", d.width);
            add("DiffPairsRouting", &format!("DiffPair_{}", class_name(&d.name)), &format!("InDifferentialPair('{}')", class_name(&d.name)), all, l);
        }
        add("Clearance", "Clearance", all, all, gap(r.clearance));
        add("Width", "Width", all, all, width(r.min_track_width, r.track_width));
        let via = List::default().mm("WIDTH", r.via_diameter).mm("HOLEWIDTH", r.via_drill).set("VIASTYLE", "Through Hole");
        let via = via.mm("MINWIDTH", (r.min_drill + 2.0 * r.min_annular_ring).min(r.via_diameter)).mm("MINHOLEWIDTH", r.min_drill.min(r.via_drill)).mm("MAXWIDTH", r.via_diameter * 10.0).mm("MAXHOLEWIDTH", r.via_drill * 10.0);
        add("RoutingVias", "RoutingVias", all, all, via);
        add("HoleSize", "HoleSize", all, all, List::default().bool("ABSOLUTEVALUES", true).mm("MAXLIMIT", 25.4).mm("MINLIMIT", r.min_drill));
        add("MinimumAnnularRing", "MinimumAnnularRing", all, all, List::default().mm("MINIMUMRING", r.min_annular_ring));
        add("BoardOutlineClearance", "BoardOutlineClearance", all, all, gap(r.edge_clearance));
        add("ComponentClearance", "ComponentClearance", all, all, List::default().mm("GAP", r.component_clearance).mm("VERTICALGAP", 0.0).set("COLLISIONCHECKMODE", 3));
        add("PolygonConnect", "PolygonConnect", all, all, connect(THERMAL));
        if let Some(h) = r.hole_clearance {
            add("HoleToHoleClearance", "HoleToHoleClearance", all, all, List::default().mm("GAP", h).bool("ALLOWSTACKEDMICROVIAS", true));
        }
        if let Some(s) = r.silk_clearance {
            add("SilkToSolderMaskClearance", "SilkToSolderMaskClearance", all, all, List::default().mm("MINSILKSCREENTOMASKGAP", s).bool("CLEARANCETOEXPOSEDCOPPER", false));
        }
        let mut priority: BTreeMap<&str, usize> = BTreeMap::new();
        for (kind, name, one, two, own) in list {
            let n = priority.entry(kind).or_default();
            *n += 1;
            let l = common("TOP", false)
                .set("RULEKIND", kind)
                .set("NETSCOPE", if kind == "Clearance" { "DifferentNets" } else { "AnyNet" })
                .set("LAYERKIND", "SameLayer")
                .set("SCOPE1EXPRESSION", one)
                .set("SCOPE2EXPRESSION", two)
                .set("UNIQUEID", unique_id(&format!("rule {name}")))
                .set("NAME", name)
                .bool("ENABLED", true)
                .set("PRIORITY", *n)
                .set("COMMENT", " ")
                .bool("DEFINEDBYLOGICALDOCUMENT", false)
                .then(own);
            self.record("Rules6", [&rule_number(kind).to_le_bytes()[..], &l.block()].concat());
        }
    }

    // --- the file ----------------------------------------------------------------------------------

    fn finish(mut self, b: &Board) -> Vec<u8> {
        let settings = self.settings(b);
        self.list("Board6", settings);
        let mut c = Builder::default();
        // A stamp that is the same in all of them.
        let stamp: Vec<u8> = "PCB 5.0 Bi".encode_utf16().flat_map(u16::to_le_bytes).collect();
        c.add(&["FileHeader"], [&19u32.to_le_bytes()[..], &stamp].concat());
        for name in [
            "Board6", "Nets6", "Components6", "Classes6", "Rules6", "DifferentialPairs6", "Polygons6", "Pads6", "Vias6", "Tracks6", "Arcs6", "Fills6", "Texts6", "Regions6", "ShapeBasedRegions6", "WideStrings6",
            "Dimensions6", "ComponentBodies6", "ShapeBasedComponentBodies6", "BoardRegions", "Models", "Connections6", "Coordinates6", "Embeddeds6", "EmbeddedBoards6", "FromTos6", "Rooms6",
        ] {
            let s = self.streams.remove(name).unwrap_or_default();
            c.add(&[name, "Header"], s.count.to_le_bytes().to_vec());
            c.add(&[name, "Data"], s.data);
        }
        c.finish()
    }

    /// The board itself: its outline and its layers.
    fn settings(&self, b: &Board) -> List {
        let corner = self.to([0.0, 0.0]);
        let l = List::default()
            .bool("SELECTION", false)
            .set("LAYER", "UNKNOWN")
            .bool("LOCKED", false)
            .bool("POLYGONOUTLINE", false)
            .bool("USERROUTED", true)
            .bool("KEEPOUT", false)
            .set("UNIONINDEX", 0)
            .set("FILENAME", "Electura.PcbDoc")
            .set("KIND", "Protel_Advanced_PCB")
            .set("VERSION", "5.01")
            .mm("ORIGINX", corner[0])
            .mm("ORIGINY", -corner[1])
            .set("BIGVISIBLEGRIDSIZE", "1000000.000")
            .set("VISIBLEGRIDSIZE", "100000.000")
            .set("SNAPGRIDSIZE", "50000.000000")
            .set("DISPLAYUNIT", 0);
        let mut l = self.outline(l, shape::outline_ring(b));
        let copper: Vec<(u8, &str, f64)> = b.stackup.copper.iter().take(self.copper).enumerate().map(|(i, c)| (self.layer(i), c.name.as_str(), c.thickness_um / 1000.0)).collect();
        let sum: f64 = copper.iter().map(|c| c.2).sum();
        let between = ((b.stackup.thickness - sum) / (self.copper - 1) as f64).max(0.05);
        let name = |n: u8| match n {
            layer::TOP => "Top Layer".to_string(),
            layer::BOTTOM => "Bottom Layer".to_string(),
            2..=31 => format!("Mid-Layer {}", n - 1),
            layer::TOP_SILK => "Top Overlay".into(),
            layer::BOTTOM_SILK => "Bottom Overlay".into(),
            35 => "Top Paste".into(),
            36 => "Bottom Paste".into(),
            37 => "Top Solder".into(),
            38 => "Bottom Solder".into(),
            layer::FIRST_PLANE..=layer::LAST_PLANE => format!("Internal Plane {}", n - layer::FIRST_PLANE + 1),
            55 => "Drill Guide".into(),
            layer::KEEPOUT => "Keep-Out Layer".into(),
            TOP_ASSEMBLY => "Top Assembly".into(),
            70 => "Bottom Assembly".into(),
            TOP_COURTYARD => "Top Courtyard".into(),
            72 => "Bottom Courtyard".into(),
            layer::FIRST_MECHANICAL..=layer::LAST_MECHANICAL => format!("Mechanical {}", n - layer::FIRST_MECHANICAL + 1),
            73 => "Drill Drawing".into(),
            layer::MULTI => "Multi-Layer".into(),
            75 => "Connections".into(),
            76 => "Background".into(),
            77 => "DRC Error Markers".into(),
            78 => "Selections".into(),
            79 => "Visible Grid 1".into(),
            80 => "Visible Grid 2".into(),
            81 => "Pad Holes".into(),
            _ => "Via Holes".into(),
        };
        for n in 1..=82u8 {
            let at = copper.iter().position(|c| c.0 == n);
            let near = |i: Option<usize>| i.and_then(|i| copper.get(i)).map_or(0, |c| c.0);
            let k = |s: &str| format!("LAYER{n}{s}");
            let last = at.is_some_and(|i| i + 1 == copper.len());
            l = l
                .set(&k("NAME"), at.map(|i| copper[i].1.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| name(n)))
                .set(&k("PREV"), near(at.and_then(|i| i.checked_sub(1))))
                .set(&k("NEXT"), near(at.map(|i| i + 1)))
                .bool(&k("MECHENABLED"), (TOP_ASSEMBLY..=layer::LAST_MECHANICAL).contains(&n))
                .mm(&k("COPTHICK"), at.map_or(0.035, |i| copper[i].2))
                .set(&k("DIELTYPE"), u8::from(at.is_some() && !last))
                .set(&k("DIELCONST"), "4.800")
                .mm(&k("DIELHEIGHT"), between)
                .set(&k("DIELMATERIAL"), "FR-4");
        }
        l
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Text,
    Designator,
    Comment,
}

fn polygon_name(id: &str) -> String {
    format!("Polygon {id}")
}

/// A name as the numbers of its characters.
fn codes(text: &str) -> String {
    text.encode_utf16().map(|u| u.to_string()).collect::<Vec<_>>().join(",")
}
