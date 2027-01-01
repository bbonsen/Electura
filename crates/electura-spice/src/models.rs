//! Models from a maker's file: what is in it, and which of its nodes is which pin of the symbol.
//!
//! A `.subckt` has nodes in an order of its own, and only a comment says what they are. A wrong guess
//! gives wrong results that look right, so a pin is matched only when its name or a comment says what
//! it is. What is left is for the user to say.

use crate::deck::Outline;
use crate::kinds::{pin_name, Kind};
use electura_core::model::Symbol;
use serde::Serialize;

/// A model in a file, as it is shown to choose from.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub name: String,
    /// `circuit` for a `.subckt`; else `diode`, `npn`, `nmos`, …
    pub kind: String,
    pub nodes: Vec<Node>,
    /// Why Electura cannot calculate with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub name: String,
    /// What the file says about it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub about: String,
}

/// What a pin does, in words that files and symbols share.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Plus, Minus, High, Low, Out, Drain, Gate, Source, Collector, Base, Emitter, Anode, Cathode, In, Ground, Adjust, Reference, Trigger, Threshold, Discharge, Reset, Control, Enable,
}

/// The role a name or comment stands for. The longest words come first: `non-inverting input` has
/// `inverting input` in it.
pub fn role(text: &str) -> Option<Role> {
    use Role::*;
    let t: String = text.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || "+-".contains(c) { c } else { ' ' }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    const WHOLE: &[(Role, &[&str])] = &[
        (Plus, &["+", "in+", "+in", "inp", "vin+", "ip", "vinp", "vp in", "inplus", "noninv", "non-inv", "nin", "ain+", "in +", "+ in", "p in"]),
        (Minus, &["-", "in-", "-in", "inn", "vin-", "vinn", "inminus", "inv", "ain-", "in -", "- in", "n in", "inm"]),
        (High, &["vcc", "vdd", "v+", "vs+", "vccp", "+vcc", "+vs", "+v", "vs", "vpos", "vcc+", "vdd+", "avdd", "v +", "vplus", "vpp"]),
        (Low, &["vee", "vss", "v-", "vs-", "-vs", "-vcc", "-v", "vneg", "vcc-", "vss-", "vdd-", "avss", "v -", "vminus"]),
        (Out, &["out", "output", "vout", "vo", "o", "q", "aout"]),
        (Drain, &["d", "drain", "dd"]), (Gate, &["g", "gate"]), (Source, &["s", "source", "ss"]),
        (Collector, &["c", "collector"]), (Base, &["b", "base"]), (Emitter, &["e", "emitter"]),
        (Anode, &["a", "anode", "an"]), (Cathode, &["k", "cathode", "kathode", "ca", "cath"]),
        (In, &["in", "vin", "input", "vi"]), (Ground, &["gnd", "ground", "com", "common", "0v"]), (Adjust, &["adj", "adjust"]),
        (Reference, &["ref", "reference", "r"]), (Trigger, &["trig", "trigger", "tr", "trg"]), (Threshold, &["thr", "thres", "threshold", "thresh"]), (Discharge, &["dis", "disch", "discharge"]),
        (Reset, &["reset", "rst", "res", "rset"]), (Control, &["cv", "cont", "control", "ctrl", "cvolt", "control voltage"]), (Enable, &["en", "enable", "ce", "shdn", "on off"]),
    ];
    if let Some((r, _)) = WHOLE.iter().find(|(_, names)| names.contains(&t.as_str())) {
        return Some(*r);
    }
    const WITHIN: &[(Role, &[&str])] = &[
        (Plus, &["non-inverting", "noninverting", "non inverting", "positive input", "plus input"]),
        (Minus, &["inverting", "negative input", "minus input"]),
        (High, &["positive power", "positive supply", "positive rail", "pos supply", "pos power", "positive voltage", "supply positive"]),
        (Low, &["negative power", "negative supply", "negative rail", "neg supply", "neg power", "negative voltage", "supply negative"]),
        (Out, &["output"]), (Drain, &["drain"]), (Gate, &["gate"]), (Collector, &["collector"]), (Base, &["base"]), (Emitter, &["emitter"]), (Anode, &["anode"]), (Cathode, &["cathode"]),
        (Discharge, &["discharge"]), (Threshold, &["threshold"]), (Trigger, &["trigger"]), (Reset, &["reset"]), (Adjust, &["adjust"]), (Reference, &["reference"]), (Ground, &["ground", "common"]), (Enable, &["enable", "shutdown"]), (In, &["input"]), (Source, &["source"]),
    ];
    WITHIN.iter().find(|(_, names)| names.iter().any(|n| t.contains(n))).map(|w| w.0)
}

