//! The example and some hard sheets on paper: what is on each page, where it is, and whether the files
//! hold together.

use electura_core::drawing::{Align, Cell, Dash, SheetDrawing, SheetFill, SheetShape, Table, Words};
use electura_core::picture::Picture;
use electura_core::{Label, LabelKind, Part, PortDir, Project, Text, Wire};
use electura_plot::{pages, pdf, svg, Color, Options, Page, Seg, Shape, PAPERS};

fn example() -> Project {
    serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap()
}

fn plot(project: &Project, options: Options) -> Vec<Page> {
    pages(project, &options).unwrap()
}

fn texts(page: &Page) -> Vec<&str> {
    page.shapes.iter().filter_map(|s| if let Shape::Text { text, .. } = s { Some(text.as_str()) } else { None }).collect()
}

/// An empty project with a note at each of these points.
fn notes(at: &[[f64; 2]]) -> Project {
    let mut p = Project::new("Notes");
    for (i, [x, y]) in at.iter().enumerate() {
        p.sheets[0].texts.push(Text { id: format!("t{i}"), x: *x, y: *y, text: format!("note {i}"), size: 6.0, ..Default::default() });
    }
    p
}

/// Everything lies within the frame, and nothing of the drawing under the title block.
fn check_place(page: &Page) {
    let frame = page.shapes.iter().position(|s| matches!(s, Shape::Path { fill: None, segs, .. } if segs[0] == Seg::Move([10.0, 10.0]))).expect("no frame");
    for s in &page.shapes[..frame] {
        let b = s.bounds();
        assert!(b[0] >= 14.99 && b[1] >= 14.99 && b[2] <= page.width - 14.99 && b[3] <= page.height - 14.99, "{s:?} is outside the frame of {}", page.title);
        assert!(b[2] < page.width - 120.0 || b[3] < page.height - 38.0, "{s:?} is under the title block of {}", page.title);
    }
}

#[test]
fn every_use_of_a_sheet_is_a_page_with_its_own_references() {
    let all = plot(&example(), Options::default());
    let about: Vec<_> = all.iter().map(|p| (p.path.as_str(), p.title.as_str(), p.number, p.count, p.paper)).collect();
    assert_eq!(about, [("/", "Main", 1, 3, "A4"), ("/blkA", "Main / LED A", 2, 3, "A4"), ("/blkB", "Main / LED B", 3, 3, "A4")]);
    for page in &all {
        check_place(page);
        assert_eq!(page.scale, 2.0);
    }
    assert!(["R1", "NE555", "TRIG", "OUT", "LED A", "Indicator", "Blinky", "1 of 3"].iter().all(|t| texts(&all[0]).contains(t)));
    assert!(texts(&all[1]).contains(&"R3") && !texts(&all[1]).contains(&"R4"));
    assert!(texts(&all[2]).contains(&"R4") && !texts(&all[2]).contains(&"R3"));
    // One sheet keeps its number.
    let one = plot(&example(), Options { sheet: Some("/blkB".into()), ..Default::default() });
    assert_eq!((one.len(), &one[0]), (1, &all[2]));
    assert_eq!(pages(&example(), &Options { sheet: Some("/x".into()), ..Default::default() }).unwrap_err(), "there is no sheet '/x'");
}

#[test]
fn the_paper_grows_with_the_sheet_and_a_chosen_one_shrinks_it() {
    let size = |w: f64, h: f64, paper: Option<&str>| {
        let page = plot(&notes(&[[0.0, 0.0], [w, h]]), Options { paper: paper.map(Into::into), ..Default::default() }).remove(0);
        check_place(&page);
        (page.paper, (page.scale * 100.0).round())
    };
    assert_eq!(size(10.0, 10.0, None), ("A4", 200.0));
    assert_eq!(size(700.0, 300.0, None), ("A4", 125.0));
    assert_eq!(size(1200.0, 300.0, None), ("A3", 125.0));
    assert_eq!(size(4000.0, 2000.0, None).0, "A0");
    assert_eq!(size(9000.0, 2000.0, None), ("A0", 51.0));
    assert_eq!(size(1200.0, 300.0, Some("a4")), ("A4", 86.0));
    assert_eq!(size(10.0, 10.0, Some("Letter")), ("Letter", 200.0));
    let wrong = pages(&example(), &Options { paper: Some("B5".into()), ..Default::default() }).unwrap_err();
    assert!(wrong.contains("'B5'") && wrong.contains("A4, A3"));
    // An empty sheet is a page all the same.
    assert_eq!(plot(&Project::new("New"), Options::default())[0].paper, PAPERS[0].0);
}

