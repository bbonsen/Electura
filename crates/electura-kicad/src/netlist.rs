//! Reading KiCad netlists (the `kicadsexpr` format written by
//! `kicad-cli sch export netlist` and by the schematic editor).

use electura_core::sexpr::{self, Sexpr};
use std::collections::BTreeSet;

/// One net of a KiCad netlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KicadNet {
    /// Net name as KiCad wrote it, e.g. `GND`, `/SDA`, `/Power/VOUT`, `Net-(R1-Pad2)`.
    pub name: String,
    /// `(reference, pin number)` of every component pin on the net, sorted.
    pub nodes: Vec<(String, String)>,
}

/// One component of a KiCad netlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KicadComponent {
    pub reference: String,
    pub value: String,
    pub footprint: String,
}

/// A parsed KiCad netlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KicadNetlist {
    pub components: Vec<KicadComponent>,
    pub nets: Vec<KicadNet>,
}

impl KicadNetlist {
    /// The connectivity as a set of pin groups: every net with at least `min_nodes` pins, as the
    /// set of its `REF.PIN` strings. Net names are left out, so two netlists can be compared
    /// even when unnamed nets are numbered differently.
    pub fn groups(&self, min_nodes: usize) -> BTreeSet<BTreeSet<String>> {
        self.nets
            .iter()
            .map(|n| n.nodes.iter().map(|(r, p)| format!("{r}.{p}")).collect::<BTreeSet<String>>())
            .filter(|g| g.len() >= min_nodes)
            .collect()
    }
}

/// Parse a KiCad netlist in `kicadsexpr` format.
pub fn parse_netlist(text: &str) -> Result<KicadNetlist, String> {
    let root = sexpr::parse(text).map_err(|e| format!("netlist: {e}"))?;
    if root.tag() != Some("export") {
        return Err(format!("not a KiCad netlist (expected '(export …', found '({} …')", root.tag().unwrap_or("?")));
    }
    let text_of = |node: &Sexpr, tag: &str| node.child_text(tag).unwrap_or("").to_string();
    let mut out = KicadNetlist::default();
    if let Some(components) = root.child("components") {
        for c in components.children("comp") {
            out.components.push(KicadComponent {
                reference: text_of(c, "ref"),
                value: text_of(c, "value"),
                footprint: text_of(c, "footprint"),
            });
        }
    }
    if let Some(nets) = root.child("nets") {
        for n in nets.children("net") {
            let mut nodes: Vec<(String, String)> = n.children("node").map(|node| (text_of(node, "ref"), text_of(node, "pin"))).collect();
            nodes.sort();
            out.nets.push(KicadNet { name: text_of(n, "name"), nodes });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nets_and_components() {
        let text = r#"(export (version "E")
            (components (comp (ref "R1") (value "10k") (footprint "Resistor_SMD:R_0603_1608Metric")) (comp (ref "C1") (value "1u")))
            (nets
              (net (code "1") (name "GND") (class "Default") (node (ref "R1") (pin "2") (pintype "passive")) (node (ref "C1") (pin "2")))
              (net (code "2") (name "unconnected-(R1-Pad1)") (node (ref "R1") (pin "1")))))"#;
        let nl = parse_netlist(text).unwrap();
        assert_eq!(nl.components.len(), 2);
        assert_eq!(nl.components[0].footprint, "Resistor_SMD:R_0603_1608Metric");
        assert_eq!(nl.nets[0].name, "GND");
        assert_eq!(nl.nets[0].nodes, [("C1".to_string(), "2".to_string()), ("R1".to_string(), "2".to_string())]);
        assert_eq!(nl.groups(2).len(), 1);
        assert_eq!(nl.groups(1).len(), 2);
        assert!(parse_netlist("(kicad_sch)").is_err());
    }
}
