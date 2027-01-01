//! Simulation of the circuit, like SPICE: where it settles, how it changes with a value, what its
//! signals do over time, and how it answers to frequencies.
//!
//! ## From the schematic to a result
//!
//! 1. [`plan`] turns the netlist of a configuration into a circuit in the language of SPICE. Every
//!    part is recognised ([`kinds`]) and becomes exact, typical (`builtin`), a maker's model from a file
//!    ([`models`]), or is named as left out. The user's sources and probes come from
//!    [`electura_core::simulation`].
//! 2. [`deck`] reads that text, and the text of makers in it. It is not trusted, so it has limits.
//! 3. [`circuit`] puts circuits within circuits in their place and makes a `device` of every element.
//! 4. [`solve`] finds the voltages, with the sparse equations of [`matrix`].
//! 5. [`run`] is the job around it and makes the result.
//!
//! The text of step 1 is also what is exported, so another simulator gets the circuit that was
//! calculated here. The tests have ngspice calculate the same and compare.
//!
//! Volts, amperes, ohms, hertz, seconds, watts and °C.

pub mod circuit;
pub mod deck;
pub mod builtin;
mod device;
mod dual;
pub mod expr;
pub mod kinds;
pub mod matrix;
pub mod models;
pub mod plan;
pub mod run;
pub mod solve;
pub mod value;

pub use circuit::Circuit;
pub use plan::{Finding, PartPlan, Supply};
pub use run::{csv, Run};
