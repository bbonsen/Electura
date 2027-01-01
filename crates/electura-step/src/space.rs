//! Points, directions and the places things stand at.

pub type P = [f64; 3];

pub fn add(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] + b[i])
}
pub fn sub(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] - b[i])
}
pub fn times(a: P, k: f64) -> P {
    a.map(|v| v * k)
}
pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn length(a: P) -> f64 {
    dot(a, a).sqrt()
}
pub fn distance(a: P, b: P) -> f64 {
    length(sub(a, b))
}
pub fn middle(a: P, b: P) -> P {
    times(add(a, b), 0.5)
}
/// The direction of `a`, if it has one.
pub fn unit(a: P) -> Option<P> {
    let l = length(a);
    (l > 1e-12 && l.is_finite()).then(|| times(a, 1.0 / l))
}

/// A place in space: three directions at right angles and a zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axes {
    pub o: P,
    pub x: P,
    pub y: P,
    pub z: P,
}

impl Axes {
    pub const HERE: Axes = Axes { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] };

    /// From the upright axis and a direction that x is to be near to.
    pub fn new(o: P, z: Option<P>, x: Option<P>) -> Axes {
        let z = z.and_then(unit).unwrap_or([0.0, 0.0, 1.0]);
        let flat = |x: P| unit(sub(x, times(z, dot(x, z))));
        let x = x.and_then(flat).or_else(|| flat([1.0, 0.0, 0.0])).or_else(|| flat([0.0, 1.0, 0.0])).unwrap_or([1.0, 0.0, 0.0]);
        Axes { o, x, y: cross(z, x), z }
    }

    /// The point `p` of this place, seen from outside.
    pub fn out(&self, p: P) -> P {
        add(self.o, self.turn(p))
    }

    pub fn turn(&self, d: P) -> P {
        std::array::from_fn(|i| self.x[i] * d[0] + self.y[i] * d[1] + self.z[i] * d[2])
    }

    /// The other way: a point from outside in the numbers of this place.
    pub fn inward(&self, p: P) -> P {
        let d = sub(p, self.o);
        [dot(d, self.x), dot(d, self.y), dot(d, self.z)]
    }

    /// This place within `outer`.
    pub fn within(&self, outer: &Axes) -> Axes {
        Axes { o: outer.out(self.o), x: outer.turn(self.x), y: outer.turn(self.y), z: outer.turn(self.z) }
    }

    pub fn inverse(&self) -> Axes {
        let turn = |i: usize| [self.x[i], self.y[i], self.z[i]];
        Axes { o: self.inward([0.0; 3]), x: turn(0), y: turn(1), z: turn(2) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_within_places() {
        let a = Axes::new([1.0, 2.0, 3.0], Some([0.0, 1.0, 1.0]), Some([1.0, 1.0, 0.0]));
        let p = [0.3, -4.0, 7.0];
        let near = |a: P, b: P| distance(a, b) < 1e-12;
        assert!(near(a.inward(a.out(p)), p) && near(a.inverse().out(a.out(p)), p));
        let b = Axes::new([5.0, 0.0, 0.0], None, Some([0.0, 1.0, 0.0]));
        assert!(near(a.within(&b).out(p), b.out(a.out(p))));
    }
}
