//! Cut-outs, holes, keep-outs, silkscreen and components that are not from the schematic.

mod board_common;

use board_common::*;
use electura_core::board::sync;
use electura_core::netlist::Severity;
use electura_core::renumber::renumber;
use electura_core::*;

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// Square cut-outs with corners that the milling tool can make.
fn rounded(n: usize) -> Vec<RingShape> {
    vec![RingShape { corners: (0..4).map(|at| Corner { at, cut: CornerCut::Fillet(0.5) }).collect(), arcs: vec![] }; n]
}

fn bore(d: f64) -> Pad {
    Pad { kind: PadKind::Npth, drill: Some(d), ..through("", 0.0, 0.0, d, d) }
}

#[test]
fn copper_keeps_away_from_cut_outs() {
    let mut d = clean();
    d.board().cutouts.push(rect(23.0, 20.3, 4.0, 3.0));
    d.board().cutout_shapes = rounded(1);
    let r = d.drc();
    let e = one(&r, "edge-clearance");
    assert_eq!(e.message, "Track on MID is 0.18 mm from a cut-out; the rule is 0.30 mm.");
    assert!(e.severity == Severity::Error && near(e.y.unwrap(), 20.3));
    d.board().cutouts[0] = rect(23.0, 19.0, 4.0, 3.0);
    assert_eq!(one(&d.drc(), "edge-clearance").message, "Track on MID runs into a cut-out. Keep it 0.30 mm away.");
    d.board().cutouts[0] = rect(23.0, 20.43, 4.0, 3.0);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
}

#[test]
fn cut_outs_lie_inside_the_outline_and_apart() {
    let mut d = clean();
    d.board().cutouts = vec![rect(40.0, 40.0, 5.0, 5.0), rect(47.0, 40.0, 5.0, 5.0)];
    d.board().cutout_shapes = rounded(2);
    assert!(d.drc().issues.is_empty());
    d.board().cutouts[1] = rect(44.0, 40.0, 5.0, 5.0);
    assert_eq!(one(&d.drc(), "cutout").message, "Two cut-outs overlap. Draw them as one, or move them apart.");
    d.board().cutouts[1] = rect(98.0, 40.0, 5.0, 5.0);
    assert_eq!(one(&d.drc(), "cutout").message, "A cut-out reaches the board edge. Make it part of the outline, or move it inside.");
    d.board().cutouts[1] = rect(110.0, 40.0, 5.0, 5.0);
    assert_eq!(one(&d.drc(), "cutout").message, "A cut-out lies outside the board outline. Move it onto the board or delete it.");
}

#[test]
fn holes_keep_their_distance() {
    let mut d = clean();
    d.via("MID", 25.0, 20.0);
    let v = d.via("MID", 25.5, 20.0);
    let r = d.drc();
    let e = one(&r, "hole-clearance");
    assert_eq!(e.message, "The hole of a via on MID is 0.20 mm from the hole of a via on MID; the rule for holes is 0.25 mm.");
    assert!(e.severity == Severity::Error && near(e.x.unwrap(), 25.25) && e.items.contains(&v));
    d.board().rules.hole_clearance = Some(0.2);
    assert!(d.drc().issues.is_empty());
    d.board().vias[1].x = 25.1;
    assert!(one(&d.drc(), "hole-clearance").message.ends_with("run into each other. Move them apart."));
    // Inside a footprint nobody can move them: one warning for all of them.
    let mut d = clean();
    let at = |x: f64| Pad { x, ..bore(1.0) };
    d.footprint("PEGS", vec![at(0.0), at(1.1), at(2.15), at(5.0)]);
    d.place("H1", "PEGS", 50.0, 50.0).free = true;
    let r = d.drc();
    let w = one(&r, "hole-clearance");
    assert_eq!(w.message, "A hole of H1 is 0.05 mm from a hole of H1; the rule for holes is 0.25 mm. The footprint has 1 more place like it.");
    assert_eq!(w.severity, Severity::Warning);
}

