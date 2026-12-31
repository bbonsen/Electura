//! Boards built for the board tests: asymmetric footprints in every orientation on both sides,
//! with every pad wired to a test point of its own, and a tolerant board comparison.

use std::collections::BTreeMap;

use electura_core::board::{component_pads, pad_nets, placed_pads, rotate, PlacedPad};
use electura_core::netlist::netlist;
use electura_core::{
    Board, BoardComponent, BoardSide, CopperLayer, Fill, Footprint, FootprintGraphic, Graphic, Label, Pad, PadKind, PadShape, Paste, Part, Pin, Project,
    Stackup, Symbol, Track, Via, Zone,
};

// ---------------------------------------------------------------------------------------------
// Footprints
// ---------------------------------------------------------------------------------------------

fn smd(number: &str, shape: PadShape, x: f64, y: f64, w: f64, h: f64, rot: f64) -> Pad {
    Pad { number: number.into(), shape, kind: PadKind::Smd, x, y, w, h, rot, ..Default::default() }
}

fn line(layer: &str, pts: &[[f64; 2]]) -> FootprintGraphic {
    FootprintGraphic::new(layer, Graphic::Line { pts: pts.to_vec(), closed: false, fill: Fill::None, unit: 0 })
}

/// A three-pad part with no symmetry at all: no rotation or mirror image of it fits itself.
pub fn asym3() -> Footprint {
    Footprint {
        id: "Demo:ASYM-3".into(),
        name: "ASYM-3".into(),
        description: "Fixture: three pads, no symmetry".into(),
        pads: vec![
            smd("1", PadShape::Rect, -0.95, 1.1, 0.6, 1.3, 0.0),
            smd("2", PadShape::Rect, 0.95, 1.1, 0.6, 1.3, 0.0),
            Pad { radius: Some(0.2), ..smd("3", PadShape::RoundRect, 0.35, -1.2, 1.5, 0.6, 0.0) },
        ],
        graphics: vec![
            line("silk", &[[-1.6, -0.3], [1.6, -0.3]]),
            line("silk", &[[-1.6, 0.25], [-1.6, -0.3]]),
            FootprintGraphic::new("fab", Graphic::Rect { x: -1.5, y: -0.7, w: 3.0, h: 1.3, fill: Fill::None, unit: 0 }),
            FootprintGraphic::new("courtyard", Graphic::Rect { x: -1.75, y: -1.75, w: 3.5, h: 3.75, fill: Fill::None, unit: 0 }),
            FootprintGraphic::new("silk", Graphic::Circle { cx: -1.9, cy: 1.6, r: 0.15, fill: Fill::Solid, unit: 0 }),
            FootprintGraphic::new("fab", Graphic::Arc { cx: 0.0, cy: 0.6, r: 0.4, a1: 200.0, a2: 340.0, unit: 0 }),
            FootprintGraphic::new("fab", Graphic::Line { pts: vec![[-1.5, 0.0], [-0.9, 0.6], [-1.5, 0.6]], closed: true, fill: Fill::Solid, unit: 0 }),
        ],
        ..Default::default()
    }
}

/// Free-form pads (one turned, one on the far side), a thermal pad with its paste in windows, a
/// pad with less paste and its own mask margin, one without paste, and lines of other widths.
pub fn free_form() -> Footprint {
    let free = |number: &str, x: f64, y: f64, rot: f64, polygon: &[[f64; 2]]| {
        let mut pad = Pad { polygons: vec![polygon.to_vec()], ..smd(number, PadShape::Polygon, x, y, 0.0, 0.0, rot) };
        pad.fit_polygons();
        pad
    };
    Footprint {
        id: "Demo:FREE-5".into(),
        name: "FREE-5".into(),
        description: "Fixture: free-form pads".into(),
        pads: vec![
            free("1", -2.4, -1.2, 25.0, &[[-0.4, -0.5], [0.9, -0.5], [0.9, 0.2], [0.3, 0.2], [0.3, 0.9], [-0.4, 0.9]]),
            Pad { side: BoardSide::Bottom, ..free("2", -2.2, 1.7, 0.0, &[[-0.6, -0.4], [0.5, -0.4], [0.8, 0.4], [-0.6, 0.3]]) },
            Pad { paste: Some(Paste { coverage: 0.64, cols: 2, rows: 3 }), ..smd("3", PadShape::Rect, 0.6, 0.0, 2.0, 3.0, 0.0) },
            Pad { paste: Some(Paste { coverage: 0.81, cols: 1, rows: 1 }), mask_margin: Some(0.07), ..smd("4", PadShape::Rect, 2.7, -1.0, 0.9, 0.6, 0.0) },
            Pad { paste: Some(Paste::NONE), ..smd("5", PadShape::Round, 2.7, 1.0, 0.8, 0.8, 0.0) },
        ],
        graphics: vec![
            FootprintGraphic { width: Some(0.2), ..line("silk", &[[-3.0, -2.6], [3.0, -2.6]]) },
            FootprintGraphic::new("courtyard", Graphic::Rect { x: -3.7, y: -2.9, w: 7.2, h: 5.8, fill: Fill::None, unit: 0 }),
        ],
        ..Default::default()
    }
}

