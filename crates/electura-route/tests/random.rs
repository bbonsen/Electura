//! Whatever is drawn, dragged or made longer: no new error of the design rule check, nothing that is
//! locked moves, and nothing that was joined comes apart.

#[path = "../../electura-autoroute/tests/common/mod.rs"]
mod boards;
mod crowded;

use boards::{board, board_mut, board_of, errors, with_plane, with_rules};
use electura_core::board::placed_pads;
use electura_core::drc::check;
use electura_core::netlist::netlist;
use electura_core::*;
use electura_route::{round, Begin, How, Mode, Posture, Session, Wish, P};

use crowded::Random;

fn index(r: &mut Random, n: usize) -> usize {
    (r.below(n as f64) as usize).min(n - 1)
}

/// A board as it is after automatic routing, with some of it locked.
fn routed(name: &str, r: &mut Random, arcs: bool) -> Project {
    let start = match name {
        "plane" => with_plane(board_of("sensor"), 1),
        "crowded" => crowded::crowded(40, 250, 3),
        "wide" => with_rules(board_of("logic"), 0.4, 0.35),
        _ => board_of(name),
    };
    let mut p = if name == "crowded" { start } else { electura_autoroute::route(&start, &Default::default()).unwrap().proposal.project };
    if arcs {
        // Each track with a radius of its own, as far as there is room.
        for id in board(&p).tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>() {
            if !board(&p).tracks.iter().any(|t| t.id == id) {
                continue;
            }
            let done = round(&p, &netlist(&p), &[id], r.pick(&[0.0, 0.3, 1.0, 1.0, 2.5, 8.0])).unwrap();
            done.patch.apply(board_mut(&mut p));
        }
        let many = board(&p).tracks.iter().filter(|t| !t.arcs.is_empty()).count();
        assert!(many * 4 > board(&p).tracks.len(), "only {many} of {} tracks have arcs", board(&p).tracks.len());
    }
    // Any two nets that have copper close to each other can be a pair.
    let all = starts(&p);
    for n in 0..6 {
        let (a, _, at) = &all[index(r, all.len())];
        let Some((c, ..)) = all.iter().find(|s| s.0 != *a && (s.2[0] - at[0]).hypot(s.2[1] - at[1]) < 3.0) else { continue };
        board_mut(&mut p).rules.pairs.push(DiffPair { name: format!("P{n}"), nets: [a.clone(), c.clone()], width: 0.2, gap: 0.12 + r.below(0.2) });
    }
    let b = board_mut(&mut p);
    for t in &mut b.tracks {
        t.locked = r.below(1.0) < 0.12;
    }
    for v in &mut b.vias {
        v.locked = r.below(1.0) < 0.12;
    }
    p
}

/// Places where something can begin: copper with a net.
fn starts(p: &Project) -> Vec<(String, usize, P)> {
    let b = board(p);
    let mut out: Vec<(String, usize, P)> = placed_pads(p, &netlist(p)).iter().filter(|p| !p.net.is_empty()).map(|p| (p.net.clone(), p.first_layer, [p.x, p.y])).collect();
    out.extend(b.vias.iter().map(|v| (v.net.clone(), v.from, [v.x, v.y])));
    out.extend(b.tracks.iter().filter(|t| t.pts.len() > 1).map(|t| {
        (t.net.clone(), t.layer, t.path()[0].middle())
    }));
    out
}

/// Errors of the design rule check, and the open connections of nets without an area of copper: one
/// that is cut off from its area by a track is not a fault of the track.
fn state(p: &Project) -> (Vec<String>, usize) {
    let report = check(p);
    let area = |net: &str| board(p).zones.iter().any(|z| z.net == net);
    (errors(&report), report.ratsnest.airwires.iter().filter(|a| !area(&a.net)).count())
}

struct Tally {
    steps: usize,
    blocked: usize,
    done: usize,
    changed: usize,
}

