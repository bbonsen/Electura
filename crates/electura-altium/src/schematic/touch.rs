//! What touches what on a sheet.

use std::collections::HashMap;

const NEAR: f64 = 0.05;
/// Side of a square of the grid that lines are sorted into.
const CELL: f64 = 100.0;
/// Most squares one line is put in; a longer one is looked at for every place.
const MAX_CELLS: i64 = 400;

pub fn on_line(x: f64, y: f64, [x1, y1, x2, y2]: [f64; 4]) -> bool {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = dx.hypot(dy);
    if len < NEAR {
        return (x - x1).hypot(y - y1) < NEAR;
    }
    let along = ((x - x1) * dx + (y - y1) * dy) / len;
    (-NEAR..=len + NEAR).contains(&along) && ((x - x1) * dy - (y - y1) * dx).abs() / len < NEAR
}

/// Lines, to be found by a place on them.
#[derive(Default)]
pub struct Lines {
    pub all: Vec<[f64; 4]>,
    cells: HashMap<(i64, i64), Vec<usize>>,
    long: Vec<usize>,
}

fn cell(v: f64) -> i64 {
    (v / CELL).floor() as i64
}

impl Lines {
    pub fn add(&mut self, l: [f64; 4]) -> usize {
        let i = self.all.len();
        let (a, b) = (cell(l[0].min(l[2]) - NEAR), cell(l[0].max(l[2]) + NEAR));
        let (c, d) = (cell(l[1].min(l[3]) - NEAR), cell(l[1].max(l[3]) + NEAR));
        if (b - a + 1) * (d - c + 1) > MAX_CELLS {
            self.long.push(i);
        } else {
            for x in a..=b {
                for y in c..=d {
                    self.cells.entry((x, y)).or_default().push(i);
                }
            }
        }
        self.all.push(l);
        i
    }

    /// The lines that go over a place.
    pub fn at(&self, x: f64, y: f64) -> impl Iterator<Item = usize> + '_ {
        let near = self.cells.get(&(cell(x), cell(y))).into_iter().flatten();
        near.chain(&self.long).copied().filter(move |i| on_line(x, y, self.all[*i]))
    }
}

/// Sets that grow together.
#[derive(Default)]
pub struct Sets(Vec<usize>);

impl Sets {
    pub fn add(&mut self) -> usize {
        self.0.push(self.0.len());
        self.0.len() - 1
    }

    pub fn find(&mut self, mut a: usize) -> usize {
        while self.0[a] != a {
            self.0[a] = self.0[self.0[a]];
            a = self.0[a];
        }
        a
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// What hangs together through a set of lines: the lines themselves, and places that are on one or
/// on each other.
#[derive(Default)]
pub struct Web {
    pub lines: Lines,
    sets: Sets,
    of_line: Vec<usize>,
    places: HashMap<(i64, i64), usize>,
}

impl Web {
    pub fn new(lines: impl IntoIterator<Item = [f64; 4]>) -> Web {
        let mut web = Web::default();
        for l in lines {
            web.lines.add(l);
            let n = web.sets.add();
            web.of_line.push(n);
        }
        for i in 0..web.lines.all.len() {
            let l = web.lines.all[i];
            for (x, y) in [(l[0], l[1]), (l[2], l[3])] {
                for other in web.lines.at(x, y).collect::<Vec<_>>() {
                    web.sets.join(web.of_line[i], web.of_line[other]);
                }
            }
        }
        web
    }

    /// The set a place belongs to.
    pub fn place(&mut self, x: f64, y: f64) -> usize {
        let key = ((x / NEAR).round() as i64, (y / NEAR).round() as i64);
        let n = match self.places.get(&key) {
            Some(n) => *n,
            None => {
                let n = self.sets.add();
                self.places.insert(key, n);
                for l in self.lines.at(x, y).collect::<Vec<_>>() {
                    self.sets.join(n, self.of_line[l]);
                }
                n
            }
        };
        self.sets.find(n)
    }

    pub fn join(&mut self, a: usize, b: usize) {
        self.sets.join(a, b);
    }

    pub fn find(&mut self, a: usize) -> usize {
        self.sets.find(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_that_cross_do_not_join_but_ends_do() {
        let mut web = Web::new([[0.0, 0.0, 1000.0, 0.0], [500.0, -500.0, 500.0, 500.0], [200.0, 0.0, 200.0, 90.0]]);
        let (a, b, c) = (web.place(900.0, 0.0), web.place(500.0, 400.0), web.place(200.0, 50.0));
        assert!(a != b && a == c);
        assert_eq!(web.place(7.0, 7.0), web.place(7.0, 7.0));
    }
}
