//! Kinds of components with a failure rate and failure modes to begin with.
//!
//! * Rates: MIL-HDBK-217F, Notice 2 (28 February 1995), appendix A, the parts count method: the
//!   generic rate for an environment times a factor for quality.
//! * Failure modes: MIL-HDBK-338B (1 October 1998), table 7.8-1.
//!
//! Both are handbooks of the US Department of Defense, approved for public release and marked as
//! guidance only. Their data is from the early nineties. For today's parts the rates are often far
//! too high, so they serve to begin with and to compare, not to claim a target with.

use electura_core::safety::{Environment, Mission, Quality};
use serde::Serialize;

pub const RATE_SOURCE: &str = "MIL-HDBK-217F Notice 2, parts count";
pub const MODE_SOURCE: &str = "MIL-HDBK-338B, table 7.8-1";

/// What the quality factor of the handbook goes by: factors for commercial and for military parts.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Factor(f64, f64);

const MICROCIRCUIT: Factor = Factor(10.0, 1.0);
const SEMICONDUCTOR: Factor = Factor(8.0, 2.4);
const PASSIVE: Factor = Factor(10.0, 3.0);
const INDUCTIVE: Factor = Factor(3.0, 1.0);
const RELAY: Factor = Factor(2.9, 1.5);
const SOLID_RELAY: Factor = Factor(1.9, 1.0);
const CONTACTS: Factor = Factor(2.0, 1.0);
const CRYSTAL: Factor = Factor(2.1, 1.0);
/// The handbook has no quality factor for these.
const NONE: Factor = Factor(1.0, 1.0);

pub struct Class {
    pub id: &'static str,
    pub name: &'static str,
    /// The heading it stands under in a list.
    pub group: &'static str,
    /// Failures in 10⁶ hours for the environments benign, fixed and mobile.
    rates: Option<[f64; 3]>,
    factor: Factor,
    /// The row of the table the modes are from.
    pub modes_of: &'static str,
    /// Name, and share in percent.
    pub modes: &'static [(&'static str, f64)],
}

impl Class {
    /// Failure rate in FIT.
    pub fn rate(&self, mission: &Mission) -> Option<f64> {
        let environment = match mission.environment {
            Environment::Benign => 0,
            Environment::Fixed => 1,
            Environment::Mobile => 2,
        };
        let factor = match mission.quality {
            Quality::Commercial => self.factor.0,
            Quality::Military => self.factor.1,
        };
        // Rounded, so that 0.0037 · 10 · 1000 is 37 and not 37.00000000000001.
        self.rates.map(|r| (r[environment] * factor * 1e9).round() / 1e6)
    }
}

/// The class of what is on the parts list but has nothing that can fail: holes, marks, test points.
pub const PASSIVE_THING: &str = "none";

const FILM: &[(&str, f64)] = &[("Open", 59.0), ("Parameter change", 36.0), ("Short", 5.0)];
const COIL: &[(&str, f64)] = &[("Short", 42.0), ("Open", 42.0), ("Change in value", 16.0)];
const PLASTIC: &[(&str, f64)] = &[("Open", 42.0), ("Short", 40.0), ("Change in value", 18.0)];
const TRANSFORMER: &[(&str, f64)] = &[("Open", 42.0), ("Short", 42.0), ("Parameter change", 16.0)];
const RECTIFIER: &[(&str, f64)] = &[("Short", 51.0), ("Open", 29.0), ("Parameter change", 20.0)];
const CLAMP: &[(&str, f64)] = &[("Open", 45.0), ("Parameter change", 35.0), ("Short", 20.0)];
const BIPOLAR: &[(&str, f64)] = &[("Short", 73.0), ("Open", 27.0)];
const LINEAR: &[(&str, f64)] = &[("Improper output", 77.0), ("No output", 23.0)];
const MOS_LOGIC: &[(&str, f64)] =
    &[("Input open", 36.0), ("Output open", 36.0), ("Supply open", 12.0), ("Output stuck low", 9.0), ("Output stuck high", 8.0)];
const INTERFACE: &[(&str, f64)] = &[("Output stuck low", 58.0), ("Output open", 16.0), ("Input open", 16.0), ("Supply open", 10.0)];
const CONNECTION: &[(&str, f64)] = &[("Open", 61.0), ("Poor contact", 23.0), ("Short", 16.0)];

macro_rules! class {
    ($id:literal, $group:literal, $name:literal, $rates:expr, $factor:expr, $of:literal, $modes:expr) => {
        Class { id: $id, name: $name, group: $group, rates: $rates, factor: $factor, modes_of: $of, modes: $modes }
    };
}

