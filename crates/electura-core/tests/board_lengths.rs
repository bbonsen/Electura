//! Nets of equal length and the gap within differential pairs.

mod board_common;

use board_common::*;
use electura_core::lengths::{matched, of_net};
use electura_core::*;

/// Two nets side by side from A to B, 0.15 mm apart, the second with a detour of 2 mm.
fn pair() -> Design {
    let mut d = Design::new();
    d.add("A", "R", 10.0, 10.0, &[("1", ""), ("2", "P")]);
    d.add("B", "R", 40.0, 10.0, &[("1", "P"), ("2", "")]);
    d.add("C", "R", 10.0, 14.0, &[("1", ""), ("2", "N")]);
    d.add("D", "R", 40.0, 14.0, &[("1", "N"), ("2", "")]);
    d.track("P", 0, 0.2, &[[10.8, 10.0], [39.2, 10.0]]);
    d.track("N", 0, 0.2, &[[10.8, 14.0], [15.0, 14.0], [15.0, 13.0], [30.0, 13.0], [30.0, 14.0], [39.2, 14.0]]);
    d
}

fn pads(d: &Design) -> Vec<board::PlacedPad> {
    board::placed_pads(&d.project, &netlist::netlist(&d.project))
}

#[test]
fn a_net_is_as_long_as_its_tracks_and_the_way_through_its_vias() {
    let mut d = pair();
    let p = pads(&d);
    assert!(near(of_net(d.board(), &p, "P"), 28.4));
    assert!(near(of_net(d.board(), &p, "N"), 30.4));
    // To the back and there again: twice through the board, which is 1.6 mm thick.
    d.board().tracks[0].pts = vec![[10.8, 10.0], [20.0, 10.0]];
    d.via("P", 20.0, 10.0);
    d.track("P", 1, 0.2, &[[20.0, 10.0], [30.0, 10.0]]);
    d.via("P", 30.0, 10.0);
    d.track("P", 0, 0.2, &[[30.0, 10.0], [39.2, 10.0]]);
    assert!(near(of_net(d.board(), &p, "P"), 28.4 + 3.2));
    // One that joins nothing on another layer adds nothing.
    d.via("P", 35.0, 10.0);
    assert!(near(of_net(d.board(), &p, "P"), 28.4 + 3.2));
}

#[test]
fn nets_that_are_to_be_equally_long_are_held_against_the_longest_or_the_target() {
    let mut d = pair();
    d.board().rules.lengths = vec![LengthRule { nets: vec!["P".into(), "N".into()], target: None, tolerance: 0.5 }];
    let report = d.drc();
    let found = one(&report, "length");
    assert_eq!(found.message, "P is 2.00 mm shorter than the 30.40 mm asked for; 0.50 mm are allowed.");
    assert_eq!(found.severity, netlist::Severity::Warning);
    assert_eq!(found.items, ["t1"]);
    d.board().rules.lengths[0].tolerance = 2.0;
    assert!(of(&d.drc(), "length").is_empty());
    d.board().rules.lengths[0] = LengthRule { nets: vec!["P".into(), "N".into()], target: Some(28.4), tolerance: 0.1 };
    assert_eq!(one(&d.drc(), "length").message, "N is 2.00 mm longer than the 28.40 mm asked for; 0.10 mm are allowed.");
    let p = pads(&d);
    assert_eq!(matched(d.board(), &p)[0].nets.iter().map(|n| n.ok).collect::<Vec<_>>(), [true, false]);
    // As long as a net is open there is no length to judge.
    d.board().tracks.pop();
    assert!(of(&d.drc(), "length").is_empty());
}

#[test]
fn within_a_pair_its_own_gap_counts() {
    let mut d = Design::new();
    d.add("A", "R", 10.0, 10.0, &[("1", "P"), ("2", "")]);
    d.add("B", "R", 10.0, 20.0, &[("1", "N"), ("2", "")]);
    d.add("C", "R", 10.0, 30.0, &[("1", "X"), ("2", "")]);
    d.track("P", 0, 0.2, &[[20.0, 10.0], [40.0, 10.0]]);
    d.track("N", 0, 0.2, &[[20.0, 10.32], [40.0, 10.32]]);
    assert!(one(&d.drc(), "clearance").message.contains("the rule is 0.20 mm"));
    d.board().rules.pairs = vec![DiffPair { name: "D".into(), nets: ["P".into(), "N".into()], width: 0.2, gap: 0.12 }];
    assert!(of(&d.drc(), "clearance").is_empty());
    // Closer than the pair allows, and next to any other net, it is an error still.
    d.board().tracks[1].pts.iter_mut().for_each(|p| p[1] = 10.3);
    assert_eq!(one(&d.drc(), "clearance").message, "Track on P is 0.10 mm from a track on N; the pair asks for 0.12 mm.");
    d.board().tracks[1].net = "X".into();
    assert!(one(&d.drc(), "clearance").message.contains("the rule is 0.20 mm"));
    // A wider gap than the clearance is what the pair is drawn with, not a rule of its own.
    d.board().tracks[1].net = "N".into();
    d.board().rules.pairs[0].gap = 0.5;
    assert!(one(&d.drc(), "clearance").message.contains("the rule is 0.20 mm"));
}
