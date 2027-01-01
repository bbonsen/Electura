//! What a part of the schematic is, for the simulation: a resistor, a Zener diode, two operational
//! amplifiers in one housing.
//!
//! It is read from the symbol, its pins and the value, in that order of trust, so that symbols from
//! KiCad and from a supplier's catalogue are known as well as our own.

use electura_core::model::{Pin, Symbol};
use electura_core::netlist::Component;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Resistor,
    Resistors,
    Network,
    Shunt,
    Potentiometer,
    Capacitor,
    Inductor,
    Ferrite,
    Fuse,
    Crystal,
    Transformer,
    Diode,
    Schottky,
    Led,
    Zener,
    TwoWay,
    Bridge,
    Npn,
    Pnp,
    DarlingtonN,
    DarlingtonP,
    Nmos,
    Pmos,
    Njfet,
    Pjfet,
    Optocoupler,
    OpAmp,
    Comparator,
    Regulator,
    Reference,
    Timer,
    Switch,
    Changeover,
    Battery,
    /// Connectors, test points and holes: they conduct nothing by themselves.
    Open,
}

/// A value of a part that can be set for the simulation.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub usual: f64,
}

const fn set(key: &'static str, label: &'static str, unit: &'static str, usual: f64) -> Setting {
    Setting { key, label, unit, usual }
}

