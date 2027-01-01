//! Board export and import checked against a local KiCad installation. The tests are
//! `#[ignore]`d: run them with
//! `cargo test -p electura-kicad --test kicad_board -- --ignored --nocapture`.
//!
//! KiCad is the independent judge here:
//!
//! * its design rule check has to find every pad of an exported board connected to the track
//!   that was routed to where Electura says the pad is, and nothing shorted;
//! * its Gerber output has to flash every pad at Electura's position, in Electura's shape and
//!   rotation, on Electura's copper layers, with Electura's net;
//! * boards it writes itself have to come back with every pad where its own Gerbers put it.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::board_fixture::{asym3, board_difference, free_form, odd, routed_project};
use electura_core::board::{placed_pads, PlacedPad};
use electura_core::netlist::netlist;
use electura_core::{BoardSide, Footprint, PadKind, PadShape, Project};
use electura_kicad::{export_board, import_board, import_footprint};

fn cli() -> PathBuf {
    common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)")
}

fn library_footprint(lib: &str, name: &str) -> Footprint {
    let share = common::kicad_share().expect("KiCad is not installed (set KICAD_SHARE)");
    let path = share.join("footprints").join(format!("{lib}.pretty")).join(format!("{name}.kicad_mod"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    import_footprint(&text, lib).expect("import footprint")
}

/// The fixture footprints plus a few real ones from the installed KiCad library.
fn footprints() -> Vec<Footprint> {
    vec![
        asym3(),
        odd(),
        free_form(),
        library_footprint("Package_TO_SOT_SMD", "SOT-23"),
        library_footprint("Package_SO", "SOIC-8_3.9x4.9mm_P1.27mm"),
        library_footprint("Resistor_SMD", "R_0603_1608Metric"),
        library_footprint("Crystal", "Crystal_SMD_3225-4Pin_3.2x2.5mm"),
        library_footprint("Connector_PinHeader_2.54mm", "PinHeader_1x03_P2.54mm_Vertical"),
        library_footprint("Package_TO_SOT_THT", "TO-220-3_Vertical"),
    ]
}

fn write_board(dir: &Path, project: &Project, name: &str) -> PathBuf {
    let path = dir.join(format!("{name}.kicad_pcb"));
    std::fs::write(&path, export_board(project).expect("export")).expect("write board");
    path
}

// ---------------------------------------------------------------------------------------------
// Design rule check
// ---------------------------------------------------------------------------------------------

struct Drc {
    unconnected: usize,
    /// Violation type → count, for violations of severity `error`.
    errors: BTreeMap<String, usize>,
    warnings: BTreeMap<String, usize>,
}

fn drc(board: &Path, refill_zones: bool) -> Drc {
    let report = board.with_extension(if refill_zones { "drc.json" } else { "drc-unfilled.json" });
    let mut args = vec!["pcb", "drc", "--format", "json", "--severity-all"];
    if refill_zones {
        args.push("--refill-zones");
    }
    args.extend(["-o", report.to_str().unwrap(), board.to_str().unwrap()]);
    common::run_cli(&cli(), &args);
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&report).expect("read DRC report")).expect("DRC report is JSON");
    let mut out = Drc { unconnected: json["unconnected_items"].as_array().map_or(0, Vec::len), errors: BTreeMap::new(), warnings: BTreeMap::new() };
    for v in json["violations"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let kind = v["type"].as_str().unwrap_or("?").to_string();
        let map = if v["severity"] == "error" { &mut out.errors } else { &mut out.warnings };
        *map.entry(kind).or_default() += 1;
    }
    out
}

