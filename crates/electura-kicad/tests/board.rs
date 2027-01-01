//! Board export and import on boards built for these tests (no KiCad needed).

mod common;

use common::board_fixture::{asym3, board_difference, odd, routed_project, PLACEMENTS};
use electura_core::board::{pad_nets, placed_pads, sync};
use electura_core::netlist::netlist;
use electura_core::sexpr;
use electura_core::{shape, Block, Board, BoardComponent, BoardSide, Corner, CornerCut, Drawing, Fill, Footprint, Graphic, Keepout, NetClass, Pad, PadKind, PadShape, Part, Pin, Project, Sheet, Symbol, Teardrops, Thermal, Zone};
use electura_kicad::{export_board, export_schematic, import_board};

const TOL: f64 = 1e-4;

/// Export, then import into a copy of the project whose board is `into` (the old board, another
/// one, or none).
fn round_trip(project: &Project, keep_board: bool) -> (Project, Vec<String>) {
    let text = export_board(project).expect("export");
    let mut back = project.clone();
    if !keep_board {
        // Without the old board the link of each component to its schematic part is gone.
        back.board = None;
    }
    let notes = import_board(&text, &mut back).expect("import");
    (back, notes)
}

#[test]
fn two_layer_board_round_trips() {
    let project = routed_project("Two layers", &[asym3(), odd()], 2);
    let board = project.board.as_ref().unwrap();
    assert_eq!(board.components.iter().filter(|c| c.reference.starts_with('U')).count(), 2 * PLACEMENTS.len());
    assert!(board.components.iter().any(|c| c.side == BoardSide::Bottom && c.rot == 217.5));
    // 3 + 5 wired pads per footprint, ten placements each.
    assert_eq!(board.tracks.len(), 80);

    let (back, notes) = round_trip(&project, true);
    assert_eq!(board_difference(&project, &back, TOL, true), None);
    // Nothing is new: the footprints are the ones the project had, under the ids it had.
    assert_eq!(back.footprints, project.footprints);
    assert_eq!(notes, ["Design rules are not part of a KiCad board file: the project's rules were kept."]);
    // The file is the same when it is written again.
    assert_eq!(export_board(&back).unwrap(), export_board(&project).unwrap());
}

#[test]
fn four_layer_board_round_trips() {
    let project = routed_project("Four layers", &[asym3(), odd()], 4);
    let board = project.board.as_ref().unwrap();
    assert_eq!(board.stackup.copper.len(), 4);
    assert!(board.tracks.iter().any(|t| t.layer == 1) && board.tracks.iter().any(|t| t.layer == 2) && board.tracks.iter().any(|t| t.layer == 3));
    assert!(board.vias.iter().any(|v| v.to == 3) && board.vias.iter().any(|v| v.to == 1 || v.to == 2));
    assert_eq!(board.zones.len(), 2);

    let text = export_board(&project).unwrap();
    for needle in ["(1 \"In1.Cu\" signal)", "(2 \"In2.Cu\" signal)", "(31 \"B.Cu\" signal)", "(via blind", "(thickness 0.0175)"] {
        assert!(text.contains(needle), "the export lacks {needle}");
    }
    let (back, _) = round_trip(&project, true);
    assert_eq!(board_difference(&project, &back, TOL, true), None);

    // Layers with names of their own keep them, as KiCad's display names.
    let mut named = project.clone();
    let copper = &mut named.board.as_mut().unwrap().stackup.copper;
    (copper[1].name, copper[2].name) = ("Ground".into(), "Power".into());
    let text = export_board(&named).unwrap();
    assert!(text.contains("(0 \"F.Cu\" signal)") && text.contains("(1 \"In1.Cu\" signal \"Ground\")") && text.contains("(2 \"In2.Cu\" signal \"Power\")"));
    let (back, _) = round_trip(&named, true);
    assert_eq!(board_difference(&named, &back, TOL, true), None);
}

#[test]
fn import_into_a_project_without_board_keeps_the_geometry() {
    let project = routed_project("Fresh", &[asym3(), odd()], 2);
    let text = export_board(&project).unwrap();
    // The same schematic, but no board and no footprints yet.
    let mut fresh = project.clone();
    fresh.board = None;
    fresh.footprints.clear();
    let notes = import_board(&text, &mut fresh).unwrap();
    assert_eq!(notes, ["Design rules are not part of a KiCad board file: the default rules are used."]);
    // Footprints come in under KiCad's `Library:Name`.
    assert_eq!(fresh.footprints.keys().map(String::as_str).collect::<Vec<_>>(), ["Demo:ASYM-3", "Demo:ODD-5", "Demo:TP"]);
    assert_eq!(fresh.footprints["Demo:ASYM-3"].description, "Fixture: three pads, no symmetry");

    // Same board, apart from the ids the footprints go by and the links to the schematic parts.
    let mut expected = project.clone();
    let odd = expected.footprints.remove("kicad:Demo:ODD-5").unwrap();
    expected.footprints.insert("Demo:ODD-5".into(), odd);
    for c in &mut expected.board.as_mut().unwrap().components {
        c.source.clear();
        if c.footprint == "kicad:Demo:ODD-5" {
            c.footprint = "Demo:ODD-5".into();
        }
    }
    assert_eq!(board_difference(&expected, &fresh, TOL, true), None);

    // Every pad is where it was, on the net it was on.
    let (before, after) = (placed_pads(&project, &netlist(&project)), placed_pads(&fresh, &netlist(&fresh)));
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((&a.reference, &a.number, &a.net), (&b.reference, &b.number, &b.net));
        assert!((a.x - b.x).abs() < TOL && (a.y - b.y).abs() < TOL, "{a:?} vs {b:?}");
        assert_eq!((a.first_layer, a.last_layer), (b.first_layer, b.last_layer));
    }
}

