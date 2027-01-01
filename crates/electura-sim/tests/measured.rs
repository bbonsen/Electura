//! Boards with small parts whose temperature was measured and published.
//!
//! The way through the housing (`thermal/housing.rs`) was worked out with the first test here and the boards
//! of ROHM in `heat.rs`. The others were kept aside and calculated only when nothing was changed any more.
//! What a document does not say is said with each; sizes of copper are taken from its drawings.

mod common;

use common::*;
use electura_core::{BoardSide, Pad, PinType, Thermal, Track, Via, Zone};
use electura_sim::*;

const P: PinType = PinType::Passive;

fn zone(b: &mut Bench, net: &str, layer: usize, outline: Vec<[f64; 2]>) {
    let id = format!("m{}", b.board().zones.len());
    b.board().zones.push(Zone { id, net: net.into(), layer, outline, thermal: Some(Thermal { gap: 0.0, bridge: 0.0 }), ..Default::default() });
}

fn track(b: &mut Bench, net: &str, width: f64, pts: &[[f64; 2]]) {
    let id = format!("n{}", b.board().tracks.len());
    b.board().tracks.push(Track { id, net: net.into(), layer: 0, width, pts: pts.to_vec(), ..Default::default() });
}

/// Something else on the board, which keeps its copper from being left out as an island.
fn other(b: &mut Bench, net: &str, at: [f64; 2], pad: Pad) {
    b.part(&format!("X{net}{:.0}", at[0]), at, vec![pad], &[("1", net, P)], &[]);
}

fn foil(b: &mut Bench, thickness: f64, layers: &[f64]) {
    let stackup = &mut b.board().stackup;
    stackup.thickness = thickness;
    let one = stackup.copper[0].clone();
    stackup.copper = layers.iter().map(|&thickness_um| electura_core::CopperLayer { thickness_um, ..one.clone() }).collect();
}

/// A published board: what it is, chip above air in K/W, how to build it for a rise of 100 K.
type Case = (String, f64, Box<dyn Fn(f64) -> Bench + Sync>);

/// How far off each of them is, as a part of what was measured.
fn compare(cases: Vec<Case>) -> Vec<f64> {
    let run = |(what, measured, build): &Case| {
        let a = heat(&build(100.0 / measured).project, &HeatOptions::default()).unwrap();
        let p = a.parts.iter().find(|p| p.power > 0.0).unwrap();
        let off = (p.inside.unwrap() - 25.0) / p.power / measured - 1.0;
        println!("{what}: {:.1} K/W, measured {measured}, {:+.0} %", (p.inside.unwrap() - 25.0) / p.power, off * 100.0);
        off
    };
    let mut off = Vec::new();
    for some in cases.chunks(4) {
        std::thread::scope(|s| {
            let all: Vec<_> = some.iter().map(|c| s.spawn(move || run(c))).collect();
            off.extend(all.into_iter().map(|t| t.join().unwrap()));
        });
    }
    off
}

fn between(off: &[f64], least: f64, most: f64) {
    assert!(off.iter().all(|o| (least..=most).contains(o)), "{off:.3?}");
}

// ---------------------------------------------------------------------------------------------
// One board with many copper areas

