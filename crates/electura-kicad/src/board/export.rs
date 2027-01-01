//! Electura board → `.kicad_pcb` (the KiCad 8 format, which KiCad 8, 9 and 10 read).
//!
//! Written: the copper layers with their names and thicknesses, the nets that appear on the
//! board, every component as a footprint with its pads and drawings, tracks as segments and arcs, vias,
//! zone outlines with their clearance, priority and thermal bridges (KiCad fills them: press B, or
//! `kicad-cli pcb drc --refill-zones`), keep-out areas, text and drawings on the board, and the
//! board outline and its cut-outs on `Edge.Cuts`. Teardrops are written as settings and as copper, see
//! [`super::teardrops`]. What came from KiCad and has no counterpart in
//! Electura is written as it was, see [`crate::kept`], and the configurations of the project as
//! KiCad 10's variants.
//!
//! The design rules and net classes are not in this file: KiCad keeps them in the project file,
//! see [`crate::project`].

use std::collections::{BTreeMap, BTreeSet};

use super::import::{xy, Edges};
use super::{copper_layer_name, default_layer_name, drawings, r6, teardrops};
use crate::footprint::contents;
use crate::kept::{self, Place};
use crate::net_names::kicad_names;
use crate::schematic::other_fields;
use crate::util::{atom, node, norm_deg, num, nums, string, uuid_from, yes_no};
use electura_core::trace::arc_points;
use electura_core::board::{footprint_box, pad_nets, rotate, Shape};
use electura_core::geom::{centroid, convex_pieces, margin_inside, signed_area2};
use electura_core::netlist::{netlist, Component};
use crate::variants::{variant_nodes, variants, Variant};
use electura_core::pour;
use electura_core::sexpr::{self, Sexpr};
use electura_core::shape::{self, Piece};
use electura_core::teardrop::{self, settings};
use electura_core::{Board, BoardComponent, BoardSide, Drawing, Fill, Footprint, FootprintGraphic, Graphic, Pad, PadKind, PadShape, Project};

