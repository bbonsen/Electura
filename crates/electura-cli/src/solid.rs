//! The board as a solid, for mechanical programs.

use crate::args::{config_id, write, Args, Outcome};
use crate::fab::now;
use crate::Verb;
use electura_api::call;
use serde_json::json;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb { name: "step", usage: &[("<project> [--config name] [-o file.step]", "The board with its components as a STEP file")], run: step }];

fn step(args: &Args) -> Outcome {
    let project = args.project()?;
    let config = args.config.as_deref().map(|c| config_id(&project, c)).transpose()?;
    let request = json!({ "project": project, "config": config, "date": now() });
    let reply = call("export.step", &request)?;
    let path = args.output.as_deref().or(reply["name"].as_str()).unwrap_or("board.step");
    write(path, reply["text"].as_str().unwrap_or(""))?;
    for c in call("solid.parts", &request)?["collisions"].as_array().into_iter().flatten() {
        eprintln!("collision: {}", c["message"].as_str().unwrap_or(""));
    }
    for note in reply["notes"].as_array().into_iter().flatten() {
        eprintln!("note: {}", note.as_str().unwrap_or(""));
    }
    println!("{path}: {} components on top, {} on the bottom", reply["parts"]["top"], reply["parts"]["bottom"]);
    Ok(ExitCode::SUCCESS)
}
