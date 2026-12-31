//! A small board for tests inside the crate.

use electura_core::*;

/// `n` two-pin components in a ring, each connected to the next, and `more` of them to ground too.
pub fn ring(n: usize, more: usize) -> Project {
    let mut project = Project::new("Ring");
    let pad = |number: &str, x: f64| Pad { number: number.into(), x, w: 0.8, h: 0.9, ..Default::default() };
    project.footprints.insert("R".into(), Footprint { id: "R".into(), name: "R".into(), pads: vec![pad("1", -0.8), pad("2", 0.8), pad("3", 0.0)], ..Default::default() });
    let pin = |number: &str, x: f64| Pin { number: number.into(), x, ..Default::default() };
    project.symbols.insert("R".into(), Symbol { id: "R".into(), name: "R".into(), pins: vec![pin("1", 0.0), pin("2", 20.0), pin("3", 40.0)], ..Default::default() });
    let mut board = Board { outline: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], ..Default::default() };
    for i in 0..n {
        let (id, y) = (format!("p{i}"), 100.0 * i as f64);
        let mut part = Part { id: id.clone(), symbol: "R".into(), reference: format!("R{}", i + 1), y, unit: 1, ..Default::default() };
        part.props.insert("footprint".into(), "R".into());
        let sheet = &mut project.sheets[0];
        sheet.parts.push(part);
        let mut nets = vec![format!("N{i}"), format!("N{}", (i + 1) % n)];
        if i < more {
            nets.push("GND".into());
        }
        for (k, net) in nets.into_iter().enumerate() {
            sheet.labels.push(Label { id: format!("l{i}.{k}"), text: net, x: 20.0 * k as f64, y, kind: LabelKind::Global, ..Default::default() });
        }
        board.components.push(BoardComponent { reference: format!("R{}", i + 1), footprint: "R".into(), x: 3.0 * i as f64, y: 36.0, source: format!("/|{id}"), ..Default::default() });
    }
    project.board = Some(board);
    project
}
