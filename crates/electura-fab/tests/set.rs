//! What is in a set of files, and what the check before export says.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{example, header, routed_example};
use electura_core::netlist::{netlist, Severity};
use electura_core::pour::{pour, Area, PouredZone};
use electura_core::{CopperLayer, Drawing, Graphic, Project, Via};
use electura_fab::plot::{plot, LayerKind};
use electura_fab::preset::{find, presets, DrillFormat};
use electura_fab::read::read;
use electura_fab::set::{apply_rules, file_name, write, Set};
use electura_fab::{check, drill, gerber, zip};

fn set(project: &Project, preset: &str) -> Set {
    let layers = project.board.as_ref().unwrap().stackup.copper.len();
    let (preset, service) = find(preset, layers).unwrap();
    write(project, preset, service, "blinky", Some("2026-12-30T12:00:00+01:00")).unwrap()
}

fn text(set: &Set, kind: &str) -> String {
    String::from_utf8(set.uploads.iter().find(|u| u.kind == kind).unwrap().data.clone()).unwrap()
}

fn codes(set: &Set) -> BTreeSet<&str> {
    set.report.issues.iter().map(|i| i.code.as_str()).collect()
}

/// The routed example, with four layers and a via that ends on the second one.
fn four_layers() -> Project {
    let mut p = routed_example();
    let b = p.board.as_mut().unwrap();
    for (i, name) in ["In1.Cu", "In2.Cu"].iter().enumerate() {
        b.stackup.copper.insert(i + 1, CopperLayer { name: name.to_string(), ..b.stackup.copper[0].clone() });
    }
    b.tracks.iter_mut().filter(|t| t.layer == 1).for_each(|t| t.layer = 3);
    b.vias.iter_mut().for_each(|v| v.to = 3);
    b.zones.iter_mut().for_each(|z| z.layer = 3);
    b.vias.push(Via { id: "blind".into(), net: "GND".into(), x: 48.0, y: 20.0, diameter: 0.6, drill: 0.3, from: 0, to: 1, ..Default::default() });
    p
}

#[test]
fn every_archive_reads_back() {
    for project in [routed_example(), four_layers()] {
        let layers = project.board.as_ref().unwrap().stackup.copper.len();
        for preset in presets() {
            let set = set(&project, &preset.id);
            let archive = set.uploads.iter().find(|u| u.kind == "board").unwrap();
            assert_eq!(archive.name, format!("blinky-{}.zip", preset.id));
            let files = zip::read(&archive.data).unwrap();
            let names: BTreeSet<&str> = files.iter().map(|f| f.0.as_str()).collect();
            assert_eq!(names.len(), files.len(), "{}: a name is there twice", preset.id);
            assert!(names.iter().all(|n| n.starts_with("blinky") && !n.contains('/')), "{names:?}");
            let mut functions = BTreeSet::new();
            for (name, data) in &files {
                let text = std::str::from_utf8(data).unwrap();
                assert!(text.is_ascii(), "{name}");
                if name.ends_with("gbrjob") {
                    let job: serde_json::Value = serde_json::from_str(text).unwrap();
                    for f in job["FilesAttributes"].as_array().unwrap() {
                        assert!(names.contains(f["Path"].as_str().unwrap()), "{f}");
                    }
                    assert_eq!(job["GeneralSpecs"]["LayerNumber"], layers);
                } else if !name.ends_with("d356") {
                    let image = read(text).unwrap_or_else(|e| panic!("{name}: {e}"));
                    assert!(image.notes.is_empty(), "{name}: {:?}", image.notes);
                    assert!(functions.insert(image.attributes["FileFunction"].join(",")), "{name}: a second file for the same");
                }
            }
            for i in 1..=layers {
                assert!(functions.iter().any(|f| f.starts_with(&format!("Copper,L{i},"))), "{}: copper {i} of {functions:?}", preset.id);
            }
            assert!(functions.contains("Profile,NP") && functions.contains(&format!("Plated,1,{layers},PTH")), "{functions:?}");
            assert_eq!(functions.contains("Plated,1,2,Blind"), layers == 4, "{functions:?}");
        }
    }
}

