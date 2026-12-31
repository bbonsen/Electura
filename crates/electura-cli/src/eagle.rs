//! Eagle files, in and out.

use crate::args::{pretty, print_notes, write, Args, Outcome};
use crate::Verb;
use electura_api::call;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb {
        name: "import-eagle",
        usage: &[
            ("<name.sch | name.brd> [-o file]", "Convert an Eagle design: the schematic and the board beside it"),
            ("<name.lbr> [-o file]", "Convert an Eagle library: its symbols and footprints as JSON"),
        ],
        run: import,
    },
    Verb { name: "export-eagle", usage: &[("<project> [--config name] [-o directory]", "Write an Eagle schematic and board")], run: export },
];

/// The text of a file. An old Eagle file is not text; the importer says what it is.
fn read(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn import(args: &Args) -> Outcome {
    let file = Path::new(args.file()?);
    let name = |p: &Path| p.file_name().and_then(|n| n.to_str()).map(str::to_string).ok_or("bad file name");
    let ending = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ending == "lbr" {
        let stem = file.file_stem().and_then(|n| n.to_str()).ok_or("bad file name")?;
        let res = call("import.eagleLibrary", &json!({ "text": read(file)?, "name": stem }))?;
        print_notes(&res);
        args.emit(&pretty(&json!({ "symbols": res["symbols"], "footprints": res["footprints"] }))?)?;
        return Ok(ExitCode::SUCCESS);
    }
    let other = match ending.as_str() {
        "sch" => "brd",
        "brd" => "sch",
        _ => return Err("an Eagle file ends in .sch, .brd or .lbr".into()),
    };
    let mut files = Map::from_iter([(name(file)?, Value::String(read(file)?))]);
    // The two belong together, and have the same name.
    let beside = [file.with_extension(other), file.with_extension(other.to_uppercase())].into_iter().find(|p| p.is_file());
    if let Some(beside) = beside {
        files.insert(name(&beside)?, Value::String(read(&beside)?));
    }
    let res = call("import.eagleProject", &json!({ "files": files, "root": name(file)? }))?;
    print_notes(&res);
    args.emit(&pretty(&res["project"])?)?;
    Ok(ExitCode::SUCCESS)
}

fn export(args: &Args) -> Outcome {
    let res = call("export.eagleProject", &args.request(json!({}))?)?;
    print_notes(&res);
    let dir = Path::new(args.output.as_deref().unwrap_or("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    for f in res["files"].as_array().into_iter().flatten() {
        // File names come from the project; keep them inside the chosen folder.
        let safe = Path::new(f["name"].as_str().unwrap_or("out.sch")).file_name().ok_or("bad file name in export")?;
        let path = dir.join(safe).display().to_string();
        write(&path, f["text"].as_str().unwrap_or(""))?;
        println!("{path}");
    }
    Ok(ExitCode::SUCCESS)
}
