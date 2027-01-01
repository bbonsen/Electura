//! The library of a company: from a folder, a database and a web service, and a design against it.

use std::collections::BTreeMap;

use electura_core::netlist::netlist;
use electura_core::Project;
use electura_parts::team::check::{check, take, Checked, Drawings};
use electura_parts::team::service::{self, Ask, What};
use electura_parts::team::{folder, sqlite::Database, template, Approved, Library};
use serde_json::{json, Value};

const PARTS: &[u8] = include_bytes!("team/parts.sqlite");
const WIDE: &[u8] = include_bytes!("team/wide.sqlite");
const OPEN: &[u8] = include_bytes!("team/open.sqlite");
const OPEN_WAL: &[u8] = include_bytes!("team/open.sqlite-wal");

fn texts(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect()
}

fn from_folder(files: &[(&str, &str)]) -> Result<Library, String> {
    folder::read(&texts(files), &BTreeMap::new())
}

fn from_data(files: &[(&str, &str)], data: &[(&str, &[u8])]) -> Result<Library, String> {
    folder::read(&texts(files), &data.iter().map(|(n, d)| (n.to_string(), d.to_vec())).collect())
}

fn by<'a>(l: &'a Library, number: &str) -> &'a Approved {
    l.parts.iter().find(|p| p.number == number).unwrap_or_else(|| panic!("no {number}"))
}

// ---- folder ------------------------------------------------------------------------------------------------

const TABLE: &str = "Part Number,Symbol,Footprint,Value,MPN,Status,Tolerance\n\
    EX-1,builtin:R,R_0603_1608Metric,10k,XR-10K,approved,1 %\n\
    EX-2,Own:AMP,Own:SOT,,XA-1,obsolete,\n\
    ,builtin:R,,1k,,,\n\
    ex-1,builtin:C,,,,,\n";

#[test]
fn a_folder_has_its_parts_in_a_table() {
    let l = from_folder(&[("shelf/parts.csv", TABLE), ("shelf/parts/Coils.csv", "\u{feff}IPN;Value\r\nEX-9;4,7 uH\r\n"), ("shelf/notes.csv", "a,b\n1,2"), ("shelf/deep/er/parts.csv", "number\nNO")]).unwrap();
    assert_eq!((l.name.as_str(), l.parts.len()), ("shelf", 3));
    let r = by(&l, "EX-1");
    assert_eq!((r.symbol.as_str(), r.value.as_str(), r.name.as_str(), r.approved), ("builtin:R", "10k", "10k", true));
    assert_eq!(r.for_part(), BTreeMap::from([("Tolerance", "1 %"), ("footprint", "R_0603_1608Metric"), ("mpn", "XR-10K"), ("partNumber", "EX-1")].map(|(k, v)| (k.to_string(), v.to_string()))));
    assert!(!by(&l, "EX-2").approved);
    assert_eq!((by(&l, "EX-9").category.as_str(), by(&l, "EX-9").value.as_str()), ("Coils", "4,7 uH"));
    let notes = l.notes.join("\n");
    assert!(notes.contains("parts.csv, line 4 has no number") && notes.contains("line 5 has the number EX-1 again") && notes.contains("notes.csv has no column"), "{notes}");
}