/// Every pad of every footprint, at 0°, 90°, 180°, 270° and an odd angle on both sides, has a
/// track of its own net that ends where Electura puts the pad (away from the pad's centre, along
/// its long side, so a pad that is turned wrongly is missed). KiCad finds every one of them
/// connected and nothing shorted; with one component turned or flipped wrongly it does not.
#[test]
#[ignore]
fn kicad_drc_finds_every_pad_connected_and_nothing_shorted() {
    let dir = common::scratch_dir("board-drc");
    for layers in [2, 4] {
        let project = routed_project(&format!("drc{layers}"), &footprints(), layers);
        let board = project.board.as_ref().unwrap();
        let pads = placed_pads(&project, &netlist(&project));
        let wired = pads.iter().filter(|p| !p.net.is_empty()).count();
        let path = write_board(&dir, &project, &format!("drc{layers}"));
        let result = drc(&path, true);
        println!(
            "{layers} layers: {} components, {} pads on a net, {} tracks, {} vias, {} zones: {} unconnected, errors {:?}, warnings {:?}",
            board.components.len(),
            wired,
            board.tracks.len(),
            board.vias.len(),
            board.zones.len(),
            result.unconnected,
            result.errors,
            result.warnings
        );
        assert_eq!(result.unconnected, 0, "KiCad finds unconnected pads");
        assert!(result.errors.is_empty(), "KiCad finds errors: {:?}", result.errors);

        // The check does see what is not connected: without the zone fill, the two test points
        // that only the zone joins are apart.
        assert_eq!(drc(&path, false).unconnected, 1, "the zone is what connects TPZ1 and TPZ2");

        // One component placed wrongly is found.
        type Mistake = (&'static str, fn(&mut electura_core::BoardComponent));
        let wrong: [Mistake; 4] = [
            ("U1 turned a quarter", |c| c.rot += 90.0),
            ("U6 (bottom) turned half", |c| c.rot += 180.0),
            ("U15 turned by 37° the other way", |c| c.rot = 360.0 - c.rot),
            ("U27 on the wrong side", |c| c.side = BoardSide::Top),
        ];
        for (i, (what, change)) in wrong.iter().enumerate() {
            let reference = what.split(' ').next().unwrap();
            let mut broken = project.clone();
            let comp = broken.board.as_mut().unwrap().components.iter_mut().find(|c| c.reference == reference).expect("component");
            let pad_count = project.footprints[&comp.footprint].pads.iter().filter(|p| p.kind != PadKind::Npth).count();
            change(comp);
            let result = drc(&write_board(&dir, &broken, &format!("drc{layers}-wrong{i}")), true);
            println!("  {what}: {} unconnected, errors {:?}", result.unconnected, result.errors);
            assert!(result.unconnected >= pad_count.min(2), "{what}: KiCad should miss its pads, found {} unconnected", result.unconnected);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Gerber
// ---------------------------------------------------------------------------------------------

/// Copper outline relative to the pad centre, in board coordinates: points grown by `r`.
#[derive(Debug, Clone)]
struct Outline {
    pts: Vec<[f64; 2]>,
    r: f64,
}

impl Outline {
    fn tidy(mut self) -> Outline {
        let mut pts: Vec<[f64; 2]> = Vec::new();
        for p in self.pts.drain(..) {
            if !pts.iter().any(|q| (p[0] - q[0]).abs() < 1e-5 && (p[1] - q[1]).abs() < 1e-5) {
                pts.push(p);
            }
        }
        Outline { pts, r: self.r }
    }

    fn same(&self, other: &Outline, tol: f64) -> bool {
        let covers = |a: &Outline, b: &Outline| a.pts.iter().all(|p| b.pts.iter().any(|q| (p[0] - q[0]).abs() <= tol && (p[1] - q[1]).abs() <= tol));
        (self.r - other.r).abs() <= tol && self.pts.len() == other.pts.len() && covers(self, other) && covers(other, self)
    }
}

#[derive(Debug)]
struct Flash {
    reference: String,
    /// Pad number; empty on inner layers, where KiCad only names the component.
    pad: String,
    net: String,
    x: f64,
    y: f64,
    /// `None` for aperture kinds this reader does not know.
    outline: Option<Outline>,
}

/// One copper layer of a Gerber job: its index (0 = top) and the pads flashed on it.
struct CopperGerber {
    layer: usize,
    flashes: Vec<Flash>,
}

/// The outline an aperture definition `name,params` draws. Gerber's y points up. `polygons` are
/// the macros KiCad defines for free-form pads.
fn aperture(def: &str, polygons: &BTreeMap<String, Vec<[f64; 2]>>) -> Option<Outline> {
    let (name, params) = def.split_once(',')?;
    let v: Vec<f64> = params.split('X').filter_map(|p| p.parse().ok()).collect();
    if let (Some(pts), [angle]) = (polygons.get(name), v.as_slice()) {
        let (s, c) = angle.to_radians().sin_cos();
        return Some(Outline { pts: pts.iter().map(|p| [p[0] * c - p[1] * s, -(p[0] * s + p[1] * c)]).collect(), r: 0.0 }.tidy());
    }
    let outline = match (name, v.as_slice()) {
        ("C", [d, ..]) => Outline { pts: vec![[0.0, 0.0]], r: d / 2.0 },
        ("R", [w, h, ..]) => Outline { pts: vec![[-w / 2.0, -h / 2.0], [w / 2.0, -h / 2.0], [w / 2.0, h / 2.0], [-w / 2.0, h / 2.0]], r: 0.0 },
        ("O", [w, h, ..]) => {
            let r = w.min(*h) / 2.0;
            if w >= h {
                Outline { pts: vec![[-(w / 2.0 - r), 0.0], [w / 2.0 - r, 0.0]], r }
            } else {
                Outline { pts: vec![[0.0, -(h / 2.0 - r)], [0.0, h / 2.0 - r]], r }
            }
        }
        // Rotated counter-clockwise with y up.
        ("RotRect", [w, h, angle]) => {
            let (s, c) = angle.to_radians().sin_cos();
            let pts = [(-w / 2.0, -h / 2.0), (w / 2.0, -h / 2.0), (w / 2.0, h / 2.0), (-w / 2.0, h / 2.0)];
            Outline { pts: pts.iter().map(|(x, y)| [x * c - y * s, -(x * s + y * c)]).collect(), r: 0.0 }
        }
        ("HorizOval", [width, x1, y1, x2, y2, ..]) => Outline { pts: vec![[*x1, -y1], [*x2, -y2]], r: width / 2.0 },
        ("RoundRect", [r, x1, y1, x2, y2, x3, y3, x4, y4, ..]) => Outline { pts: vec![[*x1, -y1], [*x2, -y2], [*x3, -y3], [*x4, -y4]], r: *r },
        _ => return None,
    };
    Some(outline.tidy())
}

/// Read the pad flashes of a Gerber file KiCad plotted; `None` when it is not a copper layer.
fn read_gerber(text: &str) -> Option<CopperGerber> {
    let function = text.lines().find_map(|l| l.strip_prefix("%TF.FileFunction,Copper,L"))?;
    let layer = function.split(',').next()?.parse::<usize>().ok()? - 1;
    let mut apertures: BTreeMap<String, Option<Outline>> = BTreeMap::new();
    let mut current: Option<Outline> = None;
    let (mut pad, mut net) = (None::<(String, String)>, String::new());
    let mut flashes = Vec::new();
    let number = |s: &str| s.parse::<f64>().ok().map(|v| v / 1e6);
    // `%AMFreePoly0*4,1,<n>,x0,y0,...,$1*%`, spread over lines.
    let mut polygons: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for part in text.split("%AMFreePoly").skip(1) {
        let (index, body) = part.split_once('*')?;
        let body: String = body.split('%').next()?.chars().filter(|c| !c.is_whitespace()).collect();
        let v: Vec<f64> = body.strip_prefix("4,1,")?.split(',').filter_map(|p| p.parse().ok()).collect();
        polygons.insert(format!("FreePoly{index}"), v[1..].as_chunks::<2>().0.to_vec());
    }
    for line in text.lines() {
        if let Some(def) = line.strip_prefix("%ADD").and_then(|l| l.strip_suffix("*%")) {
            let split = def.find(|c: char| !c.is_ascii_digit()).unwrap_or(def.len());
            apertures.insert(format!("D{}", &def[..split]), aperture(&def[split..], &polygons));
        } else if let Some(attr) = line.strip_prefix("%TO.P,").and_then(|l| l.strip_suffix("*%")) {
            let mut parts = attr.split(',');
            pad = Some((parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string()));
        } else if let Some(reference) = line.strip_prefix("%TO.C,").and_then(|l| l.strip_suffix("*%")) {
            // On inner layers KiCad names the component of a through-hole pad, not the pad.
            pad = Some((reference.to_string(), String::new()));
        } else if let Some(attr) = line.strip_prefix("%TO.N,").and_then(|l| l.strip_suffix("*%")) {
            net = attr.to_string();
        } else if line.starts_with("%TD") {
            pad = None;
            net.clear();
        } else if let Some(code) = line.strip_suffix('*').filter(|l| l.starts_with('D') && l[1..].chars().all(|c| c.is_ascii_digit())) {
            current = apertures.get(code).cloned().flatten();
        } else if let Some(coords) = line.strip_suffix("D03*").filter(|l| l.starts_with('X')) {
            let (x, y) = coords[1..].split_once('Y')?;
            if let Some((reference, number_)) = &pad {
                // Gerber's y points up.
                flashes.push(Flash { reference: reference.clone(), pad: number_.clone(), net: net.clone(), x: number(x)?, y: -number(y)?, outline: current.clone() });
            }
        }
    }
    Some(CopperGerber { layer, flashes })
}

/// Plot the copper layers of a board with KiCad and read the pads back.
fn copper_gerbers(board: &Path, out: &Path) -> Vec<CopperGerber> {
    std::fs::create_dir_all(out).expect("create gerber folder");
    // The trailing separator makes it a folder for kicad-cli.
    let folder = format!("{}/", out.display());
    common::run_cli(&cli(), &["pcb", "export", "gerbers", "-o", &folder, board.to_str().unwrap()]);
    let mut layers: Vec<CopperGerber> = std::fs::read_dir(out)
        .expect("read gerber folder")
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok())
        .filter_map(|text| read_gerber(&text))
        .collect();
    layers.sort_by_key(|l| l.layer);
    layers
}

fn pad_outline(pad: &PlacedPad) -> Outline {
    if pad.shape == PadShape::Polygon {
        assert_eq!(pad.polygons.len(), 1, "compared by the corners of one outline");
        let turn = |p: &[f64; 2]| electura_core::board::rotate(p[0], p[1], pad.rot).into();
        return Outline { pts: pad.polygons[0].iter().map(turn).collect(), r: 0.0 }.tidy();
    }
    let shape = pad.outline();
    Outline { pts: shape.pts.iter().map(|p| [p[0] - pad.x, p[1] - pad.y]).collect(), r: shape.r }.tidy()
}

/// KiCad's Gerbers of an exported board flash every pad exactly where
/// [`electura_core::board::placed_pads`] puts it, with the same outline (size, shape, rotation),
/// on the same copper layers and with the same net; and the drill files have every hole.
#[test]
#[ignore]
fn kicad_gerbers_have_every_pad_where_electura_puts_it() {
    let dir = common::scratch_dir("board-gerber");
    for layers in [2, 4] {
        let project = routed_project(&format!("gerber{layers}"), &footprints(), layers);
        let path = write_board(&dir, &project, &format!("gerber{layers}"));
        let gerbers = copper_gerbers(&path, &dir.join(format!("gerber{layers}")));
        assert_eq!(gerbers.iter().map(|g| g.layer).collect::<Vec<_>>(), (0..layers).collect::<Vec<_>>(), "one Gerber per copper layer");

        let pads = placed_pads(&project, &netlist(&project));
        let names = electura_kicad::net_names(&project);
        let (mut checked, mut worst) = (0usize, 0.0f64);
        for gerber in &gerbers {
            let expected: Vec<&PlacedPad> = pads.iter().filter(|p| p.kind != PadKind::Npth && p.first_layer <= gerber.layer && gerber.layer <= p.last_layer).collect();
            assert_eq!(gerber.flashes.len(), expected.len(), "layer {}: number of pads", gerber.layer);
            for pad in expected {
                let flash = gerber
                    .flashes
                    .iter()
                    .find(|f| f.reference == pad.reference && (f.pad == pad.number || (f.pad.is_empty() && (f.x - pad.x).abs() < 1e-5 && (f.y - pad.y).abs() < 1e-5)))
                    .unwrap_or_else(|| panic!("layer {}: KiCad has no pad {} of {}", gerber.layer, pad.number, pad.reference));
                let off = (flash.x - pad.x).abs().max((flash.y - pad.y).abs());
                worst = worst.max(off);
                assert!(off < 2e-6, "layer {}: {} pad {} is at ({}, {}) in KiCad, ({}, {}) in Electura", gerber.layer, pad.reference, pad.number, flash.x, flash.y, pad.x, pad.y);
                assert_eq!(Some(&flash.net), names.get(&pad.net).or(Some(&pad.net)), "{} pad {}", pad.reference, pad.number);
                let drawn = flash.outline.as_ref().unwrap_or_else(|| panic!("{} pad {}: unknown aperture", pad.reference, pad.number));
                let ours = pad_outline(pad);
                assert!(drawn.same(&ours, 2e-5), "layer {}: {} pad {} is {drawn:?} in KiCad, {ours:?} in Electura", gerber.layer, pad.reference, pad.number);
                checked += 1;
            }
        }

        // Drill files: one hole per through pad, non-plated hole and via.
        let drill_dir = dir.join(format!("drill{layers}"));
        std::fs::create_dir_all(&drill_dir).unwrap();
        common::run_cli(&cli(), &["pcb", "export", "drill", "-o", &format!("{}/", drill_dir.display()), path.to_str().unwrap()]);
        let mut holes: Vec<(f64, f64)> = Vec::new();
        for entry in std::fs::read_dir(&drill_dir).unwrap().filter_map(|e| e.ok()) {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            for line in text.lines().filter(|l| l.starts_with('X')) {
                // A slot is `X..Y..G85X..Y..`: take its middle.
                let ends: Vec<(f64, f64)> = line
                    .split("G85")
                    .filter_map(|p| {
                        let (x, y) = p[1..].split_once('Y')?;
                        Some((x.parse().ok()?, -y.parse::<f64>().ok()?))
                    })
                    .collect();
                let n = ends.len() as f64;
                holes.push((ends.iter().map(|e| e.0).sum::<f64>() / n, ends.iter().map(|e| e.1).sum::<f64>() / n));
            }
        }
        let board = project.board.as_ref().unwrap();
        let mut expected: Vec<(f64, f64)> = pads.iter().filter(|p| p.drill.is_some()).map(|p| (p.x, p.y)).collect();
        expected.extend(board.vias.iter().map(|v| (v.x, v.y)));
        assert_eq!(holes.len(), expected.len(), "number of holes");
        for (x, y) in &expected {
            // Drill files have micrometre resolution.
            assert!(holes.iter().any(|h| (h.0 - x).abs() < 1.1e-3 && (h.1 - y).abs() < 1.1e-3), "no hole at ({x}, {y})");
        }
        println!("{layers} layers: {checked} pad flashes match in position (worst {worst:.1e} mm), outline, layer and net; {} holes match", holes.len());
    }
}

// ---------------------------------------------------------------------------------------------
// Boards KiCad wrote
// ---------------------------------------------------------------------------------------------

/// `kicad-cli pcb upgrade` re-saves an exported board in KiCad 10's own form (nets by name,
/// other layer numbers, items in another order, fields and attributes added); importing that
/// gives the board that was exported.
#[test]
#[ignore]
fn kicad_resaved_board_imports_the_same() {
    let dir = common::scratch_dir("board-upgrade");
    for layers in [2, 4] {
        let project = routed_project(&format!("upgrade{layers}"), &footprints(), layers);
        let path = write_board(&dir, &project, &format!("upgrade{layers}"));
        let exported = std::fs::read_to_string(&path).unwrap();
        let out = common::run_cli(&cli(), &["pcb", "upgrade", "--force", path.to_str().unwrap()]);
        let resaved = std::fs::read_to_string(&path).unwrap();
        assert_ne!(resaved, exported, "KiCad did not re-save the board: {out}");
        assert!(resaved.contains("(generator \"pcbnew\")") && !resaved.contains("(net 1 "), "not in KiCad 10's form");

        let mut back = project.clone();
        let notes = import_board(&resaved, &mut back).expect("import the board KiCad re-saved");
        assert_eq!(board_difference(&project, &back, 1e-4, false), None);
        assert_eq!(back.footprints.len(), project.footprints.len(), "no footprint was taken for a new one: {:?}", back.footprints.keys());
        assert_eq!(notes.len(), 1, "{notes:?}");
        // Nothing of what KiCad adds is taken for something the component had.
        let own: Vec<_> = back.board.as_ref().unwrap().components.iter().filter(|c| !c.foreign.is_empty()).map(|c| (&c.reference, &c.foreign)).collect();
        assert!(own.is_empty(), "{own:?}");
        // Polyline tracks come back as polylines.
        let (before, after) = (project.board.as_ref().unwrap(), back.board.as_ref().unwrap());
        assert_eq!(after.tracks.len(), before.tracks.len());

        // And into a project that has the schematic but no board and no footprints.
        let mut fresh = project.clone();
        fresh.board = None;
        fresh.footprints.clear();
        import_board(&resaved, &mut fresh).expect("import");
        let (a, b) = (placed_pads(&project, &netlist(&project)), placed_pads(&fresh, &netlist(&fresh)));
        assert_eq!(a.len(), b.len());
        for pad in &a {
            let twin = b.iter().find(|p| p.reference == pad.reference && p.number == pad.number && (p.x - pad.x).abs() < 1e-4 && (p.y - pad.y).abs() < 1e-4);
            let twin = twin.unwrap_or_else(|| panic!("{} pad {} moved", pad.reference, pad.number));
            assert_eq!((twin.first_layer, twin.last_layer, &twin.net), (pad.first_layer, pad.last_layer, &pad.net));
            assert!(pad_outline(pad).same(&pad_outline(twin), 1e-4), "{} pad {} changed shape", pad.reference, pad.number);
        }
        println!("{layers} layers: KiCad's re-saved board ({} bytes, was {}) imports as the same board; {} pads compared", resaved.len(), exported.len(), a.len());
    }
}

/// Check an imported board against KiCad's own plot of the file it was imported from: every
/// pad KiCad flashes is a pad Electura has at that place, on that copper layer. Returns the
/// number of flashes and how many of them have the identical outline (size, shape, rotation).
fn pads_against_kicad_plot(project: &Project, board_file: &Path, gerber_dir: &Path) -> (usize, usize) {
    let pads = placed_pads(project, &netlist(project));
    let (mut flashes, mut same_shape) = (0, 0);
    for gerber in copper_gerbers(board_file, gerber_dir) {
        for flash in &gerber.flashes {
            let pad = pads.iter().find(|p| {
                (p.number == flash.pad || flash.pad.is_empty()) && p.kind != PadKind::Npth && p.first_layer <= gerber.layer && gerber.layer <= p.last_layer && (p.x - flash.x).abs() < 2e-6 && (p.y - flash.y).abs() < 2e-6
            });
            let pad = pad.unwrap_or_else(|| {
                panic!("{}: KiCad flashes pad {} of {} at ({}, {}) on layer {}; Electura has no pad there", board_file.display(), flash.pad, flash.reference, flash.x, flash.y, gerber.layer)
            });
            flashes += 1;
            if flash.outline.as_ref().is_some_and(|o| o.same(&pad_outline(pad), 2e-5)) {
                same_shape += 1;
            }
        }
    }
    (flashes, same_shape)
}

/// KiCad's own Python, for the things `kicad-cli` cannot do. Override with `KICAD_PYTHON`.
fn kicad_python() -> PathBuf {
    let beside_cli = cli().parent().and_then(Path::parent).map(|contents| contents.join("Frameworks/Python.framework/Versions/Current/bin/python3"));
    let candidates = [std::env::var("KICAD_PYTHON").ok().map(PathBuf::from), beside_cli, Some(PathBuf::from("/usr/bin/python3"))];
    candidates.into_iter().flatten().find(|p| p.is_file()).expect("no Python with KiCad's pcbnew module found (set KICAD_PYTHON)")
}

/// Flips and turns footprints the way KiCad's board editor does.
const FLIP_SCRIPT: &str = r#"
import sys
import pcbnew

board = pcbnew.LoadBoard(sys.argv[1])
for line in open(sys.argv[3]):
    reference, flip, angle = line.split()
    footprint = board.FindFootprintByReference(reference)
    if flip == "left-right":
        footprint.Flip(footprint.GetPosition(), pcbnew.FLIP_DIRECTION_LEFT_RIGHT)
    elif flip == "top-bottom":
        footprint.Flip(footprint.GetPosition(), pcbnew.FLIP_DIRECTION_TOP_BOTTOM)
    footprint.Rotate(footprint.GetPosition(), pcbnew.EDA_ANGLE(float(angle), pcbnew.DEGREES_T))
pcbnew.SaveBoard(sys.argv[2], board)
"#;

/// KiCad itself flips and turns the footprints of an exported board (through its Python
/// interface, the same code its editor runs). The import follows: a flip left to right is
/// Electura's bottom side, a counter-clockwise turn is a negative rotation, the footprints come
/// out unflipped as the ones that went in, and every pad is where KiCad plots it, in the shape
/// and at the angle KiCad plots it.
#[test]
#[ignore]
fn footprints_flipped_and_turned_by_kicad_import_as_electura_places_them() {
    let dir = common::scratch_dir("board-flip");
    let footprints = footprints();
    let moves: [(&str, f64); 9] = [
        ("none", 0.0),
        ("none", 90.0),
        ("none", 37.0),
        ("left-right", 0.0),
        ("top-bottom", 0.0),
        ("left-right", 90.0),
        ("top-bottom", 270.0),
        ("left-right", 37.0),
        ("top-bottom", -142.5),
    ];
    let mut project = Project::new("flip");
    let mut board = electura_core::Board::default();
    let mut script = String::new();
    let mut expected: Vec<(String, BoardSide, f64)> = Vec::new();
    for (fi, fp) in footprints.iter().enumerate() {
        project.footprints.insert(fp.id.clone(), fp.clone());
        for (mi, (flip, angle)) in moves.iter().enumerate() {
            let reference = format!("U{}", fi * moves.len() + mi + 1);
            board.components.push(electura_core::BoardComponent {
                reference: reference.clone(),
                footprint: fp.id.clone(),
                x: 20.0 + 18.0 * mi as f64,
                y: 20.0 + 18.0 * fi as f64,
                ..Default::default()
            });
            script.push_str(&format!("{reference} {flip} {angle}\n"));
            // KiCad turns counter-clockwise; its flip top to bottom is Electura's flip left to
            // right plus half a turn.
            expected.push(match *flip {
                "none" => (reference, BoardSide::Top, (-angle).rem_euclid(360.0)),
                "left-right" => (reference, BoardSide::Bottom, (-angle).rem_euclid(360.0)),
                _ => (reference, BoardSide::Bottom, (180.0 - angle).rem_euclid(360.0)),
            });
        }
    }
    board.outline = vec![[0.0, 0.0], [200.0, 0.0], [200.0, 180.0], [0.0, 180.0]];
    project.board = Some(board);

    let (before, after, moves_file, script_file) = (write_board(&dir, &project, "before"), dir.join("after.kicad_pcb"), dir.join("moves.txt"), dir.join("flip.py"));
    std::fs::write(&moves_file, script).unwrap();
    std::fs::write(&script_file, FLIP_SCRIPT).unwrap();
    let out = std::process::Command::new(kicad_python()).args([&script_file, &before, &after, &moves_file]).output().expect("run KiCad's Python");
    let text = std::fs::read_to_string(&after).unwrap_or_else(|e| panic!("KiCad wrote no board ({e}):\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)));

    let mut back = project.clone();
    let notes = import_board(&text, &mut back).expect("import");
    // The footprints are the ones that went in: nothing came out as a variant.
    assert!(!notes.iter().any(|n| n.contains("differ")), "{notes:?}");
    assert_eq!(back.footprints.keys().collect::<Vec<_>>(), project.footprints.keys().collect::<Vec<_>>());
    let board = back.board.as_ref().unwrap();
    for (reference, side, rot) in &expected {
        let comp = board.components.iter().find(|c| c.reference == *reference).expect("component");
        let turn = (comp.rot - rot).rem_euclid(360.0);
        assert!(comp.side == *side && !(1e-6..360.0 - 1e-6).contains(&turn), "{reference}: expected {side:?} at {rot}°, imported {:?} at {}°", comp.side, comp.rot);
    }
    let (flashes, same_shape) = pads_against_kicad_plot(&back, &after, &dir.join("gerber"));
    let pad_layers: usize = placed_pads(&back, &netlist(&back)).iter().filter(|p| p.kind != PadKind::Npth).map(|p| p.last_layer - p.first_layer + 1).sum();
    assert_eq!(flashes, pad_layers, "every pad is plotted");
    assert_eq!(same_shape, flashes, "every pad has the outline KiCad plots");
    println!("{} footprints flipped and turned by KiCad: side and rotation as expected, {flashes} pads where KiCad plots them with the identical outline", expected.len());
}

fn template_boards() -> Vec<PathBuf> {
    let share = common::kicad_share().expect("KiCad is not installed (set KICAD_SHARE)");
    let mut files = Vec::new();
    for dir in std::fs::read_dir(share.join("template")).expect("read template folder").filter_map(|e| e.ok()) {
        if let Ok(entries) = std::fs::read_dir(dir.path()) {
            files.extend(entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "kicad_pcb")));
        }
    }
    files.sort();
    files
}

/// The boards of KiCad's project templates, written by KiCad itself with footprints on both
/// sides: after import every pad KiCad flashes in its Gerbers is a pad Electura has at that
/// place, and footprints on the back come out as the library footprint they were made from.
#[test]
#[ignore]
fn kicad_template_boards_import_with_pads_where_kicad_has_them() {
    let dir = common::scratch_dir("board-templates");
    let share = common::kicad_share().unwrap();
    let files = template_boards();
    assert!(files.len() >= 10, "found only {} template boards", files.len());
    let (mut components, mut back_side, mut flashes, mut outlines, mut same_shape, mut library_matches, mut library_checked) = (0, 0, 0, 0, 0, 0, 0);
    for file in &files {
        let stem = file.file_stem().unwrap().to_str().unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        let mut project = Project::new(stem);
        let notes = import_board(&text, &mut project).unwrap_or_else(|e| panic!("{stem}: {e}"));
        let board = project.board.as_ref().unwrap();
        components += board.components.len();
        back_side += board.components.iter().filter(|c| c.side == BoardSide::Bottom).count();
        outlines += usize::from(board.outline.len() >= 3);
        if std::env::var("VERBOSE").is_ok() {
            println!("{stem}: {} components, {} tracks, {} vias, {} zones, outline of {} points\n  {}", board.components.len(), board.tracks.len(), board.vias.len(), board.zones.len(), board.outline.len(), notes.join("\n  "));
        }

        // Pads against KiCad's own plot of the same file. Free-form pads, which Electura keeps
        // as their bounding box, would differ in outline; these boards have none.
        let copy = dir.join(format!("{stem}.kicad_pcb"));
        std::fs::write(&copy, &text).unwrap();
        let (n, same) = pads_against_kicad_plot(&project, &copy, &dir.join(stem));
        flashes += n;
        same_shape += same;

        // Footprints on the back against the library they came from.
        for comp in board.components.iter().filter(|c| c.side == BoardSide::Bottom) {
            let Some((lib, name)) = comp.footprint.split('#').next().unwrap().split_once(':') else { continue };
            let Ok(lib_text) = std::fs::read_to_string(share.join("footprints").join(format!("{lib}.pretty")).join(format!("{name}.kicad_mod"))) else { continue };
            let library = import_footprint(&lib_text, lib).unwrap();
            let on_board = &project.footprints[&comp.footprint];
            library_checked += 1;
            let same = library.pads.len() == on_board.pads.len()
                && library.pads.iter().all(|a| {
                    on_board.pads.iter().any(|b| {
                        let turn = (a.rot - b.rot).rem_euclid(180.0);
                        a.number == b.number && (a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4 && (a.w - b.w).abs() < 1e-4 && (a.h - b.h).abs() < 1e-4 && a.kind == b.kind && a.side == b.side && !(1e-4..180.0 - 1e-4).contains(&turn)
                    })
                });
            assert!(same, "{stem}: {} ({}) on the back is not the library footprint when unflipped", comp.reference, comp.footprint);
            library_matches += 1;
        }
    }
    println!(
        "{} template boards: {components} components ({back_side} on the back), {outlines} with an outline; {flashes} pads KiCad flashes are where Electura has them ({same_shape} with the identical outline); {library_matches} of {library_checked} back-side footprints equal their library footprint",
        files.len()
    );
    assert!(flashes > 500 && back_side >= 10 && library_matches >= 10);
}

// ---------------------------------------------------------------------------------------------
// KiCad's own templates
// ---------------------------------------------------------------------------------------------

/// What KiCad's design rule check finds on a board: every finding with the items it names, in any
/// order, and how often. Zones are filled first.
fn findings(board: &Path) -> BTreeMap<String, usize> {
    let report = board.with_extension("findings.json");
    common::run_cli(&cli(), &["pcb", "drc", "--format", "json", "--severity-all", "--refill-zones", "-o", report.to_str().unwrap(), board.to_str().unwrap()]);
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&report).expect("read DRC report")).expect("DRC report is JSON");
    let mut out = BTreeMap::new();
    let word = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
    for v in ["violations", "unconnected_items"].iter().flat_map(|k| json[k].as_array().cloned().unwrap_or_default()) {
        let mut items: Vec<String> = v["items"].as_array().into_iter().flatten().map(|i| i["description"].as_str().unwrap_or("").to_string()).collect();
        items.sort();
        *out.entry(format!("{} {}: {} [{}]", word(&v["severity"]), word(&v["type"]), word(&v["description"]), items.join(" | "))).or_default() += 1;
    }
    out
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create folder");
    for e in std::fs::read_dir(from).expect("read folder").filter_map(|e| e.ok()) {
        let target = to.join(e.file_name());
        if e.path().is_dir() {
            copy_folder(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).expect("copy");
        }
    }
}

/// Every template project of the installed KiCad, imported and exported again: KiCad finds exactly what it found on the original.
#[test]
#[ignore]
fn template_boards_give_kicad_the_same_findings_after_a_round_trip() {
    let share = common::kicad_share().expect("KiCad is not installed (set KICAD_SHARE)");
    let dir = common::scratch_dir("template-boards");
    let mut boards: Vec<PathBuf> = Vec::new();
    for folder in std::fs::read_dir(share.join("template")).expect("read templates").filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()) {
        boards.extend(std::fs::read_dir(&folder).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "kicad_pcb")));
    }
    boards.sort();
    assert!(!boards.is_empty());
    let one = |board: &PathBuf| -> Result<usize, String> {
        let name = board.file_stem().and_then(|s| s.to_str()).unwrap().to_string();
        let (before, after) = (dir.join(&name).join("before"), dir.join(&name).join("after"));
        copy_folder(board.parent().unwrap(), &before);
        // Of the original only the libraries of the project stay beside what is exported.
        std::fs::create_dir_all(&after).unwrap();
        for e in std::fs::read_dir(board.parent().unwrap()).unwrap().filter_map(|e| e.ok()).map(|e| e.path()) {
            let file = e.file_name().unwrap();
            if e.extension().is_some_and(|x| x == "pretty") {
                copy_folder(&e, &after.join(file));
            } else if file.to_string_lossy().ends_with("-lib-table") {
                std::fs::copy(&e, after.join(file)).unwrap();
            }
        }
        let mut project = match std::fs::read_to_string(board.with_extension("kicad_sch")) {
            Ok(text) => {
                let folder = board.parent().unwrap().to_path_buf();
                electura_kicad::import_schematic(&text, &name, &move |f| std::fs::read_to_string(folder.join(f)).ok())?.project
            }
            Err(_) => Project::new(&name),
        };
        import_board(&std::fs::read_to_string(board).unwrap(), &mut project)?;
        electura_kicad::import_project_file(&std::fs::read_to_string(board.with_extension("kicad_pro")).unwrap(), &mut project)?;
        electura_kicad::import_custom_rules("", &mut project)?;
        for (file, text) in electura_kicad::export_project(&project)? {
            std::fs::write(after.join(file), text).unwrap();
        }
        let file = board.file_name().unwrap();
        let (was, is) = (findings(&before.join(file)), findings(&after.join(file)));
        let differ: Vec<String> = was.keys().chain(is.keys()).filter(|k| was.get(*k) != is.get(*k)).map(|k| format!("  {:?} -> {:?}: {k}", was.get(k), is.get(k))).collect();
        if differ.is_empty() { Ok(was.values().sum()) } else { Err(format!("{name}:\n{}", differ.join("\n"))) }
    };
    // KiCad takes seconds for each: a few at a time.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<Result<usize, String>> = std::thread::scope(|s| {
        let work = || {
            let mut done = Vec::new();
            while let Some(b) = boards.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                done.push(one(b));
            }
            done
        };
        let threads: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let failed: Vec<&String> = results.iter().filter_map(|r| r.as_ref().err()).collect();
    assert!(failed.is_empty(), "{failed:#?}");
    println!("{} template boards, {} findings: the same before and after", boards.len(), results.iter().flatten().sum::<usize>());
}

