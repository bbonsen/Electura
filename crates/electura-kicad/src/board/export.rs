//! Electura board → `.kicad_pcb` (the KiCad 8 format, which KiCad 8, 9 and 10 read).
//!
//! Written: the copper layers with their names and thicknesses, the nets that appear on the
//! board, every component as a footprint with its pads and drawings, tracks as segments, vias,
//! zone outlines with their clearance, priority and thermal bridges (KiCad fills them: press B, or
//! `kicad-cli pcb drc --refill-zones`), keep-out areas, text and drawings on the board, and the
//! board outline and its cut-outs on `Edge.Cuts`.
//!
//! Not written: the design rules and net classes (KiCad keeps them in the `.kicad_pro` project
//! file, not in the board) and texts in footprint drawings.

use std::collections::{BTreeMap, BTreeSet};

use super::{copper_layer_name, default_layer_name, r6};
use crate::util::{atom, node, norm_deg, num, nums, string, uuid_from, yes_no};
use electura_core::board::{footprint_box, pad_nets, rotate, Shape};
use electura_core::geom::{centroid, convex_pieces, margin_inside, signed_area2};
use electura_core::netlist::netlist;
use electura_core::pour;
use electura_core::sexpr::{self, Sexpr};
use electura_core::{Board, BoardComponent, BoardSide, Drawing, Fill, Footprint, FootprintGraphic, Graphic, Pad, PadKind, PadShape, Project};

