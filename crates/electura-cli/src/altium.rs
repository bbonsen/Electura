//! Altium Designer files.

use crate::args::{pretty, print_notes, Args, Outcome};
use crate::Verb;
use electura_api::call;
use electura_fab::base64;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb {
        name: "import-altium",
        usage: &[
            ("<design.PrjPcb> [-o file]", "Convert an Altium design: its sheets and its board"),
            ("<sheet.SchDoc|board.PcbDoc> [-o file]", "Convert one sheet with those below it, or a board alone"),
        ],
        run: import,
    },
    Verb { name: "export-altium", usage: &[("<project> [--config name] [-o directory]", "Write a project for Altium: sheets and board")], run: export },
];

/// The endings of the files that a design is made of.
const WANTED: [&str; 4] = ["prjpcb", "schdoc", "pcbdoc", "harness"];

fn import(args: &Args) -> Outcome {
    let root = Path::new(args.file()?);
    let dir = root.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = root.file_name().and_then(|n| n.to_str()).ok_or("bad file name")?;
    let mut files = BTreeMap::new();
    collect(dir, "", &mut files)?;
    // Whatever its ending: what was asked for is read, or it is said why not.
    files.insert(name.to_string(), base64::encode(&std::fs::read(root).map_err(|e| format!("cannot read {}: {e}", root.display()))?));
    let res = call("import.altiumProject", &json!({ "files": files, "root": name }))?;
    print_notes(&res);
    args.emit(&pretty(&res["project"])?)?;
    Ok(ExitCode::SUCCESS)
}

fn export(args: &Args) -> Outcome {
    let res = call("export.altiumProject", &args.request(json!({}))?)?;
    print_notes(&res);
    let dir = Path::new(args.output.as_deref().unwrap_or("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    for f in res["files"].as_array().into_iter().flatten() {
        // File names come from the project; keep them inside the chosen folder.
        let safe = Path::new(f["name"].as_str().unwrap_or("")).file_name().ok_or("bad file name in export")?;
        let path = dir.join(safe);
        std::fs::write(&path, base64::decode(f["data"].as_str().unwrap_or(""))?).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!("{}", path.display());
    }
    Ok(ExitCode::SUCCESS)
}

/// The files of a design in a folder and in those below it, by their path in it.
fn collect(dir: &Path, inside: &str, files: &mut BTreeMap<String, String>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?.flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        // Links are not followed. Altium keeps its own copies in folders called History.
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if inside.matches('/').count() < 4 && !name.starts_with('.') && !matches!(name.as_str(), "History" | "__Previews") {
                collect(&path, &format!("{inside}{name}/"), files).ok();
            }
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| WANTED.contains(&e.to_lowercase().as_str())) {
            if let Ok(data) = std::fs::read(&path) {
                files.insert(format!("{inside}{name}"), base64::encode(&data));
            }
        }
    }
    Ok(())
}
