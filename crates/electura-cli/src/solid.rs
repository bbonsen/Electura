//! The board as a solid, for mechanical programs.

use crate::args::{config_id, write, Args, Outcome};
use crate::fab::now;
use crate::Verb;
use electura_api::{call, run_job};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb { name: "step", usage: &[("<project> [--config name] [--models=folder] [-o file.step]", "The board with its components as a STEP file; with the detailed models in a folder such as KiCad's 3dmodels")], run: step }];

fn step(args: &Args) -> Outcome {
    let project = args.project()?;
    let config = args.config.as_deref().map(|c| config_id(&project, c)).transpose()?;
    let mut request = json!({ "project": project, "config": config, "date": now() });
    if let Some(folder) = args.text("--models") {
        request["models"] = models(&request, Path::new(folder))?;
    }
    let reply = call("export.step", &request)?;
    let path = args.output.as_deref().or(reply["name"].as_str()).unwrap_or("board.step");
    write(path, reply["text"].as_str().unwrap_or(""))?;
    if request["models"].is_object() {
        let read = run_job("solid.models", &json!({ "files": request["models"].take() }), |_| {})?;
        let sizes = read["models"].as_object().into_iter().flatten().filter(|m| m.1["size"].is_array());
        request["sizes"] = sizes.map(|(file, m)| (file.clone(), m["size"].clone())).collect::<Map<_, _>>().into();
    }
    for c in call("solid.parts", &request)?["collisions"].as_array().into_iter().flatten() {
        eprintln!("collision: {}", c["message"].as_str().unwrap_or(""));
    }
    for note in reply["notes"].as_array().into_iter().flatten() {
        eprintln!("note: {}", note.as_str().unwrap_or(""));
    }
    println!("{path}: {} components on top, {} on the bottom", reply["parts"]["top"], reply["parts"]["bottom"]);
    Ok(ExitCode::SUCCESS)
}

/// The models the board asks for that are in the folder. Their names are paths within it.
fn models(request: &Value, folder: &Path) -> Result<Value, String> {
    if !folder.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    let wanted = call("solid.parts", request)?;
    let names = wanted["files"].as_array().into_iter().flatten().filter_map(Value::as_str);
    Ok(names.filter_map(|name| Some((name.to_string(), std::fs::read_to_string(folder.join(name)).ok()?.into()))).collect::<Map<_, _>>().into())
}
