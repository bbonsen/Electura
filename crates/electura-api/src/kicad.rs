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
        Command { name: "export.kicadProject", about: "{project} -> [{name, text}] schematic, boards and project files of a KiCad project.", run: export_project },
        Command { name: "import.kicadProject", about: "{files: {name: text}, root?} -> {project, warnings}: schematic, boards, rules and variants.", run: import_project },
        Command {
            name: "import.kicadRules",
            about: "{project, text, custom?, config?} -> {project, warnings}: rules and net classes of a .kicad_pro file, and of a .kicad_dru file.",
            run: import_rules,
        },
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
            name: "index.kicadSymbols",
            about: "{text} -> [[name, description, keywords, footprint, pins, units, power, value]] of a .kicad_sym library, without reading its drawings. value is '' when it is the name.",
            run: |a| out(electura_kicad::index::symbols(&arg::<String>(a, "text")?)?),
        },
        Command {
            name: "index.kicadFootprints",
            about: "{files: {name: text}} -> [[name, description, tags, pads]] of .kicad_mod files. Those that cannot be read are left out.",
            run: |a| out(arg::<BTreeMap<String, String>>(a, "files")?.iter().filter_map(|(name, text)| electura_kicad::index::footprint(name, text).ok()).collect::<Vec<_>>()),
        },
        Command {
            name: "index.join",
            about: "{files: {name: text}} -> text of one .kicad_sym library from the files of a .kicad_symdir folder.",
            run: |a| out(electura_kicad::index::join(arg::<BTreeMap<String, String>>(a, "files")?.values().map(String::as_str))?),
        },
        Command {
            name: "index.excerpt",
            about: "{text, name} -> text of a .kicad_sym library with only this symbol and those it is derived from.",
            run: |a| out(electura_kicad::index::excerpt(&arg::<String>(a, "text")?, &arg::<String>(a, "name")?)?),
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
        Command {
            name: "import.kicadFootprints",
            about: "{files: {path: text}, library?} -> {footprints, warnings} of whole .pretty folders.",
            run: |a| {
                let (footprints, warnings) = electura_kicad::import_footprints(&arg(a, "files")?, &opt::<String>(a, "library")?.unwrap_or_else(|| "KiCad".into()));
                Ok(json!({ "footprints": footprints, "warnings": warnings }))
            },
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

/// The top sheet of a project: the one with a project file of the same name, when only one has.
fn project_sheet(files: &BTreeMap<String, String>) -> Result<&String, String> {
    let sheet = |name: &String| name.strip_suffix(".kicad_pro").and_then(|stem| files.get_key_value(&format!("{stem}.kicad_sch"))).map(|(k, _)| k);
    let found: Vec<&String> = files.keys().filter_map(sheet).collect();
    match found[..] {
        [one] => Ok(one),
        [] => root_sheet(&files.iter().filter(|(n, _)| n.ends_with(".kicad_sch")).map(|(n, t)| (n.clone(), t.clone())).collect())
            .and_then(|n| files.get_key_value(n))
            .map(|(k, _)| k)
            .ok_or_else(|| "there is no KiCad schematic among the files".to_string()),
        _ => Err(format!("there are several KiCad projects among the files: {}", found.iter().map(|n| file_stem(n)).collect::<Vec<_>>().join(", "))),
    }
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
    Ok(named(electura_kicad::export_schematic(&arg::<Project>(args, "project")?)?))
}

fn export_project(args: &Value) -> Result<Value, String> {
    Ok(named(electura_kicad::export_project(&arg::<Project>(args, "project")?)?))
}

fn named(files: Vec<(String, String)>) -> Value {
    files.into_iter().map(|(name, text)| json!({ "name": name, "text": text })).collect()
}

fn import_project(args: &Value) -> Result<Value, String> {
    let files: BTreeMap<String, String> = arg(args, "files")?;
    let root = match opt::<String>(args, "root")? {
        Some(r) => r,
        None => project_sheet(&files)?.clone(),
    };
    let res = electura_kicad::import_project(&files, &root)?;
    Ok(json!({ "project": res.project, "warnings": res.warnings }))
}

fn import_rules(args: &Value) -> Result<Value, String> {
    let (text, custom): (String, Option<String>) = (arg(args, "text")?, opt(args, "custom")?);
    let (project, warnings) = change(args, |p| {
        let mut notes = electura_kicad::import_project_file(&text, p)?;
        if let Some(custom) = &custom {
            notes.extend(electura_kicad::import_custom_rules(custom, p)?);
        }
        Ok(notes)
    })?;
    Ok(json!({ "project": project, "warnings": warnings }))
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
        files.insert("amp.kicad_pro".to_string(), String::new());
        assert_eq!(project_sheet(&files).unwrap(), "amp.kicad_sch", "a project file says which sheet is the top");
        files.insert("main.kicad_pro".to_string(), String::new());
        assert!(project_sheet(&files).unwrap_err().contains("several KiCad projects among the files: amp, main"));
    }
}
