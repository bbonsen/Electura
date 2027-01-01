//! Built-in component library for Electura.
//!
//! [`builtin`] returns every built-in schematic symbol; [`box_symbol`] generates a rectangular
//! IC symbol from a pin table and is also what the application's "New component" dialog uses.
//!
//! ## Conventions
//!
//! * Symbol ids are `builtin:<Name>`.
//! * Coordinates are schematic units (1 unit = 10 mil), y down. Every pin connection point lies on
//!   the 10-unit grid and symbols are centred on the origin.
//! * Pin numbers are footprint pad numbers. Generic parts follow the numbering of the KiCad
//!   `Device`/`Connector` libraries so that the same footprints fit; real parts follow their
//!   datasheets (cross-checked against the KiCad libraries by the ignored test
//!   `tests/kicad_crosscheck.rs`).
//! * A leading `~` in a pin name marks an active-low signal.

// Symbol lists read best as one push per symbol.
#![allow(clippy::vec_init_then_push)]

mod builder;
mod connectors;
mod discretes;
mod electromech;
mod ics_analog;
mod ics_bus;
mod ics_drivers;
mod ics_interface;
mod ics_logic;
mod ics_logic_more;
mod ics_mcu;
mod ics_memory;
mod ics_mixed;
mod ics_ports;
mod ics_regulators;
mod ics_power;
mod ics_sensing;
mod ics_sensors;
mod ics_supply;
mod modules;
mod passives;
mod power_symbols;

pub use power_symbols::supplied_flag;
pub use builder::{box_symbol, BoxPin, BoxSpec, BOX_PIN_LENGTH};
use electura_core::Symbol;

/// All built-in symbols. Ids are `builtin:<Name>` and unique; the order is deterministic
/// (grouped by kind, most basic parts first).
pub fn builtin() -> Vec<Symbol> {
    let mut v = Vec::new();
    v.extend(passives::symbols());
    v.extend(discretes::symbols());
    v.extend(power_symbols::symbols());
    v.extend(connectors::symbols());
    v.extend(electromech::symbols());
    v.extend(ics_analog::symbols());
    v.extend(ics_mixed::symbols());
    v.extend(ics_power::symbols());
    v.extend(ics_regulators::symbols());
    v.extend(ics_supply::symbols());
    v.extend(ics_drivers::symbols());
    v.extend(ics_logic::symbols());
    v.extend(ics_logic_more::symbols());
    v.extend(ics_mcu::symbols());
    v.extend(ics_ports::symbols());
    v.extend(ics_interface::symbols());
    v.extend(ics_bus::symbols());
    v.extend(ics_memory::symbols());
    v.extend(ics_sensors::symbols());
    v.extend(ics_sensing::symbols());
    v.extend(modules::symbols());
    v
}
