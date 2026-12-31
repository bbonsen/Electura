//! `.kicad_pcb` → Electura board.
//!
//! Read: the copper layers (names, thicknesses, board thickness), every footprint as a board
//! component plus a project footprint, track segments (chained into tracks), track arcs (as
//! short segments), vias, copper zones (outline, clearance, priority, thermal bridges), keep-out
//! areas, and the outline on `Edge.Cuts` with the cut-outs in it. Footprints that are not in the
//! schematic and have no net (mounting holes, logos) or that KiCad marks as only on the board are
//! [`BoardComponent::free`], so that updating from the schematic keeps them. Texts and lines on the
//! silkscreen and on the front fabrication layer become drawings of the board.
//!
//! What Electura has no counterpart for (dimensions, images, drawings on copper and on other
//! layers, where the name of a component stands) is kept for the way back, see [`crate::kept`],
//! and named in a note. Teardrops are not read. Design rules are not in a board file at all (KiCad
//! keeps them in the `.kicad_pro`, see [`crate::project`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use super::{arc_points, default_layer_name, drawings, r6};
use crate::board::export::{attributes, fields};
use crate::footprint::{convert, named, Frame};
use crate::kept::{self, Count, Place};
use crate::net_names::local_name;
use crate::util::{atom, is_hidden, node, norm_deg, string};
use crate::variants::{configuration, has_configuration, names_in, note, said};
use electura_core::board::pad_nets;
use electura_core::geom::point_in_polygon;
use electura_core::netlist::netlist;
use electura_core::pour;
use electura_core::sexpr::{self, Sexpr};
use electura_core::{
    Board, BoardComponent, BoardSide, CopperLayer, Drawing, Footprint, FootprintGraphic, Graphic, Keepout, Pad, PadShape, Project, Stackup, Thermal, Track, Via, Zone,
};