#[test]
fn footprints_that_differ_get_their_own_id() {
    let project = routed_project("Variants", &[asym3()], 2);
    let text = export_board(&project).unwrap();
    let mut other = project.clone();
    // The project's footprint of the same name has a pad somewhere else.
    other.footprints.get_mut("Demo:ASYM-3").unwrap().pads[0].x -= 0.3;
    let notes = import_board(&text, &mut other).unwrap();
    assert!(other.footprints.contains_key("Demo:ASYM-3#2"));
    assert_eq!(other.footprints["Demo:ASYM-3#2"].id, "Demo:ASYM-3#2");
    assert_eq!(other.footprints["Demo:ASYM-3#2"].pads, project.footprints["Demo:ASYM-3"].pads);
    let board = other.board.as_ref().unwrap();
    assert!(board.components.iter().filter(|c| c.reference.starts_with('U')).all(|c| c.footprint == "Demo:ASYM-3#2"));
    assert!(notes.iter().any(|n| n.starts_with("1 footprints differ") && n.contains("Demo:ASYM-3#2")), "{notes:?}");
    // All ten placements, on both sides, are one footprint.
    assert_eq!(other.footprints.len(), project.footprints.len() + 1);
}

/// Areas, zone settings and a mounting hole.
#[test]
fn areas_zone_settings_and_holes_round_trip() {
    let mut project = routed_project("Areas", &[asym3()], 2);
    let square = |x: f64, y: f64, a: f64| vec![[x, y], [x + a, y], [x + a, y + a], [x, y + a]];
    let hole = Pad { number: String::new(), kind: PadKind::Npth, shape: PadShape::Round, w: 3.2, h: 3.2, drill: Some(3.2), ..project.footprints.values().next().unwrap().pads[0].clone() };
    project.footprints.insert("Demo:HOLE".into(), Footprint { id: "Demo:HOLE".into(), name: "HOLE".into(), pads: vec![hole], ..Default::default() });
    let (x, y) = { let b = project.board.as_ref().unwrap(); (b.outline.iter().map(|p| p[0]).fold(f64::MAX, f64::min), b.outline.iter().map(|p| p[1]).fold(f64::MAX, f64::min)) };
    let net = netlist(&project).nets[0].name.clone();
    let board = project.board.as_mut().unwrap();
    board.components.push(BoardComponent { reference: "H1".into(), footprint: "Demo:HOLE".into(), x: x + 4.0, y: y + 4.0, free: true, locked: true, ..Default::default() });
    board.cutouts = vec![square(x + 6.0, y + 6.0, 2.0), square(x + 1.0, y + 1.0, 1.0)];
    board.keepouts = vec![
        Keepout { id: "k1".into(), outline: square(x + 1.0, y + 8.0, 2.0), copper: true, vias: true, ..Default::default() },
        Keepout { id: "k2".into(), outline: square(x + 1.0, y + 12.0, 2.0), layers: vec![1], tracks: true, components: true, ..Default::default() },
    ];
    let zone = Zone { net, outline: square(x, y, 20.0), ..Default::default() };
    board.zones = vec![
        Zone { id: "z1".into(), clearance: Some(0.35), priority: 3, locked: true, ..zone.clone() },
        Zone { id: "z2".into(), layer: 1, thermal: Some(Thermal { gap: 0.3, bridge: 0.4 }), ..zone.clone() },
        Zone { id: "z3".into(), thermal: Some(Thermal { gap: 0.0, bridge: 0.0 }), ..zone.clone() },
        Zone { id: "z4".into(), layer: 1, thermal: Some(Thermal { gap: 0.6, bridge: 0.0 }), ..zone },
    ];
    let (back, notes) = round_trip(&project, true);
    let (was, is) = (project.board.as_ref().unwrap(), back.board.as_ref().unwrap());
    assert_eq!((&is.zones, &is.cutouts, &is.keepouts), (&was.zones, &was.cutouts, &was.keepouts));
    assert_eq!(is.components.iter().find(|c| c.reference == "H1"), was.components.last());
    assert_eq!(notes.len(), 1, "{notes:?}");
    // So updating from the schematic leaves it where it is.
    let mut synced = back;
    sync(&mut synced, &|_| None);
    assert!(synced.board.unwrap().components.iter().any(|c| c.reference == "H1"));
}

