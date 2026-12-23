//! EasyEDA / LCSC component import.
//!
//! LCSC parts (ids such as `C25804`) have a schematic symbol and a footprint in the EasyEDA
//! library. This crate turns the JSON that EasyEDA's public component endpoint returns into an
//! [`electura_core::Symbol`] and an [`electura_core::Footprint`], and parses the results of a
//! public part search.
//!
//! The crate does no networking (it builds for `wasm32-unknown-unknown`); the host application
//! fetches [`component_url`] / [`search_url`] and hands the response bodies to
//! [`convert_component`] / [`parse_search`]. The endpoints are unofficial and may change; see the
//! crate README for the verified request and response shapes and the format notes.

mod footprint;
mod search;
pub mod svgpath;
mod symbol;
mod util;

pub use search::{parse_search, search_url, SearchHit};

use electura_core::{Footprint, Pin, PinType, Symbol};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use util::value_text;

/// Version parameter sent to the component endpoint (the EasyEDA editor version whose format this
/// crate reads).
pub const EASYEDA_VERSION: &str = "6.4.19.5";

/// The result of [`convert_component`].
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub symbol: Symbol,
    pub footprint: Option<Footprint>,
    /// Things the user should know about: skipped shapes, approximations, mismatches between
    /// symbol pins and footprint pads.
    pub warnings: Vec<String>,
}

/// Normalise an LCSC part number: `C` followed by 1 to 12 digits (a lowercase `c` is accepted).
fn normalize_lcsc_id(lcsc_id: &str) -> Result<String, String> {
    let id = lcsc_id.trim();
    let digits = id.strip_prefix('C').or_else(|| id.strip_prefix('c')).unwrap_or("");
    if digits.is_empty() || digits.len() > 12 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("`{id}` is not an LCSC part number (expected C followed by digits, e.g. C25804)"));
    }
    Ok(format!("C{digits}"))
}

/// URL of the EasyEDA component endpoint for an LCSC part number ("C25804"); validates the id
/// (C + digits).
pub fn component_url(lcsc_id: &str) -> Result<String, String> {
    let id = normalize_lcsc_id(lcsc_id)?;
    Ok(format!("https://easyeda.com/api/products/{id}/components?version={EASYEDA_VERSION}"))
}

/// Reference prefixes of parts whose pins are plain terminals. The electrical pin types in the
/// EasyEDA library are unreliable for these (resistors and LEDs with "input" pins), so their
/// pins are imported as passive.
const PASSIVE_PREFIXES: &[&str] = &[
    "R", "RN", "RP", "RV", "VR", "C", "CP", "L", "FB", "D", "LED", "ZD", "TVS", "F", "FUSE", "X", "Y", "XTAL", "SW", "S", "K", "KEY",
    "RLY", "RL", "RELAY", "J", "P", "H", "CN", "CON", "USB", "JP", "TP", "BT", "BAT", "B", "BZ", "LS", "SP", "ANT", "T", "TR", "MIC",
    "NTC", "PTC", "MOV", "FL",
];

fn c_para(doc: &Value) -> Option<&Value> {
    doc.get("dataStr")?.get("head")?.get("c_para")
}

fn para(doc: &Value, key: &str) -> Option<String> {
    c_para(doc)?.get(key).and_then(value_text)
}

