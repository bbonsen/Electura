//! Equations with few entries in each row, solved again and again with other numbers in the same places.
//!
//! The first time, an order is chosen that keeps the work small (Markowitz) and the numbers sound
//! (each pivot is a good part of the largest in its row). Later the same order is used, which is much
//! faster, until a pivot has become too small for it.

use std::collections::{BTreeMap, HashMap};
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// What the entries are: real numbers, or complex ones for the frequency response.
pub trait Number: Copy + Default + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self> + AddAssign + SubAssign + Send {
    fn size(self) -> f64;
}

impl Number for f64 {
    fn size(self) -> f64 {
        self.abs()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub fn new(re: f64, im: f64) -> Complex {
        Complex { re, im }
    }
}

impl From<f64> for Complex {
    fn from(re: f64) -> Complex {
        Complex { re, im: 0.0 }
    }
}
impl Add for Complex {
    type Output = Complex;
    fn add(self, o: Complex) -> Complex {
        Complex::new(self.re + o.re, self.im + o.im)
    }
}
impl Sub for Complex {
    type Output = Complex;
    fn sub(self, o: Complex) -> Complex {
        Complex::new(self.re - o.re, self.im - o.im)
    }
}
impl Mul for Complex {
    type Output = Complex;
    fn mul(self, o: Complex) -> Complex {
        Complex::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
}
impl Div for Complex {
    type Output = Complex;
    fn div(self, o: Complex) -> Complex {
        let d = o.re * o.re + o.im * o.im;
        Complex::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
}
impl Neg for Complex {
    type Output = Complex;
    fn neg(self) -> Complex {
        Complex::new(-self.re, -self.im)
    }
}
impl AddAssign for Complex {
    fn add_assign(&mut self, o: Complex) {
        *self = *self + o;
    }
}
impl SubAssign for Complex {
    fn sub_assign(&mut self, o: Complex) {
        *self = *self - o;
    }
}
impl Number for Complex {
    fn size(self) -> f64 {
        self.re.hypot(self.im)
    }
}

/// Where the entries are. Row and column 0 stand for ground and are not solved for: what is added there
/// goes to place 0 and is forgotten.
#[derive(Clone, Debug, Default)]
pub struct Pattern {
    places: HashMap<(usize, usize), usize>,
    /// Row and column of each place.
    list: Vec<(usize, usize)>,
}

impl Pattern {
    pub fn new() -> Pattern {
        Pattern { places: HashMap::new(), list: vec![(0, 0)] }
    }

    pub fn place(&mut self, row: usize, column: usize) -> usize {
        if row == 0 || column == 0 {
            return 0;
        }
        *self.places.entry((row, column)).or_insert_with(|| {
            self.list.push((row, column));
            self.list.len() - 1
        })
    }
}

/// The equations: entries by place, and the right side by row.
#[derive(Clone, Debug)]
pub struct System<T> {
    pub values: Vec<T>,
    pub right: Vec<T>,
    order: Order,
    list: Vec<(usize, usize)>,
    size: usize,
    factors: Vec<T>,
    work: Vec<T>,
}

/// The order of the steps and what is filled in on the way. Rows and columns from 0.
#[derive(Clone, Debug, Default)]
struct Order {
    ready: bool,
    row: Vec<usize>,
    column: Vec<usize>,
    /// For each step: where its entries begin in `at`. Those left of the diagonal come first.
    start: Vec<usize>,
    diagonal: Vec<usize>,
    at: Vec<usize>,
    /// Place of each matrix entry among the factors' columns: (step, column in the new order, place).
    entries: Vec<(usize, usize, usize)>,
    entry_start: Vec<usize>,
}

/// A row that cannot be solved: the unknowns that nothing determines, or that are told two things.
#[derive(Clone, Debug, PartialEq)]
pub struct Stuck {
    pub row: usize,
}

/// A pivot has to be this part of the largest entry in its row when the order is chosen,
const GOOD: f64 = 1e-3;
/// and this part later on.
const ENOUGH: f64 = 1e-8;

impl<T: Number> System<T> {
    /// For unknowns 1 to `size`.
    pub fn new(pattern: &Pattern, size: usize) -> System<T> {
        System { values: vec![T::default(); pattern.list.len()], right: vec![T::default(); size + 1], order: Order::default(), list: pattern.list.clone(), size, factors: vec![], work: vec![T::default(); size] }
    }

    pub fn clear(&mut self) {
        self.values.fill(T::default());
        self.right.fill(T::default());
    }

