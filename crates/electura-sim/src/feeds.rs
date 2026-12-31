//! Sources and loads: what a part does to the nets on its pins.
//!
//! They are properties of the part, so they travel with the schematic, undo and every exporter:
//!
//! * `current`: what the part draws, in amperes;
//! * `supply`: what it supplies, in volts.
//!
//! A plain number is meant for the supply net of the part: the net on its power input pins, for
//! `supply` that on its power output pins. Where a part has several, or none, the value names the
//! pins: `3,7=0.5; 12=0.1` draws 0.5 A through pins 3 and 7 together and 0.1 A through pin 12. In a
//! `supply` every named pin has the voltage. A load with a minus sign puts current into the net, as
//! the ground pin of a part does.

use electura_core::netlist::{natural_cmp, Component, NetNode, Netlist};
use electura_core::{PinType, Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Holds its pins at a voltage.
    Source,
    /// Draws a current.
    Load,
}

impl Kind {
    pub fn property(self) -> &'static str {
        match self {
            Kind::Source => "supply",
            Kind::Load => "current",
        }
    }

    pub(crate) fn unit(self) -> char {
        match self {
            Kind::Source => 'V',
            Kind::Load => 'A',
        }
    }
}

/// One source or load: pins of one part on one net.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    #[serde(rename = "ref")]
    pub reference: String,
    pub kind: Kind,
    pub net: String,
    pub pins: Vec<String>,
    /// Volts, or amperes through all the pins together.
    pub value: f64,
}

/// All sources and loads of a project.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Feeds {
    pub feeds: Vec<Feed>,
    /// Those of parts that are not fitted: they do nothing.
    pub not_fitted: Vec<Feed>,
    /// Properties that say nothing usable, in words, with the part each belongs to.
    pub problems: Vec<Problem>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    #[serde(rename = "ref")]
    pub reference: String,
    pub message: String,
}

/// `0.5`, `500m`, `500 mA`, `3.3V`: a number, perhaps with a prefix and a unit.
fn number(text: &str, unit: char) -> Option<f64> {
    let t = text.trim();
    let t = t.strip_suffix([unit, unit.to_ascii_lowercase()]).unwrap_or(t).trim_end();
    let (t, scale) = match t.chars().last()? {
        'k' => (&t[..t.len() - 1], 1e3),
        'm' => (&t[..t.len() - 1], 1e-3),
        'u' => (&t[..t.len() - 1], 1e-6),
        'µ' | 'μ' => (&t[..t.len() - 2], 1e-6),
        _ => (t, 1.0),
    };
    // A comma is a decimal point where it cannot be anything else.
    let v: f64 = t.trim().replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v * scale)
}

/// The entries of a property: pins, or none for the supply net of the part, and a value.
pub(crate) type Entries = Vec<(Option<Vec<String>>, f64)>;

/// Read a property that names pins and values; `unit` may stand behind a value.
pub(crate) fn parse(text: &str, unit: char) -> Result<Entries, String> {
    let mut out = Vec::new();
    for entry in text.split(';').map(str::trim).filter(|e| !e.is_empty()) {
        let (pins, value) = match entry.rsplit_once('=') {
            Some((pins, value)) => (Some(pins.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect::<Vec<_>>()), value),
            None => (None, entry),
        };
        let value = number(value, unit).ok_or_else(|| format!("'{entry}' is not a number"))?;
        if pins.as_ref().is_some_and(Vec::is_empty) {
            return Err(format!("'{entry}' names no pin"));
        }
        out.push((pins, value));
    }
    Ok(out)
}

pub(crate) fn write(entries: &Entries) -> String {
    let one = |(pins, value): &(Option<Vec<String>>, f64)| match pins {
        Some(p) => format!("{}={value}", p.join(",")),
        None => value.to_string(),
    };
    entries.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// Whether a net is called what ground is called.
pub fn is_ground(net: &str) -> bool {
    let name = net.rsplit('/').next().unwrap_or(net).to_ascii_uppercase();
    matches!(name.as_str(), "0" | "0V" | "VSS" | "VSSA" | "VEE" | "EARTH") || name.contains("GND")
}

/// The pins of every component on its nets, as the net list has them.
struct Pins<'a>(BTreeMap<&'a str, Vec<(&'a NetNode, &'a str)>>);

