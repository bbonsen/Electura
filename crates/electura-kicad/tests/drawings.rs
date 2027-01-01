//! Drawings on a sheet, in and out. `fixtures/drawings.kicad_sch` has one of every kind, and two
//! variants that change more than what is fitted; `fixtures/tools/gen_drawings.py` makes it.

mod common;

use electura_core::drawing::{Align, Dash, SheetDrawing, SheetFill, SheetShape};
use electura_core::sexpr::{self, Sexpr};
use electura_core::{erc, netlist::netlist, Project};
use electura_kicad::{export_schematic, import_schematic, ImportResult};
use std::collections::BTreeMap;

fn import() -> ImportResult {
    import_schematic(&common::fixture("drawings.kicad_sch"), "drawings", &|_| None).unwrap()
}

fn export(p: &Project) -> String {
    export_schematic(p).unwrap().remove(0).1
}

fn count(p: &Project) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for d in &p.sheets[0].drawings {
        let kind = match d.shape {
            SheetShape::Line { .. } => "line",
            SheetShape::Curve { .. } => "curve",
            SheetShape::Rect { .. } => "rect",
            SheetShape::Circle { .. } => "circle",
            SheetShape::Arc { .. } => "arc",
            SheetShape::Box { .. } => "box",
            SheetShape::Table(_) => "table",
            SheetShape::Picture { .. } => "picture",
        };
        *out.entry(kind).or_default() += 1;
    }
    out
}

#[test]
fn every_kind_of_drawing_comes_in() {
    let ImportResult { project: p, warnings } = import();
    let all = [("arc", 2), ("box", 4), ("circle", 1), ("curve", 1), ("line", 19), ("picture", 3), ("rect", 8), ("table", 2)];
    assert_eq!(count(&p).into_iter().collect::<Vec<_>>(), all);
    assert!(!warnings.iter().any(|w| w.contains("imported") || w.contains("left out")), "{warnings:?}");
    let sheet = &p.sheets[0];
    assert!(sheet.drawings[..3].iter().all(|d| matches!(d.shape, SheetShape::Picture { .. })), "pictures are at the back");
    assert_eq!(p.pictures.len(), 3);

    let find = |f: &dyn Fn(&SheetDrawing) -> bool| sheet.drawings.iter().find(|d| f(d)).unwrap();
    let half = find(&|d| d.dash == Dash::DashDotDot);
    assert_eq!((half.color.as_deref(), half.width), (Some("#00783c80"), Some(1.9685)));
    let SheetShape::Line { pts, closed: true } = &find(&|d| matches!(d.shape, SheetShape::Line { closed: true, .. })).shape else { panic!() };
    assert_eq!(pts.len(), 4);
    let fills: Vec<SheetFill> = sheet.drawings.iter().filter(|d| matches!(d.shape, SheetShape::Rect { .. })).map(|d| d.fill).collect();
    assert_eq!(fills, [SheetFill::None, SheetFill::Solid, SheetFill::Body, SheetFill::Solid, SheetFill::Hatch, SheetFill::HatchBack, SheetFill::HatchCross, SheetFill::None]);
    let middle = find(&|d| d.words().iter().any(|w| w.text == "In the middle"));
    assert_eq!((middle.words()[0].align, middle.words()[0].valign, middle.words()[0].bold, middle.fill_color.as_deref()), (Align::Middle, Align::Middle, true, Some("#ffffc2")));
    let SheetShape::Table(t) = &find(&|d| matches!(&d.shape, SheetShape::Table(t) if t.cols.len() == 3)).shape else { panic!() };
    assert_eq!((t.border, t.header, t.row_lines, t.col_lines, t.cells[0].span, t.cells[5].span), (true, true, true, true, [2, 1], [1, 2]));
    assert_eq!(t.inner.as_ref().unwrap().color.as_deref(), Some("#787878"));
    // 120 by 60 pixels at 150 per inch, and at 300 per inch half as large again.
    let sizes: Vec<[f64; 2]> = sheet.drawings.iter().filter_map(|d| if let SheetShape::Picture { w, h, .. } = d.shape { Some([w, h]) } else { None }).collect();
    assert_eq!(sizes, [[80.0, 40.0], [60.0, 30.0], [80.0, 40.0]]);

    let note = |text: &str| sheet.texts.iter().find(|t| t.text.starts_with(text)).unwrap();
    assert_eq!((note("Left at").size, note("Left at").align, note("Left at").valign), (6.9, Align::Start, Align::End));
    assert_eq!((note("Upward").rot, note("Bold").bold, note("Slanted").italic, note("Slanted").color.as_deref()), (270, true, true, Some("#c20000")));
    assert!(note("Another font").foreign["kicad"].concat().contains("Courier New"));
}