#[test]
fn copper_keeps_away_from_holes() {
    let mut d = clean();
    d.footprint("H", vec![bore(3.0)]);
    d.place("H1", "H", 25.0, 21.8).free = true;
    let r = d.drc();
    let e = one(&r, "hole-copper");
    assert_eq!(e.message, "Track on MID is 0.18 mm from a hole of H1; the rule for holes is 0.25 mm.");
    assert_eq!((e.severity, e.layer), (Severity::Error, Some(0)));
    d.board().components[2].y = 20.5;
    assert_eq!(one(&d.drc(), "hole-copper").message, "Track on MID runs into a hole of H1. Move it away.");
    d.board().components[2].y = 21.88;
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    // A plated hole with a thin ring: the copper is far enough away, the hole is not.
    let mut d = clean();
    d.board().rules.clearance = 0.1;
    d.board().rules.min_annular_ring = 0.05;
    let v = d.via("IN", 25.0, 20.5);
    d.board().vias[0].diameter = 0.4;
    d.track("IN", 1, 0.25, &[[25.0, 20.5], [25.0, 25.0]]);
    assert!(of(&d.drc(), "hole-copper").iter().all(|e| e.message.contains("0.22 mm") || e.message.contains("0.23 mm")) && one(&d.drc(), "hole-copper").items.contains(&v));
}

#[test]
fn keep_outs_keep_out_what_they_say() {
    let mut d = clean();
    let v = d.via("MID", 25.0, 20.0);
    let k = |layers: Vec<usize>| Keepout { id: "k1".into(), layers, outline: rect(24.0, 19.0, 2.0, 2.0), ..Default::default() };
    d.board().keepouts.push(k(vec![]));
    assert!(d.drc().issues.is_empty(), "nothing is kept out");
    d.board().keepouts[0].tracks = true;
    let r = d.drc();
    let e = one(&r, "keepout");
    assert_eq!(e.message, "A track on MID is in an area that is kept free of it. Move it out, or change the area.");
    assert_eq!((e.severity, e.layer, e.items.last().unwrap().as_str()), (Severity::Error, Some(0), "k1"));
    d.board().keepouts[0] = Keepout { tracks: true, ..k(vec![1]) };
    assert!(d.drc().issues.is_empty(), "the track is on the other layer");
    d.board().keepouts[0].vias = true;
    assert_eq!(one(&d.drc(), "keepout").items, [v, "k1".to_string()]);
    // Components on the side the area is on; the edge of the area may touch them.
    d.board().keepouts[0] = Keepout { components: true, outline: rect(31.2, 19.0, 4.0, 2.0), ..k(vec![0]) };
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    d.board().keepouts[0].outline = rect(31.0, 19.0, 4.0, 2.0);
    assert_eq!(one(&d.drc(), "keepout").items, ["R2", "k1"]);
    d.board().keepouts[0].layers = vec![1];
    assert!(d.drc().issues.is_empty());
}

