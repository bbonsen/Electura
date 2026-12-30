//! Small boards built in code, shared by the board tests.
#![allow(dead_code)]

use electura_core::board::BoardIssue;
use electura_core::drc::{check, DrcReport};
use electura_core::*;

pub fn smd(number: &str, x: f64, y: f64, w: f64, h: f64) -> Pad {
    Pad { number: number.into(), shape: PadShape::Rect, kind: PadKind::Smd, x, y, w, h, ..Default::default() }
}

pub fn through(number: &str, x: f64, y: f64, diameter: f64, drill: f64) -> Pad {
    Pad { number: number.into(), shape: PadShape::Round, kind: PadKind::Through, x, y, w: diameter, h: diameter, drill: Some(drill), ..Default::default() }
}

/// A project with a schematic and a board that grow together.
///
/// The board is 100 x 80 mm with the default rules and two copper layers. Footprints at hand:
///
/// * `R`: two SMD pads of 0.8 x 0.9 mm, 1.6 mm apart (centres at x = -0.8 and +0.8).
/// * `TH`: two round through-hole pads of 1.6 mm with a 0.8 mm drill, 5.08 mm apart.
pub struct Design {
    pub project: Project,
    parts: usize,
    ids: usize,
}

impl Design {
    pub fn new() -> Design {
        let mut project = Project::new("Board test");
        project.board = Some(Board { outline: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 80.0], [0.0, 80.0]], ..Default::default() });
        let mut d = Design { project, parts: 0, ids: 0 };
        d.footprint("R", vec![smd("1", -0.8, 0.0, 0.8, 0.9), smd("2", 0.8, 0.0, 0.8, 0.9)]);
        d.footprint("TH", vec![through("1", -2.54, 0.0, 1.6, 0.8), through("2", 2.54, 0.0, 1.6, 0.8)]);
        d
    }

    pub fn board(&mut self) -> &mut Board {
        self.project.board.as_mut().expect("the design has a board")
    }

    pub fn footprint(&mut self, name: &str, pads: Vec<Pad>) {
        self.project.footprints.insert(name.into(), Footprint { id: name.into(), name: name.into(), pads, ..Default::default() });
    }

    /// Add a component to the schematic only: `pins` are `(pin number, net)`; an empty net
    /// leaves the pin unconnected.
    pub fn part(&mut self, reference: &str, footprint: &str, pins: &[(&str, &str)]) {
        let symbol = format!("t:{reference}");
        let sym = Symbol {
            id: symbol.clone(),
            name: reference.into(),
            prefix: "X".into(),
            units: 1,
            pins: pins
                .iter()
                .enumerate()
                .map(|(i, (number, _))| Pin { number: number.to_string(), x: 20.0 * i as f64, y: 0.0, length: 10.0, ..Default::default() })
                .collect(),
            ..Default::default()
        };
        self.project.symbols.insert(symbol.clone(), sym);
        let y = 100.0 * self.parts as f64;
        self.parts += 1;
        let sheet = &mut self.project.sheets[0];
        let mut part = Part { id: format!("p-{reference}"), symbol, reference: reference.into(), x: 0.0, y, unit: 1, ..Default::default() };
        if !footprint.is_empty() {
            part.props.insert("footprint".into(), footprint.into());
        }
        sheet.parts.push(part);
        for (i, (number, net)) in pins.iter().enumerate() {
            if !net.is_empty() {
                sheet.labels.push(Label {
                    id: format!("l-{reference}-{number}"),
                    text: net.to_string(),
                    x: 20.0 * i as f64,
                    y,
                    kind: LabelKind::Global,
                    ..Default::default()
                });
            }
        }
    }

    /// Put a component on the board only. The result can be turned or flipped.
    pub fn place(&mut self, reference: &str, footprint: &str, x: f64, y: f64) -> &mut BoardComponent {
        let board = self.board();
        board.components.push(BoardComponent { reference: reference.into(), footprint: footprint.into(), x, y, ..Default::default() });
        board.components.last_mut().expect("just pushed")
    }

    /// A component in the schematic and on the board.
    pub fn add(&mut self, reference: &str, footprint: &str, x: f64, y: f64, pins: &[(&str, &str)]) -> &mut BoardComponent {
        self.part(reference, footprint, pins);
        self.place(reference, footprint, x, y)
    }

    fn id(&mut self, prefix: &str) -> String {
        self.ids += 1;
        format!("{prefix}{}", self.ids)
    }

    pub fn track(&mut self, net: &str, layer: usize, width: f64, pts: &[[f64; 2]]) -> String {
        let id = self.id("t");
        self.board().tracks.push(Track { id: id.clone(), net: net.into(), layer, width, pts: pts.to_vec(), ..Default::default() });
        id
    }

    /// A 0.6 mm via with a 0.3 mm drill from the top to the bottom layer.
    pub fn via(&mut self, net: &str, x: f64, y: f64) -> String {
        let id = self.id("v");
        self.board().vias.push(Via { id: id.clone(), net: net.into(), x, y, diameter: 0.6, drill: 0.3, from: 0, to: 1, ..Default::default() });
        id
    }

    pub fn zone(&mut self, net: &str, layer: usize, outline: &[[f64; 2]]) -> String {
        let id = self.id("z");
        self.board().zones.push(Zone { id: id.clone(), net: net.into(), layer, outline: outline.to_vec(), ..Default::default() });
        id
    }

    pub fn drc(&self) -> DrcReport {
        check(&self.project)
    }
}

/// Two resistors in a row, fully routed, nothing wrong: `IN - R1 - MID - R2 - OUT`.
/// R1 is at (20, 20), R2 at (30, 20); the track on MID runs from R1 pad 2 to R2 pad 1.
pub fn clean() -> Design {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 20.0, &[("1", "IN"), ("2", "MID")]);
    d.add("R2", "R", 30.0, 20.0, &[("1", "MID"), ("2", "OUT")]);
    d.track("MID", 0, 0.25, &[[20.8, 20.0], [29.2, 20.0]]);
    d
}

pub fn codes(report: &DrcReport) -> Vec<&str> {
    report.issues.iter().map(|i| i.code.as_str()).collect()
}

pub fn of<'a>(report: &'a DrcReport, code: &str) -> Vec<&'a BoardIssue> {
    report.issues.iter().filter(|i| i.code == code).collect()
}

/// The one finding with this code; fails when there is none or more than one.
pub fn one<'a>(report: &'a DrcReport, code: &str) -> &'a BoardIssue {
    let found = of(report, code);
    assert_eq!(found.len(), 1, "expected one '{code}' in {:#?}", report.issues);
    found[0]
}

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}
