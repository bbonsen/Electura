//! The board and its check.

use crate::args::{print_issues, Args, Outcome};
use crate::Verb;
use electura_api::call;
use serde_json::{json, Value};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb { name: "board", usage: &[("<project> [--config name | --all] [-o file]", "Bring the board in step with the schematic; --all does every layout")], run: board },
    Verb { name: "drc", usage: &[("<project> [--config name]", "Run the board's design rule check")], run: drc },
];

fn board(args: &Args) -> Outcome {
    let res = if args.has("--all") {
        if args.config.is_some() {
            return Err("--all is every layout: leave out --config".into());
        }
        call("config.sync", &args.request(json!({}))?)?
    } else {
        call("board.sync", &args.request(json!({}))?)?
    };
    for layout in res["layouts"].as_array().into_iter().flatten() {
        println!("{}:", layout["name"].as_str().unwrap_or(""));
        tell(&layout["report"]);
    }
    if !res["report"].is_null() {
        tell(&res["report"]);
    }
    args.save(&res["project"])?;
    Ok(ExitCode::SUCCESS)
}

/// What bringing a layout in step has changed, and what is still missing.
fn tell(r: &Value) {
    let count = |k: &str| r[k].as_array().map_or(0, Vec::len);
    println!("{} added, {} removed, {} changed", count("added"), count("removed"), count("changed"));
    for c in r["withoutFootprint"].as_array().into_iter().flatten() {
        println!("no footprint: {}", c.as_str().unwrap_or(""));
    }
    for c in r["unknownFootprint"].as_array().into_iter().flatten() {
        println!("footprint not found: {} ({})", c[0].as_str().unwrap_or(""), c[1].as_str().unwrap_or(""));
    }
    if r["unannotated"].as_u64().unwrap_or(0) > 0 {
        println!("{} parts are not numbered yet; run 'electura annotate' first", r["unannotated"]);
    }
}

fn drc(args: &Args) -> Outcome {
    let report = call("board.drc", &args.request(json!({}))?)?;
    let place = |i: &Value| match (i["x"].as_f64(), i["y"].as_f64()) {
        (Some(x), Some(y)) => format!("  [{x:.2}, {y:.2} mm]"),
        _ => String::new(),
    };
    let open = format!(", {} connections to route", report["ratsnest"]["unrouted"].as_u64().unwrap_or(0));
    Ok(print_issues(&report, 22, place, &open))
}