/// A board as KiCad 10 writes it: nets by name and no net table, new layer numbers, the outline
/// as lines and an arc, and things Electura does not have.
const KICAD10: &str = r#"(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")
  (general (thickness 1.2) (legacy_teardrops no))
  (layers (0 "F.Cu" signal) (4 "In1.Cu" signal "Ground") (6 "In2.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user "F.Silkscreen") (25 "Edge.Cuts" user))
  (setup (stackup (layer "F.Cu" (type "copper") (thickness 0.07)) (layer "dielectric 1" (type "core") (thickness 0.5)) (layer "In1.Cu" (type "copper") (thickness 0.035))))
  (footprint "Demo:TP" (locked yes) (layer "F.Cu") (uuid "a") (at 5 5)
    (property "Reference" "TP1" (at 0 -1) (layer "F.SilkS"))
    (pad "1" smd circle (at 0 0) (size 0.8 0.8) (layers "F.Cu") (net "/SIG") (uuid "b")))
  (footprint "Demo:TP" (layer "B.Cu") (uuid "c") (at 15 5 90)
    (property "Reference" "TP2" (at 0 -1) (layer "B.SilkS"))
    (pad "1" smd circle (at 0 0) (size 0.8 0.8) (layers "B.Cu") (net "/SIG") (uuid "d")))
  (footprint "Demo:TP" (layer "F.Cu") (uuid "e") (at 10 8)
    (property "Reference" "TP2" (at 0 -1) (layer "F.SilkS"))
    (pad "1" smd circle (at 0 0) (size 0.8 0.8) (layers "F.Cu") (net "Net-(X1-Pad1)") (uuid "f")))
  (gr_line (start 2 0) (end 20 0) (layer "Edge.Cuts"))
  (gr_line (start 20 10) (end 20 0) (layer "Edge.Cuts"))
  (gr_line (start 20 10) (end 0 10) (layer "Edge.Cuts"))
  (gr_line (start 0 10) (end 0 2) (layer "Edge.Cuts"))
  (gr_arc (start 0 2) (mid 0.585786 0.585786) (end 2 0) (layer "Edge.Cuts"))
  (gr_circle (center 10 5) (end 11 5) (layer "Edge.Cuts"))
  (gr_line (start 30 30) (end 31 30) (layer "Edge.Cuts"))
  (gr_text "Rev A" (at 3 3) (layer "F.SilkS"))
  (gr_line (start 1 1) (end 2 1) (layer "F.SilkS"))
  (gr_rect (start 1 1) (end 2 2) (layer "F.Cu"))
  (dimension (type aligned) (layer "Dwgs.User"))
  (segment (start 5 5) (end 10 5) (width 0.25) (layer "F.Cu") (net "/SIG") (uuid "g"))
  (segment (start 15 5) (end 10 5) (width 0.25) (locked yes) (layer "B.Cu") (net "/SIG") (uuid "h"))
  (arc (start 10 8) (mid 11 7) (end 12 8) (width 0.2) (layer "In1.Cu") (net "Net-(X1-Pad1)") (uuid "i"))
  (via (at 10 5) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "/SIG") (uuid "j"))
  (via blind (at 12 8) (size 0.5) (drill 0.2) (layers "F.Cu" "In1.Cu") (locked yes) (net "Net-(X1-Pad1)") (uuid "k"))
  (zone (net "/SIG") (layers "In1.Cu" "In2.Cu") (uuid "l") (polygon (pts (xy 1 1) (xy 19 1) (xy 19 9) (xy 1 9))))
  (zone (net "") (layer "F.Cu") (uuid "m") (keepout (tracks not_allowed)) (polygon (pts (xy 1 1) (xy 2 1) (xy 2 2))))
  (zone (net "/SIG") (layer "F.Cu") (uuid "n") (attr (teardrop (type padvia))) (polygon (pts (xy 1 1) (xy 2 1) (xy 2 2))))
)"#;

#[test]
fn imports_a_board_in_the_kicad_10_form() {
    // The schematic has TP1 and TP2 on a net called SIG; KiCad calls it /SIG.
    let mut project = routed_project("K10", &[], 2);
    project.board = None;
    let nets = pad_nets(&netlist(&project));
    let sig = nets[&("TPZ1".to_string(), "1".to_string())].clone();
    for part in &mut project.sheets[0].parts {
        part.reference = part.reference.replace("TPZ", "TP");
    }
    let notes = import_board(KICAD10, &mut project).unwrap();
    let board = project.board.as_ref().unwrap();

    assert_eq!(board.stackup.thickness, 1.2);
    let layers: Vec<(&str, f64)> = board.stackup.copper.iter().map(|c| (c.name.as_str(), c.thickness_um)).collect();
    assert_eq!(layers, [("Top", 70.0), ("Ground", 35.0), ("Inner 2", 35.0), ("Bottom", 35.0)]);

    // The second TP2 is renamed; all three are one footprint.
    let comps: Vec<(&str, f64, f64, f64, BoardSide, bool)> = board.components.iter().map(|c| (c.reference.as_str(), c.x, c.y, c.rot, c.side, c.locked)).collect();
    assert_eq!(
        comps,
        [("TP1", 5.0, 5.0, 0.0, BoardSide::Top, true), ("TP2", 15.0, 5.0, 90.0, BoardSide::Bottom, false), ("TP2_2", 10.0, 8.0, 0.0, BoardSide::Top, false)]
    );
    assert!(board.components.iter().all(|c| c.footprint == "Demo:TP"));

    // /SIG is the schematic's net of TP1 and TP2; the other net keeps its KiCad name.
    assert_eq!(board.tracks.len(), 3);
    assert_eq!((board.tracks[0].net.as_str(), board.tracks[0].layer, board.tracks[0].locked), (sig.as_str(), 0, false));
    assert_eq!((board.tracks[1].net.as_str(), board.tracks[1].layer, board.tracks[1].locked), (sig.as_str(), 3, true));
    let arc = &board.tracks[2];
    assert_eq!((arc.net.as_str(), arc.layer, arc.width, arc.id.as_str()), ("Net-(X1-Pad1)", 1, 0.2, "t3"));
    assert_eq!((arc.pts.as_slice(), arc.arcs.len(), arc.arcs[0].angle.abs()), (&[[10.0, 8.0], [12.0, 8.0]][..], 1, 180.0), "the arc is a true one");
    assert!(arc.points().iter().all(|p| ((p[0] - 11.0).hypot(p[1] - 8.0) - 1.0).abs() < 1e-5));

    let vias: Vec<(&str, &str, usize, usize, bool)> = board.vias.iter().map(|v| (v.id.as_str(), v.net.as_str(), v.from, v.to, v.locked)).collect();
    assert_eq!(vias, [("v1", sig.as_str(), 0, 3, false), ("v2", "Net-(X1-Pad1)", 0, 1, true)]);

    // One zone per copper layer it is on.
    let zones: Vec<(&str, &str, usize)> = board.zones.iter().map(|z| (z.id.as_str(), z.net.as_str(), z.layer)).collect();
    assert_eq!(zones, [("z1", sig.as_str(), 1), ("z2", sig.as_str(), 2)]);

    // The outline is the rounded rectangle, not the hole in it.
    assert_eq!(board.outline.len(), 4);
    let corner = board.outline.iter().position(|p| *p == [0.0, 0.0]).expect("the corner that the arc rounds");
    assert_eq!(board.outline_shape.corners, [Corner { at: corner, cut: CornerCut::Fillet(2.0) }]);
    assert_eq!(shape::bounds(board), [0.0, 0.0, 20.0, 10.0]);
    assert!(!shape::outline(board).contains(&[0.0, 0.0]));
    // And the hole is a true circle.
    assert_eq!(shape::cutout_rings(board).map(|r| r.circle()).collect::<Vec<_>>(), [Some(([10.0, 5.0], 2.0))]);
    let k = &board.keepouts[0];
    assert_eq!((k.layers.as_slice(), k.tracks, k.vias, k.copper, k.components), (&[0][..], true, false, false, false));

    let expect = [
        "1 footprints had no reference of their own or shared one; they were renamed: TP2_2.",
        "1 components on the board are not in the schematic, so their pads have no net: TP2_2.",
        "1 lines on the Edge.Cuts layer do not form a closed shape and are not part of the board here.",
        "Kept for the way back to KiCad, but not shown, checked or manufactured here: 1 dimensions, 1 drawings on copper.",
        "Teardrops: 1 of 2 nets with tracks have them in KiCad. Here all nets have them; switch them off in the net classes that should have none.",
        "1 nets have copper on the board but no pad the schematic knows; their tracks, vias and zones keep the KiCad net name: Net-(X1-Pad1).",
        "Design rules are not part of a KiCad board file: the default rules are used.",
    ];
    assert_eq!(notes, expect);
}

