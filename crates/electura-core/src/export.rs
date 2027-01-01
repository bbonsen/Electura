//! Netlist exports.

use crate::netlist::Netlist;
use crate::sexpr::{self, Sexpr};

fn pin_type_name(kind: crate::model::PinType) -> &'static str {
    use crate::model::PinType::*;
    match kind {
        Input => "input",
        Output => "output",
        Bidirectional => "bidirectional",
        TriState => "tri_state",
        Passive => "passive",
        PowerIn => "power_in",
        PowerOut => "power_out",
        OpenCollector => "open_collector",
        OpenEmitter => "open_emitter",
        Nc => "no_connect",
        Unspecified => "unspecified",
    }
}

/// KiCad netlist (`.net`, S-expression format): import it in KiCad's PCB editor with
/// File > Import > Netlist to lay out a board from an Electura schematic.
pub fn kicad_netlist(netlist: &Netlist, project_name: &str) -> String {
    fn s(v: impl AsRef<str>) -> Sexpr {
        Sexpr::Str(v.as_ref().to_string())
    }
    let tag = Sexpr::tagged;
    let mut comps = Vec::new();
    for c in &netlist.components {
        let mut items = vec![
            tag("ref", vec![s(&c.reference)]),
            tag("value", vec![s(if c.value.is_empty() { "~" } else { &c.value })]),
        ];
        if !c.footprint.is_empty() {
            // KiCad footprint ids are `Library:Name`; Electura ids carry a source prefix.
            let fp = c.footprint.strip_prefix("kicad:").unwrap_or(&c.footprint);
            items.push(tag("footprint", vec![s(fp)]));
        }
        for (k, v) in &c.props {
            if k == "footprint" || v.is_empty() {
                continue;
            }
            let name = match k.as_str() {
                "lcsc" => "LCSC",
                "mouser" => "Mouser",
                "digikey" => "Digi-Key",
                "mpn" => "MPN",
                "manufacturer" => "Manufacturer",
                "datasheet" => "Datasheet",
                other => other,
            };
            items.push(tag("property", vec![tag("name", vec![s(name)]), tag("value", vec![s(v)])]));
        }
        if c.dnp {
            items.push(tag("property", vec![tag("name", vec![s("dnp")])]));
        }
        comps.push(tag("comp", items));
    }
    let mut nets = Vec::new();
    for (i, n) in netlist.nets.iter().filter(|n| !n.nodes.is_empty()).enumerate() {
        let mut items = vec![tag("code", vec![s((i + 1).to_string())]), tag("name", vec![s(&n.name)])];
        for node in &n.nodes {
            let mut fields = vec![tag("ref", vec![s(&node.reference)]), tag("pin", vec![s(&node.pin)])];
            if !node.pin_name.is_empty() && node.pin_name != "~" {
                fields.push(tag("pinfunction", vec![s(&node.pin_name)]));
            }
            fields.push(tag("pintype", vec![s(pin_type_name(node.pin_type))]));
            items.push(tag("node", fields));
        }
        nets.push(tag("net", items));
    }
    let root = tag(
        "export",
        vec![
            tag("version", vec![s("E")]),
            tag(
                "design",
                vec![
                    tag("source", vec![s(project_name)]),
                    tag("tool", vec![s(format!("Electura {}", env!("CARGO_PKG_VERSION")))]),
                ],
            ),
            tag("components", comps),
            tag("nets", nets),
        ],
    );
    sexpr::to_string(&root)
}