/// Read a `.kicad_pcb` into `project.board` (replacing it) and add its footprints to
/// `project.footprints`.
///
/// The project's schematic stays the source of connectivity: a KiCad net becomes the Electura
/// net its pads are on in the schematic, whatever it is called in KiCad. Footprints get the id
/// KiCad gives them (`Library:Name`); a footprint the project already has under that id (or
/// under `kicad:Library:Name`) is reused when it is the same, and added as `Library:Name#2`
/// when it differs. Name, design rules, what the layout leaves out and the link of each component
/// to its schematic part are kept from the board that is replaced. What the file says about KiCad
/// 10's variants goes to the configurations of the project.
///
/// Returns notes about what could not be carried over.
pub fn import_board(text: &str, project: &mut Project) -> Result<Vec<String>, String> {
    let root = sexpr::parse(text).map_err(|e| format!("board: {e}"))?;
    if root.tag() != Some("kicad_pcb") {
        return Err(format!("not a KiCad board (expected '(kicad_pcb …', found '({} …')", root.tag().unwrap_or("?")));
    }
    let mut notes: Vec<String> = Vec::new();
    let layers = Layers::read(&root);
    let net_names = NetNames::read(&root);
    let schematic = netlist(project);
    let old = project.board.take();

    let mut board = Board { stackup: layers.stackup(&root), ..Default::default() };
    if let Some(old) = &old {
        board.rules = old.rules.clone();
        board.name = old.name.clone();
        board.omitted = old.omitted.clone();
        for key in [kept::PROJECT, kept::RULES] {
            if let Some(list) = old.foreign.get(key) {
                board.foreign.insert(key.to_string(), list.clone());
            }
        }
    }

    // Variants the schematic did not give already.
    let new_variants: Vec<String> = names_in(&root).into_iter().filter(|n| !has_configuration(project, n)).collect();
    let mut fitted: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
    let mut varied: BTreeSet<String> = BTreeSet::new();

    let known: BTreeSet<&str> = schematic.components.iter().map(|c| c.reference.as_str()).collect();

    // --- Footprints -----------------------------------------------------------------------------
    let mut refs: BTreeSet<String> = BTreeSet::new();
    let mut renamed: Vec<String> = Vec::new();
    let mut variants: BTreeSet<String> = BTreeSet::new();
    // (KiCad net, reference, pad number) of every pad that has a net.
    let mut pad_refs: Vec<(String, String, String)> = Vec::new();
    let mut kept_here = Count::default();
    for item in root.args().iter().filter(|i| matches!(i.tag(), Some("footprint") | Some("module"))) {
        let lib_name = item.arg_text(0).unwrap_or("").trim();
        let base_id = if lib_name.is_empty() { "footprint".to_string() } else { lib_name.to_string() };
        let back = item.child_text("layer").is_some_and(|l| layers.index.get(l).is_some_and(|i| *i > 0 && *i + 1 == layers.names.len()));
        let at = item.child("at");
        let (x, y) = (at.and_then(|a| a.arg_f64(0)).unwrap_or(0.0), at.and_then(|a| a.arg_f64(1)).unwrap_or(0.0));
        let angle = at.and_then(|a| a.arg_f64(2)).unwrap_or(0.0);

        let wanted = reference_of(item).unwrap_or_default();
        let mut reference = if wanted.trim().is_empty() { "REF".to_string() } else { wanted.trim().to_string() };
        if !refs.insert(reference.clone()) {
            // Components are told apart by their reference: make it unique.
            let mut n = 2;
            while !refs.insert(format!("{reference}_{n}")) {
                n += 1;
            }
            reference = format!("{reference}_{n}");
            renamed.push(reference.clone());
        }

        let short = base_id.rsplit(':').next().unwrap_or(&base_id).to_string();
        let place = Place { x, y, angle, back };
        let mut fp = convert(item, base_id.clone(), short, &Frame { place, round: r6 });
        let own_items = kept::read(&fp.foreign, kept::KICAD);
        // The attributes go with the component: they say how it is used on this board.
        let without_attr = |items: &[Sexpr]| items.iter().filter(|i| i.tag() != Some("attr")).cloned().collect::<Vec<_>>();
        let own_items = without_attr(&own_items);
        kept::write(&mut fp.foreign, kept::KICAD, &own_items);
        let known_before = project.footprints.len();
        let id = intern_footprint(&mut project.footprints, fp, &base_id, &mut variants);
        let new = project.footprints.len() > known_before;
        let shared = &project.footprints[&id];

        let mut wired = false;
        for pad in item.children("pad") {
            let net = net_names.of(pad);
            if !net.is_empty() {
                wired = true;
                pad_refs.push((net, reference.clone(), pad.arg_text(0).unwrap_or("").to_string()));
            }
        }
        let source = old.as_ref().and_then(|b| b.components.iter().find(|c| c.reference == reference)).map(|c| c.source.clone()).unwrap_or_default();
        let on_board_only = !known.contains(reference.as_str()) && (!wired || item.child("attr").is_some_and(|a| a.has_flag("board_only")));
        let part = schematic.components.iter().find(|c| c.reference == reference);
        let mut component = BoardComponent {
            reference,
            footprint: id.clone(),
            x: r6(x),
            y: r6(y),
            // See the table in the module documentation of `board`.
            rot: r6(norm_deg(if back { 180.0 - angle } else { -angle })),
            side: if back { BoardSide::Bottom } else { BoardSide::Top },
            locked: is_locked(item),
            source,
            free: on_board_only,
            ..Default::default()
        };
        for v in said(item) {
            let source = part.and_then(|p| p.sources().into_iter().next());
            match (source, v.dnp) {
                (Some(source), Some(dnp)) if part.is_some_and(|p| p.dnp != dnp) => drop(fitted.entry(v.name).or_default().insert(source, !dnp)),
                _ => {}
            }
            if v.more {
                varied.insert(component.reference.clone());
            }
        }
        // Keep its name, value and attributes where they are not as Electura writes them.
        let usual = fields(project, &component, shared, part, &place, |_| atom("-"));
        let mut own: Vec<Sexpr> = texts_of(item)
            .filter(|t| !usual.iter().any(|u| u.arg_text(0) == t.arg_text(0) && look_of(u) == look_of(t)))
            .map(|t| place.to_library(&t))
            .collect();
        if let Some(attr) = item.child("attr") {
            let words: Vec<&str> = attr.args().iter().filter_map(|a| a.text()).collect();
            let usual = attributes(shared, on_board_only);
            let dnp = part.is_some_and(|p| p.dnp);
            let same = words.iter().filter(|w| !(dnp && **w == "dnp")).copied().collect::<BTreeSet<_>>() == usual.iter().map(String::as_str).collect();
            if !same {
                own.push(node("attr", words.into_iter().map(atom).collect()));
            }
        }
        kept::write(&mut component.foreign, kept::KICAD, &own);
        let different = !kept::same(&own_items, &without_attr(&kept::read(&shared.foreign, kept::KICAD)));
        if new || different {
            own_items.iter().filter_map(named).for_each(|what| kept_here.add(what));
        }
        if different {
            kept::write(&mut component.foreign, kept::FOOTPRINT, &own_items);
            // Also when there is nothing: the footprint has something this one has not.
            component.foreign.entry(kept::FOOTPRINT.to_string()).or_default();
        }
        board.components.push(component);
    }
    if !renamed.is_empty() {
        notes.push(format!(
            "{} footprints had no reference of their own or shared one; they were renamed: {}.",
            renamed.len(),
            list(renamed.iter().map(String::as_str))
        ));
    }
    if !variants.is_empty() {
        notes.push(format!(
            "{} footprints differ from the footprint of the same name that the project or the board already has; they were added under a numbered id: {}.",
            variants.len(),
            list(variants.iter().map(String::as_str))
        ));
    }
    let strangers: Vec<&str> = board.components.iter().filter(|c| !c.free).map(|c| c.reference.as_str()).filter(|r| !known.contains(r)).collect();
    if !strangers.is_empty() {
        notes.push(format!(
            "{} components on the board are not in the schematic, so their pads have no net: {}.",
            strangers.len(),
            list(strangers.iter().copied())
        ));
    }

    // --- Nets -----------------------------------------------------------------------------------
    let mut nets = NetMap::new(&pad_refs, &pad_nets(&schematic));

    // --- Tracks, vias, zones and drawings ----------------------------------------------------------
    let mut segments: Vec<Segment> = Vec::new();
    let mut edge_items: Vec<Sexpr> = Vec::new();
    let mut skipped: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut arcs: Vec<Sexpr> = Vec::new();
    let mut drawn: Vec<Drawing> = Vec::new();
    // Items as KiCad has them: drawings that are simpler here, and what there is no counterpart for.
    let (mut simpler, mut simpler_items) = (Count::default(), Vec::new());
    let mut kept_items: Vec<Sexpr> = Vec::new();
    let mut keep = |item: &Sexpr, what: &'static str, nets: &mut NetMap| {
        kept_here.add(what);
        let name = net_names.of(item);
        kept_items.push(with_net(&kept::clean(item, true), &if name.is_empty() { String::new() } else { nets.name(&name) }));
    };
    for item in root.args() {
        match item.tag() {
            Some("segment") => {
                let (Some(a), Some(b)) = (xy(item, "start"), xy(item, "end")) else { continue };
                match layers.of(item) {
                    Some(layer) => segments.push(Segment::new(item, &[a, b], layer, &net_names)),
                    None => *skipped.entry("tracks on layers that are not copper layers of the board").or_default() += 1,
                }
            }
            Some("arc") => {
                let (Some(s), Some(m), Some(e)) = (xy(item, "start"), xy(item, "mid"), xy(item, "end")) else { continue };
                if let Some(layer) = layers.of(item) {
                    arcs.push(kept::clean(item, false));
                    let pts = arc_points(s, m, e);
                    segments.extend(pts.windows(2).map(|w| Segment::new(item, &[(w[0][0], w[0][1]), (w[1][0], w[1][1])], layer, &net_names)));
                }
            }
            Some("via") => {
                let Some((x, y)) = xy(item, "at") else { continue };
                let size = item.child_f64("size").unwrap_or(0.0);
                let span: Vec<usize> = item.child("layers").map(|l| l.args().iter().filter_map(|a| a.text()).filter_map(|n| layers.index.get(n).copied()).collect()).unwrap_or_default();
                let (from, to) = match (span.iter().min(), span.iter().max()) {
                    (Some(a), Some(b)) if a != b => (*a, *b),
                    _ => (0, layers.names.len() - 1),
                };
                board.vias.push(Via {
                    id: format!("v{}", board.vias.len() + 1),
                    net: nets.name(&net_names.of(item)),
                    x: r6(x),
                    y: r6(y),
                    diameter: r6(size),
                    drill: r6(item.child_f64("drill").unwrap_or(0.0)),
                    from,
                    to,
                    locked: is_locked(item),
                    ..Default::default()
                });
            }
            Some("zone") => {
                if let Some(rules) = item.child("keepout") {
                    let on = layers.all_of(item);
                    if on.is_empty() {
                        *skipped.entry("keep-out areas on layers that are not copper layers of the board").or_default() += 1;
                        continue;
                    }
                    let no = |what: &str| rules.child_text(what) == Some("not_allowed");
                    for outline in item.children("polygon").filter_map(|p| p.child("pts")).map(polygon_points).filter(|o| o.len() >= 3) {
                        board.keepouts.push(Keepout {
                            id: format!("k{}", board.keepouts.len() + 1),
                            // None listed means every layer.
                            layers: if on.len() == layers.names.len() { Vec::new() } else { on.clone() },
                            outline,
                            tracks: no("tracks"),
                            vias: no("vias"),
                            copper: no("copperpour"),
                            components: no("footprints"),
                        });
                    }
                    continue;
                }
                if item.child("attr").is_some_and(|a| a.child("teardrop").is_some()) {
                    *skipped.entry("teardrops").or_default() += 1;
                    continue;
                }
                let on = layers.all_of(item);
                if on.is_empty() {
                    keep(item, "areas on layers that are not copper", &mut nets);
                    continue;
                }
                let kicad_net = match item.child("net") {
                    Some(_) => net_names.of(item),
                    None => item.child_text("net_name").unwrap_or("").to_string(),
                };
                let kicad_net = if kicad_net.is_empty() { item.child_text("net_name").unwrap_or("").to_string() } else { kicad_net };
                let net = nets.name(&kicad_net);
                let how = item.child("connect_pads");
                let usual = pour::zone_clearance(&board.rules, &Zone { net: net.clone(), ..Default::default() });
                let gap = |tag: &str, usual: f64| item.child("fill").and_then(|f| f.child_f64(tag)).map_or(usual, r6);
                let bridges = Thermal { gap: gap("thermal_gap", pour::THERMAL.gap), bridge: gap("thermal_bridge_width", pour::THERMAL.bridge) };
                let thermal = match how {
                    Some(h) if h.has_flag("yes") => Thermal { gap: 0.0, bridge: 0.0 },
                    Some(h) if h.has_flag("no") => Thermal { bridge: 0.0, ..bridges },
                    _ => bridges,
                };
                let zone = Zone {
                    net,
                    // 0 leaves it to the net class, as not giving it does here.
                    clearance: how.and_then(|h| h.child_f64("clearance")).map(r6).filter(|c| *c > 0.0 && (c - usual).abs() > 1e-9),
                    priority: item.child_f64("priority").unwrap_or(0.0).max(0.0) as u32,
                    thermal: Some(thermal).filter(|t| *t != pour::THERMAL),
                    locked: is_locked(item),
                    ..Default::default()
                };
                for polygon in item.children("polygon") {
                    let outline = polygon.child("pts").map(polygon_points).unwrap_or_default();
                    if outline.len() < 3 {
                        continue;
                    }
                    for layer in &on {
                        board.zones.push(Zone { id: format!("z{}", board.zones.len() + 1), layer: *layer, outline: outline.clone(), ..zone.clone() });
                    }
                }
            }
            Some("gr_line" | "gr_rect" | "gr_poly" | "gr_arc" | "gr_circle" | "gr_curve" | "gr_bezier") => {
                let on: Vec<&str> = item.child("layer").map(|l| l.args().iter().filter_map(|a| a.text()).collect()).unwrap_or_default();
                if on.contains(&"Edge.Cuts") {
                    edge_items.push(kept::clean(item, false));
                } else if let Some(converted) = drawings::convert(item) {
                    if let Some(what) = converted.simpler {
                        simpler.add(what);
                        simpler_items.push(kept::clean(item, false));
                    }
                    drawn.extend(converted.drawings);
                } else if on.iter().any(|l| layers.index.contains_key(*l)) {
                    keep(item, "drawings on copper", &mut nets);
                } else {
                    keep(item, "drawings on other layers", &mut nets);
                }
            }
            Some("gr_text") => match drawings::convert(item) {
                Some(converted) => {
                    if let Some(what) = converted.simpler {
                        simpler.add(what);
                        simpler_items.push(kept::clean(item, false));
                    }
                    drawn.extend(converted.drawings);
                }
                None if layers.of(item).is_some() => keep(item, "texts on copper", &mut nets),
                None => keep(item, "texts on other layers", &mut nets),
            },
            Some("gr_text_box") => keep(item, "text boxes", &mut nets),
            Some("dimension") => keep(item, "dimensions", &mut nets),
            Some("image") => keep(item, "images", &mut nets),
            Some("table") => keep(item, "tables", &mut nets),
            Some("target") => keep(item, "alignment targets", &mut nets),
            Some("group") => *skipped.entry("groups").or_default() += 1,
            Some("generated") => *skipped.entry("length tuning patterns (their tracks were)").or_default() += 1,
            Some("embedded_files") => *skipped.entry("embedded files").or_default() += 1,
            _ => {}
        }
    }
    let (tracks, zero_length) = chain_tracks(segments, &mut nets);
    board.tracks = tracks;
    board.drawings = drawings::join(drawn);
    for (i, d) in board.drawings.iter_mut().enumerate() {
        d.id = format!("d{}", i + 1);
    }
    kept::write(&mut board.foreign, kept::DRAWINGS, &simpler_items);
    kept::write(&mut board.foreign, kept::KICAD, &kept_items);
    if zero_length > 0 {
        *skipped.entry("track segments of zero length").or_default() += zero_length;
    }
    if !arcs.is_empty() {
        kept::write(&mut board.foreign, kept::ARCS, &arcs);
        notes.push(format!("{} curved track segments were approximated by short straight segments.", arcs.len()));
    }

    // --- Outline --------------------------------------------------------------------------------
    let edges = Edges::read(&edge_items);
    if edges.outline.is_empty() {
        notes.push("The board has no closed outline on the Edge.Cuts layer.".to_string());
    } else if edges.curved {
        notes.push("Curves on the Edge.Cuts layer were approximated by short straight segments.".to_string());
    }
    if edges.outside > 0 {
        notes.push(format!("{} closed shapes on the Edge.Cuts layer lie outside the board outline (other boards) and are not part of the board here; the largest shape is the outline.", edges.outside));
    }
    if edges.open > 0 {
        notes.push(format!("{} lines on the Edge.Cuts layer do not form a closed shape and are not part of the board here.", edges.open));
    }
    if edge_items.iter().any(|i| i.tag() != Some("gr_poly")) || edges.curved || edges.outside > 0 {
        kept::write(&mut board.foreign, kept::EDGES, &edge_items);
    }
    (board.outline, board.cutouts) = (edges.outline, edges.cutouts);

    if let Some(list) = simpler.list() {
        notes.push(format!("Texts and lines on the board are shown in a simpler form: {list}. KiCad gets them back as they were unless they are changed here."));
    }
    if let Some(list) = kept_here.list() {
        notes.push(format!("Kept for the way back to KiCad, but not shown, checked or manufactured here: {list}."));
    }
    let layered = root.args().iter().filter(|i| matches!(i.tag(), Some("footprint"))).flat_map(|f| f.children("pad")).filter(|p| p.child("padstack").is_some()).count();
    if layered > 0 {
        *skipped.entry("pads with another shape on other layers (all layers got the shape of the front)").or_default() += layered;
    }
    for (what, count) in &skipped {
        notes.push(format!("Not imported: {count} {what}."));
    }
    notes.extend(nets.notes());
    notes.push(if old.is_some() {
        format!("{RULES_KEPT}: the project's rules were kept.")
    } else {
        format!("{RULES_KEPT}: the default rules are used.")
    });

    for name in &new_variants {
        configuration(project, name).fitted = fitted.remove(name).unwrap_or_default();
    }
    notes.extend(note(&varied));
    project.board = Some(board);
    Ok(notes)
}

