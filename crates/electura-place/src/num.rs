//! Numbers that come out the same on every platform.
//!
//! The standard library takes `exp`, `sin` and `hypot` from the system, where the last digit may
//! differ. One different digit is enough to send a search another way, so the search uses only what
//! is exact everywhere: `+ - * /` and `sqrt`.

/// The random numbers of one seed (SplitMix64).
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// From 0 up to, not including, 1.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// From -1 to 1.
    pub fn signed(&mut self) -> f64 {
        self.unit() * 2.0 - 1.0
    }

    /// From 0 up to, not including, `n`, which is not 0.
    pub fn below(&mut self, n: usize) -> usize {
        ((self.unit() * n as f64) as usize).min(n - 1)
    }
}

/// The natural logarithm of a number above 0.
pub fn ln(x: f64) -> f64 {
    // x = m * 2^e with m from 1 to 2, and a series for m.
    let bits = x.to_bits();
    let e = ((bits >> 52) & 0x7FF) as f64 - 1023.0;
    let m = f64::from_bits((bits & 0x000F_FFFF_FFFF_FFFF) | 0x3FF0_0000_0000_0000);
    let s = (m - 1.0) / (m + 1.0);
    let (mut term, mut sum) = (s, 0.0);
    for k in 0..12 {
        sum += term / (2 * k + 1) as f64;
        term *= s * s;
    }
    2.0 * sum + e * std::f64::consts::LN_2
}

pub fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (a[0] - b[0], a[1] - b[1]);
    (dx * dx + dy * dy).sqrt()
}

/// Whole nanometres.
pub fn tidy(v: f64) -> f64 {
    (v * 1e6).round() / 1e6 + 0.0
}

/// A quarter turn clockwise on screen (y down), `k` times.
pub fn quarter(p: [f64; 2], k: u8) -> [f64; 2] {
    match k % 4 {
        0 => p,
        1 => [-p[1], p[0]],
        2 => [-p[0], -p[1]],
        _ => [p[1], -p[0]],
    }
}

/// Do the segments cross? Touching ends do not count.
pub fn cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    if a[0].max(b[0]) < c[0].min(d[0]) || c[0].max(d[0]) < a[0].min(b[0]) || a[1].max(b[1]) < c[1].min(d[1]) || c[1].max(d[1]) < a[1].min(b[1]) {
        return false;
    }
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        let mut rng = Rng::new(7);
        let v: Vec<f64> = (0..1000).map(|_| rng.unit()).collect();
        assert!(v.iter().all(|x| (0.0..1.0).contains(x)));
        assert!((v.iter().sum::<f64>() / 1000.0 - 0.5).abs() < 0.03);
        for x in [1e-12, 0.3, 0.999, 1.0, 1.5, 7.0, 1e9] {
            assert!((ln(x) - f64::ln(x)).abs() < 1e-9, "{x}");
        }
        assert_eq!(quarter([1.0, 2.0], 1), [-2.0, 1.0]);
        assert_eq!(quarter(quarter([1.0, 2.0], 3), 1), [1.0, 2.0]);
        assert!(cross([0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]));
        assert!(!cross([0.0, 0.0], [2.0, 2.0], [2.0, 2.0], [3.0, 0.0]), "a shared end is not a crossing");
        assert!(!cross([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]));
    }
}