/// The project's board as a KiCad `.kicad_pcb` file (format version 20240108, KiCad 8).
///
/// Pads get the net the schematic gives them, and nets the names KiCad has for them in the
/// exported schematic (`GND`, `/SDA`, `Net-(D1-A)`), see [`crate::net_names`].
/// Fails when the project has no board, when the number of copper layers is odd (KiCad does not
/// load such a board; a board with one copper layer becomes one with an unused `B.Cu`), or when
/// a track, via or zone is on a copper layer the stackup does not have.
pub fn export_board(project: &Project) -> Result<String, String> {
    let board = project.board.as_ref().ok_or_else(|| "the project has no board".to_string())?;
    let layers = board.stackup.copper.len().max(1);
    if layers > 32 || (layers > 1 && layers % 2 == 1) {
        return Err(format!("the board has {layers} copper layers; KiCad boards have an even number of them, 32 at most"));
    }
    let netlist = netlist(project);
    let pad_net = pad_nets(&netlist);
    let nets = net_table(project, board, &netlist, &pad_net);
    let mut variants = variants(project);
    variants.retain(|v| v.on_board);
    let ctx = Ctx { project, board, layers, nets, pad_net, names: kicad_names(project, &netlist), variants };

    let mut items = vec![
        nums("version", &[20_240_108.0]),
        node("generator", vec![string("electura")]),
        node("generator_version", vec![string("8.0")]),
        node("general", vec![nums("thickness", &[r6(board.stackup.thickness)]), yes_no("legacy_teardrops", false)]),
        node("paper", vec![string(paper(board))]),
        node("title_block", vec![node("title", vec![string(&project.name)])]),
        ctx.layers_node(),
        node("setup", vec![ctx.stackup_node(), nums("pad_to_mask_clearance", &[0.0])]),
    ];
    items.push(node("net", vec![num(0.0), string("")]));
    let mut by_code: Vec<(&String, &usize)> = ctx.nets.iter().collect();
    by_code.sort_by_key(|(_, code)| **code);
    for (name, code) in by_code {
        items.push(node("net", vec![num(*code as f64), string(ctx.name(name))]));
    }

    if !ctx.variants.is_empty() {
        items.push(node("variants", ctx.variants.iter().map(|v| node("variant", vec![node("name", vec![string(&v.name)])])).collect()));
    }

    let values: BTreeMap<&str, &Component> = netlist.components.iter().map(|c| (c.reference.as_str(), c)).collect();
    for comp in &board.components {
        items.push(ctx.footprint_node(comp, values.get(comp.reference.as_str()).copied()));
    }

    let edge = |ring: shape::Ring, id: &str| -> Vec<Sexpr> {
        let on_edge = |tag: &str, what: Vec<Sexpr>, tail: Vec<Sexpr>, id: &str| node(tag, [what, vec![stroke(0.05)], tail, vec![node("layer", vec![string("Edge.Cuts")]), ctx.uuid(id)]].concat());
        let point = |tag: &str, p: [f64; 2]| nums(tag, &[r6(p[0]), r6(p[1])]);
        let empty = || vec![node("fill", vec![atom("none")])];
        if ring.shape.is_plain() {
            return vec![on_edge("gr_poly", vec![points(ring.pts)], empty(), id)];
        }
        if let Some((c, d)) = ring.circle() {
            return vec![on_edge("gr_circle", vec![point("center", c), point("end", [c[0] + d / 2.0, c[1]])], empty(), id)];
        }
        let ids = (0..).map(|n| format!("{id}|{n}"));
        ring.path()
            .iter()
            .zip(ids)
            .map(|(piece, id)| match piece {
                Piece::Line([a, b]) => on_edge("gr_line", vec![point("start", *a), point("end", *b)], Vec::new(), &id),
                Piece::Arc(a) => on_edge("gr_arc", vec![point("start", a.from), point("mid", a.middle()), point("end", a.to)], Vec::new(), &id),
            })
            .collect()
    };
    let kept_edges = kept::read(&board.foreign, kept::EDGES);
    let from_kept = Edges::read(&kept_edges);
    // Unchanged since it came from KiCad.
    let same = |kept: &shape::Drawn, now: shape::Ring| kept.pts == now.pts && kept.shape == *now.shape || now.shape.is_plain() && kept.ring().in_short_lines(now.pts);
    let now: Vec<shape::Ring> = shape::cutout_rings(board).collect();
    if !kept_edges.is_empty() && same(&from_kept.outline, shape::outline_ring(board)) && from_kept.cutouts.len() == now.len() && from_kept.cutouts.iter().zip(&now).all(|(a, b)| same(a, *b)) {
        items.extend(kept_edges.iter().enumerate().map(|(n, i)| ctx.with_id(i, &format!("edge|{n}"))));
    } else {
        if board.outline.len() >= 3 {
            items.extend(edge(shape::outline_ring(board), "outline"));
        }
        for (i, cut) in now.iter().enumerate().filter(|(_, c)| c.pts.len() >= 3) {
            items.extend(edge(*cut, &format!("cutout|{i}")));
        }
    }
    items.extend(ctx.drawing_nodes());
    items.extend(kept::read(&board.foreign, kept::KICAD).iter().enumerate().map(|(n, i)| ctx.with_id(&ctx.with_net_codes(i), &format!("kept|{n}"))));

    let arcs: Vec<TrackArc> = kept::read(&board.foreign, kept::ARCS).iter().filter_map(TrackArc::read).collect();
    for (ti, track) in board.tracks.iter().enumerate() {
        let layer = ctx.copper(track.layer, &format!("track {}", label(&track.id, ti)))?;
        let mut si = 0;
        let path = track.path();
        while si < path.len() {
            let arc = arcs.iter().filter(|_| track.arcs.is_empty()).find_map(|a| a.along(&layer, track.width, &track.pts[si..]));
            let (tag, ends, step) = arc.unwrap_or_else(|| {
                let end = |tag: &str, p: [f64; 2]| nums(tag, &[r6(p[0]), r6(p[1])]);
                match &path[si] {
                    Piece::Line([a, b]) => ("segment", vec![end("start", *a), end("end", *b)], 1),
                    Piece::Arc(a) => ("arc", vec![end("start", a.from), end("mid", a.middle()), end("end", a.to)], 1),
                }
            });
            let mut seg_items = ends;
            seg_items.push(nums("width", &[r6(track.width)]));
            if track.locked {
                seg_items.push(yes_no("locked", true));
            }
            seg_items.push(node("layer", vec![string(&layer)]));
            seg_items.push(ctx.net_code(&track.net));
            seg_items.push(ctx.uuid(&format!("track|{ti}|{}|{si}", track.id)));
            items.push(node(tag, seg_items));
            si += step;
        }
    }

    for (vi, via) in board.vias.iter().enumerate() {
        let what = format!("via {}", label(&via.id, vi));
        let (from, to) = (via.from.min(via.to), via.from.max(via.to));
        let (first, last) = (ctx.copper(from, &what)?, ctx.copper(to, &what)?);
        let mut via_items = Vec::new();
        // Anything that does not go all the way through is a blind or buried via.
        if !(from == 0 && to + 1 >= layers) {
            via_items.push(atom("blind"));
        }
        via_items.push(nums("at", &[r6(via.x), r6(via.y)]));
        via_items.push(nums("size", &[r6(via.diameter)]));
        via_items.push(nums("drill", &[r6(via.drill)]));
        via_items.push(node("layers", vec![string(&first), string(&last)]));
        if via.locked {
            via_items.push(yes_no("locked", true));
        }
        via_items.extend(teardrops::write(settings(&board.rules, &via.net)));
        via_items.push(ctx.net_code(&via.net));
        via_items.push(ctx.uuid(&format!("via|{vi}|{}", via.id)));
        items.push(node("via", via_items));
    }

    for (zi, zone) in board.zones.iter().enumerate() {
        if zone.outline.len() < 3 {
            continue;
        }
        let layer = ctx.copper(zone.layer, &format!("zone {}", label(&zone.id, zi)))?;
        let thermal = zone.thermal.unwrap_or(pour::THERMAL);
        let mut connect = vec![nums("clearance", &[r6(pour::zone_clearance(&board.rules, zone))])];
        if thermal.gap <= 0.0 {
            connect.insert(0, atom("yes"));
        } else if thermal.bridge <= 0.0 {
            connect.insert(0, atom("no"));
        }
        // With solid or no connections the numbers mean nothing, but KiCad wants valid ones.
        let or = |v: f64, usual: f64| if v > 0.0 { r6(v) } else { usual };
        let mut zone_items = vec![ctx.net_code(&zone.net), node("net_name", vec![string(ctx.name(&zone.net))])];
        if zone.locked {
            zone_items.push(yes_no("locked", true));
        }
        zone_items.push(node("layer", vec![string(&layer)]));
        zone_items.push(ctx.uuid(&format!("zone|{zi}|{}", zone.id)));
        zone_items.push(node("hatch", vec![atom("edge"), num(0.5)]));
        if zone.priority > 0 {
            zone_items.push(nums("priority", &[zone.priority as f64]));
        }
        zone_items.push(node("connect_pads", connect));
        zone_items.push(nums("min_thickness", &[r6(pour::min_width(&board.rules))]));
        zone_items.push(yes_no("filled_areas_thickness", false));
        // No `yes` after `fill`: the zone is not filled yet.
        zone_items.push(node(
            "fill",
            vec![nums("thermal_gap", &[or(thermal.gap, pour::THERMAL.gap)]), nums("thermal_bridge_width", &[or(thermal.bridge, pour::THERMAL.bridge)])],
        ));
        zone_items.push(node("polygon", vec![points(&zone.outline)]));
        items.push(node("zone", zone_items));
    }

    for (n, drop) in teardrop::teardrops(project, &netlist).iter().enumerate() {
        let layer = ctx.copper(drop.layer, "a teardrop")?;
        let net = [ctx.net_code(&drop.net), node("net_name", vec![string(ctx.name(&drop.net))])];
        items.push(teardrops::zone(drop, net, &layer, n, ctx.uuid(&format!("teardrop|{n}|{}", drop.track))));
    }

    for (ki, k) in board.keepouts.iter().enumerate().filter(|(_, k)| k.outline.len() >= 3) {
        let what = format!("keep-out area {}", label(&k.id, ki));
        let on: Vec<usize> = if k.layers.is_empty() { (0..layers).collect() } else { k.layers.clone() };
        let on = on.into_iter().map(|l| Ok(string(&ctx.copper(l, &what)?))).collect::<Result<Vec<_>, String>>()?;
        let rule = |tag: &str, banned: bool| node(tag, vec![atom(if banned { "not_allowed" } else { "allowed" })]);
        items.push(node(
            "zone",
            vec![
                nums("net", &[0.0]),
                node("net_name", vec![string("")]),
                node("layers", on),
                ctx.uuid(&format!("keepout|{ki}|{}", k.id)),
                node("hatch", vec![atom("edge"), num(0.5)]),
                node("connect_pads", vec![nums("clearance", &[0.0])]),
                nums("min_thickness", &[0.25]),
                yes_no("filled_areas_thickness", false),
                node("keepout", vec![rule("tracks", k.tracks), rule("vias", k.vias), rule("pads", false), rule("copperpour", k.copper), rule("footprints", k.components)]),
                node("fill", vec![nums("thermal_gap", &[0.5]), nums("thermal_bridge_width", &[0.5])]),
                node("polygon", vec![points(&k.outline)]),
            ],
        ));
    }

    Ok(sexpr::to_string(&node("kicad_pcb", items)))
}

