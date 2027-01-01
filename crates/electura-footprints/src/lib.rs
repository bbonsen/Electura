//! Footprints for standard packages, generated from their dimensions.
//!
//! [`generate`] understands KiCad-style footprint names and builds the land pattern from the
//! parameters the name carries (`SOIC-8_3.9x4.9mm_P1.27mm`: 8 pins, body 3.9 x 4.9 mm, pitch
//! 1.27 mm), so whole package families work rather than a fixed list. Names that are not
//! recognised, or whose parameters do not describe a package this crate knows the lead frame
//! of, give `None`: a wrong footprint is worse than none.
//!
//! Conventions, the same as KiCad's so that pad coordinates compare directly:
//! * millimetres, x to the right, y down;
//! * surface-mount parts have their origin in the centre of the body, through-hole parts at
//!   pin 1;
//! * pin 1 is top left (SMD ICs: numbering runs counter-clockwise seen from above);
//! * pad numbers equal the pin numbers of the package.
//!
//! Each footprint has its pads, a `fab` body outline, a `silk` outline that stays clear of the
//! pads with a dot at pin 1, and a rectangular (or round) `courtyard`.

mod catalog;
mod conn;
mod conn_row;
mod draw;
mod ic;
mod module;
mod name;
mod parts;
mod smd;
mod tht;
pub mod wizard;

use electura_core::Footprint;
use serde::Serialize;

/// One entry of the footprint catalogue the footprint chooser lists.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    /// Footprint id, `Library:Name`, as accepted by [`generate`].
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    /// Number of distinct pad numbers (connections) of the footprint.
    pub pads: usize,
}

/// The package generators, tried in order; each recognises the names of its own family.
const GENERATORS: &[fn(&str) -> Option<draw::B>] = &[
    smd::chip,
    smd::two_pin,
    smd::fixed,
    smd::tantalum,
    smd::electrolytic,
    smd::resistor_array,
    ic::small_outline,
    ic::qfp,
    ic::qfn,
    ic::dfn,
    ic::dip,
    ic::smd_dip,
    ic::lga,
    tht::axial_resistor,
    tht::axial_diode,
    tht::radial_capacitor,
    tht::disc_capacitor,
    tht::led,
    tht::to_package,
    tht::pins,
    conn::pin_header,
    conn::pin_header_smd,
    conn::jst,
    conn::screw_terminal,
    conn::usb,
    conn_row::smd_row,
    conn_row::through_row,
    conn_row::box_header,
    parts::part,
    tht::film_capacitor,
    tht::resistor_sip,
    module::dip_switch,
    module::module,
    module::mounting_hole,
    module::test_point,
];

/// The footprint with this name (`Library:Name` or just `Name`), if it is a package this crate
/// can generate. The returned footprint's id is `name` as given.
pub fn generate(name: &str) -> Option<Footprint> {
    // The library nickname is not needed to identify a package: names are unique across the
    // libraries.
    let short = name.rsplit(':').next()?;
    if short.is_empty() || short.len() > 120 || !short.is_ascii() {
        return None;
    }
    let built = GENERATORS.iter().find_map(|g| g(short))?;
    Some(built.finish(name, short))
}

/// Number of distinct, non-empty pad numbers.
fn connections(fp: &Footprint) -> usize {
    let mut numbers: Vec<&str> = fp.pads.iter().map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers.len()
}

/// The packages offered in the footprint chooser.
pub fn catalog() -> Vec<CatalogEntry> {
    catalog::ids()
        .into_iter()
        .filter_map(|(category, id)| {
            let fp = generate(&id)?;
            Some(CatalogEntry { name: fp.name.clone(), description: fp.description.clone(), category: category.to_string(), pads: connections(&fp), id })
        })
        .collect()
}

/// Likely footprints for a component, best first, from its reference prefix (`R`, `C`, `U`...)
/// and the number of pads it needs.
pub fn suggest(prefix: &str, pads: usize) -> Vec<String> {
    catalog::suggest(prefix, pads)
}