impl Kind {
    /// All kinds with the name they have in the property `model` after `builtin:`, and in words.
    pub const ALL: &'static [(Kind, &'static str, &'static str)] = &[
        (Kind::Resistor, "resistor", "resistor"),
        (Kind::Resistors, "resistors", "resistors"),
        (Kind::Network, "network", "resistors with one common pin"),
        (Kind::Shunt, "shunt", "resistor with pins to measure at"),
        (Kind::Potentiometer, "potentiometer", "potentiometer"),
        (Kind::Capacitor, "capacitor", "capacitor"),
        (Kind::Inductor, "inductor", "inductor"),
        (Kind::Ferrite, "ferrite", "ferrite bead"),
        (Kind::Fuse, "fuse", "fuse"),
        (Kind::Crystal, "crystal", "crystal"),
        (Kind::Transformer, "transformer", "transformer"),
        (Kind::Diode, "diode", "silicon diode"),
        (Kind::Schottky, "schottky", "Schottky diode"),
        (Kind::Led, "led", "LED"),
        (Kind::Zener, "zener", "Zener diode"),
        (Kind::TwoWay, "twoWay", "Zener diode for both directions"),
        (Kind::Bridge, "bridge", "bridge of four diodes"),
        (Kind::Npn, "npn", "NPN transistor"),
        (Kind::Pnp, "pnp", "PNP transistor"),
        (Kind::DarlingtonN, "darlingtonNpn", "NPN Darlington transistor"),
        (Kind::DarlingtonP, "darlingtonPnp", "PNP Darlington transistor"),
        (Kind::Nmos, "nmos", "N-channel MOSFET"),
        (Kind::Pmos, "pmos", "P-channel MOSFET"),
        (Kind::Njfet, "njfet", "N-channel JFET"),
        (Kind::Pjfet, "pjfet", "P-channel JFET"),
        (Kind::Optocoupler, "optocoupler", "optocoupler"),
        (Kind::OpAmp, "opamp", "operational amplifier"),
        (Kind::Comparator, "comparator", "comparator with open collector"),
        (Kind::Regulator, "regulator", "linear voltage regulator"),
        (Kind::Reference, "reference", "adjustable shunt reference"),
        (Kind::Timer, "timer", "555 timer"),
        (Kind::Switch, "switch", "switch"),
        (Kind::Changeover, "changeover", "changeover switch"),
        (Kind::Battery, "battery", "battery"),
        (Kind::Open, "open", "not connected inside"),
    ];

    pub fn id(self) -> &'static str {
        Self::ALL.iter().find(|k| k.0 == self).map_or("", |k| k.1)
    }

    pub fn words(self) -> &'static str {
        Self::ALL.iter().find(|k| k.0 == self).map_or("", |k| k.2)
    }

    pub fn from_id(id: &str) -> Option<Kind> {
        Self::ALL.iter().find(|k| k.1 == id).map(|k| k.0)
    }

    /// Its value on the schematic says all there is to know.
    pub fn exact(self) -> bool {
        matches!(self, Kind::Resistor | Kind::Resistors | Kind::Network | Kind::Shunt | Kind::Potentiometer | Kind::Capacitor | Kind::Inductor | Kind::Battery | Kind::Switch | Kind::Changeover | Kind::Fuse)
    }

    /// What can be set. The first one is the main one; `NAN` means that it has to come from the value
    /// of the part or from the user.
    pub fn settings(self) -> &'static [Setting] {
        const VF: Setting = set("vf", "Forward voltage at 10 mA", "V", 0.7);
        match self {
            Kind::Resistor | Kind::Resistors | Kind::Network | Kind::Shunt => const { &[set("resistance", "Resistance", "Ω", f64::NAN)] },
            Kind::Potentiometer => const { &[set("resistance", "Resistance", "Ω", f64::NAN), set("position", "Position", "%", 50.0)] },
            Kind::Capacitor => const { &[set("capacitance", "Capacitance", "F", f64::NAN), set("esr", "Resistance within", "Ω", 0.0), set("start", "Voltage when it is switched on", "V", 0.0)] },
            Kind::Inductor => const { &[set("inductance", "Inductance", "H", f64::NAN), set("resistance", "Resistance of the wire", "Ω", 0.0)] },
            Kind::Ferrite => const { &[set("resistance", "Resistance", "Ω", 0.1)] },
            Kind::Fuse => const { &[set("resistance", "Resistance", "Ω", 0.01)] },
            Kind::Crystal => const { &[set("frequency", "Frequency", "Hz", f64::NAN), set("resistance", "Resistance", "Ω", 50.0)] },
            Kind::Transformer => const { &[set("ratio", "Turns of the primary for one of the secondary", "", 1.0), set("inductance", "Inductance of the primary", "H", 0.01), set("coupling", "Coupling", "%", 99.9)] },
            Kind::Diode | Kind::Bridge => const { &[VF] },
            Kind::Schottky => const { &[set("vf", "Forward voltage at 10 mA", "V", 0.25)] },
            Kind::Led => const { &[set("vf", "Forward voltage at 10 mA", "V", f64::NAN)] },
            Kind::Zener | Kind::TwoWay => const { &[set("vz", "Zener voltage at 5 mA", "V", f64::NAN)] },
            Kind::Npn | Kind::Pnp => const { &[set("gain", "Current gain (hFE)", "", 200.0)] },
            Kind::DarlingtonN | Kind::DarlingtonP => const { &[set("gain", "Current gain (hFE)", "", 2500.0)] },
            Kind::Nmos | Kind::Pmos => const { &[set("threshold", "Gate threshold", "V", 2.0), set("ron", "Resistance when on", "Ω", 0.1), set("gate", "Capacitance of the gate", "F", 500e-12)] },
            Kind::Njfet | Kind::Pjfet => const { &[set("idss", "Current with gate at source (IDSS)", "A", 5e-3), set("pinch", "Pinch-off voltage", "V", 2.0)] },
            Kind::Optocoupler => const { &[set("ratio", "Current transfer ratio", "%", 100.0), set("vf", "Forward voltage at 10 mA", "V", 1.2)] },
            Kind::OpAmp => const { &[set("bandwidth", "Gain times bandwidth", "Hz", 1e6), set("slew", "Slew rate", "V/µs", 0.5), set("headroom", "How near the output gets to the supply", "V", 0.05), set("current", "Largest output current", "A", 0.02), set("gain", "Gain without feedback", "", 1e5)] },
            Kind::Comparator => const { &[set("delay", "Delay", "s", 300e-9), set("ron", "Resistance of its output", "Ω", 50.0)] },
            Kind::Regulator => const { &[set("voltage", "Output voltage", "V", f64::NAN), set("drop", "Smallest drop", "V", 1.2), set("current", "Largest output current", "A", 1.0)] },
            Kind::Reference => const { &[set("voltage", "Reference voltage", "V", 2.5)] },
            Kind::Timer => const { &[] },
            Kind::Switch => const { &[set("closed", "Closed", "switch", 0.0)] },
            Kind::Changeover => const { &[set("position", "Position", "side", 1.0)] },
            Kind::Battery => const { &[set("voltage", "Voltage", "V", f64::NAN), set("resistance", "Resistance within", "Ω", 0.0)] },
            Kind::Open => &[],
        }
    }
}

/// The name of a pin without the marks for a line above it, in capitals.
pub fn pin_name(name: &str) -> String {
    name.chars().filter(|c| !"~{}/ ".contains(*c)).collect::<String>().to_uppercase()
}

