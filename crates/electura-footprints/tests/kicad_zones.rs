//! Poured zones judged by KiCad: the same board, exported, filled and checked by `kicad-cli`.
//!
//! ```text
//! cargo test -p electura-footprints --test kicad_zones -- --ignored --nocapture
//! ```
//!
//! KiCad pours the outlines itself; the areas are compared by sampling both on a fine raster with a
//! few lines of code that share nothing with the pouring.

use electura_core::board::{copper_items, placed_pads, PlacedPad, Shape};
use electura_core::geom::clearance;
use electura_core::board::BoardIssue;
use electura_core::drc;
use electura_core::netlist::netlist;
use electura_core::pour::{pour, PouredZone};
use electura_core::sexpr::{self, Sexpr};
use electura_core::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn cli() -> PathBuf {
    std::env::var_os("KICAD_CLI").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli"))
}

// ---------------------------------------------------------------------------------------------
// Boards

struct Maker {
    project: Project,
    ids: usize,
}

impl Maker {
    fn new(name: &str, w: f64, h: f64) -> Maker {
        let mut project = Project::new(name);
        project.board = Some(Board { outline: vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], ..Default::default() });
        Maker { project, ids: 0 }
    }

    fn board(&mut self) -> &mut Board {
        self.project.board.as_mut().unwrap()
    }

    fn id(&mut self, prefix: &str) -> String {
        self.ids += 1;
        format!("{prefix}{}", self.ids)
    }

    /// A part with one of the generated footprints; `nets` gives some of its pads a net.
    fn part(&mut self, reference: &str, footprint: &str, at: (f64, f64, f64), side: BoardSide, nets: &[(&str, &str)]) {
        let fp = electura_footprints::generate(footprint).unwrap_or_else(|| panic!("no footprint {footprint}"));
        let mut numbers: Vec<String> = fp.pads.iter().map(|p| p.number.clone()).filter(|n| !n.is_empty()).collect();
        numbers.sort();
        numbers.dedup();
        self.project.footprints.insert(footprint.into(), fp);
        let symbol = format!("t:{reference}");
        let pins = numbers.iter().enumerate().map(|(i, n)| Pin { number: n.clone(), x: 20.0 * i as f64, length: 10.0, ..Default::default() }).collect();
        self.project.symbols.insert(symbol.clone(), Symbol { id: symbol.clone(), name: reference.into(), prefix: "X".into(), units: 1, pins, ..Default::default() });
        let y = 100.0 * self.project.sheets[0].parts.len() as f64;
        let mut part = Part { id: format!("p{reference}"), symbol, reference: reference.into(), y, unit: 1, ..Default::default() };
        part.props.insert("footprint".into(), footprint.into());
        let sheet = &mut self.project.sheets[0];
        sheet.parts.push(part);
        for (i, n) in numbers.iter().enumerate() {
            if let Some((_, net)) = nets.iter().find(|(p, _)| p == n) {
                sheet.labels.push(Label { id: format!("l{reference}{n}"), text: net.to_string(), x: 20.0 * i as f64, y, kind: LabelKind::Global, ..Default::default() });
            }
        }
        let source = format!("/|p{reference}");
        self.board().components.push(BoardComponent { reference: reference.into(), footprint: footprint.into(), x: at.0, y: at.1, rot: at.2, side, source, ..Default::default() });
    }

    fn hole(&mut self, reference: &str, footprint: &str, x: f64, y: f64) {
        self.project.footprints.insert(footprint.into(), electura_footprints::generate(footprint).unwrap());
        self.board().components.push(BoardComponent { reference: reference.into(), footprint: footprint.into(), x, y, free: true, ..Default::default() });
    }

    fn track(&mut self, net: &str, layer: usize, width: f64, pts: &[[f64; 2]]) {
        let id = self.id("t");
        self.board().tracks.push(Track { id, net: net.into(), layer, width, pts: pts.to_vec(), ..Default::default() });
    }

    fn via(&mut self, net: &str, x: f64, y: f64) {
        let id = self.id("v");
        self.board().vias.push(Via { id, net: net.into(), x, y, diameter: 0.6, drill: 0.3, from: 0, to: 1, ..Default::default() });
    }

    fn zone(&mut self, net: &str, layer: usize, outline: &[[f64; 2]]) -> &mut Zone {
        let id = self.id("z");
        self.board().zones.push(Zone { id, net: net.into(), layer, outline: outline.to_vec(), ..Default::default() });
        self.board().zones.last_mut().unwrap()
    }

    fn pad(&self, reference: &str, number: &str) -> [f64; 2] {
        let p = placed_pads(&self.project, &netlist(&self.project)).into_iter().find(|p| p.reference == reference && p.number == number).unwrap();
        [p.x, p.y]
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// Two layers with ground on both sides, a supply area inside the ground, fine-pitch and
/// through-hole parts at odd angles on both sides, a cut-out, a keep-out and mounting holes.
fn two_layers() -> Maker {
    let mut m = Maker::new("zones two layers", 60.0, 45.0);
    m.part("U1", "Package_DFN_QFN:QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm", (18.0, 14.0, 0.0), BoardSide::Top, &[("4", "GND"), ("17", "GND"), ("9", "GND"), ("1", "SDA")]);
    m.part("U2", "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", (38.0, 14.0, 30.0), BoardSide::Top, &[("4", "GND"), ("8", "+5V"), ("3", "GND")]);
    m.part("U3", "Package_QFP:LQFP-48_7x7mm_P0.5mm", (20.0, 32.0, 45.0), BoardSide::Bottom, &[("8", "GND"), ("23", "GND"), ("24", "GND"), ("35", "GND"), ("47", "GND")]);
    m.part("J1", "Connector_PinHeader_2.54mm:PinHeader_1x06_P2.54mm_Vertical", (4.0, 14.0, 0.0), BoardSide::Top, &[("1", "GND"), ("2", "SDA"), ("3", "+5V"), ("6", "GND")]);
    m.part("C1", "Capacitor_SMD:C_0603_1608Metric", (45.0, 22.0, 90.0), BoardSide::Top, &[("1", "+5V"), ("2", "GND")]);
    m.part("C2", "Capacitor_SMD:C_0402_1005Metric", (28.0, 8.0, 15.0), BoardSide::Bottom, &[("1", "+5V"), ("2", "GND")]);
    m.part("R1", "Resistor_SMD:R_0603_1608Metric", (40.0, 36.0, 0.0), BoardSide::Top, &[("1", "SDA"), ("2", "GND")]);
    m.part("Q1", "Package_TO_SOT_THT:TO-220-3_Vertical", (46.0, 38.0, 0.0), BoardSide::Top, &[("2", "GND"), ("1", "+5V")]);
    m.hole("H1", "MountingHole:MountingHole_3.2mm_M3", 4.0, 4.0);
    m.hole("H2", "MountingHole:MountingHole_3.2mm_M3", 56.0, 4.0);
    m.hole("H3", "MountingHole:MountingHole_2.2mm_M2", 57.0, 42.0);
    let (j2, u1, r1) = (m.pad("J1", "2"), m.pad("U1", "1"), m.pad("R1", "1"));
    m.track("SDA", 0, 0.25, &[j2, [8.0, j2[1]], [8.0 + (j2[1] - u1[1]).abs(), u1[1]], u1]);
    m.track("SDA", 0, 0.25, &[[8.0, j2[1]], [10.0, 22.0]]);
    m.via("SDA", 10.0, 22.0);
    m.track("SDA", 1, 0.25, &[[10.0, 22.0], [33.0, 22.0], [36.0, 25.0], [36.0, 36.0]]);
    m.via("SDA", 36.0, 36.0);
    m.track("SDA", 0, 0.25, &[[36.0, 36.0], r1]);
    // Supply: a zone of higher priority on top, tracks and vias elsewhere.
    let (j3, c1, c2, u8, q1) = (m.pad("J1", "3"), m.pad("C1", "1"), m.pad("C2", "1"), m.pad("U2", "8"), m.pad("Q1", "1"));
    m.zone("+5V", 0, &[[34.0, 3.0], [52.0, 3.0], [52.0, 26.0], [42.0, 26.0], [42.0, 9.0], [34.0, 9.0]]).priority = 2;
    m.track("+5V", 0, 0.4, &[u8, [u8[0], 5.0]]);
    m.track("+5V", 1, 0.5, &[j3, [12.0, 28.0], [12.0, 41.5], [42.0, 41.5], q1]);
    m.track("+5V", 1, 0.5, &[c2, [c2[0], 5.0], [40.0, 5.0]]);
    m.via("+5V", 40.0, 5.0);
    m.track("+5V", 0, 0.5, &[c1, [47.0, c1[1]]]);
    m.track("+5V", 0, 0.5, &[q1, [44.0, 30.0], [44.0, 24.5]]);
    // Ground everywhere, on both sides.
    for layer in 0..2 {
        m.zone("GND", layer, &rect(0.0, 0.0, 60.0, 45.0));
    }
    for (x, y) in [(30.0, 3.0), (25.0, 25.0), (55.0, 25.0), (30.0, 38.0), (15.0, 43.3), (55.0, 34.0)] {
        m.via("GND", x, y);
    }
    // The ground pad under the chip and the capacitor inside the supply zone reach ground below.
    for (dx, dy) in [(-0.45, -0.45), (0.45, 0.45)] {
        m.via("GND", 18.0 + dx, 14.0 + dy);
    }
    let c1 = m.pad("C1", "2");
    m.track("GND", 0, 0.4, &[c1, [48.5, c1[1]]]);
    m.via("GND", 48.5, c1[1]);
    m.board().rules.clearance = 0.15;
    // Round corners in the cut-out and on the outline: the copper has to follow both.
    let round = |radius: f64| RingShape { corners: (0..4).map(|at| Corner { at, cut: CornerCut::Fillet(radius) }).collect(), arcs: Vec::new() };
    m.board().cutouts.push(rect(26.0, 15.0, 6.0, 3.0));
    m.board().cutout_shapes.push(round(1.2));
    m.board().outline_shape = round(1.0);
    m.board().keepouts.push(Keepout { id: "k1".into(), layers: vec![0], outline: vec![[50.0, 28.0], [58.0, 28.0], [58.0, 33.0], [54.0, 31.0]], copper: true, tracks: true, ..Default::default() });
    m
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: f64) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64 * n
    }

    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[(self.below(of.len() as f64) as usize).min(of.len() - 1)]
    }
}

