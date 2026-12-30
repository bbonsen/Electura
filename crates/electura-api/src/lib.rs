//! Electura's command surface.
//!
//! Every capability of the core is reachable as a named command that takes a JSON object and
//! returns JSON. The web UI calls these through WebAssembly, the CLI through `electura call`,
//! and they are the tools the assistant works with: whatever a person can do through the
//! commands, an assistant from any provider can do the same way. Nothing here touches the file
//! system or the network; the host passes file contents and fetched data in.

use electura_core::{annotate, board, bom, bus, drc, erc, export, libcheck, netlist, Footprint, Project, Symbol};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// A command with a one-line description, as listed by `electura call --list`.
pub struct Command {
    pub name: &'static str,
    pub about: &'static str,
}

pub const COMMANDS: &[Command] = &[
    Command { name: "version", about: "Version of the core." },
    Command { name: "commands", about: "List the commands with their descriptions." },
    Command { name: "project.new", about: "{name} -> an empty project." },
    Command { name: "library.builtin", about: "All built-in symbols." },
    Command { name: "symbol.box", about: "{spec} -> a box symbol generated from a pin table." },
    Command { name: "netlist", about: "{project} -> nets, components and sheet instances." },
    Command { name: "erc", about: "{project} -> electrical rule check: issues plus the netlist." },
    Command { name: "annotate", about: "{project, reset?} -> {project, changed}: number the parts." },
    Command { name: "bom", about: "{project} -> bill of materials rows." },
    Command { name: "board.sync", about: "{project} -> {project, report}: bring the board in step with the schematic." },
    Command { name: "board.drc", about: "{project} -> {issues, errors, warnings, ratsnest}: the design rule check." },
    Command { name: "export.kicadPcb", about: "{project} -> text of a .kicad_pcb file." },
    Command { name: "import.kicadPcb", about: "{text, project} -> {project, warnings}: replace the board by a KiCad one." },
    Command { name: "board.pads", about: "{project} -> every pad at its place on the board, with its net." },
    Command { name: "footprint.generate", about: "{name} -> the standard footprint with this name, or null." },
    Command { name: "footprint.catalog", about: "The standard footprints on offer." },
    Command { name: "footprint.suggest", about: "{prefix, pads} -> likely footprint names for a component." },
    Command { name: "footprint.wizard", about: "{spec: {kind: chip|dual|quad|grid|header|dip, pins, pitch, …}} -> footprint from the dimensions of a land pattern." },
    Command { name: "footprint.check", about: "{footprint, pins?: [number]} -> findings about a footprint, also against the pins of its symbol." },
    Command { name: "symbol.check", about: "{symbol} -> findings about a symbol." },
    Command { name: "bus.members", about: "{text} -> member net names of a bus name, or null." },
    Command { name: "export.bomCsv", about: "{project, style?: generic|jlcpcb} -> CSV text." },
    Command { name: "export.kicadNetlist", about: "{project} -> KiCad netlist (.net) text." },
    Command { name: "export.kicadSchematic", about: "{project} -> [{name, text}] KiCad schematic files." },
    Command { name: "export.kicadSymbols", about: "{symbols} -> .kicad_sym library text." },
    Command { name: "import.kicadSymbols", about: "{text, name} -> symbols of a .kicad_sym library." },
    Command { name: "import.kicadSchematic", about: "{files: {name: text}, root?} -> {project, warnings}." },
    Command { name: "import.kicadFootprint", about: "{text, library} -> footprint of a .kicad_mod file." },
    Command { name: "export.kicadFootprint", about: "{footprint} -> text of a .kicad_mod file." },
    Command { name: "import.easyeda", about: "{json} -> {symbol, footprint, warnings} from an EasyEDA/LCSC component." },
    Command { name: "lcsc.componentUrl", about: "{id} -> URL that returns the component data of an LCSC part." },
    Command { name: "lcsc.searchUrl", about: "{query, limit?} -> URL of the part search." },
    Command { name: "lcsc.parseSearch", about: "{json} -> search hits." },
];

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    let v = args.get(key).ok_or_else(|| format!("missing argument '{key}'"))?;
    serde_json::from_value(v.clone()).map_err(|e| format!("argument '{key}': {e}"))
}

