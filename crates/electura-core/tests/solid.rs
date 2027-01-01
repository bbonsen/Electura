//! Bodies, the mesh of a board and collisions, measured against sizes worked out by hand.

use electura_core::netlist::netlist;
use electura_core::solid::body::{body, drawn, read_height, Basis};
use electura_core::solid::collide::collisions;
use electura_core::solid::layers::{layers, Area, Hole, Plotted};
use electura_core::solid::mesh::Mesh;
use electura_core::solid::{parts, Frame, Loop, Material, Placement, Profile, Solid};
use electura_core::*;
use std::f64::consts::PI;

fn near(a: f64, b: f64, by: f64, what: &str) {
    assert!((a - b).abs() <= by, "{what}: {a}, not {b}");
}

/// Every edge of a closed mesh is walked once each way.
fn closed(m: &Mesh) {
    use std::collections::HashMap;
    let key = |i: u32| m.points[i as usize].map(|v| (v * 1e4).round() as i64);
    let mut seen: HashMap<([i64; 3], [i64; 3]), i32> = HashMap::new();
    for t in &m.triangles {
        for k in 0..3 {
            let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
            if a != b {
                *seen.entry((a, b)).or_default() += 1;
                *seen.entry((b, a)).or_default() -= 1;
            }
        }
    }
    let open = seen.values().filter(|n| **n != 0).count();
    assert_eq!(open, 0, "{open} open edges");
}

fn mesh(s: &Solid) -> Mesh {
    let mut m = Mesh::default();
    m.solid(s);
    m
}

#[test]
fn a_plate_with_holes_has_its_volume_and_is_closed() {
    let square = Loop::Points(vec![[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]]);
    let holes = vec![Loop::Circle { at: [5.0, 5.0], r: 1.6 }, Loop::Slot { a: [12.0, 4.0], b: [15.0, 6.0], r: 0.5 }];
    let slot = 13f64.sqrt() + PI * 0.25;
    let want = (200.0 - PI * 1.6 * 1.6 - slot) * 1.6;
    // Lying and standing: the same solid whichever way it is turned.
    for frame in [Frame::level(0.0), Frame { o: [3.0, 4.0, 5.0], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] }] {
        let m = mesh(&Solid { frame, profile: Profile { outline: square.clone(), holes: holes.clone() }, length: 1.6, material: Material::Laminate });
        closed(&m);
        near(m.volume(), want, 0.2, "mm³");
    }
}

/// A footprint with a drawn body and pads `(x, y, w, h, drill)`.
fn footprint(name: &str, b: [f64; 4], pads: &[(f64, f64, f64, f64, Option<f64>)]) -> Footprint {
    let pad = |(i, p): (usize, &(f64, f64, f64, f64, Option<f64>))| Pad {
        number: (i + 1).to_string(),
        x: p.0,
        y: p.1,
        w: p.2,
        h: p.3,
        drill: p.4,
        kind: if p.4.is_some() { PadKind::Through } else { PadKind::Smd },
        ..Default::default()
    };
    Footprint {
        id: format!("Test:{name}"),
        name: name.into(),
        pads: pads.iter().enumerate().map(pad).collect(),
        graphics: vec![FootprintGraphic::new("fab", Graphic::Rect { x: b[0], y: b[1], w: b[2] - b[0], h: b[3] - b[1], fill: Fill::None, unit: 0 })],
        ..Default::default()
    }
}

fn chip() -> Footprint {
    footprint("C_0805_2012Metric", [-1.0, -0.625, 1.0, 0.625], &[(-0.95, 0.0, 1.0, 1.45, None), (0.95, 0.0, 1.0, 1.45, None)])
}

