//! The board in three dimensions through the command surface, and the STEP file judged by KiCad.
//!
//! The judge is `#[ignore]`d because it needs a local KiCad:
//! `cargo test -p electura-api --test solid -- --include-ignored`.

use electura_api::{call, run_job};
use electura_fab::base64;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn sync(project: Value) -> Value {
    call("board.sync", &json!({ "project": project })).unwrap()["project"].take()
}

/// The example with its components in a row on an L-shaped board with a cut-out. U1 is turned and on
/// the bottom, one of its holes is a slot, and there are holes in the edge and in each other.
fn example() -> Value {
    let project: Value = serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap();
    let mut p = sync(project);
    p["board"]["outline"] = json!([[10, 20], [100, 20], [100, 50], [60, 50], [60, 70], [10, 70]]);
    p["board"]["cutouts"] = json!([[[80, 40], [90, 40], [90, 45], [80, 45]]]);
    let slotted = p["footprints"].as_object_mut().unwrap().values_mut().find(|f| f["pads"].as_array().unwrap().len() == 8 && f["pads"][0]["drill"].is_number()).unwrap();
    slotted["pads"][0]["slot"] = json!(1.4);
    p["footprints"]["T:Holes"] = json!({ "id": "T:Holes", "name": "MountingHole_Odd", "pads": [
        { "number": "", "x": 0, "y": 0, "w": 3, "h": 3, "drill": 3, "kind": "npth", "shape": "round" },
        { "number": "", "x": 2, "y": 0, "w": 3, "h": 3, "drill": 3, "kind": "npth", "shape": "round" },
        { "number": "", "x": 0, "y": 8, "w": 3, "h": 3, "drill": 3, "kind": "npth", "shape": "round" },
    ] });
    for (i, c) in p["board"]["components"].as_array_mut().unwrap().iter_mut().enumerate() {
        c["x"] = json!(16.0 + 7.0 * i as f64);
        c["y"] = json!(28);
        c["rot"] = json!(0);
        if c["ref"] == "U1" {
            (c["x"], c["y"], c["rot"], c["side"]) = (json!(30), json!(50), json!(30), json!("bottom"));
        }
    }
    // The last of the three holes lies in the lower edge.
    p["board"]["components"].as_array_mut().unwrap().push(json!({ "ref": "H1", "footprint": "T:Holes", "x": 50, "y": 62, "free": true }));
    p
}

struct Triangles(Vec<[[f64; 3]; 3]>);

impl Triangles {
    fn of(mesh: &Value) -> Triangles {
        let bytes = |k: &str| base64::decode(mesh[k].as_str().unwrap()).unwrap();
        let points: Vec<f64> = bytes("points").chunks(4).map(|b| f64::from(f32::from_le_bytes(b.try_into().unwrap()))).collect();
        let corners: Vec<usize> = bytes("triangles").chunks(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize).collect();
        assert_eq!(bytes("normals").len(), points.len());
        assert_eq!(bytes("materials").len() * 3, points.len());
        Triangles(corners.chunks(3).map(|t| [0, 1, 2].map(|k| [0, 1, 2].map(|i| points[t[k] * 3 + i]))).collect())
    }

    /// A text STL file.
    fn read(text: &str) -> Triangles {
        let points: Vec<[f64; 3]> = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix("vertex"))
            .map(|l| {
                let v: Vec<f64> = l.split_whitespace().map(|v| v.parse().unwrap()).collect();
                [v[0], v[1], v[2]]
            })
            .collect();
        Triangles(points.chunks(3).map(|t| [t[0], t[1], t[2]]).collect())
    }

    fn volume(&self) -> f64 {
        self.0.iter().map(|[a, b, c]| a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])).sum::<f64>() / 6.0
    }

    fn extent(&self) -> [[f64; 3]; 2] {
        self.0.iter().flatten().fold([[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]], |[lo, hi], p| [[0, 1, 2].map(|i| lo[i].min(p[i])), [0, 1, 2].map(|i| hi[i].max(p[i]))])
    }
}