impl<'a> Pins<'a> {
    fn new(netlist: &'a Netlist) -> Pins<'a> {
        let mut map: BTreeMap<&str, Vec<(&NetNode, &str)>> = BTreeMap::new();
        for net in &netlist.nets {
            for node in &net.nodes {
                map.entry(&node.reference).or_default().push((node, &net.name));
            }
        }
        map.values_mut().for_each(|v| v.sort_by(|a, b| natural_cmp(&a.0.pin, &b.0.pin)));
        Pins(map)
    }

    fn of(&self, reference: &str) -> &[(&'a NetNode, &'a str)] {
        self.0.get(reference).map_or(&[], Vec::as_slice)
    }

    /// The net a plain number is meant for, and the pins on it.
    fn usual(&self, reference: &str, kind: Kind) -> Result<(&'a str, Vec<String>), String> {
        let wanted = match kind {
            Kind::Source => PinType::PowerOut,
            Kind::Load => PinType::PowerIn,
        };
        let mut nets: Vec<&str> = self.of(reference).iter().filter(|(n, net)| n.pin_type == wanted && !is_ground(net)).map(|x| x.1).collect();
        nets.sort_by(|a, b| natural_cmp(a, b));
        nets.dedup();
        match nets[..] {
            [net] => Ok((net, self.of(reference).iter().filter(|(n, on)| *on == net && n.pin_type == wanted).map(|x| x.0.pin.clone()).collect())),
            [] => Err("it has no supply pin on a net".into()),
            _ => Err(format!("it has several supply nets ({})", nets.join(", "))),
        }
    }
}

fn of_component(c: &Component, pins: &Pins, out: &mut Feeds) {
    for kind in [Kind::Source, Kind::Load] {
        let Some(text) = c.props.get(kind.property()).filter(|t| !t.trim().is_empty()) else { continue };
        let mut problem = |why: String| out.problems.push(Problem { reference: c.reference.clone(), message: format!("The property '{}' of {} is '{text}', but {why}.", kind.property(), c.reference) });
        let entries = match parse(text, kind.unit()) {
            Ok(e) => e,
            Err(why) => {
                problem(why);
                continue;
            }
        };
        for (named, value) in entries {
            // Pins of one entry on different nets are one load per net.
            let mut by_net: BTreeMap<&str, Vec<String>> = BTreeMap::new();
            match named {
                None => match pins.usual(&c.reference, kind) {
                    Ok((net, list)) => drop(by_net.insert(net, list)),
                    Err(why) => problem(format!("{why}: choose the pins on the board under Voltage drop")),
                },
                Some(named) => {
                    for pin in named {
                        match pins.of(&c.reference).iter().find(|(n, _)| n.pin == pin) {
                            Some((_, net)) => by_net.entry(net).or_default().push(pin),
                            None => problem(format!("pin {pin} is on no net")),
                        }
                    }
                }
            }
            if by_net.len() > 1 && kind == Kind::Load {
                problem("its pins are on different nets: give each net a value of its own".into());
                continue;
            }
            for (net, pins) in by_net {
                let feed = Feed { reference: c.reference.clone(), kind, net: net.to_string(), pins, value };
                if c.dnp { out.not_fitted.push(feed) } else { out.feeds.push(feed) }
            }
        }
    }
}

/// The sources and loads of all parts.
pub fn feeds(netlist: &Netlist) -> Feeds {
    let pins = Pins::new(netlist);
    let mut out = Feeds::default();
    for c in &netlist.components {
        of_component(c, &pins, &mut out);
    }
    out
}

/// What [`assign`] is to do: give pins of a part on one net a source or a load, or take it away.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    #[serde(rename = "ref")]
    pub reference: String,
    pub net: String,
    /// Not given: neither source nor load.
    #[serde(default)]
    pub kind: Option<Kind>,
    /// Volts, or amperes through all the pins together.
    #[serde(default)]
    pub value: f64,
    /// Not given: all pins of the part on the net.
    #[serde(default)]
    pub pins: Option<Vec<String>>,
}