/// The rules of an exported project are the ones KiCad checks: each thing that breaks one is found,
/// with the number of the rule.
#[test]
#[ignore]
fn kicad_checks_the_exported_rules() {
    use electura_core::{DiffPair, LengthRule, NetClass};
    let dir = common::scratch_dir("board-rules");
    let mut project = Project::new("rules");
    let mut board = electura_core::Board { outline: vec![[0.0, 0.0], [60.0, 0.0], [60.0, 60.0], [0.0, 60.0]], ..Default::default() };
    let mut track = |net: &str, y: f64, to: f64, width: f64| {
        board.tracks.push(electura_core::Track { id: format!("t{}", board.tracks.len()), net: net.into(), layer: 0, width, pts: vec![[5.0, y], [to, y]], ..Default::default() });
    };
    // Apart from each other by 0.5: too near for the class, not for the others.
    track("HOT", 5.0, 30.0, 0.4);
    track("A", 5.6, 30.0, 0.2);
    track("B", 6.3, 30.0, 0.2);
    track("THIN", 10.0, 30.0, 0.1);
    track("EDGE", 0.4, 30.0, 0.2);
    track("L1", 20.0, 25.0, 0.2);
    track("L2", 22.0, 35.0, 0.2);
    track("L3", 24.0, 25.0, 0.2);
    track("L4", 26.0, 35.0, 0.2);
    let r = &mut board.rules;
    (r.clearance, r.min_track_width, r.edge_clearance) = (0.21, 0.15, 0.35);
    r.classes.insert("Power".into(), NetClass { nets: vec!["HO*".into()], clearance: Some(0.45), track_width: Some(0.4), ..Default::default() });
    r.lengths = vec![LengthRule { nets: vec!["L1".into(), "L2".into()], target: Some(30.0), tolerance: 1.0 }, LengthRule { nets: vec!["L3".into(), "L4".into()], target: None, tolerance: 2.0 }];
    // The class of the pair says nothing of clearance: that of the net's own class stays.
    r.pairs = vec![DiffPair { name: "Hot".into(), nets: ["HOT".into(), "B".into()], width: 0.2, gap: 0.3 }];
    project.board = Some(board);
    for (name, text) in electura_kicad::export_project(&project).unwrap() {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let found = findings(&dir.join("rules.kicad_pcb"));
    let of = |kind: &str| found.keys().filter(|k| k.contains(&format!(" {kind}: "))).cloned().collect::<Vec<_>>();
    let clearance = of("clearance");
    assert!(clearance.len() == 1 && clearance[0].contains("netclass 'Power' clearance 0.4500 mm; actual 0.3000 mm"), "{clearance:?}");
    assert!(of("track_width").len() == 1 && of("track_width")[0].contains("0.1500"));
    assert!(of("copper_edge_clearance").len() == 1 && of("copper_edge_clearance")[0].contains("0.3500"));
    assert!(of("length_out_of_range").len() == 1 && of("length_out_of_range")[0].contains("min length 29.0000 mm; actual 20.0000 mm"));
    assert!(of("skew_out_of_range").len() == 1 && of("skew_out_of_range")[0].contains("max skew 2.0000 mm"));
    println!("clearance of a net class, track width, distance to the edge, length and difference in length: KiCad finds each");
}

/// Teardrops as KiCad sees them: its check finds nothing wrong with the copper, before and after it
/// fills the zones, and the board it saves itself still says the same.
#[test]
#[ignore]
fn kicad_knows_the_teardrops() {
    let dir = common::scratch_dir("board-teardrops");
    for (layers, curved) in [(2, false), (4, true)] {
        let mut project = routed_project(&format!("drops{layers}"), &footprints(), layers);
        let rule = electura_core::Teardrops { curved, max_width: 1.8, ..Default::default() };
        project.board.as_mut().unwrap().rules.teardrops = Some(rule);
        let count = electura_core::teardrop::teardrops(&project, &netlist(&project)).len();
        let path = write_board(&dir, &project, &format!("drops{layers}"));
        for refill in [false, true] {
            let result = drc(&path, refill);
            println!("{layers} layers, {count} teardrops, filled again {refill}: {} unconnected, errors {:?}, warnings {:?}", result.unconnected, result.errors, result.warnings);
            assert!(count > 50 && result.errors.is_empty());
            assert_eq!(result.unconnected, usize::from(!refill));
        }
        common::run_cli(&cli(), &["pcb", "upgrade", "--force", path.to_str().unwrap()]);
        let resaved = std::fs::read_to_string(&path).unwrap();
        assert!(resaved.contains("(generator \"pcbnew\")"));
        assert_eq!(resaved.matches("(type padvia)").count(), count);
        let mut back = project.clone();
        back.board.as_mut().unwrap().rules.teardrops = None;
        let notes = import_board(&resaved, &mut back).expect("import");
        assert_eq!(back.board.as_ref().unwrap().rules.teardrops, Some(rule), "{notes:?}");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(board_difference(&project, &back, 1e-4, false), None);
    }
}
