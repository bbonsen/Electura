//! Placement and routing together, with the real placer and router.

#[path = "../../electura-autoroute/tests/common/mod.rs"]
mod common;

use common::*;
use electura_api::{call, run_job};
use electura_core::*;
use serde_json::{json, Value};

/// Net A has to get from the left to the right through a gap in a wall, on a board with one layer.
/// R3 stands in the gap: there is no way past it, however often the board is routed.
fn gate() -> Project {
    let mut d = designs::Design::new("Gate");
    d.r("R1", "1k", "X", "A");
    d.r("R2", "1k", "A", "Y");
    d.r("R3", "1k", "V", "W");
    let mut p = d.board(&designs::rect(40.0, 20.0));
    for (reference, x) in [("R1", 8.0), ("R2", 32.0), ("R3", 20.0)] {
        let c = designs::component(&mut p, reference);
        (c.x, c.y) = (x, 10.0);
    }
    let b = board_mut(&mut p);
    b.stackup.copper.truncate(1);
    let wall = |id: &str, y1: f64, y2: f64| Keepout { id: id.into(), outline: vec![[19.0, y1], [21.0, y1], [21.0, y2], [19.0, y2]], tracks: true, vias: true, ..Default::default() };
    b.keepouts = vec![wall("k1", 0.0, 9.2), wall("k2", 10.8, 20.0)];
    p
}

fn request(p: &Project, more: Value) -> Value {
    let mut args = json!({ "project": p });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    args
}

/// Run it, and check what holds for every result: no new fault, nothing locked or drawn has changed,
/// not one connection more open, and the changes make exactly the board that is shown.
fn run(p: &Project, more: Value) -> (Project, Value) {
    let result = run_job("autoboard.run", &request(p, more.clone()), |_| {}).unwrap();
    let after: Project = serde_json::from_value(result["project"].clone()).unwrap();
    holds(p, &after, more["drawn"] == true);
    assert_eq!(result["report"]["open"].as_array().unwrap().len(), open(&after));
    let applied = call("proposal.apply", &json!({ "project": p, "proposal": result, "base": p })).unwrap();
    assert_eq!(applied, json!({ "project": result["project"], "skipped": [] }));
    (after, result)
}

fn holds(p: &Project, after: &Project, drawn: bool) {
    let known = faults(p);
    let new: Vec<String> = faults(after).into_iter().filter(|f| !known.contains(f)).collect();
    assert_eq!(new, Vec::<String>::new());
    assert!(open(after) <= open(p));
    let (a, b) = (board(p), board(after));
    for c in a.components.iter().filter(|c| c.locked || c.free) {
        assert!(b.components.contains(c), "{} has changed", c.reference);
    }
    assert!(a.tracks.iter().filter(|t| t.locked || !t.auto && !drawn).all(|t| b.tracks.contains(t)));
    assert!(a.vias.iter().filter(|v| v.locked || !v.auto && !drawn).all(|v| b.vias.contains(v)));
    // Beside places, tracks and vias nothing is different.
    let mut same = after.clone();
    let s = board_mut(&mut same);
    (s.tracks, s.vias) = (a.tracks.clone(), a.vias.clone());
    for (c, was) in s.components.iter_mut().zip(&a.components) {
        (c.x, c.y, c.rot) = (was.x, was.y, was.rot);
    }
    assert_eq!(same, *p);
}

/// Whichever change is accepted alone, no fault comes of it.
fn each_change_holds(p: &Project, result: &Value) {
    let known = faults(p);
    for change in result["changes"].as_array().unwrap() {
        let applied = call("proposal.apply", &json!({ "project": p, "proposal": result, "base": p, "accept": [change["id"]] })).unwrap();
        let part: Project = serde_json::from_value(applied["project"].clone()).unwrap();
        assert_eq!(faults(&part).into_iter().filter(|f| !known.contains(f)).collect::<Vec<_>>(), Vec::<String>::new(), "{}", change["text"]);
    }
}

fn moved(result: &Value) -> Vec<&str> {
    result["report"]["moved"].as_array().unwrap().iter().map(|m| m["ref"].as_str().unwrap()).collect()
}

/// Route a board again and again, until that gives nothing more.
fn routed_only(p: &Project) -> Project {
    let mut best = p.clone();
    loop {
        let r = run_job("autoroute.run", &json!({ "project": best }), |_| {}).unwrap();
        let next: Project = serde_json::from_value(r["project"].clone()).unwrap();
        if open(&next) >= open(&best) {
            return best;
        }
        best = next;
    }
}

#[test]
fn a_component_in_the_way_makes_room() {
    let p = gate();
    assert_eq!((open(&p), open(&routed_only(&p)), faults(&p).len()), (1, 1, 0), "the router alone finds no way");
    let (after, result) = run(&p, json!({}));
    assert_eq!((open(&after), moved(&result)), (0, vec!["R3"]));
    assert!(result["report"]["moved"][0]["by"].as_f64().unwrap() <= 2.0);
    assert!(result["summary"].as_str().unwrap().contains("R3 was moved by"), "{}", result["summary"]);
}

#[test]
fn it_stays_when_it_is_locked_or_nothing_may_move() {
    let p = gate();
    let mut locked = p.clone();
    designs::component(&mut locked, "R3").locked = true;
    for (p, options) in [(&locked, json!({ "effort": 0.1 })), (&p, json!({ "within": 0 })), (&p, json!({ "components": ["R1"], "effort": 0.1 }))] {
        let (after, result) = run(p, options.clone());
        assert_eq!((open(&after), &after), (1, p), "{options}");
        let blockers = result["report"]["open"][0]["blockers"].to_string();
        assert!(blockers.contains("c:R3") || blockers.contains("k:k"), "{blockers}");
    }
}

