//! A project that goes to Eagle and comes back is the same project.

mod common;

use common::*;
use electura_core::Project;
use electura_eagle::{export_library, export_project, import_library, import_project};

const SCH: &str = include_str!("fixtures/module.sch");
const BRD: &str = include_str!("fixtures/module.brd");
const SHEETS: &str = include_str!("fixtures/sheets.sch");
const LBR: &str = include_str!("fixtures/test.lbr");

fn there_and_back(p: &Project) -> (Project, Vec<String>, Vec<String>) {
    let out = export_project(p, &electura_footprints::generate);
    let text = |end: &str| out.files.iter().find(|(n, _)| n.ends_with(end)).map(|(_, t)| t.as_str());
    let back = import_project(text(".sch"), text(".brd"), &p.name).unwrap();
    (back.project, out.warnings, back.warnings)
}

#[test]
fn a_project_with_modules_comes_back_the_same() {
    let p = import_project(Some(SCH), Some(BRD), "module").unwrap().project;
    let (q, _, notes) = there_and_back(&p);
    assert_eq!(changes(&p, &q), Vec::<String>::new());
    assert!(!notes.iter().any(|n| n.contains("do not agree") || n.contains("quite the same")), "{notes:#?}");
}

#[test]
fn what_is_written_does_not_change_the_second_time() {
    let p = import_project(Some(SCH), Some(BRD), "module").unwrap().project;
    let first = export_project(&p, &|_| None).files;
    let (q, ..) = there_and_back(&p);
    let second = export_project(&q, &|_| None).files;
    for ((name, a), (_, b)) in first.iter().zip(&second) {
        let other: Vec<_> = a.lines().zip(b.lines()).filter(|(a, b)| a != b).take(5).collect();
        assert!(other.is_empty() && a.lines().count() == b.lines().count(), "{name}: {other:#?}");
    }
}

#[test]
fn several_sheets_come_back_the_same() {
    let p = import_project(Some(SHEETS), None, "sheets").unwrap().project;
    let (q, ..) = there_and_back(&p);
    assert_eq!(changes(&p, &q), Vec::<String>::new());
    assert_eq!(p.sheets.iter().map(|s| &s.name).collect::<Vec<_>>(), q.sheets.iter().map(|s| &s.name).collect::<Vec<_>>());
}

#[test]
fn a_library_comes_back_the_same() {
    let l = import_library(LBR, "parts").unwrap();
    let (text, notes) = export_library(&l.symbols, &l.footprints);
    let back = import_library(&text, "parts").unwrap();
    // A package without them got texts for its name and value: those are only for Eagle.
    let without = |l: &[electura_core::Footprint]| l.iter().cloned().map(|f| electura_core::Footprint { foreign: Default::default(), ..f }).collect::<Vec<_>>();
    assert_eq!(without(&l.footprints), without(&back.footprints));
    assert_eq!(l.symbols, back.symbols);
    assert_eq!(export_library(&back.symbols, &back.footprints).0, text);
    assert!(notes.is_empty(), "{notes:#?}");
}

/// Eagle makes pads and vias larger when their ring is smaller than its rules say.
#[test]
fn small_rings_stay_small() {
    let mut p = import_project(Some(SCH), Some(BRD), "module").unwrap().project;
    p.board.as_mut().unwrap().foreign.clear();
    p.board.as_mut().unwrap().vias[0].diameter = 0.5;
    p.footprints.get_mut("eagle:test:PIN2").unwrap().pads[0].w = 1.2;
    p.footprints.get_mut("eagle:test:PIN2").unwrap().pads[0].h = 1.2;
    let (q, ..) = there_and_back(&p);
    assert!(q.board.as_ref().unwrap().vias.iter().any(|v| v.diameter == 0.5 && v.drill == 0.4));
    assert_eq!(q.footprints["eagle:test:PIN2"].pads, p.footprints["eagle:test:PIN2"].pads);
}