/// How the note about design rules starts: who imports the project file as well has no use for it.
pub(crate) const RULES_KEPT: &str = "Design rules are not part of a KiCad board file";

/// Up to eight names, then how many more.
fn list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.collect();
    let shown = names.iter().take(8).copied().collect::<Vec<_>>().join(", ");
    if names.len() > 8 {
        format!("{shown} and {} more", names.len() - 8)
    } else {
        shown
    }
}

pub(crate) fn xy(parent: &Sexpr, tag: &str) -> Option<(f64, f64)> {
    let n = parent.child(tag)?;
    Some((n.arg_f64(0)?, n.arg_f64(1)?))
}

/// `(locked yes)` (KiCad 8 and later) or the bare `locked` flag before that.
pub(crate) fn is_locked(item: &Sexpr) -> bool {
    item.has_flag("locked") || item.child_text("locked") == Some("yes")
}

/// The reference designator of a footprint: its `Reference` property, or the `fp_text reference`
/// of files older than KiCad 8.
fn reference_of(footprint: &Sexpr) -> Option<String> {
    let property = footprint.children("property").find(|p| p.arg_text(0) == Some("Reference")).and_then(|p| p.arg_text(1));
    let text = || footprint.children("fp_text").find(|t| t.arg_text(0) == Some("reference")).and_then(|t| t.arg_text(1));
    property.or_else(text).map(str::to_string)
}

