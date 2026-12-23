//! `electura`: the Electura core on the command line.

use electura_api::{call, COMMANDS};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
Electura command line

Usage:
  electura check <project.electura>                 Run the electrical rule check
  electura netlist <project> [-o file] [--json]     Write a KiCad netlist (.net), or JSON
  electura bom <project> [-o file] [--jlcpcb]       Write the bill of materials as CSV
  electura annotate <project> [--reset]             Number the parts (rewrites the file)
  electura import-kicad <root.kicad_sch> [-o file]  Convert a KiCad schematic to Electura
  electura export-kicad <project> [-o directory]    Write KiCad schematic files
  electura board <project> [-o file]                Bring the board in step with the schematic
  electura drc <project>                            Run the board's design rule check
  electura export-kicad-pcb <project> [-o file]     Write the board as a KiCad .kicad_pcb file
  electura import-kicad-pcb <project> <board.kicad_pcb> [-o file]
                                                    Replace the board by a KiCad one
  electura call <command> [json | @file]            Run any core command with JSON arguments
  electura call --list                              List the core commands

Without -o, output goes to standard output (or the current directory for export-kicad).";

struct Args {
    positional: Vec<String>,
    output: Option<String>,
    flags: Vec<String>,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut a = Args { positional: vec![], output: None, flags: vec![] };
    let mut it = raw.iter();
    while let Some(s) = it.next() {
        if s == "-o" || s == "--output" {
            a.output = Some(it.next().ok_or("-o needs a file name")?.clone());
        } else if s.starts_with("--") {
            a.flags.push(s.clone());
        } else {
            a.positional.push(s.clone());
        }
    }
    Ok(a)
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))
}

fn load_project(path: &str) -> Result<Value, String> {
    serde_json::from_str(&read(path)?).map_err(|e| format!("{path} is not an Electura project: {e}"))
}

fn emit(output: &Option<String>, text: &str) -> Result<(), String> {
    match output {
        Some(path) => std::fs::write(path, text).map_err(|e| format!("cannot write {path}: {e}")),
        None => {
            print!("{text}");
            Ok(())
        }
    }
}

fn text_of(v: Value) -> String {
    match v {
        Value::String(s) => s,
        other => serde_json::to_string_pretty(&other).unwrap_or_default() + "\n",
    }
}