/// A track that KiCad had as an arc, and the points it was turned into when tracks had no arcs here.
struct TrackArc {
    ends: [(f64, f64); 3],
    layer: String,
    width: f64,
    pts: Vec<[f64; 2]>,
}

impl TrackArc {
    fn read(item: &Sexpr) -> Option<TrackArc> {
        let ends = [xy(item, "start")?, xy(item, "mid")?, xy(item, "end")?];
        let pts = arc_points(ends[0], ends[1], ends[2]).into_iter().map(|p| [r6(p[0]), r6(p[1])]).collect();
        Some(TrackArc { ends, layer: item.child_text("layer")?.to_string(), width: r6(item.child_f64("width")?), pts })
    }

    /// The arc, when a track starts with its points, in either direction: the KiCad item, its ends
    /// and how many pieces of the track it stands for.
    fn along(&self, layer: &str, width: f64, track: &[[f64; 2]]) -> Option<(&'static str, Vec<Sexpr>, usize)> {
        let n = self.pts.len();
        if self.layer != layer || (self.width - width).abs() > 1e-6 || track.len() < n || n < 3 {
            return None;
        }
        let [s, m, e] = self.ends;
        let (s, e) = if self.pts == track[..n] {
            (s, e)
        } else if self.pts.iter().rev().eq(&track[..n]) {
            (e, s)
        } else {
            return None;
        };
        let at = |tag: &str, p: (f64, f64)| nums(tag, &[r6(p.0), r6(p.1)]);
        Some(("arc", vec![at("start", s), at("mid", m), at("end", e)], n - 1))
    }
}

/// How a message names a track, via or zone: its id, or its position in the list.
fn label(id: &str, index: usize) -> String {
    if id.is_empty() {
        format!("#{}", index + 1)
    } else {
        format!("'{id}'")
    }
}

/// The smallest ISO sheet the board fits on, with the board where its coordinates put it.
fn paper(board: &Board) -> &'static str {
    let (mut w, mut h) = (0.0f64, 0.0f64);
    for p in shape::outline(board).iter() {
        w = w.max(p[0]);
        h = h.max(p[1]);
    }
    for c in &board.components {
        w = w.max(c.x);
        h = h.max(c.y);
    }
    [("A4", 297.0, 210.0), ("A3", 420.0, 297.0), ("A2", 594.0, 420.0), ("A1", 841.0, 594.0)]
        .iter()
        .find(|(_, pw, ph)| w <= *pw && h <= *ph)
        .map_or("A0", |(name, _, _)| name)
}

/// `(pts (xy x y) …)`
fn points(pts: &[[f64; 2]]) -> Sexpr {
    node("pts", pts.iter().map(|p| nums("xy", &[r6(p[0]), r6(p[1])])).collect())
}