pub const CLASSES: &[Class] = &[
    class!("resistor-film", "Resistors", "Film resistor", Some([0.0037, 0.016, 0.07]), PASSIVE, "Resistor, Film", FILM),
    class!("resistor-power", "Resistors", "Power film resistor", Some([0.010, 0.041, 0.16]), PASSIVE, "Resistor, Film", FILM),
    class!("resistor-wirewound", "Resistors", "Wirewound resistor", Some([0.0085, 0.038, 0.16]), PASSIVE, "Resistor, Wirewound",
        &[("Open", 65.0), ("Parameter change", 26.0), ("Short", 9.0)]),
    class!("resistor-network", "Resistors", "Resistor network", Some([0.0016, 0.0084, 0.038]), PASSIVE, "Resistor, Network", &[("Open", 92.0), ("Short", 8.0)]),
    class!("resistor-variable", "Resistors", "Potentiometer or trimmer", Some([0.0037, 0.016, 0.068]), PASSIVE, "Resistor, Variable",
        &[("Open", 53.0), ("Erratic output", 40.0), ("Short", 7.0)]),
    class!("thermistor", "Resistors", "Thermistor", Some([0.0014, 0.0058, 0.023]), PASSIVE, "", &[]),
    class!("capacitor-ceramic-chip", "Capacitors", "Ceramic chip capacitor", Some([0.0035, 0.053, 0.13]), PASSIVE, "Capacitor, Ceramic",
        &[("Short", 49.0), ("Change in value", 29.0), ("Open", 22.0)]),
    class!("capacitor-ceramic", "Capacitors", "Ceramic capacitor with leads", Some([0.0017, 0.026, 0.064]), PASSIVE, "Capacitor, Ceramic",
        &[("Short", 49.0), ("Change in value", 29.0), ("Open", 22.0)]),
    class!("capacitor-plastic", "Capacitors", "Film capacitor", Some([0.00070, 0.0084, 0.018]), PASSIVE, "Capacitor, Plastic", PLASTIC),
    class!("capacitor-tantalum-chip", "Capacitors", "Tantalum chip capacitor", Some([0.00014, 0.0016, 0.0036]), PASSIVE, "Capacitor, Tantalum",
        &[("Short", 57.0), ("Open", 32.0), ("Change in value", 11.0)]),
    class!("capacitor-tantalum", "Capacitors", "Tantalum capacitor with leads", Some([0.0014, 0.017, 0.037]), PASSIVE, "Capacitor, Tantalum",
        &[("Short", 57.0), ("Open", 32.0), ("Change in value", 11.0)]),
    class!("capacitor-aluminium", "Capacitors", "Aluminium electrolytic capacitor", Some([0.0013, 0.019, 0.047]), PASSIVE, "Capacitor, Aluminum, Electrolytic",
        &[("Short", 53.0), ("Open", 35.0), ("Electrolyte leak", 10.0), ("Decrease in capacitance", 2.0)]),
    class!("inductor", "Inductors", "Inductor or ferrite bead", Some([0.000032, 0.00022, 0.00047]), INDUCTIVE, "Coil", COIL),
    class!("transformer-switching", "Inductors", "Pulse or switching transformer", Some([0.00061, 0.0042, 0.0090]), INDUCTIVE, "Transformer", TRANSFORMER),
    class!("transformer-flyback", "Inductors", "Flyback transformer", Some([0.0058, 0.040, 0.085]), INDUCTIVE, "Transformer", TRANSFORMER),
    class!("transformer-power", "Inductors", "Mains transformer", Some([0.053, 0.36, 0.77]), INDUCTIVE, "Transformer", TRANSFORMER),
    class!("diode-switching", "Diodes", "Small signal diode", Some([0.00094, 0.0075, 0.013]), SEMICONDUCTOR, "Diode, Small Signal",
        &[("Parameter change", 58.0), ("Open", 24.0), ("Short", 18.0)]),
    class!("diode-rectifier", "Diodes", "Rectifier or Schottky diode", Some([0.0028, 0.022, 0.039]), SEMICONDUCTOR, "Diode, Rectifier", RECTIFIER),
    class!("diode-fast", "Diodes", "Fast recovery rectifier", Some([0.023, 0.19, 0.32]), SEMICONDUCTOR, "Diode, Rectifier", RECTIFIER),
    class!("diode-zener", "Diodes", "Zener diode", Some([0.0033, 0.024, 0.039]), SEMICONDUCTOR, "Diode, Zener, Voltage Regulator", CLAMP),
    class!("diode-tvs", "Diodes", "Transient suppressor or varistor", Some([0.0029, 0.023, 0.040]), SEMICONDUCTOR, "Diode, Zener, Voltage Regulator", CLAMP),
    class!("led", "Diodes", "LED", Some([0.00047, 0.0012, 0.0056]), SEMICONDUCTOR, "Optoelectronic LED", &[("Open", 70.0), ("Short", 30.0)]),
    class!("photodetector", "Diodes", "Photodiode or phototransistor", Some([0.011, 0.029, 0.13]), SEMICONDUCTOR, "Optoelectronic Sensor",
        &[("Short", 50.0), ("Open", 50.0)]),
    class!("optocoupler", "Diodes", "Optocoupler", Some([0.027, 0.070, 0.31]), SEMICONDUCTOR, "", &[]),
    class!("display", "Diodes", "LED display", Some([0.0062, 0.016, 0.073]), SEMICONDUCTOR, "", &[]),
    class!("thyristor", "Diodes", "Thyristor", Some([0.0025, 0.020, 0.034]), SEMICONDUCTOR, "Diode, SCR", &[("Short", 98.0), ("Open", 2.0)]),
    class!("transistor-bipolar", "Transistors", "Bipolar transistor", Some([0.00015, 0.0011, 0.0017]), SEMICONDUCTOR, "Transistor, Bipolar", BIPOLAR),
    class!("transistor-bipolar-power", "Transistors", "Bipolar power transistor", Some([0.0057, 0.042, 0.069]), SEMICONDUCTOR, "Transistor, Bipolar", BIPOLAR),
    class!("transistor-fet", "Transistors", "MOSFET or JFET", Some([0.014, 0.099, 0.16]), SEMICONDUCTOR, "Transistor, FET",
        &[("Short", 51.0), ("Output low", 22.0), ("Parameter change", 17.0), ("Open", 5.0), ("Output high", 5.0)]),
    class!("ic-linear-100", "Integrated circuits", "Linear, up to 100 transistors", Some([0.0095, 0.024, 0.039]), MICROCIRCUIT, "Microcircuit, Linear", LINEAR),
    class!("ic-linear-300", "Integrated circuits", "Linear, up to 300 transistors", Some([0.017, 0.041, 0.065]), MICROCIRCUIT, "Microcircuit, Linear", LINEAR),
    class!("ic-linear-1000", "Integrated circuits", "Linear, up to 1000 transistors", Some([0.033, 0.074, 0.11]), MICROCIRCUIT, "Microcircuit, Linear", LINEAR),
    class!("ic-linear-10000", "Integrated circuits", "Linear, up to 10,000 transistors", Some([0.050, 0.12, 0.18]), MICROCIRCUIT, "Microcircuit, Linear", LINEAR),
    class!("ic-logic-100", "Integrated circuits", "CMOS logic, up to 100 gates", Some([0.0057, 0.015, 0.027]), MICROCIRCUIT, "Microcircuit, Digital, MOS", MOS_LOGIC),
    class!("ic-logic-1000", "Integrated circuits", "CMOS logic, up to 1000 gates", Some([0.010, 0.026, 0.045]), MICROCIRCUIT, "Microcircuit, Digital, MOS", MOS_LOGIC),
    class!("ic-logic-3000", "Integrated circuits", "CMOS logic, up to 3000 gates", Some([0.019, 0.047, 0.080]), MICROCIRCUIT, "Microcircuit, Digital, MOS", MOS_LOGIC),
    class!("ic-interface", "Integrated circuits", "Bus or line driver", Some([0.017, 0.041, 0.065]), MICROCIRCUIT, "Microcircuit, Interface", INTERFACE),
    class!("ic-memory", "Integrated circuits", "EEPROM or flash memory", Some([0.0072, 0.024, 0.046]), MICROCIRCUIT, "Microcircuit, Memory, MOS",
        &[("Data bit loss", 34.0), ("Short", 26.0), ("Open", 23.0), ("Slow transfer of data", 17.0)]),
    class!("ic-micro-8", "Integrated circuits", "Microcontroller, 8 bit", Some([0.048, 0.089, 0.13]), MICROCIRCUIT, "Microcircuit, Digital, MOS", MOS_LOGIC),
    class!("ic-micro-16", "Integrated circuits", "Microcontroller, 16 bit", Some([0.093, 0.17, 0.24]), MICROCIRCUIT, "Microcircuit, Digital, MOS", MOS_LOGIC),
    class!("ic-micro-32", "Integrated circuits", "Microcontroller, 32 bit", Some([0.19, 0.34, 0.49]), MICROCIRCUIT, "Microcircuit, Digital, MOS", MOS_LOGIC),
    class!("relay", "Electromechanical", "Relay", Some([0.049, 0.12, 1.0]), RELAY, "Relay", &[("Fails to trip", 55.0), ("Spurious trip", 26.0), ("Short", 19.0)]),
    class!("relay-solid", "Electromechanical", "Solid state relay", Some([0.029, 0.087, 0.35]), SOLID_RELAY, "Relay",
        &[("Fails to trip", 55.0), ("Spurious trip", 26.0), ("Short", 19.0)]),
    class!("switch-push", "Electromechanical", "Push button", Some([0.10, 0.30, 1.8]), CONTACTS, "Switch, Push-button",
        &[("Open", 60.0), ("Sticking", 33.0), ("Short", 7.0)]),
    class!("switch-toggle", "Electromechanical", "Switch", Some([0.10, 0.30, 1.8]), CONTACTS, "Switch, Toggle", &[("Open", 65.0), ("Sticking", 19.0), ("Short", 16.0)]),
    class!("switch-dip", "Electromechanical", "DIP switch", Some([0.00012, 0.00036, 0.0022]), CONTACTS, "Switch, Toggle",
        &[("Open", 65.0), ("Sticking", 19.0), ("Short", 16.0)]),
    class!("switch-rotary", "Electromechanical", "Rotary switch or encoder", Some([0.11, 0.33, 2.0]), CONTACTS, "Rotary Switch",
        &[("Improper output", 53.0), ("Contact failure", 47.0)]),
    class!("connector", "Connectors", "Connector or pin header", Some([0.050, 0.060, 0.52]), CONTACTS, "Connector/Connection", CONNECTION),
    class!("connector-coaxial", "Connectors", "Coaxial connector", Some([0.00045, 0.00053, 0.0046]), CONTACTS, "Connector/Connection", CONNECTION),
    class!("terminal-block", "Connectors", "Terminal block", Some([0.062, 0.12, 0.43]), NONE, "Connector/Connection", CONNECTION),
    class!("crystal", "Others", "Crystal", Some([0.032, 0.096, 0.32]), CRYSTAL, "", &[]),
    class!("fuse", "Others", "Fuse", Some([0.010, 0.020, 0.080]), NONE, "Fuse", &[("Fails to open", 49.0), ("Slow to open", 43.0), ("Premature open", 8.0)]),
    class!("other", "Others", "Something else", None, NONE, "", &[]),
    class!("none", "Others", "Nothing that can fail (hole, mark, test point)", None, NONE, "", &[]),
];