/// The project's board as a KiCad `.kicad_pcb` file (format version 20240108, KiCad 8).
///
/// Net names are Electura's (`GND`, `Net-(C1-1)`), pads get the net the schematic gives them.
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
    let ctx = Ctx { project, board, layers, nets: net_table(project, board, &netlist, &pad_net), pad_net };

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
        items.push(node("net", vec![num(*code as f64), string(name)]));
    }

    let values: BTreeMap<&str, &electura_core::netlist::Component> = netlist.components.iter().map(|c| (c.reference.as_str(), c)).collect();
    for comp in &board.components {
        items.push(ctx.footprint_node(comp, values.get(comp.reference.as_str()).copied()));
    }

    let edge = |ring: &[[f64; 2]], id: &str| {
        node("gr_poly", vec![points(ring), stroke(0.05), node("fill", vec![atom("none")]), node("layer", vec![string("Edge.Cuts")]), ctx.uuid(id)])
    };
    if board.outline.len() >= 3 {
        items.push(edge(&board.outline, "outline"));
    }
    for (i, cut) in board.cutouts.iter().enumerate().filter(|(_, c)| c.len() >= 3) {
        items.push(edge(cut, &format!("cutout|{i}")));
    }
    for d in &board.drawings {
        items.extend(ctx.drawing_nodes(d));
    }

    for (ti, track) in board.tracks.iter().enumerate() {
        let layer = ctx.copper(track.layer, &format!("track {}", label(&track.id, ti)))?;
        for (si, seg) in track.pts.windows(2).enumerate() {
            let mut seg_items = vec![
                nums("start", &[r6(seg[0][0]), r6(seg[0][1])]),
                nums("end", &[r6(seg[1][0]), r6(seg[1][1])]),
                nums("width", &[r6(track.width)]),
            ];
            if track.locked {
                seg_items.push(yes_no("locked", true));
            }
            seg_items.push(node("layer", vec![string(&layer)]));
            seg_items.push(ctx.net_code(&track.net));
            seg_items.push(ctx.uuid(&format!("track|{ti}|{}|{si}", track.id)));
            items.push(node("segment", seg_items));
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
        let mut zone_items = vec![ctx.net_code(&zone.net), node("net_name", vec![string(&zone.net)])];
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
    for p in &board.outline {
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
fn stroke(width: f64) -> Sexpr {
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
}

impl Ctx<'_> {
    fn uuid(&self, item: &str) -> Sexpr {
        node("uuid", vec![string(&uuid_from(&format!("{}|board|{item}", self.project.name)))])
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

    /// A drawing of the board itself. KiCad has the same shapes as in a footprint under other names.
    fn drawing_nodes(&self, d: &Drawing) -> Vec<Sexpr> {
        let (kind, back) = match d.layer.as_str() {
            "silk-top" => ("silk", false),
            "silk-bottom" => ("silk", true),
            other => (other, false),
        };
        let id = |part: usize| self.uuid(&format!("drawing|{}|{part}", d.id));
        if let Graphic::Text { x, y, text, size, anchor, .. } = &d.shape {
            let layer = match (kind, back) {
                ("silk", false) => "F.SilkS",
                ("silk", true) => "B.SilkS",
                ("fab", _) => "F.Fab",
                _ => return Vec::new(),
            };
            let mut effects = vec![node("font", vec![nums("size", &[r6(*size), r6(*size)]), nums("thickness", &[r6(d.line_width())])])];
            // Text on the back is mirrored about its anchor.
            let mut justify = match anchor.as_str() {
                "start" => vec![atom("left")],
                "end" => vec![atom("right")],
                _ => Vec::new(),
            };
            if back {
                justify.push(atom("mirror"));
            }
            if !justify.is_empty() {
                effects.push(node("justify", justify));
            }
            return vec![node("gr_text", vec![string(text), nums("at", &[r6(*x), r6(*y)]), node("layer", vec![string(layer)]), id(0), node("effects", effects)])];
        }
        // On the board itself nothing is flipped: only the layer is the one of the back.
        let g = FootprintGraphic { layer: kind.to_string(), width: Some(d.line_width()), shape: d.shape.clone() };
        let place = Placement { back: false, angle: 0.0 };
        let rename = |s: Sexpr| match s {
            Sexpr::List(items) => Sexpr::List(
                items
                    .into_iter()
                    .map(|i| match i {
                        Sexpr::Atom(a) if a.starts_with("fp_") => Sexpr::Atom(a.replacen("fp_", "gr_", 1)),
                        Sexpr::List(l) if back && l.first() == Some(&atom("layer")) => node("layer", vec![string("B.SilkS")]),
                        other => other,
                    })
                    .collect(),
            ),
            other => other,
        };
        graphic_nodes(&g, &place, id).into_iter().map(rename).collect()
    }

    fn footprint_node(&self, comp: &BoardComponent, part: Option<&electura_core::netlist::Component>) -> Sexpr {
        let empty = Footprint::default();
        let fp = self.project.footprints.get(&comp.footprint).unwrap_or(&empty);
        let back = comp.side == BoardSide::Bottom;
        // See the table in the module documentation.
        let angle = r6(norm_deg(if back { 180.0 - comp.rot } else { -comp.rot }));
        let place = Placement { back, angle };
        let seed = format!("fp|{}", comp.reference);
        let side = |front: &'static str, behind: &'static str| if back { behind } else { front };

        let mut items = vec![string(&kicad_footprint_name(&comp.footprint))];
        if comp.locked {
            items.push(yes_no("locked", true));
        }
        items.push(node("layer", vec![string(side("F.Cu", "B.Cu"))]));
        items.push(self.uuid(&seed));
        let mut at = vec![r6(comp.x), r6(comp.y)];
        if angle != 0.0 {
            at.push(angle);
        }
        items.push(nums("at", &at));
        if !fp.description.is_empty() {
            items.push(node("descr", vec![string(&fp.description)]));
        }

        // Reference above the footprint and value below it, as seen in the footprint's own frame.
        let extent = footprint_box(fp).unwrap_or([-1.0, -1.0, 1.0, 1.0]);
        let text = |name: &str, value: &str, y: f64, layer: &str| text_property(name, value, &place, y, layer, self.uuid(&format!("{seed}|{name}")));
        items.push(text("Reference", &comp.reference, extent[1] - 1.2, side("F.SilkS", "B.SilkS")));
        items.push(text("Value", part.map_or("", |p| p.value.as_str()), extent[3] + 1.2, side("F.Fab", "B.Fab")));
        if let Some(path) = schematic_path(self.project, comp) {
            items.push(node("path", vec![string(&path)]));
        }

        let mut attr = Vec::new();
        if fp.pads.iter().any(|p| p.kind == PadKind::Through) {
            attr.push(atom("through_hole"));
        } else if fp.pads.iter().any(|p| p.kind == PadKind::Smd) {
            attr.push(atom("smd"));
        }
        if comp.free {
            attr.extend(["board_only", "exclude_from_pos_files", "exclude_from_bom"].map(atom));
        }
        if part.is_some_and(|p| p.dnp) {
            attr.push(atom("dnp"));
        }
        if !attr.is_empty() {
            items.push(node("attr", attr));
        }

        for (gi, g) in fp.graphics.iter().enumerate() {
            items.extend(graphic_nodes(g, &place, |part: usize| self.uuid(&format!("{seed}|g{gi}|{part}"))));
        }
        for (pi, pad) in fp.pads.iter().enumerate() {
            let net = self.pad_net.get(&(comp.reference.clone(), pad.number.clone())).filter(|n| !n.is_empty());
            let net = net.and_then(|name| self.nets.get(name).map(|code| (*code, name.as_str())));
            items.extend(pad_nodes(pad, &place, net, |part: usize| {
                self.uuid(&if part == 0 { format!("{seed}|pad{pi}") } else { format!("{seed}|pad{pi}|{part}") })
            }));
        }
        node("footprint", items)
    }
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

/// Where a footprint sits, as far as its contents are concerned.
pub(crate) struct Placement {
    pub back: bool,
    /// The footprint's angle in the file, degrees counter-clockwise.
    pub angle: f64,
}

impl Placement {
    /// A footprint on the back is stored flipped top to bottom.
    fn y(&self, y: f64) -> f64 {
        if self.back {
            -y
        } else {
            y
        }
    }

    fn xy(&self, tag: &str, x: f64, y: f64) -> Sexpr {
        nums(tag, &[r6(x), r6(self.y(y))])
    }
}

/// The reference or value of a footprint, centred at height `y` of its own frame.
pub(crate) fn text_property(name: &str, value: &str, place: &Placement, y: f64, layer: &str, uuid: Sexpr) -> Sexpr {
    let mut effects = vec![node("font", vec![nums("size", &[1.0, 1.0]), nums("thickness", &[0.15])])];
    if place.back {
        effects.push(node("justify", vec![atom("mirror")]));
    }
    node(
        "property",
        vec![string(name), string(value), nums("at", &[0.0, r6(place.y(y))]), node("layer", vec![string(layer)]), uuid, node("effects", effects)],
    )
}

pub(crate) fn graphic_nodes(g: &FootprintGraphic, place: &Placement, uuid: impl Fn(usize) -> Sexpr) -> Vec<Sexpr> {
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
                let pts: Vec<[f64; 2]> = pts.iter().map(|p| [p[0], place.y(p[1])]).collect();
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
pub(crate) fn pad_nodes(pad: &Pad, place: &Placement, net: Option<(usize, &str)>, uuid: impl Fn(usize) -> Sexpr) -> Vec<Sexpr> {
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
fn pad_at(pad: &Pad, place: &Placement, x: f64, y: f64) -> Sexpr {
    // The angle in the file includes the footprint's; on the back the pad's own angle is negated.
    let angle = r6(norm_deg(if place.back { place.angle + pad.rot } else { place.angle - pad.rot }));
    let mut at = vec![r6(x), r6(place.y(y))];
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

fn pad_node(pad: &Pad, place: &Placement, net: Option<(usize, &str)>, uuid: Sexpr) -> Sexpr {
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
    // Paste in several windows is written as openings of their own, see [`pad_nodes`].
    let coverage = pad.paste.map_or(1.0, |p| if pad.shape != PadShape::Polygon && p.cols.max(1) * p.rows.max(1) > 1 { 0.0 } else { p.coverage });
    let layers: &[&str] = match pad.kind {
        PadKind::Smd => match ((pad.side == BoardSide::Bottom) != place.back, coverage > 0.0) {
            (true, true) => &["B.Cu", "B.Paste", "B.Mask"],
            (true, false) => &["B.Cu", "B.Mask"],
            (false, true) => &["F.Cu", "F.Paste", "F.Mask"],
            (false, false) => &["F.Cu", "F.Mask"],
        },
        PadKind::Through | PadKind::Npth => &["*.Cu", "*.Mask"],
    };
    items.push(node("layers", layers.iter().map(|l| string(l)).collect()));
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
    if pad.kind == PadKind::Smd && custom.is_none() && coverage > 0.0 && coverage < 1.0 {
        items.push(nums("solder_paste_margin_ratio", &[r6((coverage.sqrt() - 1.0) / 2.0)]));
    }
    if let Some((p, _)) = custom {
        items.push(node("options", vec![node("clearance", vec![atom("outline")]), node("anchor", vec![atom("circle")])]));
        let outline = |poly: &Vec<[f64; 2]>| {
            let pts: Vec<[f64; 2]> = poly.iter().map(|q| [q[0] - p[0], place.y(q[1] - p[1])]).collect();
            node("gr_poly", vec![points(&pts), nums("width", &[0.0]), yes_no("fill", true)])
        };
        items.push(node("primitives", pad.polygons.iter().filter(|poly| poly.len() >= 3).map(outline).collect()));
    }
    items.push(uuid);
    node("pad", items)
}