fn run(raw: &[String]) -> Result<ExitCode, String> {
    let Some(cmd) = raw.first() else {
        println!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    };
    let args = parse_args(&raw[1..])?;
    let has = |f: &str| args.flags.iter().any(|x| x == f);
    let first = || args.positional.first().cloned().ok_or_else(|| format!("'{cmd}' needs a file.\n\n{USAGE}"));
    match cmd.as_str() {
        "help" | "--help" | "-h" => println!("{USAGE}"),
        "--version" | "version" => println!("electura {}", env!("CARGO_PKG_VERSION")),
        "check" => {
            let report = call("erc", &json!({ "project": load_project(&first()?)? }))?;
            for i in report["issues"].as_array().into_iter().flatten() {
                println!(
                    "{:7} {:24} {}  [{}]",
                    i["severity"].as_str().unwrap_or(""),
                    i["code"].as_str().unwrap_or(""),
                    i["message"].as_str().unwrap_or(""),
                    i["path"].as_str().unwrap_or("")
                );
            }
            let (errors, warnings) = (report["errors"].as_u64().unwrap_or(0), report["warnings"].as_u64().unwrap_or(0));
            println!("{errors} errors, {warnings} warnings");
            if errors > 0 {
                return Ok(ExitCode::from(1));
            }
        }
        "netlist" => {
            let project = load_project(&first()?)?;
            let name = if has("--json") { "netlist" } else { "export.kicadNetlist" };
            emit(&args.output, &text_of(call(name, &json!({ "project": project }))?))?;
        }
        "bom" => {
            let style = if has("--jlcpcb") { "jlcpcb" } else { "generic" };
            let csv = call("export.bomCsv", &json!({ "project": load_project(&first()?)?, "style": style }))?;
            emit(&args.output, &text_of(csv))?;
        }
        "annotate" => {
            let path = first()?;
            let res = call("annotate", &json!({ "project": load_project(&path)?, "reset": has("--reset") }))?;
            let text = serde_json::to_string_pretty(&res["project"]).map_err(|e| e.to_string())? + "\n";
            std::fs::write(&path, text).map_err(|e| format!("cannot write {path}: {e}"))?;
            println!("{} references changed", res["changed"]);
        }
        "import-kicad" => {
            let root = PathBuf::from(first()?);
            let dir = root.parent().map(Path::to_path_buf).unwrap_or_default();
            // Hand over every schematic in the folder; the importer reads the ones it needs.
            let mut files = BTreeMap::new();
            let entries = std::fs::read_dir(if dir.as_os_str().is_empty() { Path::new(".") } else { &dir })
                .map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("kicad_sch") {
                    if let (Some(name), Ok(text)) = (p.file_name().and_then(|n| n.to_str()), std::fs::read_to_string(&p)) {
                        files.insert(name.to_string(), text);
                    }
                }
            }
            let root_name = root.file_name().and_then(|n| n.to_str()).ok_or("bad file name")?;
            let res = call("import.kicadSchematic", &json!({ "files": files, "root": root_name }))?;
            for w in res["warnings"].as_array().into_iter().flatten() {
                eprintln!("note: {}", w.as_str().unwrap_or(""));
            }
            emit(&args.output, &(serde_json::to_string_pretty(&res["project"]).map_err(|e| e.to_string())? + "\n"))?;
        }
        "export-kicad" => {
            let files = call("export.kicadSchematic", &json!({ "project": load_project(&first()?)? }))?;
            let dir = PathBuf::from(args.output.clone().unwrap_or_else(|| ".".into()));
            std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            for f in files.as_array().into_iter().flatten() {
                let name = f["name"].as_str().unwrap_or("out.kicad_sch");
                // File names come from the project; keep them inside the chosen folder.
                let safe = Path::new(name).file_name().ok_or("bad file name in export")?;
                let path = dir.join(safe);
                std::fs::write(&path, f["text"].as_str().unwrap_or("")).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                println!("{}", path.display());
            }
        }
        "board" => {
            let path = first()?;
            let res = call("board.sync", &json!({ "project": load_project(&path)? }))?;
            let r = &res["report"];
            let count = |k: &str| r[k].as_array().map_or(0, Vec::len);
            println!("{} added, {} removed, {} changed", count("added"), count("removed"), count("changed"));
            for c in r["withoutFootprint"].as_array().into_iter().flatten() {
                println!("no footprint: {}", c.as_str().unwrap_or(""));
            }
            for c in r["unknownFootprint"].as_array().into_iter().flatten() {
                println!("footprint not found: {} ({})", c[0].as_str().unwrap_or(""), c[1].as_str().unwrap_or(""));
            }
            if r["unannotated"].as_u64().unwrap_or(0) > 0 {
                println!("{} parts are not numbered yet; run 'electura annotate' first", r["unannotated"]);
            }
            let text = serde_json::to_string_pretty(&res["project"]).map_err(|e| e.to_string())? + "\n";
            let target = args.output.clone().unwrap_or(path);
            std::fs::write(&target, text).map_err(|e| format!("cannot write {target}: {e}"))?;
        }
        "drc" => {
            let report = call("board.drc", &json!({ "project": load_project(&first()?)? }))?;
            for i in report["issues"].as_array().into_iter().flatten() {
                let at = match (i["x"].as_f64(), i["y"].as_f64()) {
                    (Some(x), Some(y)) => format!("  [{x:.2}, {y:.2} mm]"),
                    _ => String::new(),
                };
                println!("{:7} {:22} {}{}", i["severity"].as_str().unwrap_or(""), i["code"].as_str().unwrap_or(""), i["message"].as_str().unwrap_or(""), at);
            }
            let (errors, warnings) = (report["errors"].as_u64().unwrap_or(0), report["warnings"].as_u64().unwrap_or(0));
            println!("{errors} errors, {warnings} warnings, {} connections to route", report["ratsnest"]["unrouted"].as_u64().unwrap_or(0));
            if errors > 0 {
                return Ok(ExitCode::from(1));
            }
        }
        "export-kicad-pcb" => {
            let text = call("export.kicadPcb", &json!({ "project": load_project(&first()?)? }))?;
            emit(&args.output, &text_of(text))?;
        }
        "import-kicad-pcb" => {
            let path = first()?;
            let board = args.positional.get(1).ok_or_else(|| format!("'{cmd}' needs a project and a .kicad_pcb file.\n\n{USAGE}"))?;
            let res = call("import.kicadPcb", &json!({ "project": load_project(&path)?, "text": read(board)? }))?;
            for w in res["warnings"].as_array().into_iter().flatten() {
                eprintln!("note: {}", w.as_str().unwrap_or(""));
            }
            let text = serde_json::to_string_pretty(&res["project"]).map_err(|e| e.to_string())? + "\n";
            let target = args.output.clone().unwrap_or(path);
            std::fs::write(&target, text).map_err(|e| format!("cannot write {target}: {e}"))?;
        }
        "call" => {
            if has("--list") {
                for c in COMMANDS {
                    println!("{:26} {}", c.name, c.about);
                }
                return Ok(ExitCode::SUCCESS);
            }
            let name = first()?;
            let arg_text = match args.positional.get(1) {
                None => "{}".to_string(),
                Some(s) if s.starts_with('@') => read(&s[1..])?,
                Some(s) => s.clone(),
            };
            let value: Value = serde_json::from_str(&arg_text).map_err(|e| format!("arguments are not valid JSON: {e}"))?;
            emit(&args.output, &text_of(call(&name, &value)?))?;
        }
        other => return Err(format!("unknown command '{other}'.\n\n{USAGE}")),
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match run(&raw) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("electura: {e}");
            ExitCode::from(2)
        }
    }
}