#[test]
fn files_carry_the_names_the_house_knows() {
    let names = |preset| -> Vec<String> {
        let set = set(&four_layers(), preset);
        zip::read(&set.uploads[0].data).unwrap().into_iter().map(|f| f.0).collect()
    };
    let jlc = names("jlcpcb");
    for ext in ["GTL", "G1", "G2", "GBL", "GTS", "GBS", "GTO", "GBO", "GKO"] {
        assert!(jlc.contains(&format!("blinky.{ext}")), "{ext} of {jlc:?}");
    }
    assert!(jlc.contains(&"blinky-PTH.drl".into()) && jlc.contains(&"blinky-PTH-L1-L2.drl".into()), "{jlc:?}");
    assert!(names("eurocircuits").contains(&"blinky-job.gbrjob".into()));
    assert!(names("generic").contains(&"blinky.d356".into()));
    assert_eq!(file_name(" Mötor / v2.1 "), "M_tor___v2.1");
    assert_eq!(file_name("../.."), "board");
}

#[test]
fn lists_have_the_columns_of_the_house() {
    let project = routed_example();
    let jlc = set(&project, "jlcpcb");
    assert!(text(&jlc, "bom").starts_with("Comment,Designator,Footprint,LCSC Part #"), "{}", text(&jlc, "bom"));
    let placed = text(&jlc, "placement");
    assert!(placed.starts_with("Designator,Mid X,Mid Y,Layer,Rotation"), "{placed}");
    assert!(placed.contains(",Top,") && placed.contains(",Bottom,"));
    assert!(!placed.contains(",-0"), "{placed}");

    let pcbway = set(&project, "pcbway");
    let sides: Vec<&str> = pcbway.uploads.iter().filter(|u| u.kind == "placement").map(|u| u.name.as_str()).collect();
    assert!(sides.contains(&"blinky-placement-top.csv"), "{sides:?}");
    assert!(text(&pcbway, "placement").lines().skip(1).all(|l| l.split(',').any(|f| f == "T")));
    assert!(pcbway.report.notes.iter().any(|n| n.contains("Through-hole")), "what is left out is said: {:?}", pcbway.report.notes);
    // PCBWay reads plain RS-274X: attributes are comments there.
    let files = zip::read(&pcbway.uploads[0].data).unwrap();
    let top = String::from_utf8(files.iter().find(|f| f.0.ends_with("GTL")).unwrap().1.clone()).unwrap();
    assert!(top.contains("G04 #@! TF.FileFunction,Copper,L1,Top*") && !top.contains("%TF"), "{}", &top[..400]);
}

#[test]
fn parts_that_are_not_fitted_are_left_out() {
    let mut project = routed_example();
    let first = netlist(&project).components.iter().find(|c| c.reference == "R1").unwrap().clone();
    let source = project.board.as_ref().unwrap().components.iter().find(|c| c.reference == "R1").unwrap().source.clone();
    project.fitting = BTreeMap::from([(source, false)]);
    let set = set(&project, "jlcpcb");
    assert!(!first.dnp);
    for kind in ["bom", "placement"] {
        assert!(!text(&set, kind).split([',', '\n', '"']).any(|f| f == "R1"), "{}", text(&set, kind));
    }
    assert!(set.report.notes.iter().any(|n| n.contains("Not fitted") && n.contains("R1")), "{:?}", set.report.notes);
}

