//! Automatic placement.

use crate::args::{Args, Outcome};
use crate::Verb;
use electura_api::run_job;
use serde_json::json;
use std::io::IsTerminal;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "place",
    usage: &[("<project> [component ...] [--current] [--config name] [-o file]", "Place the components of the board, or those named; --current improves what is there")],
    run: place,
}];

fn place(args: &Args) -> Outcome {
    let chosen = args.positional.get(1..).filter(|l| !l.is_empty());
    let start = if args.has("--current") { "current" } else { "fresh" };
    let watched = std::io::stderr().is_terminal();
    let request = args.request(json!({ "components": chosen, "start": start }))?;
    let result = run_job("place.run", &request, |step| {
        if watched {
            let percent = step["progress"].as_f64().unwrap_or(0.0) * 100.0;
            eprint!("\r\x1b[K{percent:3.0}%  {}", step["message"].as_str().unwrap_or(""));
        }
    })?;
    if watched {
        eprint!("\r\x1b[K");
    }
    println!("{}: {}", result["title"].as_str().unwrap_or(""), result["summary"].as_str().unwrap_or(""));
    args.save(&args.accept(&request, &result)?)?;
    Ok(ExitCode::SUCCESS)
}
