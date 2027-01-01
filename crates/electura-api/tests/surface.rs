//! The command surface as its callers see it.

use electura_api::{call, call_json, commands, jobs, run_job};
use electura_core::{Project, Symbol};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[test]
fn names_are_unique_and_follow_the_pattern() {
    let mut seen = BTreeSet::new();
    for name in commands().map(|c| c.name).chain(jobs().map(|j| j.name)) {
        assert!(seen.insert(name), "{name} is there twice");
        assert!(name.split('.').all(|w| w.starts_with(|c: char| c.is_ascii_lowercase()) && w.chars().all(|c| c.is_ascii_alphanumeric())), "{name}");
    }
    let listed = call("commands", &json!({})).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), seen.len());
}

/// What the interface, scripts and other packages rely on. A name may join, none may leave.
#[test]
fn commands_of_earlier_versions_are_still_there() {
    let known = [
        "version", "commands", "project.new", "library.builtin", "symbol.box", "netlist", "erc", "annotate", "bom", "board.sync", "board.drc",
        "export.kicadPcb", "import.kicadPcb", "export.kicadProject", "import.kicadProject", "import.kicadRules", "import.kicadFootprints", "board.pads", "footprint.generate", "footprint.catalog", "footprint.suggest", "footprint.wizard",
        "footprint.check", "symbol.check", "bus.members", "export.bomCsv", "export.kicadNetlist", "export.kicadSchematic", "export.kicadSymbols",
        "import.kicadSymbols", "import.kicadSchematic", "import.kicadFootprint", "export.kicadFootprint", "import.easyeda", "lcsc.componentUrl",
        "lcsc.searchUrl", "lcsc.parseSearch", "board.pour", "board.renumber", "job.start", "job.step", "job.cancel", "proposal.between", "proposal.apply",
    ];
    for name in known {
        assert!(commands().any(|c| c.name == name), "{name} is gone");
    }
}

#[test]
fn requests_and_replies() {
    let lib: Vec<Symbol> = serde_json::from_value(call("library.builtin", &json!({})).unwrap()).unwrap();
    let r = lib.iter().find(|s| s.id == "builtin:R").expect("the library has a resistor");
    let mut project = Project::new("Demo");
    project.symbols.insert(r.id.clone(), r.clone());
    let reply = call_json(&json!({"cmd": "erc", "args": {"project": project}}).to_string());
    assert!(reply.starts_with("{\"ok\""), "{reply}");
    assert!(call_json("{\"cmd\":\"nope\"}").contains("unknown command"));
    assert!(call_json("not json").contains("invalid request"));
}

fn example() -> Value {
    serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap()
}

#[test]
fn a_job_is_started_moved_on_and_finished() {
    let job = call("job.start", &json!({ "cmd": "job.count", "args": { "to": 2500 } })).unwrap()["job"].clone();
    let mut last = 0.0;
    let mut steps = 0;
    // No clock is set here, so a millisecond is a thousand pieces of work.
    let result = loop {
        let p = call("job.step", &json!({ "job": job, "budgetMs": 1 })).unwrap();
        steps += 1;
        let progress = p["progress"].as_f64().unwrap();
        assert!(progress > last && p["message"].is_string() && p["preview"].is_number());
        last = progress;
        if p["done"] == true {
            break p["result"].clone();
        }
        assert!(p.get("result").is_none());
    };
    assert_eq!((steps, result, last), (3, json!({ "counted": 2500 }), 1.0));
    assert_eq!(call("job.step", &json!({ "job": job })).unwrap_err(), format!("there is no job {job}"), "a finished job is gone");
    assert_eq!(run_job("job.count", &json!({ "to": 7 }), |_| {}).unwrap(), json!({ "counted": 7 }));
}