#[test]
fn heights_come_from_the_part_the_name_the_family_or_a_guess() {
    let of = |fp: &Footprint, given| body(fp, given, 1.6).map(|b| (b.height, b.basis)).unwrap();
    assert_eq!(of(&chip(), None), (1.25, Basis::Usual));
    assert_eq!(of(&chip(), Some(0.9)), (0.9, Basis::Given));
    let named = |name: &str| of(&footprint(name, [-1.75, -1.4, 1.75, 1.4], &[(-1.5, 0.0, 1.3, 2.3, None), (1.5, 0.0, 1.3, 2.3, None)]), None);
    assert_eq!(named("CP_EIA-3528-21_Kemet-B"), (2.1, Basis::Name));
    assert_eq!(named("CP_EIA-7343-438_Kemet-V"), (4.38, Basis::Name));
    assert_eq!(named("CP_Elec_6.3x7.7"), (7.7, Basis::Name));
    assert_eq!(named("SW_Push_1TS009xxxx-xxxx-xxxx_6x6x5mm"), (5.0, Basis::Name));
    assert_eq!(named("SW_PUSH_6mm_H9.5mm"), (9.5, Basis::Name));
    assert_eq!(named("Something_3.5x2.8mm").1, Basis::Guess);
    assert_eq!(["5", "5.2 mm", "5,2mm", " 12 "].map(read_height), [Some(5.0), Some(5.2), Some(5.2), Some(12.0)]);
    assert_eq!(["", "tall", "0", "-3", "1e9", "NaN", "inf"].map(read_height), [None; 7]);
}

#[test]
fn a_body_reaches_its_height_and_is_made_of_closed_solids() {
    let smd = |n: usize| -> Vec<(f64, f64, f64, f64, Option<f64>)> { (0..n).map(|i| (if i < n / 2 { -2.5 } else { 2.5 }, (i % (n / 2)) as f64 * 1.27 - 1.9, 1.95, 0.6, None)).collect() };
    let tht = |n: usize| -> Vec<(f64, f64, f64, f64, Option<f64>)> { (0..n).map(|i| (i as f64 * 2.54, 0.0, 1.6, 1.6, Some(1.0))).collect() };
    let cases: Vec<Footprint> = vec![
        chip(),
        footprint("SOIC-8_3.9x4.9mm_P1.27mm", [-1.95, -2.45, 1.95, 2.45], &smd(8)),
        footprint("DIP-4_W7.62mm", [1.0, -1.3, 6.6, 1.3], &[(0.0, 0.0, 1.6, 1.6, Some(0.8)), (7.62, 0.0, 1.6, 1.6, Some(0.8))]),
        footprint("TO-220-3_Vertical", [-2.46, -3.15, 7.54, 1.25], &tht(3)),
        footprint("PinHeader_1x03_P2.54mm_Vertical", [-1.27, -1.27, 6.35, 1.27], &tht(3)),
        footprint("R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal", [1.93, -1.25, 8.23, 1.25], &[(0.0, 0.0, 1.6, 1.6, Some(0.8)), (10.16, 0.0, 1.6, 1.6, Some(0.8))]),
        footprint("R_Axial_DIN0207_L6.3mm_D2.5mm_P2.54mm_Vertical", [-1.25, -1.25, 1.25, 1.25], &tht(2)),
        footprint("C_Disc_D5.0mm_W2.5mm_P5.00mm", [0.0, -1.25, 5.0, 1.25], &[(0.0, 0.0, 1.6, 1.6, Some(0.8)), (5.0, 0.0, 1.6, 1.6, Some(0.8))]),
        footprint("D_MiniMELF", [-1.65, -0.8, 1.65, 0.8], &smd(2)),
        footprint("Unknown", [-5.0, -5.0, 5.0, 5.0], &tht(2)),
    ];
    for fp in cases {
        for given in [None, Some(0.7), Some(31.0)] {
            let b = body(&fp, given, 1.6).unwrap();
            let top = b.solids.iter().map(|s| s.extent()[1][2]).fold(0.0, f64::max);
            near(top, b.height, 0.02, &fp.name);
            for s in &b.solids {
                let m = mesh(s);
                closed(&m);
                assert!(m.volume() > 0.0, "{}: inside out", fp.name);
            }
            if fp.pads[0].kind == PadKind::Through {
                near(b.below, 3.1, 1e-6, "pins come 1.5 mm out of the other side");
            } else {
                assert_eq!(b.below, 0.0, "{}", fp.name);
            }
        }
    }
    let hole = Footprint { name: "MountingHole_3.2mm_M3".into(), pads: vec![Pad { kind: PadKind::Npth, drill: Some(3.2), ..Default::default() }], ..Default::default() };
    assert!(body(&hole, None, 1.6).is_none());
}

