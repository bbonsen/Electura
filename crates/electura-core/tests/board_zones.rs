//! What copper a zone gets. How it compares with KiCad's is in
//! `electura-footprints/tests/kicad_zones.rs`.

mod board_common;

use board_common::*;
use electura_core::board::{copper_items, Shape};
use electura_core::geom::{clearance, margin_inside, point_in_polygon};
use electura_core::netlist::{netlist, Severity};
use electura_core::pour::{pour, Area, PouredZone};
use electura_core::*;

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0
}

fn area(z: &PouredZone) -> f64 {
    z.areas.iter().map(|a| ring_area(&a.outline) - a.holes.iter().map(|h| ring_area(h)).sum::<f64>()).sum()
}

fn covers(a: &Area, p: [f64; 2]) -> bool {
    point_in_polygon(p, &a.outline) && !a.holes.iter().any(|h| point_in_polygon(p, h))
}

fn copper_at(z: &PouredZone, x: f64, y: f64) -> bool {
    z.areas.iter().any(|a| covers(a, [x, y]))
}

/// A pad of GND at (50, 40) in a zone of 20 x 20 mm around it, on the 100 x 80 mm board.
fn ground() -> Design {
    let mut d = Design::new();
    d.footprint("P", vec![smd("1", 0.0, 0.0, 2.0, 2.0)]);
    d.add("X1", "P", 50.0, 40.0, &[("1", "GND")]);
    d.zone("GND", 0, &rect(40.0, 30.0, 20.0, 20.0));
    d
}

#[test]
fn a_pad_stands_in_a_gap_with_four_bridges() {
    let mut d = ground();
    let z = &pour(&d.project)[0];
    assert_eq!((z.zone.as_str(), z.net.as_str(), z.layer, z.areas.len()), ("z1", "GND", 0, 1));
    // Copper up to 1.5 mm from the centre (the pad's 1 mm and the 0.5 mm gap), and along the axes.
    assert!(!copper_at(z, 51.25, 41.0) && copper_at(z, 51.6, 41.0));
    for (dx, dy) in [(1.25, 0.0), (-1.25, 0.0), (0.0, 1.25), (0.0, -1.25)] {
        assert!(copper_at(z, 50.0 + dx, 40.0 + dy), "a bridge at {dx}, {dy}");
        // Half a millimetre wide.
        assert!(copper_at(z, 50.0 + dx + dy * 0.19, 40.0 + dy + dx * 0.19) && !copper_at(z, 50.0 + dx + dy * 0.21, 40.0 + dy + dx * 0.21));
    }
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);

    // Solid copper when the zone says so.
    d.board().zones[0].thermal = Some(Thermal { gap: 0.0, bridge: 0.0 });
    let z = &pour(&d.project)[0];
    assert!(copper_at(z, 51.25, 41.0) && (area(z) - 400.0).abs() < 0.1, "{}", area(z));
    // A gap without bridges leaves the pad alone, and then the zone reaches no pad.
    d.board().zones[0].thermal = Some(Thermal { gap: 0.5, bridge: 0.0 });
    assert!(pour(&d.project)[0].areas.is_empty());
    assert_eq!(one(&d.drc(), "zone-empty").message, "The zone on GND gets no copper: it reaches no pad of GND. Change its outline, or delete it.");
}

#[test]
fn bridges_of_a_turned_pad_turn_with_it() {
    let mut d = ground();
    d.board().components[0].rot = 30.0;
    let z = &pour(&d.project)[0];
    let (s, c) = 30f64.to_radians().sin_cos();
    assert!(copper_at(z, 50.0 + 1.25 * c, 40.0 + 1.25 * s) && !copper_at(z, 50.0 + 1.3, 40.0 + 0.1));
}

