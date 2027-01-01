//! A whole design: the project file, its sheets, its boards and what else belongs to it.

use crate::board::{self, Pcb};
use crate::notes::Notes;
use crate::record::western;
use crate::schematic::doc::Document;
use crate::schematic::{self, file_name, Settings};
use crate::{File, ImportResult};
use electura_core::{Configuration, Layout, Project};
use std::collections::BTreeMap;

/// Most files that are read as one design.
const MAX_FILES: usize = 2_000;

/// A project file: sections with a line for every setting, as in a Windows `.ini`.
#[derive(Clone, Debug, Default)]
struct Settled {
    sections: Vec<(String, BTreeMap<String, String>)>,
}

impl Settled {
    fn read(data: &[u8]) -> Settled {
        // With a mark of its encoding in front, or in the code page of Windows.
        let text = data.strip_prefix(b"\xEF\xBB\xBF").map_or_else(|| std::str::from_utf8(data).map_or_else(|_| western(data), str::to_string), |t| String::from_utf8_lossy(t).to_string());
        let mut out = Settled::default();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                out.sections.push((name.to_lowercase(), BTreeMap::new()));
            } else if let (Some((key, value)), Some((_, last))) = (line.split_once('='), out.sections.last_mut()) {
                last.insert(key.trim().to_lowercase(), value.trim().to_string());
            }
        }
        out
    }

    /// The sections `name1`, `name2` and on.
    fn numbered<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a BTreeMap<String, String>> + 'a {
        self.sections.iter().filter(move |(n, _)| n.strip_prefix(name).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))).map(|(_, s)| s)
    }

    fn design(&self, key: &str) -> Option<&str> {
        self.sections.iter().find(|(n, _)| n == "design").and_then(|(_, s)| s.get(key)).map(String::as_str)
    }
}

fn ends(name: &str, ext: &str) -> bool {
    name.len() > ext.len() && name.is_char_boundary(name.len() - ext.len()) && name[name.len() - ext.len()..].eq_ignore_ascii_case(ext)
}

/// `Type=member,member` on every line.
fn harness_file(data: &[u8]) -> BTreeMap<String, Vec<String>> {
    let text = western(data);
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.split(',').map(|m| m.trim().to_string()).collect())).collect()
}

