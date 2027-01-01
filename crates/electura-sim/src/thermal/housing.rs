//! The housing of a part that lies on the board: a second way for its heat.
//!
//! The leads a chip sits on reach through the whole housing, so the housing is taken to be as warm as the
//! chip. It passes heat through its plastic and the gap beneath it to the board, through the plastic to the
//! other leads, and from its surface to the air. The board it covers gives nothing to the air. All of this is small
//! next to a large area of copper at the pads, and much where there is none.
//!
//! The numbers are those of common housings and materials, not fitted to a measured board.

use super::PadKind;
use electura_core::board::{PlacedPad, Shape};
use electura_core::solid::body;
use electura_core::{BoardComponent, BoardSide, Footprint};

/// Moulding compound with its filling of quartz, W/(m K): makers state 0.6 to 1.
pub(super) const PLASTIC: f64 = 0.8;
/// Air that stands still in a gap, W/(m K), at some 80 °C.
const STILL: f64 = 0.03;
/// Gap between housing and board in mm: 0 to 0.1 for SOT, 0.1 to 0.25 for SO, and the solder lifts it.
pub(super) const GAP: f64 = 0.1;
/// Plastic between the leads the chip sits on and the underside, as a part of the height.
const BENEATH: f64 = 0.4;
/// Of a large housing only so many mm around its middle are as warm as the chip.
const WARM: f64 = 10.0;
/// Higher than this, in mm, it is no flat part, and what its inside looks like is not known.
const FLAT: f64 = 5.0;

pub(super) struct Housing {
    /// What of it is warm, seen from above.
    pub shape: Shape,
    /// On the top side of the board.
    pub up: bool,
    /// Surface in mm² that gives heat to the air: the top. A flat part lies within the layer of warm air along
    /// the board, which is several millimetres thick, so its sides are not counted.
    pub surface: f64,
    /// Into the board beneath it, in W/(m² K).
    pub under: f64,
}

impl Housing {
    /// Of a part whose body is drawn in its footprint; `None` for what stands on pins or is not flat.
    pub fn of(comp: &BoardComponent, fp: &Footprint, height: Option<f64>) -> Option<Housing> {
        if fp.pads.iter().any(|p| p.kind != PadKind::Smd) {
            return None;
        }
        let (b, height) = body::drawn(fp, height)?;
        if height > FLAT {
            return None;
        }
        let middle = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let half = [(b[2] - b[0]).min(WARM) / 2.0, (b[3] - b[1]).min(WARM) / 2.0];
        let at = |x: f64, y: f64| {
            let p = comp.transform(middle[0] + x * half[0], middle[1] + y * half[1]);
            [p.0, p.1]
        };
        Some(Housing {
            shape: Shape { pts: vec![at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)], r: 0.0 },
            up: comp.side == BoardSide::Top,
            surface: 4.0 * half[0] * half[1],
            under: 1e3 / (GAP / STILL + BENEATH * height / PLASTIC),
        })
    }

    /// From the chip to a lead it does not sit on, in W/K. Such a lead ends a fraction of a millimetre beside
    /// those it sits on; from the edge of one strip to that of another, with plastic all around, about twice
    /// its width counts. Bond wires add less than a tenth.
    pub fn lead(pad: &PlacedPad) -> f64 {
        2.0 * PLASTIC * pad.w.min(pad.h) * 1e-3
    }
}