/// What a pin is called: by its number when it has no name, as in some libraries the number is `B` or `K`.
pub fn called(p: &Pin) -> String {
    pin_name(if p.name.trim().is_empty() { &p.number } else { &p.name })
}

/// What a part is, if its symbol says so.
pub fn recognise(c: &Component, s: &Symbol) -> Option<Kind> {
    let name = s.name.to_uppercase();
    let value = c.value.to_uppercase();
    let words = format!(" {} {} {} {} ", s.name, s.description, s.keywords, c.value).to_lowercase().replace(['_', '-', ',', '/'], " ");
    let has = |w: &str| words.contains(w);
    let pins: Vec<String> = s.pins.iter().map(called).collect();
    let pin = |n: &str| pins.iter().any(|p| p == n);
    let every = |list: &[&str]| list.iter().all(|n| pin(n));
    // On the sheet of a block it is `BLOCK1:R13`.
    let own = c.reference.rsplit([':', '/']).next().unwrap_or_default();
    let prefix: String = own.chars().take_while(char::is_ascii_alphabetic).collect::<String>().to_uppercase();
    let prefix = if prefix.is_empty() { s.prefix.to_uppercase() } else { prefix };
    let p = prefix.as_str();
    let n = s.pins.len();
    let starts = |list: &[&str]| list.iter().any(|x| name.starts_with(x));

    // Transistors and diodes are known by their pins, whatever they are called.
    let p_type = has("pnp") || has("pmos") || has("p channel") || has("p ch ") || has("pchannel") || has("p mos") || has("pjfet");
    if every(&["B", "C", "E"]) && n <= 4 && p != "U" {
        return Some(match (has("darlington"), p_type) {
            (true, false) => Kind::DarlingtonN,
            (true, true) => Kind::DarlingtonP,
            (false, false) => Kind::Npn,
            (false, true) => Kind::Pnp,
        });
    }
    let gates = pins.iter().filter(|p| p.starts_with('G') && p.len() <= 2).count();
    if gates > 0 && (every(&["G", "D", "S"]) || every(&["G1", "D1", "S1", "G2", "D2", "S2"])) && p != "U" {
        return Some(match (has("jfet"), p_type) {
            (true, false) => Kind::Njfet,
            (true, true) => Kind::Pjfet,
            (false, false) => Kind::Nmos,
            (false, true) => Kind::Pmos,
        });
    }
    if every(&["A", "K"]) && (pin("C") || pin("E")) && (every(&["C", "E"]) || every(&["COLLECTOR", "EMITTER"])) {
        return Some(Kind::Optocoupler);
    }
    if every(&["K", "A"]) && (pin("REF") || pin("R") && p == "U") {
        return Some(Kind::Reference);
    }
    if every(&["TRIG", "OUT", "DIS"]) && (pin("THR") || pin("THRES")) || every(&["TR", "Q", "DIS", "THR"]) {
        return Some(Kind::Timer);
    }
    let plus = pins.iter().filter(|p| ["+", "IN+", "+IN"].contains(&p.as_str())).count();
    let minus = pins.iter().filter(|p| ["-", "IN-", "-IN"].contains(&p.as_str())).count();
    let outs = pins.iter().filter(|p| p.starts_with("OUT") || *p == "~").count();
    if plus > 0 && plus == minus && (outs >= plus || n == 5 * plus || p == "U") && (has("op amp") || has("opamp") || has("operational") || has("comparator") || outs == plus) && !has("current sense") && !has("sensor") && !has("audio power") {
        return Some(if has("comparator") { Kind::Comparator } else { Kind::OpAmp });
    }
    if regulator_pins(&pins) && n <= 6 && !has("switching") && !has("step down") && !has("step up") && !has("buck") && !has("boost") && (fixed_voltage(&value).is_some() || adjustable(&pins) || has("regulator") || has("ldo")) {
        return Some(Kind::Regulator);
    }

    if p == "J" || p == "P" || p == "CN" || p == "X" && n > 4 || ["TP", "H", "MH", "FID", "AE", "ANT"].contains(&p) || starts(&["CONN", "TESTPOINT", "MOUNTINGHOLE", "FIDUCIAL", "ANTENNA"]) {
        return Some(Kind::Open);
    }
    if ["BT", "BAT", "B"].contains(&p) && n == 2 {
        return Some(Kind::Battery);
    }
    if p == "FB" || starts(&["FERRITE"]) {
        return (n == 2).then_some(Kind::Ferrite);
    }
    if p == "F" || starts(&["FUSE", "POLYFUSE"]) {
        return (n == 2).then_some(Kind::Fuse);
    }
    if p == "T" || p == "TR" || starts(&["TRANSFORMER"]) {
        return (every(&["P1", "P2", "S1", "S2"]) && n == 4).then_some(Kind::Transformer);
    }
    if ["Y", "XTAL"].contains(&p) || starts(&["CRYSTAL"]) || p == "X" && has("crystal") {
        // One with a supply is a whole oscillator.
        if pins.iter().any(|p| ["VCC", "VDD", "V+", "OUT"].contains(&p.as_str())) {
            return None;
        }
        return (!name.contains("RESONATOR") && (n == 2 || n == 4)).then_some(Kind::Crystal);
    }
    if ["SW", "S", "JP", "SJ", "SB"].contains(&p) || starts(&["SW_", "JUMPER", "SOLDERJUMPER"]) {
        if pins.iter().any(|p| p.starts_with("COM")) || every(&["A", "B", "C"]) && n == 3 {
            return (!has("encoder")).then_some(Kind::Changeover);
        }
        return (n.is_multiple_of(2) && n > 0 && !has("encoder")).then_some(Kind::Switch);
    }
    if p == "D" || p == "LED" || p == "ZD" || p == "BR" {
        if pins.iter().any(|p| ["VDD", "VCC", "DIN"].contains(&p.as_str())) {
            return None;
        }
        // It fires at its voltage and then lets go of it, as no diode does.
        if has("diac") {
            return None;
        }
        if has("bridge") || (pin("~") || pin("AC")) && every(&["+", "-"]) {
            return Some(Kind::Bridge);
        }
        if has("led") || p == "LED" || has("light emitting") {
            return Some(Kind::Led);
        }
        if has("bidirectional") && n == 2 {
            return Some(Kind::TwoWay);
        }
        if has("zener") || has("tvs") || p == "ZD" {
            return Some(Kind::Zener);
        }
        if has("photo") {
            return None;
        }
        return Some(if has("schottky") { Kind::Schottky } else { Kind::Diode });
    }
    if p == "RN" || p == "RA" || starts(&["R_PACK", "R_NETWORK"]) {
        return if pin("COM") || pin("COMMON") { Some(Kind::Network) } else { (n.is_multiple_of(2) && n >= 4).then_some(Kind::Resistors) };
    }
    if has("varistor") || p == "RV" && n == 2 {
        return None;
    }
    if ["RV", "VR", "POT", "RP"].contains(&p) && n == 3 || starts(&["R_POTENTIOMETER", "R_TRIMMER"]) {
        return Some(Kind::Potentiometer);
    }
    if has("shunt") && n == 4 {
        return Some(Kind::Shunt);
    }
    if ["R", "RT", "TH", "LDR", "LS", "RS"].contains(&p) && n == 2 {
        return Some(Kind::Resistor);
    }
    if ["C", "CP", "EC"].contains(&p) && n == 2 {
        return Some(Kind::Capacitor);
    }
    if p == "L" && n == 2 {
        return Some(Kind::Inductor);
    }
    None
}

