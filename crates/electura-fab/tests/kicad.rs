//! Our files against KiCad's, for the same boards. The tests are `#[ignore]`d because they need a
//! local KiCad: `cargo test -p electura-fab -- --include-ignored --nocapture`.
//!
//! Both sets go through the reader, which shares no code with the writers, and are painted on a
//! grid of 0.01 mm. Copper that is on one of them and more than one step away from the other is a
//! difference.

#[path = "../../electura-kicad/tests/common/board_fixture.rs"]
#[allow(dead_code)]
mod board_fixture;
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use board_fixture::{asym3, free_form, odd, routed_project};
use common::{header, routed_example};
use electura_core::board::{bottom_layer, placed_pads};
use electura_core::netlist::netlist;
use electura_core::pour::{pour, Area, PouredZone};
use electura_core::Project;
use electura_fab::plot::{plot, LayerKind, Plot};
use electura_fab::preset::{presets, DrillFormat};
use electura_fab::read::{read, Form, Image, Item};
use electura_fab::{drill, gerber, place};
use electura_kicad::export_board;

fn kicad(args: &[&str]) {
    let cli = std::env::var("KICAD_CLI").unwrap_or("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into());
    let out = Command::new(cli).args(args).output().expect("kicad-cli not found (set KICAD_CLI)");
    assert!(out.status.success(), "kicad-cli {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("electura-fab-{}", std::process::id())).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---------------------------------------------------------------------------------------------
// Painting

const STEP: f64 = 0.01;

/// A grid of cells, 64 to a word.
struct Canvas {
    x: f64,
    y: f64,
    w: usize,
    h: usize,
    /// Words per row.
    row: usize,
    on: Vec<u64>,
}

impl Canvas {
    fn new(b: [f64; 4]) -> Canvas {
        let (x, y) = (b[0] - 0.1, b[1] - 0.1);
        let (w, h) = (((b[2] - x + 0.1) / STEP) as usize, ((b[3] - y + 0.1) / STEP) as usize);
        let row = w / 64 + 1;
        Canvas { x, y, w, h, row, on: vec![0; row * h] }
    }

    fn span(&mut self, row: usize, from: f64, to: f64, value: bool) {
        // Cells whose middle is inside.
        let cell = |x: f64| ((x - self.x) / STEP - 0.5).ceil().clamp(0.0, self.w as f64) as usize;
        let (mut a, b) = (cell(from), cell(to));
        while a < b {
            let end = b.min((a / 64 + 1) * 64);
            let bits = (u64::MAX >> (64 - (end - a))) << (a % 64);
            let word = &mut self.on[row * self.row + a / 64];
            *word = if value { *word | bits } else { *word & !bits };
            a = end;
        }
    }

    fn paint(image: &Image, b: [f64; 4], shift: [f64; 2]) -> Canvas {
        let mut c = Canvas::new(b);
        for item in &image.items {
            let form = moved(&item.form, shift);
            let (low, high) = match &form {
                Form::Dot { y, r, .. } => (y - r, y + r),
                Form::Line { a, b, r } => (a[1].min(b[1]) - r, a[1].max(b[1]) + r),
                Form::Area { pts } => pts.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p[1]), m.1.max(p[1]))),
            };
            let row = |y: f64| ((y - c.y) / STEP - 0.5).ceil().clamp(0.0, c.h as f64) as usize;
            for j in row(low)..row(high) {
                let y = c.y + (j as f64 + 0.5) * STEP;
                for (from, to) in crossings(&form, y) {
                    c.span(j, from, to, !item.clear);
                }
            }
        }
        c
    }

    /// A word of the row `y`, grown by one cell to the left and right.
    fn wide(&self, y: usize, i: usize) -> u64 {
        let row = &self.on[y * self.row..(y + 1) * self.row];
        let left = if i > 0 { row[i - 1] >> 63 } else { 0 };
        let right = row.get(i + 1).map_or(0, |w| w << 63);
        row[i] | row[i] << 1 | row[i] >> 1 | left | right
    }

    /// How many cells of `self` are not on `other`, nor next to it, and the place of the first.
    fn beyond(&self, other: &Canvas) -> (usize, Option<[f64; 2]>) {
        let (mut count, mut first) = (0, None);
        for y in 0..self.h {
            for i in 0..self.row {
                let mine = self.on[y * self.row + i];
                if mine == 0 {
                    continue;
                }
                let near = (y.saturating_sub(1)..(y + 2).min(self.h)).fold(0, |n, v| n | other.wide(v, i));
                let far = mine & !near;
                if far != 0 {
                    count += far.count_ones() as usize;
                    first = first.or(Some([self.x + (i * 64 + far.trailing_zeros() as usize) as f64 * STEP, self.y + y as f64 * STEP]));
                }
            }
        }
        (count, first)
    }

    fn area(&self) -> f64 {
        self.on.iter().map(|w| w.count_ones() as usize).sum::<usize>() as f64 * STEP * STEP
    }
}