#[test]
fn the_title_block_tells_what_the_project_knows() {
    let mut p = example();
    let options = || Options { date: Some("2026-12-30T11:00:00+01:00".into()), ..Default::default() };
    assert!(texts(&plot(&p, options())[0]).contains(&"2026-12-30"));
    for (k, v) in [("title", "Two lamps"), ("company", "Example Works"), ("revision", "B"), ("date", "Spring")] {
        p.meta.insert(k.into(), v.into());
    }
    let page = &plot(&p, options())[0];
    assert!(["Two lamps", "Example Works", "B", "Spring", "A4, 200 %"].iter().all(|t| texts(page).contains(t)));
    assert!(!texts(page).contains(&"Blinky") && !texts(page).contains(&"2026-12-30"));
    // A long title gets smaller and then shorter, but stays in its cell.
    p.meta.insert("title".into(), "word ".repeat(60));
    let page = &plot(&p, options())[0];
    let title = page.shapes.iter().find(|s| matches!(s, Shape::Text { text, .. } if text.starts_with("word") && text.ends_with('…'))).unwrap();
    assert!(title.bounds()[2] <= page.width - 11.9);
}

#[test]
fn what_is_not_fitted_is_crossed_out() {
    let red = |p: &Page| p.shapes.iter().filter(|s| matches!(s, Shape::Path { stroke: Some((Color(0xdc, 0x26, 0x26), _)), .. })).count();
    let mut p = example();
    assert_eq!(plot(&p, Options::default()).iter().map(red).collect::<Vec<_>>(), [0, 0, 0]);
    p.sheets.iter_mut().find(|s| s.id == "ind").unwrap().parts[0].dnp = true;
    assert_eq!(plot(&p, Options::default()).iter().map(red).collect::<Vec<_>>(), [0, 2, 2]);
}

/// The points of the outline of a label, against the point it is attached to.
fn outline(rot: i32, kind: LabelKind) -> Vec<[i64; 2]> {
    let mut p = Project::new("L");
    p.sheets[0].labels.push(Label { id: "l".into(), text: "A".into(), rot, kind, dir: PortDir::Out, ..Default::default() });
    let page = plot(&p, Options::default()).remove(0);
    let Shape::Path { segs, .. } = &page.shapes[0] else { panic!() };
    let points: Vec<[f64; 2]> = segs.iter().filter_map(|s| if let Seg::Move(p) | Seg::Line(p) = s { Some(*p) } else { None }).collect();
    // The two points of the flat end are the first and the last.
    let (a, b) = (points[0], points[points.len() - 1]);
    let at = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    points.iter().map(|p| [0, 1].map(|i| ((p[i] - at[i]) / page.scale / 0.254 * 10.0).round() as i64)).collect()
}

#[test]
fn labels_point_away_from_where_they_are_attached() {
    let tip = |rot| outline(rot, LabelKind::Port)[2];
    let long = tip(0)[0];
    assert!(long > 0);
    assert_eq!([tip(90), tip(180), tip(270)], [[0, long], [-long, 0], [0, -long]]);
}

#[test]
fn dots_where_three_connections_meet() {
    let mut p = Project::new("Dots");
    let wire = |id: &str, x1, y1, x2, y2| Wire { id: id.into(), x1, y1, x2, y2, ..Default::default() };
    // A tee in the middle of a wire, a corner, and a crossing without a connection.
    p.sheets[0].wires = vec![wire("a", 0.0, 0.0, 100.0, 0.0), wire("b", 50.0, 0.0, 50.0, 50.0), wire("c", 100.0, 0.0, 100.0, 50.0), wire("d", 20.0, -20.0, 20.0, 20.0)];
    let page = plot(&p, Options::default()).remove(0);
    let dots = page.shapes.iter().filter(|s| matches!(s, Shape::Path { fill: Some(_), stroke: None, .. })).count();
    assert_eq!(dots, 1);
}

#[test]
fn black_only_means_black_only() {
    let mut p = example();
    p.sheets[0].parts[0].dnp = true;
    for shape in plot(&p, Options { mono: true, ..Default::default() }).iter().flat_map(|p| &p.shapes) {
        let used = match shape {
            Shape::Path { fill, stroke, .. } => vec![*fill, stroke.map(|s| s.0)],
            Shape::Text { color, .. } => vec![Some(*color)],
            Shape::Picture { .. } => vec![],
        };
        assert!(used.into_iter().flatten().all(|c| c == Color::BLACK || c == Color::WHITE), "{shape:?}");
    }
}