/// Pads that are turned inside the footprint, a slotted through hole, a pad on the far side and
/// a non-plated hole.
pub fn odd() -> Footprint {
    Footprint {
        id: "kicad:Demo:ODD-5".into(),
        name: "ODD-5".into(),
        description: String::new(),
        pads: vec![
            smd("A1", PadShape::Rect, -2.2, -1.0, 0.5, 1.8, 30.0),
            smd("A2", PadShape::Oval, 2.1, 0.4, 0.6, 1.7, 300.0),
            Pad {
                kind: PadKind::Through,
                drill: Some(0.6),
                slot: Some(1.2),
                ..smd("3", PadShape::Oval, 0.2, 1.9, 1.2, 2.0, 75.0)
            },
            Pad { side: BoardSide::Bottom, ..smd("4", PadShape::Rect, 0.9, -1.7, 1.6, 0.5, 10.0) },
            Pad { kind: PadKind::Through, drill: Some(0.5), ..smd("5", PadShape::Round, -0.6, -2.3, 1.0, 1.0, 0.0) },
            Pad { kind: PadKind::Npth, drill: Some(0.7), ..smd("", PadShape::Round, -1.6, 1.7, 0.7, 0.7, 0.0) },
        ],
        graphics: vec![
            line("silk", &[[-2.8, -2.9], [2.8, -2.9]]),
            line("fab", &[[-2.8, -2.9], [-2.8, 2.9]]),
            FootprintGraphic::new("courtyard", Graphic::Rect { x: -3.2, y: -3.2, w: 6.4, h: 6.4, fill: Fill::None, unit: 0 }),
        ],
        ..Default::default()
    }
}