#[test]
fn copper_of_other_nets_keeps_its_distance() {
    let mut d = ground();
    d.add("R1", "R", 45.0, 35.0, &[("1", "A"), ("2", "B")]);
    d.track("A", 0, 0.3, &[[44.2, 35.0], [44.2, 45.0]]);
    d.via("A", 44.2, 45.0);
    let check = |d: &Design, rule: f64| {
        let z = &pour(&d.project)[0];
        for item in copper_items(&d.project, &netlist(&d.project)).iter().filter(|i| i.net != "GND") {
            let gap = z.areas.iter().flat_map(|a| std::iter::once(&a.outline).chain(&a.holes)).flat_map(|r| {
                (0..r.len()).map(move |i| Shape { pts: vec![r[i], r[(i + 1) % r.len()]], r: 0.0 })
            }).map(|l| clearance(&l, &item.shape)).fold(f64::MAX, f64::min);
            assert!(gap >= rule - 1e-6 && gap < rule + 0.01, "{:?}: {gap}, rule {rule}", item.owner);
        }
    };
    check(&d, 0.2);
    assert!(d.drc().issues.iter().all(|i| i.code == "unrouted"), "{:#?}", d.drc().issues);
    // The clearance of the zone, that of a net class if that is larger.
    d.board().zones[0].clearance = Some(0.4);
    check(&d, 0.4);
    let wide = NetClass { nets: vec!["A".into(), "B".into()], clearance: Some(0.6), ..Default::default() };
    d.board().rules.classes.insert("Wide".into(), wide);
    check(&d, 0.6);
}

#[test]
fn copper_narrower_than_the_minimum_is_left_out() {
    let mut d = ground();
    // Two tracks 0.5 mm apart leave 0.1 mm between their clearances; 0.6 mm leave 0.2 mm.
    d.add("R1", "R", 20.0, 10.0, &[("1", "A"), ("2", "B")]);
    d.track("A", 0, 0.2, &[[45.0, 25.0], [45.0, 55.0]]);
    d.track("A", 0, 0.2, &[[44.3, 25.0], [44.3, 55.0]]);
    assert!(!copper_at(&pour(&d.project)[0], 44.65, 40.0));
    d.board().tracks[1].pts.iter_mut().for_each(|p| p[0] = 44.2);
    // Wide enough, but an island between the tracks.
    assert!(!copper_at(&pour(&d.project)[0], 44.6, 40.0));
    // Joined to the pad's side of the zone at one end, it is copper.
    d.board().tracks[0].pts[1] = [45.0, 48.0];
    assert!(copper_at(&pour(&d.project)[0], 44.6, 40.0));
    // Left of the tracks nothing reaches the pad.
    assert!(!copper_at(&pour(&d.project)[0], 42.0, 40.0));
}

#[test]
fn islands_go_unless_something_joins_them() {
    let mut d = ground();
    d.add("R1", "R", 20.0, 10.0, &[("1", "A"), ("2", "B")]);
    d.track("A", 0, 0.3, &[[45.0, 25.0], [45.0, 55.0]]);
    let z = &pour(&d.project)[0];
    assert_eq!(z.areas.len(), 1);
    assert!(!copper_at(z, 42.0, 40.0));
    // Two vias and a track on the other side.
    d.via("GND", 42.0, 45.0);
    d.via("GND", 48.0, 45.0);
    assert!(!copper_at(&pour(&d.project)[0], 42.0, 40.0));
    d.track("GND", 1, 0.3, &[[42.0, 45.0], [48.0, 45.0]]);
    let z = &pour(&d.project)[0];
    assert_eq!(z.areas.len(), 2);
    assert!(copper_at(z, 42.0, 40.0));
    // A zone on the other side does the same as the track.
    d.board().tracks.pop();
    d.zone("GND", 1, &rect(40.0, 40.0, 10.0, 8.0));
    let zones = pour(&d.project);
    assert_eq!((zones[0].areas.len(), zones[1].areas.len()), (2, 1));
    // A zone without a net has no pads it could reach; it is copper all the same.
    d.zone("", 1, &rect(70.0, 60.0, 5.0, 5.0));
    assert_eq!(pour(&d.project)[2].areas.len(), 1);
}