#[test]
fn a_part_without_its_symbol_is_still_marked() {
    let mut p = Project::new("Lost");
    p.sheets[0].parts.push(Part { id: "p".into(), symbol: "gone".into(), reference: "U1".into(), unit: 1, ..Default::default() });
    assert!(texts(&plot(&p, Options::default())[0]).contains(&"?"));
}

#[test]
fn the_flag_shows_its_name_and_no_number() {
    let mut p = Project::new("Flag");
    let flag = electura_library::supplied_flag();
    p.sheets[0].parts.push(Part { id: "p".into(), symbol: flag.id.clone(), reference: "#FLG1".into(), value: "Supplied".into(), unit: 1, ..Default::default() });
    p.symbols.insert(flag.id.clone(), flag);
    let page = plot(&p, Options::default()).remove(0);
    assert!(texts(&page).contains(&"Supplied") && !texts(&page).contains(&"#FLG1"));
}

#[test]
fn svg_is_closed_and_escaped() {
    let mut p = notes(&[[0.0, 0.0]]);
    p.sheets[0].texts[0].text = "a < b & \"c\"\u{1} 漢".into();
    let text = svg::write(&plot(&p, Options::default())[0]);
    assert!(text.starts_with("<?xml") && text.ends_with("</svg>\n"));
    assert!(text.contains("width=\"297mm\" height=\"210mm\" viewBox=\"0 0 297 210\""));
    assert!(text.contains(">a &lt; b &amp; &quot;c&quot; 漢</text>"));
    assert!(!text.contains("NaN") && !text.contains("inf"));
}

/// Follow the table of a PDF: every object is where it says, and every stream as long as it says.
fn check_pdf(data: &[u8]) -> usize {
    let text: String = data.iter().map(|b| if b.is_ascii() { char::from(*b) } else { '.' }).collect();
    assert!(text.starts_with("%PDF-1.4") && text.ends_with("%%EOF\n"));
    let table: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    let mut lines = text[table..].lines();
    assert_eq!(lines.next(), Some("xref"));
    let count: usize = lines.next().unwrap().strip_prefix("0 ").unwrap().parse().unwrap();
    let entries: Vec<&str> = lines.take(count).collect();
    assert!(entries.iter().all(|e| e.len() == 19), "an entry has twenty bytes with its line end");
    for (i, e) in entries.iter().enumerate().skip(1) {
        let object = &text[e[..10].parse::<usize>().unwrap()..];
        assert!(object.starts_with(&format!("{i} 0 obj\n")), "object {i}");
        if let Some(rest) = object.split("endobj").next().unwrap().split_once("/Length ") {
            let (n, rest) = rest.1.split_once(" >>\nstream\n").unwrap();
            // A line end may stand before the word, and is no part of the stream.
            let after = &rest[n.parse::<usize>().unwrap()..];
            assert!(after.strip_prefix('\n').unwrap_or(after).starts_with("endstream"), "stream {i}");
        }
    }
    text.matches("/Type /Page ").count()
}

#[test]
fn pdf_holds_together() {
    let mut p = example();
    p.sheets[0].texts[0].text = "10 kΩ (±1 %) \\ 漢".into();
    let all = plot(&p, Options::default());
    let made = pdf::write(&all, &p.name, Some("2026-12-30T11:00:00+01:00"));
    assert_eq!(check_pdf(&made.data), 3);
    assert_eq!(made.missing.into_iter().collect::<String>(), "漢");
    let text = String::from_utf8_lossy(&made.data).into_owned();
    // Brackets are escaped, a letter from Symbol changes the font and back, others go by number.
    assert!(text.contains("(10 k) Tj\n/F3 ") && text.contains("(W) Tj\n/F1 ") && text.contains("( \\(\\2611 %\\) \\\\ ?) Tj"));
    assert!(text.contains("/CreationDate (D:20261230)"));
    assert!(text.contains("<FEFF004D00610069006E0020002F0020004C0045004400200041>"), "the bookmark 'Main / LED A'");
    assert!(!text.contains("NaN") && !text.contains("inf"));
    assert_eq!(made.data, pdf::write(&all, &p.name, Some("2026-12-30T11:00:00+01:00")).data);
    // Something that is no date is left out rather than written wrong.
    assert!(!String::from_utf8_lossy(&pdf::write(&all, "x", Some("last (week)")).data).contains("/CreationDate"));
    assert_eq!(check_pdf(&pdf::write(&[], "none", None).data), 0);
}