/// Components in a loose grid at any angle on both sides, tracks and vias wherever they keep their
/// distance, ground on both sides and two supply areas: the speed board of ARCHITECTURE §10 with
/// 300 components and 2,000 segments, or a smaller one. Nothing is routed on purpose, but nothing
/// is too close either, so that KiCad sees the same nets.
fn crowded(components: usize, segments: usize, seed: u64) -> Maker {
    let mut r = Random(seed);
    let columns = (components as f64 * 1.3).sqrt().ceil();
    let cell = 9.0;
    let (w, h) = (columns * cell + 4.0, (components as f64 / columns).ceil() * cell + 4.0);
    let mut m = Maker::new("crowded", w, h);
    let kinds = [
        ("Resistor_SMD:R_0603_1608Metric", 2),
        ("Capacitor_SMD:C_0402_1005Metric", 2),
        ("Package_TO_SOT_SMD:SOT-23", 3),
        ("Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", 8),
        ("Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical", 2),
        ("Package_DFN_QFN:QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm", 17),
    ];
    let nets: Vec<String> = (0..components / 3).map(|i| format!("N{i}")).collect();
    for i in 0..components {
        let (kind, pads) = r.pick(&kinds);
        let numbers: Vec<String> = (1..=pads).map(|n| n.to_string()).collect();
        let of: Vec<(&str, &str)> = numbers
            .iter()
            .map(|n| (n.as_str(), if r.below(1.0) < 0.3 { "GND" } else if r.below(1.0) < 0.15 { "+3V3" } else { nets[(r.below(nets.len() as f64) as usize).min(nets.len() - 1)].as_str() }))
            .collect();
        let at = (2.0 + cell * ((i as f64 % columns) + 0.5) + r.below(1.0), 2.0 + cell * ((i as f64 / columns).floor() + 0.5) + r.below(1.0), r.pick(&[0.0, 90.0, 180.0, 270.0, 45.0, 17.0]));
        let side = if r.below(1.0) < 0.3 { BoardSide::Bottom } else { BoardSide::Top };
        m.part(&format!("X{}", i + 1), kind, at, side, &of);
    }
    m.board().rules.clearance = 0.15;

    // Tracks and vias, each where there is room for it.
    let mut there: Vec<(Shape, usize, usize, String)> = copper_items(&m.project, &netlist(&m.project)).into_iter().map(|i| (i.shape, i.first_layer, i.last_layer, i.net)).collect();
    let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    let squares = |s: &Shape| {
        let b = s.bbox().map(|v| (v / 4.0).floor() as i64);
        (b[0]..=b[2]).flat_map(move |x| (b[1]..=b[3]).map(move |y| (x, y)))
    };
    for (i, t) in there.iter().enumerate() {
        squares(&t.0).for_each(|c| cells.entry(c).or_default().push(i));
    }
    let mut count = 0;
    while count < segments {
        let start = r.pick(&there.iter().filter(|t| !t.3.is_empty()).map(|t| (t.0.pts[0], t.1, t.3.as_str())).collect::<Vec<_>>());
        let (net, layer, mut at) = (start.2.to_string(), start.1, start.0);
        let mut pts = vec![at];
        let mut add = |shape: Shape, first: usize, last: usize, there: &mut Vec<(Shape, usize, usize, String)>| {
            let near = Shape { pts: shape.pts.clone(), r: shape.r + 0.3 };
            let bad = squares(&near).any(|c| cells.get(&c).into_iter().flatten().any(|&i| {
                let t = &there[i];
                t.3 != net && t.1 <= last && first <= t.2 && clearance(&t.0, &shape) < 0.26
            }));
            let b = shape.bbox();
            if bad || b[0] < 0.4 || b[1] < 0.4 || b[2] > w - 0.4 || b[3] > h - 0.4 {
                return false;
            }
            squares(&shape).for_each(|c| cells.entry(c).or_default().push(there.len()));
            there.push((shape, first, last, net.clone()));
            true
        };
        for _ in 0..12 {
            let (len, angle) = (1.0 + r.below(5.0), r.pick(&[0.0f64, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0]).to_radians());
            let to = [at[0] + len * angle.cos(), at[1] + len * angle.sin()];
            if count < segments && add(Shape::capsule(at, to, 0.1), layer, layer, &mut there) {
                pts.push(to);
                at = to;
                count += 1;
            }
        }
        let via = pts.len() > 2 && add(Shape::circle(at[0], at[1], 0.3), 0, 1, &mut there);
        if pts.len() > 1 {
            m.track(&net, layer, 0.2, &pts);
        }
        if via {
            m.via(&net, at[0], at[1]);
        }
    }
    m.zone("+3V3", 0, &[[w * 0.2, h * 0.2], [w * 0.6, h * 0.25], [w * 0.55, h * 0.6], [w * 0.15, h * 0.5]]).priority = 1;
    m.zone("+3V3", 1, &rect(w * 0.5, h * 0.5, w * 0.3, h * 0.4)).priority = 3;
    for layer in 0..2 {
        m.zone("GND", layer, &rect(0.0, 0.0, w, h));
    }
    m
}

