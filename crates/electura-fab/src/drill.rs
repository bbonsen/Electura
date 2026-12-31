//! Writes holes as Excellon 2, or as the strict subset of it that Ucamco publishes as XNC.
//!
//! Metric with a decimal point in every number, so that no reader has to guess about zeros. Sizes
//! are those of the finished hole.

use std::fmt::Write;

use crate::gerber::{num, Header};
use crate::plot::Hole;
use crate::preset::DrillFormat;

/// The holes of one file: plated through the same layers, or not plated.
#[derive(Clone, Debug, PartialEq)]
pub struct DrillFile {
    pub plated: bool,
    /// Copper layers the holes go through, counted from 1.
    pub span: [usize; 2],
    pub holes: Vec<Hole>,
}

impl DrillFile {
    pub fn function(&self, layers: usize) -> String {
        let [from, to] = self.span;
        if !self.plated {
            return format!("NonPlated,{from},{to},NPTH");
        }
        let kind = match (from == 1, to == layers) {
            (true, true) => "PTH",
            (false, false) => "Buried",
            _ => "Blind",
        };
        format!("Plated,{from},{to},{kind}")
    }

    /// Whether the holes go through the whole board.
    pub fn through(&self, layers: usize) -> bool {
        self.span == [1, layers]
    }
}

/// Sort the holes into files: plated ones by the layers they connect, then the unplated ones.
pub fn files(holes: &[Hole]) -> Vec<DrillFile> {
    let mut out: Vec<DrillFile> = Vec::new();
    for hole in holes {
        let span = [hole.from + 1, hole.to + 1];
        match out.iter_mut().find(|f| f.plated == hole.plated && f.span == span) {
            Some(f) => f.holes.push(hole.clone()),
            None => out.push(DrillFile { plated: hole.plated, span, holes: vec![hole.clone()] }),
        }
    }
    out.sort_by_key(|f| (!f.plated, f.span[0], std::cmp::Reverse(f.span[1])));
    out
}

pub fn write(file: &DrillFile, header: &Header, format: DrillFormat) -> String {
    let xnc = format == DrillFormat::Xnc;
    let mut out = String::from("M48\n");
    for a in header.file_attributes(&file.function(header.layers), None) {
        writeln!(out, "; #@! {a}").unwrap();
    }
    out += if xnc { "METRIC\n" } else { "; FORMAT={-:-/ absolute / metric / decimal}\nFMAT,2\nMETRIC\n" };

    // One tool per size and purpose, the small ones first.
    let key = |h: &Hole| ((h.d * 1000.0).round() as i64, !h.via);
    let mut tools: Vec<_> = file.holes.iter().map(key).collect();
    tools.sort_unstable();
    tools.dedup();
    for (i, (d, component)) in tools.iter().enumerate() {
        let purpose = match (component, file.plated) {
            (false, _) => "ViaDrill",
            (true, true) => "ComponentDrill",
            (true, false) => "MechanicalDrill",
        };
        let plated = if file.plated { "Plated,PTH" } else { "NonPlated,NPTH" };
        writeln!(out, "; #@! TA.AperFunction,{plated},{purpose}\nT{}C{:.3}", i + 1, *d as f64 / 1000.0).unwrap();
    }
    out += if xnc { "%\nG05\n" } else { "%\nG90\nG05\n" };
    let point = |p: [f64; 2]| {
        let [x, y] = header.at(p).map(|v| (v * 1e4).round() / 1e4);
        let dot = |v: f64| if v.fract() == 0.0 { format!("{}.0", num(v)) } else { num(v) };
        format!("X{}Y{}", dot(x), dot(y))
    };
    for (i, tool) in tools.iter().enumerate() {
        writeln!(out, "T{}", i + 1).unwrap();
        for hole in file.holes.iter().filter(|h| key(h) == *tool) {
            match hole.slot {
                None => writeln!(out, "{}", point(hole.at)).unwrap(),
                Some([a, b]) if xnc => writeln!(out, "G00{}\nM15\nG01{}\nM16\nG05", point(a), point(b)).unwrap(),
                Some([a, b]) => writeln!(out, "{}G85{}\nG05", point(a), point(b)).unwrap(),
            }
        }
    }
    out + "M30\n"
}
