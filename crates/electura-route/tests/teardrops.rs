//! Teardrops on full boards: no distance is too small because of them.

mod crowded;

use crowded::crowded;
use electura_core::drc::{check, DrcReport};
use electura_core::netlist::netlist;
use electura_core::teardrop::teardrops;
use electura_core::Teardrops;
use electura_route::round;
use std::time::Instant;

/// What teardrops must not add to. Zones make way for them as for tracks, so that bridges to pads and
/// connections over a zone can change.
fn findings(r: &DrcReport) -> Vec<(String, String)> {
    let mut all: Vec<_> = r.issues.iter().filter(|i| !matches!(i.code.as_str(), "unrouted" | "track-dangling" | "thermal" | "zone-empty")).map(|i| (i.code.clone(), i.items.join(" "))).collect();
    all.sort();
    all
}

#[test]
fn they_never_make_a_finding() {
    for seed in 1..=4 {
        for arcs in [false, true] {
            let mut p = crowded(60, 400, seed);
            if arcs {
                let ids: Vec<String> = p.board.as_ref().unwrap().tracks.iter().map(|t| t.id.clone()).collect();
                round(&p, &netlist(&p), &ids, 1.0).unwrap().patch.apply(p.board.as_mut().unwrap());
            }
            let before = check(&p);
            for (curved, length) in [(false, 0.5), (true, 1.0)] {
                p.board.as_mut().unwrap().rules.teardrops = Some(Teardrops { curved, length, ..Default::default() });
                let count = teardrops(&p, &netlist(&p)).len();
                assert!(count > 20, "{count} teardrops");
                assert_eq!(findings(&before), findings(&check(&p)), "seed {seed}, arcs {arcs}, curved {curved}");
            }
        }
    }
}

/// `cargo test --release -p electura-route --test teardrops -- --ignored --nocapture`
#[test]
#[ignore = "only means something in a release build"]
fn speed() {
    let mut p = crowded(300, 2000, 1);
    for how in [None, Some(Teardrops::default()), Some(Teardrops { curved: true, ..Default::default() })] {
        p.board.as_mut().unwrap().rules.teardrops = how;
        let list = netlist(&p);
        let best = |f: &dyn Fn()| (0..7).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1e3 }).fold(f64::INFINITY, f64::min);
        let copper = best(&|| drop(electura_core::board::copper_items(&p, &list)));
        let whole = best(&|| drop(electura_core::drc::check_with(&p, &list)));
        println!("{} teardrops: copper {copper:.1} ms, check {whole:.1} ms", teardrops(&p, &list).len());
    }
}
