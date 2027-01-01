//! How long a step of the pointer takes on the speed board of ARCHITECTURE §10.

mod crowded;

use crowded::{crowded, Random};
use electura_core::netlist::netlist;
use electura_route::{round, Begin, How, Mode, Posture, Session};
use std::time::Instant;

/// `cargo test --release -p electura-route --test speed -- --ignored --nocapture`
#[test]
#[ignore = "only means something in a release build"]
fn a_step_on_the_speed_board() {
    steps(&crowded(300, 2000, 1), None);
}

/// The same with a radius of 1 mm wherever there is room for it.
#[test]
#[ignore = "only means something in a release build"]
fn a_step_among_arcs() {
    let mut p = crowded(300, 2000, 1);
    let ids: Vec<String> = p.board.as_ref().unwrap().tracks.iter().map(|t| t.id.clone()).collect();
    let r = round(&p, &netlist(&p), &ids, 1.0).unwrap();
    println!("{} arcs, {} corners with less", r.round, r.limited.len());
    r.patch.apply(p.board.as_mut().unwrap());
    steps(&p, Some(1.0));
}

fn steps(p: &electura_core::Project, radius: Option<f64>) {
    let list = netlist(p);
    let b = p.board.as_ref().unwrap();
    // The work is the same every time. The fastest of three counts, so that a computer that is busy
    // with something else does not make it look slow.
    let round = || {
        let mut r = Random(11);
        let (mut steps, mut starts): (Vec<f64>, Vec<f64>) = Default::default();
        let mut blocked = 0;
        for n in 0..400 {
            let t = &b.tracks[(r.below(b.tracks.len() as f64) as usize).min(b.tracks.len() - 1)];
            let at = t.pts[0];
            let clock = Instant::now();
            let session = if n % 3 == 0 { Session::drag(p, &list, &t.id, [(at[0] + t.pts[1][0]) / 2.0, (at[1] + t.pts[1][1]) / 2.0]) } else { Session::track(p, &list, &Begin { at, layer: t.layer, net: t.net.clone(), width: None }) };
            starts.push(clock.elapsed().as_secs_f64() * 1000.0);
            let Ok(mut s) = session else { continue };
            let mut to = at;
            // Every other one is moved fast.
            let far = if n % 2 == 0 { 2.0 } else { 12.0 };
            let dir = [r.below(far) - far / 2.0, r.below(far) - far / 2.0];
            for k in 0..12 {
                to = [to[0] + dir[0], to[1] + dir[1]];
                let how = How { mode: if n % 5 == 4 { Mode::Around } else { Mode::Push }, posture: Posture::Diagonal, exact: false, via: k == 11, radius };
                let clock = Instant::now();
                let step = s.step(to, &how);
                steps.push(clock.elapsed().as_secs_f64() * 1000.0);
                blocked += usize::from(step.blocked.is_some());
            }
        }
        (steps, starts, blocked)
    };
    let (mut steps, mut starts, blocked) = round();
    for _ in 0..2 {
        let again = round();
        assert_eq!((again.0.len(), again.2), (steps.len(), blocked));
        steps.iter_mut().zip(again.0).for_each(|(a, b)| *a = a.min(b));
        starts.iter_mut().zip(again.1).for_each(|(a, b)| *a = a.min(b));
    }
    steps.sort_by(f64::total_cmp);
    starts.sort_by(f64::total_cmp);
    let at = |v: &[f64], q: f64| v[((v.len() - 1) as f64 * q) as usize];
    println!("start: half within {:.1} ms, slowest {:.1} ms", at(&starts, 0.5), at(&starts, 1.0));
    println!("{} steps, {blocked} blocked: half within {:.2} ms, 95 of 100 within {:.2} ms, 99 within {:.2} ms, slowest {:.2} ms", steps.len(), at(&steps, 0.5), at(&steps, 0.95), at(&steps, 0.99), at(&steps, 1.0));
    assert!(at(&steps, 1.0) < 16.0);
}