#[test]
fn imports_the_kicad_5_form() {
    let text = r#"(kicad_pcb (version 20171130) (host pcbnew 5.1.9)
  (layers (0 F.Cu signal) (31 B.Cu signal) (44 Edge.Cuts user))
  (net 0 "") (net 1 GND)
  (module Demo:TP (layer B.Cu) (tedit 0) (tstamp 0) (at 5 5 180) locked
    (fp_text reference TP9 (at 0 0) (layer B.SilkS) (effects (font (size 1 1) (thickness 0.15)) (justify mirror)))
    (pad 1 smd rect (at 1 0.5 180) (size 0.8 0.4) (layers B.Cu B.Paste B.Mask) (net 1 GND)))
  (gr_line (start 10 10) (end 0 10) (layer Edge.Cuts) (width 0.1))
  (gr_line (start 10 0) (end 10 10) (layer Edge.Cuts) (width 0.1))
  (gr_arc (start 10 10) (end 0 10) (angle 90) (layer Edge.Cuts) (width 0.1))
  (segment (start 4 4.5) (end 2 4.5) (width 0.3) (layer B.Cu) (net 1))
  (via (at 2 4.5) (size 0.8) (drill 0.4) (layers F.Cu B.Cu) (net 1))
)"#;
    let mut project = Project::new("K5");
    let notes = import_board(text, &mut project).unwrap();
    let board = project.board.as_ref().unwrap();
    let c = &board.components[0];
    // On the back at 180° in KiCad is unturned in Electura: the flip already turned it.
    assert_eq!((c.reference.as_str(), c.side, c.rot, c.locked), ("TP9", BoardSide::Bottom, 0.0, true));
    let pad = &project.footprints["Demo:TP"].pads[0];
    assert_eq!((pad.x, pad.y, pad.rot, pad.side), (1.0, -0.5, 0.0, BoardSide::Top));
    // Where the pad is on the board, as in KiCad: (5, 5) + (1, 0.5) turned half a turn.
    let placed = placed_pads(&project, &netlist(&project));
    assert_eq!((placed[0].x, placed[0].y, placed[0].first_layer), (4.0, 4.5, 1));
    assert_eq!((board.tracks[0].net.as_str(), board.tracks[0].layer, board.vias[0].net.as_str()), ("GND", 1, "GND"));
    // The quarter circle around (10, 10) from (0, 10) runs through the upper left to (10, 0).
    let outline = shape::outline(board);
    assert!(outline.len() > 10, "{outline:?}");
    assert!(outline.iter().all(|p| (-1e-6..=10.0 + 1e-6).contains(&p[0]) && (-1e-6..=10.0 + 1e-6).contains(&p[1])));
    assert!(outline.iter().all(|p| (p[0] - 10.0).hypot(p[1] - 10.0) <= 10.0 + 1e-6));
    assert!(notes.iter().any(|n| n.contains("keep the KiCad net name: GND")), "{notes:?}");
}

#[test]
fn export_needs_a_board_with_its_layers() {
    let mut project = Project::new("Empty");
    assert_eq!(export_board(&project), Err("the project has no board".to_string()));
    project = routed_project("Layers", &[asym3()], 2);
    project.board.as_mut().unwrap().tracks[0].layer = 5;
    assert_eq!(export_board(&project), Err("track 't1' is on copper layer 6 but the board has 2 copper layers".to_string()));
    assert!(import_board("(kicad_sch (version 1))", &mut project).unwrap_err().starts_with("not a KiCad board"));
    // KiCad refuses a board with three copper layers.
    let three = routed_project("Three", &[asym3()], 3);
    assert_eq!(export_board(&three), Err("the board has 3 copper layers; KiCad boards have an even number of them, 32 at most".to_string()));
}