/// The texts of a footprint that are fields, without the empty ones and those KiCad fills in from
/// the schematic. Before KiCad 8 the name and value were an `fp_text`.
fn texts_of(footprint: &Sexpr) -> impl Iterator<Item = Sexpr> + '_ {
    footprint.args().iter().filter_map(|i| {
        let (name, value) = match (i.tag()?, i.arg_text(0)?) {
            ("property", name) => (name, i.arg_text(1)?),
            ("fp_text", "reference") => ("Reference", i.arg_text(1)?),
            ("fp_text", "value") => ("Value", i.arg_text(1)?),
            _ => return None,
        };
        // KiCad 6 and 7 had other fields as `(property "name" "value")`, which are not texts.
        if matches!(name, "Sheetname" | "Sheetfile" | "Sheet name" | "Sheet file") || i.child("at").is_none() || (value.is_empty() && !matches!(name, "Reference" | "Value")) {
            return None;
        }
        let item = kept::clean(i, false);
        let hidden = is_hidden(&item) || item.child("effects").is_some_and(is_hidden);
        let mut items = vec![string(name), string(value)];
        items.extend(item.args().iter().skip(2).filter(|x| x.tag() != Some("hide") && x.text() != Some("hide")).cloned());
        if hidden {
            items.push(node("hide", vec![atom("yes")]));
        }
        Some(node("property", items))
    })
}

/// What a field looks like: its place, layer, size, justification and whether it is shown.
fn look_of(text: &Sexpr) -> (Vec<i64>, Option<&str>, BTreeSet<&str>, bool) {
    let grid = |v: f64| (v * 1e4).round() as i64;
    let at = text.child("at");
    let effects = text.child("effects");
    let font = effects.and_then(|e| e.child("font"));
    let mut numbers: Vec<i64> = (0..2).map(|i| grid(at.and_then(|a| a.arg_f64(i)).unwrap_or(0.0))).collect();
    numbers.push(grid(norm_deg(at.and_then(|a| a.arg_f64(2)).unwrap_or(0.0))));
    numbers.extend((0..2).map(|i| grid(font.and_then(|f| f.child("size")).and_then(|s| s.arg_f64(i)).unwrap_or(1.0))));
    numbers.push(grid(font.and_then(|f| f.child_f64("thickness")).unwrap_or(0.15)));
    let words = effects.and_then(|e| e.child("justify")).map(|j| j.args().iter().filter_map(|a| a.text()).collect()).unwrap_or_default();
    (numbers, text.child_text("layer"), words, is_hidden(text) || effects.is_some_and(is_hidden))
}

/// An item with its net, when it has one, called `name`.
fn with_net(item: &Sexpr, name: &str) -> Sexpr {
    let items = item.items().iter().filter(|i| i.tag() != Some("net_name")).map(|i| if i.tag() == Some("net") { node("net", vec![string(name)]) } else { i.clone() });
    Sexpr::List(items.collect())
}

// ---------------------------------------------------------------------------------------------
// Layers
// ---------------------------------------------------------------------------------------------

struct Layers {
    /// KiCad names of the copper layers from top to bottom.
    names: Vec<String>,
    /// Display names of the copper layers, where the board gives them.
    user: Vec<Option<String>>,
    /// Layer name (KiCad's or the display name) → index.
    index: HashMap<String, usize>,
}

