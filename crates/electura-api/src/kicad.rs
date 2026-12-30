//! KiCad files, in and out.

use crate::args::{arg, change, opt, out, project};
use crate::{Area, Command};
use electura_core::{export, netlist, Footprint, Project, Symbol};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const AREA: Area = Area {
    commands: &[
        Command { name: "export.kicadNetlist", about: "{project, config?} -> KiCad netlist (.net) text.", run: export_netlist },
        Command { name: "export.kicadSchematic", about: "{project} -> [{name, text}] KiCad schematic files.", run: export_schematic },
        Command { name: "import.kicadSchematic", about: "{files: {name: text}, root?} -> {project, warnings}.", run: import_schematic },
        Command { name: "export.kicadPcb", about: "{project, config?} -> text of a .kicad_pcb file.", run: |a| out(electura_kicad::export_board(&project(a)?)?) },
        Command { name: "import.kicadPcb", about: "{text, project, config?} -> {project, warnings}: replace the board by a KiCad one.", run: import_board },
        Command {
            name: "export.kicadSymbols",
            about: "{symbols} -> .kicad_sym library text.",
            run: |a| out(electura_kicad::export_symbol_lib(&arg::<Vec<Symbol>>(a, "symbols")?)),
        },
        Command {
            name: "import.kicadSymbols",
            about: "{text, name} -> symbols of a .kicad_sym library.",
            run: |a| out(electura_kicad::import_symbol_lib(&arg::<String>(a, "text")?, &arg::<String>(a, "name")?)?),
        },
        Command {
            name: "export.kicadFootprint",
            about: "{footprint} -> text of a .kicad_mod file.",
            run: |a| out(electura_kicad::export_footprint(&arg::<Footprint>(a, "footprint")?)),
        },
        Command {
            name: "import.kicadFootprint",
            about: "{text, library} -> footprint of a .kicad_mod file.",
            run: |a| out(electura_kicad::import_footprint(&arg::<String>(a, "text")?, &arg::<String>(a, "library")?)?),
        },
    ],
    jobs: &[],
};

fn file_stem(name: &str) -> &str {
    let base = base_name(name);
    base.rsplit_once('.').map_or(base, |(stem, _)| stem)
}

fn base_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// The top sheet among a set of KiCad schematic files: the one no other file refers to.
fn root_sheet(files: &BTreeMap<String, String>) -> Option<&String> {
    let referenced = |name: &str| {
        let needle = format!("\"{}\"", base_name(name));
        files.iter().any(|(other, text)| other != name && text.contains("Sheetfile") && text.contains(&needle))
    };
    files.keys().find(|n| !referenced(n)).or_else(|| files.keys().next())
}

fn export_netlist(args: &Value) -> Result<Value, String> {
    let project = project(args)?;
    out(export::kicad_netlist(&netlist::netlist(&project), &project.name))
}

fn export_schematic(args: &Value) -> Result<Value, String> {
    let files = electura_kicad::export_schematic(&arg::<Project>(args, "project")?)?;
    Ok(files.into_iter().map(|(name, text)| json!({ "name": name, "text": text })).collect())
}

fn import_schematic(args: &Value) -> Result<Value, String> {
    let files: BTreeMap<String, String> = arg(args, "files")?;
    let root = match opt::<String>(args, "root")? {
        Some(r) => r,
        None => root_sheet(&files).cloned().ok_or("no schematic file given")?,
    };
    let text = files.get(&root).ok_or_else(|| format!("'{root}' is not among the given files"))?;
    let read = |path: &str| files.get(path).or_else(|| files.iter().find(|(n, _)| base_name(n) == base_name(path)).map(|(_, t)| t)).cloned();
    let res = electura_kicad::import_schematic(text, file_stem(&root), &read)?;
    Ok(json!({ "project": res.project, "warnings": res.warnings }))
}

fn import_board(args: &Value) -> Result<Value, String> {
    let text: String = arg(args, "text")?;
    let (project, warnings) = change(args, |p| electura_kicad::import_board(&text, p))?;
    Ok(json!({ "project": project, "warnings": warnings }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_kicad_root_sheet() {
        let mut files = BTreeMap::new();
        files.insert("amp.kicad_sch".to_string(), "(kicad_sch)".to_string());
        files.insert("main.kicad_sch".to_string(), "(kicad_sch (sheet (property \"Sheetfile\" \"amp.kicad_sch\")))".to_string());
        assert_eq!(root_sheet(&files).unwrap(), "main.kicad_sch");
    }
}