/// `(stroke (width w) (type solid))`
pub(crate) fn stroke(width: f64) -> Sexpr {
    node("stroke", vec![nums("width", &[width]), node("type", vec![atom("solid")])])
}

/// Net codes of the nets on the board: the schematic's nets that a pad of a placed component or
/// a track, via or zone is on, in netlist order, then the names only copper carries.
fn net_table(project: &Project, board: &Board, netlist: &electura_core::netlist::Netlist, pad_net: &BTreeMap<(String, String), String>) -> BTreeMap<String, usize> {
    let mut used: BTreeSet<&str> = BTreeSet::new();
    for comp in &board.components {
        if let Some(fp) = project.footprints.get(&comp.footprint) {
            for pad in &fp.pads {
                if let Some(net) = pad_net.get(&(comp.reference.clone(), pad.number.clone())) {
                    used.insert(net);
                }
            }
        }
    }
    used.extend(board.tracks.iter().map(|t| t.net.as_str()));
    used.extend(board.vias.iter().map(|v| v.net.as_str()));
    used.extend(board.zones.iter().map(|z| z.net.as_str()));
    let kept = kept::read(&board.foreign, kept::KICAD);
    used.extend(kept.iter().filter_map(|i| i.child_text("net")));
    used.remove("");
    let mut table = BTreeMap::new();
    let in_order = netlist.nets.iter().map(|n| n.name.as_str()).filter(|n| used.contains(n));
    for name in in_order.chain(used.iter().copied()) {
        if !table.contains_key(name) {
            table.insert(name.to_string(), table.len() + 1);
        }
    }
    table
}

struct Ctx<'a> {
    project: &'a Project,
    board: &'a Board,
    /// Number of copper layers.
    layers: usize,
    /// Net name → net code.
    nets: BTreeMap<String, usize>,
    /// (reference, pad number) → net name.
    pad_net: BTreeMap<(String, String), String>,
    /// Net name → KiCad's name of it.
    names: BTreeMap<String, String>,
    /// The configurations that use this board.
    variants: Vec<Variant>,
}