#[test]
fn ink_stays_off_the_pads() {
    let mut d = clean();
    let text = |x: f64, layer: &str| Drawing {
        id: "d1".into(),
        layer: layer.into(),
        width: None,
        shape: Graphic::Text { x, y: 20.0, text: "PWR".into(), size: 1.0, anchor: "end".into(), unit: 0 },
    };
    d.board().drawings.push(text(18.7, "silk-top"));
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    d.board().rules.silk_clearance = Some(0.15);
    assert_eq!(one(&d.drc(), "silk-over-pad").message, "The text 'PWR' is 0.10 mm from R1 pad 1; the rule for silkscreen is 0.15 mm.");
    d.board().rules.silk_clearance = None;
    d.board().drawings[0] = text(19.0, "silk-top");
    let r = d.drc();
    let w = one(&r, "silk-over-pad");
    assert_eq!((w.severity, w.items.clone()), (Severity::Warning, vec!["d1".to_string(), "R1".to_string()]));
    assert!(w.message.starts_with("The text 'PWR' runs over R1 pad 1."));
    d.board().drawings[0] = text(19.0, "silk-bottom");
    assert!(d.drc().issues.is_empty());
    // On the back, text runs the other way: to the right of its end.
    d.board().components[0].side = BoardSide::Bottom;
    d.board().drawings[0] = text(18.7, "silk-bottom");
    assert_eq!(one(&d.drc(), "silk-over-pad").items[1], "R1");
    let Graphic::Text { anchor, .. } = &mut d.board().drawings[0].shape else { unreachable!() };
    *anchor = "start".into();
    assert!(d.drc().issues.iter().all(|i| i.code != "silk-over-pad"));
    d.board().components[0].side = BoardSide::Top;
    // The drawing of a component, over the pad of its neighbour.
    d.board().drawings.clear();
    let line = FootprintGraphic::new("silk", Graphic::Line { pts: vec![[0.0, 0.0], [9.5, 0.0]], closed: false, fill: Fill::None, unit: 0 });
    d.project.footprints.insert("L".into(), Footprint { id: "L".into(), name: "L".into(), graphics: vec![line], ..Default::default() });
    let l = d.place("LOGO1", "L", 20.0, 23.0);
    (l.free, l.rot) = (true, -20.0);
    assert!(one(&d.drc(), "silk-over-pad").message.starts_with("Silkscreen of LOGO1 runs over R2 pad 1."));
    d.board().components[2].side = BoardSide::Bottom;
    assert!(d.drc().issues.is_empty());
}

#[test]
fn turned_components_take_the_room_they_take() {
    let mut d = clean();
    d.footprint("LONG", vec![smd("1", -5.0, 0.0, 1.0, 1.0), smd("2", 5.0, 0.0, 1.0, 1.0)]);
    // Two long parts side by side at 45 degrees: the boxes around them overlap by far.
    d.add("J1", "LONG", 60.0, 40.0, &[("1", ""), ("2", "")]).rot = 45.0;
    d.add("J2", "LONG", 61.5, 38.5, &[("1", ""), ("2", "")]).rot = 45.0;
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    d.board().components[3].x = 60.8;
    d.board().components[3].y = 39.2;
    let r = d.drc();
    let w = one(&r, "component-clearance");
    assert_eq!(w.message, "J1 and J2 are 0.13 mm apart; the rule is 0.25 mm.");
    assert!((w.x.unwrap() - 60.4).abs() < 1e-6 && (w.y.unwrap() - 39.6).abs() < 1e-6, "{w:?}");
    d.board().components[3].x = 60.6;
    d.board().components[3].y = 39.4;
    assert_eq!(one(&d.drc(), "component-overlap").message, "J1 and J2 overlap. Move one of them.");
    // In the corner of a board that is cut off at 45 degrees.
    d.board().components.truncate(3);
    d.board().outline = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 80.0], [20.0, 80.0], [0.0, 60.0]];
    d.board().components[2].x = 11.5;
    d.board().components[2].y = 68.5;
assert!(of(&d.drc(), "outside-board").is_empty(), "{:#?}", d.drc().issues);
    d.board().components[2].x = 10.0;
    d.board().components[2].y = 70.0;
    assert!(one(&d.drc(), "outside-board").message.starts_with("J1 reaches"));
}