fn moved(f: &Form, d: [f64; 2]) -> Form {
    let go = |p: &[f64; 2]| [p[0] + d[0], p[1] + d[1]];
    match f {
        Form::Dot { x, y, r } => Form::Dot { x: x + d[0], y: y + d[1], r: *r },
        Form::Line { a, b, r } => Form::Line { a: go(a), b: go(b), r: *r },
        Form::Area { pts } => Form::Area { pts: pts.iter().map(go).collect() },
    }
}

/// Where a horizontal line at `y` is inside the form.
fn crossings(f: &Form, y: f64) -> Vec<(f64, f64)> {
    let disc = |c: [f64; 2], r: f64| {
        let k = r * r - (y - c[1]).powi(2);
        (k > 0.0).then(|| (c[0] - k.sqrt(), c[0] + k.sqrt()))
    };
    match f {
        Form::Dot { x, y: cy, r } => disc([*x, *cy], *r).into_iter().collect(),
        Form::Line { a, b, r } => {
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let mut parts: Vec<(f64, f64)> = [disc(*a, *r), disc(*b, *r)].into_iter().flatten().collect();
            if l > 1e-9 {
                let n = [-(b[1] - a[1]) / l * r, (b[0] - a[0]) / l * r];
                let body = vec![[a[0] + n[0], a[1] + n[1]], [a[0] - n[0], a[1] - n[1]], [b[0] - n[0], b[1] - n[1]], [b[0] + n[0], b[1] + n[1]]];
                parts.extend(crossings(&Form::Area { pts: body }, y));
            }
            parts
        }
        Form::Area { pts } => {
            let mut xs: Vec<f64> = (0..pts.len())
                .filter_map(|i| {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    ((a[1] <= y) != (b[1] <= y)).then(|| a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
                })
                .collect();
            xs.sort_by(f64::total_cmp);
            xs.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect()
        }
    }
}

struct Difference {
    ours: f64,
    theirs: f64,
    /// Cells only we have, only they have.
    extra: usize,
    missing: usize,
    at: Option<[f64; 2]>,
}

fn difference(ours: &Image, theirs: &Image, shift: [f64; 2]) -> Difference {
    let (a, b) = (ours.bounds.unwrap_or([0.0; 4]), theirs.bounds.unwrap_or([0.0; 4]));
    let b = [b[0] + shift[0], b[1] + shift[1], b[2] + shift[0], b[3] + shift[1]];
    let all = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
    let (ours, theirs) = (Canvas::paint(ours, all, [0.0, 0.0]), Canvas::paint(theirs, all, shift));
    let ((extra, p), (missing, q)) = (ours.beyond(&theirs), theirs.beyond(&ours));
    Difference { ours: ours.area(), theirs: theirs.area(), extra, missing, at: p.or(q) }
}

// ---------------------------------------------------------------------------------------------
// The boards

/// An area as one ring: every hole, from left to right, is joined by a level cut from its leftmost
/// corner to what is next to the left of it. Made here and not taken from the crate, so that a
/// mistake there shows.
fn joined(area: &Area) -> Vec<[f64; 2]> {
    let mut ring = area.outline.clone();
    let leftmost = |h: &Vec<[f64; 2]>| (0..h.len()).min_by(|&a, &b| h[a][0].total_cmp(&h[b][0])).unwrap();
    let mut holes: Vec<&Vec<[f64; 2]>> = area.holes.iter().collect();
    holes.sort_by(|a, b| a[leftmost(a)][0].total_cmp(&b[leftmost(b)][0]));
    for hole in holes {
        let start = leftmost(hole);
        let [x, y] = hole[start];
        let (edge, at) = (0..ring.len())
            .filter_map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let cut = ((a[1] <= y) != (b[1] <= y)).then(|| a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))?;
                (cut <= x).then_some((i, cut))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("the outline is around the hole");
        let mut cut = vec![[at, y]];
        cut.extend((0..=hole.len()).map(|k| hole[(start + k) % hole.len()]));
        cut.push([at, y]);
        ring.splice(edge + 1..edge + 1, cut);
    }
    ring
}