/// The patterns of figure 9-18 and 9-17 in TI's datasheet of the LM1117, in pixels of the page at 300 per
/// inch, 238.7 of which are an inch on the board: layout 11 is one square inch. Per layout its rectangles
/// (y, y, x, x) from top to bottom; the middle one is the neck the part is on.
const PATTERNS: [(usize, &[[f64; 4]]); 15] = [
    (2, &[[452.0, 520.0, 938.0, 992.0]]),
    (3, &[[562.0, 635.0, 912.0, 1009.0], [635.0, 705.0, 938.0, 992.0], [705.0, 778.0, 912.0, 1009.0]]),
    (4, &[[817.0, 910.0, 883.0, 1030.0], [910.0, 978.0, 938.0, 992.0], [978.0, 1072.0, 883.0, 1030.0]]),
    (5, &[[1116.0, 1216.0, 859.0, 1056.0], [1216.0, 1285.0, 938.0, 992.0], [1285.0, 1385.0, 859.0, 1056.0]]),
    (6, &[[1157.0, 1276.0, 1447.0, 1680.0], [1276.0, 1340.0, 1538.0, 1597.0], [1340.0, 1461.0, 1447.0, 1680.0]]),
    (7, &[[346.0, 414.0, 1225.0, 1285.0]]),
    (8, &[[507.0, 576.0, 1225.0, 1285.0]]),
    (9, &[[713.0, 782.0, 1225.0, 1285.0]]),
    (10, &[[960.0, 1029.0, 1225.0, 1285.0]]),
    (11, &[[1236.0, 1305.0, 1225.0, 1285.0]]),
    (12, &[[1422.0, 1484.0, 938.0, 992.0]]),
    (13, &[[327.0, 361.0, 1521.0, 1618.0], [361.0, 414.0, 1542.0, 1592.0], [414.0, 448.0, 1522.0, 1618.0]]),
    (14, &[[490.0, 531.0, 1497.0, 1640.0], [531.0, 604.0, 1537.0, 1597.0], [604.0, 645.0, 1497.0, 1640.0]]),
    (15, &[[683.0, 741.0, 1478.0, 1646.0], [741.0, 810.0, 1537.0, 1597.0], [810.0, 869.0, 1478.0, 1646.0]]),
    (16, &[[910.0, 977.0, 1468.0, 1656.0], [977.0, 1041.0, 1537.0, 1597.0], [1041.0, 1109.0, 1468.0, 1656.0]]),
];
/// The large areas on the other side.
const BEHIND: [[f64; 4]; 5] = [[332.0, 423.0, 1207.0, 1295.0], [467.0, 616.0, 1186.0, 1319.0], [660.0, 840.0, 1163.0, 1335.0], [886.0, 1097.0, 1147.0, 1354.0], [1151.0, 1392.0, 1133.0, 1369.0]];
const AREAS: [f64; 6] = [0.0123, 0.066, 0.3, 0.53, 0.76, 1.0];

struct Sample {
    /// Width of the board in mm, copper in µm, chip to tab in K/W.
    wide: f64,
    copper: f64,
    rth: &'static str,
    to252: bool,
}

/// A part on one of the patterns. What is connected to what on the other side is not told, so only the
/// layouts with all their copper on the side of the part are of use.
fn pattern(layout: usize, s: &Sample, watts: f64) -> Bench {
    const MM: f64 = 25.4 / 238.7;
    let mut b = Bench::new(s.wide, 127.0);
    foil(&mut b, 1.575, &[s.copper; 2]);
    let at = |x: f64, y: f64| [s.wide / 2.0 + (x - 1274.5) * MM, (y - 306.0) * MM];
    let mut place = at(965.0, 358.0);
    for (n, rows) in PATTERNS {
        let (net, neck) = (if n == layout { "V".to_string() } else { format!("N{n}") }, rows[rows.len() / 2]);
        let middle = at((neck[2] + neck[3]) / 2.0, (neck[0] + neck[1]) / 2.0);
        if n == layout {
            place = middle;
            let copper: f64 = rows.iter().map(|r| (r[1] - r[0]) * (r[3] - r[2])).sum();
            within(copper / 238.7 / 238.7, AREAS[n - 1], 0.06, &format!("area of layout {n}"));
        } else {
            other(&mut b, &net, middle, smd("1", 0.0, 0.0, 0.5, 0.5));
        }
        for r in rows {
            let (p, q) = (at(r[2], r[0] - 0.3), at(r[3], r[1] + 0.3));
            zone(&mut b, &net, 0, rect(p[0], p[1], q[0] - p[0], q[1] - p[1]));
        }
    }
    for (i, r) in BEHIND.iter().enumerate() {
        let (p, q) = (at(r[2], r[0]), at(r[3], r[1]));
        other(&mut b, &format!("B{i}"), [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0], Pad { side: BoardSide::Bottom, ..smd("1", 0.0, 0.0, 0.5, 0.5) });
        zone(&mut b, &format!("B{i}"), 1, rect(p[0], p[1], q[0] - p[0], q[1] - p[1]));
    }
    // The tab to the right, the leads to the left, 6.3 mm from middle to middle.
    let (tab, lead) = (1.6, -4.7);
    let size = if layout == 1 { (2.2, 3.6) } else if s.to252 { (6.4, 5.8) } else { (2.0, 3.3) };
    let mut pads = vec![smd("4", if s.to252 { 0.6 } else { tab }, 0.0, size.0, size.1), smd("1", lead, -2.3, 1.5, 1.0), smd("3", lead, 2.3, 1.5, 1.0)];
    let mut pins = vec![("4", "V", P), ("1", "G", P), ("3", "I", P)];
    if !s.to252 {
        pads.push(smd("2", lead, 0.0, 1.5, 1.0));
        pins.push(("2", "V", P));
    }
    b.part("Q1", place, pads, &pins, &[("power", &watts.to_string()), ("rth", s.rth)]);
    if s.to252 { b.body("Q1", "TO-252-2", [-1.0, 0.0], [6.1, 6.6]) } else { b.body("Q1", "SOT-223", [-1.55, 0.0], [3.5, 6.5]) }
    // Thin tracks to where wires are soldered, as SNVA036B shows them.
    let [x, y] = place;
    for (net, from, to, dy) in [("V", tab, tab + 8.0, 0.0), ("V", lead, lead - 7.0, 0.0), ("G", lead, lead - 7.0, -2.3), ("I", lead, lead - 7.0, 2.3)] {
        if !(s.to252 && net == "V" && from == lead) {
            track(&mut b, net, 0.3, &[[x + from, y + dy], [x + to, y + dy]]);
        }
    }
    b
}