/// See [`crate::import_project`].
pub(crate) fn import(files: &[File], root: Option<&str>) -> Result<ImportResult, String> {
    if files.len() > MAX_FILES {
        return Err(format!("these are more than {MAX_FILES} files"));
    }
    let mut notes = Notes::default();
    let root = root.map(|r| files.iter().find(|f| f.name == r).ok_or_else(|| format!("'{r}' is not among the given files"))).transpose()?;
    let projects: Vec<&File> = files.iter().filter(|f| ends(f.name, ".prjpcb")).collect();
    let project_file = match (root, &projects[..]) {
        (Some(r), _) => Some(r).filter(|r| ends(r.name, ".prjpcb")),
        (None, []) => None,
        (None, [one]) => Some(*one),
        (None, many) => return Err(format!("there are several Altium projects among the files: {}. Choose one.", many.iter().map(|f| file_name(f.name)).collect::<Vec<_>>().join(", "))),
    };
    let first = root.or(project_file).or_else(|| files.iter().find(|f| ends(f.name, ".schdoc"))).or(files.first()).map_or("Altium", |f| file_name(f.name));
    let name = first.rsplit_once('.').map_or(first, |n| n.0);
    let settled = project_file.map(|f| Settled::read(f.data)).unwrap_or_default();

    // The files of the project, in its order; without a project, all there are.
    let mut chosen: Vec<&File> = Vec::new();
    if project_file.is_some() {
        let mut missing = Vec::new();
        for path in settled.numbered("document").filter_map(|d| d.get("documentpath")) {
            if ![".schdoc", ".sch", ".pcbdoc", ".harness"].iter().any(|e| ends(path, e)) {
                continue;
            }
            // By its whole path first: two folders can hold files of the same name.
            let wanted = path.replace('\\', "/").to_lowercase();
            let near = |f: &&File| {
                let n = f.name.replace('\\', "/").to_lowercase();
                n == wanted || n.ends_with(&format!("/{}", wanted.trim_start_matches("../")))
            };
            let found = files.iter().find(near).or_else(|| files.iter().find(|f| file_name(f.name).eq_ignore_ascii_case(file_name(path))));
            match found {
                Some(f) if chosen.iter().any(|c| std::ptr::eq(*c, f)) => {}
                Some(f) => chosen.push(f),
                None => missing.push(file_name(path)),
            }
        }
        notes.about("Files of the project that are not there: ", &missing, ".");
    }
    if chosen.is_empty() {
        chosen = match root {
            Some(r) if ends(r.name, ".pcbdoc") => vec![r],
            Some(r) if !ends(r.name, ".prjpcb") => with_those_below(r, files),
            _ => files.iter().collect(),
        };
    }

    let mut settings = Settings { hierarchy: settled.design("hierarchymode").and_then(|v| v.parse().ok()).unwrap_or(0), ..Default::default() };
    for p in settled.numbered("parameter") {
        if let (Some(k), Some(v)) = (p.get("name"), p.get("value")) {
            settings.parameters.insert(k.to_lowercase(), v.clone());
        }
    }
    let (mut sheets, mut boards) = (Vec::new(), Vec::new());
    for f in chosen {
        let short = file_name(f.name);
        if ends(short, ".schdoc") || ends(short, ".sch") {
            sheets.push(Document::read(f.data, short).map_err(|why| format!("{short}: {why}"))?);
        } else if ends(short, ".pcbdoc") {
            boards.push(f);
        } else if ends(short, ".harness") {
            settings.harness.extend(harness_file(f.data));
        }
    }
    if sheets.is_empty() && boards.is_empty() {
        return Err("there is no schematic (.SchDoc) and no board (.PcbDoc) of Altium Designer here".into());
    }

    // The board first: it knows what the parts of repeated sheets are called.
    let mut read: Vec<(&File, Pcb)> = Vec::new();
    for f in boards {
        let short = file_name(f.name);
        if sheets.is_empty() && !read.is_empty() {
            notes.say(format!("'{short}' was left out: without a schematic only one board is read, here '{}'.", file_name(read[0].0.name)));
            continue;
        }
        match Pcb::read(f.data, &mut notes) {
            Ok(b) => read.push((f, b)),
            Err(why) if sheets.is_empty() => return Err(format!("{short}: {why}")),
            Err(why) => notes.say(format!("The board '{short}' was left out: {why}.")),
        }
    }
    let mut read = read.into_iter();
    let main = read.next();
    let known = main.as_ref().map(|(_, b)| board::known(b)).unwrap_or_default();
    let (built, mut notes) = if sheets.is_empty() {
        let mut project = Project::new(name);
        if let Some((_, b)) = &main {
            board::schematic(b, &mut project, &mut notes);
        }
        (schematic::Built { project, instances: Vec::new() }, notes)
    } else {
        schematic::build(&sheets, &settings, &known, name, notes)?
    };
    let mut project = built.project;
    if let Some((_, b)) = &main {
        board::import(b, &mut project, &built.instances, &mut notes);
    }
    // Other boards of the project are further layouts of the same schematic.
    for (f, b) in read {
        let first = project.board.take();
        board::import(&b, &mut project, &built.instances, &mut notes);
        if let Some(mut second) = std::mem::replace(&mut project.board, first) {
            second.name = Some(stem(f.name).to_string());
            project.layouts.push(Layout { id: format!("l{}", project.layouts.len() + 1), board: second });
        }
    }
    variants(&settled, &built.instances, &mut project, &mut notes);
    // A layout is seen through a configuration: the variant of the same name, or one of its own.
    if let Some((f, _)) = main.filter(|_| !project.layouts.is_empty()) {
        let list = project.layouts.iter().map(|l| (Some(l.id.clone()), l.board.name.clone().unwrap_or_default()));
        let all: Vec<(Option<String>, String)> = [(None, stem(f.name).to_string())].into_iter().chain(list).collect();
        for (layout, name) in &all {
            let configurations = &mut project.configurations;
            match configurations.iter().position(|c| c.name.eq_ignore_ascii_case(name)) {
                Some(i) => configurations[i].layout = layout.clone(),
                None if layout.is_none() && !configurations.is_empty() => {}
                None => configurations.push(Configuration { id: format!("c{}", configurations.len() + 1), name: name.clone(), layout: layout.clone(), ..Default::default() }),
            }
        }
        notes.say(format!("There are {} boards. Altium does not say which variant belongs to which: a board goes with the variant of its name, or has a configuration of its own. The other variants use '{}'.", all.len(), all[0].1));
    }
    Ok(ImportResult { project, warnings: notes.done() })
}