/// The kind of a `.model` in words, if it can be calculated.
fn kind_of(k: &str) -> Option<&'static str> {
    Some(match k {
        "d" => "diode",
        "npn" => "npn",
        "pnp" | "lpnp" => "pnp",
        "nmos" => "nmos",
        "pmos" => "pmos",
        "vdmos" => "mosfet",
        "njf" => "njfet",
        "pjf" => "pjfet",
        _ => return None,
    })
}

/// What a file offers. Parts of models that only serve others are left out when a circuit uses them.
pub fn read(text: &str) -> Result<Vec<Offer>, String> {
    let o = Outline::new(text)?;
    let mut out = Vec::new();
    for e in &o.entries {
        if !e.kind.is_empty() {
            if let Some(kind) = kind_of(&e.kind).or((e.kind == "like another").then_some("like another")) {
                out.push(Offer { name: e.name.clone(), kind: kind.into(), nodes: vec![], problem: None });
            }
            continue;
        }
        let notes = about(&o.extract(&e.name).unwrap_or_default(), &e.name, &e.pins);
        let nodes = e.pins.iter().zip(notes).map(|(n, about)| Node { name: n.clone(), about }).collect();
        out.push(Offer { name: e.name.clone(), kind: "circuit".into(), nodes, problem: None });
    }
    if out.is_empty() {
        return Err("There is no model in this file that Electura can use. It looks for lines that begin with .MODEL or .SUBCKT.".into());
    }
    Ok(out)
}

/// What the comments around a `.subckt` line say about its nodes.
fn about(text: &str, name: &str, nodes: &[String]) -> Vec<String> {
    let mut out = vec![String::new(); nodes.len()];
    let lines: Vec<&str> = text.lines().collect();
    let Some(at) = lines.iter().position(|l| {
        let mut w = l.split_whitespace();
        w.next().is_some_and(|x| x.eq_ignore_ascii_case(".subckt") || x.eq_ignore_ascii_case(".macro")) && w.next().is_some_and(|x| x.eq_ignore_ascii_case(name))
    }) else { return out };
    let first = lines[..at].iter().rposition(|l| !l.trim_start().starts_with('*')).map_or(0, |i| i + 1);
    let after = lines[at + 1..].iter().take_while(|l| l.trim_start().starts_with(['*', '+'])).count();
    let comments: Vec<&str> = lines[first..at].iter().chain(&lines[at + 1..at + 1 + after]).copied().filter(|l| l.trim_start().starts_with('*')).collect();
    // A ladder: every line names one node and has a bar for each of those that follow.
    //   * connections:  non-inverting input
    //   *               | inverting input
    //   *               | | positive supply
    let steps: Vec<(usize, String)> = comments.iter().filter_map(|l| {
        let bars = l.matches('|').count();
        let words: String = l.trim_start().trim_start_matches('*').replace('|', " ");
        let words = words.rsplit(':').next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        (!words.is_empty()).then_some((bars, words))
    }).collect();
    for start in 0..steps.len() {
        // The first line may have no bar at all, or one below its own words.
        let base = steps[start].0;
        let rungs: Vec<&str> = (0..nodes.len()).map_while(|k| steps.get(start + k).filter(|s| s.0 == base + k).map(|s| s.1.as_str())).collect();
        if base <= 1 && nodes.len() > 1 && rungs.len() == nodes.len() {
            return rungs.iter().map(|w| w.to_string()).collect();
        }
    }
    // `Node 1 -> Drain`, `1 = Drain`, `pin 1: Drain`.
    for l in &comments {
        let l = l.trim_start().trim_start_matches('*').trim();
        let l = ["node", "pin", "terminal"].iter().find_map(|w| l.get(..w.len()).filter(|h| h.eq_ignore_ascii_case(w)).map(|_| l[w.len()..].trim_start())).unwrap_or(l);
        let Some((node, rest)) = l.split_once(|c: char| c.is_whitespace() || "=:->".contains(c)) else { continue };
        let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || "=:->".contains(c)).trim();
        if let (Some(i), true) = (nodes.iter().position(|n| n.eq_ignore_ascii_case(node)), !rest.is_empty() && rest.len() < 60) {
            if role(rest).is_some() && out[i].is_empty() {
                out[i] = rest.to_string();
            }
        }
    }
    if out.iter().any(|t| !t.is_empty()) {
        return out;
    }
    // `* Connections: D G S`: as many words as nodes, and each of them a pin.
    for l in &comments {
        let words: Vec<&str> = l.trim_start().trim_start_matches('*').rsplit(':').next().unwrap_or("").split(|c: char| c.is_whitespace() || ",|".contains(c)).filter(|w| !w.is_empty()).collect();
        if words.len() == nodes.len() && words.len() > 1 && words.iter().all(|w| role(w).is_some()) {
            return words.iter().map(|w| w.to_string()).collect();
        }
    }
    out
}

