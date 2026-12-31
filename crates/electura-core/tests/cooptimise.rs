//! The game between placer and router, with stand-ins for both: what is kept, what is turned down, and
//! that nothing ends worse than it began. With the real ones: `electura-api/tests/autoboard.rs`.

use electura_core::cooptimise::*;
use electura_core::connectivity::ratsnest;
use electura_core::job::{Budget, Job, Progress};
use electura_core::netlist::netlist;
use electura_core::*;
use serde_json::Value;

/// Two pads, 1 mm each, 2 mm apart.
fn chip() -> Footprint {
    let pad = |number: &str, x: f64| Pad { number: number.into(), x, w: 1.0, h: 1.0, ..Default::default() };
    Footprint { id: "chip".into(), name: "chip".into(), pads: vec![pad("1", -1.0), pad("2", 1.0)], ..Default::default() }
}

/// Resistors with pins on the nets named, on a board of 40 by 20 mm.
fn project(parts: &[(&str, [&str; 2], [f64; 2])]) -> Project {
    let mut p = Project::new("Test");
    let pin = |number: &str, x: f64| Pin { number: number.into(), name: number.into(), x, ..Default::default() };
    p.symbols.insert("r".into(), Symbol { id: "r".into(), name: "R".into(), pins: vec![pin("1", -10.0), pin("2", 10.0)], ..Default::default() });
    p.footprints.insert("chip".into(), chip());
    let mut board = Board { outline: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]], ..Default::default() };
    for (i, (reference, nets, at)) in parts.iter().enumerate() {
        let y = 100.0 * i as f64;
        let id = format!("p{i}");
        p.sheets[0].parts.push(Part { id: id.clone(), symbol: "r".into(), reference: reference.to_string(), value: "1k".into(), y, unit: 1, ..Default::default() });
        for (net, x) in nets.iter().zip([-10.0, 10.0]) {
            p.sheets[0].labels.push(Label { id: format!("{id}{x}"), text: net.to_string(), x, y, kind: LabelKind::Global, ..Default::default() });
        }
        board.components.push(BoardComponent { reference: reference.to_string(), footprint: "chip".into(), x: at[0], y: at[1], ..Default::default() });
    }
    p.board = Some(board);
    p
}

fn board(p: &Project) -> &Board {
    p.board.as_ref().unwrap()
}

fn board_mut(p: &mut Project) -> &mut Board {
    p.board.as_mut().unwrap()
}

fn at(p: &Project, reference: &str) -> [f64; 3] {
    let c = board(p).components.iter().find(|c| c.reference == reference).unwrap();
    [c.x, c.y, c.rot]
}

fn open(p: &Project) -> usize {
    ratsnest(p, &netlist(p)).unrouted
}

/// Work that takes a few steps and has its result from the start.
struct Slow<T>(Option<T>, u32);

impl<T: Send> Work<T> for Slow<T> {
    fn step(&mut self, budget: &Budget) -> Progress {
        while self.1 > 0 {
            self.1 -= 1;
            if budget.spent() {
                break;
            }
        }
        Progress { done: self.1 == 0, progress: 1.0 / (1.0 + self.1 as f64), message: "working".into(), ..Default::default() }
    }

    fn end(self: Box<Self>) -> Option<T> {
        self.0
    }
}

type Change = fn(&mut Project);

/// Puts what it is asked to place in a row on the board; `also` is what it does beyond that.
struct Rows(Change);

impl Places for Rows {
    fn place(&self, project: &Project, request: &PlaceRequest) -> Result<Box<dyn Work<Arrangement>>, String> {
        let mut project = project.clone();
        assert!(board(&project).tracks.iter().all(|t| !t.auto || t.locked), "the placer sees no tracks that may change");
        if request.within.is_none() {
            for (i, r) in request.components.iter().enumerate() {
                let c = board_mut(&mut project).components.iter_mut().find(|c| c.reference == *r).unwrap();
                assert!(!c.locked);
                (c.x, c.y) = (5.0 + 6.0 * i as f64, 5.0 + request.seed as f64);
            }
        }
        (self.0)(&mut project);
        Ok(Box::new(Slow(Some(Arrangement { project }), 5)))
    }
}