#[test]
fn export_is_a_kicad_8_board() {
    let project = routed_project("Shape", &[asym3(), odd()], 2);
    let text = export_board(&project).unwrap();
    let root = sexpr::parse(&text).unwrap();
    assert_eq!(root.tag(), Some("kicad_pcb"));
    assert_eq!(root.child_text("version"), Some("20240108"));
    // Net 0 is "no net"; the others are the nets on the board, numbered without gaps.
    let nets: Vec<(f64, &str)> = root.children("net").map(|n| (n.arg_f64(0).unwrap(), n.arg_text(1).unwrap())).collect();
    assert_eq!(nets[0], (0.0, ""));
    assert_eq!(nets.len(), 82);
    assert!(nets.iter().enumerate().all(|(i, n)| n.0 == i as f64));

    let board = project.board.as_ref().unwrap();
    let footprints: Vec<&sexpr::Sexpr> = root.children("footprint").collect();
    assert_eq!(footprints.len(), board.components.len());
    // U6 is the three-pad part on the bottom, not turned: flipped top to bottom and at 180°.
    let u6 = footprints.iter().find(|f| f.children("property").any(|p| p.arg_text(1) == Some("U6"))).unwrap();
    assert_eq!(u6.arg_text(0), Some("Demo:ASYM-3"));
    assert_eq!(u6.child_text("layer"), Some("B.Cu"));
    assert_eq!(u6.child("at").unwrap().arg_f64(2), Some(180.0));
    let pad1 = u6.children("pad").find(|p| p.arg_text(0) == Some("1")).unwrap();
    let at = pad1.child("at").unwrap();
    assert_eq!((at.arg_f64(0), at.arg_f64(1), at.arg_f64(2)), (Some(-0.95), Some(-1.1), Some(180.0)));
    assert_eq!(pad1.child("layers").unwrap().arg_text(0), Some("B.Cu"));
    assert!(u6.children("fp_line").all(|l| l.child_text("layer") == Some("B.SilkS")));
    assert_eq!(u6.children("property").find(|p| p.arg_text(0) == Some("Value")).unwrap().arg_text(1), Some("V6"));
    // The kicad: prefix of a library footprint is not part of KiCad's name.
    assert!(footprints.iter().any(|f| f.arg_text(0) == Some("Demo:ODD-5")));
    assert!(!text.contains("kicad:Demo"));
    assert_eq!(root.children("gr_poly").count(), 1);
    assert_eq!(root.children("segment").count(), 160);
    assert_eq!(root.children("zone").count(), 1);
}

/// A footprint's `path` is how KiCad finds its schematic symbol: the uuids of the sheet blocks
/// that lead to the part and of the part itself, as the schematic export writes them.
#[test]
fn footprints_point_at_the_symbols_of_the_exported_schematic() {
    let mut project = Project::new("Linked");
    project.symbols.insert(
        "test:R".into(),
        Symbol { id: "test:R".into(), name: "R".into(), prefix: "R".into(), units: 1, pins: vec![Pin { number: "1".into(), ..Default::default() }], ..Default::default() },
    );
    let part = |id: &str, reference: &str| Part { id: id.into(), symbol: "test:R".into(), unit: 1, reference: reference.into(), value: "1k".into(), ..Default::default() };
    project.sheets[0].parts.push(part("p1", "R1"));
    project.sheets[0].blocks.push(Block { id: "b7".into(), x: 100.0, y: 0.0, w: 50.0, h: 50.0, name: "Sub".into(), sheet: "s2".into(), pins: vec![] });
    let mut sub = Sheet::new("s2", "Sub");
    sub.parts.push(part("p1", "R2"));
    project.sheets.push(sub);
    let mut tp = common::board_fixture::test_point();
    tp.id = "Demo:TP".into();
    project.footprints.insert(tp.id.clone(), tp);
    let comp = |reference: &str, source: &str| BoardComponent { reference: reference.into(), footprint: "Demo:TP".into(), source: source.into(), ..Default::default() };
    project.board = Some(Board { components: vec![comp("R1", "/|p1"), comp("R2", "/b7|p1"), comp("R3", "")], ..Default::default() });

    // (reference → path) on the board.
    let board = sexpr::parse(&export_board(&project).unwrap()).unwrap();
    let path_of = |reference: &str| {
        let fp = board.children("footprint").find(|f| f.children("property").any(|p| p.arg_text(1) == Some(reference))).unwrap();
        fp.child_text("path").map(str::to_string)
    };
    // (reference → sheet path without the root sheet + symbol uuid) in the schematic files.
    let mut expected = std::collections::BTreeMap::new();
    for (name, text) in export_schematic(&project).unwrap() {
        if !name.ends_with(".kicad_sch") {
            continue;
        }
        let sheet = sexpr::parse(&text).unwrap();
        for symbol in sheet.children("symbol") {
            let instance = symbol.child("instances").and_then(|i| i.child("project")).and_then(|p| p.child("path")).unwrap();
            // The sheet path starts with the root sheet's uuid, which a footprint path leaves out.
            let below_root: String = instance.arg_text(0).unwrap().split('/').skip(2).map(|u| format!("/{u}")).collect();
            expected.insert(instance.child_text("reference").unwrap().to_string(), format!("{below_root}/{}", symbol.child_text("uuid").unwrap()));
        }
    }
    assert_eq!(path_of("R1").as_ref(), expected.get("R1"));
    assert_eq!(path_of("R2").as_ref(), expected.get("R2"));
    assert_eq!(path_of("R2").unwrap().matches('/').count(), 2, "sheet block, then symbol");
    assert_eq!(path_of("R3"), None, "a component that names no part has no path");
}