fn on_patterns(what: &str, s: fn() -> Sample, measured: &[(usize, f64)]) -> Vec<f64> {
    compare(measured.iter().map(|&(n, v)| -> Case { (format!("{what}, {} in²", AREAS[n - 1]), v, Box::new(move |w| pattern(n, &s(), w))) }).collect())
}

/// SOT-223 from two documents of one maker, on the same patterns of copper.
///
/// * Texas Instruments (National Semiconductor), datasheet SNOS412Q of the LM1117, table 9-2,
///   <https://www.ti.com/lit/ds/symlink/lm1117.pdf>: "test results" for copper of 1 oz, still air of 25 °C,
///   15 K/W from chip to case. Not described: thickness of the board (1.575 mm here) and the tracks. Those
///   are as in the other document; without them the smallest comes out 38 % too warm, the others up to 15 %.
/// * Texas Instruments (National Semiconductor), application report SNVA036B (AN-1028), figure 3,
///   <https://www.ti.com/lit/an/snva036b/snva036b.pdf>: copper of 2 oz, board of 4.5 by 5 by 0.062 inch, a
///   closed box of one cubic foot, 12 K/W from chip to lead. Read from a curve, good to 2 K/W.
///
/// The layout without any copper but the pad of the tab is the worst of the first, 26 % too warm.
///
/// They contradict each other: the second has 28 to 41 % less for the same copper. Copper twice as thick, a
/// larger board and 3 K/W less in the part explain 10 to 24 % of that by this calculation. The first is met. It
/// agrees with a third maker too, see below: 128 K/W for 0.068 in² of 1 oz, where the second has 88 for 0.066 in²
/// of 2 oz. Its figure 7 ends at 300 s, when a board is still getting warmer, and it does not say how long
/// the power was on; whether that is the reason cannot be told from the document.
#[test]
fn sot223_on_the_same_copper_twice() {
    let first = || Sample { wide: 94.8, copper: 35.0, rth: "15", to252: false };
    let off = on_patterns("LM1117 in SOT-223", first, &[(1, 136.0), (2, 123.0), (3, 84.0), (4, 75.0), (5, 69.0), (6, 66.0)]);
    between(&off[..1], 0.0, 0.28);
    between(&off[1..], -0.05, 0.12);
    let second = || Sample { wide: 114.3, copper: 70.0, rth: "12", to252: false };
    let off = on_patterns("SNVA036B, SOT-223", second, &[(2, 88.0), (3, 60.0), (4, 50.5), (5, 44.0), (6, 39.0)]);
    between(&off, 0.15, 0.42);
}