/// KiCad only plots the fill a file has. Put the copper `pours` has into the zones, holes joined by
/// a cut the way KiCad stores them.
fn with_fill(text: &str, pours: &[PouredZone], layers: usize) -> String {
    let mut parts = text.split("(zone").map(String::from).collect::<Vec<_>>().into_iter();
    let mut out = parts.next().unwrap();
    let mut pours = pours.iter();
    for part in parts {
        // Teardrops are zones to KiCad, and come with their fill.
        let zone = if part.contains("(teardrop") { None } else { pours.next() };
        let Some(zone) = zone else {
            out += &format!("(zone{part}");
            continue;
        };
        let layer = if zone.layer == 0 { "F.Cu".into() } else if zone.layer + 1 == layers { "B.Cu".into() } else { format!("In{}.Cu", zone.layer) };
        let mut fill = String::new();
        for area in &zone.areas {
            let pts = joined(area);
            let pts: String = pts.iter().map(|p| format!("(xy {} {})", p[0], p[1])).collect();
            fill += &format!("(filled_polygon (layer \"{layer}\") (pts {pts}))");
        }
        // The node ends where its parentheses balance.
        let mut depth = 1;
        let mut quoted = false;
        let end = part
            .char_indices()
            .find(|(_, c)| {
                match c {
                    '"' => quoted = !quoted,
                    '(' if !quoted => depth += 1,
                    ')' if !quoted => depth -= 1,
                    _ => {}
                }
                depth == 0
            })
            .map(|(i, _)| i)
            .expect("a zone ends");
        out += &format!("(zone{}{fill}{}", part[..end].replacen("(fill ", "(fill yes ", 1), &part[end..]);
    }
    out
}

struct Board {
    name: &'static str,
    project: Project,
    pours: Vec<PouredZone>,
}

fn boards() -> Vec<Board> {
    let shapes = [asym3(), odd(), free_form()];
    let make = |name, project: Project| Board { name, pours: pour(&project), project };
    let mut two = make("every pad shape, 2 layers", routed_project("two", &shapes, 2));
    // Its ground plane is poured around everything on the bottom.
    let example = make("the example, 2 layers", routed_example());
    assert!(example.pours[0].areas.iter().map(|a| a.holes.len()).sum::<usize>() > 5);
    two.pours.truncate(two.project.board.as_ref().unwrap().zones.len());
    vec![two, make("every pad shape, 4 layers", routed_project("four", &shapes, 4)), example]
}

struct Files {
    dir: PathBuf,
    board: PathBuf,
    plot: Plot,
    layers: usize,
    /// KiCad counts from the corner of the page.
    shift: [f64; 2],
}

fn export(board: &Board, dir: &str) -> Files {
    let dir = folder(dir);
    let layers = bottom_layer(board.project.board.as_ref().unwrap()) + 1;
    let path = dir.join("board.kicad_pcb");
    std::fs::write(&path, with_fill(&export_board(&board.project).unwrap(), &board.pours, layers)).unwrap();
    let plot = plot(&board.project, &netlist(&board.project), &board.pours, &presets()[0]).unwrap();
    let shift = [-plot.origin[0], plot.origin[1]];
    Files { dir, board: path, plot, layers, shift }
}

