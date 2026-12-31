//! Bill of materials.

use crate::netlist::{natural_cmp, Netlist};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BomRow {
    pub refs: Vec<String>,
    pub qty: usize,
    pub value: String,
    pub footprint: String,
    pub lcsc: String,
    pub mpn: String,
    pub manufacturer: String,
    pub description: String,
}

/// Group the components of a netlist into BOM rows. Parts marked "do not populate" and virtual
/// parts (references starting with `#`) are left out.
pub fn bom(netlist: &Netlist) -> Vec<BomRow> {
    let mut rows: BTreeMap<(String, String, String, String), BomRow> = BTreeMap::new();
    for c in &netlist.components {
        if c.dnp || c.reference.starts_with('#') {
            continue;
        }
        let prop = |k: &str| c.props.get(k).cloned().unwrap_or_default();
        let key = (c.value.clone(), c.footprint.clone(), prop("lcsc"), prop("mpn"));
        rows.entry(key)
            .and_modify(|r| r.refs.push(c.reference.clone()))
            .or_insert_with(|| BomRow {
                refs: vec![c.reference.clone()],
                qty: 0,
                value: c.value.clone(),
                footprint: c.footprint.clone(),
                lcsc: prop("lcsc"),
                mpn: prop("mpn"),
                manufacturer: prop("manufacturer"),
                description: c.description.clone(),
            });
    }
    let mut rows: Vec<BomRow> = rows.into_values().collect();
    for r in rows.iter_mut() {
        r.refs.sort_by(|a, b| natural_cmp(a, b));
        r.qty = r.refs.len();
    }
    rows.sort_by(|a, b| natural_cmp(&a.refs[0], &b.refs[0]));
    rows
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Short footprint name without its library, as assembly houses expect: `R_0603_1608Metric`.
pub fn footprint_name(footprint: &str) -> &str {
    footprint.rsplit(':').next().unwrap_or(footprint)
}

/// What a column of a parts list or placement file holds. Board houses name and order their columns
/// differently; the contents are these.
fn cell(row: &BomRow, field: &str, item: usize, separator: &str) -> String {
    let join = |a: &str, b: &str| [a, b].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    match field {
        "item" => item.to_string(),
        "qty" => row.qty.to_string(),
        "refs" => row.refs.join(separator),
        "value" => row.value.clone(),
        "footprint" => footprint_name(&row.footprint).to_string(),
        "footprintId" => row.footprint.clone(),
        "manufacturer" => row.manufacturer.clone(),
        "mpn" => row.mpn.clone(),
        "lcsc" => row.lcsc.clone(),
        "description" => row.description.clone(),
        "valueAndDescription" => join(&row.value, &row.description),
        _ => String::new(),
    }
}

/// Lines of cells as CSV.
pub fn csv(lines: impl IntoIterator<Item = Vec<String>>) -> String {
    lines.into_iter().map(|cells| cells.iter().map(|c| csv_field(c)).collect::<Vec<_>>().join(",") + "\n").collect()
}

/// A bill of materials with the columns `(title, field)`. The fields are `item`, `qty`, `refs`,
/// `value`, `footprint` (without its library), `footprintId`, `manufacturer`, `mpn`, `lcsc`,
/// `description` and `valueAndDescription`; `extra` fills in others, by row. `separator` stands
/// between references.
pub fn table(rows: &[BomRow], columns: &[(String, String)], separator: &str, extra: impl Fn(&BomRow, &str) -> Option<String>) -> String {
    let title = columns.iter().map(|c| c.0.clone()).collect();
    let line = |(i, row): (usize, &BomRow)| columns.iter().map(|(_, field)| extra(row, field).unwrap_or_else(|| cell(row, field, i + 1, separator))).collect();
    csv(std::iter::once(title).chain(rows.iter().enumerate().map(line)))
}

/// Render a BOM as CSV. `style` is `generic` or `jlcpcb` (the column layout JLCPCB's assembly
/// service accepts: Comment, Designator, Footprint, LCSC Part #).
pub fn bom_csv(rows: &[BomRow], style: &str) -> String {
    let columns: &[(&str, &str)] = if style == "jlcpcb" {
        &[("Comment", "value"), ("Designator", "refs"), ("Footprint", "footprint"), ("LCSC Part #", "lcsc")]
    } else {
        &[
            ("Qty", "qty"),
            ("References", "refs"),
            ("Value", "value"),
            ("Footprint", "footprintId"),
            ("Manufacturer", "manufacturer"),
            ("MPN", "mpn"),
            ("LCSC", "lcsc"),
            ("Description", "description"),
        ]
    };
    let columns: Vec<(String, String)> = columns.iter().map(|(t, f)| (t.to_string(), f.to_string())).collect();
    table(rows, &columns, if style == "jlcpcb" { "," } else { " " }, |_, _| None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_come_from_the_caller() {
        let row = BomRow {
            refs: vec!["R1".into(), "R2".into()],
            qty: 2,
            value: "10k".into(),
            footprint: "Resistor_SMD:R_0603_1608Metric".into(),
            lcsc: "C25804".into(),
            mpn: String::new(),
            manufacturer: String::new(),
            description: "Resistor, 1 %".into(),
        };
        let columns = [("Item #", "item"), ("Refs", "refs"), ("What", "valueAndDescription"), ("Type", "mounting")].map(|(t, f)| (t.to_string(), f.to_string()));
        let text = table(std::slice::from_ref(&row), &columns, ",", |_, f| (f == "mounting").then(|| "SMD".into()));
        assert_eq!(text, "Item #,Refs,What,Type\n1,\"R1,R2\",\"10k, Resistor, 1 %\",SMD\n");
        assert_eq!(bom_csv(&[row], "jlcpcb"), "Comment,Designator,Footprint,LCSC Part #\n10k,\"R1,R2\",R_0603_1608Metric,C25804\n");
    }
}
