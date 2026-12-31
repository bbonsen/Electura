//! The crowded board of ARCHITECTURE §10, made as in `electura-footprints/tests/kicad_zones.rs`.
#![allow(dead_code)]

use electura_core::board::{copper_items, Shape};
use electura_core::geom::clearance;
use electura_core::netlist::netlist;
use electura_core::*;
use std::collections::BTreeMap;

struct Maker {
    project: Project,
    ids: usize,
}

impl Maker {
    fn new(name: &str, w: f64, h: f64) -> Maker {
        let mut project = Project::new(name);
        project.board = Some(Board { outline: vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], ..Default::default() });
        Maker { project, ids: 0 }
    }

    fn board(&mut self) -> &mut Board {
        self.project.board.as_mut().unwrap()
    }

    fn id(&mut self, prefix: &str) -> String {
        self.ids += 1;
        format!("{prefix}{}", self.ids)
    }

    /// A part with one of the generated footprints; `nets` gives some of its pads a net.
    fn part(&mut self, reference: &str, footprint: &str, at: (f64, f64, f64), side: BoardSide, nets: &[(&str, &str)]) {
        let fp = electura_footprints::generate(footprint).unwrap_or_else(|| panic!("no footprint {footprint}"));
        let mut numbers: Vec<String> = fp.pads.iter().map(|p| p.number.clone()).filter(|n| !n.is_empty()).collect();
        numbers.sort();
        numbers.dedup();
        self.project.footprints.insert(footprint.into(), fp);
        let symbol = format!("t:{reference}");
        let pins = numbers.iter().enumerate().map(|(i, n)| Pin { number: n.clone(), x: 20.0 * i as f64, length: 10.0, ..Default::default() }).collect();
        self.project.symbols.insert(symbol.clone(), Symbol { id: symbol.clone(), name: reference.into(), prefix: "X".into(), units: 1, pins, ..Default::default() });
        let y = 100.0 * self.project.sheets[0].parts.len() as f64;
        let mut part = Part { id: format!("p{reference}"), symbol, reference: reference.into(), y, unit: 1, ..Default::default() };
        part.props.insert("footprint".into(), footprint.into());
        let sheet = &mut self.project.sheets[0];
        sheet.parts.push(part);
        for (i, n) in numbers.iter().enumerate() {
            if let Some((_, net)) = nets.iter().find(|(p, _)| p == n) {
                sheet.labels.push(Label { id: format!("l{reference}{n}"), text: net.to_string(), x: 20.0 * i as f64, y, kind: LabelKind::Global, ..Default::default() });
            }
        }
        let source = format!("/|p{reference}");
        self.board().components.push(BoardComponent { reference: reference.into(), footprint: footprint.into(), x: at.0, y: at.1, rot: at.2, side, source, ..Default::default() });
    }

    fn track(&mut self, net: &str, layer: usize, width: f64, pts: &[[f64; 2]]) {
        let id = self.id("t");
        self.board().tracks.push(Track { id, net: net.into(), layer, width, pts: pts.to_vec(), ..Default::default() });
    }

    fn via(&mut self, net: &str, x: f64, y: f64) {
        let id = self.id("v");
        self.board().vias.push(Via { id, net: net.into(), x, y, diameter: 0.6, drill: 0.3, from: 0, to: 1, ..Default::default() });
    }

    fn zone(&mut self, net: &str, layer: usize, outline: &[[f64; 2]]) -> &mut Zone {
        let id = self.id("z");
        self.board().zones.push(Zone { id, net: net.into(), layer, outline: outline.to_vec(), ..Default::default() });
        self.board().zones.last_mut().unwrap()
    }

}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, n: f64) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64 * n
    }

    pub fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[(self.below(of.len() as f64) as usize).min(of.len() - 1)]
    }
}