#[test]
fn the_higher_priority_gets_the_copper() {
    let mut d = ground();
    d.add("X2", "P", 55.0, 45.0, &[("1", "VCC")]);
    d.zone("VCC", 0, &rect(52.0, 42.0, 20.0, 20.0));
    d.board().zones[1].priority = 1;
    let zones = pour(&d.project);
    assert!(copper_at(&zones[1], 58.0, 48.0) && !copper_at(&zones[0], 58.0, 48.0));
    assert!(copper_at(&zones[0], 51.7, 48.0) && !copper_at(&zones[0], 51.9, 48.0), "0.2 mm in between");
    assert!(of(&d.drc(), "zone-overlap").is_empty());
    d.board().zones[0].priority = 2;
    let zones = pour(&d.project);
    assert!(copper_at(&zones[0], 58.0, 48.0) && !copper_at(&zones[1], 58.0, 48.0));
    // Pad X2 lies in the ground zone now, and nothing of its own is left around it.
    assert!(zones[1].areas.is_empty());
    // Equal: the smaller one first, and the check says so.
    d.board().zones.iter_mut().for_each(|z| z.priority = 0);
    d.board().zones[1].outline = rect(52.0, 42.0, 8.0, 8.0);
    assert!(copper_at(&pour(&d.project)[1], 58.0, 48.0));
    let r = d.drc();
    let w = one(&r, "zone-overlap");
    assert_eq!((w.severity, w.items.clone()), (Severity::Warning, vec!["z1".to_string(), "z2".to_string()]));
    // Room that a higher zone gives up, because it is an island there, goes to the one below.
    d.board().components.pop();
    d.project.sheets[0].parts.pop();
    let zones = pour(&d.project);
    assert!(zones[1].areas.is_empty() && copper_at(&zones[0], 58.0, 48.0));
}

#[test]
fn zones_stop_at_edges_cut_outs_keep_outs_and_holes() {
    let mut d = ground();
    d.footprint("H", vec![Pad { kind: PadKind::Npth, drill: Some(3.0), ..through("", 0.0, 0.0, 3.0, 3.0) }]);
    d.place("H1", "H", 55.0, 35.0).free = true;
    d.board().cutouts.push(rect(42.0, 32.0, 4.0, 4.0));
    d.board().cutout_shapes = vec![RingShape { corners: (0..4).map(|at| Corner { at, cut: CornerCut::Fillet(0.5) }).collect(), arcs: vec![] }];
    d.board().keepouts.push(Keepout { id: "k1".into(), outline: rect(42.0, 44.0, 4.0, 4.0), copper: true, ..Default::default() });
    d.board().outline = rect(41.0, 0.0, 59.0, 80.0);
    let z = &pour(&d.project)[0];
    for (x, y, copper, what) in [
        (41.25, 40.0, false, "0.3 mm from the board edge"),
        (41.35, 40.0, true, "inside the board edge"),
        (46.25, 34.0, false, "0.3 mm from a cut-out"),
        (46.35, 34.0, true, "clear of the cut-out"),
        (45.95, 46.0, false, "in the keep-out"),
        (46.05, 46.0, true, "right next to the keep-out"),
        (56.7, 35.0, false, "0.25 mm from the hole"),
        (56.8, 35.0, true, "clear of the hole"),
    ] {
        assert_eq!(copper_at(z, x, y), copper, "{what}");
    }
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    // A keep-out for tracks only, or on the other layer, does not matter to the zone.
    d.board().keepouts[0].layers = vec![1];
    assert!(copper_at(&pour(&d.project)[0], 44.0, 46.0));
}

