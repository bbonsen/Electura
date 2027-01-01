//! Small boards built in code, shared by the tests.
#![allow(dead_code)]

use electura_core::*;
use electura_sim::{analyse, Analysis, Options};

pub struct Bench {
    pub project: Project,
    ids: usize,
}

pub fn smd(number: &str, x: f64, y: f64, w: f64, h: f64) -> Pad {
    Pad { number: number.into(), shape: PadShape::Rect, kind: PadKind::Smd, x, y, w, h, ..Default::default() }
}

pub fn through(number: &str, x: f64, y: f64, diameter: f64, drill: f64) -> Pad {
    Pad { number: number.into(), shape: PadShape::Round, kind: PadKind::Through, x, y, w: diameter, h: diameter, drill: Some(drill), ..Default::default() }
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

impl Bench {
    /// Draw the body of a part into its footprint: middle and size seen from above, and a name that tells its height.
    pub fn body(&mut self, reference: &str, name: &str, [x, y]: [f64; 2], [w, h]: [f64; 2]) {
        let fp = self.project.footprints.get_mut(&format!("t:{reference}")).unwrap();
        fp.name = name.into();
        fp.graphics.push(FootprintGraphic::new("fab", Graphic::Rect { unit: 0, x: x - w / 2.0, y: y - h / 2.0, w, h, fill: Fill::default() }));
    }

    pub fn new(w: f64, h: f64) -> Bench {
        let mut project = Project::new("Bench");
        let rules = DesignRules { edge_clearance: 0.0, ..Default::default() };
        project.board = Some(Board { outline: rect(0.0, 0.0, w, h), rules, ..Default::default() });
        Bench { project, ids: 0 }
    }

    pub fn board(&mut self) -> &mut Board {
        self.project.board.as_mut().unwrap()
    }

    fn id(&mut self, prefix: &str) -> String {
        self.ids += 1;
        format!("{prefix}{}", self.ids)
    }

    /// A part with a footprint of its own: `pins` are (pad, net, type); `props` its properties.
    pub fn part(&mut self, reference: &str, at: [f64; 2], pads: Vec<Pad>, pins: &[(&str, &str, PinType)], props: &[(&str, &str)]) -> &mut Part {
        let name = format!("t:{reference}");
        self.project.footprints.insert(name.clone(), Footprint { id: name.clone(), name: name.clone(), pads, ..Default::default() });
        let pin = |(i, (n, _, kind)): (usize, &(&str, &str, PinType))| Pin { number: n.to_string(), x: 20.0 * i as f64, length: 10.0, kind: *kind, ..Default::default() };
        self.project.symbols.insert(name.clone(), Symbol { id: name.clone(), name: reference.into(), prefix: "X".into(), units: 1, pins: pins.iter().enumerate().map(pin).collect(), ..Default::default() });
        let sheet = &mut self.project.sheets[0];
        let y = 100.0 * sheet.parts.len() as f64;
        for (i, (n, net, _)) in pins.iter().enumerate() {
            if !net.is_empty() {
                sheet.labels.push(Label { id: format!("l{reference}{n}"), text: net.to_string(), x: 20.0 * i as f64, y, kind: LabelKind::Global, ..Default::default() });
            }
        }
        let mut part = Part { id: format!("p{reference}"), symbol: name.clone(), reference: reference.into(), y, unit: 1, ..Default::default() };
        part.props.insert("footprint".into(), name.clone());
        part.props.extend(props.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        sheet.parts.push(part);
        self.board().components.push(BoardComponent { reference: reference.into(), footprint: name, x: at[0], y: at[1], source: format!("/|p{reference}"), ..Default::default() });
        self.project.sheets[0].parts.last_mut().unwrap()
    }

    /// A part with one pad on `V`: a source of 5 V or a load.
    pub fn source(&mut self, reference: &str, at: [f64; 2], pad: Pad) {
        self.part(reference, at, vec![pad], &[("1", "V", PinType::PowerOut)], &[("supply", "5")]);
    }

    pub fn load(&mut self, reference: &str, at: [f64; 2], pad: Pad, current: f64) {
        self.part(reference, at, vec![pad], &[("1", "V", PinType::PowerIn)], &[("current", &current.to_string())]);
    }

    pub fn track(&mut self, layer: usize, width: f64, pts: &[[f64; 2]]) -> String {
        let id = self.id("t");
        self.board().tracks.push(Track { id: id.clone(), net: "V".into(), layer, width, pts: pts.to_vec(), ..Default::default() });
        id
    }

    pub fn via(&mut self, x: f64, y: f64, drill: f64) -> String {
        let id = self.id("v");
        self.board().vias.push(Via { id: id.clone(), net: "V".into(), x, y, diameter: drill + 0.3, drill, from: 0, to: 1, ..Default::default() });
        id
    }

    /// A zone in which pads sit without a gap.
    pub fn zone(&mut self, layer: usize, outline: Vec<[f64; 2]>) {
        let id = self.id("z");
        self.board().zones.push(Zone { id, net: "V".into(), layer, outline, thermal: Some(Thermal { gap: 0.0, bridge: 0.0 }), ..Default::default() });
    }

    pub fn run(&self, fineness: f64) -> Analysis {
        analyse(&self.project, &options(fineness)).unwrap()
    }
}

/// Copper at 20 °C, where its conductivity is known best.
pub fn options(fineness: f64) -> Options {
    Options { net: "V".into(), temperature: 20.0, fineness, ..Default::default() }
}

/// Resistance between the only source and the only load, in ohms.
pub fn resistance(a: &Analysis) -> f64 {
    a.loads[0].drop.unwrap() / a.loads[0].current
}

pub fn within(got: f64, want: f64, part: f64, what: &str) {
    assert!((got / want - 1.0).abs() <= part, "{what}: {got} instead of {want}, {:+.2} %", (got / want - 1.0) * 100.0);
}

/// A supply net with narrow tracks that turn, a plane with other nets in it and pads on thermal
/// bridges, vias between two planes, and three loads that draw 4 A together.
pub fn everything() -> Bench {
    let mut b = Bench::new(60.0, 40.0);
    b.board().rules.edge_clearance = 0.3;
    b.source("J1", [4.0, 20.0], through("1", 0.0, 0.0, 2.4, 1.3));
    b.load("U1", [52.0, 8.0], smd("1", 0.0, 0.0, 1.2, 0.6), 1.5);
    b.load("U2", [52.0, 34.0], smd("1", 0.0, 0.0, 0.8, 0.9), 0.5);
    b.load("U3", [30.0, 20.0], smd("1", 0.0, 0.0, 2.0, 2.0), 2.0);
    b.zone(0, rect(0.0, 5.0, 36.0, 30.0));
    b.board().zones[0].thermal = None;
    b.zone(1, vec![[20.0, 2.0], [46.0, 2.0], [46.0, 38.0], [30.0, 38.0], [20.0, 20.0]]);
    for (x, y) in [(24.0, 10.0), (24.0, 11.0), (28.0, 28.0), (32.0, 12.0)] {
        b.via(x, y, 0.3);
    }
    // Another net cuts slits into both planes.
    for (layer, pts) in [(0, vec![[12.0, 7.0], [12.0, 24.0], [20.0, 32.0]]), (1, vec![[38.0, 4.0], [38.0, 26.0]])] {
        b.board().tracks.push(Track { id: format!("s{layer}"), net: "S".into(), layer, width: 0.25, pts, ..Default::default() });
    }
    b.track(1, 0.5, &[[44.0, 10.0], [47.0, 10.0], [49.0, 8.0]]);
    b.via(49.0, 8.0, 0.4);
    b.track(0, 0.8, &[[49.0, 8.0], [52.0, 8.0]]);
    b.track(0, 0.2, &[[34.0, 30.0], [40.0, 30.0], [40.0, 34.0], [44.0, 34.0], [44.0, 31.0], [48.0, 31.0], [48.0, 34.0], [52.0, 34.0]]);
    b
}
