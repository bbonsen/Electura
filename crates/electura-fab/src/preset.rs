//! What each board house wants: file names, columns, limits. All of it is data, in `presets/`; every
//! preset names the pages its facts come from and what could not be confirmed.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub files: Names,
    pub attributes: Attributes,
    pub drill: DrillFormat,
    pub unplated_slots: UnplatedSlots,
    /// How far solder mask openings reach beyond the copper, for pads that do not say.
    pub mask_margin: f64,
    /// Silkscreen lines are drawn at least this wide.
    pub silk_width: f64,
    pub bom: Table,
    pub placement: Placement,
    pub order_numbers: OrderNumbers,
    /// Where each upload goes on the site.
    pub upload: Upload,
    /// What the house offers, with its limits. Never empty.
    pub services: Vec<Service>,
    pub sources: Vec<Source>,
    pub unconfirmed: Vec<String>,
}

/// File names. `{name}` is the project and configuration, `{n}` the number of a copper layer from 1
/// at the top, `{i}` that of an inner layer from 1. A file without a name here is not written.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Names {
    pub copper_top: String,
    pub copper_inner: String,
    pub copper_bottom: String,
    pub mask_top: String,
    pub mask_bottom: String,
    pub paste_top: String,
    pub paste_bottom: String,
    pub silk_top: String,
    pub silk_bottom: String,
    pub outline: String,
    pub drill_plated: String,
    pub drill_unplated: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub netlist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
}

/// How Gerber X2 attributes are written.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Attributes {
    /// As X2 commands.
    X2,
    /// As comments in the form the standard defines, for readers that know plain RS-274X only.
    Comments,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DrillFormat {
    /// Excellon 2 as most programs write it, slots with `G85`.
    Excellon,
    /// The strict subset of Ucamco's NC format, slots routed.
    Xnc,
}

/// Where slots without plating go.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum UnplatedSlots {
    Drill,
    /// Drawn as cut-outs with the board outline.
    Outline,
}

/// A CSV file: titles and what goes under them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Table {
    pub columns: Vec<(String, String)>,
    /// Between the references of one line.
    pub separator: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_refs: Option<usize>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Placement {
    pub columns: Vec<(String, String)>,
    /// What the top and the bottom side are called.
    pub sides: [String; 2],
    /// Leave out parts with through-hole pins.
    #[serde(default)]
    pub smd_only: bool,
    /// One file for each side.
    #[serde(default)]
    pub per_side: bool,
}

/// What the house orders a part by.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrderNumbers {
    /// Part properties; one of them is enough.
    pub fields: Vec<String>,
    pub label: String,
    /// What a number looks like: `#` stands for one or more digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Upload {
    pub board: String,
    pub bom: String,
    pub placement: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Service {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_layers: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_layers: Option<usize>,
    /// Whether vias may end inside the board; not known when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blind_vias: Option<bool>,
    pub limits: Limits,
}

impl Service {
    pub fn makes(&self, layers: usize) -> bool {
        self.min_layers.is_none_or(|n| layers >= n) && self.max_layers.is_none_or(|n| layers <= n)
    }
}

/// The smallest the house makes, in millimetres. What is left out is not known.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Limits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via_drill: Option<f64>,
    /// Copper around the hole of a via.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via_ring: Option<f64>,
    /// Plated holes of components.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drill: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring: Option<f64>,
    /// Ring of vias and pads on boards with inner layers, where it differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring_inner: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unplated_drill: Option<f64>,
    /// Width of a plated slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unplated_slot: Option<f64>,
    /// Copper to the routed board edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<f64>,
    /// The same on inner layers, where it differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_inner: Option<f64>,
    /// From hole to hole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holes: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_size: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_size: Option<[f64; 2]>,
}

/// Where facts come from.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    pub facts: String,
    pub url: String,
    /// The date the page itself gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dated: Option<String>,
    pub read: String,
}

/// Every preset, the board houses first.
pub fn presets() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| {
        [
            include_str!("../presets/jlcpcb.json"),
            include_str!("../presets/pcbway.json"),
            include_str!("../presets/eurocircuits.json"),
            include_str!("../presets/generic.json"),
        ]
        .iter()
        .map(|text| serde_json::from_str(text).expect("a preset in presets/ is not valid"))
        .collect()
    })
}

/// The preset and service named `<preset>` or `<preset>/<service>`. Without a service, the first one
/// that makes boards with that many copper layers.
pub fn find(name: &str, layers: usize) -> Result<(&'static Preset, &'static Service), String> {
    let (preset, service) = name.split_once('/').map_or((name, None), |(p, s)| (p, Some(s)));
    let preset = presets().iter().find(|p| p.id == preset).ok_or_else(|| {
        let known: Vec<&str> = presets().iter().map(|p| p.id.as_str()).collect();
        format!("there is no preset '{preset}'; there are {}", known.join(", "))
    })?;
    let service = match service {
        Some(id) => preset.services.iter().find(|s| s.id == id).ok_or_else(|| format!("{} has no service '{id}'", preset.name))?,
        None => preset.services.iter().find(|s| s.makes(layers)).unwrap_or(&preset.services[preset.services.len() - 1]),
    };
    Ok((preset, service))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_complete() {
        let ids: Vec<&str> = presets().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["jlcpcb", "pcbway", "eurocircuits", "generic"]);
        for p in presets() {
            assert!(!p.services.is_empty() && !p.unconfirmed.is_empty(), "{}", p.id);
            assert!(p.sources.iter().all(|s| s.url.starts_with("https://") && s.read.len() == 10), "{}", p.id);
            assert_eq!(p.sources.is_empty(), p.id == "generic", "{}: a preset for a house says where its facts are from", p.id);
        }
    }

    #[test]
    fn a_service_is_chosen_by_the_number_of_layers() {
        assert_eq!(find("jlcpcb", 2).unwrap().1.id, "standard");
        assert_eq!(find("jlcpcb", 4).unwrap().1.id, "multilayer");
        assert_eq!(find("eurocircuits/pool", 2).unwrap().1.id, "pool");
        assert!(find("nobody", 2).unwrap_err().contains("jlcpcb"));
        assert!(find("jlcpcb/gold", 2).is_err());
    }
}
