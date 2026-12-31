//! Automatic routing.
//!
//! Connects what is still open on a board with tracks and vias that keep the design rules. What a
//! person drew and what is locked is never changed. The router's own earlier tracks (`auto`) may be
//! taken out and laid again, so that a board can be routed further after components were moved.
//!
//! ```text
//! space    the grid
//! ground   nets, pads, what stays, and which net may pass at which place
//! wires    the tracks and vias that may change, and what hangs together
//! access   how a track leaves a pad
//! search   the way from one piece of copper to another
//! run      the order of things, as a job
//! report   the result as a proposal, and what stayed open and why
//! ```
//!
//! For use together with a placer: [`route`] tells in [`Report::open`] which connections it could not
//! make and what is in the way, each thing with its key (`c:U3` is a component that could move).
//! After a move, route again with the result: only what no longer fits is laid anew.
//!
//! The result depends on the project and the options only, not on the size of the steps.

mod access;
mod ground;
mod report;
mod run;
mod search;
mod space;
mod wires;

use electura_core::Project;
use serde::{Deserialize, Serialize};

pub use report::{Blocker, Left, Report, Routed};
pub use run::Router;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// Names of the nets to route.
    pub nets: Option<Vec<String>>,
    /// References of the components whose connections to route. Neither nets nor components:
    /// everything that is open.
    pub components: Option<Vec<String>>,
    /// Take out the router's own earlier tracks of these nets first, instead of adding to them.
    pub redo: bool,
    /// How long to try when it gets difficult.
    pub effort: f64,
}

impl Default for Options {
    fn default() -> Options {
        Options { nets: None, components: None, redo: false, effort: 1.0 }
    }
}

/// Route from start to end.
pub fn route(project: &Project, options: &Options) -> Result<Routed, String> {
    Ok(Router::new(project, options)?.finish())
}
