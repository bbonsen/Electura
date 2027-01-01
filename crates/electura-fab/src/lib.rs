//! Fabrication files: everything a board house needs to make and assemble a board.
//!
//! [`plot`] lays the board out as flashes, lines and areas; [`gerber`], [`drill`] and [`netlist`]
//! write them. [`preset`] says how a board house wants its files, [`set`] puts them together and
//! [`check`] says what to look at before they leave. [`ipc2581`] puts the same board, with its parts,
//! into a single file. [`read`] reads such files again, for the preview and for the tests; it shares no
//! code with the writers.
//!
//! The copper of zones is whatever [`electura_core::pour::pour`] returns.

pub use electura_core::base64;
pub mod check;
pub mod drill;
mod font;
pub mod gerber;
pub mod ipc2581;
pub mod netlist;
pub mod place;
pub mod plot;
pub mod preset;
pub mod read;
pub mod set;
pub mod zip;
