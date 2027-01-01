//! KiCad schematics (`.kicad_sch`, KiCad 6 and newer) ⇄ Electura [`Project`]s.
//!
//! ## Orientation
//!
//! KiCad places a symbol point `(x, y)` (library coordinates, y up) at
//!
//! ```text
//! sheet = position + Mirror( RotateCCW(angle)( x, -y ) )
//! ```
//!
//! where the rotation is counter-clockwise as seen on screen and the mirror is applied *after*
//! the rotation, in sheet axes: `(mirror y)` negates x (flips left ↔ right), `(mirror x)` negates
//! y (flips top ↔ bottom). (Verified against the netlists `kicad-cli` computes.)
//!
//! Electura mirrors first (negates x in symbol coordinates) and then rotates clockwise, so
//!
//! | KiCad                 | Electura                         |
//! |-----------------------|----------------------------------|
//! | `angle a`             | `rot = (360 − a) mod 360`        |
//! | `angle a`, `mirror y` | `rot = a`, `mirror`              |
//! | `angle a`, `mirror x` | `rot = (a + 180) mod 360`, `mirror` |
//!
//! and back: no mirror → `angle = (360 − rot) mod 360`; mirror → `angle = rot` with `(mirror y)`.
//!
//! ## Connectivity differences
//!
//! KiCad connects wires at shared end points and at junction dots. Electura has no junction
//! object: a wire end that lies on another wire connects. The importer therefore splits wires at
//! junctions, and the exporter writes a junction wherever Electura connects something to the
//! middle of a wire.

mod drawing;
mod export;
mod flag;
mod import;

use electura_core::Wire;

pub(crate) use export::{file_safe, other_fields};
pub use export::export_schematic;
pub use import::{import_schematic, ImportResult};

/// File format version written by the exporter: KiCad 8.0, which KiCad 8, 9 and 10 all open.
pub(crate) const SCHEMATIC_VERSION: &str = "20231120";

/// Two points closer than this (schematic units) are the same point.
pub(crate) const EPS: f64 = 0.02;

/// True when the point lies on the wire but not at one of its ends.
pub(crate) fn strictly_inside(x: f64, y: f64, w: &Wire) -> bool {
    let (dx, dy) = (w.x2 - w.x1, w.y2 - w.y1);
    let len = dx.hypot(dy);
    if len < EPS {
        return false;
    }
    let along = ((x - w.x1) * dx + (y - w.y1) * dy) / len;
    let across = ((x - w.x1) * dy - (y - w.y1) * dx) / len;
    across.abs() < EPS && along > EPS && along < len - EPS
}

/// KiCad symbol orientation → Electura `(rot, mirror)`. See the module documentation.
pub(crate) fn orientation_from_kicad(angle: i32, mirror_x: bool, mirror_y: bool) -> (i32, bool) {
    let a = angle.rem_euclid(360);
    match (mirror_x, mirror_y) {
        (false, false) => ((360 - a) % 360, false),
        (false, true) => (a, true),
        (true, false) => ((a + 180) % 360, true),
        // Both mirrors together are a half turn.
        (true, true) => ((540 - a) % 360, false),
    }
}

/// Electura `(rot, mirror)` → KiCad `(angle, mirror axis)`.
pub(crate) fn orientation_to_kicad(rot: i32, mirror: bool) -> (i32, Option<&'static str>) {
    let r = rot.rem_euclid(360) / 90 * 90;
    if mirror {
        (r, Some("y"))
    } else {
        ((360 - r) % 360, None)
    }
}

/// Rotation of a label, block pin or text: KiCad angles are counter-clockwise, Electura's
/// clockwise.
pub(crate) fn flip_rotation(angle: i32) -> i32 {
    (360 - angle.rem_euclid(360)) % 360
}

#[cfg(test)]
mod tests {
    use super::*;
    use electura_core::Part;

    /// KiCad's placement of a library point (y up), as documented above.
    fn kicad_place(x: f64, y: f64, angle: i32, mirror_x: bool, mirror_y: bool) -> (f64, f64) {
        let (sx, sy) = (x, -y);
        let (mut rx, mut ry) = match angle {
            90 => (sy, -sx),
            180 => (-sx, -sy),
            270 => (-sy, sx),
            _ => (sx, sy),
        };
        if mirror_y {
            rx = -rx;
        }
        if mirror_x {
            ry = -ry;
        }
        (rx, ry)
    }

    #[test]
    fn orientation_mapping_matches_kicad_for_every_combination() {
        // Asymmetric probe points in KiCad library coordinates.
        let probes = [(-5.0, 0.0), (2.0, 5.0), (3.0, -4.0)];
        for angle in [0, 90, 180, 270] {
            for (mx, my) in [(false, false), (true, false), (false, true), (true, true)] {
                let (rot, mirror) = orientation_from_kicad(angle, mx, my);
                let part = Part { rot, mirror, ..Default::default() };
                for (x, y) in probes {
                    // Electura symbol coordinates are the library coordinates with y flipped.
                    assert_eq!(part.transform(x, -y), kicad_place(x, y, angle, mx, my), "angle {angle} mirror x={mx} y={my}");
                }
                // And back again: the exported orientation places the points identically.
                let (angle2, axis) = orientation_to_kicad(rot, mirror);
                for (x, y) in probes {
                    assert_eq!(
                        kicad_place(x, y, angle2, axis == Some("x"), axis == Some("y")),
                        kicad_place(x, y, angle, mx, my),
                        "round trip of angle {angle} mirror x={mx} y={my}"
                    );
                }
            }
        }
    }

    #[test]
    fn label_rotation_flips_direction() {
        assert_eq!(flip_rotation(0), 0);
        assert_eq!(flip_rotation(90), 270);
        assert_eq!(flip_rotation(180), 180);
        assert_eq!(flip_rotation(270), 90);
    }
}