#[test]
fn an_outline_of_loose_lines_is_put_together() {
    let mut fp = chip();
    // An octagon in four pieces, two of them the other way round, and a bar that is no outline.
    let line = |pts: &[[f64; 2]]| FootprintGraphic::new("fab", Graphic::Line { pts: pts.to_vec(), closed: false, fill: Fill::None, unit: 0 });
    fp.name = "Thing".into();
    fp.graphics = vec![
        line(&[[1.0, 0.0], [2.0, 0.0], [3.0, 1.0]]),
        line(&[[3.0, 2.0], [3.0, 1.0]]),
        line(&[[3.0, 2.0], [2.0, 3.0], [1.0, 3.0]]),
        line(&[[1.0, 0.0], [0.0, 1.0], [0.0, 2.0], [1.0, 3.0]]),
        line(&[[0.5, 1.5], [2.5, 1.5]]),
    ];
    let b = body(&fp, Some(1.0), 1.6).unwrap();
    let Loop::Points(p) = &b.solids[0].profile.outline else { panic!("not a polygon") };
    assert_eq!(p.len(), 8);
    near(geom::signed_area2(p) / 2.0, 7.0, 1e-9, "the area of the octagon");
}

/// Where a component stands in space agrees with where its footprint lies on the board.
/// The box of a body is in the coordinates of the footprint, y down, and comes from its drawing only.
#[test]
fn the_box_of_a_body_comes_from_its_drawing() {
    let mut fp = chip();
    fp.graphics.clear();
    assert!(drawn(&fp, None).is_none());
    fp.graphics.push(FootprintGraphic::new("fab", Graphic::Rect { unit: 0, x: -1.0, y: 0.5, w: 3.0, h: 2.0, fill: Fill::default() }));
    let (b, height) = drawn(&fp, Some(1.2)).unwrap();
    for (v, wanted) in b.into_iter().zip([-1.0, 0.5, 2.0, 2.5]) {
        near(v, wanted, 1e-9, "edge");
    }
    near(height, 1.2, 1e-9, "height");
}

#[test]
fn a_body_stands_over_its_footprint_on_both_sides() {
    for side in [BoardSide::Top, BoardSide::Bottom] {
        for rot in [0.0, 30.0, 90.0, 215.0] {
            let c = BoardComponent { x: 12.0, y: 7.0, rot, side, ..Default::default() };
            let place = Placement::of(&c, 1.6);
            let (x, y) = c.transform(3.0, 2.0);
            // The footprint has y down.
            let p = place.point([3.0, -2.0, 1.0]);
            near(p[0], x, 1e-9, "x");
            near(-p[1], y, 1e-9, "y");
            near(p[2], if side == BoardSide::Top { 2.6 } else { -1.0 }, 1e-9, "away from the board");
        }
    }
}

fn board() -> Board {
    Board { outline: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], ..Default::default() }
}

fn area_of(m: &Mesh, material: Material, up: bool) -> f64 {
    m.triangles
        .iter()
        .filter(|t| m.materials[t[0] as usize] == material as u8 && m.normals[t[0] as usize] == [0, 0, if up { 127 } else { -127 }])
        .map(|t| {
            let [a, b, c] = t.map(|i| m.points[i as usize].map(f64::from));
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
        })
        .sum()
}