impl Ctx<'_> {
    fn uuid(&self, item: &str) -> Sexpr {
        node("uuid", vec![string(&uuid_from(&format!("{}|board|{item}", self.project.name)))])
    }

    /// KiCad's name of a net; copper on a net the schematic does not have keeps its name.
    fn name<'a>(&'a self, net: &'a str) -> &'a str {
        self.names.get(net).map_or(net, String::as_str)
    }

    /// `(net code)`; code 0 is "no net".
    fn net_code(&self, name: &str) -> Sexpr {
        nums("net", &[self.nets.get(name).copied().unwrap_or(0) as f64])
    }

    /// KiCad's name of a copper layer, or an error that says what is on a layer that is not there.
    fn copper(&self, index: usize, what: &str) -> Result<String, String> {
        if index < self.layers {
            Ok(copper_layer_name(index, self.layers))
        } else {
            Err(format!("{what} is on copper layer {} but the board has {} copper layers", index + 1, self.layers))
        }
    }

    /// The `(layers …)` table: the copper layers, with the names the stackup gives them as
    /// KiCad's display names, and the technical layers.
    fn layers_node(&self) -> Sexpr {
        let mut rows = Vec::new();
        let mut row = |number: usize, name: &str, kind: &str, user: Option<&str>| {
            let mut items = vec![string(name), atom(kind)];
            if let Some(user) = user {
                items.push(string(user));
            }
            rows.push(node(&number.to_string(), items));
        };
        // A layer's own name becomes KiCad's display name, unless it is the default one, empty,
        // used twice, or could be taken for one of KiCad's layer names.
        let names: Vec<&str> = self.board.stackup.copper.iter().map(|c| c.name.trim()).collect();
        let count = self.layers.max(2);
        let display = |i: usize| {
            names.get(i).copied().filter(|n| {
                !n.is_empty()
                    && *n != default_layer_name(i, self.layers)
                    && !n.contains('.')
                    && !n.contains('"')
                    && names.iter().filter(|other| other.eq_ignore_ascii_case(n)).count() == 1
            })
        };
        for i in 0..count {
            let last = i + 1 == count;
            let (number, name) = if last { (31, "B.Cu".to_string()) } else { (i, copper_layer_name(i, count)) };
            // A one-layer board still has a `B.Cu` in KiCad; it has no Electura name.
            let user = if last && self.layers < 2 { None } else { display(i) };
            row(number, &name, "signal", user);
        }
        for (number, name, user) in [
            (32, "B.Adhes", Some("B.Adhesive")),
            (33, "F.Adhes", Some("F.Adhesive")),
            (34, "B.Paste", None),
            (35, "F.Paste", None),
            (36, "B.SilkS", Some("B.Silkscreen")),
            (37, "F.SilkS", Some("F.Silkscreen")),
            (38, "B.Mask", None),
            (39, "F.Mask", None),
            (40, "Dwgs.User", Some("User.Drawings")),
            (41, "Cmts.User", Some("User.Comments")),
            (42, "Eco1.User", Some("User.Eco1")),
            (43, "Eco2.User", Some("User.Eco2")),
            (44, "Edge.Cuts", None),
            (45, "Margin", None),
            (46, "B.CrtYd", Some("B.Courtyard")),
            (47, "F.CrtYd", Some("F.Courtyard")),
            (48, "B.Fab", None),
            (49, "F.Fab", None),
        ] {
            row(number, name, "user", user);
        }
        node("layers", rows)
    }

    /// The physical stackup: copper thicknesses, with dielectric between the copper layers that
    /// makes up the rest of the board thickness.
    fn stackup_node(&self) -> Sexpr {
        let layer = |name: &str, kind: &str, rest: Vec<Sexpr>| {
            let mut items = vec![string(name), node("type", vec![string(kind)])];
            items.extend(rest);
            node("layer", items)
        };
        let count = self.layers.max(2);
        let copper_mm = |i: usize| r6(self.board.stackup.copper.get(i).map_or(35.0, |c| c.thickness_um).max(0.0) / 1000.0);
        let mask = 0.01;
        let copper_total: f64 = (0..count).map(copper_mm).sum();
        let dielectric = r6(((self.board.stackup.thickness - copper_total - 2.0 * mask) / (count - 1) as f64).max(0.01));
        let mut items = vec![
            layer("F.SilkS", "Top Silk Screen", vec![]),
            layer("F.Paste", "Top Solder Paste", vec![]),
            layer("F.Mask", "Top Solder Mask", vec![nums("thickness", &[mask])]),
        ];
        for i in 0..count {
            let name = if i + 1 == count { "B.Cu".to_string() } else { copper_layer_name(i, count) };
            items.push(layer(&name, "copper", vec![nums("thickness", &[copper_mm(i)])]));
            if i + 1 < count {
                // Outer dielectrics of a multilayer board are prepreg, the middle ones alternate.
                let kind = if count > 2 && i % 2 == 0 { "prepreg" } else { "core" };
                items.push(layer(
                    &format!("dielectric {}", i + 1),
                    kind,
                    vec![
                        nums("thickness", &[dielectric]),
                        node("material", vec![string("FR4")]),
                        nums("epsilon_r", &[4.5]),
                        nums("loss_tangent", &[0.02]),
                    ],
                ));
            }
        }
        items.push(layer("B.Mask", "Bottom Solder Mask", vec![nums("thickness", &[mask])]));
        items.push(layer("B.Paste", "Bottom Solder Paste", vec![]));
        items.push(layer("B.SilkS", "Bottom Silk Screen", vec![]));
        items.push(node("copper_finish", vec![string("None")]));
        items.push(yes_no("dielectric_constraints", false));
        node("stackup", items)
    }

    /// The texts and lines on the board: as KiCad had them where they are unchanged.
    fn drawing_nodes(&self) -> Vec<Sexpr> {
        let mut left: Vec<&Drawing> = self.board.drawings.iter().collect();
        let mut out = Vec::new();
        for (n, item) in kept::read(&self.board.foreign, kept::DRAWINGS).into_iter().enumerate() {
            let Some(converted) = drawings::convert(&item) else { continue };
            let found: Vec<usize> = converted.drawings.iter().filter_map(|d| left.iter().position(|l| drawings::same(l, d))).collect();
            if found.len() == converted.drawings.len() {
                let mut i = 0;
                left.retain(|_| {
                    i += 1;
                    !found.contains(&(i - 1))
                });
                out.push(self.with_id(&item, &format!("kept drawing|{n}")));
            }
        }
        for d in left {
            out.extend(drawings::nodes(d, |part| self.uuid(&format!("drawing|{}|{part}", d.id))));
        }
        out
    }

    /// A kept item with an id of its own.
    fn with_id(&self, item: &Sexpr, id: &str) -> Sexpr {
        let mut items = item.items().to_vec();
        items.push(self.uuid(id));
        Sexpr::List(items)
    }

    /// A kept item with the nets it names as numbers, as KiCad 8 wants them.
    fn with_net_codes(&self, item: &Sexpr) -> Sexpr {
        let change = |i: Sexpr| match (i.tag(), i.arg_text(0)) {
            (Some("net"), Some(name)) => Some(self.net_code(name)),
            _ => Some(i),
        };
        kept::rewrite(item, &change).unwrap_or_else(|| item.clone())
    }

    fn footprint_node(&self, comp: &BoardComponent, part: Option<&Component>) -> Sexpr {
        let empty = Footprint::default();
        let fp = self.project.footprints.get(&comp.footprint).unwrap_or(&empty);
        let back = comp.side == BoardSide::Bottom;
        // See the table in the module documentation.
        let angle = r6(norm_deg(if back { 180.0 - comp.rot } else { -comp.rot }));
        let place = Place { x: comp.x, y: comp.y, angle, back };
        let seed = format!("fp|{}", comp.reference);
        let mut items = vec![string(&kicad_footprint_name(&comp.footprint))];
        if comp.locked {
            items.push(yes_no("locked", true));
        }
        items.push(node("layer", vec![string(if back { "B.Cu" } else { "F.Cu" })]));
        items.push(self.uuid(&seed));
        let mut at = vec![r6(comp.x), r6(comp.y)];
        if angle != 0.0 {
            at.push(angle);
        }
        items.push(nums("at", &at));
        if !fp.description.is_empty() {
            items.push(node("descr", vec![string(&fp.description)]));
        }

        let own = kept::read(&comp.foreign, kept::KICAD);
        let fields = fields(self.project, comp, fp, part, &place, |name| self.uuid(&format!("{seed}|{name}")));
        let kept_field = |name: &str| own.iter().find(|i| i.tag() == Some("property") && i.arg_text(0) == Some(name));
        for field in &fields {
            // Where KiCad had the text, with what it says now.
            items.push(match field.arg_text(0).and_then(kept_field) {
                Some(kept) if part.is_none() && field.arg_text(0) == Some("Value") => self.with_id(&place.to_board(kept), &format!("{seed}|Value")),
                Some(kept) => self.with_id(&with_value(&place.to_board(kept), field.arg_text(1).unwrap_or("")), &format!("{seed}|{}", field.arg_text(0).unwrap_or(""))),
                None => field.clone(),
            });
        }
        let others = own.iter().filter(|i| i.tag() == Some("property") && !fields.iter().any(|f| f.arg_text(0) == i.arg_text(0)));
        items.extend(others.map(|i| self.with_id(&place.to_board(i), &format!("{seed}|{}", i.arg_text(0).unwrap_or("")))));
        if let Some(path) = schematic_path(self.project, comp) {
            items.push(node("path", vec![string(&path)]));
        }

        let kept_attr = own.iter().find(|i| i.tag() == Some("attr"));
        let mut attr = kept_attr.map_or_else(|| attributes(fp, comp.free), |a| a.args().iter().filter_map(|w| w.text()).map(str::to_string).collect());
        if let Some(part) = part {
            attr.retain(|w| w != "dnp");
            if part.dnp {
                attr.push("dnp".to_string());
            }
        }
        if !attr.is_empty() {
            items.push(node("attr", attr.iter().map(|w| atom(w)).collect()));
        }

        if let Some(source) = part.and_then(|p| p.sources().into_iter().next()) {
            items.extend(variant_nodes(self.variants.iter(), &source));
        }

        let different = comp.foreign.contains_key(kept::FOOTPRINT).then(|| kept::read(&comp.foreign, kept::FOOTPRINT));
        let pads_drop = |item: Sexpr| {
            if item.tag() != Some("pad") || item.arg_text(1) == Some("np_thru_hole") {
                return item;
            }
            let net = item.arg_text(0).and_then(|number| self.pad_net.get(&(comp.reference.clone(), number.to_string()))).filter(|n| !n.is_empty());
            teardrops::on_pad(item, net.and_then(|n| settings(&self.board.rules, n)))
        };
        let inside = contents(
            fp,
            different,
            &place,
            |number| {
                let net = self.pad_net.get(&(comp.reference.clone(), number.to_string())).filter(|n| !n.is_empty());
                net.and_then(|name| self.nets.get(name).map(|code| (*code, self.name(name))))
            },
            |what| self.uuid(&format!("{seed}|{what}")),
        );
        items.extend(inside.into_iter().map(pads_drop));
        node("footprint", items)
    }
}