// ---------------------------------------------------------------------------------------------
// Kept aside

/// The other half of table 9-2: the LM1117 in TO-252 on copper of 2 oz, 10 K/W from chip to case
/// (datasheet of National, 2004). Kept aside.
#[test]
fn to252_on_the_same_patterns() {
    let s = || Sample { wide: 94.8, copper: 70.0, rth: "10", to252: true };
    let off = on_patterns("LM1117 in TO-252", s, &[(2, 87.0), (3, 60.0), (4, 54.0), (5, 52.0), (6, 47.0)]);
    between(&off[..1], 0.0, 0.4);
    between(&off[1..], -0.05, 0.2);
}

/// Datasheets of Harris, Intersil and Fairchild: "a horizontally positioned FR-4 board with 1oz copper after
/// 1000 seconds of steady state power with no air flow". Kept aside.
///
/// * HUFA75307T3ST, SOT-223, <https://www.onsemi.com/pdf/datasheet/hufa75307t3st-d.pdf>: three values and
///   75.9 - 19.3 ln(area). Nothing is said of the part itself: 12 K/W as in SNVA036B.
/// * FDS5672, SO-8, <https://www.onsemi.com/pdf/datasheet/fds5672-d.pdf>: 64 + 26 / (0.23 + area), 25 K/W to the
///   drain pins.
///
/// The area is in square inches and includes the other pads. Not described: size and thickness of the board
/// (76.2 by 114.3 by 1.6 mm here, copper on one side), the shape of the copper (a square), tracks (none).
#[test]
fn sot223_and_so8_after_a_thousand_seconds() {
    let square = |b: &mut Bench, pad: f64, area: f64| {
        let side = area.sqrt();
        zone(b, "V", 0, rect(38.1 + pad - side / 2.0, 57.0 - side / 2.0, side, side));
    };
    let sot = [(0.026, 147.0), (0.068, 128.0), (0.171, 110.0), (1.0, 75.9)].map(|(area, v)| -> Case {
        (format!("HUFA75307 in SOT-223, {area} in²"), v, Box::new(move |w| {
            let mut b = Bench::new(76.2, 114.3);
            foil(&mut b, 1.6, &[35.0]);
            let pads = vec![smd("4", 3.15, 0.0, 2.0, 3.3), smd("2", -3.15, 0.0, 1.5, 1.0), smd("1", -3.15, -2.3, 1.5, 1.0), smd("3", -3.15, 2.3, 1.5, 1.0)];
            b.part("Q1", [38.1, 57.0], pads, &[("4", "V", P), ("2", "V", P), ("1", "G", P), ("3", "S", P)], &[("power", &w.to_string()), ("rth", "12")]);
            b.body("Q1", "SOT-223", [0.0, 0.0], [3.5, 6.5]);
            square(&mut b, 3.15, area * 645.16 - 4.5);
            b
        }))
    });
    between(&compare(sot.into()), -0.25, 0.15);
    let so = [0.05f64, 0.1, 0.5, 1.0].map(|area| -> Case {
        (format!("FDS5672 in SO-8, {area} in²"), 64.0 + 26.0 / (0.23 + area), Box::new(move |w| {
            let mut b = Bench::new(76.2, 114.3);
            foil(&mut b, 1.6, &[35.0]);
            let pads = (0..8).map(|i| {
                let (x, k) = if i < 4 { (-2.7, i as f64) } else { (2.7, 7.0 - i as f64) };
                smd(&(i + 1).to_string(), x, (k - 1.5) * 1.27, 1.55, 0.6)
            });
            let pins = [("1", "S", P), ("2", "S", P), ("3", "S", P), ("4", "G", P), ("5", "V", P), ("6", "V", P), ("7", "V", P), ("8", "V", P)];
            b.part("Q1", [38.1, 57.0], pads.collect(), &pins, &[("power", &format!("5,6,7,8={w}")), ("rth", "25")]);
            b.body("Q1", "SOIC-8_3.9x4.9mm_P1.27mm", [0.0, 0.0], [3.9, 4.9]);
            square(&mut b, 2.7, area * 645.16 - 3.6);
            b
        }))
    });
    between(&compare(so.into()), -0.22, 0.1);
}