#[test]
fn drawings_go_out_and_come_back_the_same() {
    let p = import().project;
    let back = import_schematic(&export(&p), "drawings", &|_| None).unwrap();
    assert_eq!(back.project.sheets[0].drawings, p.sheets[0].drawings);
    assert_eq!(back.project.sheets[0].texts, p.sheets[0].texts);
    assert_eq!(back.project.pictures, p.pictures);
    assert_eq!(back.project.configurations, p.configurations);
    let file = |p: &Project| serde_json::to_string(p).unwrap();
    assert_eq!(serde_json::from_str::<Project>(&file(&p)).unwrap(), p);
}

#[test]
fn a_note_of_electura_keeps_its_looks_through_kicad() {
    let mut p = Project::new("Notes");
    p.sheets[0].texts.push(electura_core::Text { id: "t1".into(), x: 100.0, y: 100.0, text: "One line".into(), size: 5.0, ..Default::default() });
    let back = import_schematic(&export(&p), "Notes", &|_| None).unwrap().project;
    assert_eq!(back.sheets[0].texts, p.sheets[0].texts);
}

#[test]
fn drawings_mean_nothing_to_the_circuit() {
    let with = import().project;
    let mut without = with.clone();
    without.sheets[0].drawings.clear();
    without.sheets[0].texts.clear();
    without.pictures.clear();
    assert_eq!(format!("{:?}", netlist(&with)), format!("{:?}", netlist(&without)));
    assert_eq!(format!("{:?}", erc::check(&with)), format!("{:?}", erc::check(&without)));
    assert_eq!(netlist(&with).components.len(), 2);
}

#[test]
fn a_frame_at_the_edge_of_the_page_moves_nothing() {
    let mut p = import().project;
    let shape = SheetShape::Rect { x: 0.0, y: 0.0, w: 1160.0, h: 820.0, r: 0.0 };
    p.sheets[0].drawings.push(SheetDrawing::new("d99", shape.clone()));
    let back = import_schematic(&export(&p), "drawings", &|_| None).unwrap().project;
    assert_eq!(back.sheets[0].parts[0].x, p.sheets[0].parts[0].x);
    assert!(back.sheets[0].drawings.iter().any(|d| d.shape == shape));
}

#[test]
fn what_is_not_a_safe_picture_is_named_and_left_out() {
    let data = electura_core::base64::encode(b"GIF89a......");
    let text = common::fixture("drawings.kicad_sch").replacen("(image ", &format!("(image (at 1 1) (data \"{data}\")) (image (at 1 1) (data \"{data}\")) (image "), 1);
    let ImportResult { project, warnings } = import_schematic(&text, "drawings", &|_| None).unwrap();
    assert_eq!(project.pictures.len(), 3);
    assert!(warnings.contains(&"Sheet 'Main': 2 pictures left out: it is a GIF, and only PNG and JPEG are taken.".to_string()), "{warnings:?}");
}

#[test]
fn a_turned_table_comes_in_as_boxes() {
    let text = common::fixture("drawings.kicad_sch").replace("(at 132.08 83.82 0)", "(at 137.16 83.82 90)");
    let ImportResult { project, warnings } = import_schematic(&text, "drawings", &|_| None).unwrap();
    assert_eq!((count(&project)["table"], count(&project)["box"]), (1, 8));
    assert!(warnings.iter().any(|w| w.contains("one text box per cell")));
}

