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
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Short footprint name without its library, as assembly houses expect: `R_0603_1608Metric`.
fn footprint_name(footprint: &str) -> &str {
    footprint.rsplit(':').next().unwrap_or(footprint)
}

/// Render a BOM as CSV. `style` is `generic` or `jlcpcb` (the column layout JLCPCB's assembly
/// service accepts: Comment, Designator, Footprint, LCSC Part #).
pub fn bom_csv(rows: &[BomRow], style: &str) -> String {
    let mut out = String::new();
    if style == "jlcpcb" {
        out.push_str("Comment,Designator,Footprint,LCSC Part #\n");
        for r in rows {
            out.push_str(&format!(
                "{},{},{},{}\n",
                csv_field(&r.value),
                csv_field(&r.refs.join(",")),
                csv_field(footprint_name(&r.footprint)),
                csv_field(&r.lcsc)
            ));
        }
    } else {
        out.push_str("Qty,References,Value,Footprint,Manufacturer,MPN,LCSC,Description\n");
        for r in rows {
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{}\n",
                r.qty,
                csv_field(&r.refs.join(" ")),
                csv_field(&r.value),
                csv_field(&r.footprint),
                csv_field(&r.manufacturer),
                csv_field(&r.mpn),
                csv_field(&r.lcsc),
                csv_field(&r.description)
            ));
        }
    }
    out
}