/// A picture of two dots, grey and nearly transparent, with or without transparency.
fn dots(clear: bool) -> Vec<u8> {
    let chunk = |name: &[u8; 4], data: &[u8]| [&(data.len() as u32).to_be_bytes()[..], name, data, &[0; 4]].concat();
    let raw: &[u8] = if clear { &[0, 9, 255, 90, 10] } else { &[0, 9, 90] };
    let n = raw.len() as u16;
    let packed = [&[0x78, 1, 1][..], &n.to_le_bytes(), &(!n).to_le_bytes(), raw, &[0; 4]].concat();
    [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 1, 8, if clear { 4 } else { 0 }, 0, 0, 0]), chunk(b"IDAT", &packed), chunk(b"IEND", b"")].concat()
}

/// A sheet with every kind of drawing.
fn drawn() -> Project {
    let mut p = Project::new("Drawn");
    let mut keys = Vec::new();
    for clear in [true, false] {
        let (key, picture, _) = Picture::new(&dots(clear)).unwrap();
        p.pictures.insert(key.clone(), picture);
        keys.push(key);
    }
    let words = |text: &str| Words { text: text.into(), size: 5.0, ..Default::default() };
    let shapes = vec![
        SheetShape::Line { pts: vec![[0.0, 0.0], [50.0, 0.0], [50.0, 30.0]], closed: false },
        SheetShape::Curve { pts: [[0.0, 0.0], [10.0, 0.0], [20.0, 20.0], [30.0, 20.0]] },
        SheetShape::Rect { x: 0.0, y: 50.0, w: 60.0, h: 40.0, r: 5.0 },
        SheetShape::Circle { cx: 90.0, cy: 20.0, r: 15.0 },
        SheetShape::Arc { cx: 130.0, cy: 20.0, r: 15.0, a1: 0.0, a2: 90.0 },
        SheetShape::Box { x: 70.0, y: 50.0, w: 60.0, h: 40.0, words: Words { align: Align::End, italic: true, bold: true, ..words("In a box") } },
        SheetShape::Table(Table { x: 150.0, y: 50.0, cols: vec![30.0, 30.0], rows: vec![12.0], cells: vec![Cell { words: words("left"), ..Default::default() }, Cell { words: words("right"), fill: SheetFill::Solid, fill_color: Some("#00ff00".into()), ..Default::default() }], border: true, header: true, row_lines: true, col_lines: true, inner: None }),
        SheetShape::Picture { x: 0.0, y: 110.0, w: 40.0, h: 20.0, picture: keys[0].clone() },
        SheetShape::Picture { x: 50.0, y: 110.0, w: 40.0, h: 20.0, picture: keys[1].clone() },
        SheetShape::Picture { x: 100.0, y: 110.0, w: 40.0, h: 20.0, picture: "gone".into() },
    ];
    p.sheets[0].drawings = shapes.into_iter().enumerate().map(|(i, s)| SheetDrawing::new(&format!("d{i}"), s)).collect();
    let d = &mut p.sheets[0].drawings;
    (d[0].dash, d[0].color) = (Dash::Dash, Some("#ff0000".into()));
    d[2].fill = SheetFill::HatchCross;
    (d[3].fill, d[3].fill_color) = (SheetFill::Solid, Some("#0000ff80".into()));
    p
}

#[test]
fn drawings_are_on_the_page_behind_the_circuit() {
    let mut p = drawn();
    p.sheets[0].wires = vec![Wire { id: "w1".into(), x1: 0.0, y1: 0.0, x2: 100.0, y2: 0.0, bus: false }];
    let page = plot(&p, Options::default()).remove(0);
    check_place(&page);
    let at = |test: &dyn Fn(&Shape) -> bool| page.shapes.iter().position(test).expect("is not there");
    let picture = at(&|s| matches!(s, Shape::Picture { .. }));
    let blue = at(&|s| matches!(s, Shape::Path { fill: Some(Color(r, g, 255)), .. } if r == g && *r > 100));
    let red = at(&|s| matches!(s, Shape::Path { stroke: Some((Color(255, 0, 0), _)), dash, .. } if !dash.is_empty()));
    let end = at(&|s| matches!(s, Shape::Text { text, italic: true, bold: true, .. } if text == "In a box"));
    assert!(picture < blue && blue < red && red < end, "{picture} {blue} {red} {end}");
    assert_eq!(page.shapes.iter().filter(|s| matches!(s, Shape::Picture { .. })).count(), 2);
    for text in ["left", "right", "picture missing"] {
        assert!(texts(&page).contains(&text), "{text}");
    }
    let mut bare = p.clone();
    bare.sheets[0].drawings.clear();
    assert!(page.shapes.len() > plot(&bare, Options::default())[0].shapes.len() + 12);
}