#[test]
fn a_track_drawn_by_hand_keeps_its_component_unless_it_may_change() {
    let mut p = gate();
    // From a pad of R3 to the left, away from the wall.
    let pad = electura_core::board::placed_pads(&p, &netlist::netlist(&p)).into_iter().find(|x| x.reference == "R3" && x.net == "V").map(|x| [x.x, x.y]).unwrap();
    board_mut(&mut p).tracks.push(Track { id: "t1".into(), net: "V".into(), width: 0.25, pts: vec![pad, [15.0, pad[1]]], ..Default::default() });
    let (after, result) = run(&p, json!({ "effort": 0.1 }));
    assert_eq!((open(&after), moved(&result).contains(&"R3")), (1, false));
    let (after, result) = run(&p, json!({ "drawn": true }));
    assert_eq!((open(&after), moved(&result)), (0, vec!["R3"]));
}

#[test]
fn from_a_parked_board_to_a_finished_one_and_every_change_holds_by_itself() {
    let mut p = board_of("blinky");
    board_mut(&mut p).components.iter_mut().for_each(|c| c.y += 60.0);
    let kept = board(&p).components[0].reference.clone();
    designs::lock(&mut p, &kept, 12.0, 12.0, 0.0);
    let (after, result) = run(&p, json!({ "effort": 0.1 }));
    assert_eq!((open(&after), result["report"]["unplaced"].as_array().unwrap().len()), (0, 0));
    assert_eq!(result["report"]["placed"].as_array().unwrap().len(), board(&p).components.len() - 1);
    each_change_holds(&p, &result);
    // On the finished board there is nothing left to do.
    let (same, again) = run(&after, json!({}));
    assert_eq!((same, again["changes"].as_array().unwrap().len()), (after, 0));
}

#[test]
fn stopped_half_way_it_leaves_a_sound_board() {
    let p = gate();
    for steps in [1, 5, 20] {
        let job = call("job.start", &json!({ "cmd": "autoboard.run", "args": request(&p, json!({})) })).unwrap()["job"].clone();
        for _ in 0..steps {
            if call("job.step", &json!({ "job": job, "budgetMs": 1 })).unwrap()["done"] == true {
                return;
            }
        }
        let result = call("job.cancel", &json!({ "job": job, "keep": true })).unwrap()["result"].clone();
        if !result.is_null() {
            holds(&p, &serde_json::from_value(result["project"].clone()).unwrap(), false);
        }
    }
}

#[test]
fn a_configuration_gets_its_own_layout() {
    let mut p = serde_json::to_value(gate()).unwrap();
    p["layouts"] = json!([{ "id": "l1", "board": p["board"] }]);
    p["configurations"] = json!([{ "id": "lite", "name": "Lite", "layout": "l1" }]);
    let result = run_job("autoboard.run", &json!({ "project": p, "config": "lite" }), |_| {}).unwrap();
    let after = call("proposal.apply", &json!({ "project": p, "proposal": result, "base": p, "config": "lite" })).unwrap()["project"].clone();
    assert_eq!(after["board"], p["board"], "the first layout is not touched");
    let unrouted = |config: Value| call("board.drc", &json!({ "project": after, "config": config })).unwrap()["ratsnest"]["unrouted"].clone();
    assert_eq!((unrouted(json!("lite")), unrouted(Value::Null)), (json!(0), json!(1)));
}

#[test]
fn bad_arguments_are_said_in_words() {
    let start = |args: Value| call("job.start", &json!({ "cmd": "autoboard.run", "args": args })).unwrap_err();
    assert_eq!(start(json!({})), "missing argument 'project'");
    let p = gate();
    assert!(start(request(&p, json!({ "place": "some" }))).starts_with("options: "));
    assert!(start(request(&p, json!({ "components": ["R77"] }))).contains("no component 'R77'"));
    assert!(start(request(&p, json!({ "within": -1 }))).contains("millimetres"));
}

/// Boards the router keeps something open on, however often it runs: what a board manufacturer can do
/// is not loosened, only what is in the way moves. `autoboard_kicad.rs` has KiCad look at the results.
fn hard(p: Project, options: Value) {
    let alone = open(&routed_only(&p));
    let (after, result) = run(&p, options);
    println!("{} | routed alone: {alone} open", result["summary"].as_str().unwrap());
    assert!(alone > 0, "the router does it alone");
    assert_eq!(open(&after), 0);
    assert!(!moved(&result).is_empty());
    each_change_holds(&p, &result);
}

#[test]
#[ignore = "about a minute in a release build"]
fn the_sensor_board_with_tracks_of_full_width() {
    let mut p = board_of("sensor");
    let rules = &mut board_mut(&mut p).rules;
    rules.min_track_width = rules.track_width;
    hard(p, json!({}));
}

#[test]
#[ignore = "about a minute in a release build"]
fn the_amplifier_with_one_copper_layer() {
    let mut p = board_of("amplifier");
    board_mut(&mut p).stackup.copper.truncate(1);
    hard(p, json!({ "within": 5 }));
}

#[test]
#[ignore = "about a minute in a release build"]
fn all_boards_from_parked_to_finished() {
    std::thread::scope(|s| {
        for (name, p) in designs::boards() {
            s.spawn(move || {
                let (after, result) = run(&p, json!({}));
                println!("{name}: {} {}", result["title"], result["summary"]);
                assert_eq!((open(&after), result["report"]["unplaced"].as_array().unwrap().len()), (0, 0), "{name}");
            });
        }
    });
}