#[test]
fn a_zone_drawn_in_any_way_gives_sound_copper() {
    let mut d = ground();
    // The other way round, and crossing itself.
    d.board().zones[0].outline.reverse();
    assert_eq!(pour(&d.project)[0].areas.len(), 1);
    d.board().zones[0].outline = vec![[40.0, 30.0], [60.0, 50.0], [60.0, 30.0], [40.0, 50.0]];
    let z = &pour(&d.project)[0];
    assert!(copper_at(z, 42.0, 40.0) && !copper_at(z, 50.0, 33.0));
    // Nothing to pour: a line, a layer that does not exist, no board.
    d.board().zones[0].outline.truncate(2);
    assert!(pour(&d.project)[0].areas.is_empty());
    d.board().zones[0].outline = rect(40.0, 30.0, 20.0, 20.0);
    d.board().zones[0].layer = 5;
    assert!(pour(&d.project)[0].areas.is_empty());
    d.project.board = None;
    assert!(pour(&d.project).is_empty());
}

#[test]
fn the_ratsnest_sees_the_real_copper() {
    let mut d = ground();
    d.add("X2", "P", 57.0, 40.0, &[("1", "GND")]);
    assert_eq!(d.drc().ratsnest.unrouted, 0);
    // A track of another net right through the zone cuts it in two.
    d.add("R1", "R", 20.0, 10.0, &[("1", "A"), ("2", "B")]);
    d.track("A", 0, 0.3, &[[53.5, 25.0], [53.5, 55.0]]);
    let r = d.drc();
    assert_eq!(r.ratsnest.nets.iter().find(|n| n.name == "GND").map(|n| n.islands), Some(2));
    assert_eq!(pour(&d.project)[0].areas.len(), 2);
    // A pad whose bridges are all blocked is not connected.
    let mut d = ground();
    d.add("X2", "P", 57.0, 40.0, &[("1", "GND")]);
    d.add("R1", "R", 20.0, 10.0, &[("1", "A"), ("2", "B")]);
    let ring = |r: f64| vec![[57.0 - r, 40.0 - r], [57.0 + r, 40.0 - r], [57.0 + r, 40.0 + r], [57.0 - r, 40.0 + r], [57.0 - r, 40.0 - r]];
    d.track("A", 0, 0.2, &ring(1.5));
    assert_eq!(of(&d.drc(), "unrouted").len(), 1);
}

#[test]
fn a_pad_on_one_bridge_is_a_warning() {
    let mut d = ground();
    d.add("R1", "R", 20.0, 10.0, &[("1", "A"), ("2", "B")]);
    // A track around three sides of the pad.
    d.track("A", 0, 0.2, &[[55.0, 38.6], [48.6, 38.6], [48.6, 41.4], [55.0, 41.4]]);
    let r = d.drc();
    assert_eq!(one(&r, "thermal").message, "X1 pad 1 hangs on a single thermal bridge to the zone on GND. Make room around it, or connect it with a track as well.");
    d.track("GND", 0, 0.3, &[[50.0, 40.0], [54.0, 39.8]]);
    assert!(of(&d.drc(), "thermal").is_empty());
}

