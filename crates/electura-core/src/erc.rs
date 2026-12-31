//! Electrical rule check.
//!
//! The check is deliberately quiet: it reports what is very likely a mistake and explains each
//! finding in plain words. In particular a power net counts as supplied when anything that could
//! plausibly supply it (a regulator output, a connector, a passive part) is on it. Where that says
//! nothing about the real source, the flag `Supplied` on the net settles it.

use crate::model::*;
use crate::netlist::{analyze, natural_cmp, Analysis, Issue, Netlist, Severity};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ErcReport {
    pub issues: Vec<Issue>,
    pub errors: usize,
    pub warnings: usize,
    pub netlist: Netlist,
}

/// Run the electrical rule check on a project.
pub fn check(project: &Project) -> ErcReport {
    let analysis = analyze(project);
    let issues = check_analysis(project, &analysis);
    ErcReport {
        errors: issues.iter().filter(|i| i.severity == Severity::Error).count(),
        warnings: issues.iter().filter(|i| i.severity == Severity::Warning).count(),
        issues,
        netlist: analysis.netlist,
    }
}

fn can_source_power(kind: PinType) -> bool {
    !matches!(kind, PinType::PowerIn | PinType::Input | PinType::Nc)
}

fn can_drive(kind: PinType) -> bool {
    !matches!(kind, PinType::Input | PinType::PowerIn | PinType::Nc)
}