#[test]
fn every_point_of_a_side_is_mask_copper_or_laminate() {
    let mut b = board();
    b.cutouts = vec![vec![[30.0, 20.0], [35.0, 20.0], [35.0, 25.0], [30.0, 25.0]]];
    let mut p = Plotted { copper: vec![Area::default(), Area::default()], ..Default::default() };
    // A track with a pad on its end; the pad is open and has a hole, and the print runs over it.
    p.copper[0].lines(&[[5.0, 5.0], [15.0, 5.0]], 1.0);
    p.copper[0].grown(&[[15.0, 5.0]], 1.0);
    p.openings[0].grown(&[[15.0, 5.0]], 1.1);
    p.silk[0].lines(&[[12.0, 5.0], [18.0, 5.0]], 0.2);
    p.holes = vec![Hole { a: [15.0, 5.0], b: [15.0, 5.0], d: 1.0, plated: true, from: 0, to: 1 }];
    let l = layers(&b, &p);
    let hole = PI * 0.25;
    let free = 1200.0 - 25.0 - hole;
    near(area_of(&l.laminate, Material::Laminate, true), free, 0.03, "the laminate");
    near(area_of(&l.laminate, Material::Laminate, false), free, 0.03, "its underside");
    // The opening is a little larger than the pad and shows the start of the track as well.
    let start = (open_strip(1.1, 0.5) - open_strip(1.0, 0.5)) / 2.0;
    near(area_of(&l.copper, Material::Pad, true), PI - hole + start, 0.03, "the bare pad");
    let open = PI * 1.1 * 1.1;
    // The track with its round start, up to where the opening begins.
    let covered = area_of(&l.mask, Material::MaskOnCopper, true);
    near(covered, 10.0 + PI * 0.125 - open_strip(1.1, 0.5) / 2.0, 0.02, "mask over the track");
    near(area_of(&l.mask, Material::Mask, true) + covered, 1175.0 - open, 0.05, "the mask in all");
    // The print stops at the opening.
    near(area_of(&l.silk, Material::Silk, true), 0.2 * (6.0 - 2.2) + PI * 0.01, 0.02, "the print");
    // Below there is nothing but mask with a hole.
    near(area_of(&l.mask, Material::Mask, false), free, 0.03, "the mask below");
    closed(&l.laminate);
    near(l.laminate.volume(), free * 1.6, 0.1, "the volume of the laminate");
    // The plated hole has copper on its wall, the cut-out has none.
    let walls = |m: Material| (0..l.laminate.points.len()).filter(|i| l.laminate.materials[*i] == m as u8 && l.laminate.normals[*i][2] == 0).map(|i| l.laminate.points[i]).collect::<Vec<_>>();
    assert!(!walls(Material::Copper).is_empty() && walls(Material::Copper).iter().all(|q| ((q[0] - 15.0).hypot(q[1] + 5.0) - 0.5).abs() < 0.02));
    assert!(walls(Material::Laminate).iter().any(|q| q[0] == 30.0) && walls(Material::Laminate).iter().all(|q| q[0] != 15.0));
}

/// The part of a circle of radius `r` that lies within `h` of a line through its middle.
fn open_strip(r: f64, h: f64) -> f64 {
    2.0 * (h * (r * r - h * h).sqrt() + r * r * (h / r).asin())
}

#[test]
fn a_blind_via_is_a_pit_with_copper_at_its_end() {
    let mut b = board();
    b.cutouts.clear();
    b.stackup.copper = (0..4).map(|i| CopperLayer { name: format!("L{i}"), thickness_um: 35.0 }).collect();
    let mut p = Plotted { copper: vec![Area::default(); 4], ..Default::default() };
    p.copper.iter_mut().take(2).for_each(|c| c.grown(&[[10.0, 10.0]], 0.5));
    p.holes = vec![Hole { a: [10.0, 10.0], b: [10.0, 10.0], d: 0.4, plated: true, from: 0, to: 1 }];
    let l = layers(&b, &p);
    closed(&l.laminate);
    let pit = PI * 0.04;
    near(l.laminate.volume(), 1200.0 * 1.6 - pit * 1.6 / 3.0, 0.01, "a third of the board deep");
    near(area_of(&l.inner, Material::Copper, true), PI * 0.25, 0.02, "the copper it lands on is whole");
    near(area_of(&l.copper, Material::Pad, true) + area_of(&l.mask, Material::MaskOnCopper, true), PI * 0.25 - pit, 0.02, "the copper it starts in is not");
}

/// Reference, footprint, place, side and the height someone entered.
type Row<'a> = (&'a str, Footprint, f64, f64, BoardSide, Option<&'a str>);