#[test]
fn components_of_the_board_itself_stay() {
    let mut d = clean();
    d.footprint("H", vec![bore(3.2)]);
    d.place("H1", "H", 5.0, 5.0).free = true;
    d.place("X9", "R", 50.0, 50.0);
    assert_eq!(one(&d.drc(), "not-in-schematic").items, ["X9"]);
    d.board().drawings.push(Drawing { id: "d1".into(), layer: "silk-top".into(), width: None, shape: Graphic::Circle { cx: 1.0, cy: 1.0, r: 1.0, fill: Fill::None, unit: 0 } });
    d.board().cutouts.push(rect(40.0, 40.0, 5.0, 5.0));
    d.board().keepouts.push(Keepout { id: "k1".into(), outline: rect(60.0, 40.0, 5.0, 5.0), ..Default::default() });
    let before = d.project.board.clone().unwrap();
    let report = sync(&mut d.project, &|_| None);
    assert_eq!((report.removed, report.changed.len(), report.added.len()), (vec!["X9".to_string()], 0, 0));
    let b = d.project.board.as_ref().unwrap();
    assert!(b.components.iter().any(|c| c.reference == "H1" && c.free && (c.x, c.y) == (5.0, 5.0)));
    assert_eq!((&b.drawings, &b.cutouts, &b.keepouts), (&before.drawings, &before.cutouts, &before.keepouts));

    // The schematic gets a component called H1: it is another one.
    d.part("H1", "TH", &[("1", ""), ("2", "")]);
    let report = sync(&mut d.project, &|_| None);
    assert_eq!((report.added, report.changed), (vec!["H1".to_string()], vec!["H2".to_string()]));
    let b = d.project.board.as_ref().unwrap();
    let h2 = b.components.iter().find(|c| c.reference == "H2").unwrap();
    assert!(h2.free && h2.footprint == "H" && (h2.x, h2.y) == (5.0, 5.0));
}

/// R1 and R2 joined by a wire without a label, so that the net is called after a pin.
fn unnamed() -> Design {
    let mut d = Design::new();
    d.part("R1", "R", &[("1", "IN"), ("2", "")]);
    d.part("R2", "R", &[("1", ""), ("2", "OUT")]);
    d.project.sheets[0].wires.push(Wire { id: "w1".into(), x1: 20.0, y1: 0.0, x2: 0.0, y2: 100.0, ..Default::default() });
    sync(&mut d.project, &|_| None);
    let place = |d: &mut Design, r: &str, x: f64, y: f64| {
        let c = d.board().components.iter_mut().find(|c| c.reference == r).unwrap();
        (c.x, c.y) = (x, y);
    };
    place(&mut d, "R1", 30.0, 20.0);
    place(&mut d, "R2", 20.0, 20.5);
    d
}

#[test]
fn nets_called_after_a_pin_follow_the_new_number() {
    let mut d = unnamed();
    let name = electura_core::netlist::netlist(&d.project).nets.iter().find(|n| n.nodes.len() == 2).unwrap().name.clone();
    assert_eq!(name, "Net-(R1-2)");
    d.track(&name, 0, 0.25, &[[1.0, 1.0], [2.0, 2.0]]);
    d.via(&name, 3.0, 3.0);
    d.zone(&name, 0, &rect(1.0, 1.0, 2.0, 2.0));
    d.track("IN", 0, 0.25, &[[1.0, 1.0], [2.0, 2.0]]);
    d.project.sheets[0].parts[0].reference = "R8".into();
    sync(&mut d.project, &|_| None);
    let b = d.board();
    assert_eq!([&b.tracks[0].net, &b.vias[0].net, &b.zones[0].net, &b.tracks[1].net], ["Net-(R2-1)", "Net-(R2-1)", "Net-(R2-1)", "IN"]);
}