#[test]
fn a_job_can_be_stopped_with_or_without_its_result() {
    let start = || call("job.start", &json!({ "cmd": "job.count", "args": { "to": 1e9 as u64 } })).unwrap()["job"].clone();
    let (a, b) = (start(), start());
    assert_ne!(a, b);
    call("job.step", &json!({ "job": a, "budgetMs": 1 })).unwrap();
    assert_eq!(call("job.cancel", &json!({ "job": a, "keep": true })).unwrap(), json!({ "result": { "counted": 1000 } }));
    assert_eq!(call("job.cancel", &json!({ "job": b })).unwrap(), json!({ "result": null }));
    assert!(call("job.cancel", &json!({ "job": a })).is_err());
}

#[test]
fn a_job_with_bad_arguments_does_not_start() {
    assert_eq!(call("job.start", &json!({ "cmd": "job.count" })).unwrap_err(), "missing argument 'to'");
    assert_eq!(call("job.start", &json!({ "cmd": "netlist" })).unwrap_err(), "unknown job 'netlist'");
    assert_eq!(call("job.count", &json!({ "to": 1 })).unwrap_err(), "'job.count' is a job: start it with job.start");
}

#[test]
fn a_proposal_goes_through_the_surface() {
    let before = call("board.sync", &json!({ "project": example() })).unwrap()["project"].clone();
    let mut after = before.clone();
    after["board"]["components"][0]["x"] = json!(12.5);
    after["board"]["components"][1]["locked"] = json!(true);
    let p = call("proposal.between", &json!({ "title": "Tidy", "before": before, "after": after })).unwrap();
    assert_eq!(p["changes"].as_array().unwrap().len(), 2);
    let first = &p["changes"][0]["id"];
    let got = call("proposal.apply", &json!({ "project": before, "proposal": p, "accept": [first], "base": before })).unwrap();
    assert_eq!(got["project"]["board"]["components"][0]["x"], json!(12.5));
    assert_eq!(got["project"]["board"]["components"][1], before["board"]["components"][1]);
    assert_eq!(got["skipped"], json!([]));
}

#[test]
fn zones_are_poured_through_the_surface() {
    let mut project = call("board.sync", &json!({ "project": example() })).unwrap()["project"].clone();
    // Without a net there is nothing the copper would have to reach.
    let square = json!([[10.0, 10.0], [15.0, 10.0], [15.0, 15.0], [10.0, 15.0]]);
    project["board"]["zones"] = json!([{ "id": "z1", "net": "", "layer": 1, "outline": square }]);
    let poured = call("board.pour", &json!({ "project": project })).unwrap();
    assert_eq!((&poured[0]["zone"], &poured[0]["net"], &poured[0]["layer"]), (&json!("z1"), &json!(""), &json!(1)));
    let areas = poured[0]["areas"].as_array().unwrap();
    assert!(areas.len() == 1 && areas[0]["outline"].as_array().unwrap().len() >= 4 && areas[0].get("holes").is_none(), "{poured}");
    // The check computes the copper anyway and gives it along when asked.
    let report = call("board.drc", &json!({ "project": project, "copper": true })).unwrap();
    assert_eq!(report["copper"], poured);
    assert!(call("board.drc", &json!({ "project": project })).unwrap().get("copper").is_none());
}

#[test]
fn renumbering_is_a_proposal_of_one_change() {
    let mut project = call("board.sync", &json!({ "project": example() })).unwrap()["project"].clone();
    // The components in a row, the last one first.
    let count = project["board"]["components"].as_array().unwrap().len();
    for (i, c) in project["board"]["components"].as_array_mut().unwrap().iter_mut().enumerate() {
        c["x"] = json!(5.0 * (count - i) as f64);
        c["y"] = json!(10.0);
    }
    let p = call("board.renumber", &json!({ "project": project })).unwrap();
    assert_eq!(p["changes"].as_array().unwrap().len(), 1);
    let got = call("proposal.apply", &json!({ "project": project, "proposal": p, "base": project })).unwrap()["project"].clone();
    // The schematic says the same as the board, and doing it again changes nothing.
    let report = call("board.sync", &json!({ "project": got })).unwrap()["report"].clone();
    assert!(["added", "removed", "changed"].iter().all(|k| report[k] == json!([])), "{report}");
    let again = call("board.renumber", &json!({ "project": got })).unwrap();
    assert_eq!(again["changes"], json!([]));
}