fn adjustable(pins: &[String]) -> bool {
    pins.iter().any(|p| p == "ADJ" || p == "ADJUST")
}

fn regulator_pins(pins: &[String]) -> bool {
    let any = |list: &[&str]| pins.iter().any(|p| list.contains(&p.as_str()));
    any(IN) && any(OUT) && (any(GND) || adjustable(pins)) && !any(&["SW", "FB", "L", "BST", "BOOT"])
}

pub const IN: &[&str] = &["IN", "VIN", "VI", "INPUT"];
pub const OUT: &[&str] = &["OUT", "VOUT", "VO", "OUTPUT"];
pub const GND: &[&str] = &["GND", "VSS", "GROUND", "COM", "ADJ", "ADJUST"];

/// The voltage of a regulator, from its name: `LM7805`, `AMS1117-3.3`, `LD1117S33`, `XC6206P332MR`.
pub fn fixed_voltage(value: &str) -> Option<f64> {
    // What follows is the package, `LM317_TO-252`.
    let v = value.split('_').next().unwrap_or_default().to_uppercase();
    for (series, sign) in [("79", -1.0), ("78", 1.0)] {
        if let Some(i) = v.find(series) {
            let rest = v[i + 2..].trim_start_matches(['L', 'M', 'N', 'T', 'H']);
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if digits.len() == 2 {
                return digits.parse::<f64>().ok().map(|v| v * sign);
            }
        }
    }
    // A number with a point, or with a V where the point would be.
    let chars: Vec<char> = v.chars().collect();
    for i in 1..chars.len().saturating_sub(1) {
        if matches!(chars[i], '.' | 'V') && chars[i - 1].is_ascii_digit() && chars[i + 1].is_ascii_digit() {
            let from = chars[..i].iter().rposition(|c| !c.is_ascii_digit()).map_or(0, |k| k + 1);
            let after: String = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
            return format!("{}.{after}", chars[from..i].iter().collect::<String>()).parse().ok().filter(|v| (0.5..=60.0).contains(v));
        }
    }
    // Two or three digits that stand for it: `33`, `332`, `50`.
    let groups: Vec<&str> = v.split(|c: char| !c.is_ascii_digit()).filter(|g| !g.is_empty()).collect();
    if groups.len() < 2 {
        return None;
    }
    groups[1..].iter().find_map(|g| match (g.len(), g.parse::<f64>()) {
        (2, Ok(x)) if [12.0, 15.0, 18.0, 25.0, 27.0, 28.0, 30.0, 33.0, 36.0, 50.0].contains(&x) => Some(x / 10.0),
        (3, Ok(x)) if g.ends_with('2') && [12.0, 15.0, 18.0, 25.0, 28.0, 30.0, 33.0, 36.0, 50.0].contains(&(x / 10.0).floor()) => Some((x / 10.0).floor() / 10.0),
        _ => None,
    })
}