/// Components in a loose grid at any angle on both sides, tracks and vias wherever they keep their
/// distance, ground on both sides and two supply areas: the speed board of ARCHITECTURE §10 with
/// 300 components and 2,000 segments, or a smaller one. Nothing is routed on purpose, but nothing
/// is too close either, so that KiCad sees the same nets.
pub fn crowded(components: usize, segments: usize, seed: u64) -> Project {
    let mut r = Random(seed);
    let columns = (components as f64 * 1.3).sqrt().ceil();
    let cell = 9.0;
    let (w, h) = (columns * cell + 4.0, (components as f64 / columns).ceil() * cell + 4.0);
    let mut m = Maker::new("crowded", w, h);
    let kinds = [
        ("Resistor_SMD:R_0603_1608Metric", 2),
        ("Capacitor_SMD:C_0402_1005Metric", 2),
        ("Package_TO_SOT_SMD:SOT-23", 3),
        ("Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", 8),
        ("Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical", 2),
        ("Package_DFN_QFN:QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm", 17),
    ];
    let nets: Vec<String> = (0..components / 3).map(|i| format!("N{i}")).collect();
    for i in 0..components {
        let (kind, pads) = r.pick(&kinds);
        let numbers: Vec<String> = (1..=pads).map(|n| n.to_string()).collect();
        let of: Vec<(&str, &str)> = numbers
            .iter()
            .map(|n| (n.as_str(), if r.below(1.0) < 0.3 { "GND" } else if r.below(1.0) < 0.15 { "+3V3" } else { nets[(r.below(nets.len() as f64) as usize).min(nets.len() - 1)].as_str() }))
            .collect();
        let at = (2.0 + cell * ((i as f64 % columns) + 0.5) + r.below(1.0), 2.0 + cell * ((i as f64 / columns).floor() + 0.5) + r.below(1.0), r.pick(&[0.0, 90.0, 180.0, 270.0, 45.0, 17.0]));
        let side = if r.below(1.0) < 0.3 { BoardSide::Bottom } else { BoardSide::Top };
        m.part(&format!("X{}", i + 1), kind, at, side, &of);
    }
    m.board().rules.clearance = 0.15;

    // Tracks and vias, each where there is room for it.
    let mut there: Vec<(Shape, usize, usize, String)> = copper_items(&m.project, &netlist(&m.project)).into_iter().map(|i| (i.shape, i.first_layer, i.last_layer, i.net)).collect();
    let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    let squares = |s: &Shape| {
        let b = s.bbox().map(|v| (v / 4.0).floor() as i64);
        (b[0]..=b[2]).flat_map(move |x| (b[1]..=b[3]).map(move |y| (x, y)))
    };
    for (i, t) in there.iter().enumerate() {
        squares(&t.0).for_each(|c| cells.entry(c).or_default().push(i));
    }
    let mut count = 0;
    while count < segments {
        let start = r.pick(&there.iter().filter(|t| !t.3.is_empty()).map(|t| (t.0.pts[0], t.1, t.3.as_str())).collect::<Vec<_>>());
        let (net, layer, mut at) = (start.2.to_string(), start.1, start.0);
        let mut pts = vec![at];
        let mut add = |shape: Shape, first: usize, last: usize, there: &mut Vec<(Shape, usize, usize, String)>| {
            let near = Shape { pts: shape.pts.clone(), r: shape.r + 0.3 };
            let bad = squares(&near).any(|c| cells.get(&c).into_iter().flatten().any(|&i| {
                let t = &there[i];
                t.3 != net && t.1 <= last && first <= t.2 && clearance(&t.0, &shape) < 0.26
            }));
            let b = shape.bbox();
            if bad || b[0] < 0.4 || b[1] < 0.4 || b[2] > w - 0.4 || b[3] > h - 0.4 {
                return false;
            }
            squares(&shape).for_each(|c| cells.entry(c).or_default().push(there.len()));
            there.push((shape, first, last, net.clone()));
            true
        };
        for _ in 0..12 {
            let (len, angle) = (1.0 + r.below(5.0), r.pick(&[0.0f64, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0]).to_radians());
            let to = [at[0] + len * angle.cos(), at[1] + len * angle.sin()];
            if count < segments && add(Shape::capsule(at, to, 0.1), layer, layer, &mut there) {
                pts.push(to);
                at = to;
                count += 1;
            }
        }
        let via = pts.len() > 2 && add(Shape::circle(at[0], at[1], 0.3), 0, 1, &mut there);
        if pts.len() > 1 {
            m.track(&net, layer, 0.2, &pts);
        }
        if via {
            m.via(&net, at[0], at[1]);
        }
    }
    m.zone("+3V3", 0, &[[w * 0.2, h * 0.2], [w * 0.6, h * 0.25], [w * 0.55, h * 0.6], [w * 0.15, h * 0.5]]).priority = 1;
    m.zone("+3V3", 1, &rect(w * 0.5, h * 0.5, w * 0.3, h * 0.4)).priority = 3;
    for layer in 0..2 {
        m.zone("GND", layer, &rect(0.0, 0.0, w, h));
    }
    m.project
}
