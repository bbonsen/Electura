//! Copper: how well it conducts, and how much current is sensible.

/// Conductivity of copper at 20 °C in siemens per metre: 100 % of the International Annealed Copper
/// Standard, <https://en.wikipedia.org/wiki/International_Annealed_Copper_Standard>.
pub const CONDUCTIVITY: f64 = 58e6;

/// Change of its resistance per kelvin, relative to that at 20 °C (annealed copper),
/// <https://en.wikipedia.org/wiki/Electrical_resistivity_and_conductivity>.
pub const PER_KELVIN: f64 = 3.93e-3;

/// Resistance of a square of copper of any size, in ohms, `thickness_um` thick and `celsius` warm.
pub fn sheet_resistance(thickness_um: f64, celsius: f64) -> f64 {
    (1.0 + PER_KELVIN * (celsius - 20.0)) / (CONDUCTIVITY * thickness_um * 1e-6)
}

/// Resistance of a plated hole over `length` mm, in ohms: a tube with the diameter of the drill
/// outside and a wall of `plating_um`.
pub fn barrel_resistance(drill: f64, plating_um: f64, length: f64, celsius: f64) -> f64 {
    let area = barrel_area(drill, plating_um);
    (1.0 + PER_KELVIN * (celsius - 20.0)) / CONDUCTIVITY * (length * 1e-3) / (area * 1e-6)
}

/// Cross-section of the plating of a hole in square millimetres.
pub fn barrel_area(drill: f64, plating_um: f64) -> f64 {
    let wall = (plating_um * 1e-3).min(drill / 2.0);
    std::f64::consts::PI * (drill - wall) * wall
}

/// The current in amperes that warms up copper by `rise` kelvin above its surroundings.
///
/// `I = k ΔT^0.44 A^0.725`, `A` in square mils, `k` 0.048 for outer and 0.024 for inner layers: the
/// curve fit to IPC-2221 (before that IPC-D-275) as given by
/// <https://circuitcalculator.com/wordpress/2006/01/31/pcb-trace-width-calculator/>, which says that
/// the curves behind it cover up to 35 A, 0.4 inch, 10 to 100 K and copper of 0.5 to 3 oz. For plated
/// holes the same with the value for outer layers, as in KiCad's calculator and
/// <https://circuitcalculator.com/wordpress/2006/03/12/pcb-via-calculator/>. The standard itself was
/// not at hand; its successor for this subject, IPC-2152, has other numbers.
pub fn current_for_rise(area_mm2: f64, rise: f64, outer: bool) -> f64 {
    let k = if outer { 0.048 } else { 0.024 };
    k * rise.max(0.0).powf(0.44) * (area_mm2.max(0.0) / SQUARE_MIL).powf(0.725)
}

/// The cross-section in square millimetres that stays below `rise` with this current.
pub fn area_for_current(current: f64, rise: f64, outer: bool) -> f64 {
    let k = if outer { 0.048 } else { 0.024 };
    (current / (k * rise.powf(0.44))).powf(1.0 / 0.725) * SQUARE_MIL
}

/// One square mil in square millimetres.
const SQUARE_MIL: f64 = 0.0254 * 0.0254;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_of_one_ounce_copper_is_half_a_milliohm() {
        assert!((sheet_resistance(35.0, 20.0) * 1e3 - 0.4926).abs() < 1e-3);
        // Copper gains about 39 % from 20 to 120 °C.
        assert!((sheet_resistance(35.0, 120.0) / sheet_resistance(35.0, 20.0) - 1.393).abs() < 1e-9);
    }

    /// By hand: 10 mil wide, 1.378 mil thick, 10 K: 0.048 · 10^0.44 · 13.78^0.725 = 0.886 A.
    #[test]
    fn the_current_of_a_narrow_track() {
        let area = 0.254 * 0.035;
        assert!((current_for_rise(area, 10.0, true) - 0.886).abs() < 2e-3, "{}", current_for_rise(area, 10.0, true));
        assert!((current_for_rise(area, 10.0, false) * 2.0 - current_for_rise(area, 10.0, true)).abs() < 1e-12);
        assert!((area_for_current(current_for_rise(area, 10.0, true), 10.0, true) - area).abs() < 1e-9);
    }
}
