//! KiCad interoperability for Electura.
//!
//! * [`symbols`] — `.kicad_sym` symbol libraries ⇄ [`electura_core::Symbol`].
//! * [`schematic`] — `.kicad_sch` schematics (with their sub-sheets) ⇄ [`electura_core::Project`].
//! * [`footprint`] — `.kicad_mod` footprints ⇄ [`electura_core::Footprint`].
//! * [`board`] — `.kicad_pcb` boards ⇄ the [`electura_core::Board`] of a project.
//! * [`netlist`] — reading the netlists KiCad exports, for comparing connectivity.
//!
//! The library never touches the file system: callers pass file contents as text, which keeps
//! the crate usable from WebAssembly.

pub mod board;
pub mod footprint;
pub mod netlist;
pub mod schematic;
pub mod symbols;
mod text;
mod util;

pub use board::{export_board, import_board};
pub use footprint::{export_footprint, import_footprint};
pub use schematic::{export_schematic, import_schematic, ImportResult};
pub use symbols::{convert_symbol, convert_symbols, export_symbol_lib, import_symbol_lib};