#[test]
fn bodies_with_heights_and_collisions() {
    let mut p = example();
    let r = call("solid.parts", &json!({ "project": p })).unwrap();
    assert!(r.get("mesh").is_none(), "only on request");
    assert_eq!(r["collisions"], json!([]));
    let all = r["parts"].as_array().unwrap();
    assert!(all.iter().all(|x| x["ref"] != "H1"), "a hole has no body");
    let u1 = all.iter().find(|x| x["ref"] == "U1").unwrap();
    assert_eq!((&u1["side"], &u1["basis"]), (&json!("bottom"), &json!("usual")));

    // Pins of a component on the other side, and the way out: move it.
    let at = |p: &mut Value, r: &str, x: f64, y: f64| {
        let c = p["board"]["components"].as_array_mut().unwrap().iter_mut().find(|c| c["ref"] == r).unwrap();
        (c["x"], c["y"]) = (json!(x), json!(y));
    };
    at(&mut p, "R1", 30.0, 50.0);
    let r = call("solid.parts", &json!({ "project": p, "mesh": true })).unwrap();
    assert_eq!(r["collisions"][0]["message"], "The pins of U1 come through the board and run into R1 on the top side.");
    assert_eq!(r["materials"].as_array().unwrap().len(), 16);
    // Each part has its own stretch of the mesh.
    let mut end = 0;
    for part in r["parts"].as_array().unwrap() {
        assert_eq!(part["triangles"][0], end);
        end = part["triangles"][1].as_u64().unwrap();
    }
    assert_eq!(Triangles::of(&r["mesh"]).0.len() as u64, end);
}

#[test]
fn a_configuration_leaves_out_what_it_does_not_fit() {
    let mut p = example();
    let source = p["board"]["components"].as_array().unwrap().iter().find(|c| c["ref"] == "R1").unwrap()["source"].as_str().unwrap().to_string();
    p["configurations"] = json!([{ "id": "c1", "name": "Small", "fitted": { source: false } }]);
    let r = call("solid.parts", &json!({ "project": p, "config": "c1" })).unwrap();
    assert_eq!(r["notFitted"], json!(["R1"]));
    let step = call("export.step", &json!({ "project": p, "config": "c1" })).unwrap();
    assert!(!step["text"].as_str().unwrap().contains("'R1'"));
    assert!(call("export.step", &json!({ "project": p })).unwrap()["text"].as_str().unwrap().contains("'R1'"));
}

#[test]
fn the_board_is_built_as_a_job() {
    let r = run_job("solid.board", &json!({ "project": example() }), |_| {}).unwrap();
    assert_eq!(r["box"], json!([10.0, -70.0, 100.0, -20.0]));
    let laminate = Triangles::of(&r["layers"]["laminate"]);
    let [lo, hi] = laminate.extent();
    for (a, b) in lo.iter().chain(&hi).zip([10.0, -70.0, 0.0, 100.0, -20.0, 1.6]) {
        assert!((a - b).abs() < 1e-5, "{lo:?} {hi:?}");
    }
    assert!(!Triangles::of(&r["layers"]["silk"]).0.is_empty() && !Triangles::of(&r["layers"]["copper"]).0.is_empty());
    let mut none = example();
    none["board"]["outline"] = json!([]);
    assert_eq!(run_job("solid.board", &json!({ "project": none }), |_| {}).unwrap_err(), "The board has no outline yet.");
    assert_eq!(call("export.step", &json!({ "project": none })).unwrap_err(), "The board has no outline yet.");
}

