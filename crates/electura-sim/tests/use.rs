//! The analysis as others use it: sources and loads on parts, findings, a job in steps.

mod common;

use common::*;
use electura_core::connectivity::ratsnest;
use electura_core::job::{Budget, Job};
use electura_core::netlist::{netlist, Severity};
use electura_core::{Part, PinType, Project};
use electura_sim::*;

fn pin(net: &'static str, kind: PinType) -> impl Fn(&'static str) -> (&'static str, &'static str, PinType) {
    move |number| (number, net, kind)
}

fn part<'a>(p: &'a Project, reference: &str) -> &'a Part {
    p.sheets[0].parts.iter().find(|p| p.reference == reference).unwrap()
}

fn codes(a: &Analysis) -> Vec<&str> {
    a.findings.iter().map(|f| f.code.as_str()).collect()
}

fn finding<'a>(a: &'a Analysis, code: &str) -> &'a Finding {
    a.findings.iter().find(|f| f.code == code).unwrap_or_else(|| panic!("no {code} in {:#?}", a.findings))
}

fn give(p: &mut Project, reference: &str, net: &str, kind: Option<Kind>, value: f64, pins: Option<&[&str]>) -> Result<Vec<String>, String> {
    let names = netlist(p);
    assign(p, &names, &Assignment { reference: reference.into(), net: net.into(), kind, value, pins: pins.map(|l| l.iter().map(|p| p.to_string()).collect()) })
}

#[test]
fn nothing_gets_lost_on_the_way() {
    let a = everything().run(1.0);
    assert!((a.sources[0].current - 4.0).abs() < 1e-4, "what goes in comes out: {}", a.sources[0].current);
    // The loss is what the loads get less than the source gives.
    let missing: f64 = a.loads.iter().map(|l| l.current * l.drop.unwrap()).sum();
    within(a.power, missing, 0.01, "loss");
    within(a.carriers.iter().map(|c| c.power).sum::<f64>() + a.planes.iter().map(|p| p.power).sum::<f64>(), a.power, 1e-9, "loss by item");
    // For the thermal analysis: every bit of it has a place.
    within(a.heat.iter().map(|h| h.power).sum(), a.power, 1e-9, "loss by place");
    assert!(a.heat.iter().all(|h| h.power > 0.0 && h.area > 0.0 && (0.0..=60.0).contains(&h.x) && (0.0..=40.0).contains(&h.y)));
}

#[test]
fn the_result_does_not_depend_on_the_steps() {
    let b = everything();
    let whole = serde_json::to_value(b.run(1.0)).unwrap();
    for pieces in [1, 13] {
        let mut job = Analyser::new(&b.project, &options(1.0)).unwrap();
        let mut last = 0.0;
        let result = loop {
            let p = job.step(&Budget::pieces(pieces));
            assert!(p.progress >= last && p.progress <= 1.0 && !p.message.is_empty(), "{} after {last}", p.progress);
            last = p.progress;
            if p.done {
                break p.result.unwrap();
            }
        };
        assert!(result == whole);
    }
    let mut job = Analyser::new(&b.project, &options(1.0)).unwrap();
    job.step(&Budget::pieces(5));
    assert_eq!(job.cancel(true), None, "half of it says nothing");
}

