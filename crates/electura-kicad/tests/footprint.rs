//! Footprint import, on a fixture written for these tests (no KiCad needed).

mod common;

use electura_core::{BoardSide, Fill, Graphic, PadKind, PadShape};
use electura_kicad::import_footprint;

#[test]
fn imports_pads() {
    let fp = import_footprint(&common::fixture("demo_tht.kicad_mod"), "Demo").expect("import");
    assert_eq!(fp.id, "kicad:Demo:Demo_THT_Slot");
    assert_eq!(fp.name, "Demo_THT_Slot");
    assert!(fp.description.starts_with("Fixture: through-hole part"));
    // The paste-only aperture is not a pad.
    assert_eq!(fp.pads.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["1", "2", "3", "", "4", "5", "6"]);

    let p1 = &fp.pads[0];
    assert_eq!((p1.kind, p1.shape, p1.x, p1.y, p1.w, p1.h), (PadKind::Through, PadShape::Rect, -2.54, 0.0, 1.7, 1.7));
    assert_eq!((p1.drill, p1.slot, p1.radius, p1.rot, p1.side), (Some(1.0), None, None, 0.0, BoardSide::Top));

    // A slotted hole: the drill is 0.9 wide and 2.2 long. 90° counter-clockwise is 270° clockwise.
    let p2 = &fp.pads[1];
    assert_eq!((p2.shape, p2.w, p2.h, p2.rot), (PadShape::Oval, 1.7, 3.0, 270.0));
    assert_eq!((p2.drill, p2.slot), (Some(0.9), Some(2.2)));

    assert_eq!(fp.pads[2].shape, PadShape::Round);
    let hole = &fp.pads[3];
    assert_eq!((hole.kind, hole.drill, hole.x, hole.y), (PadKind::Npth, Some(1.1), 0.0, 2.0));

    // The custom pad becomes the bounding rectangle of its copper: 2 x 1 mm, whose centre
    // (0.75, 0.25) in the pad's frame lands at (5 - 0.75, 0 - 0.25) because the pad is turned 180°.
    let p4 = &fp.pads[4];
    assert_eq!((p4.kind, p4.shape, p4.w, p4.h, p4.rot), (PadKind::Smd, PadShape::Rect, 2.0, 1.0, 180.0));
    assert_eq!((p4.x, p4.y), (4.25, -0.25));

    let p5 = &fp.pads[5];
    assert_eq!((p5.shape, p5.radius, p5.side, p5.rot), (PadShape::RoundRect, Some(0.1), BoardSide::Bottom, 315.0));
    assert_eq!((fp.pads[6].shape, fp.pads[6].side), (PadShape::Rect, BoardSide::Top));
}

#[test]
fn imports_graphics_by_layer() {
    let fp = import_footprint(&common::fixture("demo_tht.kicad_mod"), "Demo").expect("import");
    // Comments and back-side silk are dropped; texts are not graphics.
    assert_eq!(fp.graphics.iter().map(|g| g.layer.as_str()).collect::<Vec<_>>(), ["silk", "silk", "silk", "silk", "courtyard", "fab"]);
    assert_eq!(fp.graphics[0].shape, Graphic::Line { pts: vec![[-3.0, -2.5], [3.0, -2.5]], closed: false, fill: Fill::None, unit: 0 });
    // The arc bulges to the right (+x) from the top point to the bottom point: with y down that
    // is the increasing-angle sweep from 270° to 450°.
    assert_eq!(fp.graphics[2].shape, Graphic::Arc { cx: 0.0, cy: -1.5, r: 1.0, a1: 270.0, a2: 450.0, unit: 0 });
    assert_eq!(fp.graphics[3].shape, Graphic::Circle { cx: -2.54, cy: -3.2, r: 0.2, fill: Fill::Solid, unit: 0 });
    assert_eq!(fp.graphics[4].shape, Graphic::Rect { x: -3.5, y: -3.0, w: 7.0, h: 6.0, fill: Fill::None, unit: 0 });
    assert!(matches!(&fp.graphics[5].shape, Graphic::Line { pts, closed: true, .. } if pts.len() == 4));
}

#[test]
fn reads_the_kicad_5_form_and_rejects_other_files() {
    let old = r#"(module Old_0805 (layer F.Cu) (tedit 5B301BBD)
        (descr "old style")
        (fp_arc (start 0 0) (end 1 0) (angle 90) (layer F.SilkS) (width 0.12))
        (fp_arc (start 0 0) (end 1 0) (angle -90) (layer F.SilkS) (width 0.12))
        (pad 1 smd rect (at -1 0) (size 1 1.25) (layers F.Cu F.Paste F.Mask))
        (pad 2 smd rect (at 1 0 90) (size 1 1.25) (layers F.Cu F.Paste F.Mask)))"#;
    let fp = import_footprint(old, "Legacy").expect("import");
    assert_eq!((fp.id.as_str(), fp.pads.len(), fp.description.as_str()), ("kicad:Legacy:Old_0805", 2, "old style"));
    assert_eq!(fp.graphics[0].shape, Graphic::Arc { cx: 0.0, cy: 0.0, r: 1.0, a1: 0.0, a2: 90.0, unit: 0 });
    assert_eq!(fp.graphics[1].shape, Graphic::Arc { cx: 0.0, cy: 0.0, r: 1.0, a1: 270.0, a2: 360.0, unit: 0 });
    assert_eq!(fp.pads[1].rot, 270.0);

    assert!(import_footprint("(kicad_sch)", "x").unwrap_err().contains("not a KiCad footprint"));
    assert!(import_footprint("(footprint", "x").is_err());
}
