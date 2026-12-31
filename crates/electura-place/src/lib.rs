//! Automatic placement.
//!
//! Finds places for the components of a board so that connections are short, few of them cross,
//! decoupling capacitors stand at their supply pins and parts with many pads have room for their
//! tracks. Locked components are never moved; the others are arranged around them.
//!
//! ```text
//! problem   what moves, what stays, which pins are connected, what the rules ask for
//! decouple  which capacitor belongs to which supply pin
//! cluster   a first arrangement: what belongs together goes to the same part of the board
//! engine    the cost of an arrangement, and of a change to it
//! run       the search, as a job
//! report    numbers before and after, and the proposal
//! ```
//!
//! For a few components that have to make room, as when a route does not fit, use
//! [`Start::Current`] with [`Options::components`] and [`Options::within`]: what is not named stays,
//! and what is named goes no further than allowed. The place to keep free can be a keep-out for
//! components in the project that is passed.
//!
//! The result depends on the project and the options only. There is no clock here, no randomness
//! but that of the seed, and no function whose last digit differs between platforms.

mod area;
mod cluster;
mod decouple;
mod engine;
mod num;
mod problem;
mod report;
mod run;

use electura_core::netlist::netlist;
use electura_core::Project;
use serde::{Deserialize, Serialize};

pub use report::{Decoupling, Kept, Measures, Placed, Report};
pub use run::Placer;

/// Where the search begins.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Start {
    /// From nothing: where the components are now does not matter.
    #[default]
    Fresh,
    /// From where the components are now, which is improved.
    Current,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// References of the components to place; not given: all that may be moved.
    pub components: Option<Vec<String>>,
    pub start: Start,
    /// Another number, another result; the same number, the same result.
    pub seed: u64,
    /// How long to search; twice the effort takes twice as long.
    pub effort: f64,
    /// Room between components: 1 as the parts suggest, 0 as tight as the rules allow, up to 3.
    pub room: f64,
    /// How far a component may go from where it is, in millimetres. Implies [`Start::Current`].
    pub within: Option<f64>,
}

impl Default for Options {
    fn default() -> Options {
        Options { components: None, start: Start::Fresh, seed: 1, effort: 1.0, room: 1.0, within: None }
    }
}

/// Place components, from start to end.
pub fn place(project: &Project, options: &Options) -> Result<Placed, String> {
    Ok(Placer::new(project, options)?.finish())
}

/// Length, crossings and fit of the board as it is.
pub fn measure(project: &Project) -> Measures {
    report::measure(project, &netlist(project))
}

#[cfg(test)]
mod tests_support;
