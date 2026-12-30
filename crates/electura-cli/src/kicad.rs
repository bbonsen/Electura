//! KiCad files, in and out.

use crate::args::{pretty, print_notes, read, text_of, write, Args, Outcome};
use crate::Verb;
use electura_api::call;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb { name: "import-kicad", usage: &[("<root.kicad_sch> [-o file]", "Convert a KiCad schematic to Electura")], run: import_schematic },
    Verb { name: "export-kicad", usage: &[("<project> [-o directory]", "Write KiCad schematic files")], run: export_schematic },
    Verb { name: "export-kicad-pcb", usage: &[("<project> [-o file]", "Write the board as a KiCad .kicad_pcb file")], run: export_board },
    Verb { name: "import-kicad-pcb", usage: &[("<project> <board.kicad_pcb> [-o file]", "Replace the board by a KiCad one")], run: import_board },
];

fn import_schematic(args: &Args) -> Outcome {
    let root = Path::new(args.file()?);
    let dir = root.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    // Hand over every schematic in the folder; the importer reads the ones it needs.
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("kicad_sch") {
            if let (Some(name), Ok(text)) = (p.file_name().and_then(|n| n.to_str()), std::fs::read_to_string(&p)) {
                files.insert(name.to_string(), text);
            }
        }
    }
    let root_name = root.file_name().and_then(|n| n.to_str()).ok_or("bad file name")?;
    let res = call("import.kicadSchematic", &json!({ "files": files, "root": root_name }))?;
    print_notes(&res);
    args.emit(&pretty(&res["project"])?)?;
    Ok(ExitCode::SUCCESS)
}

fn export_schematic(args: &Args) -> Outcome {
    let files = call("export.kicadSchematic", &json!({ "project": args.project()? }))?;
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
    args.emit(&text_of(call("export.kicadPcb", &json!({ "project": args.project()? }))?))?;
    Ok(ExitCode::SUCCESS)
}

fn import_board(args: &Args) -> Outcome {
    let board = args.need(1, "a project and a .kicad_pcb file")?;
    let res = call("import.kicadPcb", &json!({ "project": args.project()?, "text": read(board)? }))?;
    print_notes(&res);
    args.save(&res["project"])?;
    Ok(ExitCode::SUCCESS)
}