/// The voltage of a Zener diode from its name: `BZX84C5V1`, `5.1V`, `1N4733` is not known.
pub fn zener_voltage(value: &str) -> Option<f64> {
    let v = value.trim().to_uppercase();
    if let Some(x) = v.strip_suffix('V').and_then(|x| x.trim().parse::<f64>().ok()) {
        return Some(x);
    }
    let chars: Vec<char> = v.chars().collect();
    let i = chars.iter().enumerate().position(|(i, c)| *c == 'V' && i > 0 && chars[i - 1].is_ascii_digit())?;
    let from = chars[..i].iter().rposition(|c| !c.is_ascii_digit()).map_or(0, |k| k + 1);
    let whole: String = chars[from..i].iter().collect();
    let after: String = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
    format!("{whole}.{}", if after.is_empty() { "0" } else { &after }).parse().ok().filter(|v| (1.0..=400.0).contains(v))
}

/// Forward voltage of an LED, from the colour in its name.
pub fn led_voltage(words: &str) -> Option<f64> {
    let w = words.to_lowercase();
    let w: Vec<&str> = w.split(|c: char| !c.is_ascii_alphabetic()).collect();
    const COLOURS: &[(&[&str], f64)] = &[(&["infrared", "ir"], 1.2), (&["red", "rd"], 1.9), (&["orange", "amber", "yellow", "ye"], 2.0), (&["green", "gn", "grn"], 2.2), (&["blue", "bl", "white", "wh", "wht", "uv", "purple", "pink"], 3.0)];
    COLOURS.iter().find(|(names, _)| names.iter().any(|n| w.contains(n))).map(|c| c.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voltages_from_names() {
        for (name, v) in [("LM7805", 5.0), ("LM7912", -12.0), ("78L05_TO-92", 5.0), ("AMS1117-3.3", 3.3), ("AMS1117-5.0", 5.0), ("LD1117S33", 3.3), ("ME6211C33", 3.3), ("XC6206P332MR", 3.3), ("AP2112K-3.3", 3.3), ("3V3", 3.3)] {
            assert_eq!(fixed_voltage(name), Some(v), "{name}");
        }
        assert_eq!(fixed_voltage("AMS1117-ADJ"), None);
        assert_eq!(fixed_voltage("LM317"), None);
        for name in ["LM317_TO-252", "LM317_SOT-223", "LM337_TO-220"] {
            assert_eq!(fixed_voltage(name), None, "{name}");
        }
        assert_eq!(fixed_voltage("NCP1117-5.0_TO-252"), Some(5.0));
        for (name, v) in [("BZX84C5V1", 5.1), ("5.1V", 5.1), ("12V", 12.0), ("BZX55C3V3", 3.3), ("15V0", 15.0)] {
            assert_eq!(zener_voltage(name), Some(v), "{name}");
        }
        assert_eq!(zener_voltage("1N4733"), None);
        assert_eq!(led_voltage("LED red 0805"), Some(1.9));
        assert_eq!(led_voltage("LED"), None);
    }

    /// Every symbol of the library that comes with the program is known, or is known to have no model.
    #[test]
    fn our_own_symbols() {
        let of = |s: &Symbol| recognise(&Component { reference: format!("{}1", s.prefix), value: s.props.get("value").cloned().unwrap_or(s.name.clone()), footprint: String::new(), symbol: s.id.clone(), description: String::new(), props: Default::default(), dnp: false, units: vec![] }, s);
        let all = electura_library::builtin();
        let kind = |name: &str| of(all.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no {name}")));
        for (names, want) in [
            ("R R_US R_Variable Thermistor_NTC LDR Speaker", Kind::Resistor), ("R_Pack04", Kind::Resistors), ("R_Network08", Kind::Network), ("R_Shunt", Kind::Shunt), ("R_Potentiometer R_Trimmer", Kind::Potentiometer),
            ("C C_Polarized C_Variable", Kind::Capacitor), ("L L_Core", Kind::Inductor), ("FerriteBead", Kind::Ferrite), ("Fuse Polyfuse", Kind::Fuse), ("Crystal Crystal_GND24", Kind::Crystal), ("Transformer_1P_1S", Kind::Transformer),
            ("D 1N4148 1N4007 BAV99", Kind::Diode), ("D_Schottky 1N5819 SS14 BAT54S BAT54C BAT54A", Kind::Schottky), ("D_Zener BZX84Cxx D_TVS_Unidirectional", Kind::Zener), ("D_TVS_Bidirectional", Kind::TwoWay), ("LED LED_RGBA LED_RKGB", Kind::Led), ("D_Bridge_+-AA MB6S", Kind::Bridge),
            ("Q_NPN_BEC 2N3904 BC547 TIP41C BD139", Kind::Npn), ("Q_PNP_EBC 2N3906 BC857 BD140", Kind::Pnp), ("Q_NPN_Darlington_BCE TIP120 TIP122", Kind::DarlingtonN), ("Q_PNP_Darlington_BCE TIP127", Kind::DarlingtonP),
            ("Q_NMOS_GSD 2N7002 IRF540N AO3400A 2N7002DW Q_Dual_NMOS_S1G1D2S2G2D1", Kind::Nmos), ("Q_PMOS_GDS BSS84 AO3401A IRF4905 IRLML6402 Q_Dual_PMOS_S1G1D2S2G2D1", Kind::Pmos), ("Q_NJFET_DGS", Kind::Njfet), ("Q_PJFET_SGD", Kind::Pjfet),
            ("PC817 4N35", Kind::Optocoupler), ("LM358 LM324 TL072 MCP6001 LM741 NE5534 OpAmp_Quad", Kind::OpAmp), ("LM393 LM339 LM311", Kind::Comparator), ("LM7805 LM7912 AMS1117-3.3 LM317_TO-220 AMS1117-ADJ XC6206P332MR AP2112K-3.3 MIC5205-3.3", Kind::Regulator), ("TL431_TO-92", Kind::Reference), ("NE555", Kind::Timer),
            ("SW_Push SW_SPST SW_Push_4Pin SW_DIP_x04 Jumper_2_Open SolderJumper_2_Bridged", Kind::Switch), ("SW_SPDT SW_DPDT Jumper_3", Kind::Changeover), ("Battery Battery_Cell", Kind::Battery), ("Conn_01x04 USB_C_Receptacle TestPoint MountingHole_Pad Barrel_Jack Antenna", Kind::Open),
        ] {
            for name in names.split(' ') {
                assert_eq!(kind(name), Some(want), "{name}");
            }
        }
        for name in "DB3 Oscillator_SMD Oscillator_DIP14 ATmega328P-PU 74HC00 LM2596S-5.0 INA219 LM386 WS2812B Varistor Q_NIGBT_GCE Relay_SPDT Motor_DC Buzzer ESP32-WROOM-32 LM35 ULN2003A MT3608 MCP73831 7Segment_CA RotaryEncoder_Switch Resonator MOC3021 6N137 DS18B20 TMP36 D_Photo ACS712".split(' ') {
            assert_eq!(kind(name), None, "{name}");
        }
    }
}
