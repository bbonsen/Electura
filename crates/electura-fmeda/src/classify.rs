//! What kind of component a part is, from its symbol, reference, value and footprint. A proposal:
//! what is not clear becomes "something else", which has no numbers and so has to be looked at.

use crate::classes::PASSIVE_THING;
use electura_core::netlist::Component;
use electura_core::Symbol;

/// The letters a reference begins with.
fn prefix(reference: &str) -> &str {
    reference.split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("")
}

struct Words(String);

impl Words {
    /// Whether one of the words, separated by `|`, begins a word of the text.
    fn any(&self, words: &str) -> bool {
        words.split('|').any(|w| self.0.match_indices(w).any(|(at, _)| at == 0 || !self.0.as_bytes()[at - 1].is_ascii_alphanumeric()))
    }
}

pub fn classify(component: &Component, symbol: Option<&Symbol>) -> &'static str {
    let name = component.symbol.rsplit(':').next().unwrap_or("");
    let keywords = symbol.map_or("", |s| s.keywords.as_str());
    // Name and value come first: the keywords of a general symbol may mention other things.
    let short = Words(format!("{name} {}", component.value).to_lowercase());
    let all = Words(format!("{name} {} {} {keywords}", component.value, component.description).to_lowercase());
    let footprint = component.footprint.to_lowercase();
    let package = Words(footprint.replace(['_', ':'], " "));
    let has = |words: &str| short.any(words) || all.any(words);
    let chip = package.any("0201|0402|0603|0805|1206|1210|1812|2010|2220|2512|2917|3216|3528|6032|7343") || footprint.contains("_smd:");
    let pins = symbol.map_or(0, |s| s.pins.iter().map(|p| p.number.as_str()).collect::<std::collections::BTreeSet<_>>().len());

    match prefix(&component.reference).to_uppercase().as_str() {
        "R" if has("ldr|photo") => "other",
        "R" if has("wirewound") => "resistor-wirewound",
        "R" if package.any("2010|2512") || has("shunt") => "resistor-power",
        "R" if name.to_lowercase().contains("variable") => "resistor-variable",
        "R" => "resistor-film",
        "RN" => "resistor-network",
        "RV" if has("varistor") => "diode-tvs",
        "RV" | "VR" | "POT" => "resistor-variable",
        "TH" | "NTC" | "PTC" | "RT" => "thermistor",
        "C" if has("tantal") || package.any("cp eia|tantalum") => {
            if chip {
                "capacitor-tantalum-chip"
            } else {
                "capacitor-tantalum"
            }
        }
        "C" if name.to_lowercase().contains("variable") => "other",
        "C" if name.to_lowercase().contains("polarized") || package.any("cp") => "capacitor-aluminium",
        "C" if short.any("film|foil|mkt|mkp|polyester|polyprop") || package.any("c rect") => "capacitor-plastic",
        "C" if package.any("c") && !chip => "capacitor-ceramic",
        "C" => "capacitor-ceramic-chip",
        "L" | "FB" => "inductor",
        "T" | "TR" if has("flyback") => "transformer-flyback",
        "T" | "TR" if has("mains") => "transformer-power",
        "T" | "TR" if has("transformer") => "transformer-switching",
        "D" | "LED" if short.any("ws2812") => "other",
        "D" | "LED" if short.any("led") || package.any("led") => "led",
        "D" if has("tvs|suppressor") => "diode-tvs",
        "D" if has("zener") => "diode-zener",
        "D" if short.any("d_photo|photo") => "photodetector",
        "D" if has("schottky|rectifier|bridge") => "diode-rectifier",
        "D" if short.any("fast|es1|es2|us1|uf4") => "diode-fast",
        "D" => "diode-switching",
        "Q" if has("igbt") => "other",
        "Q" if has("mosfet|jfet|nmos|pmos") => "transistor-fet",
        "Q" if has("thyristor|scr|triac") => "thyristor",
        "Q" if package.any("to-220|to-247|to-126|to-252|to-263|dpak") || has("darlington") => "transistor-bipolar-power",
        "Q" if has("npn|pnp|bipolar|bjt") => "transistor-bipolar",
        "K" | "RL" | "RLY" => "relay",
        "SW" | "S" if has("encoder|rotary") => "switch-rotary",
        "SW" | "S" if has("sw_dip|dip switch") => "switch-dip",
        "SW" | "S" if has("push|tactile|button") => "switch-push",
        "SW" | "S" => "switch-toggle",
        "J" | "P" | "CN" | "X" if has("screw_terminal|terminal block") => "terminal-block",
        "J" | "P" | "CN" | "X" if has("coax|sma|bnc|u.fl") => "connector-coaxial",
        "J" | "P" | "CN" | "X" | "CON" => "connector",
        "Y" | "XTAL" if has("resonator") => "other",
        "Y" | "XTAL" => "crystal",
        "F" if has("polyfuse|resettable|ptc") => "other",
        "F" => "fuse",
        "H" | "MH" | "FID" | "TP" | "JP" | "SJ" => PASSIVE_THING,
        "DS" if has("7segment|7-segment|seven") => "display",
        "U" | "IC" => circuit(&all, symbol.map_or("", |s| s.category.as_str()), pins),
        _ => "other",
    }
}

fn circuit(words: &Words, category: &str, pins: usize) -> &'static str {
    // The handbook gives every size of circuit with the number of pins it usually had.
    let linear = match pins {
        0..=14 => "ic-linear-100",
        15..=18 => "ic-linear-300",
        19..=24 => "ic-linear-1000",
        _ => "ic-linear-10000",
    };
    if words.any("optocoupler|opto-isolator|photocoupler|opto") {
        "optocoupler"
    } else if words.any("module|board") {
        "other"
    } else if words.any("stm32|rp2040|esp32|esp8266|cortex|samd|nrf5|lpc|imx|sam3|32-bit") {
        "ic-micro-32"
    } else if words.any("msp430|dspic|pic24|16-bit microcontroller|16-bit mcu") {
        "ic-micro-16"
    } else if words.any("atmega|attiny|pic1|avr|8051|stm8|8-bit microcontroller|8-bit mcu") {
        "ic-micro-8"
    } else if words.any("eeprom|flash|sram|fram") {
        "ic-memory"
    } else if words.any("can transceiver|rs-485|rs485|rs-232|rs232|transceiver|lin transceiver|line driver") {
        "ic-interface"
    } else if category == "Logic" || words.any("74|cd4|sn74|nand|flip-flop|shift register") {
        match pins {
            0..=16 => "ic-logic-100",
            17..=24 => "ic-logic-1000",
            _ => "ic-logic-3000",
        }
    } else if matches!(category, "Analog" | "Power") || words.any("op amp|opamp|operational|comparator|regulator|ldo|buck|boost|converter|reference|timer|amplifier") {
        linear
    } else {
        "other"
    }
}