/// Texas Instruments, SLVAE85A, "An empirical analysis of the impact of board layout on LDO thermal
/// performance", <https://www.ti.com/lit/pdf/slvae85>: boards of 3 by 3 inch with four layers, 2 oz outside and
/// 1 oz inside, measured in an oven that was switched off. Kept aside. Of the five layouts the two that can be
/// built from the drawings without guessing much: tracks only, and planes on all layers with vias throughout
/// (20 by 10 mil, 17 µm of copper). Simplified: tracks go straight, the planes are whole.
///
/// From chip to pads, from the datasheets: 20.8 K/W in the WSON, 63.8 in the SOT-23, 2.8 in the TO-252.
///
/// **The TO-252 on planes is not met**: 44 % too low, before the housing was there 46 %. On such a board the
/// rise is nearly all from the surface to the air.
#[test]
fn wson_sot23_and_to252_on_four_layers() {
    let case = |what: &str, kind, planes, v| -> Case { (format!("SLVAE85A, {what}"), v, Box::new(move |w| four_layers(kind, planes, w))) };
    let off = compare(vec![
        case("WSON on tracks", Kind::Wson, false, 169.0),
        case("WSON on planes", Kind::Wson, true, 43.2),
        case("SOT-23 on tracks", Kind::Sot23, false, 227.0),
        case("SOT-23 on planes", Kind::Sot23, true, 104.0),
        case("TO-252 on tracks", Kind::To252, false, 91.2),
        case("TO-252 on planes", Kind::To252, true, 26.8),
    ]);
    between(&off[..5], -0.1, 0.25);
    between(&off[5..], -0.5, -0.35);
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Wson,
    Sot23,
    To252,
}