fn opt<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|e| format!("argument '{key}': {e}")),
    }
}

fn out<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

fn file_stem(name: &str) -> &str {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    base.rsplit_once('.').map_or(base, |(stem, _)| stem)
}

fn base_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// The top sheet among a set of KiCad schematic files: the one no other file refers to.
fn kicad_root(files: &BTreeMap<String, String>) -> Option<&String> {
    let referenced = |name: &str| {
        let needle = format!("\"{}\"", base_name(name));
        files.iter().any(|(other, text)| other != name && text.contains("Sheetfile") && text.contains(&needle))
    };
    files.keys().find(|n| !referenced(n)).or_else(|| files.keys().next())
}

/// Run a command.
pub fn call(cmd: &str, args: &Value) -> Result<Value, String> {
    match cmd {
        "version" => Ok(json!(env!("CARGO_PKG_VERSION"))),
        "commands" => Ok(json!(COMMANDS.iter().map(|c| json!({"name": c.name, "about": c.about})).collect::<Vec<_>>())),
        "project.new" => out(Project::new(&opt::<String>(args, "name")?.unwrap_or_else(|| "Untitled".into()))),
        "library.builtin" => out(electura_library::builtin()),
        "symbol.box" => out(electura_library::box_symbol(&arg(args, "spec")?)),
        "netlist" => out(netlist::netlist(&arg::<Project>(args, "project")?)),
        "erc" => out(erc::check(&arg::<Project>(args, "project")?)),
        "annotate" => {
            let mut project: Project = arg(args, "project")?;
            let changed = annotate::annotate(&mut project, opt(args, "reset")?.unwrap_or(false));
            Ok(json!({ "project": project, "changed": changed }))
        }
        "bom" => out(bom::bom(&netlist::netlist(&arg::<Project>(args, "project")?))),
        "board.sync" => {
            let mut project: Project = arg(args, "project")?;
            let report = board::sync(&mut project, &electura_footprints::generate);
            Ok(json!({ "project": project, "report": report }))
        }
        "board.drc" => out(drc::check(&arg::<Project>(args, "project")?)),
        "export.kicadPcb" => out(electura_kicad::export_board(&arg::<Project>(args, "project")?)?),
        "import.kicadPcb" => {
            let mut project: Project = arg(args, "project")?;
            let warnings = electura_kicad::import_board(&arg::<String>(args, "text")?, &mut project)?;
            Ok(json!({ "project": project, "warnings": warnings }))
        }
        "board.pads" => {
            let project: Project = arg(args, "project")?;
            out(board::placed_pads(&project, &netlist::netlist(&project)))
        }
        "footprint.generate" => out(electura_footprints::generate(&arg::<String>(args, "name")?)),
        "footprint.catalog" => out(electura_footprints::catalog()),
        "footprint.suggest" => {
            out(electura_footprints::suggest(&arg::<String>(args, "prefix")?, opt(args, "pads")?.unwrap_or(0)))
        }
        "footprint.wizard" => out(electura_footprints::wizard::build(&arg(args, "spec")?)?),
        "footprint.check" => out(libcheck::check_footprint(&arg::<Footprint>(args, "footprint")?, opt::<Vec<String>>(args, "pins")?.as_deref())),
        "symbol.check" => out(libcheck::check_symbol(&arg::<Symbol>(args, "symbol")?)),
        "bus.members" => out(bus::members(&arg::<String>(args, "text")?)),
        "export.bomCsv" => {
            let rows = bom::bom(&netlist::netlist(&arg::<Project>(args, "project")?));
            out(bom::bom_csv(&rows, &opt::<String>(args, "style")?.unwrap_or_else(|| "generic".into())))
        }
        "export.kicadNetlist" => {
            let project: Project = arg(args, "project")?;
            out(export::kicad_netlist(&netlist::netlist(&project), &project.name))
        }
        "export.kicadSchematic" => {
            let files = electura_kicad::export_schematic(&arg::<Project>(args, "project")?)?;
            Ok(json!(files.into_iter().map(|(name, text)| json!({"name": name, "text": text})).collect::<Vec<_>>()))
        }
        "export.kicadSymbols" => out(electura_kicad::export_symbol_lib(&arg::<Vec<Symbol>>(args, "symbols")?)),
        "import.kicadSymbols" => {
            out(electura_kicad::import_symbol_lib(&arg::<String>(args, "text")?, &arg::<String>(args, "name")?)?)
        }
        "import.kicadSchematic" => {
            let files: BTreeMap<String, String> = arg(args, "files")?;
            let root = match opt::<String>(args, "root")? {
                Some(r) => r,
                None => kicad_root(&files).cloned().ok_or("no schematic file given")?,
            };
            let text = files.get(&root).ok_or_else(|| format!("'{root}' is not among the given files"))?;
            let read = |path: &str| {
                files.get(path).or_else(|| files.iter().find(|(n, _)| base_name(n) == base_name(path)).map(|(_, t)| t)).cloned()
            };
            let res = electura_kicad::import_schematic(text, file_stem(&root), &read)?;
            Ok(json!({ "project": res.project, "warnings": res.warnings }))
        }
        "import.kicadFootprint" => {
            out(electura_kicad::import_footprint(&arg::<String>(args, "text")?, &arg::<String>(args, "library")?)?)
        }
        "export.kicadFootprint" => out(electura_kicad::export_footprint(&arg::<Footprint>(args, "footprint")?)),
        "import.easyeda" => out(electura_easyeda::convert_component(args.get("json").ok_or("missing argument 'json'")?)?),
        "lcsc.componentUrl" => out(electura_easyeda::component_url(&arg::<String>(args, "id")?)?),
        "lcsc.searchUrl" => out(electura_easyeda::search_url(&arg::<String>(args, "query")?, opt(args, "limit")?.unwrap_or(40))),
        "lcsc.parseSearch" => out(electura_easyeda::parse_search(args.get("json").ok_or("missing argument 'json'")?)?),
        other => Err(format!("unknown command '{other}'")),
    }
}

