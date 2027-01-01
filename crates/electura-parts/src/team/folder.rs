//! A library in a folder: tables with the parts, and drawings in KiCad's format.
//!
//! ```text
//! library.json          name of the library, and what its columns are called; may be left out
//! parts.csv             the parts, one on each line; or several tables, also in a folder parts/
//! symbols/*.kicad_sym   symbols of its own
//! footprints/*.pretty/  footprints of its own
//! ```
//!
//! Instead of the tables there may be an SQLite file, by itself or with the `.kicad_dbl` file that
//! KiCad reads it by. The drawings are for the host to keep; only the parts are read here.

use std::collections::BTreeMap;

use super::{dbl, sqlite, Collector, Library, Manifest};
use crate::list::rows;

/// Endings of database files.
pub const DATABASES: &[&str] = &["sqlite", "sqlite3", "db", "db3"];

fn ending(path: &str) -> String {
    path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// A file of the library itself: at the top of the folder, or in `parts`. Paths begin with the name
/// of the folder.
fn at_the_top(path: &str) -> bool {
    match path.split('/').collect::<Vec<_>>()[..] {
        [_, _] => true,
        [_, folder, _] => folder.eq_ignore_ascii_case("parts"),
        _ => false,
    }
}

/// Read the files of a folder, by their paths from the folder's own name on: texts, and databases with
/// their `-wal` files.
pub fn read(files: &BTreeMap<String, String>, data: &BTreeMap<String, Vec<u8>>) -> Result<Library, String> {
    let top: BTreeMap<&str, &str> = files.iter().filter(|(p, _)| at_the_top(p)).map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let folder = files.keys().chain(data.keys()).next().and_then(|p| p.split('/').next()).unwrap_or_default();
    let manifest: Manifest = match top.iter().find(|(p, _)| p.ends_with("/library.json") && p.matches('/').count() == 1) {
        Some((_, text)) => serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("library.json cannot be read: {e}."))?,
        None => Manifest::default(),
    };
    let mut out = Collector::new(if manifest.name.trim().is_empty() { folder } else { &manifest.name }, &manifest);
    let mut others = Vec::new();

    for (path, text) in top.iter().filter(|(p, _)| ending(p) == "csv") {
        let name = path.split_once('/').map_or(*path, |(_, inside)| inside);
        let mut lines = rows(text).0.into_iter();
        let Some(head) = lines.next() else { continue };
        let category = if stem(path).eq_ignore_ascii_case("parts") { "" } else { stem(path) };
        if !out.table(&head, lines, category, name)? {
            others.push(name.to_string());
        }
    }

    let described: Vec<_> = top.iter().filter(|(p, _)| ending(p) == "kicad_dbl").collect();
    let databases: BTreeMap<&str, &Vec<u8>> = data.iter().filter(|(p, _)| at_the_top(p) && DATABASES.contains(&ending(p).as_str())).map(|(p, d)| (p.as_str(), d)).collect();
    let open = |path: &str| -> Result<sqlite::Database, String> { sqlite::Database::open(databases[path], data.get(&format!("{path}-wal")).map(Vec::as_slice)).map_err(|e| format!("{}: {e}", path.rsplit('/').next().unwrap_or(path))) };
    for (path, text) in &described {
        let plan = dbl::read(text).map_err(|e| format!("{}: {e}", path.rsplit('/').next().unwrap_or(path)))?;
        let found = databases.keys().find(|p| p.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case(&plan.database)));
        let path = found.ok_or_else(|| format!("The database {} is not beside the file that describes it.", plan.database))?;
        plan.collect(&open(path)?, &mut out)?;
    }
    if described.is_empty() {
        for path in databases.keys() {
            // A file with such an ending can be anything; Windows leaves one in folders with pictures.
            let db = match open(path) {
                Ok(db) => db,
                Err(_) if path.to_ascii_lowercase().ends_with("/thumbs.db") => continue,
                Err(e) => {
                    out.note(e);
                    continue;
                }
            };
            let names: Vec<String> = db.tables().map(str::to_string).collect();
            for name in names {
                match db.read(&name) {
                    Ok(t) => {
                        let category = if name.eq_ignore_ascii_case("parts") { "" } else { &name };
                        if !out.table(&t.columns, t.rows.into_iter(), category, &format!("Table {name}"))? {
                            others.push(format!("table {name}"));
                        }
                    }
                    Err(e) => out.note(format!("The table {name} cannot be read: {e}")),
                }
            }
        }
    }

    if out.library.parts.is_empty() {
        let about = "It needs a table with the parts: parts.csv, or an SQLite database, with a column \"Number\" for your own part numbers.";
        return Err(match (&others[..], out.library.notes.first()) {
            (_, Some(note)) => format!("There are no parts in this library. {note}"),
            ([], None) => format!("There are no parts in this folder. {about}"),
            (names, None) => format!("There is no column for the part number in {}. {about} Other titles can be named in library.json.", names.join(", ")),
        });
    }
    for name in others {
        out.note(format!("{name} has no column for the part number, so it was not taken for a list of parts."));
    }
    Ok(out.done())
}