/// Connects the pads of net A directly, if `can` says so for the board; `also` as above.
struct Direct(fn(&Project) -> bool, Change);

impl Routes for Direct {
    fn route(&self, project: &Project, _: f64) -> Result<Box<dyn Work<Routing>>, String> {
        let mut project = project.clone();
        board_mut(&mut project).tracks.retain(|t| !t.auto || t.locked);
        let wires = ratsnest(&project, &netlist(&project)).airwires;
        let mut left = Vec::new();
        for (i, a) in wires.into_iter().enumerate() {
            if (self.0)(&project) {
                board_mut(&mut project).tracks.push(Track { id: format!("a{i}"), net: a.net, layer: 0, width: 0.25, pts: vec![a.from, a.to], auto: true, ..Default::default() });
            } else {
                left.push(Open { net: a.net, from: a.from, to: a.to, why: "No.".into(), ..Default::default() });
            }
        }
        (self.1)(&mut project);
        Ok(Box::new(Slow(Some(Routing { project, open: left }), 5)))
    }
}

const NOTHING: Change = |_| {};

/// R1 and R2 on net A, R3 a little below the straight line between them.
fn three() -> Project {
    project(&[("R1", ["X", "A"], [5.0, 10.0]), ("R2", ["A", "Y"], [15.0, 10.0]), ("R3", ["V", "W"], [10.0, 12.0])])
}

fn run(p: &Project, options: Options, placer: Rows, router: Direct) -> Outcome {
    let result = CoOptimiser::new(placer, router, p, &options).unwrap().finish();
    let after = &result.proposal.project;
    assert!(open(after) <= open(p));
    assert_eq!(open(after), result.report.open.len());
    // What is shown is what the list of changes makes of the project.
    assert_eq!(proposal::apply(p, &result.proposal, None, Some(p)).unwrap().project, *after);
    result
}

#[test]
fn a_component_moves_only_when_that_helps() {
    let p = three();
    let free = run(&p, Options::default(), Rows(NOTHING), Direct(|_| true, NOTHING));
    assert_eq!((open(&free.proposal.project), free.report.moved.len(), free.report.attempts), (0, 0, 0));
    assert_eq!(free.proposal.summary, "Everything is connected. 8 mm of new track.");
    // A way opens once R3 has gone half a millimetre further down.
    let tight = run(&p, Options::default(), Rows(NOTHING), Direct(|p| at(p, "R3")[1] >= 12.5, NOTHING));
    assert_eq!(open(&tight.proposal.project), 0);
    assert_eq!(tight.report.moved.iter().map(|m| m.reference.as_str()).collect::<Vec<_>>(), ["R3"]);
    assert!(tight.report.moved[0].by <= 2.0);
    assert!(tight.proposal.summary.contains("R3 was moved by"), "{}", tight.proposal.summary);
}

#[test]
fn no_further_than_allowed_and_nothing_that_is_locked() {
    let p = three();
    let needs = |far: f64| Options { within: far, ..Default::default() };
    let far: fn(&Project) -> bool = |p| at(p, "R3")[1] >= 13.4;
    for (options, solved) in [(needs(2.0), true), (needs(1.0), false), (needs(0.0), false)] {
        let r = run(&p, options.clone(), Rows(NOTHING), Direct(far, NOTHING));
        assert_eq!(open(&r.proposal.project) == 0, solved, "{options:?}");
        assert_eq!(r.proposal.changes.is_empty(), !solved);
        if !solved {
            assert_eq!(r.proposal.project, p);
            assert_eq!(r.report.open[0].why, "No.", "the reasons are those for the board as it is");
        }
    }
    let mut locked = p.clone();
    board_mut(&mut locked).components[2].locked = true;
    let chosen = Options { components: Some(vec!["R1".into()]), ..Default::default() };
    for (p, options) in [(&locked, Options::default()), (&p, chosen)] {
        let r = run(p, options, Rows(NOTHING), Direct(far, NOTHING));
        assert_eq!((at(&r.proposal.project, "R3"), open(&r.proposal.project)), (at(p, "R3"), 1));
    }
}