#[test]
fn what_else_variants_change_is_named_and_kept() {
    let ImportResult { project: p, warnings } = import();
    let note = warnings.iter().find(|w| w.contains("variants change more")).unwrap();
    // The fixture is a file of KiCad 8, in which KiCad 10 reads the mark for the parts list the other way.
    assert!(note.contains("in Export R2 has the value 22k; in Lite R2 is not in the parts list, has the value 4k7 and has the MPN RC0603-4K7."), "{note}");
    let lite = p.configurations.iter().find(|c| c.name == "Lite").unwrap();
    assert_eq!(lite.fitted.values().collect::<Vec<_>>(), [&false]);
    let kept = lite.foreign["kicad"].values().next().unwrap();
    assert_eq!(kept[0], "(in_bom no)");
    assert!(export(&p).split_whitespace().collect::<Vec<_>>().join(" ").contains("(name \"Lite\") (in_bom yes)"), "and it goes back in the words of that version");
    // Electura goes by the schematic.
    let seen = electura_core::config::resolve(&p, &lite.id).unwrap();
    assert!(netlist(&seen).components.iter().all(|c| c.value == "10k"));
}

// With KiCad itself -----------------------------------------------------------------------------

/// An item without its id, in words that do not depend on who wrote it: for KiCad a line that is
/// `default` is solid, an arc may start at either end, and numbers are compared to a micrometre.
fn plain(item: &Sexpr) -> Sexpr {
    let Sexpr::List(items) = item else {
        return match item {
            Sexpr::Atom(a) if a == "default" => Sexpr::atom("solid"),
            Sexpr::Atom(a) => a.parse::<f64>().map_or_else(|_| item.clone(), |v| Sexpr::num((v * 1000.0).round() / 1000.0 + 0.0)),
            other => other.clone(),
        };
    };
    let mut items: Vec<Sexpr> = items.iter().filter(|i| i.tag() != Some("uuid")).map(plain).collect();
    if item.tag() == Some("arc") {
        let ends: Vec<usize> = (0..items.len()).filter(|i| matches!(items[*i].tag(), Some("start" | "end"))).collect();
        let mut points: Vec<Vec<Sexpr>> = ends.iter().map(|i| items[*i].args().to_vec()).collect();
        points.sort_by_key(|p| format!("{p:?}"));
        ends.iter().zip(points).for_each(|(i, p)| items[*i] = Sexpr::tagged("end", p));
    }
    Sexpr::List(items)
}

fn drawn(file: &std::path::Path) -> Vec<String> {
    let root = sexpr::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
    let of = ["polyline", "rectangle", "circle", "arc", "bezier", "text_box", "text", "table", "image"];
    let mut out: Vec<String> = root.args().iter().filter(|i| i.tag().is_some_and(|t| of.contains(&t))).map(|i| sexpr::to_string(&plain(i))).collect();
    out.sort();
    out
}

#[test]
#[ignore = "needs KiCad 10"]
fn kicad_reads_the_same_drawings_as_before() {
    let Some(cli) = common::kicad_cli() else { return };
    let dir = common::scratch_dir("drawings");
    let (before, after) = (dir.join("before.kicad_sch"), dir.join("after.kicad_sch"));
    std::fs::write(&before, common::fixture("drawings.kicad_sch")).unwrap();
    let p = import().project;
    std::fs::write(&after, export(&p)).unwrap();
    for f in [&before, &after] {
        common::run_cli(&cli, &["sch", "upgrade", "--force", f.to_str().unwrap()]);
        common::run_cli(&cli, &["sch", "export", "pdf", "-e", "-o", f.with_extension("pdf").to_str().unwrap(), f.to_str().unwrap()]);
    }
    let (a, b) = (drawn(&before), drawn(&after));
    assert_eq!((a.len(), b.len()), (40 + p.sheets[0].texts.len(), a.len()));
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a, b);
    }
    // What the variants say as well, and the text KiCad saved comes in as the same design.
    fn variants(item: &Sexpr, out: &mut Vec<String>) {
        item.args().iter().for_each(|i| if i.tag() == Some("variant") { out.push(sexpr::to_string(i)) } else { variants(i, out) });
    }
    let [a, b] = [&before, &after].map(|f| {
        let mut out = Vec::new();
        variants(&sexpr::parse(&std::fs::read_to_string(f).unwrap()).unwrap(), &mut out);
        out
    });
    assert_eq!((a.len(), a[2].contains("(in_bom no)")), (3, true));
    assert_eq!(a, b);
    let again = import_schematic(&std::fs::read_to_string(&after).unwrap(), "drawings", &|_| None).unwrap().project;
    assert_eq!(count(&again), count(&p));
    assert_eq!(again.configurations.iter().map(|c| c.foreign["kicad"].len()).sum::<usize>(), 2);
}