#[test]
fn numbers_follow_the_place_on_the_board() {
    let mut d = unnamed();
    d.footprint("H", vec![bore(3.2)]);
    d.place("R3", "H", 5.0, 5.0).free = true;
    // In the schematic only, and one on the bottom, further up.
    d.part("R4", "R", &[("1", ""), ("2", "")]);
    d.part("R5", "R", &[("1", ""), ("2", "")]);
    let source = format!("/|{}", d.project.sheets[0].parts[3].id);
    let c = d.place("R5", "R", 10.0, 10.0);
    (c.side, c.source) = (BoardSide::Bottom, source);
    d.track("Net-(R1-2)", 0, 0.25, &[[1.0, 1.0], [2.0, 2.0]]);

    let before = d.project.clone();
    let p = renumber(&before, &before, Ok).unwrap();
    assert_eq!(p.changes.len(), 1);
    // R2 is left of R1 in the same row; R5 is on the bottom; R3 is taken by the hole; R4 is last.
    assert_eq!(p.changes[0].text, "Renumber R1 → R2, R2 → R1, R4 → R5, R5 → R4");
    let done = proposal::apply(&before, &p, None, Some(&before)).unwrap();
    assert!(done.skipped.is_empty());
    let after = done.project;
    let refs: Vec<&str> = after.sheets[0].parts.iter().map(|p| p.reference.as_str()).collect();
    assert_eq!(refs, ["R2", "R1", "R5", "R4"]);
    let b = after.board.as_ref().unwrap();
    assert_eq!(b.components.iter().find(|c| c.reference == "R1").map(|c| c.x), Some(20.0));
    assert_eq!(b.components.iter().find(|c| c.reference == "R3").map(|c| c.free), Some(true));
    assert_eq!(b.tracks[0].net, "Net-(R1-1)");
    let mut synced = after.clone();
    let report = sync(&mut synced, &|_| None);
    assert!(report.changed.is_empty() && report.removed.is_empty(), "{report:?}");
    // Once more: nothing to do.
    assert!(renumber(&after, &after, Ok).unwrap().changes.is_empty());
    assert!(renumber(&Project::new("x"), &Project::new("x"), Ok).is_err());
}

#[test]
fn inner_corners_sharper_than_the_milling_tool_are_found() {
    let mut d = clean();
    d.board().cutouts = vec![rect(40.0, 40.0, 5.0, 5.0)];
    let r = d.drc();
    let w = one(&r, "cutout-corner");
    assert_eq!((w.severity, w.message.as_str()), (Severity::Warning, "4 corners of a cut-out are sharper than the milling tool of 1.00 mm leaves them. Give them a radius of at least 0.50 mm."));
    // With the tool of the board house; one corner is still too sharp.
    d.board().cutout_shapes = rounded(1);
    d.board().rules.cutter = Some(0.8);
    assert!(d.drc().issues.is_empty());
    d.board().cutout_shapes[0].corners[2].cut = CornerCut::Fillet(0.3);
    let r = d.drc();
    let w = one(&r, "cutout-corner");
    assert!(w.message.ends_with("Give it a radius of at least 0.40 mm.") && (w.x.unwrap() - 45.0).abs() < 0.1 && (w.y.unwrap() - 45.0).abs() < 0.1, "{w:#?}");
    // A slot that the tool does not fit in.
    *d.board() = Board { cutouts: vec![], cutout_shapes: vec![], ..d.board().clone() };
    d.board().add_cutout(shape::Drawn::slot([40.0, 40.0], [50.0, 40.0], 0.6));
    assert!(one(&d.drc(), "cutout-corner").message.starts_with("A cut-out is 0.60 mm wide, narrower than the milling tool"));
}

#[test]
fn copper_keeps_away_from_the_curve_and_not_from_the_corner() {
    let mut d = clean();
    // A round hole whose box reaches over the track on MID at y = 20, and whose edge does not.
    d.board().add_cutout(shape::Drawn::circle([25.0, 23.0], 5.1));
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    *d.board() = Board { cutouts: vec![], cutout_shapes: vec![], ..d.board().clone() };
    d.board().add_cutout(shape::Drawn::circle([25.0, 23.0], 5.3));
    let r = d.drc();
    let e = one(&r, "edge-clearance");
    assert!(e.message.starts_with("Track on MID is 0.1") || e.message.starts_with("Track on MID is 0.2"), "{}", e.message);
}