/// The texts every component has in KiCad: the reference above the footprint and the value below
/// it, as seen in the footprint's own frame. Components that are not in the schematic have no
/// printed name. The other fields are there without being shown.
pub(crate) fn fields(project: &Project, comp: &BoardComponent, fp: &Footprint, part: Option<&Component>, place: &Place, uuid: impl Fn(&str) -> Sexpr) -> Vec<Sexpr> {
    let extent = footprint_box(fp).unwrap_or([-1.0, -1.0, 1.0, 1.0]);
    let side = |front: &'static str, behind: &'static str| if place.back { behind } else { front };
    let mut out = vec![
        text_property("Reference", &comp.reference, place, extent[1] - 1.2, side("F.SilkS", "B.SilkS"), comp.free, uuid("Reference")),
        text_property("Value", part.map_or("", |p| p.value.as_str()), place, extent[3] + 1.2, side("F.Fab", "B.Fab"), false, uuid("Value")),
    ];
    let first = part.and_then(|c| c.units.first()).and_then(|u| project.sheet(&u.sheet)?.parts.iter().find(|p| p.id == u.part));
    for (name, value) in first.map(|p| other_fields(p, project.symbols.get(&p.symbol))).unwrap_or_default().into_iter().filter(|(_, v)| !v.is_empty()) {
        out.push(text_property(&name, &value, place, 0.0, side("F.Fab", "B.Fab"), true, uuid(&name)));
    }
    out
}

/// A property with another value.
fn with_value(property: &Sexpr, value: &str) -> Sexpr {
    let mut items = property.items().to_vec();
    if let Some(v) = items.get_mut(2) {
        *v = string(value);
    }
    Sexpr::List(items)
}

/// KiCad's attributes of a component: those of its footprint, and what says that it is not in the
/// schematic.
pub(crate) fn attributes(fp: &Footprint, free: bool) -> Vec<String> {
    let mut words = crate::footprint::attributes(fp);
    if free {
        for w in ["board_only", "exclude_from_pos_files", "exclude_from_bom"] {
            if !words.iter().any(|x| x == w) {
                words.push(w.to_string());
            }
        }
    }
    words
}

/// The KiCad `Library:Name` of a footprint id. Electura ids of footprints taken from KiCad
/// libraries are `kicad:<library>:<name>`; other ids already have KiCad's form.
fn kicad_footprint_name(id: &str) -> String {
    match id.strip_prefix("kicad:") {
        Some(rest) if rest.contains(':') => rest.to_string(),
        _ => id.to_string(),
    }
}

/// The path KiCad uses to tie a footprint to its schematic symbol: the uuids, as
/// [`crate::export_schematic`] writes them, of the sheet blocks that lead to the part and of the
/// part itself. `None` when the component does not say which part it belongs to.
fn schematic_path(project: &Project, comp: &BoardComponent) -> Option<String> {
    let (key, part) = comp.source.split_once('|')?;
    let mut sheet = project.sheet(&project.root)?;
    let mut path = String::new();
    for block_id in key.split('/').filter(|b| !b.is_empty()) {
        let block = sheet.blocks.iter().find(|b| b.id == block_id)?;
        path.push('/');
        path.push_str(&uuid_from(&format!("{}|{}|{}", project.name, sheet.id, block.id)));
        sheet = project.sheet(&block.sheet)?;
    }
    sheet.parts.iter().find(|p| p.id == part)?;
    path.push('/');
    path.push_str(&uuid_from(&format!("{}|{}|{}|symbol", project.name, sheet.id, part)));
    Some(path)
}