// ---------------------------------------------------------------------------------------------
// KiCad

struct Judged {
    /// (net, layer) → what KiCad filled.
    fills: BTreeMap<(String, String), Vec<Vec<[f64; 2]>>>,
    /// Kind of violation and what it is about.
    findings: Vec<String>,
}

fn judge(project: &Project, name: &str) -> Judged {
    let dir = std::env::temp_dir().join("electura-kicad-tests").join("zones");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.kicad_pcb"));
    std::fs::write(&path, electura_kicad::export_board(project).expect("export")).unwrap();
    // To look at it in Electura too.
    std::fs::write(dir.join(format!("{name}.electura")), serde_json::to_string(project).unwrap()).unwrap();
    // The rules are not in the board file.
    let r = &project.board.as_ref().unwrap().rules;
    let classes: Vec<serde_json::Value> = vec![serde_json::json!({ "name": "Default", "clearance": r.clearance, "track_width": r.track_width, "via_diameter": r.via_diameter, "via_drill": r.via_drill, "priority": 2147483647 })];
    let pro = serde_json::json!({
        "board": { "design_settings": { "rules": {
            "min_clearance": 0.0, "min_copper_edge_clearance": r.edge_clearance, "min_hole_clearance": r.hole_clearance.unwrap_or(0.25),
            "min_hole_to_hole": r.hole_clearance.unwrap_or(0.25), "min_track_width": r.min_track_width, "min_through_hole_diameter": r.min_drill,
            "min_via_annular_width": r.min_annular_ring, "min_via_diameter": 0.4, "min_resolved_spokes": 2, "min_silk_clearance": 0.0
        } } },
        "net_settings": { "classes": classes, "meta": { "version": 4 } },
        "meta": { "filename": format!("{name}.kicad_pro"), "version": 3 }
    });
    std::fs::write(dir.join(format!("{name}.kicad_pro")), pro.to_string()).unwrap();
    let report = dir.join(format!("{name}.json"));
    let run = |args: &[&str]| {
        let out = Command::new(cli()).args(args).arg(&path).output().expect("run kicad-cli");
        assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    };
    run(&["pcb", "drc", "--severity-all", "--format", "json", "--refill-zones", "--save-board", "-o", report.to_str().unwrap()]);
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    let mut findings = Vec::new();
    for v in json["violations"].as_array().into_iter().chain(json["unconnected_items"].as_array()).flatten() {
        let kind = v["type"].as_str().unwrap_or("");
        // The footprints are generated, not from KiCad's library.
        if kind.starts_with("lib_footprint") {
            continue;
        }
        let items: Vec<String> = v["items"].as_array().into_iter().flatten().map(|i| format!("{} @ {:.2},{:.2}", i["description"].as_str().unwrap_or(""), i["pos"]["x"].as_f64().unwrap_or(0.0), i["pos"]["y"].as_f64().unwrap_or(0.0))).collect();
        findings.push(format!("{} {kind}: {} | {}", v["severity"].as_str().unwrap_or(""), v["description"].as_str().unwrap_or(""), items.join(" | ")));
    }
    Judged { fills: fills(&path), findings }
}

