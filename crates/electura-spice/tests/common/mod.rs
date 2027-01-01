//! Runs a circuit that is written as text, for the tests.
#![allow(dead_code)]

use electura_spice::deck::Deck;
use electura_spice::solve::{March, Solver};
use electura_spice::Circuit;

pub fn solver(text: &str) -> Solver {
    Solver::new(Circuit::new(&Deck::parse(text).unwrap_or_else(|e| panic!("{e}")), 27.0).unwrap_or_else(|e| panic!("{e}")))
}

/// The voltage at a node, or with `i(v1)` a current.
pub fn read(s: &Solver, name: &str) -> f64 {
    s.x[place(s, name)]
}

pub fn place(s: &Solver, name: &str) -> usize {
    match name.strip_prefix("i(").and_then(|n| n.strip_suffix(')')) {
        Some(n) => s.c.current[n],
        None => s.c.node[name],
    }
}

/// Signals over time: the moments, and a row for each name.
pub fn over_time(text: &str, end: f64, most: f64, off: bool, names: &[&str]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let mut s = solver(text);
    let mut m = March::new(end, most);
    if off { s.off(m.moment()) } else { s.point() }.unwrap_or_else(|t| panic!("{t:?}"));
    let at: Vec<usize> = names.iter().map(|n| place(&s, n)).collect();
    let mut t = vec![0.0];
    let mut out: Vec<Vec<f64>> = at.iter().map(|i| vec![s.x[*i]]).collect();
    while !m.done() {
        m.step(&mut s).unwrap_or_else(|e| panic!("at {} s: {e:?} {}", m.time, match &e { electura_spice::solve::Trouble::Restless(i) | electura_spice::solve::Trouble::Stuck(i) => &s.c.unknowns[*i] }));
        t.push(m.time);
        for (o, i) in out.iter_mut().zip(&at) {
            o.push(s.x[*i]);
        }
    }
    (t, out)
}

/// The value of a signal at a moment, on the line between two points.
pub fn at(t: &[f64], v: &[f64], when: f64) -> f64 {
    let i = t.partition_point(|x| *x < when).clamp(1, t.len() - 1);
    let (a, b) = (t[i - 1], t[i]);
    if b == a { v[i] } else { v[i - 1] + (v[i] - v[i - 1]) * (when - a) / (b - a) }
}

/// Moments at which a signal goes up through a level.
pub fn rises(t: &[f64], v: &[f64], level: f64) -> Vec<f64> {
    (1..v.len()).filter(|i| v[i - 1] < level && v[*i] >= level).map(|i| t[i - 1] + (t[i] - t[i - 1]) * (level - v[i - 1]) / (v[i] - v[i - 1])).collect()
}

pub fn near(a: f64, b: f64, part: f64, what: &str) {
    assert!((a - b).abs() <= part * b.abs().max(1e-12), "{what}: {a} and not {b}");
}