    /// Solve; the result has ground at 0.
    pub fn solve(&mut self, x: &mut [T]) -> Result<(), Stuck> {
        if !self.order.ready || !self.factor() {
            self.choose()?;
            if !self.factor() {
                // The order was chosen for these very numbers, so this one is as good as it gets.
                return Err(Stuck { row: self.order.row.first().map_or(0, |r| r + 1) });
            }
        }
        let o = &self.order;
        let n = self.size;
        let y = &mut self.work;
        for k in 0..n {
            let mut v = self.right[o.row[k] + 1];
            for i in o.start[k]..o.diagonal[k] {
                v -= self.factors[i] * y[o.at[i]];
            }
            y[k] = v;
        }
        for k in (0..n).rev() {
            let mut v = y[k];
            for i in o.diagonal[k] + 1..o.start[k + 1] {
                v -= self.factors[i] * y[o.at[i]];
            }
            y[k] = v / self.factors[o.diagonal[k]];
        }
        x[0] = T::default();
        for k in 0..n {
            x[o.column[k] + 1] = y[k];
        }
        self.work.fill(T::default());
        Ok(())
    }

    /// Whether `x` meets every equation as well as these numbers can tell: to within `least`, or to a
    /// `part` of what is added up in its row.
    pub fn met(&self, x: &[T], least: f64, part: f64) -> bool {
        let mut left = self.right.clone();
        let mut size: Vec<f64> = self.right.iter().map(|v| v.size()).collect();
        for (&(r, c), v) in self.list.iter().zip(&self.values).skip(1) {
            let t = *v * x[c];
            left[r] -= t;
            size[r] += t.size();
        }
        left.iter().zip(&size).skip(1).all(|(l, s)| l.size() <= least + part * s)
    }

    /// Work out the factors in the order there is. False when a pivot is too small for it.
    fn factor(&mut self) -> bool {
        let o = &self.order;
        let w = &mut self.work;
        self.factors.resize(o.at.len(), T::default());
        for k in 0..self.size {
            for &(_, column, place) in &o.entries[o.entry_start[k]..o.entry_start[k + 1]] {
                w[column] += self.values[place];
            }
            let (from, mid, to) = (o.start[k], o.diagonal[k], o.start[k + 1]);
            for i in from..mid {
                let j = o.at[i];
                let f = w[j] / self.factors[o.diagonal[j]];
                w[j] = T::default();
                self.factors[i] = f;
                if f.size() != 0.0 {
                    for m in o.diagonal[j] + 1..o.start[j + 1] {
                        w[o.at[m]] -= f * self.factors[m];
                    }
                }
            }
            let mut largest = 0.0f64;
            for i in mid..to {
                let v = w[o.at[i]];
                w[o.at[i]] = T::default();
                self.factors[i] = v;
                largest = largest.max(v.size());
            }
            let pivot = self.factors[mid].size();
            // Also false for what is not a number.
            if !(pivot > largest * ENOUGH && pivot > 1e-300 && largest.is_finite()) {
                w.fill(T::default());
                return false;
            }
        }
        true
    }

    /// Choose the order for the numbers there are now.
    fn choose(&mut self) -> Result<(), Stuck> {
        let n = self.size;
        let mut rows: Vec<BTreeMap<usize, T>> = vec![BTreeMap::new(); n];
        let mut columns: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut count = vec![0usize; n];
        for (place, &(r, c)) in self.list.iter().enumerate().skip(1) {
            *rows[r - 1].entry(c - 1).or_default() += self.values[place];
            columns[c - 1].push(r - 1);
            count[c - 1] += 1;
        }
        let mut open: Vec<usize> = (0..n).collect();
        let (mut row_order, mut column_order) = (Vec::with_capacity(n), Vec::with_capacity(n));
        let mut lower: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut upper: Vec<Vec<usize>> = Vec::with_capacity(n);
        for step in 0..n {
            open.sort_by_key(|r| (rows[*r].len(), *r));
            let mut best: Option<(usize, usize, usize)> = None;
            for &r in &open {
                let least = rows[r].len().saturating_sub(1);
                if best.is_some_and(|b| b.0 <= least * least) {
                    break;
                }
                let largest = rows[r].values().map(|v| v.size()).fold(0.0, f64::max);
                if !(largest > 1e-300 && largest.is_finite()) {
                    return Err(Stuck { row: r + 1 });
                }
                for (&c, v) in &rows[r] {
                    let cost = least * (count[c] - 1);
                    if v.size() >= largest * GOOD && best.is_none_or(|b| cost < b.0) {
                        best = Some((cost, r, c));
                    }
                }
            }
            let Some((_, r, c)) = best else { return Err(Stuck { row: open.first().map_or(0, |r| r + 1) }) };
            open.retain(|x| *x != r);
            let pivot_row = std::mem::take(&mut rows[r]);
            let pivot = pivot_row[&c];
            let largest = pivot_row.values().map(|v| v.size()).fold(0.0, f64::max);
            for &other in &std::mem::take(&mut columns[c]) {
                let Some(v) = (if other == r { None } else { rows[other].remove(&c) }) else { continue };
                let f = v / pivot;
                lower[other].push(step);
                for (&j, u) in &pivot_row {
                    if j == c {
                        continue;
                    }
                    let change = f * *u;
                    match rows[other].get_mut(&j) {
                        Some(x) => {
                            // What is left of two equal numbers is noise and must not become a pivot.
                            let before = x.size().max(change.size());
                            *x -= change;
                            if x.size() < before * 1e-15 {
                                *x = T::default();
                            }
                        }
                        None => {
                            rows[other].insert(j, T::default() - change);
                            columns[j].push(other);
                            count[j] += 1;
                        }
                    }
                }
            }
            debug_assert!(largest > 0.0);
            for j in pivot_row.keys() {
                count[*j] -= 1;
            }
            row_order.push(r);
            column_order.push(c);
            upper.push(pivot_row.into_keys().filter(|j| *j != c).collect());
        }
        let mut step_of_row = vec![0; n];
        let mut step_of_column = vec![0; n];
        for k in 0..n {
            step_of_row[row_order[k]] = k;
            step_of_column[column_order[k]] = k;
        }
        let mut o = Order { ready: true, ..Default::default() };
        for k in 0..n {
            o.start.push(o.at.len());
            let mut l = std::mem::take(&mut lower[row_order[k]]);
            l.sort_unstable();
            o.at.extend(l);
            o.diagonal.push(o.at.len());
            o.at.push(k);
            let mut u: Vec<usize> = upper[k].iter().map(|c| step_of_column[*c]).collect();
            u.sort_unstable();
            o.at.extend(u);
        }
        o.start.push(o.at.len());
        o.entries = self.list.iter().enumerate().skip(1).map(|(place, &(r, c))| (step_of_row[r - 1], step_of_column[c - 1], place)).collect();
        o.entries.sort_unstable();
        o.entry_start = (0..=n).map(|k| o.entries.partition_point(|e| e.0 < k)).collect();
        o.row = row_order;
        o.column = column_order;
        self.order = o;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of numbers that looks random and is the same every time.
    struct Dice(u64);
    impl Dice {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) as f64 / (1u64 << 31) as f64
        }
    }