/// The designs that come with Electura, whose names, symbols and footprints are not from Eagle.
#[test]
fn projects_of_electura_come_back_the_same() {
    for (name, text) in [("blinky", include_str!("../../../ui/examples/blinky.electura")), ("configurations", include_str!("../../../ui/examples/configurations.electura"))] {
        let p: Project = serde_json::from_str(text).unwrap();
        let (q, said, notes) = there_and_back(&p);
        println!("{name}: {said:#?} {notes:#?}");
        assert_eq!(changes(&p, &q), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn order_numbers_get_the_names_eagle_users_know() {
    let mut p: Project = serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap();
    let part = p.sheets[0].parts.iter_mut().find(|q| !q.reference.starts_with('#')).unwrap();
    let (id, all) = (part.reference.clone(), [("mouser", "999-TEST"), ("digikey", "TEST-ND"), ("lcsc", "C1"), ("mpn", "TEST"), ("height", "1.75")]);
    part.props.extend(all.map(|(k, v)| (k.to_string(), v.to_string())));
    let sch = export_project(&p, &electura_footprints::generate).files.into_iter().find(|(n, _)| n.ends_with(".sch")).unwrap().1;
    assert!(sch.contains(r#"name="MOUSER" value="999-TEST""#) && sch.contains(r#"name="DIGIKEY" value="TEST-ND""#));
    // The names others give them mean the same.
    for text in [sch.clone(), sch.replace(r#""MOUSER""#, r#""Mouser_Part_Number""#).replace(r#""DIGIKEY""#, r#""DIGI-KEY_PN""#)] {
        let back = import_project(Some(&text), None, "blinky").unwrap().project;
        let part = back.sheets.iter().flat_map(|s| &s.parts).find(|q| q.reference == id).unwrap();
        for (k, v) in all {
            assert_eq!(part.props.get(k).map(String::as_str), Some(v), "{k}");
        }
    }
}

/// Round and cut corners, a bent side, a round hole and a slot are the same on the way back.
#[test]
fn the_shape_of_the_board_comes_back() {
    use electura_core::shape::{self, Drawn, Edit};
    let mut p = import_project(Some(SCH), Some(BRD), "module").unwrap().project;
    let b = p.board.as_mut().unwrap();
    let mut outline = Drawn { pts: vec![[0.0, 0.0], [80.0, 0.0], [80.0, 50.0], [0.0, 50.0]], ..Default::default() };
    for e in [
        Edit::Fillet { corners: None, radius: Some(4.0), to: None, step: None },
        Edit::Chamfer { corners: Some(vec![2]), length: Some(3.0), to: None, step: None },
        Edit::Arc { side: 3, angle: Some(40.0), radius: None, to: None, step: None },
    ] {
        outline.edit(&e).unwrap();
    }
    (b.cutouts, b.cutout_shapes) = (vec![], vec![]);
    b.set_outline(outline);
    b.add_cutout(Drawn::circle([20.0, 20.0], 6.0));
    b.add_cutout(Drawn::slot([30.0, 20.0], [40.0, 25.0], 2.0));
    let out = export_project(&p, &|_| None);
    let brd = &out.files.iter().find(|(n, _)| n.ends_with(".brd")).unwrap().1;
    assert!(brd.contains("curve="), "true arcs in the file");
    let (q, _, notes) = there_and_back(&p);
    assert!(!notes.iter().any(|n| n.contains("outline") || n.contains("edge") || n.contains("arc")), "{notes:#?}");
    let (was, is) = (p.board.as_ref().unwrap(), q.board.as_ref().unwrap());
    let apart = |a: &[[f64; 2]], b: &[[f64; 2]]| a.iter().map(|p| (0..b.len()).map(|i| electura_core::geom::point_segment_distance(*p, b[i], b[(i + 1) % b.len()])).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
    // Moved as a whole, if at all.
    let corner = |b: &electura_core::Board| { let x = shape::bounds(b); [x[0], x[1]] };
    let (o, n) = (corner(was), corner(is));
    let moved = |r: &[[f64; 2]]| r.iter().map(|p| [p[0] - o[0] + n[0], p[1] - o[1] + n[1]]).collect::<Vec<_>>();
    let far = apart(&moved(&shape::outline(was)), &shape::outline(is)).max(apart(&shape::outline(is), &moved(&shape::outline(was))));
    assert!(far < 0.005, "{far} mm apart");
    // The round corners at the bent side come back as arcs of their own.
    assert_eq!((is.outline_shape.corners.len(), is.outline_shape.arcs.len(), is.cutouts.len()), (1, 3, 2), "{:?}", is.outline_shape);
    assert!(shape::cutout_rings(is).any(|r| r.circle().is_some_and(|c| (c.1 - 6.0).abs() < 1e-4)));
    assert!(shape::cutout_rings(is).any(|r| r.slot().is_some_and(|c| (c.2 - 2.0).abs() < 1e-3)), "{:?}", is.cutout_shapes);
}

/// Tracks with arcs are as round on the way back.
#[test]
fn arcs_in_tracks_come_back() {
    use electura_core::{ArcSide, Track};
    let mut p = import_project(Some(SCH), Some(BRD), "module").unwrap().project;
    let b = p.board.as_mut().unwrap();
    let (net, layer) = (b.tracks[0].net.clone(), b.tracks[0].layer);
    // To the right, a round corner down, back in half a circle and on; far from everything else.
    let pts = vec![[200.0, 200.0], [210.0, 200.0], [212.0, 202.0], [212.0, 206.0], [215.0, 206.0], [215.0, 200.0]];
    let arcs = vec![ArcSide { at: 1, angle: 90.0 }, ArcSide { at: 3, angle: -180.0 }];
    b.tracks = vec![Track { id: "round".into(), net, layer, width: 0.3, pts, arcs, ..Default::default() }];
    let was = b.tracks[0].clone();
    let (q, _, _) = there_and_back(&p);
    let tracks = &q.board.as_ref().unwrap().tracks;
    assert_eq!(tracks.len(), 1, "{tracks:?}");
    let is = &tracks[0];
    let mut angles: Vec<f64> = is.arcs.iter().map(|a| a.angle).collect();
    if (is.pts[0][0] - is.pts[1][0]).abs() < 1e-6 {
        angles.reverse();
        angles.iter_mut().for_each(|a| *a = -*a);
    }
    assert!(angles.len() == 2 && (angles[0] - 90.0).abs() < 1e-3 && (angles[1] + 180.0).abs() < 1e-3, "{is:?}");
    assert!((is.length() - was.length()).abs() < 1e-3 && is.width == 0.3, "{} {}", is.length(), was.length());
}