/// Everything that can be drawn on a board comes back as it was, on both sides.
#[test]
fn texts_and_lines_round_trip() {
    let mut project = Project::new("Drawn");
    let line = |pts: &[[f64; 2]], closed: bool, fill: Fill| Graphic::Line { pts: pts.to_vec(), closed, fill, unit: 0 };
    let text = |x: f64, y: f64, anchor: &str| Graphic::Text { x, y, text: format!("Rev \"A\" {anchor}"), size: 1.5, anchor: anchor.into(), unit: 0 };
    let shapes = vec![
        line(&[[1.0, 1.0], [5.0, 1.0], [5.0, 4.0]], false, Fill::None),
        line(&[[1.0, 6.0], [5.0, 6.0], [5.0, 9.0]], true, Fill::Solid),
        Graphic::Rect { x: 8.0, y: 1.0, w: 3.0, h: 2.0, fill: Fill::None, unit: 0 },
        Graphic::Circle { cx: 15.0, cy: 3.0, r: 1.5, fill: Fill::Solid, unit: 0 },
        Graphic::Arc { cx: 20.0, cy: 5.0, r: 2.0, a1: 90.0, a2: 180.0, unit: 0 },
        text(3.0, 12.0, "start"),
        text(13.0, 12.0, "middle"),
        text(33.0, 12.0, "end"),
    ];
    let mut board = Board { outline: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]], ..Default::default() };
    for (layer, width) in [("silk-top", None), ("silk-bottom", Some(0.2)), ("fab", None)] {
        for shape in &shapes {
            board.drawings.push(Drawing { id: format!("d{}", board.drawings.len() + 1), layer: layer.into(), width, shape: shape.clone() });
        }
    }
    project.board = Some(board);
    let (back, notes) = round_trip(&project, true);
    assert_eq!(notes.len(), 1, "{notes:?}");
    let (was, is) = (&project.board.as_ref().unwrap().drawings, &back.board.as_ref().unwrap().drawings);
    assert_eq!(is.len(), was.len());
    for (a, b) in was.iter().zip(is) {
        assert!((&a.id, &a.layer, a.width) == (&b.id, &b.layer, b.width) && common::graphics_close(&a.shape, &b.shape, 1e-5), "{a:?} vs {b:?}");
    }
    assert!(back.board.unwrap().foreign.is_empty());
}

