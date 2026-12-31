//! Automatic routing.

use crate::args::{Args, Outcome};
use crate::Verb;
use electura_api::run_job;
use serde_json::{json, Value};
use std::io::IsTerminal;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "route",
    usage: &[("<project> [net ...] [--redo] [--config name] [-o file]", "Route what is open on the board, or only these nets; --redo lays earlier automatic tracks anew")],
    run: route,
}];

fn route(args: &Args) -> Outcome {
    let nets = args.positional.get(1..).filter(|l| !l.is_empty());
    let watched = std::io::stderr().is_terminal();
    let request = args.request(json!({ "nets": nets, "redo": args.has("--redo") }))?;
    let result = run_job("autoroute.run", &request, |step| {
        if watched {
            let percent = step["progress"].as_f64().unwrap_or(0.0) * 100.0;
            eprint!("\r\x1b[K{percent:3.0}%  {}", step["message"].as_str().unwrap_or(""));
        }
    })?;
    if watched {
        eprint!("\r\x1b[K");
    }
    println!("{}: {}", result["title"].as_str().unwrap_or(""), result["summary"].as_str().unwrap_or(""));
    print_open(&result);
    args.save(&args.accept(&request, &result)?)?;
    Ok(ExitCode::SUCCESS)
}

/// What stayed open, one per line, with what is in the way.
pub fn print_open(result: &Value) {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    for open in result["report"]["open"].as_array().into_iter().flatten() {
        println!("  open: {}, {} to {}. {}", text(&open["net"]), text(&open["fromItem"]), text(&open["toItem"]), text(&open["why"]));
    }
}
