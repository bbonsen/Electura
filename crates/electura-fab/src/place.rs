//! Where each part goes, for the machine that places them.
//!
//! Millimetres, y up, from the same zero as the Gerber files. Rotation is counter-clockwise from
//! the way the part lies in its footprint, seen from the side the part is on.

use electura_core::bom::{csv, footprint_name, BomRow};
use electura_core::geom::points_box;
use electura_core::netlist::{natural_cmp, Component, Netlist};
use electura_core::{BoardComponent, BoardSide, Footprint, PadKind, Project};

use crate::gerber::Header;
use crate::preset::Placement;

/// How the pins of a part are soldered, in the words board houses use.
pub fn mounting(fp: &Footprint) -> &'static str {
    let has = |kind| fp.pads.iter().any(|p| p.kind == kind);
    match (has(PadKind::Smd), has(PadKind::Through)) {
        (true, true) => "Hybrid",
        (false, true) => "Thru-hole",
        _ => "SMD",
    }
}

/// The point a part is picked up at. That is the origin of its footprint, which lies in the middle of
/// the body of surface-mount parts; where it does not (pin 1 of a header), the middle of the pads.
pub(crate) fn middle(comp: &BoardComponent, fp: &Footprint) -> [f64; 2] {
    let pads: Vec<[f64; 2]> = fp.pads.iter().filter(|p| p.kind != PadKind::Npth).flat_map(|p| [[p.extent()[0], p.extent()[1]], [p.extent()[2], p.extent()[3]]]).collect();
    let b = points_box(&pads);
    let origin_inside = b[0] < 0.0 && b[1] < 0.0 && b[2] > 0.0 && b[3] > 0.0;
    let (x, y) = if b[0].is_finite() && (mounting(fp) == "Thru-hole" || !origin_inside) { ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0) } else { (0.0, 0.0) };
    comp.transform(x, y).into()
}

/// One line of the placement file.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub at: [f64; 2],
    pub rotation: f64,
    pub side: BoardSide,
    pub mounting: &'static str,
}

/// Every part that is fitted and on the board, by reference.
pub fn rows(project: &Project, netlist: &Netlist, header: &Header) -> Vec<Row> {
    let fitted = |c: &BoardComponent| netlist.components.iter().find(|n| n.reference == c.reference && !n.dnp && !n.reference.starts_with('#'));
    let row = |c: &BoardComponent| {
        let part: &Component = fitted(c)?;
        let fp = project.footprints.get(&c.footprint)?;
        // Clockwise from the top is counter-clockwise from below.
        let ccw = if c.side == BoardSide::Bottom { c.rot } else { -c.rot };
        Some(Row {
            reference: c.reference.clone(),
            value: part.value.clone(),
            footprint: footprint_name(&c.footprint).to_string(),
            at: header.at(middle(c, fp)),
            rotation: ((ccw.rem_euclid(360.0) * 1000.0).round() / 1000.0) % 360.0 + 0.0, // no -0
            side: c.side,
            mounting: mounting(fp),
        })
    };
    let mut out: Vec<Row> = project.board.iter().flat_map(|b| &b.components).filter(|c| !c.free).filter_map(row).collect();
    out.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));
    out
}

pub fn write(rows: &[&Row], format: &Placement) -> String {
    let title = format.columns.iter().map(|c| c.0.clone()).collect();
    // Adding 0 makes 0 of -0.
    let place = |v: f64| format!("{:.4}", (v * 10_000.0).round() / 10_000.0 + 0.0);
    let cell = |r: &Row, field: &str| match field {
        "ref" => r.reference.clone(),
        "value" => r.value.clone(),
        "footprint" => r.footprint.clone(),
        "x" => place(r.at[0]),
        "y" => place(r.at[1]),
        "rotation" => r.rotation.to_string(),
        "side" => format.sides[r.side as usize].clone(),
        _ => String::new(),
    };
    csv(std::iter::once(title).chain(rows.iter().map(|r| format.columns.iter().map(|(_, f)| cell(r, f)).collect())))
}

/// How the parts of a row of the bill of materials are soldered.
pub fn mounting_of(row: &BomRow, project: &Project) -> String {
    project.footprints.get(&row.footprint).map_or(String::new(), |fp| mounting(fp).to_string())
}