/// Which pins of a symbol go to which nodes: one group for each of several alike units.
pub type Match = Vec<Vec<(String, String)>>;

/// `1=3, 2=2; 5=3`, as it stands in the property `modelPins`: pin of the symbol, node of the model.
pub fn parse_pins(text: &str) -> Match {
    text.split(';').map(|g| g.split(',').filter_map(|p| p.split_once('=')).map(|(a, b)| (a.trim().to_string(), b.trim().to_lowercase())).filter(|(a, b)| !a.is_empty() && !b.is_empty()).collect::<Vec<_>>()).filter(|g| !g.is_empty()).collect()
}

pub fn write_pins(m: &Match) -> String {
    m.iter().map(|g| g.iter().map(|(a, b)| format!("{a}={b}")).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>().join("; ")
}

/// Match the nodes of a circuit with the pins of a symbol, by what they are called. Nodes that stay open
/// are returned as well. `kind` says what the part is, if that is known.
pub fn fit(offer: &Offer, s: &Symbol, kind: Option<Kind>) -> (Match, Vec<String>) {
    let mut node_role: Vec<Option<Role>> = offer.nodes.iter().map(|n| role(&n.about).or_else(|| role(&n.name))).collect();
    let pin_role = |p: &electura_core::model::Pin| role(&pin_name(&p.name));
    // An adjustable regulator has no ground: what one calls adjust, the other may call common.
    if kind == Some(Kind::Regulator) {
        let adjusts = s.pins.iter().any(|p| pin_role(p) == Some(Role::Adjust));
        for r in node_role.iter_mut().flatten() {
            if adjusts && *r == Role::Ground {
                *r = Role::Adjust;
            }
        }
    }
    // The lower supply of a part may be its ground.
    let same = |a: Role, b: Role| a == b || matches!((a, b), (Role::Low, Role::Ground) | (Role::Ground, Role::Low)) || (kind == Some(Kind::Regulator) || kind == Some(Kind::Timer)) && matches!((a, b), (Role::High, Role::In) | (Role::In, Role::High));
    let mut units: Vec<u32> = s.pins.iter().map(|p| p.unit).filter(|u| *u > 0).collect();
    units.sort_unstable();
    units.dedup();
    // Units with the same pins as the first are as many circuits; the others, such as one with the
    // supply pins, belong to each of them.
    let names = |u: u32| {
        let mut n: Vec<String> = s.pins.iter().filter(|p| p.unit == u).map(|p| pin_name(&p.name)).collect();
        n.sort();
        n
    };
    let alike: Vec<u32> = units.iter().copied().filter(|u| names(*u) == names(units[0])).collect();
    let groups: Vec<Vec<&electura_core::model::Pin>> = if alike.len() > 1 {
        alike.iter().map(|u| s.pins.iter().filter(|p| p.unit == *u || !alike.contains(&p.unit)).collect()).collect()
    } else {
        vec![s.pins.iter().collect()]
    };
    let mut out = Vec::new();
    let mut open = Vec::new();
    for group in &groups {
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (i, n) in offer.nodes.iter().enumerate() {
            let free = |p: &&&electura_core::model::Pin| !pairs.iter().any(|x| x.0 == p.number);
            let by_name: Vec<_> = group.iter().filter(free).filter(|p| !p.name.is_empty() && pin_name(&p.name) == pin_name(&n.name) && !p.name.chars().all(|c| c.is_ascii_digit())).collect();
            let by_role: Vec<_> = group.iter().filter(free).filter(|p| node_role[i].zip(pin_role(p)).is_some_and(|(a, b)| same(a, b))).collect();
            let only = node_role[i].is_some_and(|r| node_role.iter().flatten().filter(|x| same(**x, r)).count() == 1);
            // Several pins with the same name are joined inside the part, so one of them will do.
            let one = |list: &[&&electura_core::model::Pin]| list.first().filter(|f| list.iter().all(|p| p.name == f.name)).map(|p| p.number.clone());
            match one(&by_name).or_else(|| if only { one(&by_role) } else { None }) {
                Some(pin) => pairs.push((pin, n.name.clone())),
                None if !open.contains(&n.name) => open.push(n.name.clone()),
                None => {}
            }
        }
        out.push(pairs);
    }
    (out, open)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symbol(name: &str) -> Symbol {
        electura_library::builtin().into_iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no {name}"))
    }

    fn pins(file: &str, name: &str, sym: &str, kind: Kind) -> String {
        let offers = read(file).unwrap();
        let (m, open) = fit(offers.iter().find(|o| o.name == name).unwrap(), &symbol(sym), Some(kind));
        assert!(open.is_empty(), "{open:?}");
        write_pins(&m)
    }

    #[test]
    fn nodes_find_their_pins() {
        let amp = "* connections:   non-inverting input\n*                |  inverting input\n*                |  |  positive power supply\n*                |  |  |  negative power supply\n*                |  |  |  |  output\n*                |  |  |  |  |\n.subckt AMP      1  2  3  4  5\nR1 1 2 1\n.ends\n";
        assert_eq!(pins(amp, "AMP", "MCP6001", Kind::OpAmp), "3=1, 4=2, 5=3, 2=4, 1=5");
        assert_eq!(pins(amp, "AMP", "LM358", Kind::OpAmp), "3=1, 2=2, 8=3, 4=4, 1=5; 5=1, 6=2, 8=3, 4=4, 7=5");
        let fet = ".SUBCKT irf 1 2 3\n**************\n* A tool made this\n**************\n* External Node Designations\n* Node 1 -> Drain\n* Node 2 -> Gate\n* Node 3 -> Source\nM1 1 2 3 3 MM\n.model MM NMOS\n.ENDS";
        assert_eq!(pins(fet, "irf", "Q_NMOS_GDS", Kind::Nmos), "2=1, 1=2, 3=3");
        assert_eq!(pins(".subckt X D G S\n.ends", "X", "2N7002", Kind::Nmos), "3=d, 1=g, 2=s");
        assert_eq!(pins("* Pins: IN+ IN- VCC VEE OUT\n.subckt Y 1 2 3 4 5\n.ends", "Y", "LM741", Kind::OpAmp), "3=1, 2=2, 7=3, 4=4, 6=5");
        assert_eq!(pins(".subckt T GND TRIG OUT RESET CONT THRES DISCH VCC\n.ends", "T", "NE555", Kind::Timer), "1=gnd, 2=trig, 3=out, 4=reset, 5=cont, 6=thres, 7=disch, 8=vcc");
        assert_eq!(pins(".subckt R IN OUT GND\n.ends", "R", "LM7805", Kind::Regulator), "1=in, 3=out, 2=gnd");
    }

    #[test]
    fn what_the_file_does_not_say_is_left_open() {
        let offers = read(".subckt M 1 2 3\nR1 1 2 1\n.ends").unwrap();
        let (m, open) = fit(&offers[0], &symbol("Q_NMOS_GDS"), Some(Kind::Nmos));
        assert_eq!(open, ["1", "2", "3"]);
        assert_eq!(write_pins(&m), "");
        assert_eq!(parse_pins("1=3, 2 = OUT; 5=3"), vec![vec![("1".into(), "3".into()), ("2".into(), "out".into())], vec![("5".into(), "3".into())]]);
        assert!(read("hello").unwrap_err().contains(".SUBCKT"));
        assert_eq!(read(".model A D(IS=1)\n.model B NPN\n.model C CORE(A=1)").unwrap().iter().map(|o| o.kind.as_str()).collect::<Vec<_>>(), ["diode", "npn"]);
    }
}