/// Write a source or load into the properties of the part. What the part has on other nets stays.
/// Parts of a sheet that is used several times share their properties; the references of the others
/// that change with this one are returned.
pub fn assign(project: &mut Project, netlist: &Netlist, a: &Assignment) -> Result<Vec<String>, String> {
    let component = netlist.components.iter().find(|c| c.reference == a.reference).ok_or_else(|| format!("There is no part {}.", a.reference))?;
    if !a.value.is_finite() {
        return Err("The value has to be a number.".into());
    }
    let all = Pins::new(netlist);
    let here: Vec<&str> = all.of(&a.reference).iter().filter(|x| x.1 == a.net).map(|x| x.0.pin.as_str()).collect();
    let chosen: Vec<String> = match &a.pins {
        None => here.iter().map(|p| p.to_string()).collect(),
        Some(p) => match p.iter().find(|p| !here.contains(&p.as_str())) {
            Some(p) => return Err(format!("Pin {p} of {} is not on {}.", a.reference, a.net)),
            None => p.clone(),
        },
    };
    if chosen.is_empty() {
        return Err(format!("{} has no pin on {}.", a.reference, a.net));
    }
    let mut changed: Vec<(&str, String)> = Vec::new();
    for kind in [Kind::Source, Kind::Load] {
        let old = component.props.get(kind.property()).map_or("", String::as_str);
        let usual = all.usual(&a.reference, kind).ok();
        let mut entries: Entries = Vec::new();
        // What cannot be read is replaced: it did nothing.
        for (pins, value) in parse(old, kind.unit()).unwrap_or_default() {
            let pins = match (pins, &usual) {
                (Some(p), _) => p,
                (None, Some((_, list))) => list.clone(),
                (None, None) => continue,
            };
            let rest: Vec<String> = pins.into_iter().filter(|p| !here.contains(&p.as_str())).collect();
            if !rest.is_empty() {
                entries.push((Some(rest), value));
            }
        }
        if a.kind == Some(kind) {
            entries.push((Some(chosen.clone()), a.value));
        }
        // One load on the supply net of the part is a plain number, as people write it by hand.
        if let ([(pins, value)], Some((_, list))) = (&entries[..], &usual) {
            if pins.as_ref() == Some(list) {
                entries = vec![(None, *value)];
            }
        }
        let new = write(&entries);
        if new != old {
            changed.push((kind.property(), new));
        }
    }
    Ok(set_properties(project, netlist, component, &changed))
}

/// Write properties into the part a component stands for; an empty text takes one away. Returns the
/// references of the other components that share the part.
pub(crate) fn set_properties(project: &mut Project, netlist: &Netlist, component: &Component, changed: &[(&str, String)]) -> Vec<String> {
    let mut twins = Vec::new();
    for unit in &component.units {
        let Some(part) = project.sheet_mut(&unit.sheet).and_then(|s| s.parts.iter_mut().find(|p| p.id == unit.part)) else { continue };
        for (key, text) in changed {
            match text.as_str() {
                // The symbol may have a value of its own, which an empty one hides.
                "" if !part.props.contains_key(*key) => drop(part.props.insert(key.to_string(), String::new())),
                "" => drop(part.props.remove(*key)),
                _ => drop(part.props.insert(key.to_string(), text.clone())),
            }
        }
        let shares = |c: &&Component| c.reference != component.reference && c.units.iter().any(|u| (&u.sheet, &u.part) == (&unit.sheet, &unit.part));
        twins.extend(netlist.components.iter().filter(shares).map(|c| c.reference.clone()));
    }
    twins.dedup();
    twins
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_people_write_them() {
        for (text, value) in [("0.5", 0.5), ("500m", 0.5), ("500 mA", 0.5), ("0,5 A", 0.5), ("-1.2", -1.2), ("250uA", 250e-6), ("250 µA", 250e-6)] {
            let got = number(text, 'A').unwrap_or_else(|| panic!("{text}"));
            assert!((got - value).abs() < 1e-12, "{text}: {got}");
        }
        assert_eq!(number("3.3V", 'V'), Some(3.3));
        for text in ["", "A", "lots", "NaN", "1 2"] {
            assert_eq!(number(text, 'A'), None, "{text}");
        }
    }

    #[test]
    fn a_property_says_which_pins() {
        let entries = parse("3, 7=500mA; 12=0.1", 'A').unwrap();
        assert_eq!(entries, vec![(Some(vec!["3".into(), "7".into()]), 0.5), (Some(vec!["12".into()]), 0.1)]);
        assert_eq!(write(&entries), "3,7=0.5; 12=0.1");
        assert_eq!(parse(&write(&entries), 'A').unwrap(), entries);
        assert_eq!(parse("5V", 'V').unwrap(), vec![(None, 5.0)]);
        assert!(parse("=5", 'V').is_err() && parse("3=x", 'V').is_err());
    }

    #[test]
    fn ground_by_its_name() {
        assert!(["GND", "AGND", "GND_PWR", "/power/GNDA", "0V", "VSS"].iter().all(|n| is_ground(n)));
        assert!(!["+5V", "VDD", "SIGNAL", "10V"].iter().any(|n| is_ground(n)));
    }
}