fn fills(path: &Path) -> BTreeMap<(String, String), Vec<Vec<[f64; 2]>>> {
    let root = sexpr::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut out: BTreeMap<(String, String), Vec<Vec<[f64; 2]>>> = BTreeMap::new();
    for zone in root.children("zone").filter(|z| z.child("keepout").is_none()) {
        let net = zone.child_text("net_name").or_else(|| zone.child_text("net")).unwrap_or("").to_string();
        for polygon in zone.children("filled_polygon") {
            let layer = polygon.child_text("layer").unwrap_or("").to_string();
            let pts = polygon.child("pts").map(|p| p.children("xy").map(|q: &Sexpr| [q.arg_f64(0).unwrap(), q.arg_f64(1).unwrap()]).collect()).unwrap_or_default();
            out.entry((net.clone(), layer)).or_default().push(pts);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Comparing areas

/// Raster lines and points per millimetre.
const RASTER: f64 = 50.0;

/// Per raster line the points that are inside the rings (an odd number of them).
fn sample(rings: &[Vec<[f64; 2]>], w: f64, h: f64) -> Vec<bool> {
    let (nx, ny) = ((w * RASTER) as usize, (h * RASTER) as usize);
    let mut out = vec![false; nx * ny];
    let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); ny];
    for ring in rings {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let (lo, hi) = if a[1] < b[1] { (a, b) } else { (b, a) };
            let first = (lo[1] * RASTER - 0.5).ceil().max(0.0) as usize;
            for (j, row) in crossings.iter_mut().enumerate().skip(first) {
                let y = (j as f64 + 0.5) / RASTER;
                if y >= hi[1] {
                    break;
                }
                row.push(lo[0] + (y - lo[1]) / (hi[1] - lo[1]) * (hi[0] - lo[0]));
            }
        }
    }
    for (j, row) in crossings.iter_mut().enumerate() {
        row.sort_by(f64::total_cmp);
        for pair in row.chunks(2) {
            let [from, to] = pair else { continue };
            for i in (from * RASTER - 0.5).ceil().max(0.0) as usize..nx {
                if (i as f64 + 0.5) / RASTER >= *to {
                    break;
                }
                out[j * nx + i] = true;
            }
        }
    }
    out
}

