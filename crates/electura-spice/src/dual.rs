//! Numbers that know how they change: a value, and its slope for each of a few voltages.
//!
//! The solver needs the slopes of every current and charge. With these the equations of a transistor
//! are written once, as they are in a book, and the slopes follow.

use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D<const N: usize> {
    pub v: f64,
    pub d: [f64; N],
}

pub fn num<const N: usize>(v: f64) -> D<N> {
    D { v, d: [0.0; N] }
}

/// The voltage number `i`, now at `v`.
pub fn var<const N: usize>(v: f64, i: usize) -> D<N> {
    let mut d = [0.0; N];
    d[i] = 1.0;
    D { v, d }
}

impl<const N: usize> D<N> {
    /// A function of this one with the value `v` and the slope `s` here.
    pub fn with(self, v: f64, s: f64) -> D<N> {
        D { v, d: self.d.map(|d| d * s) }
    }

    pub fn exp(self) -> D<N> {
        // Beyond this the number would be too large to work with, so it goes on as a straight line.
        const MOST: f64 = 200.0;
        if self.v > MOST {
            let e = MOST.exp();
            return self.with(e * (1.0 + self.v - MOST), e);
        }
        let e = self.v.exp();
        self.with(e, e)
    }

    pub fn ln(self) -> D<N> {
        self.with(self.v.ln(), 1.0 / self.v)
    }

    pub fn sqrt(self) -> D<N> {
        let s = self.v.max(0.0).sqrt();
        self.with(s, if s > 0.0 { 0.5 / s } else { 0.0 })
    }

    pub fn pow(self, p: f64) -> D<N> {
        let v = self.v.powf(p);
        self.with(v, if self.v == 0.0 { 0.0 } else { p * v / self.v })
    }

    pub fn tan(self) -> D<N> {
        let t = self.v.tan();
        self.with(t, 1.0 + t * t)
    }

    pub fn atan(self) -> D<N> {
        self.with(self.v.atan(), 1.0 / (1.0 + self.v * self.v))
    }

    /// The largest of this and a number.
    pub fn at_least(self, least: f64) -> D<N> {
        if self.v < least { num(least) } else { self }
    }

    /// The same change with the other sign of the value: for the mirror image of a transistor.
    pub fn signed(self, sign: f64) -> D<N> {
        D { v: self.v * sign, d: self.d }
    }

    /// A number with fewer voltages, in terms of these.
    pub fn of<const M: usize>(self, outer: [D<M>; N]) -> D<M> {
        let mut d = [0.0; M];
        for (s, o) in self.d.iter().zip(&outer) {
            for (d, x) in d.iter_mut().zip(&o.d) {
                *d += s * x;
            }
        }
        D { v: self.v, d }
    }
}

// A sum has the slopes of both, a product those of each times the other: no slip of the pen.
macro_rules! op {
    ($op:ident, $f:ident, |$a:ident, $b:ident| $v:expr, $x:expr, $y:expr) => {
        #[allow(clippy::suspicious_arithmetic_impl)]
        impl<const N: usize> $op for D<N> {
            type Output = D<N>;
            fn $f(self, o: D<N>) -> D<N> {
                let ($a, $b) = (self.v, o.v);
                let (x, y) = ($x, $y);
                D { v: $v, d: std::array::from_fn(|i| self.d[i] * x + o.d[i] * y) }
            }
        }
        #[allow(clippy::suspicious_arithmetic_impl)]
        impl<const N: usize> $op<f64> for D<N> {
            type Output = D<N>;
            fn $f(self, o: f64) -> D<N> {
                let ($a, $b) = (self.v, o);
                let x = $x;
                D { v: $v, d: self.d.map(|d| d * x) }
            }
        }
        #[allow(clippy::suspicious_arithmetic_impl)]
        impl<const N: usize> $op<D<N>> for f64 {
            type Output = D<N>;
            fn $f(self, o: D<N>) -> D<N> {
                let ($a, $b) = (self, o.v);
                let y = $y;
                D { v: $v, d: o.d.map(|d| d * y) }
            }
        }
    };
}

op!(Add, add, |a, b| a + b, { let _ = (a, b); 1.0 }, { let _ = (a, b); 1.0 });
op!(Sub, sub, |a, b| a - b, { let _ = (a, b); 1.0 }, { let _ = (a, b); -1.0 });
op!(Mul, mul, |a, b| a * b, { let _ = a; b }, { let _ = b; a });
op!(Div, div, |a, b| a / b, { let _ = a; 1.0 / b }, -a / (b * b));

impl<const N: usize> Neg for D<N> {
    type Output = D<N>;
    fn neg(self) -> D<N> {
        self * -1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slopes_are_right() {
        let f = |x: D<2>, y: D<2>| (x * y + 2.0).sqrt() / (1.0 + (x - y).exp()) - y.pow(1.7) * 3.0 + (x / 4.0).tan() * (y.ln() + x.atan());
        let (x, y, h) = (1.3, 2.1, 1e-6);
        let r = f(var(x, 0), var(y, 1));
        let at = |x: f64, y: f64| f(num(x), num(y)).v;
        assert!((r.d[0] - (at(x + h, y) - at(x - h, y)) / (2.0 * h)).abs() < 1e-7);
        assert!((r.d[1] - (at(x, y + h) - at(x, y - h)) / (2.0 * h)).abs() < 1e-7);
        assert!(var::<1>(1000.0, 0).exp().v.is_finite());
    }
}