/// The file by itself: every line that is named is there, every edge has a face on both sides.
#[test]
fn a_step_file_holds_together() {
    let mut p = example();
    p["name"] = json!("Größe 'A' \\ 1");
    let r = call("export.step", &json!({ "project": p, "date": "2026-12-31T12:00:00" })).unwrap();
    let text = r["text"].as_str().unwrap();
    assert!(text.is_ascii() && text.starts_with("ISO-10303-21;\n") && text.ends_with("END-ISO-10303-21;\n"));
    assert!(text.contains("PRODUCT('Gr\\X2\\00F6\\X0\\\\X2\\00DF\\X0\\e ''A'' \\\\ 1'"), "a name with letters of its own");
    let lines: BTreeMap<&str, &str> = text.lines().filter(|l| l.starts_with('#')).map(|l| l.trim_end_matches(';').split_once('=').unwrap()).collect();
    let mut walked: BTreeMap<&str, i32> = BTreeMap::new();
    for (id, line) in &lines {
        let quoted: String = line.split('\'').step_by(2).collect();
        for r in quoted.split('#').skip(1) {
            let end = r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len());
            assert!(lines.contains_key(format!("#{}", &r[..end]).as_str()), "{id}={line} names what is not there");
        }
        if let Some(edge) = line.strip_prefix("ORIENTED_EDGE('',*,*,") {
            let (edge, way) = edge.trim_end_matches(')').split_once(',').unwrap();
            *walked.entry(edge).or_default() += if way == ".T." { 1 } else { -1 };
        }
    }
    let edges = lines.values().filter(|l| l.starts_with("EDGE_CURVE")).count();
    assert_eq!(walked.len(), edges);
    assert!(walked.values().all(|n| *n == 0), "an edge is walked once each way");
    let used = lines.values().filter(|l| l.starts_with("NEXT_ASSEMBLY_USAGE")).count();
    assert_eq!(used, call("solid.parts", &json!({ "project": p })).unwrap()["parts"].as_array().unwrap().len() + 1, "the components and the board");
    // Three holes run into the edge or each other; the others are cylinders.
    assert!(text.contains("CYLINDRICAL_SURFACE"));
}

/// A block of 2 × 4 × 3 mm with its zero at the middle of its underside, as the STEP file of a model.
fn model() -> String {
    use electura_core::solid::{step, Frame, Loop, Material, Placement, Profile, Solid};
    let outline = Loop::Points(vec![[-1.0, -2.0], [1.0, -2.0], [1.0, 2.0], [-1.0, 2.0]]);
    let solid = Solid { frame: Frame::level(0.0), profile: Profile { outline, holes: vec![] }, length: 3.0, material: Material::Lens };
    step::write("model", &[step::Part { name: "model".into(), about: String::new(), solids: &[solid], model: None, uses: vec![("a".into(), Placement::HERE)] }], None)
}