struct Compared {
    ours: f64,
    kicads: f64,
    /// In one of them only, and the same without the surroundings of the net's own pads.
    differs: f64,
    differs_elsewhere: f64,
    /// Where that is, in squares of half a millimetre: ours only or KiCad's only, and how much.
    places: BTreeMap<(i64, i64, bool), f64>,
}

fn compare(ours: &PouredZone, theirs: &[Vec<[f64; 2]>], pads: &[PlacedPad], w: f64, h: f64) -> Compared {
    let rings: Vec<Vec<[f64; 2]>> = ours.areas.iter().flat_map(|a| std::iter::once(a.outline.clone()).chain(a.holes.clone())).collect();
    let (a, b) = (sample(&rings, w, h), sample(theirs, w, h));
    let nx = (w * RASTER) as usize;
    let cell = 1.0 / RASTER / RASTER;
    let own: Vec<&PlacedPad> = pads.iter().filter(|p| p.net == ours.net && p.first_layer <= ours.layer && ours.layer <= p.last_layer).collect();
    let mut c = Compared { ours: 0.0, kicads: 0.0, differs: 0.0, differs_elsewhere: 0.0, places: BTreeMap::new() };
    for (k, (x, y)) in a.iter().zip(&b).enumerate() {
        c.ours += if *x { cell } else { 0.0 };
        c.kicads += if *y { cell } else { 0.0 };
        if x != y {
            c.differs += cell;
            let p = [((k % nx) as f64 + 0.5) / RASTER, ((k / nx) as f64 + 0.5) / RASTER];
            if !own.iter().any(|q| (p[0] - q.x).hypot(p[1] - q.y) < q.w.hypot(q.h) / 2.0 + 0.6) {
                c.differs_elsewhere += cell;
            }
            *c.places.entry(((p[0] * 2.0) as i64, (p[1] * 2.0) as i64, *x)).or_default() += cell;
        }
    }
    c
}

