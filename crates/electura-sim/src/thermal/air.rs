//! What a surface gives off to its surroundings: to the air that flows along it, and as radiation.
//!
//! The formulas are the ones of textbooks for a plate that is equally warm all over. They are used here
//! with the temperature of each place and the size of the whole board. Nothing in them is fitted to a
//! board.

use super::{Cooling, HeatOptions};

/// Stefan-Boltzmann constant in W/(m² K⁴).
const RADIATION: f64 = 5.670_374e-8;
pub(super) const ZERO: f64 = 273.15;

/// Dry air at 1 bar: kelvin, viscosity and thermal diffusivity in m²/s, conductivity in W/(m K).
/// Properties of air as tabulated in F. P. Incropera, D. P. DeWitt, "Fundamentals of Heat and Mass
/// Transfer", appendix A.
const AIR: [[f64; 4]; 5] = [
    [250.0, 11.44e-6, 15.9e-6, 22.3e-3],
    [300.0, 15.89e-6, 22.5e-6, 26.3e-3],
    [350.0, 20.92e-6, 29.9e-6, 30.0e-3],
    [400.0, 26.41e-6, 38.3e-6, 33.8e-3],
    [500.0, 38.79e-6, 56.7e-6, 40.7e-3],
];

/// Third root, from what is exact on every platform.
fn root3(v: f64) -> f64 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut x = v.sqrt().sqrt().max(1e-30);
    for _ in 0..80 {
        let next = (2.0 * x + v / (x * x)) / 3.0;
        if (next - x).abs() <= 1e-15 * x {
            break;
        }
        x = next;
    }
    x
}

fn root4(v: f64) -> f64 {
    v.max(0.0).sqrt().sqrt()
}

/// The surroundings of one board.
#[derive(Clone, Debug)]
pub(super) struct Air {
    pub celsius: f64,
    cooling: Cooling,
    speed: f64,
    fixed: f64,
    emissivity: f64,
    /// Area over circumference, and the longer side, in metres.
    flat: f64,
    long: f64,
}

impl Air {
    /// For a board of `area` mm² and sides of `w` and `h` mm.
    pub fn new(options: &HeatOptions, area: f64, w: f64, h: f64) -> Air {
        Air {
            celsius: options.air,
            cooling: options.cooling,
            speed: options.speed,
            fixed: options.coefficient,
            emissivity: options.emissivity,
            flat: area / (2.0 * (w + h)) * 1e-3,
            long: w.max(h) * 1e-3,
        }
    }

    pub fn moving(&self, speed: f64) -> Air {
        Air { cooling: Cooling::Flow, speed, ..self.clone() }
    }

    /// Heat given to the air per area and kelvin, in W/(m² K).
    pub fn convection(&self, up: bool, rise: f64) -> f64 {
        if self.cooling == Cooling::Fixed {
            return self.fixed;
        }
        let film = (self.celsius + ZERO + rise.max(0.0) / 2.0).clamp(AIR[0][0], AIR[4][0]);
        let i = (1..4).find(|&i| film < AIR[i][0]).unwrap_or(4);
        let part = (film - AIR[i - 1][0]) / (AIR[i][0] - AIR[i - 1][0]);
        let at = |k: usize| AIR[i - 1][k] + (AIR[i][k] - AIR[i - 1][k]) * part;
        let (viscosity, diffusivity, conductivity) = (at(1), at(2), at(3));
        let rayleigh = |l: f64| 9.81 / film * rise.max(0.0) * l * l * l / (viscosity * diffusivity);
        let lying = {
            let ra = rayleigh(self.flat);
            let nusselt = if up {
                // Goldstein, Sparrow, Jones 1973 for little, McAdams for more; the larger, so that one
                // goes over into the other without a step.
                (0.96 * root3(ra).sqrt()).max(0.54 * root4(ra)).max(0.15 * root3(ra))
            } else {
                0.27 * root4(ra)
            };
            nusselt * conductivity / self.flat
        };
        match self.cooling {
            Cooling::Flat | Cooling::Fixed => lying,
            // Churchill and Chu 1975, laminar. (1 + (0.492 / Pr)^(9/16))^(4/9) is 1.305 for air.
            Cooling::Upright => (0.68 + 0.670 * root4(rayleigh(self.long)) / 1.305) * conductivity / self.long,
            // A laminar layer along a flat plate, the mean over its length.
            Cooling::Flow => {
                let reynolds = self.speed * self.long / viscosity;
                (0.664 * reynolds.sqrt() * root3(viscosity / diffusivity) * conductivity / self.long).max(lying)
            }
        }
    }