pub fn class(id: &str) -> Option<&'static Class> {
    CLASSES.iter().find(|c| c.id == id)
}

/// A class as the interface lists it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ClassInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    /// In FIT, for the mission asked for.
    pub rate: Option<f64>,
    pub modes: Vec<(&'static str, f64)>,
}

pub fn list(mission: &Mission) -> Vec<ClassInfo> {
    CLASSES.iter().map(|c| ClassInfo { id: c.id, name: c.name, group: c.group, rate: c.rate(mission), modes: c.modes.to_vec() }).collect()
}

/// Where the numbers of a class are from, in words.
pub fn source(class: &Class) -> String {
    match (class.rates.is_some(), class.modes.is_empty()) {
        (true, false) => format!("{RATE_SOURCE}; {MODE_SOURCE}, \"{}\"", class.modes_of),
        (true, true) => RATE_SOURCE.to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_table_is_sound() {
        let mut ids = BTreeSet::new();
        for c in CLASSES {
            assert!(ids.insert(c.id), "{} is there twice", c.id);
            let sum: f64 = c.modes.iter().map(|m| m.1).sum();
            // The handbook's row for MOS logic adds up to 101 %.
            assert!(c.modes.is_empty() || (sum - 100.0).abs() <= 1.0, "{}: {sum}", c.id);
            assert_eq!(c.modes.is_empty(), c.modes_of.is_empty(), "{}", c.id);
            if let Some([benign, fixed, mobile]) = c.rates {
                assert!(benign > 0.0 && benign <= fixed && fixed <= mobile, "{}", c.id);
            }
        }
    }

    #[test]
    fn a_rate_is_the_generic_rate_times_the_quality_factor() {
        let mut m = Mission { environment: Environment::Benign, ..Mission::default() };
        assert_eq!(class("resistor-film").unwrap().rate(&m), Some(37.0));
        assert_eq!(class("ic-linear-100").unwrap().rate(&m), Some(95.0));
        m.environment = Environment::Mobile;
        m.quality = Quality::Military;
        assert_eq!(class("transistor-fet").unwrap().rate(&m), Some(384.0));
        assert_eq!(class("other").unwrap().rate(&m), None);
    }
}
