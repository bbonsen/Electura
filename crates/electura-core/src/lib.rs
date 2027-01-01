//! Electura core: the data model and everything that can be computed from it without a GUI.
//!
//! The desktop app, the web UI (through WebAssembly), the CLI and the assistant all use this
//! crate, most of them through the JSON command surface of `electura-api`.

pub mod annotate;
pub mod base64;
pub mod board;
pub mod bom;
pub mod bus;
pub mod clip;
pub mod config;
pub mod connectivity;
pub mod cooptimise;
pub mod diff;
pub mod drawing;
pub mod drc;
pub mod edit;
pub mod erc;
pub mod export;
pub mod find;
pub mod geom;
pub mod inflate;
pub mod job;
pub mod lengths;
pub mod libcheck;
pub mod model;
pub mod netlist;
pub mod picture;
pub mod pour;
pub mod proposal;
pub mod renumber;
pub mod safety;
pub mod sexpr;
pub mod shape;
pub mod simulation;
pub mod solid;
pub mod teardrop;
pub mod trace;
pub mod xml;

pub use model::*;
