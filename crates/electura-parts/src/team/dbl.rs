//! KiCad's description of a database library (`.kicad_dbl`): which tables hold the parts, and what
//! their columns are for.
//!
//! KiCad reaches the database through a driver of the system. Electura has none and reads the file
//! itself, which works for SQLite only.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::sqlite::Database;
use super::{Collector, Column};

#[derive(Deserialize, Default)]
#[serde(default)]
struct File {
    source: Source,
    libraries: Vec<Table>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Source {
    dsn: String,
    connection_string: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Table {
    name: String,
    table: String,
    key: String,
    symbols: String,
    footprints: String,
    fields: Vec<Field>,
    properties: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Field {
    column: String,
    name: String,
}

pub struct Plan {
    /// Name of the database file, without the folders before it.
    pub database: String,
    tables: Vec<Table>,
}

/// Read a `.kicad_dbl` file.
pub fn read(text: &str) -> Result<Plan, String> {
    let file: File = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("it cannot be read: {e}."))?;
    const SERVER: &str = "For a database on a server, put a web service in the format of KiCad's HTTP libraries before it, and use that.";
    let said = &file.source.connection_string;
    if said.trim().is_empty() {
        let dsn = if file.source.dsn.is_empty() { String::new() } else { format!(" ({})", file.source.dsn) };
        return Err(format!("it reaches its database by a name that is set up on one computer{dsn}. Electura needs the SQLite file itself, named as Database=… in connection_string. {SERVER}"));
    }
    let parts: BTreeMap<String, &str> = said.split(';').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().trim_matches(['{', '}']))).collect();
    if !parts.get("driver").is_none_or(|d| d.to_lowercase().contains("sqlite")) {
        return Err(format!("its database is not an SQLite file, and Electura reads no other kind. {SERVER}"));
    }
    let database = parts.get("database").and_then(|p| p.rsplit(['/', '\\', '}']).next()).unwrap_or_default();
    if database.is_empty() {
        return Err("it does not say which SQLite file to read.".into());
    }
    if file.libraries.is_empty() {
        return Err("it names no tables.".into());
    }
    Ok(Plan { database: database.into(), tables: file.libraries })
}

impl Plan {
    /// Read the parts out of the database.
    pub(super) fn collect(&self, db: &Database, out: &mut Collector) -> Result<(), String> {
        for t in &self.tables {
            let table = match db.read(&t.table) {
                Ok(table) => table,
                Err(e) => {
                    out.note(format!("The table {} cannot be read: {e}", t.table));
                    continue;
                }
            };
            let property = |name: &str| t.properties.get(name).and_then(|v| v.as_str()).unwrap_or_default();
            let fixed = [(&t.key[..], Column::Number), (&t.symbols, Column::Symbol), (&t.footprints, Column::Footprint), (property("description"), Column::Description), (property("keywords"), Column::Keywords)];
            let fields = t.fields.iter().map(|f| (f.column.as_str(), match Column::titled(if f.name.is_empty() { &f.column } else { &f.name }, out.manifest) {
                // What the file calls the key is the number, whatever another field is called.
                Column::Number => Column::Prop(f.name.clone()),
                c => c,
            }));
            let uses: Vec<(&str, Column)> = fixed.into_iter().chain(fields).filter(|(c, _)| !c.is_empty()).collect();
            let at = |column: &str| table.columns.iter().position(|c| c.eq_ignore_ascii_case(column));
            for (column, _) in &uses {
                if at(column).is_none() {
                    out.note(format!("The table {} has no column {column}.", t.table));
                }
            }
            let uses: Vec<(usize, Column)> = uses.into_iter().filter_map(|(c, k)| Some((at(c)?, k))).collect();
            // Also what the file does not mention, when it says whether a part may be used.
            let status = (!uses.iter().any(|(_, c)| *c == Column::Status)).then(|| table.columns.iter().position(|c| Column::titled(c, out.manifest) == Column::Status)).flatten().map(|i| (i, Column::Status));
            let category = if t.name.is_empty() { &t.table } else { &t.name };
            for (i, row) in table.rows.iter().enumerate() {
                let cells = uses.iter().chain(&status).filter_map(|(c, kind)| Some((kind, row.get(*c)?.as_str())));
                out.add(cells, category, &format!("Table {}, row {}", t.table, i + 1))?;
            }
        }
        Ok(())
    }
}