#[test]
fn models_take_the_place_of_bodies() {
    let mut p = example();
    let first = call("solid.parts", &json!({ "project": p, "mesh": true })).unwrap();
    let all: Vec<&str> = first["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
    assert!(all.contains(&"Resistor_SMD.3dshapes/R_0603_1608Metric.step"), "named like the footprints: {all:?}");

    // U1 stands on the bottom, turned by 30°; its model is chosen and turned by 90°.
    let id = p["board"]["components"].as_array().unwrap().iter().find(|c| c["ref"] == "U1").unwrap()["footprint"].as_str().unwrap().to_string();
    p["footprints"][&id]["models"] = json!([{ "file": "own.step", "offset": [1, 0, 0], "rotate": [0, 0, 90] }]);
    let read = run_job("solid.models", &json!({ "files": { "own.step": model(), "bad.step": "x" } }), |_| {}).unwrap();
    let own = &read["models"]["own.step"];
    assert_eq!((&own["size"], &own["palette"]), (&json!([[-1.0, -2.0, 0.0], [1.0, 2.0, 3.0]]), &json!([[206, 70, 58]])));
    assert!(read["models"]["bad.step"]["error"].is_string());
    let args = json!({ "project": p, "mesh": true, "sizes": { "own.step": own["size"] } });
    let r = call("solid.parts", &args).unwrap();
    let u1 = r["parts"].as_array().unwrap().iter().find(|c| c["ref"] == "U1").unwrap();
    assert_eq!((&u1["height"], &u1["basis"], &u1["points"]), (&json!(3.0), &json!("model"), &Value::Null));
    let at: Vec<f64> = u1["models"][0]["at"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    // z points down; the zero is a millimetre from that of the footprint, in its direction of x.
    let (s, c) = 30f64.to_radians().sin_cos();
    for (got, want) in at[6..].iter().zip([0.0, 0.0, -1.0, 30.0 - c, -50.0 + s, 0.0]) {
        assert!((got - want).abs() < 1e-9, "{at:?}");
    }
    assert!(r["mesh"]["points"].as_str().unwrap().len() < first["mesh"]["points"].as_str().unwrap().len(), "no simple body for U1");

    // In the file it stands as it is.
    let step = call("export.step", &json!({ "project": p, "models": { "own.step": model(), "bad.step": "x" } })).unwrap();
    assert_eq!(step["text"].as_str().unwrap().matches("PRODUCT('model'").count(), 2, "the assembly of the model and its part");
    assert!(step["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("no model for them")));
    let whole = electura_step::read(step["text"].as_str().unwrap()).unwrap();
    let plain = electura_step::read(call("export.step", &json!({ "project": p })).unwrap()["text"].as_str().unwrap()).unwrap();
    assert!(whole.skipped == 0 && plain.skipped == 0 && whole.open() < 1e-6);
    assert!((whole.extent().unwrap()[0][2] + 3.0).abs() < 0.3, "the model hangs below the board: {:?}", whole.extent());

    p["footprints"][&id]["models"][0]["scale"] = json!([1, 1, 2]);
    let step = call("export.step", &json!({ "project": p, "models": { "own.step": model() } })).unwrap();
    assert!(step["notes"][0].as_str().unwrap().ends_with("not used at its own size: U1."), "{}", step["notes"]);
}

/// What KiCad makes of a STEP file: the triangles of its solids, and the file written by KiCad again.
/// The file is the model of a footprint on an empty board.
fn judged(step: &str) -> (Triangles, String) {
    static RUN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!("electura-step-{}-{}", std::process::id(), RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("ours.step");
    std::fs::write(&file, step).unwrap();
    let board = folder.join("holder.kicad_pcb");
    let model = format!("(model \"{}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))", file.display());
    let text = format!(
        "(kicad_pcb (version 20241229) (generator \"electura\") (general (thickness 1.6)) (paper \"A4\")\n (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n (footprint \"x:y\" (layer \"F.Cu\") (uuid \"00000000-0000-0000-0000-000000000001\") (at 0 0) {model})\n (gr_rect (start 0 0) (end 9 9) (stroke (width 0.1) (type default)) (fill no) (layer \"Edge.Cuts\") (uuid \"00000000-0000-0000-0000-000000000002\"))\n)"
    );
    std::fs::write(&board, text).unwrap();
    let cli = std::env::var("KICAD_CLI").unwrap_or("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into());
    let convert = |kind: &str| -> String {
        let to = folder.join(format!("theirs.{kind}"));
        let out = std::process::Command::new(&cli).env("KICAD_CONFIG_HOME", folder.join("settings")).args(["pcb", "export", kind, "--no-board-body", "-f", "-o"]).arg(&to).arg(&board).output().expect("run kicad-cli");
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        std::fs::read_to_string(&to).unwrap_or_else(|_| panic!("{said}"))
    };
    let out = (Triangles::read(&convert("stl")), convert("step"));
    std::fs::remove_dir_all(&folder).unwrap();
    out
}

/// KiCad's geometry kernel reads the file as solids of the size and volume they should have.
#[test]
#[ignore = "needs KiCad"]
fn kicad_reads_the_step_file() {
    let p = example();
    let step = call("export.step", &json!({ "project": p })).unwrap();
    let (theirs, again) = judged(step["text"].as_str().unwrap());
    let solids = |t: &str| t.matches("MANIFOLD_SOLID_BREP").count();
    assert_eq!(solids(&again), solids(step["text"].as_str().unwrap()), "every solid arrives as a solid");

    let bodies = Triangles::of(&call("solid.parts", &json!({ "project": p, "mesh": true })).unwrap()["mesh"]);
    let laminate = Triangles::of(&run_job("solid.board", &json!({ "project": p }), |_| {}).unwrap()["layers"]["laminate"]);
    let want = bodies.volume() + laminate.volume();
    let got = theirs.volume();
    println!("volume {got:.2} mm³ in KiCad, {want:.2} here; {} solids", solids(&again));
    assert!((got - want).abs() < want * 0.002, "{got} mm³, not {want}");
    // On the bare holder board the model stands on the upper side; only sizes are compared there.
    let ([a, b], [c, d]) = (theirs.extent(), Triangles([bodies.0, laminate.0].concat()).extent());
    println!("size {:?} and {:?}", [0, 1, 2].map(|i| b[i] - a[i]), [0, 1, 2].map(|i| d[i] - c[i]));
    for i in 0..3 {
        assert!(((b[i] - a[i]) - (d[i] - c[i])).abs() < 0.02);
    }
    // Zero is the lower left corner of the board.
    assert!((a[0] - (c[0] - 10.0)).abs() < 0.02 && (a[1] - (c[1] + 70.0)).abs() < 0.02, "{a:?} {c:?}");
}

/// The models of KiCad's library, in the file of the example.
#[test]
#[ignore = "needs KiCad"]
fn kicad_reads_the_step_file_with_its_own_models() {
    let p = example();
    let share = std::env::var("KICAD_SHARE").unwrap_or("/Applications/KiCad/KiCad.app/Contents/SharedSupport".into());
    let wanted = call("solid.parts", &json!({ "project": p })).unwrap();
    let files: serde_json::Map<String, Value> =
        wanted["files"].as_array().unwrap().iter().filter_map(|f| Some((f.as_str()?.to_string(), std::fs::read_to_string(format!("{share}/3dmodels/{}", f.as_str()?)).ok()?.into()))).collect();
    assert!(files.len() > 4, "{:?}", wanted["files"]);
    let step = call("export.step", &json!({ "project": p, "models": files })).unwrap();
    println!("{} models, {}", files.len(), step["notes"]);
    let ours = electura_step::read(step["text"].as_str().unwrap()).unwrap();
    let (theirs, _) = judged(step["text"].as_str().unwrap());
    println!("volume {:.2} mm³ in KiCad, {:.2} here", theirs.volume(), ours.volume());
    assert!((theirs.volume() - ours.volume()).abs() < ours.volume() * 0.005);
    let ([a, b], [c, d]) = (theirs.extent(), ours.extent().unwrap());
    for i in 0..3 {
        assert!(((b[i] - a[i]) - (d[i] - c[i])).abs() < 0.05, "{a:?} {b:?} and {c:?} {d:?}");
    }
}

/// Every footprint the program makes itself has a body of a known height, or is one that has none.
#[test]
fn every_package_of_the_catalogue_has_a_body() {
    use electura_core::solid::body::{body, rough, Basis};
    let mut guesses = Vec::new();
    let mut none = Vec::new();
    for entry in electura_footprints::catalog() {
        let fp = electura_footprints::generate(&entry.id).unwrap();
        // Whatever someone enters, the body is that high.
        for given in [0.5, 3.0, 40.0] {
            assert!(body(&fp, Some(given), 1.6).is_none_or(|b| b.height == given));
        }
        match body(&fp, None, 1.6) {
            None => none.push(entry.name),
            Some(b) => {
                assert!(b.height > 0.1 && b.height < 40.0 && !b.solids.is_empty(), "{}: {} mm", entry.name, b.height);
                if b.basis == Basis::Guess && rough(&entry.name).is_none() {
                    guesses.push(entry.name);
                }
            }
        }
    }
    assert_eq!(guesses, ["SW_SPST_SKQG_WithStem"], "without a usual height");
    assert!(none.iter().all(|n| ["MountingHole", "TestPoint", "Fiducial", "SolderJumper", "Tag-Connect"].iter().any(|k| n.starts_with(k))), "without a body: {none:?}");
}

/// The copper of a track with an arc follows it within 0.01 mm.
#[test]
fn copper_follows_the_arcs_of_tracks() {
    let mut p = example();
    p["board"]["tracks"] = json!([{ "id": "t1", "net": "GND", "layer": 0, "width": 0.4, "pts": [[75, 22], [93, 40]], "arcs": [{ "at": 0, "angle": 90 }] }]);
    p["board"]["zones"] = json!([]);
    p["board"]["components"] = json!([]);
    let r = run_job("solid.board", &json!({ "project": p }), |_| {}).unwrap();
    let off: Vec<f64> = Triangles::of(&r["layers"]["covered"]).0.iter().flatten().filter(|q| q[0] > 76.0 && q[1] > -39.0).map(|q| (q[0] - 75.0).hypot(q[1] + 40.0) - 18.0).collect();
    let (least, most) = off.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(off.len() > 50 && (least + 0.2).abs() < 0.01 && (most - 0.2).abs() < 0.01, "{} corners, {least} to {most}", off.len());
}