/// The example with its board, a second layout twice as thin and further to the right, and a
/// configuration on it that goes without D1: one of the two LEDs of a sheet that is used twice.
fn two_layouts() -> (Value, String) {
    let mut project = call("board.sync", &json!({ "project": example() })).unwrap()["project"].clone();
    let mut second = project["board"].clone();
    second["stackup"]["thickness"] = json!(0.8);
    for c in second["components"].as_array_mut().unwrap() {
        c["x"] = json!(c["x"].as_f64().unwrap() + 100.0);
    }
    let led = second["components"].as_array().unwrap().iter().find(|c| c["ref"] == "D1").unwrap()["source"].as_str().unwrap().to_string();
    project["layouts"] = json!([{ "id": "l1", "board": second }]);
    project["configurations"] = json!([{ "id": "lite", "name": "Lite", "layout": "l1", "fitted": { &led: false } }]);
    // Through the model, so that equal projects are equal JSON.
    let project: Project = serde_json::from_value(project).unwrap();
    (serde_json::to_value(project).unwrap(), led)
}

#[test]
fn commands_see_the_project_as_the_configuration_does() {
    let (project, _) = two_layouts();
    let plain = |cmd: &str| call(cmd, &json!({ "project": project })).unwrap();
    let lite = |cmd: &str| call(cmd, &json!({ "project": project, "config": "lite" })).unwrap();

    // The parts lists: D1 is missing, D2 from the same sheet is not.
    assert!(plain("export.bomCsv").as_str().unwrap().contains("D1"));
    let bom = lite("export.bomCsv");
    assert!(!bom.as_str().unwrap().contains("D1") && bom.as_str().unwrap().contains("D2"), "{bom}");
    let count = |rows: &Value| rows.as_array().unwrap().iter().map(|r| r["qty"].as_u64().unwrap()).sum::<u64>();
    assert_eq!(count(&plain("bom")), count(&lite("bom")) + 1);
    let marked = |v: &Value| v.as_str().unwrap().matches("dnp").count();
    assert_eq!((marked(&plain("export.kicadNetlist")), marked(&lite("export.kicadNetlist"))), (0, 1));
    let unfitted = |v: Value| v["components"].as_array().unwrap().iter().filter(|c| c["dnp"] == true).map(|c| c["ref"].clone()).collect::<Vec<_>>();
    assert_eq!((unfitted(plain("netlist")), unfitted(lite("netlist"))), (vec![], vec![json!("D1")]));

    // The board: the second layout, with the pads of D1 still on it.
    let (a, b) = (plain("board.pads"), lite("board.pads"));
    let (a, b) = (a.as_array().unwrap(), b.as_array().unwrap());
    assert_eq!(a.len(), b.len());
    assert!(a.iter().zip(b).all(|(a, b)| (b["x"].as_f64().unwrap() - a["x"].as_f64().unwrap() - 100.0).abs() < 1e-9));
    assert_ne!(plain("board.drc")["issues"], lite("board.drc")["issues"], "checked where it is");
    let pcb = lite("export.kicadPcb");
    assert!(pcb.as_str().unwrap().contains("(thickness 0.8)") && marked(&pcb) == 1);
    assert_eq!(marked(&plain("export.kicadPcb")), 0);

    let err = call("board.drc", &json!({ "project": project, "config": "nope" })).unwrap_err();
    assert_eq!(err, "the project has no configuration 'nope'");
}