/// The reference or value of a footprint, centred at height `y` of its own frame.
pub(crate) fn text_property(name: &str, value: &str, place: &Place, y: f64, layer: &str, hide: bool, uuid: Sexpr) -> Sexpr {
    let mut effects = vec![node("font", vec![nums("size", &[1.0, 1.0]), nums("thickness", &[0.15])])];
    if place.back {
        effects.push(node("justify", vec![atom("mirror")]));
    }
    let mut items = vec![string(name), string(value), nums("at", &[0.0, r6(place.flip(y))]), node("layer", vec![string(layer)])];
    if hide {
        items.push(yes_no("hide", true));
    }
    items.extend([uuid, node("effects", effects)]);
    node("property", items)
}

pub(crate) fn graphic_nodes(g: &FootprintGraphic, place: &Place, uuid: impl Fn(usize) -> Sexpr) -> Vec<Sexpr> {
    let layer = match (g.layer.as_str(), place.back) {
        ("silk", false) => "F.SilkS",
        ("silk", true) => "B.SilkS",
        ("fab", false) => "F.Fab",
        ("fab", true) => "B.Fab",
        ("courtyard", false) => "F.CrtYd",
        ("courtyard", true) => "B.CrtYd",
        ("edge", _) => "Edge.Cuts",
        _ => return Vec::new(),
    };
    let width = r6(g.line_width());
    let fill = |f: &Fill| node("fill", vec![atom(if *f == Fill::None { "none" } else { "solid" })]);
    let finish = |tag: &str, mut items: Vec<Sexpr>, fill_node: Option<Sexpr>, part: usize| {
        items.push(stroke(width));
        items.extend(fill_node);
        items.push(node("layer", vec![string(layer)]));
        items.push(uuid(part));
        node(tag, items)
    };
    match &g.shape {
        Graphic::Line { pts, closed, fill: f, .. } => {
            if *closed && pts.len() >= 3 {
                let pts: Vec<[f64; 2]> = pts.iter().map(|p| [p[0], place.flip(p[1])]).collect();
                vec![finish("fp_poly", vec![points(&pts)], Some(fill(f)), 0)]
            } else {
                // KiCad has no open polyline: one line per segment.
                pts.windows(2)
                    .enumerate()
                    .map(|(i, s)| finish("fp_line", vec![place.xy("start", s[0][0], s[0][1]), place.xy("end", s[1][0], s[1][1])], None, i))
                    .collect()
            }
        }
        Graphic::Rect { x, y, w, h, fill: f, .. } => {
            vec![finish("fp_rect", vec![place.xy("start", *x, *y), place.xy("end", x + w, y + h)], Some(fill(f)), 0)]
        }
        Graphic::Circle { cx, cy, r, fill: f, .. } => {
            vec![finish("fp_circle", vec![place.xy("center", *cx, *cy), place.xy("end", cx + r, *cy)], Some(fill(f)), 0)]
        }
        Graphic::Arc { cx, cy, r, a1, a2, .. } => {
            if (a2 - a1).abs() >= 360.0 - 1e-9 {
                return vec![finish("fp_circle", vec![place.xy("center", *cx, *cy), place.xy("end", cx + r, *cy)], Some(fill(&Fill::None)), 0)];
            }
            let at = |tag: &str, a: f64| place.xy(tag, cx + r * a.to_radians().cos(), cy + r * a.to_radians().sin());
            vec![finish("fp_arc", vec![at("start", *a1), at("mid", (a1 + a2) / 2.0), at("end", *a2)], None, 0)]
        }
        Graphic::Text { .. } => Vec::new(),
    }
}

/// A pad, followed by the openings of its paste when that is split into windows (KiCad has these
/// as pads without copper). `uuid` gives the id of each part.
pub(crate) fn pad_nodes(pad: &Pad, place: &Place, net: Option<(usize, &str)>, uuid: impl Fn(usize) -> Sexpr) -> Vec<Sexpr> {
    let mut out = vec![pad_node(pad, place, net, uuid(0))];
    let windows = pad.paste_windows();
    if windows.len() > 1 {
        let layer = if (pad.side == BoardSide::Bottom) != place.back { "B.Paste" } else { "F.Paste" };
        for (i, w) in windows.iter().enumerate() {
            let (dx, dy) = rotate(w[0], w[1], pad.rot);
            out.push(node(
                "pad",
                vec![
                    string(""),
                    atom("smd"),
                    atom("roundrect"),
                    pad_at(pad, place, pad.x + dx, pad.y + dy),
                    nums("size", &[r6(w[2]), r6(w[3])]),
                    node("layers", vec![string(layer)]),
                    nums("roundrect_rratio", &[r6((0.25 / w[2].min(w[3])).min(0.25))]),
                    uuid(i + 1),
                ],
            ));
        }
    }
    out
}

/// `(at x y angle)` for something at `x`, `y` of the footprint that is turned with the pad.
fn pad_at(pad: &Pad, place: &Place, x: f64, y: f64) -> Sexpr {
    // The angle in the file includes the footprint's; on the back the pad's own angle is negated.
    let angle = r6(norm_deg(if place.back { place.angle + pad.rot } else { place.angle - pad.rot }));
    let mut at = vec![r6(x), r6(place.flip(y))];
    if angle != 0.0 {
        at.push(angle);
    }
    nums("at", &at)
}

