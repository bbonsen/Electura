//! Finding parts, nets, notes and sub-sheets across all sheets.

use electura_core::find::{find, Hit, HitKind};
use electura_core::*;

fn example() -> Project {
    serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap()
}

fn hits(p: &Project, query: &str) -> Vec<Hit> {
    find(p, query, 100).hits
}

/// What was found, as `kind text @ place`.
fn names(p: &Project, query: &str) -> Vec<String> {
    hits(p, query).iter().map(|h| format!("{:?} {} @ {}", h.kind, h.text, h.place)).collect()
}

#[test]
fn parts_by_reference_value_and_part_number() {
    let mut p = example();
    // R3 and R4 are one part of a sheet that is used twice.
    assert_eq!(names(&p, "r4"), ["Part R4 @ /LED B"]);
    let r4 = &hits(&p, "R4")[0];
    assert_eq!((r4.path.as_str(), r4.sheet.as_str(), r4.item.as_str(), r4.detail.as_str()), ("/blkB", "ind", "p39", "330"));
    assert_eq!(names(&p, "330"), ["Part R3 @ /LED A", "Part R4 @ /LED B"]);
    // The whole value first, then what only contains it.
    p.sheets[0].parts[1].value = "147k".into();
    assert_eq!(names(&p, "47k"), ["Part R2 @ /", "Part R1 @ /"]);
    p.sheets[0].parts[1].props.insert("mpn".into(), "RC0603FR-07147KL".into());
    let found = hits(&p, "07147");
    assert_eq!((found.len(), found[0].text.as_str(), found[0].detail.as_str()), (1, "R1", "147k · RC0603FR-07147KL"));
    assert_eq!(names(&p, "07147 147k").len(), 1, "every word has to match somewhere");
    assert!(names(&p, "07147 330").is_empty());
}

#[test]
fn nets_by_the_names_they_have_on_a_sheet() {
    let p = example();
    let gnd = hits(&p, "gnd");
    assert_eq!(gnd.iter().map(|h| h.path.as_str()).collect::<Vec<_>>(), ["/", "/blkA", "/blkB"], "once per sheet");
    assert!(gnd.iter().all(|h| h.kind == HitKind::Net && h.net.as_deref() == Some("GND")));
    // Inside the sub-sheets OUT goes by the name of the port.
    let out = hits(&p, "in");
    let inside: Vec<_> = out.iter().filter(|h| h.net.as_deref() == Some("OUT")).map(|h| (h.path.as_str(), h.detail.as_str())).collect();
    assert_eq!(inside.len(), 2, "{out:?}");
    assert!(inside[0].1.starts_with("here IN · "));
    // A label is where the net is shown.
    let label = p.sheets[0].labels.iter().find(|l| l.text == "OUT").unwrap();
    let hit = hits(&p, "OUT").into_iter().find(|h| h.path == "/").unwrap();
    assert_eq!((hit.x, hit.y, &hit.item), (label.x, label.y, &label.id));
    // Names Electura made up repeat a reference: they are found only when asked for.
    assert!(hits(&p, "R1").iter().all(|h| h.kind != HitKind::Net));
    assert!(hits(&p, "net-").iter().all(|h| h.text.starts_with("Net-(")) && !hits(&p, "net-").is_empty());
}

#[test]
fn notes_sheets_buses_and_flags() {
    let mut p = example();
    assert_eq!(names(&p, "ASTABLE")[0].split(' ').next(), Some("Note"));
    assert_eq!(names(&p, "led b"), ["Sheet LED B @ /"]);
    assert!(names(&p, "indicator").contains(&"Sheet LED A @ /".to_string()), "also by the name of the sheet");
    p.sheets[0].labels.push(Label { id: "l900".into(), text: "D[0..7]".into(), ..Default::default() });
    p.sheets[0].texts.push(Text { id: "t900".into(), text: "First line\n  Second about D[0..7]".into(), size: 5.0, ..Default::default() });
    assert_eq!(names(&p, "d[0..7]"), ["Net D[0..7] @ /", "Note Second about D[0..7] @ /"]);
}

#[test]
fn nothing_and_too_much() {
    let p = example();
    assert_eq!(find(&p, "  ", 10).total, 0);
    assert_eq!(find(&p, "no such thing", 10).total, 0);
    let some = find(&p, "n", 2);
    assert!(some.hits.len() == 2 && some.total > 2);
}