/// Compare every zone of a board with KiCad's fill: the areas may differ by `share` and what is in
/// one of them only may be `apart` of the whole. Gives what the two checks find.
fn check(m: &Maker, name: &str, share: f64, apart: f64) -> (Vec<String>, Vec<BoardIssue>) {
    let project = &m.project;
    let judged = judge(project, name);
    let pads = placed_pads(project, &netlist(project));
    let b = project.board.as_ref().unwrap();
    let count = b.stackup.copper.len();
    let (w, h) = (b.outline.iter().map(|p| p[0]).fold(0.0, f64::max), b.outline.iter().map(|p| p[1]).fold(0.0, f64::max));
    // The fills are by the names KiCad gives the nets.
    let names = electura_kicad::net_names::net_names(project);
    println!("{name}:");
    for z in pour(project) {
        let layer = if z.layer == 0 { "F.Cu".to_string() } else if z.layer + 1 == count { "B.Cu".into() } else { format!("In{}.Cu", z.layer) };
        let empty = Vec::new();
        let theirs = judged.fills.get(&(names.get(&z.net).unwrap_or(&z.net).clone(), layer.clone())).unwrap_or(&empty);
        let c = compare(&z, theirs, &pads, w, h);
        println!(
            "  {} on {layer}: {} pieces, {:.2} mm² (KiCad: {} pieces, {:.2} mm²), {:+.3} %; in one only {:.3} %, away from own pads {:.4} %",
            z.net, z.areas.len(), c.ours, theirs.len(), c.kicads, (c.ours / c.kicads - 1.0) * 100.0, c.differs / c.kicads * 100.0, c.differs_elsewhere / c.kicads * 100.0
        );
        let mut places: Vec<_> = c.places.iter().filter(|p| *p.1 > 0.03).collect();
        places.sort_by(|a, b| b.1.total_cmp(a.1));
        for ((x, y, ours), area) in places.into_iter().take(6) {
            println!("    {} only: {area:.3} mm² around {:.1}, {:.1}", if *ours { "Electura" } else { "KiCad" }, *x as f64 / 2.0 + 0.25, *y as f64 / 2.0 + 0.25);
        }
        assert!((c.ours / c.kicads - 1.0).abs() < share, "{} on {layer}: {} and {} mm²", z.net, c.ours, c.kicads);
        assert!(c.differs / c.kicads < apart, "{} on {layer}: {} mm² in one only", z.net, c.differs);
    }
    let issues = drc::check(project).issues;
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    judged.findings.iter().for_each(|f| *kinds.entry(format!("KiCad {}", f.split(':').next().unwrap_or(""))).or_default() += 1);
    issues.iter().for_each(|i| *kinds.entry(format!("Electura {:?} {}", i.severity, i.code)).or_default() += 1);
    kinds.iter().for_each(|(k, n)| println!("  {n} x {k}"));
    (judged.findings, issues)
}

