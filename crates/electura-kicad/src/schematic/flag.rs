//! The flag that marks a net as supplied ⇄ KiCad's `power:PWR_FLAG`.
//!
//! The two mean the same and connect at the same point, so on its way out Electura's flag takes
//! KiCad's name. It keeps its own drawing, because none of KiCad's library is in this repository;
//! *Update Symbols from Library* in KiCad gives it KiCad's. KiCad's own flag stays as it is on its way
//! in: the electrical check knows it by what it is (see [`marks_supply`]).

use electura_core::netlist::marks_supply;
use electura_core::Project;
use electura_library::supplied_flag;
use std::borrow::Cow;

const KICAD: &str = "kicad:power:PWR_FLAG";
const KICAD_NAME: &str = "PWR_FLAG";

/// The project with KiCad's flag in the place of Electura's.
pub(super) fn to_kicad(project: &Project) -> Cow<'_, Project> {
    let ours = supplied_flag();
    if !project.symbols.contains_key(&ours.id) {
        return Cow::Borrowed(project);
    }
    let mut p = project.clone();
    rename(&mut p, &ours.id, KICAD, &ours.name, KICAD_NAME);
    Cow::Owned(p)
}

/// Give a flag that came from Electura its own name back.
pub(super) fn from_kicad(project: &mut Project) {
    let ours = supplied_flag();
    if project.symbols.get(KICAD).is_some_and(|s| marks_supply(s) && s.graphics == ours.graphics) {
        rename(project, KICAD, &ours.id, KICAD_NAME, &ours.name);
        project.symbols.insert(ours.id.clone(), ours);
    }
}

/// Move the symbol `from` and the parts that use it to `to`. A symbol that is there already stays.
fn rename(p: &mut Project, from: &str, to: &str, old_name: &str, new_name: &str) {
    if let Some(mut sym) = p.symbols.remove(from) {
        sym.id = to.to_string();
        sym.name = new_name.to_string();
        sym.props.insert("value".into(), new_name.to_string());
        p.symbols.entry(to.to_string()).or_insert(sym);
    }
    for part in p.sheets.iter_mut().flat_map(|s| &mut s.parts).filter(|part| part.symbol == from) {
        part.symbol = to.to_string();
        if part.value == old_name {
            part.value = new_name.to_string();
        }
    }
}