impl Layers {
    fn read(root: &Sexpr) -> Layers {
        // Rows are `(0 "F.Cu" signal "Display name")`.
        let mut rows: Vec<(String, Option<String>)> = Vec::new();
        for row in root.child("layers").map(|l| l.args()).unwrap_or_default() {
            let items = row.items();
            let Some(name) = items.get(1).and_then(|n| n.text()) else { continue };
            if name.ends_with(".Cu") {
                rows.push((name.to_string(), items.get(3).and_then(|n| n.text()).map(str::to_string)));
            }
        }
        if !rows.iter().any(|(n, _)| n == "F.Cu") {
            rows.push(("F.Cu".to_string(), None));
        }
        if !rows.iter().any(|(n, _)| n == "B.Cu") {
            rows.push(("B.Cu".to_string(), None));
        }
        // Top first, the inner layers by their number, bottom last.
        let order = |name: &str| match name {
            "F.Cu" => 0,
            "B.Cu" => usize::MAX,
            inner => inner.trim_start_matches("In").trim_end_matches(".Cu").parse::<usize>().unwrap_or(usize::MAX - 1),
        };
        rows.sort_by_key(|(name, _)| order(name));
        rows.dedup_by(|a, b| a.0 == b.0);
        let mut index = HashMap::new();
        for (i, (name, user)) in rows.iter().enumerate() {
            if let Some(user) = user {
                index.insert(user.clone(), i);
            }
            index.insert(name.clone(), i);
        }
        Layers { names: rows.iter().map(|r| r.0.clone()).collect(), user: rows.into_iter().map(|r| r.1).collect(), index }
    }

    /// The copper layer an item is on.
    fn of(&self, item: &Sexpr) -> Option<usize> {
        self.index.get(item.child_text("layer")?).copied()
    }

    /// All copper layers a zone is on: `(layer "F.Cu")` or `(layers "F.Cu" "In1.Cu")`, where
    /// `*.Cu` stands for every copper layer and `F&B.Cu` for the outer two.
    fn all_of(&self, item: &Sexpr) -> Vec<usize> {
        let mut on = BTreeSet::new();
        for tag in ["layer", "layers"] {
            for name in item.child(tag).map(|l| l.args()).unwrap_or_default().iter().filter_map(|a| a.text()) {
                match name {
                    "*.Cu" => on.extend(0..self.names.len()),
                    "F&B.Cu" => on.extend([0, self.names.len() - 1]),
                    other => on.extend(self.index.get(other).copied()),
                }
            }
        }
        on.into_iter().collect()
    }

    fn stackup(&self, root: &Sexpr) -> Stackup {
        // Copper thicknesses, when the board has a physical stackup.
        let mut thickness: HashMap<&str, f64> = HashMap::new();
        if let Some(stackup) = root.child("setup").and_then(|s| s.child("stackup")) {
            for layer in stackup.children("layer") {
                if let (Some(name), Some(mm)) = (layer.arg_text(0), layer.child_f64("thickness")) {
                    if layer.child_text("type") == Some("copper") {
                        thickness.insert(name, mm);
                    }
                }
            }
        }
        let count = self.names.len();
        let copper = (0..count)
            .map(|i| {
                let default = default_layer_name(i, count);
                CopperLayer {
                    name: self.user[i].clone().filter(|n| !n.trim().is_empty()).unwrap_or(default),
                    thickness_um: thickness.get(self.names[i].as_str()).map_or(35.0, |mm| r6(mm * 1000.0)),
                }
            })
            .collect();
        let total = root.child("general").and_then(|g| g.child_f64("thickness")).filter(|t| *t > 0.0).unwrap_or(1.6);
        Stackup { copper, thickness: r6(total) }
    }
}

// ---------------------------------------------------------------------------------------------
// Nets
// ---------------------------------------------------------------------------------------------

/// The board's net table: files before KiCad 10 refer to nets by number.
struct NetNames {
    by_code: HashMap<String, String>,
}

impl NetNames {
    fn read(root: &Sexpr) -> NetNames {
        let mut by_code = HashMap::new();
        for net in root.children("net") {
            if let (Some(Sexpr::Atom(code)), Some(name)) = (net.args().first(), net.arg_text(1)) {
                by_code.insert(code.clone(), name.to_string());
            }
        }
        NetNames { by_code }
    }

    /// KiCad's name of the net an item is on: `(net 3)`, `(net 3 "GND")` or `(net "GND")`.
    /// Empty when it has none.
    fn of(&self, item: &Sexpr) -> String {
        let Some(net) = item.child("net") else { return String::new() };
        match net.args() {
            [Sexpr::Str(name), ..] | [Sexpr::Atom(_), Sexpr::Str(name), ..] => name.clone(),
            [Sexpr::Atom(code), ..] => self.by_code.get(code).cloned().unwrap_or_default(),
            _ => String::new(),
        }
    }
}

/// KiCad net → Electura net.
struct NetMap {
    /// KiCad net → the schematic nets its pads are on, with the number of pads on each.
    votes: BTreeMap<String, BTreeMap<String, usize>>,
    /// KiCad nets of copper that no schematic pad is on.
    unmatched: BTreeSet<String>,
    /// KiCad nets of copper whose pads are on several schematic nets.
    split: BTreeSet<String>,
}

impl NetMap {
    fn new(pad_refs: &[(String, String, String)], schematic: &BTreeMap<(String, String), String>) -> NetMap {
        let mut votes: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
        for (kicad_net, reference, number) in pad_refs {
            if let Some(net) = schematic.get(&(reference.clone(), number.clone())).filter(|n| !n.is_empty()) {
                *votes.entry(kicad_net.clone()).or_default().entry(net.clone()).or_default() += 1;
            }
        }
        NetMap { votes, unmatched: BTreeSet::new(), split: BTreeSet::new() }
    }

    /// The Electura net of a track, via or zone on a KiCad net: the net most of the KiCad net's
    /// pads are on in the schematic, or the KiCad name without its leading `/`.
    fn name(&mut self, kicad_net: &str) -> String {
        if kicad_net.is_empty() {
            return String::new();
        }
        match self.votes.get(kicad_net) {
            Some(votes) => {
                if votes.len() > 1 {
                    self.split.insert(kicad_net.to_string());
                }
                // Most pads win; the name decides a tie so the result does not depend on order.
                votes.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0))).map(|(name, _)| name.clone()).unwrap_or_default()
            }
            None => {
                self.unmatched.insert(kicad_net.to_string());
                local_name(kicad_net)
            }
        }
    }

    fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if !self.unmatched.is_empty() {
            notes.push(format!(
                "{} nets have copper on the board but no pad the schematic knows; their tracks, vias and zones keep the KiCad net name: {}.",
                self.unmatched.len(),
                list(self.unmatched.iter().map(String::as_str))
            ));
        }
        if !self.split.is_empty() {
            let examples = self.split.iter().take(4).map(|k| {
                let nets = self.votes[k].keys().map(String::as_str).collect::<Vec<_>>().join(", ");
                format!("{k} ({nets})")
            });
            notes.push(format!(
                "{} KiCad nets join pads that the schematic puts on different nets; their copper was given the net of most pads: {}.",
                self.split.len(),
                examples.collect::<Vec<_>>().join("; ")
            ));
        }
        notes
    }
}

