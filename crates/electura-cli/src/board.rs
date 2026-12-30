//! The board and its check.

use crate::args::{print_issues, Args, Outcome};
use crate::Verb;
use electura_api::call;
use serde_json::{json, Value};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb { name: "board", usage: &[("<project> [-o file]", "Bring the board in step with the schematic")], run: board },
    Verb { name: "drc", usage: &[("<project>", "Run the board's design rule check")], run: drc },
];

fn board(args: &Args) -> Outcome {
    let res = call("board.sync", &json!({ "project": args.project()? }))?;
    let r = &res["report"];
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
    args.save(&res["project"])?;
    Ok(ExitCode::SUCCESS)
}

fn drc(args: &Args) -> Outcome {
    let report = call("board.drc", &json!({ "project": args.project()? }))?;
    let place = |i: &Value| match (i["x"].as_f64(), i["y"].as_f64()) {
        (Some(x), Some(y)) => format!("  [{x:.2}, {y:.2} mm]"),
        _ => String::new(),
    };
    let open = format!(", {} connections to route", report["ratsnest"]["unrouted"].as_u64().unwrap_or(0));
    Ok(print_issues(&report, 22, place, &open))
}
