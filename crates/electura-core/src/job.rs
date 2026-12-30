//! Long work in small steps.
//!
//! Placement, routing and analysis take seconds to minutes. They implement [`Job`]: the caller asks
//! for a step at a time, shows how far it is, and can stop whenever it likes. Nothing here knows
//! about threads or time; a [`Budget`] says when a step has lasted long enough.
//!
//! The result of a job must not depend on how the work was cut into steps: the same input gives the
//! same output, on a fast machine and on a slow one.

use serde::Serialize;
use serde_json::{json, Value};
use std::cell::Cell;

pub trait Job: Send {
    /// Work until the budget is spent or the job is done. Every step gets something done, however
    /// small the budget: check it after a piece of work, not before.
    fn step(&mut self, budget: &Budget) -> Progress;

    /// Stop. With `keep`, return the best result so far, if there is one worth having.
    fn cancel(&mut self, keep: bool) -> Option<Value>;
}

/// How far a job is after a step.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: bool,
    /// From 0 to 1.
    pub progress: f64,
    /// What it is doing, for the user: "Routing net 14 of 60".
    pub message: String,
    /// Something to draw meanwhile, in a form the job and its interface agree on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<Value>,
    /// With `done`: the result, a [`crate::proposal::Proposal`] when the job changes the design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
}

/// How long a step may last.
pub struct Budget {
    limit: Limit,
}

enum Limit {
    /// Until the clock shows this time.
    Clock { now: fn() -> f64, until: f64 },
    /// This many more pieces of work.
    Pieces(Cell<u64>),
}

impl Budget {
    /// About `ms` milliseconds by the host's clock. Without a clock, a thousand pieces of work count
    /// as a millisecond.
    pub fn time(ms: f64, clock: Option<fn() -> f64>) -> Budget {
        match clock {
            Some(now) => Budget { limit: Limit::Clock { now, until: now() + ms.max(0.0) } },
            None => Budget::pieces((ms.max(0.0) * 1000.0) as u64),
        }
    }

    /// Exactly `n` pieces of work (at least one), for tests.
    pub fn pieces(n: u64) -> Budget {
        Budget { limit: Limit::Pieces(Cell::new(n)) }
    }

    /// Call after each piece of work: is it time to return? A piece should take well below a
    /// millisecond.
    pub fn spent(&self) -> bool {
        match &self.limit {
            Limit::Clock { now, until } => now() >= *until,
            Limit::Pieces(left) => {
                left.set(left.get().saturating_sub(1));
                left.get() == 0
            }
        }
    }
}

/// The example job: counts to a number. For tests of everything that runs jobs, and as a pattern.
pub struct Count {
    to: u64,
    at: u64,
}

impl Count {
    pub fn new(to: u64) -> Count {
        Count { to, at: 0 }
    }

    fn result(&self) -> Value {
        json!({ "counted": self.at })
    }
}

impl Job for Count {
    fn step(&mut self, budget: &Budget) -> Progress {
        while self.at < self.to {
            self.at += 1;
            if budget.spent() {
                break;
            }
        }
        let done = self.at >= self.to;
        Progress {
            done,
            progress: if done { 1.0 } else { self.at as f64 / self.to as f64 },
            message: format!("Counted to {} of {}", self.at, self.to),
            preview: Some(json!(self.at)),
            result: done.then(|| self.result()),
        }
    }

    fn cancel(&mut self, keep: bool) -> Option<Value> {
        keep.then(|| self.result())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(to: u64, pieces: u64) -> (usize, Value) {
        let mut job = Count::new(to);
        for steps in 1.. {
            let p = job.step(&Budget::pieces(pieces));
            assert!((0.0..=1.0).contains(&p.progress));
            assert_eq!(p.done, p.result.is_some());
            if p.done {
                return (steps, p.result.unwrap());
            }
        }
        unreachable!()
    }

    #[test]
    fn the_result_does_not_depend_on_the_size_of_the_steps() {
        assert_eq!(run(100, 7), (15, json!({ "counted": 100 })));
        assert_eq!(run(100, 1000), (1, json!({ "counted": 100 })));
        assert_eq!(run(3, 0), (3, json!({ "counted": 3 })), "an empty budget still gets something done");
        assert_eq!(run(0, 5), (1, json!({ "counted": 0 })));
    }

    #[test]
    fn a_time_budget_follows_the_clock_it_is_given() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NOW: AtomicU64 = AtomicU64::new(1000);
        let budget = Budget::time(3.0, Some(|| NOW.fetch_add(1, Ordering::Relaxed) as f64));
        assert_eq!((1..).find(|_| budget.spent()), Some(3));
        let without = Budget::time(0.002, None);
        assert_eq!((1..).find(|_| without.spent()), Some(2));
    }

    #[test]
    fn cancelling_keeps_the_result_only_when_asked() {
        let mut job = Count::new(10);
        job.step(&Budget::pieces(4));
        assert_eq!(job.cancel(true), Some(json!({ "counted": 4 })));
        assert_eq!(job.cancel(false), None);
    }
}