/// Apply the rules to an existing analysis.
pub fn check_analysis(project: &Project, a: &Analysis) -> Vec<Issue> {
    let mut issues = a.issues.clone();
    let pin_label = |p: &crate::netlist::PinFact| {
        if p.name.is_empty() || p.name == "~" || p.name == p.number {
            format!("{} pin {}", p.reference, p.number)
        } else {
            format!("{} pin {} ({})", p.reference, p.number, p.name)
        }
    };

    // --- pins ---------------------------------------------------------------------------------
    for p in &a.pins {
        let at = (Some(p.x), Some(p.y));
        if p.power_symbol {
            if !p.connected {
                issues.push(Issue {
                    severity: Severity::Warning,
                    code: "power-symbol-unconnected".into(),
                    message: format!("Power symbol '{}' is not connected to anything.", a.netlist.nets[p.net].name),
                    path: p.path.clone(),
                    sheet: p.sheet.clone(),
                    x: at.0,
                    y: at.1,
                    items: vec![p.part.clone()],
                });
            }
            continue;
        }
        if p.supply_flag {
            if !p.connected {
                issues.push(Issue {
                    severity: Severity::Warning,
                    code: "supply-flag-unconnected".into(),
                    message: "This flag marks a net as supplied, but is not on one. Put it on a wire or a pin.".into(),
                    path: p.path.clone(),
                    sheet: p.sheet.clone(),
                    x: at.0,
                    y: at.1,
                    items: vec![p.part.clone()],
                });
            }
            continue;
        }
        if p.no_connect && p.connected {
            issues.push(Issue {
                severity: Severity::Warning,
                code: "no-connect-connected".into(),
                message: format!("{} is marked no-connect but is connected.", pin_label(p)),
                path: p.path.clone(),
                sheet: p.sheet.clone(),
                x: at.0,
                y: at.1,
                items: vec![p.part.clone()],
            });
        }
        if !p.connected && !p.no_connect && p.kind != PinType::Nc && !p.hidden {
            issues.push(Issue {
                severity: Severity::Warning,
                code: "pin-unconnected".into(),
                message: format!("{} is not connected. Wire it, or mark it with a no-connect flag.", pin_label(p)),
                path: p.path.clone(),
                sheet: p.sheet.clone(),
                x: at.0,
                y: at.1,
                items: vec![p.part.clone()],
            });
        }
    }

    // --- nets ---------------------------------------------------------------------------------
    for (ni, net) in a.netlist.nets.iter().enumerate() {
        let fact = &a.net_facts[ni];
        // A flag is a statement about the net, not a part that drives it.
        let real: Vec<&crate::netlist::PinFact> =
            fact.pins.iter().map(|&p| &a.pins[p]).filter(|p| !p.power_symbol && !p.supply_flag).collect();
        let flagged = fact.pins.iter().any(|&p| a.pins[p].supply_flag);
        let has_power_symbol = fact.pins.iter().any(|&p| a.pins[p].power_symbol);
        let located = |sev: Severity, code: &str, message: String, pin: Option<&crate::netlist::PinFact>| match pin {
            Some(p) => Issue {
                severity: sev,
                code: code.into(),
                message,
                path: p.path.clone(),
                sheet: p.sheet.clone(),
                x: Some(p.x),
                y: Some(p.y),
                items: vec![p.part.clone()],
            },
            None => {
                let (path, sheet, x, y, item) =
                    fact.anchor.clone().unwrap_or_else(|| ("/".into(), project.root.clone(), 0.0, 0.0, String::new()));
                Issue { severity: sev, code: code.into(), message, path, sheet, x: Some(x), y: Some(y), items: vec![item] }
            }
        };

        // Two outputs fighting each other.
        let outputs: Vec<&&crate::netlist::PinFact> =
            real.iter().filter(|p| matches!(p.kind, PinType::Output | PinType::PowerOut)).collect();
        if outputs.len() > 1 {
            let list: Vec<String> = outputs.iter().map(|p| pin_label(p)).collect();
            issues.push(located(
                Severity::Error,
                "output-conflict",
                format!("Net '{}' is driven by more than one output: {}.", net.name, list.join(", ")),
                Some(outputs[1]),
            ));
        }

        // Inputs nobody drives.
        let driven = has_power_symbol || flagged || real.iter().any(|p| can_drive(p.kind));
        if !driven {
            if let Some(input) = real.iter().find(|p| p.kind == PinType::Input) {
                if real.len() > 1 || fact.has_local_label {
                    issues.push(located(
                        Severity::Warning,
                        "input-undriven",
                        format!("Net '{}' has inputs but nothing drives it ({}).", net.name, pin_label(input)),
                        Some(input),
                    ));
                }
            }
        }

        // Power inputs with no possible supply.
        if let Some(pin) = real.iter().find(|p| p.kind == PinType::PowerIn) {
            let supplied = flagged || real.iter().any(|p| can_source_power(p.kind)) || fact.has_port || fact.has_block_pin;
            if !supplied && (real.len() > 1 || has_power_symbol || net.named) {
                issues.push(located(
                    Severity::Warning,
                    "power-unsupplied",
                    format!(
                        "Power net '{}' feeds {} but nothing supplies it (no regulator output, connector or other source). If it is supplied all the same, put the flag 'Supplied' on it.",
                        net.name,
                        pin_label(pin)
                    ),
                    Some(pin),
                ));
            }
        }

        // A label that leads nowhere.
        if fact.has_local_label && !fact.has_port && !fact.has_block_pin && !net.global && real.len() == 1 && !has_power_symbol && !flagged {
            issues.push(located(
                Severity::Warning,
                "net-single-pin",
                format!("Net '{}' connects only {}. Is a label with the same name missing elsewhere?", net.name, pin_label(real[0])),
                None,
            ));
        }
    }

    // --- references -----------------------------------------------------------------------------
    for c in &a.netlist.components {
        let first = &c.units[0];
        if c.reference.ends_with('?') || c.reference.is_empty() {
            for u in &c.units {
                issues.push(Issue {
                    severity: Severity::Error,
                    code: "unannotated".into(),
                    message: format!("'{}' has no number yet. Run Annotate to number it.", c.reference),
                    path: u.path.clone(),
                    sheet: u.sheet.clone(),
                    x: None,
                    y: None,
                    items: vec![u.part.clone()],
                });
            }
            continue;
        }
        // Units of one device must use the same symbol and each unit number once.
        let mut seen: BTreeMap<u32, &crate::netlist::ComponentUnit> = BTreeMap::new();
        for u in &c.units {
            let symbol = project
                .sheet(&u.sheet)
                .and_then(|s| s.parts.iter().find(|p| p.id == u.part))
                .map(|p| p.symbol.as_str())
                .unwrap_or("");
            let clash = symbol != c.symbol || seen.contains_key(&u.unit) || u.path != first.path;
            if clash {
                issues.push(Issue {
                    severity: Severity::Error,
                    code: "duplicate-ref".into(),
                    message: format!("Reference '{}' is used by more than one part.", c.reference),
                    path: u.path.clone(),
                    sheet: u.sheet.clone(),
                    x: None,
                    y: None,
                    items: vec![u.part.clone()],
                });
            } else {
                seen.insert(u.unit, u);
            }
        }
    }

    // Fill in positions of part-level issues from the part itself.
    for i in issues.iter_mut() {
        if i.x.is_none() {
            if let Some(part) = project.sheet(&i.sheet).and_then(|s| s.parts.iter().find(|p| i.items.contains(&p.id))) {
                i.x = Some(part.x);
                i.y = Some(part.y);
            }
        }
    }
    issues.sort_by(|x, y| {
        x.severity
            .cmp(&y.severity)
            .then_with(|| natural_cmp(&x.path, &y.path))
            .then_with(|| x.code.cmp(&y.code))
            .then_with(|| natural_cmp(&x.message, &y.message))
    });
    issues
}