#[test]
fn drawings_as_svg() {
    let text = svg::write(&plot(&drawn(), Options::default())[0]);
    assert_eq!(text.matches("<image ").count(), 2);
    assert_eq!(text.matches("href=\"data:image/png;base64,").count(), 2);
    assert!(text.contains("stroke-dasharray=\"") && text.contains("font-style=\"italic\""));
    assert!(!text.contains("NaN") && !text.contains("<script") && !text.contains("http://www.w3.org/1999/xlink"));
}

#[test]
fn drawings_as_pdf() {
    let all = plot(&drawn(), Options::default());
    let made = pdf::write(&all, "Drawn", None);
    assert_eq!(check_pdf(&made.data), 1);
    let text = String::from_utf8_lossy(&made.data).into_owned();
    // The picture that one sees through has its transparency as a picture of its own.
    assert_eq!((text.matches("/Subtype /Image").count(), text.matches("/SMask ").count()), (3, 1));
    assert!(text.contains(" d\n") && text.contains("Oblique"));
    // The picture is on a page once however often it is shown.
    let mut twice = drawn();
    let again = twice.sheets[0].drawings[7].clone();
    twice.sheets[0].drawings.push(SheetDrawing { id: "again".into(), ..again });
    let made = pdf::write(&plot(&twice, Options::default()), "Drawn", None);
    assert_eq!(String::from_utf8_lossy(&made.data).matches("/Subtype /Image").count(), 3);
}

#[test]
fn black_only_keeps_drawings_legible() {
    for shape in plot(&drawn(), Options { mono: true, ..Default::default() }).iter().flat_map(|p| &p.shapes) {
        match shape {
            Shape::Path { fill, stroke, .. } => {
                assert!(fill.is_none_or(|c| c == Color::BLACK || c == Color::WHITE), "{shape:?}");
                assert!(stroke.is_none_or(|(c, _)| c.0 == c.1 && c.1 == c.2), "{shape:?}");
            }
            Shape::Text { color, .. } => assert_eq!(*color, Color::BLACK),
            Shape::Picture { .. } => {}
        }
    }
}

#[test]
fn a_picture_that_is_no_picture_never_gets_on_paper() {
    let mut p = drawn();
    for picture in p.pictures.values_mut() {
        picture.data = electura_core::base64::encode(b"<svg onload=\"alert(1)\"/>");
    }
    let all = plot(&p, Options::default());
    assert!(all[0].shapes.iter().all(|s| !matches!(s, Shape::Picture { .. })));
    assert_eq!(texts(&all[0]).iter().filter(|t| **t == "picture missing").count(), 3);
    assert!(!svg::write(&all[0]).contains("<image"));
}

#[test]
fn notes_keep_their_looks() {
    let mut p = notes(&[[0.0, 0.0]]);
    let plain = plot(&p, Options::default()).remove(0);
    let t = &mut p.sheets[0].texts[0];
    (t.bold, t.italic, t.color, t.align, t.rot) = (true, true, Some("#ff0000".into()), Align::Middle, 90);
    let page = plot(&p, Options::default()).remove(0);
    let note = |page: &Page| page.shapes.iter().find(|s| matches!(s, Shape::Text { text, .. } if text == "note 0")).unwrap().clone();
    assert!(matches!(note(&plain), Shape::Text { bold: false, italic: false, up: false, .. }));
    assert!(matches!(note(&page), Shape::Text { bold: true, italic: true, up: true, color: Color(255, 0, 0), .. }));
}

#[test]
fn a_pen_without_width_draws_nothing() {
    let mut p = drawn();
    p.sheets[0].drawings.truncate(1);
    let n = |p: &Project| plot(p, Options::default())[0].shapes.iter().filter(|s| matches!(s, Shape::Path { dash, .. } if !dash.is_empty())).count();
    assert_eq!(n(&p), 1);
    p.sheets[0].drawings[0].width = Some(0.0);
    assert_eq!(n(&p), 0);
}