/// Convert the JSON body returned by the component endpoint (see [`component_url`]).
///
/// Accepts the whole response (`{"success": true, "result": {...}}`) or just its `result`.
pub fn convert_component(json: &Value) -> Result<Imported, String> {
    if json.get("success").and_then(|s| s.as_bool()) == Some(false) {
        let msg = json.get("message").and_then(value_text).unwrap_or_else(|| "no details".into());
        return Err(format!("EasyEDA reported a failure: {msg}"));
    }
    let result = match json.get("result") {
        Some(r) if r.is_object() => r,
        Some(_) => return Err("EasyEDA returned no component for this part number".into()),
        None => json,
    };
    if result.get("dataStr").is_none() {
        return Err("not an EasyEDA component response (no dataStr)".into());
    }
    let mut warnings = Vec::new();

    // ---- attributes ---------------------------------------------------------------------------
    let subparts: Vec<&Value> = result.get("subparts").and_then(|s| s.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    let attr = |key: &str| para(result, key).or_else(|| subparts.first().and_then(|s| para(s, key)));
    let title = result.get("title").and_then(value_text);
    let lcsc = result
        .get("lcsc")
        .and_then(|l| l.get("number"))
        .and_then(value_text)
        .or_else(|| attr("Supplier Part"))
        .and_then(|n| normalize_lcsc_id(&n).ok());
    let mpn = attr("Manufacturer Part").or_else(|| attr("name")).or_else(|| title.clone());
    let name = mpn.clone().or_else(|| lcsc.clone()).ok_or("the component has no name")?;
    let manufacturer = attr("Manufacturer");
    let package = result
        .get("packageDetail")
        .and_then(|p| p.get("title"))
        .and_then(value_text)
        .or_else(|| attr("package"));
    let prefix = attr("pre")
        .map(|p| p.split('?').next().unwrap_or("").trim().to_string())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "U".to_string());
    let tags: Vec<String> = result
        .get("tags")
        .and_then(|t| t.as_array())
        .map(|a| a.iter().filter_map(value_text).collect())
        .unwrap_or_default();
    let description = result.get("description").and_then(value_text).unwrap_or_else(|| {
        let mut parts = tags.clone();
        parts.extend(package.clone());
        parts.join(", ")
    });
    let passive = PASSIVE_PREFIXES.contains(&prefix.to_ascii_uppercase().as_str());

    // ---- symbol -------------------------------------------------------------------------------
    let main = symbol::parse_unit(result, &mut warnings)?;
    let mut pins: Vec<Pin> = Vec::new();
    let mut graphics = Vec::new();
    let mut flags: Vec<(bool, bool)> = Vec::new(); // (name visible, number visible) per pin
    let units;
    if subparts.is_empty() {
        units = 1;
        flags.extend(main.pins.iter().map(|p| (p.name_visible, p.number_visible)));
        symbol::place_unit(main, 0, "symbol", &mut pins, &mut graphics, &mut warnings);
    } else {
        // Multi-unit device: `subparts` holds one symbol document per unit. The main document is
        // then either empty or an alternative one-box drawing of the whole device.
        units = subparts.len() as u32;
        let main_numbers: BTreeSet<String> = main.pins.iter().map(|p| p.pin.number.clone()).collect();
        for (i, sp) in subparts.iter().enumerate() {
            let unit = symbol::parse_unit(sp, &mut warnings)?;
            flags.extend(unit.pins.iter().map(|p| (p.name_visible, p.number_visible)));
            symbol::place_unit(unit, i as u32 + 1, &format!("symbol unit {}", i + 1), &mut pins, &mut graphics, &mut warnings);
        }
        if !main_numbers.is_empty() {
            let unit_numbers: BTreeSet<String> = pins.iter().map(|p| p.number.clone()).collect();
            if unit_numbers != main_numbers {
                warnings.push("symbol: the units and the one-box drawing of this device list different pins; the units were imported".into());
            }
        }
    }
    if pins.is_empty() {
        warnings.push("symbol: no pins found".into());
    }
    if passive {
        for p in pins.iter_mut() {
            p.kind = PinType::Passive;
        }
    }
    let hide_pin_names = !flags.is_empty() && flags.iter().filter(|f| !f.0).count() * 2 > flags.len();
    let hide_pin_numbers = !flags.is_empty() && flags.iter().filter(|f| !f.1).count() * 2 > flags.len();

    // ---- footprint ----------------------------------------------------------------------------
    let footprint = match result.get("packageDetail") {
        Some(pkg) if pkg.is_object() => match footprint::convert_footprint(pkg, &mut warnings) {
            Ok(fp) => Some(fp),
            Err(e) => {
                warnings.push(format!("footprint: not imported ({e})"));
                None
            }
        },
        _ => {
            warnings.push("footprint: the response has no package".into());
            None
        }
    };
    if let Some(fp) = &footprint {
        let pads: BTreeSet<&str> = fp.pads.iter().map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect();
        let pin_numbers: BTreeSet<&str> = pins.iter().map(|p| p.number.as_str()).collect();
        let missing: Vec<&str> = pin_numbers.difference(&pads).copied().collect();
        if !missing.is_empty() {
            warnings.push(format!("pin(s) {} have no pad in footprint {}", missing.join(", "), fp.name));
        }
        let unused: Vec<&str> = pads.difference(&pin_numbers).copied().collect();
        if !unused.is_empty() {
            warnings.push(format!("pad(s) {} of footprint {} have no pin in the symbol", unused.join(", "), fp.name));
        }
    }

    // ---- properties ---------------------------------------------------------------------------
    let mut props = BTreeMap::new();
    // For passives the value attribute ("10kΩ", "100nF") is the useful default; else the name.
    let value = if passive { attr("Value").unwrap_or_else(|| name.clone()) } else { name.clone() };
    props.insert("value".to_string(), value);
    if let Some(l) = &lcsc {
        props.insert("lcsc".to_string(), l.clone());
    }
    if let Some(m) = &mpn {
        props.insert("mpn".to_string(), m.clone());
    }
    if let Some(m) = &manufacturer {
        props.insert("manufacturer".to_string(), m.clone());
    }
    if let Some(fp) = &footprint {
        props.insert("footprint".to_string(), fp.id.clone());
    }
    if let Some(d) = attr("Datasheet").or_else(|| attr("datasheet")).filter(|d| d.starts_with("http://") || d.starts_with("https://")) {
        props.insert("datasheet".to_string(), d);
    }

    let mut keywords: Vec<String> = Vec::new();
    for k in [Some(name.clone()), package.clone(), mpn.clone(), lcsc.clone()].into_iter().flatten().chain(tags.iter().cloned()) {
        let k = k.to_lowercase();
        if !k.is_empty() && !keywords.contains(&k) {
            keywords.push(k);
        }
    }

    let id = match &lcsc {
        Some(l) => format!("lcsc:{l}"),
        None => {
            warnings.push("the response carries no LCSC part number; the symbol id is derived from its name".into());
            format!("lcsc:{name}")
        }
    };
    let symbol = Symbol {
        id,
        name,
        prefix,
        description,
        keywords: keywords.join(" "),
        category: "LCSC".to_string(),
        units,
        power: false,
        hide_pin_names,
        hide_pin_numbers,
        pins,
        graphics,
        props,
    };
    Ok(Imported { symbol, footprint, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_url_accepts_lcsc_numbers() {
        assert_eq!(component_url("C25804").unwrap(), "https://easyeda.com/api/products/C25804/components?version=6.4.19.5");
        assert_eq!(component_url(" c2040 ").unwrap(), "https://easyeda.com/api/products/C2040/components?version=6.4.19.5");
    }

    #[test]
    fn component_url_rejects_everything_else() {
        for bad in ["", "C", "25804", "C25804/../x", "C25 804", "C25804?x=1", "CC123", "C12a", "C1234567890123", "C-1", "Ｃ123", "C١٢٣"] {
            assert!(component_url(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn failure_responses_are_errors() {
        let e = convert_component(&serde_json::json!({"success": false, "code": 404, "message": "not found"})).unwrap_err();
        assert!(e.contains("not found"));
        assert!(convert_component(&serde_json::json!({"success": true, "result": []})).is_err());
        assert!(convert_component(&serde_json::json!({"hello": 1})).is_err());
    }
}