/// Whatever a placer or router comes up with: a board with a new fault, or on which something is not
/// as it was that must be, is not taken.
#[test]
fn boards_with_faults_or_with_changes_nobody_asked_for_are_turned_down() {
    let mut p = three();
    let b = board_mut(&mut p);
    b.components[2].locked = true;
    b.tracks.push(Track { id: "t1".into(), net: "V".into(), width: 0.25, pts: vec![[9.0, 12.0], [9.0, 15.0]], ..Default::default() });
    let wrong: [Change; 6] = [
        |p| board_mut(p).components[2].x += 0.1,
        |p| board_mut(p).tracks.retain(|t| t.id != "t1"),
        |p| board_mut(p).tracks[0].width = 0.3,
        |p| board_mut(p).rules.clearance = 0.1,
        |p| board_mut(p).components[0].side = BoardSide::Bottom,
        // Too close to R3.
        |p| board_mut(p).tracks.push(Track { id: "a9".into(), net: "A".into(), width: 0.25, pts: vec![[6.0, 10.0], [8.4, 12.0]], auto: true, ..Default::default() }),
    ];
    for (i, change) in wrong.into_iter().enumerate() {
        let r = run(&p, Options::default(), Rows(NOTHING), Direct(|_| true, change));
        assert_eq!(r.proposal.changes, [], "case {i}");
        assert_eq!(r.proposal.project, p, "case {i}");
    }
}

#[test]
fn what_waits_is_placed_and_the_rest_stays() {
    let mut p = three();
    let b = board_mut(&mut p);
    (b.components[1].x, b.components[1].y) = (15.0, 40.0);
    let r = run(&p, Options::default(), Rows(NOTHING), Direct(|_| true, NOTHING));
    assert_eq!((r.report.placed.as_slice(), r.report.moved.len(), open(&r.proposal.project)), (&["R2".to_string()][..], 0, 0));
    assert_eq!((at(&r.proposal.project, "R1"), at(&r.proposal.project, "R3")), (at(&p, "R1"), at(&p, "R3")));
    assert_eq!(r.proposal.title, "Place 1 component and route 1 connection");
    // R2 and the track to it are one change.
    assert_eq!(r.proposal.changes.len(), 1);
    assert_eq!(r.proposal.changes[0].text, "Place R2 and route A: 1 connection, 4.5 mm");
}

#[test]
fn another_arrangement_when_the_first_one_leads_nowhere() {
    let mut p = three();
    board_mut(&mut p).components.iter_mut().for_each(|c| c.y += 40.0);
    // The second seed puts them a millimetre lower.
    let r = run(&p, Options { within: 0.0, ..Default::default() }, Rows(NOTHING), Direct(|p| at(p, "R1")[1] >= 7.0, NOTHING));
    assert_eq!((r.report.arrangements, r.report.placed.len(), open(&r.proposal.project)), (2, 3, 0));
}

/// Placing everything anew has to be better to be proposed.
#[test]
fn a_board_that_is_done_is_given_up_for_a_better_one_only() {
    let p = three();
    let done = run(&p, Options::default(), Rows(NOTHING), Direct(|_| true, NOTHING)).proposal.project;
    let all = Options { place: Place::All, ..Default::default() };
    let closer = run(&done, all.clone(), Rows(NOTHING), Direct(|_| true, NOTHING));
    assert_eq!((closer.report.placed.len(), open(&closer.proposal.project)), (3, 0));
    assert!(closer.report.length < 8.0);
    let apart = run(&done, all, Rows(|p| board_mut(p).components[1].x = 30.0), Direct(|_| true, NOTHING));
    assert_eq!((&apart.proposal.changes, &apart.proposal.project), (&Vec::new(), &done));
    assert_eq!(apart.proposal.summary, "Everything is placed and connected already, and nothing better was found.");
}