/// The findings of a long thin track, against the same by hand.
#[test]
fn a_track_that_is_too_thin_is_named_with_what_would_do() {
    let mut b = Bench::new(80.0, 20.0);
    b.source("J1", [5.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    b.load("U1", [65.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0), 2.0);
    let id = b.track(0, 0.25, &[[5.0, 10.0], [65.0, 10.0]]);
    let a = b.run(1.0);
    // 236 squares of 0.4926 mΩ and 2 A: 232.5 mV, 4.65 % of 5 V.
    let drop = a.drop.as_ref().unwrap();
    assert!((drop.volts - 0.2325).abs() < 0.0025 && (drop.percent.unwrap() - 4.65).abs() < 0.05);
    assert_eq!((drop.from.as_str(), drop.to.as_str()), ("J1 pad 1", "U1 pad 1"));
    let f = finding(&a, "largest-drop");
    assert_eq!(f.severity, Severity::Info);
    assert!(f.message.starts_with("V loses 23") && f.message.contains(" mV (4.6") && f.message.contains("100 % of the loss is in the 0.25 mm wide track on Top"), "{}", f.message);
    // 0.25 mm of 35 µm are 13.56 mil²: 0.048 · 10^0.44 · 13.56^0.725 = 0.875 A, and 0.78 mm for 2 A.
    let f = finding(&a, "track-current");
    assert!(f.message.contains("carries 2 A") && f.message.contains("Above 875 mA") && f.message.contains("0.8 mm wide would do"), "{}", f.message);
    assert_eq!((f.severity, &f.items), (Severity::Warning, &vec![format!("t:{id}")]));
    // More than the user finds acceptable.
    let strict = analyse(&b.project, &Options { drop: 3.0, ..options(1.0) }).unwrap();
    assert_eq!(finding(&strict, "largest-drop").severity, Severity::Warning);
    // Wide enough: only the drop is left to tell.
    b.board().tracks[0].width = 0.8;
    assert_eq!(codes(&b.run(1.0)), ["largest-drop"]);
}

#[test]
fn a_via_that_carries_too_much_and_a_track_in_a_plane_that_does_not() {
    let mut b = Bench::new(60.0, 30.0);
    b.source("J1", [5.0, 15.0], smd("1", 0.0, 0.0, 3.0, 3.0));
    b.load("U1", [55.0, 15.0], electura_core::Pad { side: electura_core::BoardSide::Bottom, ..smd("1", 0.0, 0.0, 3.0, 3.0) }, 3.0);
    b.zone(0, rect(0.0, 0.0, 35.0, 30.0));
    b.zone(1, rect(25.0, 0.0, 35.0, 30.0));
    let via = b.via(30.0, 15.0, 0.3);
    // A thin track inside the plane: the plane carries its current.
    let thin = b.track(0, 0.15, &[[5.0, 15.0], [30.0, 15.0]]);
    let a = b.run(1.0);
    let f = finding(&a, "via-current");
    assert_eq!(f.items, [format!("v:{via}")]);
    assert!(f.message.contains("carries 3 A") && f.message.contains("3 of them side by side"), "{}", f.message);
    assert!(!codes(&a).contains(&"track-current"));
    assert_eq!(a.carriers.iter().find(|c| c.item == format!("t:{thin}")).unwrap().current, None);
}

#[test]
fn a_load_that_no_copper_reaches_is_an_error_and_the_rest_is_solved() {
    let mut b = Bench::new(60.0, 30.0);
    b.source("J1", [5.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    b.load("U1", [25.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0), 0.1);
    b.load("U2", [45.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0), 0.2);
    b.track(0, 0.5, &[[5.0, 10.0], [25.0, 10.0]]);
    // 0.05 mm short of the pad.
    b.track(0, 0.5, &[[25.0, 10.0], [44.2, 10.0]]);
    let a = b.run(0.5);
    let f = finding(&a, "load-not-connected");
    assert!(f.severity == Severity::Error && f.message.contains("U2 pad 1") && f.message.contains("200 mA"), "{}", f.message);
    assert_eq!((a.loads[1].voltage, a.loads[1].drop), (None, None));
    assert!((a.sources[0].current - 0.1).abs() < 1e-6);
    // On the other side of the board, right above it.
    b.board().tracks[1].pts[1] = [45.0, 10.0];
    assert!(!codes(&b.run(0.5)).contains(&"load-not-connected"));
    b.board().tracks[1].layer = 1;
    assert!(codes(&b.run(0.5)).contains(&"load-not-connected"));
}

#[test]
fn a_long_list_of_loads_without_a_connection_is_cut_short() {
    let mut b = Bench::new(80.0, 20.0);
    b.source("J1", [5.0, 5.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    let names: Vec<String> = (1..=20).map(|i| format!("U{i}")).collect();
    for (i, name) in names.iter().enumerate() {
        b.load(name, [5.0 + 3.0 * i as f64, 15.0], smd("1", 0.0, 0.0, 1.0, 1.0), if i == 19 { 0.2 } else { 0.1 });
    }
    let a = b.run(0.5);
    let said: Vec<&Finding> = a.findings.iter().filter(|f| f.code == "load-not-connected").collect();
    assert_eq!(said.len(), 13);
    assert!(said[0].message.contains("U20 pad 1"), "the largest first: {}", said[0].message);
    assert!(said[12].message.starts_with("8 more pads with a load, 800 mA together") && said[12].items.len() == 8, "{:?}", said[12]);
    assert!(a.drop.is_none() && a.power == 0.0 && a.power.is_sign_positive());
}

/// What the interface draws from: here read back, it has every triangle, and the voltages of the pins.
#[test]
fn the_fields_have_the_whole_mesh() {
    let a = everything().run(1.0);
    let mut triangles = 0;
    for f in &a.fields {
        let mut points: Vec<[i32; 2]> = f.points.chunks(2).map(|p| [p[0], p[1]]).collect();
        for i in 1..points.len() {
            points[i] = [points[i][0] + points[i - 1][0], points[i][1] + points[i - 1][1]];
        }
        assert!(points.len() == f.volts.len() && points.iter().all(|p| (-9_000..70_000).contains(&p[0]) && (-9_000..70_000).contains(&p[1])));
        let (mut i, mut node, mut seen) = (0, 0, vec![false; points.len()]);
        while i < f.fans.len() {
            let rim = f.fans[i] as usize;
            let corners: Vec<usize> = f.fans[i + 1..i + 2 + rim].iter().map(|d| { node += d; node as usize }).collect();
            corners.iter().for_each(|&c| seen[c] = true);
            for w in corners[1..].windows(2) {
                let [m, p, q] = [points[corners[0]], points[w[0]], points[w[1]]].map(|p| p.map(i64::from));
                assert_ne!((p[0] - m[0]) * (q[1] - m[1]) - (p[1] - m[1]) * (q[0] - m[0]), 0);
                triangles += 1;
            }
            i += rim + 2;
        }
        assert!(seen.iter().all(|s| *s));
    }
    assert_eq!(triangles, a.triangles);
    let lowest = a.fields.iter().flat_map(|f| f.volts.iter().flatten()).min().unwrap();
    within(-f64::from(*lowest) * a.step, a.drop.unwrap().volts, 0.01, "lowest voltage");
}

/// Two tracks 0.1 mm apart, much closer than the triangles are large: the field says which is which.
#[test]
fn copper_on_both_sides_of_a_narrow_gap_is_told_apart() {
    let mut b = Bench::new(60.0, 20.0);
    b.source("J1", [5.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    b.load("U1", [5.0, 10.6], smd("1", 0.0, 0.0, 0.4, 0.2), 1.0);
    b.track(0, 0.2, &[[5.0, 10.0], [40.0, 10.0], [40.0, 10.3], [5.0, 10.3]]);
    b.board().tracks[0].pts = vec![[6.0, 10.0], [40.0, 10.0], [40.0, 10.3], [6.0, 10.3]];
    b.track(0, 0.2, &[[5.0, 10.0], [6.0, 10.0]]);
    let a = b.run(0.25);
    let shared = &a.fields[0].shared;
    assert!(shared.len() > 20, "{}", shared.len());
    for pair in shared.windows(2).filter(|w| w[1][0] == w[0][0] + 1 && w[0][1] < 35_000).take(20) {
        assert_ne!(pair[0][1..], pair[1][1..]);
    }
    assert!(shared.iter().any(|s| (9_900..10_100).contains(&s[2])) && shared.iter().any(|s| (10_200..10_400).contains(&s[2])));
}

/// The core counts islands with its own geometry; here they are counted by feeding one after the
/// other. A mesh much coarser than the gaps must not bridge them.
#[test]
fn copper_is_connected_where_the_core_says_so() {
    let mut b = everything();
    // Two pads in the plane that is cut in two, and one on its own.
    for (r, at) in [("T1", [14.0, 30.0]), ("T2", [6.0, 10.0]), ("T3", [57.0, 20.0]), ("T4", [42.0, 6.0])] {
        b.part(r, at, vec![smd("1", 0.0, 0.0, 0.5, 0.5)], &[pin("V", PinType::Passive)("1")], &[]);
    }
    b.board().tracks.iter_mut().find(|t| t.id == "s1").unwrap().pts = vec![[38.0, 1.0], [38.0, 39.0]];
    let names = netlist(&b.project);
    let islands = ratsnest(&b.project, &names).nets.iter().find(|n| n.name == "V").unwrap().islands;
    let mut left: Vec<String> = names.nets.iter().find(|n| n.name == "V").unwrap().nodes.iter().map(|n| n.reference.clone()).collect();
    let mut found = 0;
    while !left.is_empty() {
        let source = left.remove(0);
        found += 1;
        if left.is_empty() {
            break;
        }
        let mut p = b.project.clone();
        for reference in ["J1", "U1", "U2", "U3", "T1", "T2", "T3", "T4"] {
            let kind = if reference == source { Some(Kind::Source) } else { left.iter().any(|l| l == reference).then_some(Kind::Load) };
            give(&mut p, reference, "V", kind, 1.0, None).unwrap();
        }
        let a = analyse(&p, &options(0.25)).unwrap();
        left = a.loads.iter().filter(|l| l.voltage.is_none()).map(|l| l.reference.clone()).collect();
    }
    assert_eq!(found, islands);
    assert!(islands >= 3, "{islands}");
}

#[test]
fn sources_and_loads_are_properties_of_the_part() {
    let mut b = Bench::new(40.0, 40.0);
    let pads = |n: usize| (1..=n).map(|i| smd(&i.to_string(), i as f64 * 2.0, 0.0, 1.0, 1.0)).collect::<Vec<_>>();
    let (vdd, io, gnd) = (pin("+3V3", PinType::PowerIn), pin("+1V8", PinType::PowerIn), pin("GND", PinType::PowerIn));
    b.part("U1", [5.0, 5.0], pads(3), &[vdd("1"), gnd("2"), vdd("3")], &[]);
    b.part("U2", [5.0, 15.0], pads(3), &[vdd("1"), io("2"), gnd("3")], &[]);
    b.part("J1", [5.0, 25.0], pads(2), &[pin("+3V3", PinType::Passive)("1"), pin("GND", PinType::Passive)("2")], &[]);
    let p = &mut b.project;
    // One supply net: a plain number, as agreed for `Part.props.current`.
    give(p, "U1", "+3V3", Some(Kind::Load), 0.5, None).unwrap();
    assert_eq!(part(p, "U1").props["current"], "0.5");
    // What it gives back to ground beside it, and the first stays.
    give(p, "U1", "GND", Some(Kind::Load), -0.5, None).unwrap();
    assert_eq!(part(p, "U1").props["current"], "1,3=0.5; 2=-0.5");
    // Several supply nets, or some of the pins only: the pins are named.
    give(p, "U2", "+1V8", Some(Kind::Load), 0.2, None).unwrap();
    give(p, "J1", "+3V3", Some(Kind::Source), 3.3, Some(&["1"])).unwrap();
    assert_eq!((part(p, "U2").props["current"].as_str(), part(p, "J1").props["supply"].as_str()), ("2=0.2", "1=3.3"));
    let all = feeds(&netlist(p));
    assert_eq!(all.problems, vec![]);
    let of = |r: &str| all.feeds.iter().filter(|f| f.reference == r).map(|f| (f.net.as_str(), f.pins.join(" "), f.value)).collect::<Vec<_>>();
    assert_eq!(of("U1"), [("+3V3", "1 3".to_string(), 0.5), ("GND", "2".to_string(), -0.5)]);
    // From load to source, and gone again without a trace.
    give(p, "U1", "GND", None, 0.0, None).unwrap();
    give(p, "U1", "+3V3", Some(Kind::Source), 3.3, None).unwrap();
    assert_eq!((part(p, "U1").props.get("current"), part(p, "U1").props["supply"].as_str()), (None, "1,3=3.3"));
    give(p, "U1", "+3V3", None, 0.0, None).unwrap();
    assert_eq!(part(p, "U1").props.len(), 1, "only the footprint is left");
    assert!(give(p, "U1", "+1V8", Some(Kind::Load), 1.0, None).unwrap_err().contains("no pin on +1V8"));
    assert!(give(p, "U1", "+3V3", Some(Kind::Load), 1.0, Some(&["2"])).unwrap_err().contains("Pin 2 of U1 is not on +3V3"));
    assert!(give(p, "U9", "+3V3", None, 0.0, None).unwrap_err().contains("no part U9"));
}

#[test]
fn properties_that_say_nothing_usable_are_reported() {
    let mut b = everything();
    b.part("U7", [30.0, 25.0], vec![smd("1", 0.0, 0.0, 1.0, 1.0)], &[pin("V", PinType::Passive)("1")], &[("current", "much")]);
    b.part("U8", [30.0, 30.0], vec![smd("1", 0.0, 0.0, 1.0, 1.0)], &[pin("V", PinType::Passive)("1")], &[("current", "0.5")]);
    b.part("U9", [33.0, 30.0], vec![smd("1", 0.0, 0.0, 1.0, 1.0)], &[pin("V", PinType::PowerIn)("1")], &[("current", "1=9")]).dnp = true;
    let a = b.run(0.5);
    let said: Vec<&str> = a.findings.iter().filter(|f| f.code == "property").map(|f| f.message.as_str()).collect();
    assert!(said.len() == 2 && said[0].contains("'much' is not a number") && said[1].contains("no supply pin"), "{said:?}");
    assert!(finding(&a, "not-fitted").message.starts_with("U9 is not fitted"));
    assert!((a.sources[0].current - 4.0).abs() < 1e-3, "neither of the three draws anything");
}

#[test]
fn ground_takes_current_back() {
    let mut b = Bench::new(60.0, 20.0);
    b.source("J1", [5.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    b.load("U1", [45.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0), -1.0);
    b.track(0, 0.5, &[[5.0, 10.0], [45.0, 10.0]]);
    give(&mut b.project, "J1", "V", Some(Kind::Source), 0.0, None).unwrap();
    let a = b.run(1.0);
    let drop = a.drop.as_ref().unwrap();
    // 78 squares: 38.4 mV above the source.
    assert!((drop.volts + 0.0384).abs() < 4e-4 && drop.percent.is_none(), "{drop:?}");
    assert!((a.sources[0].current + 1.0).abs() < 1e-4);
    let said = &finding(&a, "largest-drop").message;
    assert!(said.contains("is 38") && said.contains("away from J1 pad 1"), "{said}");
}

#[test]
fn two_sources_share_and_different_ones_are_reported() {
    let mut b = Bench::new(60.0, 20.0);
    b.source("J1", [5.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    b.load("U1", [25.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0), 1.0);
    b.source("J2", [45.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    b.track(0, 0.5, &[[5.0, 10.0], [25.0, 10.0], [45.0, 10.0]]);
    let a = b.run(1.0);
    assert!(a.sources.iter().all(|s| (s.current - 0.5).abs() < 1e-3));
    assert_eq!(codes(&a), ["largest-drop"]);
    give(&mut b.project, "J2", "V", Some(Kind::Source), 4.9, None).unwrap();
    let a = b.run(1.0);
    let f = finding(&a, "sources-differ");
    assert!(f.message.contains("5 V at J1 pad 1 and 4.9 V at J2 pad 1"), "{}", f.message);
}

#[test]
fn what_is_missing_is_said_before_the_work_starts() {
    let mut b = Bench::new(40.0, 20.0);
    b.load("U1", [25.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0), 1.0);
    let why = |p: &Project, o: Options| Analyser::new(p, &o).err().unwrap();
    assert!(why(&b.project, options(1.0)).contains("V has no source"));
    assert!(why(&b.project, Options { net: "W".into(), ..Default::default() }).contains("no net 'W'"));
    b.source("J1", [5.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    assert!(why(&b.project, Options { rise: 0.0, ..options(1.0) }).contains("rise has to be from 1"));
    assert!(why(&Project::new("Empty"), options(1.0)).contains("no board"));
    give(&mut b.project, "U1", "V", None, 0.0, None).unwrap();
    assert!(why(&b.project, options(1.0)).contains("V has no load"));
}

#[test]
fn the_assumptions_name_their_sources() {
    let a = everything().run(0.5);
    let all = a.assumptions.join("\n");
    for what in ["20 °C all over", "58 MS/m", "Top 35 µm, Bottom 35 µm", "20 µm", "IPC-2221", "not from the standard", "rule of thumb", "about 2 %"] {
        assert!(all.contains(what), "{what} in\n{all}");
    }
}

/// The speed board of ARCHITECTURE §10, which the zones tests write:
///
/// ```text
/// cargo test --release -p electura-footprints --test kicad_zones speed -- --ignored
/// cargo test --release -p electura-sim --test use speed -- --ignored --nocapture
/// ```
///
/// Its ground is the largest net there is: two planes with a hole for everything else, and 472 pins.
#[test]
#[ignore]
fn speed() {
    let file = std::env::temp_dir().join("electura-kicad-tests").join("speed.electura");
    let mut p: Project = serde_json::from_str(&std::fs::read_to_string(&file).expect("run the zones test first")).unwrap();
    let names = netlist(&p);
    let mut parts: Vec<&str> = names.nets.iter().find(|n| n.name == "GND").unwrap().nodes.iter().map(|n| n.reference.as_str()).collect();
    parts.sort_unstable();
    parts.dedup();
    for (i, reference) in parts.iter().enumerate() {
        let (kind, value) = if i == 0 { (Kind::Source, 0.0) } else { (Kind::Load, -0.05) };
        assign(&mut p, &names, &Assignment { reference: reference.to_string(), net: "GND".into(), kind: Some(kind), value, pins: None }).unwrap();
    }
    std::fs::write(file.with_file_name("speed-sim.electura"), serde_json::to_string(&p).unwrap()).unwrap();
    let t = std::time::Instant::now();
    let a = analyse(&p, &Options { net: "GND".into(), ..Default::default() }).unwrap();
    let took = t.elapsed().as_secs_f64();
    println!("{took:.2} s, {} triangles, {} rounds, {} MB, {:?}", a.triangles, a.rounds, serde_json::to_string(&a).unwrap().len() / 1_000_000, a.drop);
    assert!(took < 5.0);
    let finer = analyse(&p, &Options { net: "GND".into(), fineness: 2.0, ..Default::default() }).unwrap();
    println!("finer: {} triangles, {:?}", finer.triangles, finer.drop);
    within(a.drop.unwrap().volts, finer.drop.unwrap().volts, 0.02, "largest drop");
}
