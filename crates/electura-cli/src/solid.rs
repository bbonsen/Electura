//! The board as a solid, for mechanical programs.

use crate::args::{write, Args, Outcome};
use crate::fab::now;
use crate::Verb;
use electura_api::call;
use serde_json::{json, Value};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb { name: "step", usage: &[("<project> [configuration] [-o file.step]", "The board with its components as a STEP file")], run: step }];

/// The id of a configuration that goes by its name or its id.
fn configuration(project: &Value, wanted: &str) -> Result<Value, String> {
    let all = project["configurations"].as_array().into_iter().flatten();
    let found = all.into_iter().find(|c| c["id"] == wanted || c["name"] == wanted);
    Ok(found.ok_or_else(|| format!("the project has no configuration '{wanted}'"))?["id"].clone())
}

fn step(args: &Args) -> Outcome {
    let project = args.project()?;
    let config = args.positional.get(1).map(|c| configuration(&project, c)).transpose()?;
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