/// What A1 has to reach: a board with ground on both sides that both programs find nothing wrong with.
#[test]
#[ignore]
fn ground_on_both_sides() {
    let (theirs, ours) = check(&two_layers(), "two-layers", 0.001, 0.002);
    assert!(theirs.is_empty(), "{theirs:#?}");
    assert!(ours.is_empty(), "{ours:#?}");
}

#[test]
#[ignore]
fn crowded_boards() {
    for seed in 1..=3 {
        let (theirs, _) = check(&crowded(40, 260, seed), &format!("crowded-{seed}"), 0.002, 0.004);
        for f in theirs.iter().filter(|f| f.contains("clearance") || f.contains("short")) {
            println!("  {f}");
        }
    }
}

/// Run with `--release`: how long the copper of the speed board takes.
#[test]
#[ignore]
fn speed() {
    let m = crowded(300, 2000, 1);
    std::fs::write(std::env::temp_dir().join("electura-kicad-tests").join("speed.electura"), serde_json::to_string(&m.project).unwrap()).unwrap();
    // Each time in a thread of its own, which has poured nothing before.
    let once = |f: &(dyn Fn() + Sync)| { let t = std::time::Instant::now(); f(); t.elapsed().as_secs_f64() * 1000.0 };
    let timed = |what: &str, f: &(dyn Fn() + Sync)| {
        let mut times: Vec<f64> = (0..7).map(|_| std::thread::scope(|s| s.spawn(|| once(f)).join().unwrap())).collect();
        times.sort_by(f64::total_cmp);
        println!("{what}: {:.1} ms (slowest {:.1} ms)", times[3], times[6]);
    };
    let mut alone = m.project.clone();
    let zones = std::mem::take(&mut alone.board.as_mut().unwrap().zones);
    timed("netlist", &|| drop(netlist(&alone)));
    timed("check without zones", &|| drop(drc::check(&alone)));
    timed("pour, all four zones", &|| drop(pour(&m.project)));
    timed("check with zones", &|| drop(drc::check(&m.project)));
    for z in zones {
        alone.board.as_mut().unwrap().zones = vec![z.clone()];
        timed(&format!("pour of {} on layer {} alone", z.net, z.layer), &|| drop(pour(&alone)));
    }
    // And as an edit has it: everything was poured before, then one track moves a little.
    let mut edited = m.project.clone();
    drop(drc::check(&edited));
    for layer in 0..2 {
        let track = edited.board.as_mut().unwrap().tracks.iter_mut().find(|t| t.layer == layer && t.net != "GND").unwrap();
        track.pts.iter_mut().for_each(|p| p[0] += 0.05);
        println!("check after an edit on layer {layer}: {:.1} ms", once(&|| drop(drc::check(&edited))));
    }
}