    /// The same for radiation, to surroundings as warm as the air. A number that is set for the
    /// convection includes it.
    pub fn radiation(&self, rise: f64) -> f64 {
        if self.cooling == Cooling::Fixed {
            return 0.0;
        }
        let (a, b) = (self.celsius + ZERO, self.celsius + ZERO + rise);
        self.emissivity * RADIATION * (a * a + b * b) * (a + b)
    }

    /// Both together.
    pub fn coefficient(&self, up: bool, rise: f64) -> f64 {
        self.convection(up, rise) + self.radiation(rise)
    }

    /// Heat given off in W/m², and how much more it is per kelvin.
    pub fn flux(&self, up: bool, rise: f64) -> (f64, f64) {
        let at = |r: f64| self.coefficient(up, r) * r;
        let step = 0.01;
        (at(rise), ((at(rise + step) - at(rise)) / step).max(1e-3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn air(cooling: Cooling) -> Air {
        Air::new(&HeatOptions { air: 26.85, cooling, speed: 2.0, ..Default::default() }, 1e4, 100.0, 100.0)
    }

    fn near(a: f64, b: f64, part: f64) {
        assert!((a / b - 1.0).abs() < part, "{a}, not {b}");
    }

    #[test]
    fn roots() {
        for v in [1e-9, 0.7, 27.0, 3.2e9] {
            near(root3(v).powi(3), v, 1e-12);
        }
        assert_eq!(root3(0.0), 0.0);
    }

    /// By hand for 0.1 m, 300 K and 100 K more, so the air at 350 K as in the table:
    /// Ra = 9.81 / 350 · 100 · L³ / (20.92e-6 · 29.9e-6) = 4.481e9 · L³.
    #[test]
    fn against_the_formulas_by_hand() {
        // Upright: L = 0.1, Ra = 4.481e6, Pr 0.700: Nu = 0.68 + 0.514 · 46.01 = 24.3.
        near(air(Cooling::Upright).convection(true, 100.0), 24.3 * 0.030 / 0.1, 0.01);
        // Flat: L = 0.025, Ra = 70020: 0.54 · 16.27 and 0.27 · 16.27.
        near(air(Cooling::Flat).convection(true, 100.0), 8.785 * 0.030 / 0.025, 0.01);
        near(air(Cooling::Flat).convection(false, 100.0), 4.392 * 0.030 / 0.025, 0.01);
        // 2 m/s: Re = 9560, Nu = 0.664 · 97.8 · 0.888 = 57.7.
        near(air(Cooling::Flow).convection(false, 100.0), 57.7 * 0.030 / 0.1, 0.01);
        // 0.9 σ (400⁴ - 300⁴) = 893 W/m².
        near(air(Cooling::Flat).radiation(100.0) * 100.0, 893.1, 0.002);
        assert_eq!(air(Cooling::Fixed).coefficient(true, 50.0), 10.0);
    }

    #[test]
    fn more_heat_leaves_a_warmer_surface() {
        for cooling in [Cooling::Flat, Cooling::Upright, Cooling::Flow, Cooling::Fixed] {
            for up in [true, false] {
                let mut last = -1.0;
                for i in 0..400 {
                    let (q, slope) = air(cooling).flux(up, i as f64 * 0.7);
                    assert!(q > last && slope > 0.0, "{cooling:?} {i}");
                    last = q;
                }
            }
        }
    }
}