/// Where the anchor of a custom pad goes, in the pad's own frame, and its diameter: KiCad wants
/// a piece of plain pad inside the copper. The pad's position when that is on the copper.
fn anchor(pad: &Pad) -> ([f64; 2], f64) {
    let room = |p: [f64; 2]| pad.polygons.iter().map(|poly| margin_inside(&Shape::circle(p[0], p[1], 0.0), poly)).fold(f64::NEG_INFINITY, f64::max);
    let mut at = [0.0, 0.0];
    if room(at) < 0.02 {
        let pieces = pad.polygons.iter().flat_map(|poly| convex_pieces(poly));
        if let Some(largest) = pieces.max_by(|a, b| signed_area2(a).abs().total_cmp(&signed_area2(b).abs())) {
            at = centroid(&largest);
        }
    }
    (at, (2.0 * room(at) * 0.98).max(0.01))
}

/// How much of a pad its own paste covers. Paste in several windows is written as openings of their
/// own, see [`pad_nodes`].
fn own_paste(pad: &Pad) -> f64 {
    pad.paste.map_or(1.0, |p| if pad.shape != PadShape::Polygon && p.cols.max(1) * p.rows.max(1) > 1 { 0.0 } else { p.coverage })
}

/// The layers a pad is on, in a footprint that is on the back or not.
pub(crate) fn pad_layers(pad: &Pad, back: bool) -> &'static [&'static str] {
    match pad.kind {
        PadKind::Smd => match ((pad.side == BoardSide::Bottom) != back, own_paste(pad) > 0.0) {
            (true, true) => &["B.Cu", "B.Paste", "B.Mask"],
            (true, false) => &["B.Cu", "B.Mask"],
            (false, true) => &["F.Cu", "F.Paste", "F.Mask"],
            (false, false) => &["F.Cu", "F.Mask"],
        },
        PadKind::Through | PadKind::Npth => &["*.Cu", "*.Mask"],
    }
}

fn pad_node(pad: &Pad, place: &Place, net: Option<(usize, &str)>, uuid: Sexpr) -> Sexpr {
    let kind = match pad.kind {
        PadKind::Smd => "smd",
        PadKind::Through => "thru_hole",
        PadKind::Npth => "np_thru_hole",
    };
    // KiCad's circle has one diameter; a "round" pad that is longer than wide is an oval.
    let shape = match pad.shape {
        PadShape::Rect => "rect",
        PadShape::Round if (pad.w - pad.h).abs() < 1e-9 => "circle",
        PadShape::Round | PadShape::Oval => "oval",
        PadShape::RoundRect => "roundrect",
        PadShape::Polygon if pad.polygons.is_empty() => "rect",
        PadShape::Polygon => "custom",
    };
    let custom = (shape == "custom").then(|| anchor(pad));
    let mut items = vec![string(&pad.number), atom(kind), atom(shape)];

    let (dx, dy) = custom.map_or((0.0, 0.0), |(p, _)| rotate(p[0], p[1], pad.rot));
    items.push(pad_at(pad, place, pad.x + dx, pad.y + dy));
    let size = custom.map_or([r6(pad.w), r6(pad.h)], |(_, d)| [r6(d), r6(d)]);
    items.push(nums("size", &size));
    if let Some(drill) = pad.drill.filter(|d| *d > 0.0) {
        match pad.slot.filter(|s| *s > drill) {
            // The slot runs along the longer side of the pad.
            Some(slot) if pad.w >= pad.h => items.push(node("drill", vec![atom("oval"), num(r6(slot)), num(r6(drill))])),
            Some(slot) => items.push(node("drill", vec![atom("oval"), num(r6(drill)), num(r6(slot))])),
            None => items.push(nums("drill", &[r6(drill)])),
        }
    }
    items.push(node("layers", pad_layers(pad, place.back).iter().map(|l| string(l)).collect()));
    if pad.shape == PadShape::RoundRect {
        items.push(nums("roundrect_rratio", &[r6(pad.radius.unwrap_or(0.25).clamp(0.0, 0.5))]));
    }
    if pad.kind != PadKind::Npth {
        if let Some((code, name)) = net {
            items.push(node("net", vec![num(code as f64), string(name)]));
        }
    }
    if let Some(margin) = pad.mask_margin {
        items.push(nums("solder_mask_margin", &[r6(margin)]));
    }
    let coverage = own_paste(pad);
    if pad.kind == PadKind::Smd && custom.is_none() && coverage > 0.0 && coverage < 1.0 {
        items.push(nums("solder_paste_margin_ratio", &[r6((coverage.sqrt() - 1.0) / 2.0)]));
    }
    if let Some((p, _)) = custom {
        items.push(node("options", vec![node("clearance", vec![atom("outline")]), node("anchor", vec![atom("circle")])]));
        let outline = |poly: &Vec<[f64; 2]>| {
            let pts: Vec<[f64; 2]> = poly.iter().map(|q| [q[0] - p[0], place.flip(q[1] - p[1])]).collect();
            node("gr_poly", vec![points(&pts), nums("width", &[0.0]), yes_no("fill", true)])
        };
        items.push(node("primitives", pad.polygons.iter().filter(|poly| poly.len() >= 3).map(outline).collect()));
    }
    items.push(uuid);
    node("pad", items)
}