/// Nothing ends up where it must not, whatever the board looks like.
#[test]
fn random_boards_keep_every_distance() {
    let mut seed = 7u64;
    let mut random = move |below: f64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64 * below
    };
    for round in 0..12 {
        let mut d = Design::new();
        for i in 0..14 {
            let (x, y, rot) = (5.0 + random(90.0), 5.0 + random(70.0), random(360.0));
            let net = |k: usize| ["GND", "VCC", "A", "B"][k % 4];
            d.add(&format!("R{}", i + 1), if i % 3 == 0 { "TH" } else { "R" }, x, y, &[("1", net(i)), ("2", net(i / 2 + round))]).rot = rot;
        }
        for i in 0..12 {
            let pts = [[random(100.0), random(80.0)], [random(100.0), random(80.0)], [random(100.0), random(80.0)]];
            d.track(["GND", "VCC", "A"][i % 3], i % 2, 0.25, &pts);
        }
        for (i, net) in ["GND", "VCC", "GND"].iter().enumerate() {
            let outline: Vec<[f64; 2]> = (0..5).map(|_| [random(110.0) - 5.0, random(90.0) - 5.0]).collect();
            d.zone(net, i % 2, &outline);
            d.board().zones[i].priority = i as u32 % 2;
        }
        let p = &d.project;
        let items = copper_items(p, &netlist(p));
        assert!(of(&d.drc(), "clearance").iter().chain(&of(&d.drc(), "short")).all(|i| !i.message.starts_with("The zone")), "round {round}");
        let edge = &p.board.as_ref().unwrap().outline;
        for z in pour(p) {
            // A bridge starts inside its pad, however close that pad is to something else.
            let own: Vec<&Shape> = items.iter().filter(|i| i.net == z.net && i.on_layer(z.layer)).map(|i| &i.shape).collect();
            for ring in z.areas.iter().flat_map(|a| std::iter::once(&a.outline).chain(&a.holes)) {
                for i in 0..ring.len() {
                    let line = Shape { pts: vec![ring[i], ring[(i + 1) % ring.len()]], r: 0.0 };
                    assert!(margin_inside(&line, edge) > 0.3 - 1e-5, "round {round}: at the board edge");
                    for item in items.iter().filter(|i| i.net != z.net && i.on_layer(z.layer)) {
                        let gap = clearance(&line, &item.shape);
                        assert!(gap > 0.2 - 1e-5 || own.iter().any(|s| clearance(s, &item.shape) <= gap), "round {round}: {gap} from {:?}", item.owner);
                    }
                }
            }
            for item in items.iter().filter(|i| i.net != z.net && i.on_layer(z.layer) && !own.iter().any(|s| clearance(s, &i.shape) <= 0.0)) {
                assert!(!copper_at(&z, item.shape.pts[0][0], item.shape.pts[0][1]), "round {round}: {:?} in a zone of another net", item.owner);
            }
        }
    }
}