/// A board with things Electura shows in a simpler form or not at all.
const RICH: &str = r#"(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")
  (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
  (footprint "Demo:PART" (layer "B.Cu") (uuid "a") (at 20 10 90) (descr "part") (tags "demo part")
    (property "Reference" "X1" (at 1 2 270) (layer "B.SilkS") (hide yes) (uuid "b") (effects (font (size 0.8 0.8) (thickness 0.12)) (justify mirror)))
    (property "Value" "V" (at 0 -1 90) (layer "B.Fab") (uuid "c") (effects (font (size 1 1) (thickness 0.15)) (justify mirror)))
    (property "MPN" "ABC-1" (at 0 0 90) (layer "B.Fab") (hide yes) (uuid "d") (effects (font (size 1 1) (thickness 0.15)) (justify mirror)))
    (attr smd exclude_from_bom)
    (fp_text user "+" (at -2 1 180) (layer "B.SilkS") (uuid "e") (effects (font (size 1 1) (thickness 0.15)) (justify left mirror)))
    (fp_circle (center 0 0) (end 1 0) (stroke (width 0.1) (type solid)) (fill no) (layer "Cmts.User") (uuid "f"))
    (fp_line (start -1 -1) (end 1 -1) (stroke (width 0.12) (type solid)) (layer "B.SilkS") (uuid "g"))
    (pad "1" smd trapezoid (at -1 0 90) (size 1 1) (rect_delta 0.2 0) (layers "B.Cu" "B.Mask" "B.Paste") (uuid "h"))
    (pad "2" smd rect (at 1 0 90) (size 1 1) (layers "B.Cu" "B.Mask" "B.Paste") (uuid "i"))
    (model "${KICAD10_3DMODEL_DIR}/part.step" (offset (xyz 0 0 1)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))
  (gr_arc (start 0 5) (mid 1.464466 1.464466) (end 5 0) (stroke (width 0.05) (type default)) (layer "Edge.Cuts") (uuid "j"))
  (gr_line (start 5 0) (end 40 0) (stroke (width 0.05) (type default)) (layer "Edge.Cuts") (uuid "k"))
  (gr_line (start 40 0) (end 40 20) (stroke (width 0.05) (type default)) (layer "Edge.Cuts") (uuid "l"))
  (gr_line (start 40 20) (end 0 20) (stroke (width 0.05) (type default)) (layer "Edge.Cuts") (uuid "m"))
  (gr_line (start 0 20) (end 0 5) (stroke (width 0.05) (type default)) (layer "Edge.Cuts") (uuid "n"))
  (gr_text "UP" (at 10 10 90) (layer "F.SilkS") (uuid "o") (effects (font (size 1 1) (thickness 0.15)) (justify left)))
  (gr_text "one\ntwo" (at 10 15) (layer "F.SilkS") (uuid "p") (effects (font (size 1 1) (thickness 0.15))))
  (gr_line (start 1 18) (end 9 18) (stroke (width 0.12) (type dash)) (layer "F.SilkS") (uuid "q"))
  (gr_rect (start 30 1) (end 32 2) (stroke (width 0.1) (type solid)) (fill yes) (layer "F.Cu") (net "GND") (uuid "r"))
  (dimension (type aligned) (layer "Dwgs.User") (uuid "s") (pts (xy 0 0) (xy 40 0)) (height -2))
  (arc (start 20 5) (mid 21 4) (end 22 5) (width 0.2) (layer "F.Cu") (net "GND") (uuid "t"))
)"#;

#[test]
fn what_has_no_counterpart_goes_back_to_kicad() {
    let mut project = Project::new("Rich");
    let notes = import_board(RICH, &mut project).unwrap();
    let board = project.board.clone().unwrap();

    // Shown simply: the turned text stands upright around its middle, two lines are two texts.
    let texts: Vec<(f64, f64, &str, &str)> = board.drawings.iter().filter_map(|d| match &d.shape { Graphic::Text { x, y, text, anchor, .. } => Some((*x, *y, text.as_str(), anchor.as_str())), _ => None }).collect();
    assert_eq!(texts, [(10.0, 9.07, "UP", "middle"), (10.0, 14.19, "one", "middle"), (10.0, 15.81, "two", "middle")]);
    assert!(notes.iter().any(|n| n.contains("simpler form: 1 dashes, 1 texts of several lines, 1 turned text")), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("not shown, checked or manufactured here: 1 dimensions, 1 drawings of footprints on other layers, 1 drawings on copper, 1 texts of footprints")), "{notes:?}");

    let text = export_board(&project).unwrap();
    for needle in [
        r#"(at 10 10 90)"#, r#""one\ntwo""#, "(type dash)", "(dimension", "(type aligned)", "(rect_delta 0.2 0)", "part.step", r#"(tags "demo part")"#, r#""ABC-1""#, r#"(at 1 2 270)"#, "(hide yes)",
        "(attr smd exclude_from_bom)", r#"(at -2 1 180)"#, r#""Cmts.User""#, "(mid 1.464466 1.464466)", "(mid 21 4)",
    ] {
        assert!(text.contains(needle), "the export lacks {needle}:\n{text}");
    }
    let root = sexpr::parse(&text).unwrap();
    let copper = root.children("gr_rect").next().unwrap();
    assert_eq!(copper.child("net").unwrap().args(), root.children("net").find(|n| n.arg_text(1) == Some("GND")).unwrap().args()[..1].to_vec(), "the net of copper by its number");
    // Ids are unique, and a second trip changes nothing.
    let mut ids = Vec::new();
    collect_ids(&root, &mut ids);
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), count);
    let mut again = project.clone();
    import_board(&text, &mut again).unwrap();
    let parts = |p: &Project| p.board.as_ref().unwrap().components.clone();
    assert_eq!(parts(&again), parts(&project));
    assert_eq!(again.board.as_ref().unwrap().foreign, board.foreign);
    assert_eq!(again.board.as_ref().unwrap().drawings, board.drawings);
    assert_eq!(again.board, project.board);
    assert_eq!(again.footprints, project.footprints);
    assert_eq!(export_board(&again).unwrap(), text);

    // On the other side of the board everything goes along.
    let mut moved = project.clone();
    {
        let c = &mut moved.board.as_mut().unwrap().components[0];
        (c.side, c.rot, c.reference) = (BoardSide::Top, 0.0, "X7".into());
    }
    let text = export_board(&moved).unwrap();
    let root = sexpr::parse(&text).unwrap();
    let fp = root.children("footprint").next().unwrap();
    let reference = fp.children("property").next().unwrap();
    assert_eq!((reference.arg_text(1), reference.child_text("layer")), (Some("X7"), Some("F.SilkS")));
    assert_eq!(reference.child("at").unwrap().args().iter().filter_map(|a| a.as_f64()).collect::<Vec<_>>(), [1.0, -2.0]);
    assert!(fp.child("fp_text").unwrap().child("effects").unwrap().child("justify").unwrap().args().len() == 1);

    // What is changed here is written as it is here.
    let mut changed = project.clone();
    let b = changed.board.as_mut().unwrap();
    b.drawings.retain(|d| !matches!(&d.shape, Graphic::Text { text, .. } if text == "two"));
    if let Some(Graphic::Text { x, .. }) = b.drawings.iter_mut().map(|d| &mut d.shape).find(|s| matches!(s, Graphic::Text { text, .. } if text == "UP")) {
        *x += 1.0;
    }
    b.outline[0][0] += 1.0;
    b.tracks[0].arcs.clear();
    changed.footprints.values_mut().next().unwrap().pads[0].w = 2.0;
    let text = export_board(&changed).unwrap();
    for gone in ["(at 10 10 90)", "one\\ntwo", "(rect_delta", "(start 0 5)", "(arc"] {
        assert!(!text.contains(gone), "still {gone}");
    }
    // The round corner is where its corner is now, still round.
    assert_eq!(text.matches("(gr_arc").count(), 1);
    assert!(text.contains("(at 11 9.07)") && text.contains("(type dash)") && text.contains(r#"(gr_text "one""#));
}

fn collect_ids(item: &sexpr::Sexpr, out: &mut Vec<String>) {
    if item.tag() == Some("uuid") {
        out.extend(item.arg_text(0).map(str::to_string));
    }
    item.items().iter().for_each(|i| collect_ids(i, out));
}

/// Round and cut corners, a bent side, a round hole and a slot go to KiCad as lines, arcs and circles and
/// come back as they were.
#[test]
fn the_shape_of_the_board_round_trips() {
    use electura_core::shape::{Drawn, Edit};
    let mut outline = Drawn { pts: vec![[10.0, 10.0], [60.0, 10.0], [60.0, 30.0], [45.0, 30.0], [45.0, 50.0], [10.0, 50.0]], ..Default::default() };
    for e in [
        Edit::Fillet { corners: None, radius: Some(3.0), to: None, step: None },
        Edit::Chamfer { corners: Some(vec![1]), length: Some(2.0), to: None, step: None },
        Edit::Sharp { corners: Some(vec![4, 5]) },
        Edit::Arc { side: 4, angle: Some(-50.0), radius: None, to: None, step: None },
    ] {
        outline.edit(&e).unwrap();
    }
    let mut project = Project::new("Shape");
    let board = project.board.insert(Board::default());
    board.set_outline(outline);
    board.add_cutout(Drawn::circle([20.0, 20.0], 4.0));
    board.add_cutout(Drawn::slot([30.0, 20.0], [38.0, 24.0], 1.5));
    board.add_cutout(Drawn { pts: vec![[15.0, 35.0], [20.0, 35.0], [20.0, 40.0], [15.0, 40.0]], ..Default::default() });
    let text = export_board(&project).unwrap();
    assert_eq!(["(gr_arc", "(gr_circle", "(gr_poly"].map(|t| text.matches(t).count()), [4 + 2, 1, 1]);

    let mut back = Project::new("Back");
    let notes = import_board(&text, &mut back).unwrap();
    assert!(!notes.iter().any(|n| n.contains("Edge.Cuts")), "{notes:?}");
    let (was, is) = (project.board.as_ref().unwrap(), back.board.as_ref().unwrap());
    let area = |b: &Board| electura_core::geom::signed_area2(&shape::outline(b)).abs() / 2.0;
    assert!((area(was) - area(is)).abs() < 1e-3);
    // A cut corner is two corners to KiCad; the rest is what it was.
    assert_eq!(is.outline.len(), was.outline.len() + 1);
    let fillets = is.outline_shape.corners.iter().filter(|c| c.cut == CornerCut::Fillet(3.0)).count();
    assert_eq!((fillets, is.outline_shape.arcs.len()), (3, 1));
    assert!((is.outline_shape.arcs[0].angle.abs() - 50.0).abs() < 1e-4);
    assert_eq!(is.cutouts.len(), 3);
    let circles: Vec<_> = shape::cutout_rings(is).filter_map(|r| r.circle()).collect();
    assert_eq!(circles, [([20.0, 20.0], 4.0)]);
    assert!(is.cutout_shapes.iter().any(|s| s.arcs.len() == 2 && s.arcs.iter().all(|a| (a.angle.abs() - 180.0).abs() < 1e-3)), "the slot: {:?}", is.cutout_shapes);

    // Unchanged it goes back as KiCad has it, changed with the change.
    let again = export_board(&back).unwrap();
    assert_eq!(again.matches("(gr_arc").count(), 6);
    let mut changed = back.clone();
    changed.board.as_mut().unwrap().outline_shape.corners[0].cut = CornerCut::Fillet(1.25);
    let mut third = Project::new("Third");
    import_board(&export_board(&changed).unwrap(), &mut third).unwrap();
    assert!(third.board.unwrap().outline_shape.corners.iter().any(|c| c.cut == CornerCut::Fillet(1.25)));
}

/// KiCad 10 has rectangles with round corners.
#[test]
fn a_rounded_rectangle_keeps_its_radius() {
    let text = r#"(kicad_pcb (version 20250926) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
      (gr_rect (start 0 0) (end 30 20) (radius 2.5) (layer "Edge.Cuts"))
      (gr_poly (pts (xy 5 5) (xy 9 5) (arc (start 10 6) (mid 9.707107 6.707107) (end 9 7)) (xy 5 7)) (layer "Edge.Cuts")))"#;
    let mut project = Project::new("R");
    import_board(text, &mut project).unwrap();
    let b = project.board.unwrap();
    assert_eq!(b.outline_shape.corners.iter().map(|c| c.cut).collect::<Vec<_>>(), [CornerCut::Fillet(2.5); 4]);
    assert_eq!((b.cutouts.len(), b.cutout_shapes[0].arcs.len() + b.cutout_shapes[0].corners.len()), (1, 1));
}