    #[test]
    fn solves_what_it_is_given() {
        let mut dice = Dice(7);
        for n in [1, 2, 5, 40, 200] {
            let mut pattern = Pattern::new();
            let mut entries = Vec::new();
            for r in 1..=n {
                // No number on the diagonal for every third row, as for voltage sources.
                let next = r % n + 1;
                entries.push((pattern.place(r, next), r, next));
                if r % 3 != 0 || n < 3 {
                    entries.push((pattern.place(r, r), r, r));
                }
                for _ in 0..2 {
                    let c = 1 + (dice.next() * n as f64) as usize;
                    entries.push((pattern.place(r, c), r, c));
                }
            }
            let mut s: System<f64> = System::new(&pattern, n);
            let mut x = vec![0.0; n + 1];
            for round in 0..4 {
                s.clear();
                let truth: Vec<f64> = (0..=n).map(|i| if i == 0 { 0.0 } else { dice.next() * 10.0 - 5.0 }).collect();
                // Later rounds have quite different numbers in the same places.
                for &(place, r, c) in &entries {
                    let v = (dice.next() - 0.4) * 10f64.powf(dice.next() * 6.0 * f64::from(round));
                    s.values[place] += v;
                    s.right[r] += v * truth[c];
                }
                let (mut left, mut size) = (vec![0.0; n + 1], vec![0.0; n + 1]);
                s.solve(&mut x).unwrap();
                for &(r, c) in &entries.iter().map(|e| (e.1, e.2)).collect::<std::collections::BTreeSet<_>>() {
                    let v = s.values[pattern.place(r, c)];
                    left[r] += v * x[c];
                    size[r] += (v * x[c]).abs();
                }
                // How well each equation is met; the unknowns themselves are not sharp when the numbers are this far apart.
                for r in 1..=n {
                    assert!((left[r] - s.right[r]).abs() <= 1e-6 * size[r].max(s.right[r].abs()), "{n} unknowns, round {round}, row {r}: {} and not {}", left[r], s.right[r]);
                }
            }
        }
    }

    #[test]
    fn says_when_there_is_no_answer() {
        let mut pattern = Pattern::new();
        let p = [pattern.place(1, 1), pattern.place(1, 2), pattern.place(2, 1), pattern.place(2, 2)];
        let mut s: System<f64> = System::new(&pattern, 2);
        for (place, v) in p.iter().zip([1.0, 2.0, 2.0, 4.0]) {
            s.values[*place] = v;
        }
        assert!(s.solve(&mut [0.0; 3]).is_err());
        assert_eq!(pattern.place(0, 2), 0);
    }

    #[test]
    fn complex_numbers() {
        let (a, b) = (Complex::new(1.0, 2.0), Complex::new(3.0, -4.0));
        let back = a * b / b;
        assert!((back.re - 1.0).abs() < 1e-12 && (back.im - 2.0).abs() < 1e-12);
        assert_eq!(b.size(), 5.0);
    }
}