// ---------------------------------------------------------------------------------------------
// Footprints
// ---------------------------------------------------------------------------------------------

/// Put a board footprint into the project and return the id it is known by: the id of an equal
/// footprint that is already there, else `base` or the first free `base#n`.
fn intern_footprint(footprints: &mut BTreeMap<String, Footprint>, mut fp: Footprint, base: &str, variants: &mut BTreeSet<String>) -> String {
    for id in [base.to_string(), format!("kicad:{base}")] {
        if footprints.get(&id).is_some_and(|existing| same_footprint(existing, &fp)) {
            return id;
        }
    }
    let mut id = base.to_string();
    let mut n = 1;
    while let Some(existing) = footprints.get(&id) {
        if same_footprint(existing, &fp) {
            return id;
        }
        n += 1;
        id = format!("{base}#{n}");
    }
    if n > 1 {
        variants.insert(id.clone());
    }
    fp.id = id.clone();
    footprints.insert(id.clone(), fp);
    id
}

const TOL: f64 = 1e-4;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

fn near_opt(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => near(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn same_pad(a: &Pad, b: &Pad) -> bool {
    // A rectangle or oval turned half a turn is the same pad, a circle however it is turned.
    let turn = (a.rot - b.rot).rem_euclid(180.0);
    let round = a.shape == PadShape::Round && near(a.w, a.h);
    a.number == b.number
        && a.shape == b.shape
        && a.kind == b.kind
        && a.side == b.side
        && near(a.x, b.x)
        && near(a.y, b.y)
        && near(a.w, b.w)
        && near(a.h, b.h)
        && (round || turn <= TOL || turn >= 180.0 - TOL)
        && near_opt(a.drill, b.drill)
        && near_opt(a.slot, b.slot)
        && near_opt(a.radius, b.radius)
}

/// The corners of a rectangle or closed polygon. KiCad turns the rectangles of a footprint
/// that sits at an odd angle into polygons, so the two have to compare as equal.
fn polygon_of(g: &Graphic) -> Option<(Vec<[f64; 2]>, electura_core::Fill)> {
    match g {
        Graphic::Rect { x, y, w, h, fill, .. } => Some((vec![[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]], *fill)),
        Graphic::Line { pts, closed: true, fill, .. } => Some((pts.clone(), *fill)),
        _ => None,
    }
}

fn same_graphic(a: &FootprintGraphic, b: &FootprintGraphic) -> bool {
    if a.layer != b.layer {
        return false;
    }
    let same_point = |a: &[f64; 2], b: &[f64; 2]| near(a[0], b[0]) && near(a[1], b[1]);
    if let (Some((p, f)), Some((q, g))) = (polygon_of(&a.shape), polygon_of(&b.shape)) {
        // The same corners, starting anywhere, in either direction.
        let n = p.len();
        return f == g
            && n == q.len()
            && (0..n).any(|shift| (0..n).all(|i| same_point(&p[i], &q[(i + shift) % n])) || (0..n).all(|i| same_point(&p[i], &q[(shift + n - i) % n])));
    }
    match (&a.shape, &b.shape) {
        (Graphic::Line { pts: p, closed: false, .. }, Graphic::Line { pts: q, closed: false, .. }) => {
            p.len() == q.len() && (p.iter().zip(q.iter()).all(|(a, b)| same_point(a, b)) || p.iter().zip(q.iter().rev()).all(|(a, b)| same_point(a, b)))
        }
        (Graphic::Circle { cx, cy, r, fill, .. }, Graphic::Circle { cx: cx2, cy: cy2, r: r2, fill: f2, .. }) => {
            fill == f2 && near(*cx, *cx2) && near(*cy, *cy2) && near(*r, *r2)
        }
        (Graphic::Arc { cx, cy, r, a1, a2, .. }, Graphic::Arc { cx: cx2, cy: cy2, r: r2, a1: b1, a2: b2, .. }) => {
            // Compare the ends and the middle: angles of a large arc are sensitive to rounding.
            let pts = |cx: f64, cy: f64, r: f64, a1: f64, a2: f64| [a1, (a1 + a2) / 2.0, a2].map(|a| (cx + r * a.to_radians().cos(), cy + r * a.to_radians().sin()));
            let (p, q) = (pts(*cx, *cy, *r, *a1, *a2), pts(*cx2, *cy2, *r2, *b1, *b2));
            p.iter().zip(&q).all(|(a, b)| (a.0 - b.0).abs() <= 10.0 * TOL && (a.1 - b.1).abs() <= 10.0 * TOL)
        }
        (Graphic::Text { x, y, text, .. }, Graphic::Text { x: x2, y: y2, text: t2, .. }) => text == t2 && near(*x, *x2) && near(*y, *y2),
        _ => false,
    }
}

/// True when two footprints have the same pads and drawings, in any order (KiCad sorts them
/// when it saves a board).
fn same_footprint(a: &Footprint, b: &Footprint) -> bool {
    fn matched<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut free: Vec<&T> = b.iter().collect();
        a.iter().all(|x| match free.iter().position(|y| same(x, y)) {
            Some(i) => {
                free.swap_remove(i);
                true
            }
            None => false,
        })
    }
    matched(&a.pads, &b.pads, same_pad) && matched(&a.graphics, &b.graphics, same_graphic)
}

// ---------------------------------------------------------------------------------------------
// Tracks
// ---------------------------------------------------------------------------------------------

struct Segment {
    a: [f64; 2],
    b: [f64; 2],
    width: f64,
    layer: usize,
    /// KiCad net name.
    net: String,
    locked: bool,
}

impl Segment {
    fn new(item: &Sexpr, ends: &[(f64, f64); 2], layer: usize, nets: &NetNames) -> Segment {
        Segment {
            a: [r6(ends[0].0), r6(ends[0].1)],
            b: [r6(ends[1].0), r6(ends[1].1)],
            width: r6(item.child_f64("width").unwrap_or(0.0)),
            layer,
            net: nets.of(item),
            locked: is_locked(item),
        }
    }
}

/// Nanometre grid key of a point.
fn key(p: [f64; 2]) -> (i64, i64) {
    ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64)
}

