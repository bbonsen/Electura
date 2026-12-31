//! Placement and routing together.

use crate::args::{Args, Outcome};
use crate::autoroute::print_open;
use crate::Verb;
use electura_api::run_job;
use serde_json::json;
use std::io::IsTerminal;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "autoboard",
    usage: &[(
        "<project> [component ...] [--all|--none] [--within=mm] [--drawn] [--config name] [-o file]",
        "Place what waits beside the board (--all: everything anew, --none: nothing) and route it all; where a track finds no way, components move by up to 2 mm, or --within. Only the components named are placed or moved; --drawn: tracks drawn by hand may change",
    )],
    run,
}];

fn run(args: &Args) -> Outcome {
    let place = match (args.has("--all"), args.has("--none")) {
        (true, true) => return Err("--all and --none exclude each other".into()),
        (true, _) => "all",
        (_, true) => "none",
        _ => "waiting",
    };
    let chosen = args.positional.get(1..).filter(|l| !l.is_empty());
    let request = args.request(json!({ "components": chosen, "place": place, "within": args.number("--within")?, "drawn": args.has("--drawn") }))?;
    let watched = std::io::stderr().is_terminal();
    let result = run_job("autoboard.run", &request, |step| {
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