/// A via and two pads on one net with teardrops, and a net of a class that has none.
#[test]
fn teardrops_go_out_as_settings_and_copper_and_come_back_as_a_rule() {
    let mut project = routed_project("Drops", &[asym3()], 2);
    let count = |p: &Project| electura_core::teardrop::teardrops(p, &netlist(p)).len();
    for how in [Teardrops::default(), Teardrops { length: 0.8, max_width: 1.5, curved: true, ..Default::default() }] {
        project.board.as_mut().unwrap().rules.teardrops = Some(how);
        let text = export_board(&project).unwrap();
        assert!(count(&project) > 20);
        assert_eq!(text.matches("(attr (teardrop (type padvia)))").count(), count(&project));
        for keep in [true, false] {
            let (back, notes) = round_trip(&project, keep);
            let board = back.board.as_ref().unwrap();
            assert_eq!(board.rules.teardrops, Some(how));
            assert_eq!((board.zones.len(), count(&back)), (project.board.as_ref().unwrap().zones.len(), count(&project)));
            assert!(!notes.iter().any(|n| n.contains("eardrop")), "{notes:?}");
            assert!(back.footprints.values().all(|f| f.foreign.is_empty()), "no pad is kept for its teardrops");
        }
    }
    // What the rules say per class stays as long as the file says the same.
    let net = project.board.as_ref().unwrap().tracks[0].net.clone();
    let quiet = NetClass { nets: vec![net], teardrops: Some(Teardrops { off: true, ..Default::default() }), ..Default::default() };
    project.board.as_mut().unwrap().rules.classes.insert("quiet".into(), quiet);
    let (back, notes) = round_trip(&project, true);
    assert_eq!(back.board.unwrap().rules, project.board.as_ref().unwrap().rules);
    assert!(!notes.iter().any(|n| n.contains("eardrop")), "{notes:?}");
    let (_, notes) = round_trip(&project, false);
    assert!(notes.iter().any(|n| n.starts_with("Teardrops: ") && n.contains(" nets with tracks have them in KiCad.")), "{notes:?}");
    // Switched off in KiCad they are off here.
    let plain = { let mut p = project.clone(); let r = &mut p.board.as_mut().unwrap().rules; (r.teardrops, r.classes) = (None, Default::default()); export_board(&p).unwrap() };
    assert!(!plain.contains("teardrop_padvia") && !plain.contains("(teardrops"));
    import_board(&plain, &mut project).unwrap();
    assert_eq!(count(&project), 0);
}
