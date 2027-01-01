//! For who makes a plugin: put its description in, see what a user will be asked, and describe it for
//! a repository.

use crate::args::{pretty, read, write, Args, Outcome};
use crate::Verb;
use electura_api::call;
use electura_fab::base64;
use serde_json::{json, Value};
use std::path::Path;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "plugin",
    usage: &[
        ("show <file.wasm>", "What a plugin is, and what a user is asked before it is installed"),
        ("pack <plugin.json> <module.wasm> -o <file.wasm>", "Put the description into a WebAssembly module, which makes it a plugin"),
        ("release <file.wasm> [-o electura-plugin.json]", "What goes beside it in a repository, so that it can be installed from there"),
    ],
    run,
}];

fn run(args: &Args) -> Outcome {
    match args.need(0, "show, pack or release")? {
        "show" => {
            let path = args.need(1, "the file of a plugin")?;
            let opened = call("plugin.open", &json!({ "data": data(path)?, "source": format!("the file {}", name_of(path)) }))?;
            println!("{}", opened["question"].as_str().unwrap_or(""));
        }
        "pack" => {
            let (about, module) = (args.need(1, "the file plugin.json")?, args.need(2, "a WebAssembly module")?);
            let output = args.output.as_deref().ok_or("'plugin pack' needs -o and the name of the file to make")?;
            let packed = call("plugin.pack", &json!({ "plugin": read(about)?, "module": data(module)? }))?;
            std::fs::write(output, base64::decode(packed["data"].as_str().unwrap_or(""))?).map_err(|e| format!("cannot write {output}: {e}"))?;
        }
        "release" => {
            let path = args.need(1, "the file of a plugin")?;
            let text: Value = call("plugin.describe", &json!({ "data": data(path)?, "file": name_of(path) }))?;
            write(args.output.as_deref().unwrap_or("electura-plugin.json"), &pretty(&text)?)?;
        }
        other => return Err(format!("'plugin' can show, pack or release, not '{other}'")),
    }
    Ok(ExitCode::SUCCESS)
}

fn data(path: &str) -> Result<String, String> {
    std::fs::read(path).map(|d| base64::encode(&d)).map_err(|e| format!("cannot read {path}: {e}"))
}

fn name_of(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
