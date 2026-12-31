//! Altium Designer files. They are binary: their contents travel as base64.

use crate::args::{arg, opt};
use crate::{Area, Command};
use electura_altium::File;
use electura_fab::base64;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "import.altiumProject",
            about: "{files: {path: base64}, root?} -> {project, warnings}: an Altium design (.PrjPcb with its .SchDoc and .PcbDoc), or a sheet or a board alone.",
            run: import_project,
        },
        Command { name: "import.altiumLibrary", about: "{data: base64, name} -> {symbols, footprints, warnings} of an Altium library (.SchLib or .PcbLib).", run: import_library },
    ],
    jobs: &[],
};

fn import_project(args: &Value) -> Result<Value, String> {
    let files: BTreeMap<String, String> = arg(args, "files")?;
    let read = files.iter().map(|(name, text)| base64::decode(text).map(|d| (name.as_str(), d)).map_err(|e| format!("{name}: {e}"))).collect::<Result<Vec<_>, _>>()?;
    let list: Vec<File> = read.iter().map(|(name, data)| File { name, data }).collect();
    let res = electura_altium::import_project(&list, opt::<String>(args, "root")?.as_deref())?;
    Ok(json!({ "project": res.project, "warnings": res.warnings }))
}

fn import_library(args: &Value) -> Result<Value, String> {
    let (data, name): (String, String) = (arg(args, "data")?, arg(args, "name")?);
    let l = electura_altium::import_library(&File { name: &name, data: &base64::decode(&data)? })?;
    Ok(json!({ "symbols": l.symbols, "footprints": l.footprints, "warnings": l.warnings }))
}