/// Join segments into tracks: segments of the same net, layer, width and lock state that meet
/// end to end, where exactly two of them meet, become one polyline. Returns the tracks and the
/// number of zero-length segments that were dropped.
fn chain_tracks(segments: Vec<Segment>, nets: &mut NetMap) -> (Vec<Track>, usize) {
    // Segments that may join share a group.
    let mut groups: HashMap<(String, usize, i64, bool), usize> = HashMap::new();
    let mut group_of: Vec<usize> = Vec::with_capacity(segments.len());
    for s in &segments {
        let next = groups.len();
        group_of.push(*groups.entry((s.net.clone(), s.layer, (s.width * 1e6).round() as i64, s.locked)).or_insert(next));
    }
    let zero = |s: &Segment| key(s.a) == key(s.b);
    // (group, point) → the segments that end there.
    let mut ends: HashMap<(usize, (i64, i64)), Vec<usize>> = HashMap::new();
    for (i, s) in segments.iter().enumerate() {
        if !zero(s) {
            ends.entry((group_of[i], key(s.a))).or_default().push(i);
            ends.entry((group_of[i], key(s.b))).or_default().push(i);
        }
    }
    let mut used = vec![false; segments.len()];
    let mut tracks = Vec::new();
    let mut dropped = 0;
    for i in 0..segments.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        if zero(&segments[i]) {
            dropped += 1;
            continue;
        }
        let group = group_of[i];
        let mut pts: VecDeque<[f64; 2]> = VecDeque::from([segments[i].a, segments[i].b]);
        // Grow at the end, then at the start.
        for forward in [true, false] {
            let mut last = i;
            loop {
                let tip = if forward { pts[pts.len() - 1] } else { pts[0] };
                let here = &ends[&(group, key(tip))];
                if here.len() != 2 {
                    break;
                }
                let next = if here[0] == last { here[1] } else { here[0] };
                if used[next] {
                    break;
                }
                used[next] = true;
                let s = &segments[next];
                let far = if key(s.a) == key(tip) { s.b } else { s.a };
                if forward {
                    pts.push_back(far);
                } else {
                    pts.push_front(far);
                }
                last = next;
            }
        }
        let s = &segments[i];
        tracks.push(Track {
            id: format!("t{}", tracks.len() + 1),
            net: nets.name(&s.net),
            layer: s.layer,
            width: s.width,
            pts: pts.into_iter().collect(),
            locked: s.locked,
            ..Default::default()
        });
    }
    (tracks, dropped)
}

// ---------------------------------------------------------------------------------------------
// Outlines
// ---------------------------------------------------------------------------------------------

/// What the items on `Edge.Cuts` make.
pub(crate) struct Edges {
    pub outline: Vec<[f64; 2]>,
    pub cutouts: Vec<Vec<[f64; 2]>>,
    /// Closed shapes outside the outline.
    pub outside: usize,
    /// Items that do not form a closed shape.
    pub open: usize,
    /// Some of them are curves.
    pub curved: bool,
}

impl Edges {
    pub(crate) fn read(items: &[Sexpr]) -> Edges {
        let curved = items.iter().any(|i| matches!(i.tag(), Some("gr_arc" | "gr_circle" | "gr_curve" | "gr_bezier")) || i.child("pts").is_some_and(|p| p.child("arc").is_some()));
        let (mut loops, open) = close_loops(items.iter().filter_map(outline_path).collect());
        loops.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
        let mut loops = loops.into_iter().map(|l| l.into_iter().map(|p| [r6(p[0]), r6(p[1])]).collect::<Vec<_>>());
        let outline = loops.next().unwrap_or_default();
        let (cutouts, outside): (Vec<_>, Vec<_>) = loops.partition(|l| l.iter().all(|p| point_in_polygon(*p, &outline)));
        Edges { outline, cutouts, outside: outside.len(), open, curved }
    }
}

/// A piece of the board outline: an open run of points, or a shape that is closed by itself.
pub(crate) struct Path {
    pub pts: Vec<[f64; 2]>,
    pub closed: bool,
}

/// The points of `(pts (xy x y) (arc (start …) (mid …) (end …)) …)`, arcs as short segments.
fn polygon_points(pts: &Sexpr) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    for p in pts.args() {
        match p.tag() {
            Some("xy") => {
                if let (Some(x), Some(y)) = (p.arg_f64(0), p.arg_f64(1)) {
                    out.push([r6(x), r6(y)]);
                }
            }
            Some("arc") => {
                if let (Some(s), Some(m), Some(e)) = (xy(p, "start"), xy(p, "mid"), xy(p, "end")) {
                    out.extend(arc_points(s, m, e).into_iter().map(|q| [r6(q[0]), r6(q[1])]));
                }
            }
            _ => {}
        }
    }
    out.dedup_by(|a, b| key(*a) == key(*b));
    if out.len() > 1 && key(out[0]) == key(out[out.len() - 1]) {
        out.pop();
    }
    out
}

/// The outline piece a drawing on `Edge.Cuts` stands for.
pub(crate) fn outline_path(item: &Sexpr) -> Option<Path> {
    match item.tag()? {
        "gr_line" => {
            let (s, e) = (xy(item, "start")?, xy(item, "end")?);
            Some(Path { pts: vec![[s.0, s.1], [e.0, e.1]], closed: false })
        }
        "gr_rect" => {
            let (s, e) = (xy(item, "start")?, xy(item, "end")?);
            Some(Path { pts: vec![[s.0, s.1], [e.0, s.1], [e.0, e.1], [s.0, e.1]], closed: true })
        }
        "gr_poly" => Some(Path { pts: polygon_points(item.child("pts")?), closed: true }),
        "gr_circle" => {
            let (c, e) = (xy(item, "center")?, xy(item, "end")?);
            let r = (e.0 - c.0).hypot(e.1 - c.1);
            // Two half circles through the point opposite `end`.
            let (o, top, bottom) = ((2.0 * c.0 - e.0, 2.0 * c.1 - e.1), (c.0 + (e.1 - c.1), c.1 - (e.0 - c.0)), (c.0 - (e.1 - c.1), c.1 + (e.0 - c.0)));
            if r <= 0.0 {
                return None;
            }
            let mut pts = arc_points(e, top, o);
            pts.pop();
            pts.extend(arc_points(o, bottom, e));
            pts.pop();
            Some(Path { pts, closed: true })
        }
        "gr_arc" => {
            let (s, e) = (xy(item, "start")?, xy(item, "end")?);
            let pts = match xy(item, "mid") {
                Some(m) => arc_points(s, m, e),
                None => {
                    // KiCad 5: `start` is the centre, `end` the first point, `angle` the sweep,
                    // positive toward +y.
                    let sweep = item.child_f64("angle")?;
                    let turn = |deg: f64| {
                        let (sin, cos) = deg.to_radians().sin_cos();
                        (s.0 + (e.0 - s.0) * cos - (e.1 - s.1) * sin, s.1 + (e.0 - s.0) * sin + (e.1 - s.1) * cos)
                    };
                    arc_points(e, turn(sweep / 2.0), turn(sweep))
                }
            };
            Some(Path { pts, closed: false })
        }
        "gr_curve" | "gr_bezier" => {
            let p: Vec<(f64, f64)> = item.child("pts")?.children("xy").filter_map(|q| Some((q.arg_f64(0)?, q.arg_f64(1)?))).collect();
            let [a, b, c, d] = p.as_slice() else { return None };
            let n = 32;
            let pts = (0..=n)
                .map(|i| {
                    let t = i as f64 / n as f64;
                    let u = 1.0 - t;
                    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                    [w[0] * a.0 + w[1] * b.0 + w[2] * c.0 + w[3] * d.0, w[0] * a.1 + w[1] * b.1 + w[2] * c.1 + w[3] * d.1]
                })
                .collect();
            Some(Path { pts, closed: false })
        }
        _ => None,
    }
}