fn play(p: &mut Project, r: &mut Random, turns: usize, name: &str, arcs: bool) -> Tally {
    let mut tally = Tally { steps: 0, blocked: 0, done: 0, changed: 0 };
    let (known, mut open) = state(p);
    assert!(name == "crowded" || known.is_empty(), "{name}: {known:?}");
    for turn in 0..turns {
        let list = netlist(p);
        let before = p.clone();
        let b = board(p);
        let what = index(r, 12);
        let at = |r: &mut Random| -> P { [r.below(b.outline[2][0] + 4.0) - 2.0, r.below(b.outline[2][1] + 4.0) - 2.0] };
        let near = |r: &mut Random, c: P, by: f64| -> P { [c[0] + r.below(2.0 * by) - by, c[1] + r.below(2.0 * by) - by] };
        let (session, from) = match what {
            0..=1 => {
                let paired: Vec<_> = starts(p).into_iter().filter(|s| b.rules.pairs.iter().any(|p| p.nets.contains(&s.0))).collect();
                if paired.is_empty() {
                    continue;
                }
                let (net, layer, at) = paired[index(r, paired.len())].clone();
                (Session::pair(p, &list, &Begin { at, layer, net, width: None }), at)
            }
            2..=6 => {
                let (net, layer, at) = {
                    let all = starts(p);
                    all[index(r, all.len())].clone()
                };
                (Session::track(p, &list, &Begin { at, layer, net, width: None }), at)
            }
            7..=9 => {
                let t = &b.tracks[index(r, b.tracks.len())];
                let pts = t.points();
                let k = index(r, pts.len() - 1);
                let f = r.below(1.0);
                let at = [pts[k][0] + (pts[k + 1][0] - pts[k][0]) * f, pts[k][1] + (pts[k + 1][1] - pts[k][1]) * f];
                (Session::drag(p, &list, &t.id, at), at)
            }
            10 if !b.vias.is_empty() => {
                let v = &b.vias[index(r, b.vias.len())];
                (Session::drag(p, &list, &v.id, [v.x, v.y]), [v.x, v.y])
            }
            _ => {
                let t = &b.tracks[index(r, b.tracks.len())];
                (Session::tune(p, &list, &t.id, t.pts[0], &Wish { target: 10.0 + r.below(80.0), ..Default::default() }), t.pts[0])
            }
        };
        let Ok(mut s) = session else { continue };
        let targets = starts(p);
        for _ in 0..1 + index(r, 6) {
            let here = if what <= 6 { s.position().0[0] } else { from };
            let exact = what <= 6 && r.below(1.0) < 0.3;
            let to = if exact {
                targets[index(r, targets.len())].2
            } else if r.below(1.0) < 0.75 {
                near(r, here, 5.0)
            } else {
                at(r)
            };
            let how = How {
                mode: if r.below(1.0) < 0.75 { Mode::Push } else { Mode::Around },
                posture: r.pick(&[Posture::Diagonal, Posture::Straight]),
                exact,
                via: what <= 6 && r.below(1.0) < 0.2,
                radius: if arcs { r.pick(&[None, Some(0.4), Some(1.0), Some(3.0)]) } else { None },
            };
            let step = s.step(to, &how);
            tally.steps += 1;
            tally.blocked += usize::from(step.blocked.is_some());
            if let (Some(b), true) = (&step.blocked, std::env::var("WHY").is_ok()) {
                println!("{name} kind {what} {how:?} exact {exact}: {}", b.why);
            }
            if r.below(1.0) < 0.1 {
                s.back();
            } else if r.below(1.0) < 0.8 {
                s.place();
            }
        }
        let patch = s.finish();
        patch.apply(board_mut(p));
        tally.done += 1;
        tally.changed += usize::from(!patch.is_empty());
        let say = |why: &str| {
            let file = std::env::temp_dir().join("electura-route-fault.electura");
            std::fs::write(&file, serde_json::to_string(&before).unwrap()).unwrap();
            format!("{name}, turn {turn}, kind {what}: {why}; before: {}\n{patch:#?}", file.display())
        };
        if patch.is_empty() {
            continue;
        }
        let (now, left) = state(p);
        let new: Vec<&String> = now.iter().filter(|f| !known.contains(f)).collect();
        assert!(new.is_empty(), "{}", say(&format!("{new:#?}")));
        assert!(left <= open, "{}", say("came apart"));
        open = left;
        for t in board(&before).tracks.iter().filter(|t| t.locked) {
            assert!(board(p).tracks.contains(t), "{}", say(&format!("track {} is locked", t.id)));
        }
        for v in board(&before).vias.iter().filter(|v| v.locked) {
            assert!(board(p).vias.contains(v), "{}", say(&format!("via {} is locked", v.id)));
        }
        let ids: std::collections::BTreeSet<&str> = board(p).tracks.iter().map(|t| t.id.as_str()).chain(board(p).vias.iter().map(|v| v.id.as_str())).collect();
        assert_eq!(ids.len(), board(p).tracks.len() + board(p).vias.len(), "{}", say("an id is there twice"));
    }
    tally
}

fn through(name: &str, seed: u64, arcs: bool) {
    let turns = std::env::var("TURNS").ok().and_then(|t| t.parse().ok()).unwrap_or(40);
    let other: u64 = std::env::var("SEED").ok().and_then(|t| t.parse().ok()).unwrap_or(0);
    let mut r = Random(seed + 1000 * other);
    let mut p = routed(name, &mut r, arcs);
    let t = play(&mut p, &mut r, turns, name, arcs);
    println!("{name}: {} steps, {} blocked, {} finished, {} changed the board", t.steps, t.blocked, t.done, t.changed);
    // A router that refuses everything would pass all of the above. Many of these steps are aimed at
    // places nobody can get to, on the full boards close to half.
    assert!(t.blocked * 3 < t.steps * 2, "{} of {} steps were blocked", t.blocked, t.steps);
    assert!(t.changed * 5 > t.done, "only {} of {} changed the board", t.changed, t.done);
}

macro_rules! boards {
    ($($test:ident $name:literal $seed:literal)*) => {
        $(#[test] fn $test() { through($name, $seed, false); })*
        /// The same with arcs in the tracks that are there, and in what is drawn.
        mod with_arcs {
            $(#[test] fn $test() { super::through($name, $seed, true); })*
        }
    };
}

boards! {
    example "blinky" 1
    sensor "sensor" 2
    sensor_with_a_plane "plane" 3
    channels "channels" 4
    amplifier "amplifier" 5
    carrier "carrier" 6
    logic "logic" 7
    logic_with_wide_rules "wide" 8
    crowded_board "crowded" 9
}