fn read_file(path: &Path) -> Image {
    read(&std::fs::read_to_string(path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

// ---------------------------------------------------------------------------------------------

#[test]
#[ignore]
fn copper_is_the_same_as_in_kicads_plots() {
    let boards = boards();
    // The boards have nothing to do with each other: one thread for each.
    std::thread::scope(|s| {
        for (n, board) in boards.iter().enumerate() {
            s.spawn(move || compare_plots(board, &format!("copper{n}")));
        }
    });
}

/// Copper, solder mask and paste of one board.
fn compare_plots(board: &Board, dir: &str) {
    let files = export(board, dir);
    let out = files.dir.join("gerber");
    kicad(&["pcb", "export", "gerbers", "-o", &format!("{}/", out.display()), files.board.to_str().unwrap()]);
    let theirs: BTreeMap<String, Image> = std::fs::read_dir(&out)
        .unwrap()
        .flatten()
        .filter(|f| !f.path().to_string_lossy().ends_with("gbrjob"))
        .map(|f| read_file(&f.path()))
        .map(|i| (i.attributes["FileFunction"].join(","), i))
        .collect();
    for layer in files.plot.layers.iter().filter(|l| matches!(l.kind, LayerKind::Copper(_) | LayerKind::Mask(_) | LayerKind::Paste(_))) {
        let text = gerber::write(layer, &header(&files.plot, files.layers));
        let (function, _) = gerber::function(layer.kind, files.layers);
        let ours = read(&text).unwrap();
        let theirs = &theirs[&function];
        let d = difference(&ours, theirs, files.shift);
        println!("{:26} {function:16} {} flashes, {} lines, {} areas; {:.3} mm², KiCad {:.3} mm²; cells apart: {} + {}", board.name, ours.flashes, ours.lines, ours.areas, d.ours, d.theirs, d.extra, d.missing);
        if d.ours == 0.0 && d.theirs == 0.0 && matches!(layer.kind, LayerKind::Paste(_)) {
            continue;
        }
        assert!(d.ours > 1.0, "{function}: there is something to compare");
        assert_eq!((d.extra, d.missing), (0, 0), "{}, {function}: differs near {:?}", board.name, d.at);
        assert!((d.ours - d.theirs).abs() / d.theirs < 0.001, "{function}: the areas differ");

        // The comparison sees a single pad that is 0.03 mm away from its place: the last one
        // that is not covered by other copper, so that taking it away shows.
        let shows = |change: &dyn Fn(&mut Vec<Item>)| {
            let mut wrong = ours.clone();
            change(&mut wrong.items);
            let d = difference(&wrong, theirs, files.shift);
            d.extra + d.missing
        };
        let pad = (0..ours.items.len())
            .rev()
            .filter(|&i| !matches!(ours.items[i].form, Form::Line { .. }))
            .find(|&i| shows(&|items| drop(items.remove(i))) > 100)
            .expect("a pad that is not covered");
        assert!(shows(&|items| items[pad].form = moved(&items[pad].form, [0.03, 0.0])) > 0, "{function}: a pad out of place is not noticed");
    }
}

/// An outline with round and cut corners and arcs, and cut-outs that are round, long and square: true
/// arcs on both sides, in the same place, and an outline KiCad's check has nothing against.
#[test]
#[ignore]
fn the_shape_of_the_board_is_the_same_as_in_kicads_plot() {
    use electura_core::shape::{Drawn, Edit};
    let fillet = |corners, radius| Edit::Fillet { corners, radius: Some(radius), to: None, step: None };
    let bend = |side, angle| Edit::Arc { side, angle: Some(angle), radius: None, to: None, step: None };
    let mut outline = Drawn { pts: vec![[0.0, 0.0], [60.0, 0.0], [60.0, 20.0], [45.0, 20.0], [45.0, 40.0], [0.0, 40.0]], ..Default::default() };
    for e in [fillet(None, 3.0), Edit::Chamfer { corners: Some(vec![1]), length: Some(2.0), to: None, step: None }, bend(4, -60.0), bend(1, 180.0), fillet(Some(vec![4]), 50.0)] {
        outline.edit(&e).unwrap();
    }
    let mut square = Drawn { pts: vec![[35.0, 5.0], [45.0, 5.0], [45.0, 12.0], [35.0, 12.0]], ..Default::default() };
    square.edit(&fillet(None, 0.5)).unwrap();
    let mut project = Project::new("shape");
    let board = project.board.insert(electura_core::Board::default());
    board.set_outline(outline);
    for ring in [Drawn::circle([10.0, 10.0], 5.0), Drawn::slot([20.0, 10.0], [28.0, 14.0], 1.5), square, Drawn { pts: vec![[10.0, 25.0], [20.0, 25.0], [15.0, 32.0]], ..Default::default() }] {
        board.add_cutout(ring);
    }
    let files = export(&Board { name: "a board of every shape", project, pours: vec![] }, "shape");
    let path = files.board.to_str().unwrap();
    let out = files.dir.join("gerber");
    kicad(&["pcb", "export", "gerbers", "-l", "Edge.Cuts", "-o", &format!("{}/", out.display()), path]);
    let theirs = std::fs::read_to_string(std::fs::read_dir(&out).unwrap().flatten().map(|f| f.path()).find(|p| !p.to_string_lossy().ends_with("gbrjob")).unwrap()).unwrap();
    let layer = files.plot.layers.iter().find(|l| l.kind == LayerKind::Outline).unwrap();
    let ours = gerber::write(layer, &header(&files.plot, 2));
    let arcs = |t: &str| t.matches("G02*").count() + t.matches("G03*").count();
    assert!(arcs(&ours) > 5 && arcs(&theirs) > 5, "{} and {} times arcs", arcs(&ours), arcs(&theirs));
    // Both with a line of the same width.
    let image = |t: &str| {
        let mut i = read(t).unwrap();
        for item in &mut i.items {
            if let Form::Line { r, .. } = &mut item.form {
                *r = 0.02;
            }
        }
        i
    };
    let (ours, theirs) = (image(&ours), image(&theirs));
    let d = difference(&ours, &theirs, files.shift);
    println!("outline: {:.3} mm², KiCad {:.3} mm²; cells apart: {} + {}", d.ours, d.theirs, d.extra, d.missing);
    assert_eq!((d.extra, d.missing), (0, 0), "differs near {:?}", d.at);
    let moved_away = difference(&ours, &theirs, [files.shift[0] + 0.03, files.shift[1]]);
    assert!(moved_away.extra > 100, "an outline out of place shows");
    let report = files.dir.join("drc.txt");
    kicad(&["pcb", "drc", "-o", report.to_str().unwrap(), path]);
    let report = std::fs::read_to_string(report).unwrap();
    assert!(!report.contains("invalid_outline") && !report.contains("malformed"), "{report}");
}

/// Zones the way KiCad pours them: full of holes, slits and rounded corners.
#[test]
#[ignore]
fn a_real_pour_comes_out_as_it_went_in() {
    let board = Board { pours: vec![], ..boards().remove(0) };
    let files = export(&board, "poured");
    let path = files.board.to_str().unwrap();
    std::fs::write(&files.board, export_board(&board.project).unwrap()).unwrap();
    kicad(&["pcb", "drc", "--refill-zones", "--save-board", "-o", files.dir.join("drc.txt").to_str().unwrap(), path]);
    let text = std::fs::read_to_string(&files.board).unwrap();
    // The filled polygons of the saved board, as they stand in the file.
    let mut areas: Vec<(String, Vec<[f64; 2]>)> = Vec::new();
    for part in text.split("(filled_polygon").skip(1) {
        let layer = part.split('"').nth(1).unwrap().to_string();
        let body = &part[..part.find("\n\t\t)").unwrap_or(part.len())];
        let pts = body.split("(xy ").skip(1).map(|p| {
            let mut v = p.split([' ', ')']).filter_map(|v| v.trim().parse::<f64>().ok());
            [v.next().unwrap(), v.next().unwrap()]
        });
        areas.push((layer, pts.collect()));
    }
    let zones = &board.project.board.as_ref().unwrap().zones;
    assert!(!areas.is_empty() && areas.iter().any(|a| a.1.len() > 50), "KiCad has poured the zones");
    let pours: Vec<PouredZone> = areas
        .into_iter()
        .map(|(layer, outline)| PouredZone { zone: "z".into(), net: zones[0].net.clone(), layer: usize::from(layer != "F.Cu"), areas: vec![Area { outline, holes: vec![] }] })
        .collect();
    let plot = plot(&board.project, &netlist(&board.project), &pours, &presets()[0]).unwrap();
    let out = files.dir.join("gerber");
    kicad(&["pcb", "export", "gerbers", "-l", "F.Cu,B.Cu", "-o", &format!("{}/", out.display()), path]);
    for (kind, name) in [(LayerKind::Copper(0), "board-F_Cu.gtl"), (LayerKind::Copper(1), "board-B_Cu.gbl")] {
        let layer = plot.layers.iter().find(|l| l.kind == kind).unwrap();
        let ours = read(&gerber::write(layer, &header(&plot, 2))).unwrap();
        let d = difference(&ours, &read_file(&out.join(name)), files.shift);
        println!("{name}: copper {:.3} mm², KiCad {:.3} mm²; cells apart: {} + {}", d.ours, d.theirs, d.extra, d.missing);
        assert_eq!((d.extra, d.missing), (0, 0), "{name}: differs near {:?}", d.at);
    }
}

/// The same holes and slots in both, to a micrometre, which is what KiCad writes.
fn same_holes(ours: &Image, theirs: &Image, shift: [f64; 2], what: &str) {
    // Two ends and a diameter, a round hole with both ends in one place.
    let ends = |i: &Image, shift: [f64; 2]| -> Vec<[f64; 5]> {
        let mut all: Vec<[f64; 5]> = i.items.iter().map(|item| match moved(&item.form, shift) {
            Form::Dot { x, y, r } => [x, y, x, y, r * 2.0],
            Form::Line { a, b, r } => [a[0], a[1], b[0], b[1], r * 2.0],
            Form::Area { .. } => panic!("an area among the holes"),
        }).collect();
        all.sort_by(|a, b| a.partial_cmp(b).unwrap());
        all
    };
    let same = |a: &[f64; 5], b: &[f64; 5]| {
        let near = |n: [usize; 5]| (0..5).all(|i| (a[i] - b[n[i]]).abs() < 0.0015);
        near([0, 1, 2, 3, 4]) || near([2, 3, 0, 1, 4])
    };
    assert_eq!(ours.items.len(), theirs.items.len(), "{what}");
    let mut rest = ends(theirs, shift);
    for hole in ends(ours, [0.0, 0.0]) {
        let at = rest.iter().position(|t| same(&hole, t)).unwrap_or_else(|| panic!("{what}: {hole:?} is not in KiCad's file; left there: {rest:?}"));
        rest.swap_remove(at);
    }
}

#[test]
#[ignore]
fn holes_and_slots_are_the_same_as_in_kicads_drill_files() {
    for (n, board) in boards().iter().enumerate() {
        let files = export(board, &format!("drill{n}"));
        let out = files.dir.join("drill");
        std::fs::create_dir_all(&out).unwrap();
        kicad(&["pcb", "export", "drill", "--excellon-separate-th", "-o", &format!("{}/", out.display()), files.board.to_str().unwrap()]);
        let theirs: BTreeMap<Vec<String>, Image> =
            std::fs::read_dir(&out).unwrap().flatten().map(|f| read_file(&f.path())).filter(|i| !i.items.is_empty()).map(|i| (i.attributes["FileFunction"][..3].to_vec(), i)).collect();
        let ours = drill::files(&files.plot.holes);
        assert_eq!(ours.len(), theirs.len(), "{}: {:?}", board.name, theirs.keys());
        for file in ours {
            let function: Vec<String> = file.function(files.layers).split(',').take(3).map(String::from).collect();
            let theirs = &theirs[&function];
            for format in [DrillFormat::Excellon, DrillFormat::Xnc] {
                let ours = read(&drill::write(&file, &header(&files.plot, files.layers), format)).unwrap();
                same_holes(&ours, theirs, files.shift, &format!("{}, {function:?}", board.name));
            }
            println!("{}: {} {} holes and slots agree", board.name, theirs.items.len(), function.join(","));
        }
    }
}

/// Position, side and rotation, against KiCad's own placement file. KiCad gives the angle of a part
/// on the bottom as seen from the top, for a part that was flipped over its x axis.
#[test]
#[ignore]
fn placement_agrees_with_kicads() {
    let board = &boards()[0];
    let files = export(board, "place");
    let out = files.dir.join("pos.csv");
    kicad(&["pcb", "export", "pos", "--format", "csv", "--units", "mm", "--side", "both", "-o", out.to_str().unwrap(), files.board.to_str().unwrap()]);
    let ours = place::rows(&board.project, &netlist(&board.project), &header(&files.plot, files.layers));
    let mut compared = [0, 0];
    for line in std::fs::read_to_string(&out).unwrap().lines().skip(1) {
        let f: Vec<&str> = line.split(',').map(|v| v.trim_matches('"')).collect();
        let Some(row) = ours.iter().find(|r| r.reference == f[0]) else { continue };
        let value = |i: usize| f[i].parse::<f64>().unwrap();
        let bottom = f[6] == "bottom";
        assert_eq!(bottom, row.side == electura_core::BoardSide::Bottom, "{}", f[0]);
        let expected = if bottom { 180.0 - value(5) } else { value(5) };
        let turn = (row.rotation - expected).rem_euclid(360.0);
        assert!(turn.min(360.0 - turn) < 1e-3, "{}: {} and {expected}", f[0], row.rotation);
        if row.mounting == "SMD" {
            assert!((row.at[0] - value(3) - files.shift[0]).abs() < 1e-3 && (row.at[1] - value(4) - files.shift[1]).abs() < 1e-3, "{}: {:?}", f[0], row.at);
            compared[usize::from(bottom)] += 1;
        }
    }
    println!("{} parts on top and {} on the bottom agree", compared[0], compared[1]);
    assert!(compared[0] > 5 && compared[1] > 5);
}

/// Every pad and via of KiCad's net list for the electrical test, at the same place, on the same
/// net, with the same access.
#[test]
#[ignore]
fn the_test_net_list_agrees_with_kicads() {
    for (n, board) in boards().iter().enumerate() {
        let files = export(board, &format!("net{n}"));
        let out = files.dir.join("board.d356");
        kicad(&["pcb", "export", "ipcd356", "-o", out.to_str().unwrap(), files.board.to_str().unwrap()]);
        let b = board.project.board.as_ref().unwrap();
        let list = netlist(&board.project);
        let ours = electura_fab::netlist::write(&placed_pads(&board.project, &list), &b.vias, &header(&files.plot, files.layers));
        /// Records by component, pin, type and access: net (by who shares it), position.
        type Records = BTreeMap<(String, String), Vec<(String, i64, i64)>>;
        let records = |text: &str| -> Records {
            let mut map = Records::new();
            for l in text.lines().filter(|l| ["307", "027", "317", "327", "367"].contains(&&l[..3])) {
                let access = l[39..41].to_string();
                let int = |a: usize, b: usize| l[a..b].parse::<i64>().unwrap();
                map.entry((format!("{} {} {access}", l[20..26].trim(), l[27..31].trim()), format!("{}{}", &l[..3], l.get(74..).unwrap_or("").trim()))).or_default().push((l[3..17].trim().to_string(), int(42, 49), int(50, 57)));
            }
            map.values_mut().for_each(|v| v.sort_by_key(|r| (r.1, r.2)));
            map
        };
        let (a, k) = (records(&ours), records(&std::fs::read_to_string(&out).unwrap()));
        let left: Vec<_> = a.keys().filter(|r| !k.contains_key(r)).map(|r| ("ours", r)).chain(k.keys().filter(|r| !a.contains_key(r)).map(|r| ("KiCad's", r))).collect();
        assert!(left.is_empty(), "{}: only in one list: {left:?}", board.name);
        let units = |mm: f64| (mm / 25.4 * 1e4).round() as i64;
        // Names may be shortened differently; what counts is that they stand for the same nets.
        let mut same: BTreeMap<String, String> = BTreeMap::new();
        let mut total = 0;
        for (key, mine) in &a {
            assert_eq!(mine.len(), k[key].len(), "{key:?}");
            for (m, t) in mine.iter().zip(&k[key]) {
                let off = [m.1 - t.1 - units(files.shift[0]), m.2 - t.2 - units(files.shift[1])];
                assert!(off.iter().all(|v| v.abs() <= 2), "{key:?}: {m:?} and {t:?}");
                if m.0 != "N/C" && t.0 != "N/C" {
                    assert_eq!(same.entry(m.0.clone()).or_insert(t.0.clone()), &t.0, "{key:?}");
                }
                total += 1;
            }
        }
        println!("{}: {total} records on {} nets agree", board.name, same.len());
        assert!(total > 20);
    }
}

// ---------------------------------------------------------------------------------------------
// IPC-2581

/// An arc in place of the first corner of a track, as large as its sides allow.
fn round_first_corner(t: &mut electura_core::Track) {
    let [a, b, c, ..] = t.pts[..] else { return };
    let (one, two) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
    let (l, m) = (one[0].hypot(one[1]), two[0].hypot(two[1]));
    let angle = (one[0] * two[1] - one[1] * two[0]).atan2(one[0] * two[0] + one[1] * two[1]).to_degrees();
    if l.min(m) < 0.2 || !(5.0..=140.0).contains(&angle.abs()) {
        return;
    }
    let cut = l.min(m) * 0.45;
    t.pts.splice(1..2, [[b[0] - one[0] / l * cut, b[1] - one[1] / l * cut], [b[0] + two[0] / m * cut, b[1] + two[1] / m * cut]]);
    t.arcs = vec![electura_core::ArcSide { at: 1, angle }];
}

/// The boards above, one with an outline of arcs, cut-outs and a zone, one with round tracks and teardrops, and every configuration of
/// the example that has several.
fn boards_for_ipc2581() -> Vec<Board> {
    use electura_core::shape::{Drawn, Edit};
    let mut all = boards();
    let mut project = routed_example();
    let board = project.board.as_mut().unwrap();
    let mut outline = Drawn { pts: board.outline.clone(), ..Default::default() };
    outline.edit(&Edit::Fillet { corners: Some(vec![0, 1]), radius: Some(3.0), to: None, step: None }).unwrap();
    outline.edit(&Edit::Chamfer { corners: Some(vec![2]), length: Some(2.0), to: None, step: None }).unwrap();
    outline.edit(&Edit::Arc { side: 3, angle: Some(-40.0), radius: None, to: None, step: None }).unwrap();
    board.set_outline(outline);
    board.add_cutout(Drawn::circle([46.0, 36.0], 4.0));
    board.add_cutout(Drawn::slot([30.0, 38.5], [38.0, 38.5], 1.5));
    all.push(Board { name: "arcs, cut-outs and a zone", pours: pour(&project), project });
    let mut project = routed_example();
    let board = project.board.as_mut().unwrap();
    board.tracks.iter_mut().for_each(round_first_corner);
    assert!(board.tracks.iter().filter(|t| !t.arcs.is_empty()).count() > 5);
    board.rules.teardrops = Some(Default::default());
    assert!(electura_core::teardrop::teardrops(&project, &netlist(&project)).len() > 10);
    all.push(Board { name: "round tracks and teardrops", pours: pour(&project), project });
    let several: Project = serde_json::from_str(include_str!("../../../ui/examples/configurations.electura")).unwrap();
    for (c, name) in several.configurations.iter().zip(["configuration 1", "configuration 2", "configuration 3"]) {
        let project = electura_core::config::resolve(&several, &c.id).unwrap();
        all.push(Board { name, pours: pour(&project), project });
    }
    assert_eq!(all.len(), 8);
    all
}

#[test]
#[ignore]
fn ipc2581_is_the_same_as_kicads() {
    let boards = boards_for_ipc2581();
    let unfitted: usize = std::thread::scope(|s| {
        let all: Vec<_> = boards.iter().enumerate().map(|(n, board)| s.spawn(move || compare_ipc2581(board, &format!("ipc2581-{n}")))).collect();
        all.into_iter().map(|t| t.join().unwrap()).sum()
    });
    assert!(unfitted > 2, "parts that are not fitted are among those compared");
}

/// Copper, mask, paste, holes, outline, components and nets of one board. Returns how many parts are
/// not fitted.
fn compare_ipc2581(board: &Board, dir: &str) -> usize {
    use electura_fab::ipc2581::{self, read::Reading};
    let files = export(board, dir);
    let out = files.dir.join("board.xml");
    kicad(&["pcb", "export", "ipc2581", "--version", "C", "-o", out.to_str().unwrap(), files.board.to_str().unwrap()]);
    let ours = ipc2581::write(&board.project, &netlist(&board.project), &files.plot, &gerber::Header { date: Some("2026-12-30T12:00:00+01:00".into()), ..header(&files.plot, files.layers) }).unwrap();
    std::fs::write(files.dir.join("ours.xml"), &ours).unwrap();
    let (ours, theirs) = (ipc2581::read::read(&ours).unwrap(), ipc2581::read::read(&std::fs::read_to_string(&out).unwrap()).unwrap());
    for (name, image) in ours.layers.iter().chain(&theirs.layers) {
        assert!(image.notes.is_empty(), "{}, {name}: {:?}", board.name, image.notes);
    }
    let by_function = |r: &Reading| -> BTreeMap<String, Image> { r.layers.iter().map(|(_, i)| (i.attributes["FileFunction"].join(","), i.clone())).collect() };
    let (a, b) = (by_function(&ours), by_function(&theirs));
    // The other layers of KiCad's file have no counterpart here, and both print names in their own font.
    let compared = |f: &String| ["Copper", "Soldermask", "Paste", "Profile", "Plated", "NonPlated"].contains(&f.split(',').next().unwrap());
    let keys = |m: &BTreeMap<String, Image>| m.keys().filter(|f| compared(f)).cloned().collect::<Vec<_>>();
    assert_eq!(keys(&a), keys(&b), "{}", board.name);
    for function in keys(&a) {
        let (mut ours, mut theirs) = (a[&function].clone(), b[&function].clone());
        if function.contains("Plated") {
            same_holes(&ours, &theirs, files.shift, &format!("{}, {function}", board.name));
            println!("{:26} {function:18} {} holes and slots agree", board.name, ours.items.len());
            continue;
        }
        if function.starts_with("Profile") {
            for item in ours.items.iter_mut().chain(&mut theirs.items) {
                if let Form::Line { r, .. } = &mut item.form {
                    *r = 0.02;
                }
            }
        }
        let d = difference(&ours, &theirs, files.shift);
        println!("{:26} {function:18} {:.3} mm², KiCad {:.3} mm²; cells apart: {} + {}", board.name, d.ours, d.theirs, d.extra, d.missing);
        assert!(d.ours > 1.0, "{function}: there is something to compare");
        // Round a rectangular pad KiCad's IPC-2581 opens the mask with sharp corners, its Gerber files and
        // ours with round ones: a hair less, and nothing more.
        let corners = if function.starts_with("Soldermask") { 100 } else { 0 };
        assert!(d.extra == 0 && d.missing <= corners, "{}, {function}: {} + {} differ near {:?}", board.name, d.extra, d.missing, d.at);
        let away = difference(&ours, &theirs, [files.shift[0] + 0.03, files.shift[1]]);
        assert!(away.extra > 20, "{function}: a layer out of place shows");
    }

    // Every layer is what the Gerber file of the same board has, which is compared with KiCad's above.
    for layer in files.plot.layers.iter().filter(|l| !l.objects.is_empty() && l.kind != LayerKind::Outline) {
        let gerber = read(&gerber::write(layer, &header(&files.plot, files.layers))).unwrap();
        let d = difference(&a[&gerber.attributes["FileFunction"].join(",")], &gerber, [0.0, 0.0]);
        assert_eq!((d.extra, d.missing), (0, 0), "{}, {:?}: not as in Gerber near {:?}", board.name, layer.kind, d.at);
    }

    // Components by reference; those of ours are all in KiCad's, which has the holes of the board too.
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0] - files.shift[0]).abs() < 2e-3 && (p[1] - q[1] - files.shift[1]).abs() < 2e-3;
    let free = board.project.board.as_ref().unwrap().components.iter().filter(|c| c.free).count();
    assert!(ours.parts.len() > 5);
    assert_eq!(ours.parts.len() + free, theirs.parts.len(), "{}", board.name);
    for part in &ours.parts {
        let other = theirs.parts.iter().find(|p| p.reference == part.reference).unwrap_or_else(|| panic!("{}: KiCad has no {}", board.name, part.reference));
        let turn = (part.rotation - other.rotation).rem_euclid(360.0);
        assert!(near(part.origin, other.origin) && turn.min(360.0 - turn) < 1e-3, "{}: {part:?} and {other:?}", board.name);
        assert_eq!((part.bottom, part.fitted, &part.value), (other.bottom, other.fitted, &other.value), "{}: {}", board.name, part.reference);
        // KiCad lists holes without copper and windows in the paste as pins too, as NPTH5 and PAD3.
        assert_eq!(part.pins.len(), other.pins.iter().filter(|p| !p.0.is_empty() && !p.0.starts_with("NPTH") && !p.0.starts_with("PAD")).count(), "{}: {}", board.name, part.reference);
        for (number, at) in &part.pins {
            assert!(other.pins.iter().any(|(n, q)| n == number && near(*at, *q)), "{}: pin {number} of {} is elsewhere", board.name, part.reference);
        }
    }

    // Nets may be called differently; the same pins are together.
    let groups = |r: &Reading| -> std::collections::BTreeSet<Vec<(String, String)>> {
        r.nets.iter().filter(|(name, pins)| !name.is_empty() && pins.len() > 1).map(|(_, pins)| {
            let mut pins: Vec<_> = pins.iter().filter(|p| ours.parts.iter().any(|q| q.reference == p.0)).cloned().collect();
            pins.sort();
            pins
        }).collect()
    };
    assert_eq!(groups(&ours), groups(&theirs), "{}", board.name);
    let unfitted = ours.parts.iter().filter(|p| !p.fitted).count();
    println!("{:26} {} components, {unfitted} of them not fitted, and {} nets agree", board.name, ours.parts.len(), groups(&ours).len());
    unfitted
}