/// A project with these components, each with a part of its own on the sheet.
fn project(list: &[Row]) -> Project {
    let mut p = Project::new("t");
    let mut b = board();
    for (r, fp, x, y, side, height) in list {
        p.footprints.insert(fp.id.clone(), fp.clone());
        let symbol = format!("t:{r}");
        p.symbols.insert(symbol.clone(), Symbol { id: symbol.clone(), name: r.to_string(), prefix: "X".into(), units: 1, ..Default::default() });
        let mut part = Part { id: format!("p{r}"), symbol, reference: r.to_string(), unit: 1, ..Default::default() };
        part.props.extend(height.map(|h| ("height".to_string(), h.to_string())));
        p.sheets[0].parts.push(part);
        b.components.push(BoardComponent { reference: r.to_string(), footprint: fp.id.clone(), x: *x, y: *y, side: *side, source: format!("/|p{r}"), ..Default::default() });
    }
    p.board = Some(b);
    p
}

fn module() -> Footprint {
    footprint("Arduino_Nano", [-1.27, -3.81, 16.51, 20.0], &[(0.0, 0.0, 1.6, 1.6, Some(1.0)), (15.24, 0.0, 1.6, 1.6, Some(1.0))])
}

fn found(p: &Project) -> Vec<electura_core::solid::collide::Collision> {
    collisions(&parts(p, p.board.as_ref().unwrap(), &netlist(p), &|_| None).placed)
}

#[test]
fn what_is_low_enough_fits_under_a_module() {
    use BoardSide::Top;
    let tall = found(&project(&[("A1", module(), 10.0, 5.0, Top, None), ("C1", chip(), 17.0, 14.0, Top, Some("3.1 mm"))]));
    assert_eq!(tall.len(), 1);
    assert_eq!(tall[0].message, "C1 is 3.1 mm high, and under A1 there is room for 2.54 mm.");
    near(tall[0].height, 0.56, 1e-9, "too high by");
    near(tall[0].x, 17.0, 1e-6, "x");
    near(tall[0].y, 14.0, 1e-6, "y, as on the board");
    near(tall[0].z[0], 1.6 + 2.54, 1e-9, "from");
    assert_eq!(found(&project(&[("A1", module(), 10.0, 5.0, Top, None), ("C1", chip(), 17.0, 14.0, Top, None)])), []);
    // Under the strip of its pins there is no room at all.
    assert_eq!(found(&project(&[("A1", module(), 10.0, 5.0, Top, None), ("C1", chip(), 11.0, 5.0, Top, None)])).len(), 1);
}

#[test]
fn neighbours_and_the_other_side() {
    use BoardSide::{Bottom, Top};
    let two = |x: f64| found(&project(&[("C1", chip(), 10.0, 10.0, Top, None), ("C2", chip(), x, 10.0, Top, None)]));
    assert_eq!(two(12.0), [], "side by side they only touch");
    assert_eq!(two(11.5)[0].message, "C1 and C2 stand in the same place, up to 1.25 mm above the board.");
    let header = || footprint("PinHeader_1x02_P2.54mm_Vertical", [-1.27, -1.27, 3.81, 1.27], &[(0.0, 0.0, 1.7, 1.7, Some(1.0)), (2.54, 0.0, 1.7, 1.7, Some(1.0))]);
    let below = |x: f64| found(&project(&[("C1", chip(), x, 10.0, Bottom, None), ("J1", header(), 10.0, 10.0, Top, None)]));
    assert_eq!(below(12.54)[0].message, "The pins of J1 come through the board and run into C1 on the bottom side.");
    assert_eq!(below(20.0), []);
    assert_eq!(found(&project(&[("C1", chip(), 10.0, 10.0, Top, None), ("C2", chip(), 10.0, 10.0, Bottom, None)])), [], "back to back");
}

#[test]
fn what_is_not_fitted_or_not_on_the_board_has_no_body() {
    let mut p = project(&[("C1", chip(), 10.0, 10.0, BoardSide::Top, None), ("C2", chip(), 11.0, 10.0, BoardSide::Top, None), ("C3", chip(), 10.0, 60.0, BoardSide::Top, None)]);
    p.sheets[0].parts[1].dnp = true;
    let found = parts(&p, p.board.as_ref().unwrap(), &netlist(&p), &|_| None);
    assert_eq!(found.placed.iter().map(|x| x.comp.reference.as_str()).collect::<Vec<_>>(), ["C1"]);
    assert_eq!(found.not_fitted, ["C2"]);
    assert_eq!(collisions(&found.placed), []);
}