/// One round pad: where a track ends.
pub fn test_point() -> Footprint {
    Footprint {
        id: "Demo:TP".into(),
        name: "TP".into(),
        description: String::new(),
        pads: vec![smd("1", PadShape::Round, 0.0, 0.0, 0.8, 0.8, 0.0)],
        graphics: vec![],
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------------------------
// A routed board
// ---------------------------------------------------------------------------------------------

/// Rotation and side of the ten placements each footprint is tried in.
pub const PLACEMENTS: [(f64, BoardSide); 10] = [
    (0.0, BoardSide::Top),
    (90.0, BoardSide::Top),
    (180.0, BoardSide::Top),
    (270.0, BoardSide::Top),
    (37.0, BoardSide::Top),
    (0.0, BoardSide::Bottom),
    (90.0, BoardSide::Bottom),
    (180.0, BoardSide::Bottom),
    (270.0, BoardSide::Bottom),
    (217.5, BoardSide::Bottom),
];

const TRACK: f64 = 0.2;
const GAP: f64 = 0.3;

/// Copper that a new track has to stay away from.
enum Obstacle {
    /// A pad: owner (component index, pad index), centre, size, rotation.
    Pad { owner: (usize, usize), x: f64, y: f64, w: f64, h: f64, rot: f64 },
    /// A track segment or (with equal ends) a via or test point, with its radius.
    Round { a: [f64; 2], b: [f64; 2], r: f64 },
}

impl Obstacle {
    /// Distance from a point to the copper edge (0 inside).
    fn distance(&self, q: [f64; 2]) -> f64 {
        match self {
            Obstacle::Pad { x, y, w, h, rot, .. } => {
                let (dx, dy) = rotate(q[0] - x, q[1] - y, -rot);
                (dx.abs() - w / 2.0).max(0.0).hypot((dy.abs() - h / 2.0).max(0.0))
            }
            Obstacle::Round { a, b, r } => {
                let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
                let len2 = vx * vx + vy * vy;
                let t = if len2 > 0.0 { (((q[0] - a[0]) * vx + (q[1] - a[1]) * vy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                ((q[0] - a[0] - t * vx).hypot(q[1] - a[1] - t * vy) - r).max(0.0)
            }
        }
    }
}

/// The point of a pad where its track starts: on the long axis, well away from the centre, on
/// the side that faces away from the component. A pad that is turned wrongly misses it.
fn start_point(pad: &PlacedPad, comp: &BoardComponent) -> [f64; 2] {
    let (long, short) = (pad.w.max(pad.h), pad.w.min(pad.h));
    if long - short < 0.6 {
        return [pad.x, pad.y];
    }
    let d = (long + short) / 4.0;
    let (ax, ay) = if pad.w >= pad.h { rotate(d, 0.0, pad.rot) } else { rotate(0.0, d, pad.rot) };
    let (a, b) = ([pad.x + ax, pad.y + ay], [pad.x - ax, pad.y - ay]);
    let far = |p: [f64; 2]| (p[0] - comp.x).hypot(p[1] - comp.y);
    if far(a) >= far(b) {
        a
    } else {
        b
    }
}

/// A board with every footprint in all ten [`PLACEMENTS`], each pad wired to its own test point
/// (a net per pad), so that a design rule check that finds everything connected and nothing
/// shorted proves every pad is where the tracks expect it. Through-hole pads are wired on every
/// copper layer in turn, through a via when that is an inner layer. Two more test points are
/// joined by nothing but a zone.
///
/// Footprints must not use a pad number twice.
pub fn routed_project(name: &str, footprints: &[Footprint], copper_layers: usize) -> Project {
    let mut project = Project::new(name);
    let tp = test_point();
    project.footprints.insert(tp.id.clone(), tp.clone());
    for fp in footprints {
        let mut numbers: Vec<&str> = fp.pads.iter().filter(|p| p.kind != PadKind::Npth).map(|p| p.number.as_str()).collect();
        numbers.sort();
        numbers.dedup();
        assert_eq!(numbers.len(), fp.pads.iter().filter(|p| p.kind != PadKind::Npth).count(), "{}: pad numbers repeat", fp.id);
        project.footprints.insert(fp.id.clone(), fp.clone());
    }
    let copper = (0..copper_layers)
        .map(|i| {
            let outer = i == 0 || i + 1 == copper_layers;
            CopperLayer {
                name: if i == 0 { "Top".into() } else if i + 1 == copper_layers { "Bottom".into() } else { format!("Inner {i}") },
                thickness_um: if outer { 35.0 } else { 17.5 },
            }
        })
        .collect();
    let mut board = Board { stackup: Stackup { copper, thickness: 1.6 }, ..Default::default() };
    let bottom = copper_layers - 1;

    // Components, one row per footprint.
    let mut y = 4.0;
    for (fi, fp) in footprints.iter().enumerate() {
        let reach = fp.pads.iter().map(|p| (p.x.abs() + p.w.max(p.h) / 2.0).hypot(p.y.abs() + p.w.max(p.h) / 2.0)).fold(1.0, f64::max);
        let cell = 2.0 * reach + 10.0;
        for (pi, (rot, side)) in PLACEMENTS.iter().enumerate() {
            board.components.push(BoardComponent {
                reference: format!("U{}", fi * PLACEMENTS.len() + pi + 1),
                footprint: fp.id.clone(),
                x: 4.137 + cell * (pi as f64 + 0.5),
                y: y + cell / 2.0 + 0.059,
                rot: *rot,
                side: *side,
                locked: pi % 4 == 1,
                ..Default::default()
            });
        }
        y += cell;
    }

    // Every pad is in the way of every track but its own.
    let no_nets = BTreeMap::new();
    let mut obstacles: Vec<Obstacle> = Vec::new();
    let mut pads: Vec<(usize, usize, PlacedPad)> = Vec::new();
    for (ci, comp) in board.components.iter().enumerate() {
        for (pi, pad) in component_pads(&board, comp, &project.footprints[&comp.footprint], &no_nets).into_iter().enumerate() {
            obstacles.push(Obstacle::Pad { owner: (ci, pi), x: pad.x, y: pad.y, w: pad.w, h: pad.h, rot: pad.rot });
            pads.push((ci, pi, pad));
        }
    }

    // (reference, pad number) → net key, for the schematic.
    let mut wanted: Vec<(String, String, String)> = Vec::new();
    // Tracks and vias carry their net key until the schematic has named the nets.
    let mut through = 0usize;
    for (ci, pi, pad) in &pads {
        if pad.kind == PadKind::Npth {
            continue;
        }
        let comp = board.components[*ci].clone();
        let key = format!("N{}_{}", comp.reference, pad.number);
        let start = start_point(pad, &comp);
        // Which layer the track runs on, and whether it needs a via to reach the test point.
        let layer = if pad.kind == PadKind::Through {
            through += 1;
            through % copper_layers
        } else {
            pad.first_layer
        };
        let inner = layer != 0 && layer != bottom;
        let clear = |q: [f64; 2], margin: f64, obstacles: &[Obstacle]| {
            obstacles.iter().all(|o| matches!(o, Obstacle::Pad { owner, .. } if *owner == (*ci, *pi)) || o.distance(q) >= margin)
        };
        let outward = (pad.y - comp.y).atan2(pad.x - comp.x).to_degrees();
        let mut found = None;
        'search: for distance in [2.2, 2.8, 3.4, 4.0, 4.6] {
            for turn in [0.0, 20.0, -20.0, 40.0, -40.0, 60.0, -60.0, 80.0, -80.0, 100.0, -100.0, 130.0, -130.0, 160.0, -160.0, 180.0] {
                let (dx, dy) = rotate(distance, 0.0, outward + turn);
                let end = [start[0] + dx, start[1] + dy];
                let mid = [start[0] + dx / 2.0, start[1] + dy / 2.0];
                let steps = (distance / 0.05) as usize;
                let along = (0..=steps).all(|i| {
                    let t = i as f64 / steps as f64;
                    clear([start[0] + dx * t, start[1] + dy * t], TRACK / 2.0 + GAP, &obstacles)
                });
                if along && clear(end, 0.4 + GAP, &obstacles) && (!inner || clear(mid, 0.3 + GAP, &obstacles)) {
                    found = Some((end, mid));
                    break 'search;
                }
            }
        }
        let (end, mid) = found.unwrap_or_else(|| panic!("no room for the test point of {} pad {}", comp.reference, pad.number));

        let n = board.tracks.len() + 1;
        if inner {
            // Inner layer to a via half way, then on the top layer to the test point. Every
            // second via is blind: it stops at the inner layer.
            let via_to = if through.is_multiple_of(2) { layer } else { bottom };
            board.tracks.push(Track { id: format!("t{n}"), net: key.clone(), layer, width: TRACK, pts: vec![start, mid], ..Default::default() });
            board.tracks.push(Track { id: format!("t{}", n + 1), net: key.clone(), layer: 0, width: TRACK, pts: vec![mid, end], ..Default::default() });
            board.vias.push(Via { id: format!("v{}", board.vias.len() + 1), net: key.clone(), x: mid[0], y: mid[1], diameter: 0.6, drill: 0.3, from: 0, to: via_to, locked: n.is_multiple_of(3), ..Default::default() });
            obstacles.push(Obstacle::Round { a: mid, b: mid, r: 0.3 });
        } else {
            // Two segments, so that the track is a polyline.
            board.tracks.push(Track { id: format!("t{n}"), net: key.clone(), layer, width: TRACK, pts: vec![start, mid, end], locked: n.is_multiple_of(5), ..Default::default() });
        }
        obstacles.push(Obstacle::Round { a: start, b: end, r: TRACK / 2.0 });
        obstacles.push(Obstacle::Round { a: end, b: end, r: 0.4 });
        let reference = format!("TP{}", wanted.len() / 2 + 1);
        let on_bottom = !inner && layer == bottom && bottom != 0;
        board.components.push(BoardComponent {
            reference: reference.clone(),
            footprint: tp.id.clone(),
            x: end[0],
            y: end[1],
            rot: if on_bottom { 45.0 } else { 0.0 },
            side: if on_bottom { BoardSide::Bottom } else { BoardSide::Top },
            locked: false,
            ..Default::default()
        });
        wanted.push((comp.reference.clone(), pad.number.clone(), key.clone()));
        wanted.push((reference, "1".into(), key));
    }

    // Two test points that only a zone connects, beside the rows of components.
    let right = obstacles
        .iter()
        .map(|o| match o {
            Obstacle::Pad { x, w, h, .. } => x + w.max(*h),
            Obstacle::Round { a, b, r } => a[0].max(b[0]) + r,
        })
        .fold(0.0, f64::max);
    let zx = right + 3.0;
    for (i, dy) in [0.0, 6.0].iter().enumerate() {
        let reference = format!("TPZ{}", i + 1);
        board.components.push(BoardComponent { reference: reference.clone(), footprint: tp.id.clone(), x: zx + 2.5, y: 6.5 + dy, ..Default::default() });
        wanted.push((reference, "1".into(), "POUR".into()));
    }
    board.zones.push(Zone { id: "z1".into(), net: "POUR".into(), layer: 0, outline: vec![[zx, 4.0], [zx + 5.0, 4.0], [zx + 5.0, 15.0], [zx + 2.0, 15.0], [zx, 13.0]], ..Default::default() });
    if copper_layers > 2 {
        board.zones.push(Zone { id: "z2".into(), net: "POUR".into(), layer: 1, outline: vec![[zx, 17.0], [zx + 5.0, 17.0], [zx + 5.0, 21.0], [zx, 21.0]], ..Default::default() });
    }

    // The outline: everything with room to spare, one corner cut off so it has no symmetry.
    let (w, h) = (zx + 8.0, (y + 3.0).max(24.0));
    board.outline = vec![[0.0, 0.0], [w - 4.0, 0.0], [w, 4.0], [w, h], [0.0, h]];

    // The schematic: a part per component with a pin per pad, each pin with a label that names
    // its net.
    project.board = Some(board);
    add_schematic(&mut project, &wanted);

    // Name the copper after the nets the schematic made.
    let nets = pad_nets(&netlist(&project));
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (reference, number, key) in &wanted {
        let net = nets.get(&(reference.clone(), number.clone())).unwrap_or_else(|| panic!("{reference} pad {number} has no net"));
        assert!(names.insert(key.clone(), net.clone()).is_none_or(|old| old == *net), "{key} names two nets");
    }
    let board = project.board.as_mut().expect("board");
    board.tracks.iter_mut().for_each(|t| t.net = names[&t.net].clone());
    board.vias.iter_mut().for_each(|v| v.net = names[&v.net].clone());
    board.zones.iter_mut().for_each(|z| z.net = names[&z.net].clone());
    project
}

/// Give the project a schematic that puts `(reference, pad number)` on the net `key`: one part
/// per board component, one pin per pad, one label per pin.
fn add_schematic(project: &mut Project, wanted: &[(String, String, String)]) {
    let board = project.board.clone().expect("board");
    let mut labels = 0;
    for (ci, comp) in board.components.iter().enumerate() {
        let fp = &project.footprints[&comp.footprint];
        let symbol_id = format!("test:{}", fp.name);
        let mut numbers: Vec<String> = fp.pads.iter().filter(|p| p.kind != PadKind::Npth).map(|p| p.number.clone()).collect();
        numbers.dedup();
        project.symbols.entry(symbol_id.clone()).or_insert_with(|| Symbol {
            id: symbol_id.clone(),
            name: fp.name.clone(),
            prefix: "U".into(),
            units: 1,
            pins: numbers.iter().enumerate().map(|(i, n)| Pin { number: n.clone(), name: n.clone(), x: 0.0, y: 10.0 * i as f64, length: 10.0, ..Default::default() }).collect(),
            ..Default::default()
        });
        let (px, py) = (100.0 * (ci % 20) as f64, 200.0 * (ci / 20) as f64);
        let mut part = Part { id: format!("p{}", ci + 1), symbol: symbol_id, x: px, y: py, unit: 1, reference: comp.reference.clone(), value: format!("V{}", ci + 1), ..Default::default() };
        part.props.insert("footprint".into(), comp.footprint.clone());
        let sheet = &mut project.sheets[0];
        sheet.parts.push(part);
        for (i, number) in numbers.iter().enumerate() {
            if let Some((_, _, key)) = wanted.iter().find(|(r, n, _)| r == &comp.reference && n == number) {
                labels += 1;
                sheet.labels.push(Label { id: format!("l{labels}"), x: px, y: py + 10.0 * i as f64, text: key.clone(), ..Default::default() });
            }
        }
    }
    let board = project.board.as_mut().expect("board");
    for (ci, comp) in board.components.iter_mut().enumerate() {
        comp.source = format!("/|p{}", ci + 1);
    }
}

// ---------------------------------------------------------------------------------------------
// Comparing boards
// ---------------------------------------------------------------------------------------------

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn same_points(a: &[[f64; 2]], b: &[[f64; 2]], tol: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| close(p[0], q[0], tol) && close(p[1], q[1], tol))
}

/// Angles equal modulo `period` degrees.
fn same_angle(a: f64, b: f64, period: f64, tol: f64) -> bool {
    let d = (a - b).rem_euclid(period);
    d <= tol || d >= period - tol
}

/// A track segment as `(net, layer, locked, width, ends)`.
type SegmentKey = (String, usize, bool, f64, [[f64; 2]; 2]);

/// The segments of all tracks, ends and list sorted.
fn segments(board: &Board) -> Vec<SegmentKey> {
    let mut out = Vec::new();
    for t in &board.tracks {
        for s in t.pts.windows(2) {
            let (a, b) = if (s[0][0], s[0][1]) <= (s[1][0], s[1][1]) { (s[0], s[1]) } else { (s[1], s[0]) };
            out.push((t.net.clone(), t.layer, t.locked, t.width, [a, b]));
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).expect("no NaN"));
    out
}

/// Describe the first difference between the boards of two projects, lengths compared within
/// `tol` millimetres: stackup, components, the pads as [`placed_pads`] gives them, track
/// segments, vias, zones and outline. Track and via ids are not compared, and tracks only as
/// the set of their segments, unless `same_tracks` asks for the same polylines in the same
/// order. `None` when the boards match.
pub fn board_difference(a: &Project, b: &Project, tol: f64, same_tracks: bool) -> Option<String> {
    let (ba, bb) = (a.board.as_ref()?, b.board.as_ref().expect("the second project has no board"));
    if ba.stackup.copper.len() != bb.stackup.copper.len() || !close(ba.stackup.thickness, bb.stackup.thickness, tol) {
        return Some(format!("stackup: {:?} vs {:?}", ba.stackup, bb.stackup));
    }
    for (x, y) in ba.stackup.copper.iter().zip(&bb.stackup.copper) {
        if x.name != y.name || !close(x.thickness_um, y.thickness_um, 1e-6) {
            return Some(format!("copper layer: {x:?} vs {y:?}"));
        }
    }
    if ba.rules != bb.rules {
        return Some("design rules differ".into());
    }

    if ba.components.len() != bb.components.len() {
        return Some(format!("{} vs {} components", ba.components.len(), bb.components.len()));
    }
    for ca in &ba.components {
        let Some(cb) = bb.components.iter().find(|c| c.reference == ca.reference) else {
            return Some(format!("component {} is missing", ca.reference));
        };
        let same = ca.footprint == cb.footprint
            && close(ca.x, cb.x, tol)
            && close(ca.y, cb.y, tol)
            && same_angle(ca.rot, cb.rot, 360.0, tol)
            && ca.side == cb.side
            && ca.locked == cb.locked
            && ca.source == cb.source;
        if !same {
            return Some(format!("component: {ca:?} vs {cb:?}"));
        }
    }

    let key = |p: &PlacedPad| (p.reference.clone(), p.number.clone(), (p.x * 100.0).round() as i64, (p.y * 100.0).round() as i64);
    let (mut pa, mut pb) = (placed_pads(a, &netlist(a)), placed_pads(b, &netlist(b)));
    pa.sort_by_key(key);
    pb.sort_by_key(key);
    if pa.len() != pb.len() {
        return Some(format!("{} vs {} pads", pa.len(), pb.len()));
    }
    for (x, y) in pa.iter().zip(&pb) {
        let opt = |p: Option<f64>, q: Option<f64>| p.is_some() == q.is_some() && close(p.unwrap_or(0.0), q.unwrap_or(0.0), tol);
        // A round pad that is longer than wide comes back as the oval it is.
        let shape = |s: PadShape| if s == PadShape::Round { PadShape::Oval } else { s };
        let same = x.reference == y.reference
            && x.number == y.number
            && x.net == y.net
            && close(x.x, y.x, tol)
            && close(x.y, y.y, tol)
            && close(x.w, y.w, tol)
            && close(x.h, y.h, tol)
            && same_angle(x.rot, y.rot, 180.0, tol)
            && (x.shape == y.shape || (shape(x.shape) == shape(y.shape) && !close(x.w, x.h, tol)))
            && x.kind == y.kind
            && (x.kind == PadKind::Npth || (x.first_layer == y.first_layer && x.last_layer == y.last_layer))
            && opt(x.drill, y.drill)
            && opt(x.slot, y.slot)
            && opt(x.radius, y.radius)
            && x.polygons.len() == y.polygons.len()
            && x.polygons.iter().zip(&y.polygons).all(|(p, q)| same_points(p, q, tol));
        if !same {
            return Some(format!("pad: {x:?} vs {y:?}"));
        }
    }

    if same_tracks {
        if ba.tracks.len() != bb.tracks.len() {
            return Some(format!("{} vs {} tracks", ba.tracks.len(), bb.tracks.len()));
        }
        for (x, y) in ba.tracks.iter().zip(&bb.tracks) {
            if x.net != y.net || x.layer != y.layer || x.locked != y.locked || !close(x.width, y.width, tol) || !same_points(&x.pts, &y.pts, tol) {
                return Some(format!("track: {x:?} vs {y:?}"));
            }
        }
    }
    let (sa, sb) = (segments(ba), segments(bb));
    if sa.len() != sb.len() {
        return Some(format!("{} vs {} track segments", sa.len(), sb.len()));
    }
    for (x, y) in sa.iter().zip(&sb) {
        if x.0 != y.0 || x.1 != y.1 || x.2 != y.2 || !close(x.3, y.3, tol) || !same_points(&x.4, &y.4, tol) {
            return Some(format!("track segment: {x:?} vs {y:?}"));
        }
    }

    let via_key = |v: &Via| ((v.x * 1000.0).round() as i64, (v.y * 1000.0).round() as i64);
    let (mut va, mut vb): (Vec<&Via>, Vec<&Via>) = (ba.vias.iter().collect(), bb.vias.iter().collect());
    va.sort_by_key(|v| via_key(v));
    vb.sort_by_key(|v| via_key(v));
    if va.len() != vb.len() {
        return Some(format!("{} vs {} vias", va.len(), vb.len()));
    }
    for (x, y) in va.iter().zip(&vb) {
        let same = x.net == y.net
            && close(x.x, y.x, tol)
            && close(x.y, y.y, tol)
            && close(x.diameter, y.diameter, tol)
            && close(x.drill, y.drill, tol)
            && x.from.min(x.to) == y.from.min(y.to)
            && x.from.max(x.to) == y.from.max(y.to)
            && x.locked == y.locked;
        if !same {
            return Some(format!("via: {x:?} vs {y:?}"));
        }
    }

    if ba.zones.len() != bb.zones.len() {
        return Some(format!("{} vs {} zones", ba.zones.len(), bb.zones.len()));
    }
    for x in &ba.zones {
        if !bb.zones.iter().any(|y| x.net == y.net && x.layer == y.layer && same_points(&x.outline, &y.outline, tol)) {
            return Some(format!("zone {x:?} has no match in {:?}", bb.zones));
        }
    }
    if !same_points(&ba.outline, &bb.outline, tol) {
        return Some(format!("outline: {:?} vs {:?}", ba.outline, bb.outline));
    }
    None
}
