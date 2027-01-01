//! KiCad boards (`.kicad_pcb`) ⇄ the [`electura_core::Board`] of a project.
//!
//! Both programs use millimetres with x to the right and y down, seen from the top side, so
//! positions carry over unchanged. What differs:
//!
//! | | Electura | KiCad |
//! |---|---|---|
//! | Angles | clockwise on screen | counter-clockwise |
//! | Component on the top side, turned `r` | `rot = r` | `(at x y -r)` |
//! | Component on the bottom side, turned `r` | mirrored left to right (x negated), then turned `r` | stored flipped top to bottom (y negated), `(at x y 180-r)` |
//! | Pad at `(x, y)` turned `a` in the footprint, top | as in the library | `(at x y -a-r)`: the angle includes the footprint's |
//! | The same pad, component on the bottom | as in the library | `(at x -y a+180-r)`, on `B.Cu` |
//! | Footprint drawings, component on the bottom | as in the library | y negated, on the `B.` layer |
//! | Copper layers | index, 0 = top, last = bottom | `F.Cu`, `In1.Cu` …, `B.Cu` |
//! | Nets | by name, owned by the schematic | a name on every pad, track, via and zone |
//!
//! Mirroring x and then turning by `r` is the same as mirroring y and then turning by `r + 180`,
//! which is where the `180 - r` comes from; KiCad's own flip mirrors y. A pad's shape is the
//! same after half a turn, so its angle only matters modulo 180°.
//!
//! The table was checked against KiCad itself (`tests/kicad_board.rs`): the pads of an exported
//! board are where [`electura_core::board::placed_pads`] puts them, in the same shape, according
//! to KiCad's design rule check and its Gerber output, and footprints that KiCad flips and turns
//! come back at the side and rotation the table gives.

mod drawings;
pub(crate) mod export;
mod import;
mod teardrops;

pub use export::export_board;
pub use import::import_board;
pub(crate) use import::RULES_KEPT;

/// Round to a nanometre (KiCad's resolution) and normalise `-0.0`.
pub(crate) fn r6(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// KiCad's name of copper layer `index` of a board with `count` copper layers.
pub(crate) fn copper_layer_name(index: usize, count: usize) -> String {
    if index == 0 {
        "F.Cu".to_string()
    } else if index + 1 >= count {
        "B.Cu".to_string()
    } else {
        format!("In{index}.Cu")
    }
}

/// The name Electura gives copper layer `index` of `count` when it has no name of its own. A
/// layer with this name is exported without a display name, so that KiCad shows (and names its
/// Gerber files after) `F.Cu`, `In1.Cu` and `B.Cu` as its users expect.
pub(crate) fn default_layer_name(index: usize, count: usize) -> String {
    if index == 0 {
        "Top".to_string()
    } else if index + 1 >= count {
        "Bottom".to_string()
    } else {
        format!("Inner {index}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_names() {
        assert_eq!(copper_layer_name(0, 2), "F.Cu");
        assert_eq!(copper_layer_name(1, 2), "B.Cu");
        assert_eq!(copper_layer_name(1, 4), "In1.Cu");
        assert_eq!(copper_layer_name(2, 4), "In2.Cu");
        assert_eq!(copper_layer_name(3, 4), "B.Cu");
        assert_eq!(copper_layer_name(0, 1), "F.Cu");
    }
}
