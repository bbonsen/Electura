//! KiCad files, in and out.

use crate::args::{pretty, print_notes, read, text_of, write, Args, Outcome};
use crate::Verb;
use electura_api::call;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb {
        name: "import-kicad",
        usage: &[("<root.kicad_sch> [-o file]", "Convert a KiCad schematic to Electura"), ("<name.kicad_pro> [-o file]", "Convert a KiCad project: schematic, boards and rules")],
        run: import_schematic,
    },
    Verb {
        name: "export-kicad",
        usage: &[("<project> [--config name] [-o directory]", "Write KiCad schematic files"), ("<project> --all [-o directory]", "Write a KiCad project: schematic, boards and rules")],
        run: export_schematic,
    },
    Verb { name: "export-kicad-pcb", usage: &[("<project> [--config name] [-o file]", "Write the board as a KiCad .kicad_pcb file")], run: export_board },
    Verb {
        name: "import-kicad-rules",
        usage: &[("<project> <name.kicad_pro> [--config name] [-o file]", "Take the design rules and net classes of a KiCad project, and its .kicad_dru")],
        run: import_rules,
    },
    Verb { name: "import-kicad-pcb", usage: &[("<project> <board.kicad_pcb> [--config name] [-o file]", "Replace the board by a KiCad one")], run: import_board },
];

fn import_schematic(args: &Args) -> Outcome {
    let root = Path::new(args.file()?);
    let dir = root.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let whole = root.extension().is_some_and(|e| e == "kicad_pro");
    let wanted: &[&str] = if whole { &["kicad_sch", "kicad_pcb", "kicad_pro", "kicad_dru"] } else { &["kicad_sch"] };
    // Hand over every such file in the folder; the importer reads the ones it needs.
    let mut files = BTreeMap::new();
    collect(dir, "", wanted, &mut files)?;
    let root_name = root.with_extension("kicad_sch");
    let root_name = root_name.file_name().and_then(|n| n.to_str()).ok_or("bad file name")?;
    let res = call(if whole { "import.kicadProject" } else { "import.kicadSchematic" }, &json!({ "files": files, "root": root_name }))?;
    print_notes(&res);
    args.emit(&pretty(&res["project"])?)?;
    Ok(ExitCode::SUCCESS)
}

/// The files with these endings in a folder and in those below it, by their path in it.
fn collect(dir: &Path, inside: &str, wanted: &[&str], files: &mut BTreeMap<String, String>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?.flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        // Links are not followed, and a sheet is never this deep.
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if inside.matches('/').count() < 4 && !name.starts_with('.') {
                collect(&path, &format!("{inside}{name}/"), wanted, files).ok();
            }
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| wanted.contains(&e)) {
            if let Ok(text) = std::fs::read_to_string(&path) {
                files.insert(format!("{inside}{name}"), text);
            }
        }
    }
    Ok(())
}

fn export_schematic(args: &Args) -> Outcome {
    if args.has("--all") && args.config.is_some() {
        return Err("a KiCad project has every configuration, as variants: leave out --config".into());
    }
    let files = call(if args.has("--all") { "export.kicadProject" } else { "export.kicadSchematic" }, &args.request(json!({}))?)?;
    let dir = Path::new(args.output.as_deref().unwrap_or("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    for f in files.as_array().into_iter().flatten() {
        // File names come from the project; keep them inside the chosen folder.
        let safe = Path::new(f["name"].as_str().unwrap_or("out.kicad_sch")).file_name().ok_or("bad file name in export")?;
        let path = dir.join(safe).display().to_string();
        write(&path, f["text"].as_str().unwrap_or(""))?;
        println!("{path}");
    }
    Ok(ExitCode::SUCCESS)
}

fn export_board(args: &Args) -> Outcome {
    args.emit(&text_of(call("export.kicadPcb", &args.request(json!({}))?)?))?;
    Ok(ExitCode::SUCCESS)
}

fn import_rules(args: &Args) -> Outcome {
    let file = args.need(1, "a project and a .kicad_pro file")?;
    let custom = Path::new(file).with_extension("kicad_dru");
    let custom = custom.exists().then(|| read(&custom.display().to_string())).transpose()?;
    let res = call("import.kicadRules", &args.request(json!({ "text": read(file)?, "custom": custom }))?)?;
    print_notes(&res);
    args.save(&res["project"])?;
    Ok(ExitCode::SUCCESS)
}

fn import_board(args: &Args) -> Outcome {
    let board = args.need(1, "a project and a .kicad_pcb file")?;
    let res = call("import.kicadPcb", &args.request(json!({ "text": read(board)? }))?)?;
    print_notes(&res);
    args.save(&res["project"])?;
    Ok(ExitCode::SUCCESS)
}