#[test]
fn a_company_may_call_its_columns_as_it_likes() {
    let l = from_folder(&[
        ("x/library.json", r#"{"name": "Example Works", "columns": {"number": "Art. nr.", "mpn": "Typ"}, "approved": ["Frei"]}"#),
        ("x/list.csv", "Art. nr.,Number,Typ,Status\n100,a,XR-1,frei\n101,b,XR-2,gesperrt\n"),
    ]).unwrap();
    assert_eq!(l.name, "Example Works");
    let p = by(&l, "100");
    assert_eq!((p.approved, p.props["mpn"].as_str(), p.props["Number"].as_str()), (true, "XR-1", "a"));
    assert!(!by(&l, "101").approved);
    let none = from_folder(&[("x/parts.csv", "number,status\n1,frei\n")]).unwrap();
    assert!(none.notes[0].contains("library.json"), "{:?}", none.notes);
}

#[test]
fn a_folder_without_parts_says_what_is_missing() {
    assert!(from_folder(&[("x/a.kicad_sym", "")]).unwrap_err().contains("parts.csv"));
    assert!(from_folder(&[("x/parts.csv", "a,b\n1,2")]).unwrap_err().contains("no column for the part number in parts.csv"));
    assert!(from_folder(&[("x/parts.csv", "number,b\n,2")]).unwrap_err().contains("line 2 has no number"));
    assert!(from_folder(&[("x/library.json", "{"), ("x/parts.csv", TABLE)]).unwrap_err().contains("library.json"));
    let long = format!("number,description\n1,{}\n", "x".repeat(1_000_000));
    assert_eq!(from_folder(&[("x/parts.csv", &long)]).unwrap().parts[0].description.len(), 2_000);
}

// ---- database -----------------------------------------------------------------------------------------------

#[test]
fn a_database_is_read_as_sqlite_wrote_it() {
    let db = Database::open(PARTS, None).unwrap();
    assert_eq!(db.tables().collect::<Vec<_>>(), ["Resistors", "Chips", "Notes", "Odd"]);
    let t = db.read("resistors").unwrap();
    assert_eq!((t.columns.len(), t.rows.len()), (9, 298));
    // What the script wrote, worked out again.
    for row in &t.rows {
        let i: i64 = row[1].trim_end_matches('R').parse().unwrap();
        let status = if i == 300 { "Obsolete" } else { "Active" };
        assert_eq!(row[..], [format!("EX-R-{i:04}"), format!("{i}R"), "Device:R;Device:R_US".into(), "Resistor_SMD:R_0603_1608Metric".into(), "Made up. ".repeat(if i == 7 { 200 } else { 1 }), format!("XR-{i}"), (i as f64 / 4.0).to_string(), (-i * 1000).to_string(), status.into()]);
    }
    let chips = db.read("Chips").unwrap();
    assert_eq!((chips.columns.join(","), chips.rows[0].join(",")), ("id,Number,Name,Symbol,Footprint".into(), "41,EX-U-1,Amplifier µA,Own:AMP,Own:SOT".into()));
    assert!(db.read("Seen").unwrap_err().contains("view") && db.read("Odd").unwrap_err().contains("ROWID") && db.read("None").is_err());
    assert_eq!(Database::open(WIDE, None).unwrap().read("parts").unwrap().rows, [["7", "4,7 kΩ"]]);
}

#[test]
fn changes_beside_an_open_database_count() {
    let rows = |wal| Database::open(OPEN, wal).unwrap().read("parts").unwrap().rows;
    assert_eq!(rows(None), [["A", "old"]]);
    assert_eq!(rows(Some(OPEN_WAL)), [["A", "new"], ["B", "later"]]);
    // A change that was being written is as if it were not there.
    assert_eq!(rows(Some(&OPEN_WAL[..OPEN_WAL.len() - 100])), [["A", "new"]]);
    let mut wrong = OPEN_WAL.to_vec();
    wrong[40] ^= 1;
    assert_eq!(rows(Some(&wrong)), [["A", "old"]]);
}

#[test]
fn a_damaged_database_gives_an_error_and_no_harm() {
    assert!(Database::open(b"hello", None).is_err());
    let read_all = |data: &[u8], wal: Option<&[u8]>| {
        if let Ok(db) = Database::open(data, wal) {
            let names: Vec<String> = db.tables().map(String::from).collect();
            names.iter().for_each(|n| drop(db.read(n)));
        }
    };
    for cut in (0..PARTS.len()).step_by(997) {
        read_all(&PARTS[..cut], None);
    }
    // Always the same numbers, so that a failure can be repeated.
    let mut dice = 1u64;
    let mut roll = |n: usize| { dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (dice >> 33) as usize % n };
    for round in 0..3_000 {
        let (mut data, mut wal) = (if round % 2 == 0 { PARTS.to_vec() } else { OPEN.to_vec() }, OPEN_WAL.to_vec());
        for _ in 0..1 + roll(8) {
            let near = if roll(2) == 0 { data.len() } else { 1024 };
            let (i, j) = (roll(near), roll(wal.len()));
            data[i] = roll(256) as u8;
            wal[j] = roll(256) as u8;
        }
        read_all(&data, Some(&wal));
    }
}

#[test]
fn a_library_in_a_database_by_itself_and_as_kicad_describes_it() {
    let l = from_data(&[], &[("shelf/parts.sqlite", PARTS)]).unwrap();
    assert_eq!(l.parts.len(), 299);
    let r = by(&l, "EX-R-0005");
    assert_eq!((r.symbol.as_str(), r.category.as_str(), r.props["Tolerance"].as_str(), r.approved), ("Device:R", "Resistors", "1.25", true));
    assert!(!by(&l, "EX-R-0300").approved);
    assert!(l.notes.iter().any(|n| n.contains("Odd")), "{:?}", l.notes);
    let l = from_data(&[("shelf/parts.csv", TABLE)], &[("shelf/Thumbs.db", b"\xd0\xcf"), ("shelf/other.db", b"no")]).unwrap();
    assert!(l.parts.len() == 2 && l.notes.iter().any(|n| n.starts_with("other.db: this is not an SQLite")) && !l.notes.iter().any(|n| n.contains("Thumbs")), "{:?}", l.notes);
    assert!(from_data(&[], &[("shelf/other.db", b"no")]).unwrap_err().contains("other.db: this is not"));

    let plan = |source: Value| json!({"meta": {"version": 0}, "name": "x", "source": source, "libraries": [
        {"name": "R", "table": "Resistors", "key": "Part ID", "symbols": "Symbols", "footprints": "Footprints",
         "fields": [{"column": "MPN", "name": "Manufacturer Part Number", "visible_on_add": false}, {"column": "Value", "name": "Value"}, {"column": "Shelf", "name": "Where"}, {"column": "Nope", "name": "Nope"}],
         "properties": {"description": "Description"}}]}).to_string();
    let sqlite = plan(json!({"type": "odbc", "connection_string": "Driver={SQLite3};Database=${CWD}/Parts.SQLite;"}));
    let l = from_data(&[("shelf/x.kicad_dbl", &sqlite)], &[("shelf/parts.sqlite", PARTS)]).unwrap();
    let r = by(&l, "EX-R-0005");
    assert_eq!((l.parts.len(), r.category.as_str(), r.props["mpn"].as_str(), r.props["Where"].as_str(), r.props.get("Tolerance")), (298, "R", "XR-5", "-5000", None));
    assert!(l.notes[0].contains("no column Nope") && !by(&l, "EX-R-0300").approved);
    let refused = |source: Value| from_data(&[("shelf/x.kicad_dbl", &plan(source))], &[("shelf/parts.sqlite", PARTS)]).unwrap_err();
    assert!(refused(json!({"connection_string": "Driver={PostgreSQL};Server=db.example.com;Database=parts"})).contains("web service"));
    assert!(refused(json!({"dsn": "parts"})).contains("one computer (parts)"));
    assert!(refused(json!({"connection_string": "Driver=SQLite3;Database=../../other.db"})).contains("other.db is not beside"));
}

// ---- web service ----------------------------------------------------------------------------------------------

#[test]
fn an_address_is_taken_as_people_copy_it() {
    for given in ["https://parts.example.com/kicad-api", " https://parts.example.com/kicad-api/ ", "https://parts.example.com/kicad-api/v1/", "https://parts.example.com/kicad-api/v1/categories.json"] {
        assert_eq!(service::address(given).unwrap(), "https://parts.example.com/kicad-api/v1");
    }
    assert_eq!(service::address("http://localhost:8000").unwrap(), "http://localhost:8000/v1");
    for bad in ["parts.example.com", "file:///etc", "https://", "https://x/?a=1", "ftp://x/y", "https://a b/"] {
        assert!(service::address(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_service_is_asked_step_by_step() {
    // Made up in the form of KiCad's documentation.
    let part = json!({"id": "16", "name": "R 1k", "symbolIdStr": "Device:R", "exclude_from_bom": "False", "description": "made up",
        "fields": {"footprint": {"value": "Resistor_SMD:R_0603_1608Metric", "visible": "False"}, "value": {"value": "1k"}, "reference": {"value": "R"}, "datasheet": {"value": "~"}, "MPN": {"value": "XR-1K"}, "custom1": {"value": "A"}, "IPN": {"value": "EX-1"}}});
    let whole = json!({"id": "a/b", "name": "C", "symbolIdStr": "Device:C", "fields": {"value": {"value": "1u"}}});
    let answer = |path: &str| match path {
        "" => json!({"categories": "", "parts": ""}),
        "categories.json" => json!([{"id": "1", "name": "Passives/R"}, {"id": "two words"}, {"id": ".."}]),
        "parts/category/1.json" => json!([{"id": "16", "name": "R 1k", "fields": {"value": {"value": "1k"}}}, {"name": "no id"}]),
        "parts/category/two%20words.json" => json!([whole]),
        "parts/16.json" => part.clone(),
        other => panic!("{other}"),
    };
    let (mut todo, mut parts, mut notes, mut asked) = (service::begin(), vec![], vec![], 0);
    while let Some(ask) = todo.pop() {
        let got = service::read(&ask, 200, &answer(&ask.path).to_string()).unwrap();
        asked += 1;
        todo.extend(got.next);
        parts.extend(got.parts);
        notes.extend(got.notes);
    }
    assert_eq!((asked, notes.len()), (5, 2));
    let l = service::join("Example", parts, notes).unwrap();
    let r = by(&l, "EX-1");
    assert_eq!((r.name.as_str(), r.category.as_str(), r.symbol.as_str(), r.footprint.as_str(), r.value.as_str()), ("R 1k", "Passives/R", "Device:R", "Resistor_SMD:R_0603_1608Metric", "1k"));
    assert_eq!(r.props, BTreeMap::from([("custom1".to_string(), "A".to_string()), ("mpn".into(), "XR-1K".into())]));
    assert_eq!(by(&l, "a/b").value, "1u", "without a number of its own it goes by that of the service");
}

#[test]
fn what_is_no_such_service_is_said_so() {
    let ask = |what| Ask { what, path: String::new(), category: String::new() };
    let problem = |what, status, body: &str| serde_json::to_value(service::read(&ask(what), status, body).unwrap_err()).unwrap();
    assert_eq!(problem(What::Root, 401, "")["kind"], "key");
    assert!(problem(What::Root, 404, "")["message"].as_str().unwrap().contains("root_url"));
    for (what, body) in [(What::Root, "<html>"), (What::Root, "{}"), (What::Categories, "{}"), (What::List, "3"), (What::Part, "[]"), (What::Part, "{}")] {
        assert!(problem(what, 200, body)["message"].as_str().unwrap().contains("no library in KiCad's format"), "{what:?} {body}");
    }
    assert!(service::join("x", vec![], vec![]).is_err());
}

// ---- a design against it ------------------------------------------------------------------------------------------

fn symbol(id: &str, pins: &[&str]) -> Value {
    json!({"id": id, "name": id, "prefix": "R", "pins": pins.iter().enumerate().map(|(i, n)| json!({"number": n, "name": n, "x": 0, "y": i * 10})).collect::<Vec<_>>()})
}

fn design(parts: Value) -> Project {
    serde_json::from_value(json!({"name": "d", "root": "s", "sheets": [{"id": "s", "name": "Main", "parts": parts}], "symbols": {"builtin:R": symbol("builtin:R", &["1", "2"]), "team:Own:AMP": symbol("team:Own:AMP", &["1", "2", "3"])},
        "footprints": {"Own:SOT": {"id": "Own:SOT", "name": "SOT"}}})).unwrap()
}

fn part(id: &str, reference: &str, symbol: &str, value: &str, props: Value) -> Value {
    json!({"id": id, "symbol": symbol, "x": 0, "y": 0, "ref": reference, "value": value, "props": props})
}

fn drawings(amp: &[&str]) -> Drawings {
    serde_json::from_value(json!({"symbols": {"Own:AMP": symbol("team:Own:AMP", amp), "builtin:R": symbol("builtin:R", &["1", "2"])}, "footprints": {"Own:SOT": {"id": "Own:SOT", "name": "SOT"}}})).unwrap()
}

fn shelf() -> Library {
    from_folder(&[("x/parts.csv", "Number,Symbol,Footprint,Value,MPN,Status,Tolerance\nEX-1,builtin:R,R_0603_1608Metric,10k,XR-10K,,1 %\nEX-2,Own:AMP,Own:SOT,AMP,XA-1,,\nEX-3,builtin:R,,1k,XR-1K,blocked,\nEX-4,builtin:R,R_0603_1608Metric,1k,XR-1K2,,\n")]).unwrap()
}

fn looked(p: &Project, l: &Library, d: &Drawings) -> Checked {
    check(p, &netlist(p), &l.parts, d)
}

fn good_r() -> Value {
    json!({"partNumber": "EX-1", "footprint": "R_0603_1608Metric", "mpn": "XR-10K", "Tolerance": "1 %"})
}

#[test]
fn what_is_not_from_the_library_is_marked_and_what_changed_says_how() {
    let p = design(json!([
        part("a", "R1", "builtin:R", "10k", good_r()),
        part("b", "R2", "builtin:R", "12k", json!({"partNumber": "ex-1", "footprint": "kicad:R_0603_1608Metric", "mpn": "XR-10K"})),
        part("c", "R3", "builtin:R", "47k", json!({})),
        part("d", "R4", "builtin:R", "47k", json!({})),
        part("e", "R5", "builtin:R", "1k", json!({"mpn": "xr-1k2"})),
        part("f", "R6", "builtin:R", "1k", json!({"partNumber": "EX-3"})),
        part("g", "R7", "builtin:R", "1k", json!({"partNumber": "EX-77"})),
        {"id": "h", "symbol": "builtin:R", "x": 0, "y": 0, "ref": "R8", "value": "9k", "dnp": true},
        part("i", "U1", "team:Own:AMP", "AMP", json!({"partNumber": "EX-2", "footprint": "Own:SOT", "mpn": "XA-1"})),
    ]));
    let c = looked(&p, &shelf(), &drawings(&["1", "2", "3"]));
    assert_eq!((c.parts, c.good), (8, 2));
    let said: Vec<(&str, &str)> = c.findings.iter().map(|f| (f.code, f.message.as_str())).collect();
    assert_eq!(said, [
        ("differs", "R2 differs from EX-1: value is 12k here and 10k there; Tolerance 1 % is missing here."),
        ("not-in-library", "R3 and R4 (47k) are not from the library."),
        ("not-approved", "R6 is EX-3, which the library calls \"blocked\"."),
        ("unknown-number", "R7 has the number EX-77, which the library does not have or no longer has."),
        ("without-number", "R5 is in the library as EX-4, but without that number here."),
    ]);
    assert_eq!(c.findings[1].sources, ["/|c", "/|d"]);

    // The library draws the amplifier anew: every design with it shows that.
    let c = looked(&p, &shelf(), &drawings(&["1", "2", "3", "4"]));
    assert!(c.findings.iter().any(|f| f.message == "U1 differs from EX-2: its symbol was drawn anew."));
}

#[test]
fn a_part_is_brought_up_to_date_as_a_proposal() {
    let p = design(json!([
        part("a", "R1", "builtin:R", "12k", json!({"partNumber": "EX-1", "footprint": "kicad:R_0603_1608Metric", "mpn": "XR-10K", "note": "mine"})),
        part("b", "R2", "builtin:R", "1k", json!({"mpn": "XR-1K2"})),
        part("c", "R3", "builtin:R", "47k", json!({"mpn": "OTHER", "lcsc": "C1"})),
        part("i", "U1", "team:Own:AMP", "AMP", json!({"partNumber": "EX-2", "footprint": "Own:SOT", "mpn": "XA-1"})),
    ]));
    let (l, d) = (shelf(), drawings(&["1", "3", "2"]));
    let t = take(&p, &netlist(&p), &l.parts, &d, None, &BTreeMap::new()).unwrap();
    assert_eq!(t.changes.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["R1", "R2", "U1"]);
    assert!(t.changes[2].text.contains("look at the wires") && t.changes[2].items.contains(&"sym:team:Own:AMP".to_string()), "{:?}", t.changes[2]);
    let r1 = &t.project.sheets[0].parts[0];
    assert_eq!((r1.value.as_str(), r1.props["note"].as_str(), r1.props["Tolerance"].as_str(), r1.props["footprint"].as_str()), ("10k", "mine", "1 %", "kicad:R_0603_1608Metric"));
    assert_eq!(t.project.sheets[0].parts[1].props["partNumber"], "EX-4");
    let c = looked(&t.project, &l, &d);
    assert_eq!((c.good, c.findings.len()), (3, 1), "{:?}", c.findings);

    // One that a person chooses: the numbers of the part before do not stay.
    let assign = BTreeMap::from([("R3".to_string(), "EX-1".to_string())]);
    let t = take(&p, &netlist(&p), &l.parts, &d, None, &assign).unwrap();
    let r3 = &t.project.sheets[0].parts[2];
    assert_eq!((t.changes.len(), r3.props["mpn"].as_str(), r3.props.get("lcsc"), r3.value.as_str()), (1, "XR-10K", None, "10k"));
    assert!(t.changes[0].text.starts_with("R3 becomes EX-1 (") && t.changes[0].text.ends_with("; its value was 47k"), "{}", t.changes[0].text);
    let wrong = |r: &str, n: &str| take(&p, &netlist(&p), &l.parts, &d, None, &BTreeMap::from([(r.to_string(), n.to_string())])).unwrap_err();
    assert!(wrong("R3", "EX-3").contains("no approved part") && wrong("R9", "EX-1").contains("R9"));
    let none = take(&t.project, &netlist(&t.project), &l.parts, &d, Some(&["R3".to_string()]), &BTreeMap::new()).unwrap();
    assert!(none.changes.is_empty() && none.summary.contains("nothing"));
}

#[test]
fn a_design_gives_the_table_to_begin_a_library_with() {
    let p = design(json!([part("a", "R1", "builtin:R", "10k, 1 %", good_r()), part("b", "R2", "builtin:R", "10k, 1 %", good_r()), part("i", "U1", "team:Own:AMP", "AMP", json!({}))]));
    let text = template(&netlist(&p));
    assert_eq!(text.lines().count(), 3, "{text}");
    let filled = text.replace("\r\n,AMP", "\r\nEX-2,AMP");
    let l = from_folder(&[("x/parts.csv", &filled)]).unwrap();
    assert_eq!((l.parts.len(), by(&l, "EX-1").value.as_str(), by(&l, "EX-1").props["mpn"].as_str()), (2, "10k, 1 %", "XR-10K"));
}