#[test]
fn a_finished_board_has_no_errors_and_an_unfinished_one_has() {
    let mut project = routed_example();
    let good = set(&project, "jlcpcb");
    assert_eq!(good.report.errors, 0, "{:#?}", good.report.issues);

    project.board.as_mut().unwrap().tracks.pop();
    let open = set(&project, "jlcpcb");
    assert!(codes(&open).contains("open-connections"), "{:?}", codes(&open));
    assert_eq!(open.report.issues[0].severity, Severity::Error, "errors come first");
    assert!(!open.uploads.is_empty(), "the files are there to look at all the same");

    let mut bare = example();
    electura_core::board::sync(&mut bare, &electura_footprints::generate);
    bare.board.as_mut().unwrap().outline.clear();
    assert!(codes(&set(&bare, "generic")).contains("no-outline"));
    bare.board = None;
    let (preset, service) = find("generic", 2).unwrap();
    assert!(write(&bare, preset, service, "x", None).is_err());
}

#[test]
fn copper_of_a_zone_that_covers_other_nets_is_an_error() {
    let project = routed_example();
    let list = netlist(&project);
    let around = |x: f64, y: f64, r: f64| vec![[x - r, y - r], [x + r, y - r], [x + r, y + r], [x - r, y + r]];
    let (preset, service) = find("jlcpcb", 2).unwrap();
    let judge = |pours: &[PouredZone]| check::check(&project, &list, &plot(&project, &list, pours, preset).unwrap(), pours, preset, service);

    // As it is poured it keeps clear of everything.
    let mut poured: Vec<PouredZone> = pour(&project);
    assert!(!poured[0].areas.is_empty() && poured[0].areas.iter().any(|a| !a.holes.is_empty()), "the plane goes around other nets");
    let report = judge(&poured);
    assert!(!report.issues.iter().any(|i| i.code.starts_with("zone-")), "{:#?}", report.issues);

    // Solid copper over the whole outline does not.
    poured[0].areas = vec![Area { outline: project.board.as_ref().unwrap().zones[0].outline.clone(), holes: vec![] }];
    let report = judge(&poured);
    let issue = report.issues.iter().find(|i| i.code == "zone-short").expect("a short is found");
    assert!(issue.message.contains("would short them") && issue.severity == Severity::Error);

    // Holes that lie apart come out as holes: the area in the file is the area of the copper.
    poured[0].areas = vec![Area { outline: around(20.0, 15.0, 10.0), holes: vec![around(15.0, 10.0, 1.0), around(25.0, 10.0, 2.0), around(20.0, 20.0, 3.0)] }];
    let sheet = plot(&project, &list, &poured, preset).unwrap();
    let mut layer = sheet.layers.iter().find(|l| l.kind == LayerKind::Copper(1)).unwrap().clone();
    layer.objects.retain(|o| matches!(o.draw, electura_fab::plot::Draw::Area(_)));
    let image = read(&gerber::write(&layer, &header(&sheet, 2))).unwrap();
    let electura_fab::read::Form::Area { pts } = &image.items[0].form else { panic!("an area") };
    let twice: f64 = (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum();
    assert!((twice.abs() / 2.0 - (400.0 - 4.0 - 16.0 - 36.0)).abs() < 1e-6, "{}", twice / 2.0);
}

#[test]
fn text_on_the_board_is_printed_as_the_check_measures_it() {
    let mut project = routed_example();
    let shape = Graphic::Text { x: 20.0, y: 10.0, text: "HEH".into(), size: 2.0, anchor: "start".into(), unit: 0 };
    project.board.as_mut().unwrap().drawings = vec![Drawing { id: "d1".into(), layer: "silk-bottom".into(), width: None, shape }];
    let (preset, _) = find("generic", 2).unwrap();
    let with = plot(&project, &netlist(&project), &[], preset).unwrap();
    let silk = with.layers.iter().find(|l| l.kind == LayerKind::Silk(electura_fab::plot::Side::Bottom)).unwrap();
    let lines: Vec<(&Vec<[f64; 2]>, f64)> = silk
        .objects
        .iter()
        .filter_map(|o| if let electura_fab::plot::Draw::Line { pts, width } = &o.draw { Some((pts, *width)) } else { None })
        .filter(|(_, w)| (w - 0.3).abs() < 1e-9)
        .collect();
    let b = electura_core::geom::points_box(&lines.iter().flat_map(|l| l.0.clone()).collect::<Vec<_>>());
    // Capitals 2 mm high around the middle, strokes of 15 %, and on the back it runs to the left.
    assert!((b[1] - 9.0).abs() < 1e-9 && (b[3] - 11.0).abs() < 1e-9 && (b[2] - 20.0).abs() < 1e-9 && b[0] > 20.0 - 3.0 * 2.0 * 0.94 && b[0] < 15.0, "{b:?}");
}

#[test]
fn what_the_house_cannot_make_is_found() {
    let mut project = routed_example();
    let b = project.board.as_mut().unwrap();
    b.rules.min_track_width = 0.05;
    b.tracks[0].width = 0.08;
    b.vias[0].drill = 0.1;
    let found = set(&project, "jlcpcb");
    let limits: Vec<&str> = found.report.issues.iter().filter(|i| i.code == "house-limit").map(|i| i.message.as_str()).collect();
    assert!(limits.iter().any(|m| m.contains("0.080 mm")) && limits.iter().any(|m| m.contains("0.100 mm")), "{limits:?}");
    let euro = set(&routed_example(), "eurocircuits");
    assert!(euro.report.issues.iter().any(|i| i.message.contains("below the 0.175 mm")), "limits are not rounded: {:?}", euro.report.issues);
    assert!(!codes(&set(&project, "generic")).contains("house-limit"), "the general set knows no limits");
    assert!(codes(&set(&four_layers(), "jlcpcb")).contains("house-vias"), "no blind vias there");
    assert!(codes(&set(&four_layers(), "jlcpcb/standard")).contains("house-layers"));
}

#[test]
fn parts_without_an_order_number_are_named() {
    let mut project = routed_example();
    for p in project.sheets.iter_mut().flat_map(|s| s.parts.iter_mut()) {
        p.props.insert("lcsc".into(), "C1234".into());
    }
    assert!(!codes(&set(&project, "jlcpcb")).contains("no-order-number"));
    assert!(codes(&set(&project, "pcbway")).contains("no-order-number"), "PCBWay goes by another number");
    for p in project.sheets.iter_mut().flat_map(|s| s.parts.iter_mut()) {
        p.props.insert("lcsc".into(), if p.reference == "R1" { "" } else { "1234" }.into());
    }
    let set = set(&project, "jlcpcb");
    let issue = |code: &str| set.report.issues.iter().find(|i| i.code == code).unwrap();
    assert!(issue("no-order-number").message.contains("R1") && issue("no-order-number").severity == Severity::Warning);
    assert!(issue("odd-order-number").message.contains("(1234)"));
}

#[test]
fn rules_of_a_service_go_into_the_board() {
    let mut project = routed_example();
    project.board.as_mut().unwrap().rules.clearance = 0.05;
    let (_, service) = find("jlcpcb", 2).unwrap();
    let changes = apply_rules(&mut project, service).unwrap();
    let rules = &project.board.as_ref().unwrap().rules;
    assert_eq!((rules.clearance, rules.min_track_width, rules.min_drill), (0.1, 0.1, 0.15));
    assert!(changes.iter().any(|c| c.contains("Clearance") && c.contains("0.05")), "{changes:?}");
    assert!(apply_rules(&mut project, service).unwrap().is_empty(), "a second time there is nothing left to change");
    // The tool for cut-outs comes with them.
    assert_eq!(rules_cutter(&project), None, "1 mm is what holds already");
    let changes = apply_rules(&mut project, find("pcbway", 2).unwrap().1).unwrap();
    assert!(changes.iter().any(|c| c == "Milling tool for cut-outs: 1 → 0.8 mm"), "{changes:?}");
    assert_eq!(rules_cutter(&project), Some(0.8));
}

fn rules_cutter(p: &Project) -> Option<f64> {
    p.board.as_ref().unwrap().rules.cutter
}

/// A cut-out that suits a fine tool, at a service that mills with a larger one.
#[test]
fn corners_too_sharp_for_the_tool_of_the_service_are_found() {
    use electura_core::shape::{Drawn, Edit};
    let mut project = routed_example();
    let b = project.board.as_mut().unwrap();
    b.rules.cutter = Some(0.5);
    let o = electura_core::shape::bounds(b);
    let mut ring = Drawn { pts: vec![[o[0] + 1.0, o[1] + 1.0], [o[0] + 4.0, o[1] + 1.0], [o[0] + 4.0, o[1] + 4.0], [o[0] + 1.0, o[1] + 4.0]], ..Default::default() };
    ring.edit(&Edit::Fillet { corners: None, radius: Some(0.25), to: None, step: None }).unwrap();
    b.add_cutout(ring);
    let found = |name: &str, p: &Project| set(p, name).report.issues.iter().any(|i| i.code == "house-limit" && i.message.contains("milling tool"));
    assert!(found("pcbway", &project) && !found("eurocircuits", &project));
}

#[test]
fn the_same_board_gives_the_same_files() {
    let project = routed_example();
    assert_eq!(set(&project, "eurocircuits"), set(&project, "eurocircuits"));
}

#[test]
fn holes_go_to_the_file_of_their_kind() {
    let project = four_layers();
    let sheet = plot(&project, &netlist(&project), &[], &presets()[0]).unwrap();
    let files = drill::files(&sheet.holes);
    assert_eq!(files.iter().map(|f| f.holes.len()).sum::<usize>(), sheet.holes.len());
    for f in &files {
        for format in [DrillFormat::Excellon, DrillFormat::Xnc] {
            assert_eq!(read(&drill::write(f, &header(&sheet, 4), format)).unwrap().items.len(), f.holes.len());
        }
    }
}

/// A track with an arc is a true arc in the Gerber file, and lies where it should.
#[test]
fn arcs_of_tracks_are_true_arcs() {
    let mut p = routed_example();
    let b = p.board.as_mut().unwrap();
    b.zones.clear();
    b.tracks = vec![electura_core::Track { id: "t1".into(), net: "GND".into(), width: 0.3, pts: vec![[20.0, 10.0], [30.0, 20.0]], arcs: vec![electura_core::ArcSide { at: 0, angle: 90.0 }], ..Default::default() }];
    let plot = plot(&p, &netlist(&p), &[], find("jlcpcb", 2).unwrap().0).unwrap();
    let layer = plot.layers.iter().find(|l| l.kind == LayerKind::Copper(0)).unwrap();
    let text = gerber::write(layer, &header(&plot, 2));
    assert_eq!(text.matches("G02*").count() + text.matches("G03*").count(), 1);
    let image = read(&text).unwrap();
    let on: Vec<[f64; 2]> = image.items.iter().filter_map(|i| if let electura_fab::read::Form::Line { a, b, r } = i.form { ((r - 0.15).abs() < 1e-6).then_some([a, b]) } else { None }).flatten().collect();
    assert!(on.len() > 20);
    // The circle has its centre below the one end and beside the other.
    let c = [on[0][0], on[on.len() - 1][1]];
    assert!(on.iter().all(|q| ((q[0] - c[0]).hypot(q[1] - c[1]) - 10.0).abs() < 0.001), "{on:?}");
}

#[test]
fn teardrops_are_copper() {
    let mut p = routed_example();
    let lit = |p: &Project| {
        let plot = plot(p, &netlist(p), &[], find("jlcpcb", 2).unwrap().0).unwrap();
        plot.layers.iter().filter(|l| matches!(l.kind, LayerKind::Copper(_))).map(|l| read(&gerber::write(l, &header(&plot, 2))).unwrap().items.len()).sum::<usize>()
    };
    let before = lit(&p);
    p.board.as_mut().unwrap().rules.teardrops = Some(Default::default());
    let count = electura_core::teardrop::teardrops(&p, &netlist(&p)).len();
    assert!(count > 0 && lit(&p) >= before + count, "{count} teardrops");
}