/// Signed area of a polygon.
fn area(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    (0..n).map(|i| pts[i][0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * pts[i][1]).sum::<f64>() / 2.0
}

/// Chain open paths end to end into closed polygons. Ends meet when they are within 10 µm.
/// Returns the polygons and the number of paths left over in chains that do not close.
fn close_loops(paths: Vec<Path>) -> (Vec<Vec<[f64; 2]>>, usize) {
    const GAP: f64 = 0.01;
    let dist = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut open: Vec<Vec<[f64; 2]>> = Vec::new();
    for p in paths {
        if p.pts.len() < 2 {
            continue;
        }
        if p.closed {
            if p.pts.len() >= 3 {
                loops.push(p.pts);
            }
        } else {
            open.push(p.pts);
        }
    }
    let mut left_over = 0;
    while let Some(mut chain) = open.pop() {
        let mut pieces = 1;
        let mut turned = false;
        let closed = loop {
            let (first, last) = (chain[0], chain[chain.len() - 1]);
            if chain.len() >= 3 && dist(first, last) <= GAP {
                chain.pop();
                break true;
            }
            // The nearest free end continues the chain.
            let mut best: Option<(usize, bool, f64)> = None;
            for (i, p) in open.iter().enumerate() {
                for (reversed, end) in [(false, p[0]), (true, p[p.len() - 1])] {
                    let d = dist(last, end);
                    if d <= GAP && best.is_none_or(|b| d < b.2) {
                        best = Some((i, reversed, d));
                    }
                }
            }
            match best {
                Some((i, reversed, _)) => {
                    let mut next = open.swap_remove(i);
                    if reversed {
                        next.reverse();
                    }
                    chain.extend(next.into_iter().skip(1));
                    pieces += 1;
                }
                // Nothing continues this end: try the other end once.
                None if !turned => {
                    turned = true;
                    chain.reverse();
                }
                None => break false,
            }
        };
        chain.dedup_by(|a, b| dist(*a, *b) <= 1e-9);
        if closed && chain.len() >= 3 {
            loops.push(chain);
        } else {
            left_over += pieces;
        }
    }
    (loops, left_over)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chains_outline_pieces_in_any_order_and_direction() {
        let line = |a: [f64; 2], b: [f64; 2]| Path { pts: vec![a, b], closed: false };
        let (loops, open) = close_loops(vec![
            line([0.0, 0.0], [10.0, 0.0]),
            line([10.0, 5.0], [0.0, 5.0]),
            line([10.0, 5.0], [10.0, 0.0]),
            line([0.0, 5.0], [0.0, 0.0]),
            // A stray line.
            line([20.0, 0.0], [30.0, 0.0]),
            Path { pts: vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0]], closed: true },
        ]);
        assert_eq!(open, 1);
        assert_eq!(loops.len(), 2);
        let big = loops.iter().find(|l| l.len() == 4).expect("the rectangle");
        assert!((area(big).abs() - 50.0).abs() < 1e-9);
    }

    #[test]
    fn net_references_in_all_three_forms() {
        let root = sexpr::parse(r#"(kicad_pcb (net 0 "") (net 1 "GND") (a (net 1)) (b (net 1 "GND")) (c (net "/SIG")) (d (net 0)) (e))"#).unwrap();
        let nets = NetNames::read(&root);
        for (tag, name) in [("a", "GND"), ("b", "GND"), ("c", "/SIG"), ("d", ""), ("e", "")] {
            assert_eq!(nets.of(root.child(tag).unwrap()), name, "{tag}");
        }
    }

    #[test]
    fn segments_join_where_two_meet() {
        let nets = NetNames { by_code: HashMap::new() };
        let seg = |a: (f64, f64), b: (f64, f64), layer: usize| {
            let item = sexpr::parse(r#"(segment (width 0.25) (net "N"))"#).unwrap();
            Segment::new(&item, &[a, b], layer, &nets)
        };
        let mut map = NetMap::new(&[], &BTreeMap::new());
        let (tracks, dropped) = chain_tracks(
            vec![
                // Given out of order and against the direction of travel.
                seg((1.0, 0.0), (2.0, 0.0), 0),
                seg((1.0, 0.0), (0.0, 0.0), 0),
                seg((2.0, 0.0), (2.0, 1.0), 0),
                // Another layer: does not join.
                seg((2.0, 1.0), (3.0, 1.0), 1),
                // A T junction: three ends at one point stay three tracks.
                seg((5.0, 0.0), (6.0, 0.0), 0),
                seg((6.0, 0.0), (7.0, 0.0), 0),
                seg((6.0, 0.0), (6.0, 1.0), 0),
                seg((9.0, 9.0), (9.0, 9.0), 0),
            ],
            &mut map,
        );
        assert_eq!(dropped, 1);
        assert_eq!(tracks.len(), 5);
        assert_eq!(tracks[0].pts, vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 1.0]]);
        assert_eq!(tracks[0].id, "t1");
        assert!(tracks.iter().all(|t| t.net == "N"));
        assert_eq!(map.notes().len(), 1);
    }
}