/// After an edit only the zones whose surroundings changed are poured again. Whatever is edited, the
/// copper has to be what a program that has poured nothing before would give.
#[test]
fn what_is_remembered_is_what_would_be_poured() {
    let mut d = ground();
    d.footprint("H", vec![Pad { kind: PadKind::Npth, drill: Some(2.0), ..smd("", 0.0, 0.0, 2.0, 2.0) }]);
    d.footprint("T", vec![through("1", 0.0, 0.0, 1.6, 0.8)]);
    d.add("H1", "H", 45.0, 45.0, &[]);
    d.add("X2", "T", 55.0, 35.0, &[("1", "GND")]);
    d.add("X3", "P", 43.0, 34.0, &[("1", "A")]);
    d.zone("A", 0, &rect(38.0, 30.0, 8.0, 8.0));
    d.track("A", 0, 0.3, &[[43.0, 34.0], [58.0, 44.0]]);
    type Edit = (&'static str, fn(&mut Project));
    let edits: Vec<Edit> = vec![
        ("nothing", |_| ()),
        ("a component moves", |p| p.board.as_mut().unwrap().components[0].x += 1.0),
        ("a component turns", |p| p.board.as_mut().unwrap().components[0].rot = 30.0),
        ("the footprint of a hole", |p| p.footprints.get_mut("H").unwrap().pads[0].drill = Some(3.0)),
        ("the hole of a pad", |p| p.footprints.get_mut("T").unwrap().pads[0].drill = Some(1.0)),
        ("the shape of a pad", |p| p.footprints.get_mut("T").unwrap().pads[0].shape = PadShape::Rect),
        ("a track moves", |p| p.board.as_mut().unwrap().tracks[0].pts[1] = [50.0, 48.0]),
        ("a wider track", |p| p.board.as_mut().unwrap().tracks[0].width = 0.5),
        ("clearance", |p| p.board.as_mut().unwrap().rules.clearance = 0.3),
        ("narrowest copper", |p| p.board.as_mut().unwrap().rules.min_track_width = 0.3),
        ("distance to holes", |p| p.board.as_mut().unwrap().rules.hole_clearance = Some(0.6)),
        ("distance to the edge", |p| p.board.as_mut().unwrap().rules.edge_clearance = 1.0),
        ("the board's outline", |p| p.board.as_mut().unwrap().outline[2] = [58.0, 48.0]),
        ("a cut-out", |p| p.board.as_mut().unwrap().cutouts.push(rect(52.0, 42.0, 2.0, 2.0))),
        ("a keep-out", |p| p.board.as_mut().unwrap().keepouts.push(Keepout { id: "k1".into(), outline: rect(47.0, 31.0, 2.0, 3.0), copper: true, ..Default::default() })),
        ("its layers", |p| p.board.as_mut().unwrap().keepouts[0].layers = vec![1]),
        ("thermal bridges", |p| p.board.as_mut().unwrap().zones[0].thermal = Some(Thermal { gap: 0.3, bridge: 0.4 })),
        ("a zone's clearance", |p| p.board.as_mut().unwrap().zones[1].clearance = Some(0.8)),
        ("priority", |p| p.board.as_mut().unwrap().zones[1].priority = 2),
        ("a zone's outline", |p| p.board.as_mut().unwrap().zones[1].outline[2] = [48.0, 40.0]),
        ("a zone's net", |p| p.board.as_mut().unwrap().zones[1].net = "GND".into()),
        ("a zone's layer", |p| p.board.as_mut().unwrap().zones[1].layer = 1),
    ];
    let mut seen = vec![d.project.clone()];
    for (what, edit) in edits {
        edit(&mut d.project);
        // And back again, as undo does.
        for project in [&d.project.clone(), seen.last().unwrap(), &d.project] {
            let fresh = std::thread::scope(|s| s.spawn(|| pour(project)).join().unwrap());
            assert_eq!(pour(project), fresh, "{what}");
        }
        seen.push(d.project.clone());
    }
}

/// Copper of a zone keeps its distance from the round corner, the bent side and the round hole.
#[test]
fn zones_follow_the_curves_of_the_board() {
    let mut d = ground();
    let b = d.board();
    b.outline = rect(41.0, 0.0, 59.0, 80.0);
    b.outline_shape.corners = vec![Corner { at: 2, cut: CornerCut::Fillet(20.0) }, Corner { at: 3, cut: CornerCut::Chamfer(10.0) }];
    b.add_cutout(shape::Drawn::circle([60.0, 40.0], 10.0));
    b.zones[0].outline = rect(30.0, 0.0, 80.0, 90.0);
    let z = &pour(&d.project)[0];
    for k in 0..60 {
        let t = (k as f64 * 6.0).to_radians();
        let on = |c: [f64; 2], r: f64| [c[0] + r * t.cos(), c[1] + r * t.sin()];
        let (near, off) = (on([60.0, 40.0], 5.29), on([60.0, 40.0], 5.32));
        assert!(!copper_at(z, near[0], near[1]) && copper_at(z, off[0], off[1]), "round the hole at {}°", k * 6);
    }
    for k in 1..15 {
        let t = (k as f64 * 6.0).to_radians();
        let at = |r: f64| [80.0 + r * t.cos(), 60.0 + r * t.sin()];
        let (near, off) = (at(19.71), at(19.68));
        assert!(!copper_at(z, near[0], near[1]) && copper_at(z, off[0], off[1]), "along the corner at {}°", k * 6);
    }
    // The cut corner: the line from (41, 70) to (51, 80).
    let at = |away: f64| [46.0 + away / 2f64.sqrt(), 75.0 - away / 2f64.sqrt()];
    let (near, off) = (at(0.29), at(0.32));
    assert!(!copper_at(z, near[0], near[1]) && copper_at(z, off[0], off[1]));
}