/// Run a request `{"cmd": ..., "args": {...}}` and return `{"ok": ...}` or `{"error": "..."}`.
pub fn call_json(request: &str) -> String {
    let reply = match serde_json::from_str::<Value>(request) {
        Err(e) => json!({ "error": format!("invalid request: {e}") }),
        Ok(req) => {
            let cmd = req.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
            let empty = json!({});
            match call(cmd, req.get("args").unwrap_or(&empty)) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "error": e }),
            }
        }
    };
    reply.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_command_is_implemented() {
        for c in COMMANDS {
            if let Err(e) = call(c.name, &json!({})) {
                assert!(!e.starts_with("unknown command"), "{} is listed but not implemented", c.name);
            }
        }
    }

    #[test]
    fn place_wire_check_round_trip() {
        let lib: Vec<Symbol> = serde_json::from_value(call("library.builtin", &json!({})).unwrap()).unwrap();
        let r = lib.iter().find(|s| s.id == "builtin:R").expect("the library has a resistor");
        let mut project = Project::new("Demo");
        project.symbols.insert(r.id.clone(), r.clone());
        let reply = call_json(&json!({"cmd": "erc", "args": {"project": project}}).to_string());
        assert!(reply.starts_with("{\"ok\""), "{reply}");
        assert!(call_json("{\"cmd\":\"nope\"}").contains("unknown command"));
        assert!(call_json("not json").contains("invalid request"));
    }

    #[test]
    fn finds_the_kicad_root_sheet() {
        let mut files = BTreeMap::new();
        files.insert("amp.kicad_sch".to_string(), "(kicad_sch)".to_string());
        files.insert("main.kicad_sch".to_string(), "(kicad_sch (sheet (property \"Sheetfile\" \"amp.kicad_sch\")))".to_string());
        assert_eq!(kicad_root(&files).unwrap(), "main.kicad_sch");
    }
}