#[test]
fn what_was_drawn_by_hand_is_changed_only_when_allowed_and_stays_the_users_where_it_is_not() {
    let mut p = three();
    // To R3, which therefore stays; and the user's own track on another net.
    let own = |id: &str, net: &str, pts: Vec<[f64; 2]>| Track { id: id.into(), net: net.into(), width: 0.25, pts, ..Default::default() };
    board_mut(&mut p).tracks = vec![own("t1", "V", vec![[9.0, 12.0], [9.0, 15.0]])];
    let needs: fn(&Project) -> bool = |p| at(p, "R3")[1] >= 12.5;
    let kept = run(&p, Options::default(), Rows(NOTHING), Direct(needs, NOTHING));
    assert_eq!((at(&kept.proposal.project, "R3"), open(&kept.proposal.project)), (at(&p, "R3"), 1));
    let allowed = Options { drawn: true, ..Default::default() };
    let changed = run(&p, allowed.clone(), Rows(NOTHING), Direct(needs, NOTHING));
    assert_eq!(open(&changed.proposal.project), 0);
    assert!(board(&changed.proposal.project).tracks.iter().all(|t| t.auto));
    // A router that leaves it alone leaves it as it was.
    let put_back: Change = |p| board_mut(p).tracks.push(Track { id: "t1".into(), net: "V".into(), width: 0.25, pts: vec![[9.0, 12.0], [9.0, 15.0]], auto: true, ..Default::default() });
    let left = run(&p, allowed, Rows(NOTHING), Direct(|_| true, put_back));
    assert_eq!(board(&left.proposal.project).tracks[0], board(&p).tracks[0]);
}

#[test]
fn in_steps_of_any_size_and_stopped_at_any_time() {
    let mut p = three();
    board_mut(&mut p).components[1].y = 40.0;
    let new = || CoOptimiser::new(Rows(NOTHING), Direct(|p| at(p, "R3")[1] >= 12.5, NOTHING), &p, &Options::default()).unwrap();
    let whole = serde_json::to_value(new().finish()).unwrap();
    for pieces in [1, 3, 1000] {
        let (mut job, mut last) = (new(), 0.0);
        let result = loop {
            let s = job.step(&Budget::pieces(pieces));
            assert!(s.progress >= last && s.progress <= 1.0, "{} after {last}", s.progress);
            assert!(!s.message.is_empty());
            last = s.progress;
            if s.done {
                break s.result.unwrap();
            }
        };
        assert_eq!(result, whole);
    }
    let mut seen = 0;
    for steps in 0..200 {
        let mut job = new();
        if (0..steps).any(|_| job.step(&Budget::pieces(1)).done) {
            break;
        }
        seen += 1;
        if let Some(result) = job.cancel(true) {
            let after: Project = serde_json::from_value(result["project"].clone()).unwrap();
            assert!(open(&after) <= open(&p) && !result["changes"].as_array().unwrap().is_empty());
        }
    }
    assert!(seen > 10);
    assert_eq!(new().cancel(false), None::<Value>);
}

#[test]
fn what_cannot_be_done_is_said_in_words() {
    let error = |p: &Project, o: Options| CoOptimiser::new(Rows(NOTHING), Direct(|_| true, NOTHING), p, &o).err().unwrap();
    let mut none = three();
    none.board = None;
    assert!(error(&none, Options::default()).contains("no board yet"));
    assert!(error(&three(), Options { components: Some(vec!["R9".into()]), ..Default::default() }).contains("no component 'R9'"));
    assert!(error(&three(), Options { within: f64::NAN, ..Default::default() }).contains("millimetres"));
    assert!(error(&three(), Options { effort: 0.0, ..Default::default() }).contains("effort"));
}
