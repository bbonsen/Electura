//! Boards and their footprints.

mod boxes;
pub(crate) mod footprint;
mod import;
mod path;
pub(crate) mod raw;
mod rules;

pub(crate) use boxes::schematic;
pub(crate) use import::{footprint_id, import, known};
pub(crate) use raw::Pcb;
