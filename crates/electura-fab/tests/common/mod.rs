//! A finished board to export: the example project, placed and routed.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::OnceLock;

use electura_core::board::{copper_items, sync, Shape};
use electura_core::geom::clearance;
use electura_core::netlist::netlist;
use electura_core::{BoardSide, Project, Track, Via, Zone};
use electura_fab::gerber::Header;
use electura_fab::plot::Plot;
use electura_fab::preset::Attributes;

pub fn header(plot: &Plot, layers: usize) -> Header {
    Header { project: "board".into(), date: None, origin: plot.origin, layers, attributes: Attributes::X2 }
}

pub fn example() -> Project {
    serde_json::from_str(include_str!("../../../../ui/examples/blinky.electura")).expect("the example opens")
}

/// The example with its parts placed and every connection routed, on two layers, one part on the
/// bottom, and a ground plane on the bottom that is poured around everything else.
pub fn routed_example() -> Project {
    static ONCE: OnceLock<Project> = OnceLock::new();
    ONCE.get_or_init(make).clone()
}

fn make() -> Project {
    let mut p = example();
    sync(&mut p, &electura_footprints::generate);
    let board = p.board.as_mut().unwrap();
    board.outline = vec![[0.0, 0.0], [52.0, 0.0], [52.0, 42.0], [0.0, 42.0]];
    let n = board.components.len();
    for (i, c) in board.components.iter_mut().enumerate() {
        let (col, row) = (i % 4, i / 4);
        (c.x, c.y) = (8.0 + 11.0 * col as f64, 8.0 + 11.0 * row as f64);
        c.rot = [0.0, 90.0, 0.0, 270.0][i % 4];
        if i + 1 == n {
            c.side = BoardSide::Bottom;
        }
    }
    route(&mut p);
    let board = p.board.as_mut().unwrap();
    board.zones.push(Zone { id: "z1".into(), net: "GND".into(), layer: 1, outline: vec![[0.5, 0.5], [51.5, 0.5], [51.5, 41.5], [0.5, 41.5]], ..Default::default() });
    p
}

const GRID: f64 = 0.5;
type Cell = [usize; 3];

/// A maze router: enough for a small board, one connection at a time.
fn route(p: &mut Project) {
    for round in 0..200 {
        let report = electura_core::drc::check(p);
        let Some(wire) = report.ratsnest.airwires.first().cloned() else { return };
        let list = netlist(p);
        let items = copper_items(p, &list);
        let board = p.board.as_ref().unwrap();
        let (w, h) = ((board.outline[2][0] / GRID) as usize, (board.outline[2][1] / GRID) as usize);
        let at = |c: Cell| [c[0] as f64 * GRID, c[1] as f64 * GRID];
        // How much room there is around a point, up to 1 mm; asked for many times, measured once.
        let others: Vec<_> = items.iter().filter(|i| i.net != wire.net).map(|i| (i, i.shape.bbox())).collect();
        let mut known = std::collections::HashMap::new();
        let mut room = |c: Cell| {
            *known.entry(c).or_insert_with(|| {
                let [x, y] = at(c);
                let near = others.iter().filter(|(i, b)| i.on_layer(c[2]) && x > b[0] - 1.0 && x < b[2] + 1.0 && y > b[1] - 1.0 && y < b[3] + 1.0);
                near.map(|(i, _)| clearance(&i.shape, &Shape { pts: vec![[x, y]], r: 0.0 })).fold(1.0, f64::min)
            })
        };
        let mut free = |c: Cell, r: f64, layers: std::ops::RangeInclusive<usize>| {
            let inside = c[0] > 1 && c[1] > 1 && c[0] + 1 < w && c[1] + 1 < h;
            inside && layers.into_iter().all(|l| room([c[0], c[1], l]) - r >= 0.21)
        };
        // A via keeps its hole away from every other, those of its own net too.
        let mut holes: Vec<Shape> = electura_core::board::placed_pads(p, &list).iter().filter_map(|p| p.hole()).collect();
        holes.extend(board.vias.iter().map(|v| Shape::circle(v.x, v.y, v.drill / 2.0)));
        let drillable = |c: Cell| holes.iter().all(|h| clearance(h, &Shape::circle(at(c)[0], at(c)[1], 0.15)) >= 0.5);
        // From where the open connection starts, to any copper of the net near its other end.
        let cell = |p: [f64; 2], l: usize| [(p[0] / GRID).round() as usize, (p[1] / GRID).round() as usize, l];
        let (from, to) = (cell(wire.from, wire.from_layer), cell(wire.to, wire.to_layer));
        let mut back = std::collections::HashMap::new();
        let mut queue = VecDeque::from([from]);
        back.insert(from, from);
        while let Some(c) = queue.pop_front() {
            if c == to {
                break;
            }
            let mut next = vec![];
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let n = [c[0].wrapping_add_signed(dx), c[1].wrapping_add_signed(dy), c[2]];
                if n == to || free(n, 0.125 + if dx != 0 && dy != 0 { 0.1 } else { 0.0 }, n[2]..=n[2]) {
                    next.push(n);
                }
            }
            if drillable(c) && free(c, 0.3, 0..=1) {
                next.push([c[0], c[1], 1 - c[2]]);
            }
            for n in next {
                back.entry(n).or_insert_with(|| {
                    queue.push_back(n);
                    c
                });
            }
        }
        assert!(back.contains_key(&to), "no way for {} ({} to {})", wire.net, wire.from_item, wire.to_item);
        let mut path = vec![to];
        while path[path.len() - 1] != from {
            path.push(back[&path[path.len() - 1]]);
        }
        let board = p.board.as_mut().unwrap();
        let mut pts = vec![wire.to];
        let mut layer = wire.to_layer;
        let mut flush = |pts: &mut Vec<[f64; 2]>, layer: usize, n: usize| {
            pts.dedup();
            if pts.len() > 1 {
                board.tracks.push(Track { id: format!("t{round}.{n}"), net: wire.net.clone(), layer, width: 0.25, pts: pts.clone(), ..Default::default() });
            }
            pts.clear();
        };
        let mut vias = vec![];
        for (n, c) in path.iter().enumerate() {
            if c[2] != layer {
                flush(&mut pts, layer, n);
                vias.push(at(*c));
                layer = c[2];
            }
            pts.push(at(*c));
        }
        pts.push(wire.from);
        flush(&mut pts, layer, path.len());
        for (n, v) in vias.iter().enumerate() {
            board.vias.push(Via { id: format!("v{round}.{n}"), net: wire.net.clone(), x: v[0], y: v[1], diameter: 0.6, drill: 0.3, from: 0, to: 1, ..Default::default() });
        }
    }
    panic!("the board does not get finished");
}
