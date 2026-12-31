//! Eagle files, in and out.

use crate::args::{arg, change, opt, project};
use crate::{Area, Command};
use electura_core::{Footprint, Project, Symbol};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const AREA: Area = Area {
    commands: &[
        Command { name: "import.eagleProject", about: "{files: {name: text}, root?} -> {project, warnings}: an Eagle schematic (.sch), board (.brd) or both.", run: import_project },
        Command { name: "import.eagleBoard", about: "{text, project, config?} -> {project, warnings}: replace the board by an Eagle one.", run: import_board },
        Command { name: "import.eagleLibrary", about: "{text, name} -> {symbols, footprints, warnings} of an Eagle library (.lbr).", run: import_library },
        Command { name: "export.eagleProject", about: "{project, config?} -> {files: [{name, text}], warnings}: an Eagle schematic, and the board when there is one.", run: export_project },
        Command { name: "export.eagleLibrary", about: "{symbols, footprints} -> {text, warnings}: an Eagle library (.lbr).", run: export_library },
    ],
    jobs: &[],
};

fn base_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// The name without its ending, when it has this one.
fn stem<'a>(name: &'a str, ending: &str) -> Option<&'a str> {
    let (stem, end) = name.rsplit_once('.')?;
    end.eq_ignore_ascii_case(ending).then_some(stem)
}

/// The schematic and the board to read: those named by `root`, or the only ones there are.
fn pair<'a>(files: &'a BTreeMap<String, String>, root: Option<&str>) -> Result<(Option<&'a String>, Option<&'a String>), String> {
    let all = |ending: &str| files.keys().filter(|n| stem(n, ending).is_some()).collect::<Vec<_>>();
    let (sheets, boards) = (all("sch"), all("brd"));
    let with = |stem_wanted: &str, list: &[&'a String], ending: &str| list.iter().find(|n| stem(n, ending) == Some(stem_wanted)).copied();
    if let Some(root) = root {
        let wanted = stem(root, "sch").or_else(|| stem(root, "brd")).unwrap_or(root);
        let found = (with(wanted, &sheets, "sch"), with(wanted, &boards, "brd"));
        return if found == (None, None) { Err(format!("'{root}' is not among the given files")) } else { Ok(found) };
    }
    let several = |what: &str, list: &[&String]| format!("there are several Eagle {what} among the files: {}. Choose one.", list.iter().map(|n| base_name(n)).collect::<Vec<_>>().join(", "));
    match (&sheets[..], &boards[..]) {
        ([], []) => Err("there is no Eagle schematic (.sch) or board (.brd) among the files".to_string()),
        ([sheet], []) => Ok((Some(sheet), None)),
        ([], [board]) => Ok((None, Some(board))),
        // The two that were chosen belong together, whatever their names.
        ([sheet], [board]) => Ok((Some(sheet), Some(board))),
        ([sheet], many) => stem(sheet, "sch").and_then(|s| with(s, many, "brd")).map(|b| (Some(*sheet), Some(b))).ok_or_else(|| several("boards", many)),
        ([], many) => Err(several("boards", many)),
        (many, _) => Err(several("schematics", many)),
    }
}

fn import_project(args: &Value) -> Result<Value, String> {
    let files: BTreeMap<String, String> = arg(args, "files")?;
    let (sheet, board) = pair(&files, opt::<String>(args, "root")?.as_deref())?;
    let name = sheet.and_then(|n| stem(base_name(n), "sch")).or_else(|| board.and_then(|n| stem(base_name(n), "brd"))).unwrap_or("Eagle");
    let text = |n: Option<&String>| n.map(|n| files[n].as_str());
    let res = electura_eagle::import_project(text(sheet), text(board), name)?;
    Ok(json!({ "project": res.project, "warnings": res.warnings }))
}

fn import_board(args: &Value) -> Result<Value, String> {
    let text: String = arg(args, "text")?;
    let (project, warnings) = change(args, |p| electura_eagle::import_board(&text, p))?;
    Ok(json!({ "project": project, "warnings": warnings }))
}

fn import_library(args: &Value) -> Result<Value, String> {
    let l = electura_eagle::import_library(&arg::<String>(args, "text")?, &arg::<String>(args, "name")?)?;
    Ok(json!({ "symbols": l.symbols, "footprints": l.footprints, "warnings": l.warnings }))
}

fn export_project(args: &Value) -> Result<Value, String> {
    let project: Project = project(args)?;
    let out = electura_eagle::export_project(&project, &electura_footprints::generate);
    let files: Vec<Value> = out.files.into_iter().map(|(name, text)| json!({ "name": name, "text": text })).collect();
    Ok(json!({ "files": files, "warnings": out.warnings }))
}

fn export_library(args: &Value) -> Result<Value, String> {
    let (symbols, footprints): (Vec<Symbol>, Vec<Footprint>) = (arg(args, "symbols")?, opt(args, "footprints")?.unwrap_or_default());
    let (text, warnings) = electura_eagle::export_library(&symbols, &footprints);
    Ok(json!({ "text": text, "warnings": warnings }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str], root: Option<&str>) -> Result<(String, String), String> {
        let files = names.iter().map(|n| (n.to_string(), String::new())).collect();
        pair(&files, root).map(|(s, b)| (s.cloned().unwrap_or_default(), b.cloned().unwrap_or_default()))
    }

    #[test]
    fn finds_the_files_that_belong_together() {
        let is = |s: &str, b: &str| Ok((s.to_string(), b.to_string()));
        assert_eq!(found(&["amp.sch", "other.brd"], None), is("amp.sch", "other.brd"));
        assert_eq!(found(&["amp.sch", "amp.brd", "old.brd"], None), is("amp.sch", "amp.brd"));
        assert_eq!(found(&["a/AMP.SCH"], None), is("a/AMP.SCH", ""));
        assert_eq!(found(&["a.sch", "b.sch", "b.brd"], Some("b.sch")), is("b.sch", "b.brd"));
        assert!(found(&["a.sch", "b.sch"], None).unwrap_err().contains("several Eagle schematics among the files: a.sch, b.sch"));
        assert!(found(&["readme.txt"], None).unwrap_err().contains("no Eagle schematic"));
        assert!(found(&["a.sch"], Some("c.sch")).is_err());
    }
}
