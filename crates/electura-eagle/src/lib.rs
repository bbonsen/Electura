//! Autodesk Eagle files (XML format, Eagle 6 and later): schematics, boards and libraries.
//!
//! The files come from outside and are not trusted: see [`xml`] for the limits. What Eagle has and
//! Electura has not is kept in the project or named in the warnings, never dropped in silence.

mod board;
mod export;
mod library;
mod notes;
mod project;
mod rules;
mod schematic;
mod shape;
mod wiring;

pub use electura_core::xml;
pub use export::{export_library, export_project, Exported};
pub use project::{import_board, import_library, import_project, ImportResult, Kind, Library};