/// The name of a file without its folder and its ending.
fn stem(name: &str) -> &str {
    let short = file_name(name);
    short.rsplit_once('.').map_or(short, |s| s.0)
}

/// A sheet and the sheets that are under it.
fn with_those_below<'a>(root: &'a File<'a>, files: &'a [File<'a>]) -> Vec<&'a File<'a>> {
    let mut out = vec![root];
    let mut at = 0;
    while let Some(f) = out.get(at) {
        at += 1;
        for name in Document::read(f.data, "").map(|d| d.shows()).unwrap_or_default() {
            let found = files.iter().find(|f| {
                let short = file_name(f.name);
                short.eq_ignore_ascii_case(&name) || short.to_lowercase() == format!("{}.schdoc", name.to_lowercase())
            });
            if let Some(f) = found.filter(|f| !out.iter().any(|o| o.name == f.name)) {
                out.push(f);
            }
        }
    }
    out.extend(files.iter().filter(|f| ends(f.name, ".harness")));
    out
}

/// Variants of the project: which parts are fitted.
fn variants(settled: &Settled, instances: &[schematic::Instance], project: &mut Project, notes: &mut Notes) {
    for v in settled.numbered("projectvariant") {
        let name = v.get("description").or_else(|| v.get("name")).cloned().unwrap_or_default();
        let mut fitted = BTreeMap::new();
        let mut unknown = Vec::new();
        for text in v.iter().filter(|(k, _)| k.strip_prefix("variation").is_some_and(|d| d.bytes().all(|b| b.is_ascii_digit()))).map(|(_, t)| t) {
            let fields: BTreeMap<String, &str> = text.split('|').filter_map(|f| f.split_once('=')).map(|(k, v)| (k.to_lowercase(), v)).collect();
            let get = |k: &str| fields.get(k).copied().unwrap_or("");
            match get("kind") {
                "1" => {
                    let path: Vec<String> = ids(get("uniqueid"));
                    let of = |i: &&schematic::Instance| i.reference == get("designator") && (path.is_empty() || i.path.last() == path.last());
                    let found = instances.iter().find(of).or_else(|| instances.iter().find(|i| i.reference == get("designator")));
                    match found {
                        Some(i) => drop(fitted.insert(i.source.clone(), false)),
                        None => unknown.push(get("designator")),
                    }
                }
                "2" => notes.lost.add("other parts that a variant fits in the place of the drawn ones"),
                _ => {}
            }
        }
        notes.about(&format!("Variant '{name}' names parts that are not in the schematic: "), &unknown, ".");
        let id = format!("c{}", project.configurations.len() + 1);
        project.configurations.push(Configuration { id, name, layout: None, fitted, ..Default::default() });
    }
}

/// The unique ids in a path like `\ABCDEFGH\IJKLMNOP`.
pub(crate) fn ids(path: &str) -> Vec<String> {
    path.split('\\').map(str::trim).filter(|p| !p.is_empty()).map(str::to_uppercase).collect()
}