fn four_layers(kind: Kind, planes: bool, watts: f64) -> Bench {
    let mut b = Bench::new(76.2, 76.2);
    foil(&mut b, 1.6, &[70.0, 35.0, 35.0, 70.0]);
    let (pads, nets, rth, (name, body, size), holes): (Vec<Pad>, &[&str], _, _, [usize; 2]) = match kind {
        Kind::Wson => {
            let small = (0..6).map(|i| {
                let (x, k) = if i < 3 { (-0.95, i as f64) } else { (0.95, 5.0 - i as f64) };
                smd(&(i + 1).to_string(), x, (k - 1.0) * 0.65, 0.5, 0.35)
            });
            (small.chain([smd("7", 0.0, 0.0, 1.0, 1.6)]).collect(), &["OUT", "FB", "GND", "EN", "PG", "IN", "GND"], "20.8", ("WSON-6", [0.0, 0.0], [2.0, 2.0]), [1, 2])
        }
        Kind::Sot23 => {
            let pads = [(-1.3, -0.95), (-1.3, 0.0), (-1.3, 0.95), (1.3, 0.95), (1.3, -0.95)];
            (pads.iter().enumerate().map(|(i, p)| smd(&(i + 1).to_string(), p.0, p.1, 1.1, 0.6)).collect(), &["IN", "GND", "EN", "NC", "OUT"], "63.8", ("SOT-23-5", [0.0, 0.0], [1.6, 2.9]), [0, 0])
        }
        Kind::To252 => (vec![smd("1", -4.2, -2.28, 2.2, 1.2), smd("2", 2.1, 0.0, 6.4, 5.8), smd("3", -4.2, 2.28, 2.2, 1.2)], &["IN", "GND", "OUT"], "2.8", ("TO-252-2", [0.5, 0.0], [6.1, 6.6]), [5, 4]),
    };
    const MIDDLE: f64 = 38.1;
    let place = |net: &str| nets.iter().rposition(|n| *n == net).map(|i| [MIDDLE + pads[i].x, MIDDLE + pads[i].y]);
    let (input, output, ground) = (place("IN").unwrap(), place("OUT").unwrap(), place("GND").unwrap());
    let thin = ["EN", "FB", "PG"].map(|n| (n, place(n)));
    let numbers: Vec<String> = pads.iter().map(|p| p.number.clone()).collect();
    let pins: Vec<(&str, &str, PinType)> = numbers.iter().zip(nets).map(|(p, n)| (p.as_str(), *n, P)).collect();
    b.part("U1", [MIDDLE; 2], pads, &pins, &[("power", &watts.to_string()), ("rth", rth)]);
    b.body("U1", name, body, size);
    let mut vias: Vec<[f64; 2]> = (0..holes[0] * holes[1]).map(|i| [ground[0] + ((i / holes[1]) as f64 - (holes[0] as f64 - 1.0) / 2.0) * 1.2, ground[1] + (i % holes[1]) as f64 - (holes[1] as f64 - 1.0) / 2.0]).collect();
    if planes {
        (0..4).for_each(|l| zone(&mut b, "GND", l, rect(0.5, 0.5, 75.2, 75.2)));
        // Input and output have a plane of their own on the upper side, out to one edge.
        let wedge = |p: [f64; 2], edge: f64, least: f64, most: f64| {
            let x = (p[0] + 2.0 * edge) / 3.0;
            [[p[0], p[1] - 0.25], [p[0], p[1] + 0.25], [x, p[1] + 7.0], [edge, p[1] + 7.0], [edge, p[1] - 9.0], [x, p[1] - 9.0]].map(|q| [q[0], q[1].clamp(least, most)]).to_vec()
        };
        let (i, o) = match kind {
            Kind::Wson => (wedge(input, 75.5, 0.0, 76.0), wedge(output, 0.7, 0.0, 76.0)),
            Kind::Sot23 => (wedge(input, 0.7, 0.0, 76.0), wedge(output, 75.5, 0.0, 76.0)),
            Kind::To252 => (wedge(input, 0.7, 0.0, 38.0), wedge(output, 0.7, 38.3, 76.0)),
        };
        zone(&mut b, "IN", 0, i);
        zone(&mut b, "OUT", 0, o);
        b.board().zones.iter_mut().filter(|z| z.net != "GND").for_each(|z| z.priority = 1);
        for row in 0..13 {
            let (y, x) = (4.0 + 5.5 * row as f64, if row % 2 == 0 { 4.0 } else { 6.6 });
            vias.extend((0..14).map(|i| [x + 5.2 * i as f64, y]).filter(|v| v[0] < 74.0 && (v[0] - MIDDLE).abs() > 5.0 && (y - MIDDLE).abs() > 11.0));
        }
        let from = if kind == Kind::To252 { 5.0 } else { 3.0 };
        vias.extend((0..30).map(|i| [36.1 + (i % 5) as f64, MIDDLE + (from + (i / 10) as f64) * if i / 5 % 2 == 0 { 1.0 } else { -1.0 }]));
    } else {
        let end = |b: &mut Bench, net: &str, at| other(b, net, at, smd("1", 0.0, 0.0, 9.2, 6.1));
        let (left, right) = (5.1, 71.1);
        for (net, p, x) in [("IN", input, if kind == Kind::Wson { right } else { left }), ("OUT", output, if kind == Kind::Wson { left } else { right })] {
            track(&mut b, net, 0.6, &[p, [(p[0] + x) / 2.0, p[1]], [x, 43.0]]);
            end(&mut b, net, [x, 43.0]);
        }
        let y = if kind == Kind::Sot23 { 48.0 } else { 28.0 };
        track(&mut b, "GND", 0.25, &[ground, [ground[0], y]]);
        track(&mut b, "GND", 0.46, &[[left, y], [right, y]]);
        end(&mut b, "GND", [left, y]);
        end(&mut b, "GND", [right, y]);
        for (net, p) in thin.into_iter().filter_map(|(n, p)| Some((n, p?))) {
            track(&mut b, net, 0.2, &[p, [p[0], if p[1] < MIDDLE { 10.0 } else { 66.0 }]]);
        }
    }
    for (i, [x, y]) in vias.into_iter().enumerate() {
        b.board().vias.push(Via { id: format!("v{i}"), net: "GND".into(), x, y, diameter: 0.508, drill: 0.254, from: 0, to: 3, ..Default::default() });
    }
    b
}
