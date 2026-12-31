//! Which symbols and footprints of a library could belong to a part from a source that has neither.
//!
//! These are suggestions with a reason, for a person to choose from. Nothing here decides: without a
//! reason there is no suggestion, and where two would do, both are given.

use electura_core::Symbol;
use serde::Serialize;

use crate::part::{plain, Found};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub id: String,
    pub name: String,
    /// Why it is suggested, in words.
    pub why: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Fit {
    pub symbols: Vec<Suggestion>,
    /// For the symbol asked about; without one, by the package alone.
    pub footprints: Vec<Suggestion>,
    /// The value as it is written in a schematic (`10k`, `100n`), where the description has one.
    pub value: Option<String>,
}

/// A footprint to choose from.
#[derive(Clone, Debug)]
pub struct Footprint {
    pub id: String,
    pub pads: usize,
}

const MOST: usize = 12;

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '/' | '|')).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// The first of a kind that is described counts, so the narrow ones come before the wide ones. Each
/// has the words that tell it (all of a group, any of the groups), the symbols, and what it is called.
type Kind = (&'static [&'static [&'static str]], &'static [&'static str], &'static str);

const KINDS: &[Kind] = &[
    (&[&["ferrite", "bead"]], &["FerriteBead"], "a ferrite bead"),
    (&[&["led", "rgb"]], &["LED_RGBA", "LED_RGBK", "LED_RAGB", "LED_RKGB"], "an RGB LED; compare the pins with the datasheet"),
    (&[&["led"], &["leds"]], &["LED"], "an LED"),
    (&[&["tvs"]], &["D_TVS_Unidirectional", "D_TVS_Bidirectional"], "a TVS diode; the datasheet says whether it works in both directions"),
    (&[&["zener"]], &["D_Zener"], "a Zener diode"),
    (&[&["photodiode"]], &["D_Photo"], "a photodiode"),
    (&[&["bridge", "rectifier"], &["bridge", "rect"]], &["D_Bridge_+-AA", "D_Bridge_+AA-"], "a bridge rectifier; compare the pins with the datasheet"),
    (&[&["schottky", "diode"], &["schottky", "rectifier"], &["schottky", "diodes"]], &["D_Schottky"], "a Schottky diode"),
    (&[&["diode"], &["diodes"], &["rectifier"]], &["D"], "a diode"),
    (&[&["ntc"]], &["Thermistor_NTC"], "an NTC thermistor"),
    (&[&["ptc", "resettable"], &["pptc"], &["polyfuse"]], &["Polyfuse"], "a resettable fuse"),
    (&[&["varistor"]], &["Varistor"], "a varistor"),
    (&[&["potentiometer"], &["trimmer"], &["trimpot"]], &["R_Potentiometer", "R_Trimmer"], "a variable resistor"),
    (&[&["resistor", "array"], &["resistor", "network"], &["res", "array"], &["res", "ntwrk"]], &["R_Pack02", "R_Pack04", "R_Pack08", "R_Network04", "R_Network08"], "several resistors; compare the pins with the datasheet"),
    (&[&["resistor"], &["resistors"], &["res"]], &["R", "R_US"], "a resistor"),
    (
        &[&["capacitor", "electrolytic"], &["capacitors", "electrolytic"], &["cap", "electrolytic"], &["cap", "alum"], &["cap", "tant"], &["capacitor", "tantalum"], &["capacitors", "tantalum"], &["cap", "polymer"]],
        &["C_Polarized"],
        "a capacitor with a plus and a minus",
    ),
    (&[&["capacitor"], &["capacitors"], &["cap"], &["mlcc"]], &["C"], "a capacitor"),
    (&[&["inductor"], &["inductors"], &["ind"], &["choke"]], &["L", "L_Core"], "an inductor"),
    (&[&["crystal"], &["crystals"], &["xtal"]], &["Crystal", "Crystal_GND24"], "a crystal; with four pads two of them are usually ground"),
    (&[&["resonator"]], &["Resonator"], "a resonator"),
    (&[&["fuse"]], &["Fuse"], "a fuse"),
    (&[&["mosfet", "n-ch"], &["mosfet", "n-channel"], &["mosfet", "nmos"]], &["Q_NMOS_GSD", "Q_NMOS_GDS", "Q_NMOS_SGD", "Q_NMOS_DGS"], "an n-channel MOSFET; the letters are the order of its pins, see the datasheet"),
    (&[&["mosfet", "p-ch"], &["mosfet", "p-channel"], &["mosfet", "pmos"]], &["Q_PMOS_GSD", "Q_PMOS_GDS", "Q_PMOS_SGD", "Q_PMOS_DGS"], "a p-channel MOSFET; the letters are the order of its pins, see the datasheet"),
    (&[&["npn", "darlington"]], &["Q_NPN_Darlington_BCE"], "an NPN Darlington transistor; the letters are the order of its pins, see the datasheet"),
    (&[&["pnp", "darlington"]], &["Q_PNP_Darlington_BCE"], "a PNP Darlington transistor; the letters are the order of its pins, see the datasheet"),
    (&[&["npn"]], &["Q_NPN_BEC", "Q_NPN_BCE", "Q_NPN_EBC", "Q_NPN_ECB", "Q_NPN_CBE"], "an NPN transistor; the letters are the order of its pins, see the datasheet"),
    (&[&["pnp"]], &["Q_PNP_BEC", "Q_PNP_BCE", "Q_PNP_EBC", "Q_PNP_ECB", "Q_PNP_CBE"], "a PNP transistor; the letters are the order of its pins, see the datasheet"),
    (&[&["switch", "tactile"], &["switches", "tactile"]], &["SW_Push", "SW_Push_4Pin"], "a push button"),
    (&[&["buzzer"], &["buzzers"]], &["Buzzer"], "a buzzer"),
];

/// A description with one of these is of something that works with the parts above, not one of them.
const OTHERS: &[&str] = &[
    "ic", "driver", "drivers", "controller", "controllers", "regulator", "regulators", "amplifier", "amplifiers", "converter", "converters", "mcu", "microcontroller",
    "microcontrollers", "kit", "kits", "holder", "holders", "tester", "module", "modules", "clip", "tool", "socket", "optocoupler", "optocouplers", "oscillator", "oscillators",
];

fn kind(description: &str) -> Option<&'static Kind> {
    let said = words(description);
    let has = |w: &str| said.iter().any(|s| s == w || s.strip_prefix(w).is_some_and(|rest| rest.starts_with('-') && w.len() > 3));
    if OTHERS.iter().any(|w| said.iter().any(|s| s == w)) {
        return None;
    }
    KINDS.iter().find(|(groups, _, _)| groups.iter().any(|g| g.iter().all(|w| has(w))))
}

/// The part number a symbol is made for: its name without the package behind it, and without the
/// letters that stand for a choice (`BZX84Cxx`).
fn made_for(symbol: &Symbol) -> Option<String> {
    let base = symbol.name.split('_').next().unwrap_or_default().trim_end_matches('x');
    let base = plain(base);
    (base.len() >= 4 && base.chars().any(|c| c.is_ascii_digit())).then_some(base)
}

/// Does this part number belong to the part a symbol is made for? `LM358DR` is an LM358, `LM3580` is not.
/// Makers put letters of their own in front of numbers that begin with a digit (`SN74HC595N`).
fn belongs(mpn: &str, base: &str) -> bool {
    let begins = |mpn: &str| {
        let Some(rest) = mpn.strip_prefix(base) else { return false };
        !(base.ends_with(|c: char| c.is_ascii_digit()) && rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    let own = mpn.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    begins(mpn) || (base.starts_with(|c: char| c.is_ascii_digit()) && mpn.len() - own.len() <= 3 && begins(own))
}

fn symbols<'a>(part: &Found, library: &'a [&'a Symbol]) -> Vec<Suggestion> {
    let mpn = plain(&part.mpn);
    let suggest = |s: &Symbol, why: String| Suggestion { id: s.id.clone(), name: s.name.clone(), why };
    let all = || library.iter().filter(|s| !s.power);
    let mut out: Vec<Suggestion> = Vec::new();
    if !mpn.is_empty() {
        out.extend(all().filter(|s| s.props.get("mpn").is_some_and(|m| plain(m) == mpn)).map(|s| suggest(s, format!("made for {}", part.mpn))));
        let mut named: Vec<(usize, bool, &Symbol)> = all().filter_map(|s| made_for(s).filter(|b| belongs(&mpn, b)).map(|b| (b.len(), s))).map(|(n, s)| {
            // Of one part in several packages, the one with the package that was found comes first.
            let case = s.name.split_once('_').map_or("", |x| x.1);
            (n, !case.is_empty() && cases(&part.package, &part.description).iter().any(|c| case.to_uppercase().starts_with(&c.0)), *s)
        }).collect();
        named.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then_with(|| a.2.name.cmp(&b.2.name)));
        let longest = named.first().map_or(0, |n| n.0);
        out.extend(named.into_iter().filter(|n| n.0 == longest).map(|(n, _, s)| suggest(s, format!("the part number begins with {}; compare the pins with the datasheet", if s.name.len() >= n { &s.name[..n] } else { &s.name }))));
    }
    if out.is_empty() {
        if let Some((_, names, what)) = kind(&part.description) {
            out.extend(names.iter().filter_map(|n| library.iter().find(|s| s.id == format!("builtin:{n}"))).map(|s| suggest(s, format!("the description reads as {what}"))));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|s| seen.insert(s.id.clone()));
    out.truncate(MOST);
    out
}

/// Packages by the beginning of their footprint's name, with the other names they go by.
const CASES: &[(&str, &[&str])] = &[
    ("SOIC", &["SOIC", "SO", "SOP"]),
    ("TSSOP", &["TSSOP"]),
    ("SSOP", &["SSOP"]),
    ("QSOP", &["QSOP"]),
    ("MSOP", &["MSOP"]),
    ("VSSOP", &["VSSOP"]),
    ("DIP", &["DIP", "PDIP"]),
    ("QFN", &["QFN", "VQFN", "WQFN", "UQFN"]),
    ("DFN", &["DFN", "WDFN", "VDFN", "UDFN", "TDFN"]),
    ("LQFP", &["LQFP"]),
    ("TQFP", &["TQFP"]),
    ("SOT-23", &["SOT-23", "SOT23", "TO-236", "TSOT-23"]),
    ("SOT-223", &["SOT-223", "SOT223", "TO-261"]),
    ("SOT-89", &["SOT-89", "SOT89", "TO-243"]),
    ("SOT-323_SC-70", &["SOT-323", "SOT323", "SC-70"]),
    ("SOT-363_SC-70", &["SOT-363", "SOT363"]),
    ("SOT-353_SC-70", &["SOT-353", "SOT353"]),
    ("SOT-523", &["SOT-523", "SOT523"]),
    ("SOT-563", &["SOT-563", "SOT563"]),
    ("SOT-143", &["SOT-143", "SOT143"]),
    ("TO-92", &["TO-92", "TO92", "TO-226"]),
    ("TO-126", &["TO-126", "TO126", "TO-225"]),
    ("TO-220", &["TO-220", "TO220", "TO-220AB"]),
    ("TO-247", &["TO-247", "TO247"]),
    ("TO-252", &["TO-252", "TO252", "DPAK"]),
    ("TO-263", &["TO-263", "TO263", "D2PAK", "D²PAK"]),
    ("D_SOD-123", &["SOD-123", "SOD123"]),
    ("D_SOD-323", &["SOD-323", "SOD323"]),
    ("D_SOD-523", &["SOD-523", "SOD523"]),
    ("D_SMA", &["SMA", "DO-214AC"]),
    ("D_SMB", &["SMB", "DO-214AA"]),
    ("D_SMC", &["SMC", "DO-214AB"]),
    ("D_MiniMELF", &["MINIMELF", "SOD-80", "SOD-80C"]),
    ("D_DO-35", &["DO-35", "DO-204AH"]),
    ("D_DO-41", &["DO-41", "DO-204AL"]),
    ("D_DO-201AD", &["DO-201AD"]),
];

/// Chip sizes in hundredths of an inch, as everybody writes them.
const CHIPS: &[&str] = &["0201", "0402", "0603", "0805", "1008", "1206", "1210", "1812", "2010", "2220", "2512"];

/// The packages a text names: the beginning of the footprint's name, how many pins if it says so, and
/// the words it was read from. The words of the package count before those of the description.
fn cases(package: &str, description: &str) -> Vec<(String, Option<usize>, String)> {
    let mut out: Vec<(String, Option<usize>, String)> = Vec::new();
    for text in [package, description] {
        for word in words(text) {
            let word = word.to_uppercase();
            if CHIPS.contains(&word.as_str()) {
                // "0201 (0603 Metric)": the first is the size, the second the same in millimetres.
                if !out.iter().any(|c| CHIPS.contains(&c.0.as_str())) {
                    out.push((word.clone(), Some(2), word));
                }
                continue;
            }
            // "8-SOIC" and "SOIC-8" are the same.
            let count = |s: &str| s.parse::<usize>().ok().filter(|n| (2..=300).contains(n));
            let (front, name) = word.split_once('-').map_or((None, word.as_str()), |(n, rest)| count(n).map_or((None, word.as_str()), |n| (Some(n), rest)));
            for (case, names) in CASES {
                let Some(rest) = names.iter().filter_map(|n| name.strip_prefix(n)).min_by_key(|r| r.len()) else { continue };
                let pins = match rest.strip_prefix('-').unwrap_or(rest) {
                    "" => front,
                    n if rest.starts_with('-') || !case.ends_with(|c: char| c.is_ascii_digit()) => match count(n.split(['-', 'W', 'N', 'E']).next().unwrap_or("")) {
                        Some(n) => Some(n),
                        None => continue,
                    },
                    _ => continue,
                };
                if !out.iter().any(|c| c.0 == *case) {
                    out.push((case.to_string(), pins, word.clone()));
                }
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

/// What footprints of two-pin parts begin with, by the reference letter of the part.
fn chip_family(symbol: Option<&Symbol>) -> Option<&'static str> {
    let symbol = symbol?;
    Some(match (symbol.prefix.as_str(), symbol.name.contains("LED")) {
        (_, true) => "LED_",
        ("R" | "RV" | "TH", _) => "R_",
        ("C", _) => "C_",
        ("L" | "FB", _) => "L_",
        ("D", _) => "D_",
        _ => return None,
    })
}

fn footprints(part: &Found, symbol: Option<&Symbol>, library: &[Footprint]) -> Vec<Suggestion> {
    let pins = symbol.map(|s| s.pins.iter().map(|p| &p.number).collect::<std::collections::BTreeSet<_>>().len());
    let name = |id: &str| id.rsplit(':').next().unwrap_or(id).to_string();
    let mut out: Vec<Suggestion> = Vec::new();
    for (case, count, read) in cases(&part.package, &part.description) {
        let chip = CHIPS.contains(&case.as_str());
        let begins = match (chip, chip_family(symbol)) {
            (true, Some(family)) => format!("{family}{case}_"),
            (true, None) => continue,
            (false, _) => case.clone(),
        };
        // A pad beneath the chip is a connection of its own and is not in the name of the package.
        let fits = |pads: usize, name: &str| {
            let body = if name.contains("-1EP_") { pads - 1 } else { pads };
            let tab = pads == 3 && matches!(count, Some(2) | None);
            count.is_none_or(|c| c == body || tab) && pins.is_none_or(|p| p == pads || p == body)
        };
        for f in library {
            let own = name(&f.id);
            let Some(rest) = own.strip_prefix(&begins) else { continue };
            if (chip || !rest.starts_with(|c: char| c.is_ascii_alphanumeric())) && fits(f.pads, &own) {
                out.push(Suggestion { id: f.id.clone(), name: own, why: format!("the package reads {read}") });
            }
        }
    }
    // What came with the symbol, when nothing speaks for another.
    if out.is_empty() {
        if let Some(id) = symbol.and_then(|s| s.props.get("footprint")).filter(|f| !f.is_empty()) {
            out.push(Suggestion { id: id.clone(), name: name(id), why: "goes with the symbol; compare it with the datasheet".into() });
        }
    }
    out.truncate(MOST);
    out
}

/// Resistance, capacitance or inductance in a description, as it is written in a schematic.
fn value(description: &str) -> Option<String> {
    let said: Vec<String> = description.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')')).filter(|w| !w.is_empty()).map(str::to_string).collect();
    for (i, word) in said.iter().enumerate() {
        let digits = word.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(word.len());
        let Ok(number) = word[..digits].parse::<f64>() else { continue };
        let mut unit = word[digits..].to_string();
        let next = said.get(i + 1).map_or("", String::as_str);
        // "10K OHM", "10 kOhms", "100 nF"
        if unit.is_empty() || (unit.chars().count() == 1 && next.to_lowercase().starts_with("ohm")) {
            unit += next;
        }
        let low = unit.to_lowercase();
        let stem = ["ohms", "ohm", "ω", "f", "h"].iter().find_map(|u| low.strip_suffix(u).map(|p| (p.to_string(), *u)));
        let Some((prefix, unit_name)) = stem else { continue };
        let ohms = !matches!(unit_name, "f" | "h");
        // Only of ohms there are millions as well as thousandths; the capital tells.
        let power = match (prefix.as_str(), ohms) {
            ("", true) => 0,
            ("k", true) => 3,
            ("m", true) if unit.starts_with('M') => 6,
            ("m", _) => -3,
            ("u" | "µ" | "μ", false) => -6,
            ("n", false) => -9,
            ("p", false) => -12,
            _ => continue,
        };
        return (number > 0.0).then(|| engineering(number, power));
    }
    None
}

/// `0.1` µ is `100n`, `4700` is `4.7k`.
fn engineering(mut number: f64, mut power: i32) -> String {
    while number >= 1000.0 && power < 9 {
        (number, power) = (number / 1000.0, power + 3);
    }
    while number < 1.0 && power > -12 {
        (number, power) = (number * 1000.0, power - 3);
    }
    let letter = ["p", "n", "u", "m", "", "k", "M", "G"][((power + 12) / 3) as usize];
    format!("{}{letter}", (number * 1000.0).round() / 1000.0)
}

/// What of these libraries could belong to the part. `symbol` is the one a person has chosen, or none
/// yet.
pub fn fit(part: &Found, library: &[&Symbol], symbol: Option<&Symbol>, prints: &[Footprint]) -> Fit {
    let passive = kind(&part.description).is_some_and(|k| k.1.iter().any(|n| matches!(*n, "R" | "C" | "C_Polarized" | "L")));
    Fit { symbols: symbols(part, library), footprints: footprints(part, symbol, prints), value: passive.then(|| value(&part.description)).flatten() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_as_they_stand_in_a_schematic() {
        for (text, wanted) in [
            ("RES 10K OHM 1% 1/10W 0603", Some("10k")),
            ("10 kOhms ±1% 0.1W Chip Resistor", Some("10k")),
            ("RES SMD 330 OHM 5% 1/8W 0805", Some("330")),
            ("1 MOhms resistor", Some("1M")),
            ("Current sense resistor 10 mOhms", Some("10m")),
            ("100mW 10kΩ Thick Film Resistor", Some("10k")),
            ("CAP CER 0.1UF 50V X7R 0603", Some("100n")),
            ("4.7 µF ±10% 10V Ceramic Capacitor", Some("4.7u")),
            ("CAP CER 22PF 50V C0G/NP0 0402", Some("22p")),
            ("FIXED IND 10UH 1.2A 200 MOHM SMD", Some("10u")),
            ("IC REG LINEAR 3.3V 1A SOT223", None),
        ] {
            assert_eq!(value(text).as_deref(), wanted, "{text}");
        }
    }

    #[test]
    fn packages_go_by_several_names() {
        let first = |p: &str| cases(p, "").into_iter().next().map(|c| (c.0, c.1));
        for (text, case, pins) in [
            ("8-SOIC (0.154\", 3.90mm Width)", "SOIC", Some(8)),
            ("SOP-8", "SOIC", Some(8)),
            ("0603 (1608 Metric)", "0603", Some(2)),
            ("0201 (0603 Metric)", "0201", Some(2)),
            ("TO-236-3, SC-59, SOT-23-3", "SOT-23", Some(3)),
            ("SOT-23", "SOT-23", None),
            ("SOT-223-3", "SOT-223", Some(3)),
            ("TO-220-3", "TO-220", Some(3)),
            ("LQFP-48(7x7)", "LQFP", Some(48)),
            ("16-TSSOP", "TSSOP", Some(16)),
            ("DO-214AC, SMA", "D_SMA", None),
        ] {
            assert_eq!(first(text), Some((case.to_string(), pins)), "{text}");
        }
        for text in ["Nonstandard", "SMALL PARTS", "Radial, Can", ""] {
            assert_eq!(first(text), None, "{text}");
        }
    }

    #[test]
    fn a_part_number_belongs_to_what_it_begins_with() {
        for (mpn, base) in [("NE555DR", "NE555"), ("SN74HC595N", "74HC595"), ("LM358DR", "LM358"), ("1N4148W-7-F", "1N4148W")] {
            assert!(belongs(mpn, base), "{mpn} {base}");
        }
        for (mpn, base) in [("LM3580", "LM358"), ("NE5550", "NE555"), ("ABCDE74HC595", "74HC595"), ("XLM358", "LM358")] {
            assert!(!belongs(mpn, base), "{mpn} {base}");
        }
    }

    #[test]
    fn what_works_with_a_part_is_not_that_part() {
        assert!(kind("LED DRIVER IC 4 OUTPUT").is_none());
        assert_eq!(kind("LED GREEN CLEAR 0603 SMD").unwrap().1, ["LED"]);
        assert_eq!(kind("CAP TANT 10UF 10% 16V 1206").unwrap().1, ["C_Polarized"]);
        assert_eq!(kind("MOSFET N-CH 60V 115MA SOT-23").unwrap().1[0], "Q_NMOS_GSD");
        assert!(kind("Bracket, steel").is_none());
    }
}
