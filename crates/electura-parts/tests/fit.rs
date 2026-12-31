//! What of the real libraries is offered for a found part.

use electura_core::Symbol;
use electura_parts::fit::{fit, Fit, Footprint};
use electura_parts::Found;

fn offered(mpn: &str, description: &str, package: &str, chosen: Option<&str>) -> Fit {
    let library = electura_library::builtin();
    let prints: Vec<Footprint> = electura_footprints::catalog().into_iter().map(|e| Footprint { id: e.id, pads: e.pads }).collect();
    let symbol = chosen.map(|id| library.iter().find(|s| s.id == id).unwrap());
    let part = Found { mpn: mpn.into(), description: description.into(), package: package.into(), ..Found::default() };
    fit(&part, &library.iter().collect::<Vec<&Symbol>>(), symbol, &prints)
}

fn ids(list: &[electura_parts::fit::Suggestion]) -> Vec<&str> {
    list.iter().map(|s| s.id.rsplit(':').next().unwrap()).collect()
}

#[test]
fn a_resistor() {
    let f = offered("RC0603FR-0710KL", "RES 10K OHM 1% 1/10W 0603", "0603 (1608 Metric)", Some("builtin:R"));
    assert_eq!(ids(&f.symbols), ["R", "R_US"]);
    assert_eq!(ids(&f.footprints), ["R_0603_1608Metric", "R_0603_1608Metric_Pad0.98x0.95mm_HandSolder"]);
    assert_eq!(f.value.as_deref(), Some("10k"));
    assert!(offered("RC0603FR-0710KL", "", "0603", None).footprints.is_empty(), "0603 of what?");
}

#[test]
fn a_chip_with_a_symbol_of_its_own() {
    let f = offered("NE555DR", "IC OSC SINGLE TIMER 100KHZ 8SOIC", "8-SOIC (0.154\", 3.90mm Width)", Some("builtin:NE555"));
    assert_eq!(ids(&f.symbols), ["NE555"]);
    assert_eq!(f.footprints[0].name, "SOIC-8_3.9x4.9mm_P1.27mm");
    assert!(f.footprints.iter().all(|s| s.name.starts_with("SOIC-8")), "{:?}", f.footprints);
    assert_eq!(f.value, None);
    assert_eq!(ids(&offered("SN74HC595N", "IC SHIFT REGISTER 8BIT 16DIP", "", None).symbols), ["74HC595"]);
}

#[test]
fn of_one_part_in_two_packages_the_right_one_comes_first() {
    assert_eq!(ids(&offered("LM317DCYR", "IC REG LINEAR POS ADJ 1.5A SOT223", "SOT-223-4", None).symbols)[0], "LM317_SOT-223");
    assert_eq!(ids(&offered("LM317T", "IC REG LINEAR POS ADJ 1.5A TO220", "TO-220-3", None).symbols)[0], "LM317_TO-220");
}

#[test]
fn a_transistor_says_that_its_pins_have_to_be_looked_up() {
    let f = offered("XQ-N60", "MOSFET N-CH 60V 300MA SOT-23", "TO-236-3, SC-59, SOT-23-3", Some("builtin:Q_NMOS_GSD"));
    assert_eq!(f.symbols.len(), 4);
    assert!(f.symbols[0].why.contains("order of its pins"));
    assert_eq!(ids(&f.footprints), ["SOT-23", "SOT-23-3"]);
}

#[test]
fn nothing_is_offered_without_a_reason() {
    let f = offered("ABM-1234", "BRACKET STEEL 20MM", "Nonstandard", None);
    assert_eq!(f, Fit::default());
    let f = offered("XQ1", "LED DRIVER IC 4 OUTPUT", "", None);
    assert!(f.symbols.is_empty());
}