#[test]
fn commands_change_only_the_layout_of_the_configuration() {
    let (project, _) = two_layouts();
    let same = call("board.sync", &json!({ "project": project, "config": "lite" })).unwrap();
    assert_eq!(same["project"], project, "already in step");

    let mut fewer = project.clone();
    fewer["layouts"][0]["board"]["components"].as_array_mut().unwrap().remove(0);
    let synced = call("board.sync", &json!({ "project": fewer, "config": "lite" })).unwrap();
    assert_eq!(synced["report"]["added"].as_array().unwrap().len(), 1);
    assert_eq!(synced["project"]["board"], project["board"]);
    assert_eq!(synced["project"]["layouts"][0]["board"]["components"].as_array().unwrap().len(), project["board"]["components"].as_array().unwrap().len());

    let zone = json!([{ "id": "z1", "net": "GND", "layer": 1, "outline": [[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]] }]);
    fewer["layouts"][0]["board"]["zones"] = zone;
    let pour = |args: Value| call("board.pour", &args).unwrap().as_array().unwrap().len();
    assert_eq!((pour(json!({ "project": fewer })), pour(json!({ "project": fewer, "config": "lite" }))), (0, 1));

    let mut named = project.clone();
    named["layouts"][0]["board"]["name"] = json!("Small");
    named["layouts"][0]["board"]["omitted"] = json!(["/|p1"]);
    let text = call("export.kicadPcb", &json!({ "project": named, "config": "lite" })).unwrap();
    let back = call("import.kicadPcb", &json!({ "project": named, "config": "lite", "text": text })).unwrap()["project"].clone();
    assert_eq!(back["board"], project["board"]);
    let (then, now) = (&named["layouts"][0]["board"], &back["layouts"][0]["board"]);
    assert_eq!((&now["name"], &now["omitted"], &now["stackup"]["thickness"]), (&then["name"], &then["omitted"], &json!(0.8)));
    assert_eq!(back["configurations"], project["configurations"]);
}

#[test]
fn a_proposal_for_a_configuration_changes_its_layout() {
    let (before, _) = two_layouts();
    let mut after = before.clone();
    after["layouts"][0]["board"]["components"][0]["x"] = json!(12.5);
    let ask = |before: &Value, after: &Value| call("proposal.between", &json!({ "title": "Move", "before": before, "after": after, "config": "lite" }));
    let p = ask(&before, &after).unwrap();
    assert_eq!(p["changes"][0]["items"], json!(["c:C1"]), "an item of the layout and not the layout as a whole");
    assert_eq!(p["changes"].as_array().unwrap().len(), 1);
    let apply = |project: &Value| call("proposal.apply", &json!({ "project": project, "proposal": p, "base": before, "config": "lite" })).unwrap();
    assert_eq!(apply(&before), json!({ "project": after, "skipped": [] }));

    // Moved by hand in the meantime: that counts on this layout, and only on this one.
    let mut edited = before.clone();
    edited["board"]["components"][0]["x"] = json!(7.0);
    assert_eq!(apply(&edited)["skipped"], json!([]));
    edited["layouts"][0]["board"]["components"][0]["x"] = json!(8.0);
    assert_eq!(apply(&edited), json!({ "project": edited, "skipped": [p["changes"][0]["id"]] }));

    after["configurations"][0]["name"] = json!("Light");
    assert!(ask(&before, &after).is_err());
}

#[test]
fn only_a_sound_picture_is_shown() {
    let read = |kind: &str, file: &[u8]| call("picture.read", &json!({ "picture": { "kind": kind, "data": electura_core::base64::encode(file) } }));
    let chunk = |name: &[u8; 4], data: &[u8]| [&(data.len() as u32).to_be_bytes()[..], name, data, &[0; 4]].concat();
    let png = |more: Vec<u8>| [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0]), more, chunk(b"IDAT", &[0x78, 1, 1, 2, 0, 0xfd, 0xff, 0, 7, 0, 0, 0, 0]), chunk(b"IEND", b"")].concat();
    let plain = read("png", &png(vec![])).unwrap();
    assert_eq!((&plain["width"], &plain["kind"]), (&json!(1), &json!("png")));
    // Words in the file do not reach the window.
    assert_eq!(read("png", &png(chunk(b"tEXt", b"Comment\0<script>"))).unwrap()["data"], plain["data"]);
    assert!(read("jpeg", &png(vec![])).is_err());
    assert!(read("png", b"<svg onload='alert(1)'/>").is_err());
    assert!(read("svg", b"<svg/>").is_err());
}
