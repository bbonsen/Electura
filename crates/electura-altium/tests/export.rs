//! Files for Altium, read back by the importer here. No Altium has seen them.

mod common;
#[path = "../../electura-kicad/tests/common/mod.rs"]
mod kicad;

use common::pads::{difference, pads};
use electura_altium::{export_project, import_project, File, ImportResult};
use electura_core::{Project, Thermal};
use kicad::board_fixture::{asym3, free_form, odd, routed_project};

fn there_and_back(p: &Project) -> (Vec<String>, ImportResult) {
    let out = export_project(p, &|_| None);
    let files: Vec<File> = out.files.iter().map(|(n, d)| File { name: n, data: d }).collect();
    (out.warnings, import_project(&files, None).unwrap_or_else(|e| panic!("{e}")))
}

/// A board with every part on it: it says what the parts of sheets are called that are shown several times.
fn with_board(mut p: Project) -> Project {
    let fp = asym3();
    for part in p.sheets.iter_mut().flat_map(|s| &mut s.parts) {
        part.props.insert("footprint".into(), fp.id.clone());
    }
    p.footprints.insert(fp.id.clone(), fp);
    electura_core::board::sync(&mut p, &|_| None);
    p
}

#[test]
fn sheets_come_back_with_the_same_nets() {
    let (project, expected) = kicad::handmade_project();
    let (_, back) = there_and_back(&with_board(project));
    let got = kicad::electura_groups(&back.project, 1);
    assert_eq!(kicad::group_difference(&expected, &got), "", "{:#?}", back.warnings);
    assert_eq!(back.project.sheets.len(), 2);
}

#[test]
fn examples_come_back_with_the_same_nets() {
    for name in ["blinky", "configurations"] {
        let path = format!("{}/../../ui/examples/{name}.electura", env!("CARGO_MANIFEST_DIR"));
        let project: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let project = with_board(project);
        let (_, back) = there_and_back(&project);
        let (a, b) = (kicad::electura_groups(&project, 1), kicad::electura_groups(&back.project, 1));
        assert_eq!(kicad::group_difference(&a, &b), "", "{name}: {:#?}", back.warnings);
        assert_eq!(difference(&pads(&project), &pads(&back.project), 1e-3, true), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn boards_come_back() {
    for layers in [2, 4] {
        let mut project = routed_project("Board", &[asym3(), odd(), free_form()], layers);
        let b = project.board.as_mut().unwrap();
        if let Some(z) = b.zones.first_mut() {
            (z.clearance, z.thermal) = (Some(0.35), Some(Thermal { gap: 0.4, bridge: 0.6 }));
        }
        let (_, back) = there_and_back(&project);
        assert_eq!(difference(&pads(&project), &pads(&back.project), 1e-3, true), Vec::<String>::new(), "{:#?}", back.warnings);
        let (a, b) = (project.board.as_ref().unwrap(), back.project.board.as_ref().unwrap());
        assert_eq!((a.vias.len(), a.zones.len(), a.stackup.copper.len()), (b.vias.len(), b.zones.len(), b.stackup.copper.len()));
        assert!((a.stackup.thickness - b.stackup.thickness).abs() < 1e-3);
        // A ten thousandth less is asked after an import, as Altium's grid is coarser.
        assert!((0.0..1.01e-4).contains(&(a.rules.clearance - b.rules.clearance)) && (a.rules.via_diameter - b.rules.via_diameter).abs() < 1e-4);
        for (x, y) in a.components.iter().zip(&b.components) {
            assert_eq!((&x.reference, x.side, x.locked), (&y.reference, y.side, y.locked));
            assert!((x.rot - y.rot).rem_euclid(360.0) < 1e-3, "{}: {} {}", x.reference, x.rot, y.rot);
        }
        let mut length = [0.0; 2];
        for (n, b) in [a, b].iter().enumerate() {
            length[n] = b.tracks.iter().flat_map(|t| t.pts.windows(2)).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum();
        }
        assert!((length[0] - length[1]).abs() < 1e-2, "{length:?}");
        if !a.zones.is_empty() {
            let special = b.zones.iter().find(|z| z.clearance.is_some()).expect("the zone with rules of its own");
            assert!((special.clearance.unwrap() - 0.35).abs() < 1e-3 && (special.thermal.unwrap().bridge - 0.6).abs() < 1e-3);
        }
        // As many footprints as before: turning and mirroring did not make new ones.
        assert_eq!(back.project.footprints.len(), project.footprints.len(), "{:?}", back.project.footprints.keys());
    }
}

#[test]
fn further_boards_are_further_layouts() {
    let path = format!("{}/../../ui/examples/configurations.electura", env!("CARGO_MANIFEST_DIR"));
    let project: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (told, back) = there_and_back(&project);
    let show = |p: &Project| p.configurations.iter().map(|c| (c.name.clone(), c.layout.clone(), c.fitted.values().filter(|f| !**f).count())).collect::<Vec<_>>();
    assert_eq!(show(&project)[..2], show(&back.project)[..2]);
    assert_eq!(show(&back.project)[2].2, show(&project)[2].2, "what is not fitted");
    // The third uses the second board too, which Altium cannot say: both ways this is told.
    assert!(told.iter().any(|w| w.contains("Small, no lights")) && back.warnings.iter().any(|w| w.contains("2 boards")), "{told:?} {:?}", back.warnings);
}

/// Areas that keep something out, one for every kind and one for all.
fn keepouts(p: &mut Project) -> Vec<(bool, bool, bool)> {
    let kinds = vec![(true, false, false), (false, true, false), (false, false, true), (true, true, false), (true, true, true)];
    let b = p.board.as_mut().unwrap();
    b.keepouts = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let x = 2.0 + 3.0 * i as f64;
            electura_core::Keepout { id: format!("k{i}"), layers: vec![0], outline: vec![[x, 2.0], [x + 2.0, 2.0], [x + 2.0, 4.0], [x, 4.0]], vias: k.0, tracks: k.1, copper: k.2, components: false }
        })
        .collect();
    kinds
}

#[test]
fn keepouts_keep_their_kind() {
    let path = format!("{}/../../ui/examples/configurations.electura", env!("CARGO_MANIFEST_DIR"));
    let mut project: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let kinds = keepouts(&mut project);
    let (_, back) = there_and_back(&project);
    let got: std::collections::BTreeSet<(i64, (bool, bool, bool))> = back.project.board.unwrap().keepouts.iter().map(|k| (k.outline.iter().map(|p| p[0].round() as i64).min().unwrap(), (k.vias, k.tracks, k.copper))).collect();
    assert_eq!(got.into_iter().map(|g| g.1).collect::<Vec<_>>(), kinds);
}

/// Two footprints of one name: the parts name the one they have on the board, so that bringing the
/// board in step with the schematic leaves it as it is.
#[test]
fn updating_the_board_keeps_the_variant_of_a_footprint() {
    let path = format!("{}/../../ui/examples/blinky.electura", env!("CARGO_MANIFEST_DIR"));
    let mut project: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut other = asym3();
    other.id = "Other:ASYM-3".into();
    other.pads[0].x -= 0.5;
    for (i, part) in project.sheets.iter_mut().flat_map(|s| &mut s.parts).enumerate() {
        part.props.insert("footprint".into(), if i % 2 == 0 { asym3().id } else { other.id.clone() });
    }
    for fp in [asym3(), other] {
        project.footprints.insert(fp.id.clone(), fp);
    }
    electura_core::board::sync(&mut project, &|_| None);
    let (_, mut back) = there_and_back(&project);
    let before = back.project.board.clone().unwrap().components;
    assert_eq!(before.iter().map(|c| c.footprint.as_str()).collect::<std::collections::BTreeSet<_>>().len(), 2);
    let report = electura_core::board::sync(&mut back.project, &|_| None);
    assert_eq!((report.added.len(), report.removed.len(), report.changed.len()), (0, 0, 0), "{report:?}");
    assert_eq!(back.project.board.unwrap().components, before);
}

/// Round and cut corners, a bent side, a round hole and a slot are the same on the way back.
#[test]
fn the_shape_of_the_board_comes_back() {
    use electura_core::shape::{self, Drawn, Edit};
    let mut p = routed_project("Shape", &[asym3()], 2);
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
    let (_, back) = there_and_back(&p);
    let (was, is) = (p.board.as_ref().unwrap(), back.project.board.as_ref().unwrap());
    let apart = |a: &[[f64; 2]], b: &[[f64; 2]]| a.iter().map(|p| (0..b.len()).map(|i| electura_core::geom::point_segment_distance(*p, b[i], b[(i + 1) % b.len()])).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
    let corner = |b: &electura_core::Board| { let x = shape::bounds(b); [x[0], x[1]] };
    let (o, n) = (corner(was), corner(is));
    let moved = |r: &[[f64; 2]]| r.iter().map(|p| [p[0] - o[0] + n[0], p[1] - o[1] + n[1]]).collect::<Vec<_>>();
    let far = apart(&moved(&shape::outline(was)), &shape::outline(is)).max(apart(&shape::outline(is), &moved(&shape::outline(was))));
    assert!(far < 0.005, "{far} mm apart");
    // The round corners at the bent side come back as arcs of their own.
    assert_eq!((is.outline_shape.corners.len(), is.outline_shape.arcs.len(), is.cutouts.len()), (1, 3, 2), "{:?} {:#?}", is.outline_shape, back.warnings);
    assert!(shape::cutout_rings(is).any(|r| r.circle().is_some_and(|c| (c.1 - 6.0).abs() < 1e-3)));
    assert!(shape::cutout_rings(is).any(|r| r.slot().is_some_and(|c| (c.2 - 2.0).abs() < 1e-3)), "{:?}", is.cutout_shapes);
}

/// Tracks with arcs are as round on the way back.
#[test]
fn arcs_in_tracks_come_back() {
    use electura_core::{ArcSide, Track};
    let mut p = routed_project("Round", &[asym3()], 2);
    let b = p.board.as_mut().unwrap();
    let (net, layer) = (b.tracks[0].net.clone(), b.tracks[0].layer);
    // To the right, a round corner down, back in half a circle and on; far from everything else.
    let pts = vec![[200.0, 200.0], [210.0, 200.0], [212.0, 202.0], [212.0, 206.0], [215.0, 206.0], [215.0, 200.0]];
    let arcs = vec![ArcSide { at: 1, angle: 90.0 }, ArcSide { at: 3, angle: -180.0 }];
    b.tracks = vec![Track { id: "round".into(), net, layer, width: 0.3, pts, arcs, ..Default::default() }];
    let was = b.tracks[0].clone();
    let (_, back) = there_and_back(&p);
    let q = &back.project;
    let tracks = &q.board.as_ref().unwrap().tracks;
    assert_eq!(tracks.len(), 1, "{tracks:?}");
    let is = &tracks[0];
    let mut angles: Vec<f64> = is.arcs.iter().map(|a| a.angle).collect();
    if (is.pts[0][0] - is.pts[1][0]).abs() < 1e-6 {
        angles.reverse();
        angles.iter_mut().for_each(|a| *a = -*a);
    }
    assert!(angles.len() == 2 && (angles[0] - 90.0).abs() < 1e-3 && (angles[1] + 180.0).abs() < 1e-3, "{is:?}");
    assert!((is.length() - was.length()).abs() < 1e-3 && (is.width - 0.3).abs() < 1e-5, "{} {}", is.length(), was.length());
}
