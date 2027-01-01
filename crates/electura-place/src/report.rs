//! What a placement has brought: numbers before and after, and the changes as a proposal.

use crate::area::{apart, Box4, BOTTOM, TOP};
use crate::engine::Engine;
use crate::num::{cross, dist, tidy};
use crate::problem::shifted;
use electura_core::board::footprint_box;
use electura_core::connectivity::ratsnest;
use electura_core::geom::{point_in_polygon, points_box};
use electura_core::netlist::{natural_cmp, Netlist};
use electura_core::proposal::{Change, Proposal};
use electura_core::{BoardSide, PadKind, Project};
use serde::{Deserialize, Serialize};

/// How good an arrangement is, by numbers that do not depend on how it came about.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Measures {
    /// Connections still to be routed, their length in millimetres, and how often two of different
    /// nets cross.
    pub connections: usize,
    pub length: f64,
    pub crossings: usize,
    /// Components not fully on the board.
    pub outside: usize,
    /// Pairs of components on the board that overlap.
    pub overlaps: usize,
}

/// A decoupling capacitor and the pin it serves.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Decoupling {
    pub cap: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub pin: String,
    pub net: String,
    /// It serves the whole part: close by is enough.
    pub bulk: bool,
    /// From the middle of its supply pad to the middle of the pin's pad, in millimetres.
    pub distance: f64,
}

/// A component that stays where it is, and why.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    #[serde(rename = "ref")]
    pub reference: String,
    pub why: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub before: Measures,
    pub after: Measures,
    /// Components that got a new place.
    pub placed: usize,
    /// Components for which there is no room.
    pub unplaced: Vec<String>,
    /// Components that were to be placed and cannot be.
    pub kept: Vec<Kept>,
    pub decoupling: Vec<Decoupling>,
}

/// The result of a placement: a proposal, and its report beside it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Placed {
    #[serde(flatten)]
    pub proposal: Proposal,
    pub report: Report,
}

/// Measure the board of a project.
pub fn measure(project: &Project, netlist: &Netlist) -> Measures {
    let Some(board) = &project.board else { return Measures::default() };
    let wires = ratsnest(project, netlist).airwires;
    let mut crossings = 0;
    for (i, a) in wires.iter().enumerate() {
        crossings += wires[i + 1..].iter().filter(|b| a.net != b.net && cross(a.from, a.to, b.from, b.to)).count();
    }
    let boxes: Vec<(Box4, u8)> = board
        .components
        .iter()
        .filter_map(|c| {
            let fp = project.footprints.get(&c.footprint)?;
            let b = footprint_box(fp)?;
            let at = |x: f64, y: f64| <[f64; 2]>::from(c.transform(x, y));
            let sides = if fp.pads.iter().any(|p| p.kind != PadKind::Smd) { TOP | BOTTOM } else if c.side == BoardSide::Bottom { BOTTOM } else { TOP };
            Some((points_box(&[at(b[0], b[1]), at(b[2], b[1]), at(b[2], b[3]), at(b[0], b[3])]), sides))
        })
        .collect();
    let outline = electura_core::shape::outline(board);
    let inside = |b: &Box4| {
        let near = |x: f64, y: f64| {
            // Corners exactly on the outline are inside.
            let m = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
            point_in_polygon([x + (m[0] - x) * 1e-6, y + (m[1] - y) * 1e-6], &outline)
        };
        near(b[0], b[1]) && near(b[2], b[1]) && near(b[2], b[3]) && near(b[0], b[3])
    };
    let on: Vec<&(Box4, u8)> = boxes.iter().filter(|(b, _)| inside(b)).collect();
    let mut overlaps = 0;
    for (i, (a, sa)) in on.iter().enumerate() {
        let lapping = |(b, sb): &&&(Box4, u8)| sa & sb != 0 && a[2].min(b[2]) - a[0].max(b[0]) > 1e-6 && a[3].min(b[3]) - a[1].max(b[1]) > 1e-6;
        overlaps += on[i + 1..].iter().filter(lapping).count();
    }
    let outside = if board.outline.len() < 3 { 0 } else { boxes.len() - on.len() };
    let length: f64 = wires.iter().map(|w| dist(w.from, w.to)).sum();
    Measures { connections: wires.len(), length: (length * 1000.0).round() / 1000.0, crossings, outside, overlaps }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [first @ .., last] if first.len() < 6 => format!("{} and {last}", first.join(", ")),
        _ => format!("{} and {} more", names[..5].join(", "), names.len() - 5),
    }
}

/// The arrangement of the engine as a proposal for the project.
pub fn placed(project: &Project, netlist: &Netlist, e: &Engine) -> Placed {
    let p = &e.p;
    let mut after = project.clone();
    let board = after.board.as_mut().expect("checked when the work began");

    // What found no room waits below the board, unless it is out of the way where it is.
    let bounds = p.region.bounds;
    let mut waiting_at = [bounds[0], bounds[3] + 4.0];
    for i in p.movable.iter().copied().filter(|&i| !e.on[i] && !p.items[i].placed) {
        waiting_at[1] = waiting_at[1].max(shifted(&p.items[i].geo[p.items[i].home_turn as usize].bounds, p.items[i].home)[3] + 1.5);
    }
    let mut unplaced: Vec<String> = Vec::new();
    for &i in &p.movable {
        let item = &p.items[i];
        let c = &mut board.components[item.comp];
        if e.on[i] {
            if e.at[i] != item.home || e.turn[i] != item.home_turn {
                (c.x, c.y) = (tidy(e.at[i][0]), tidy(e.at[i][1]));
                if e.turn[i] != item.home_turn {
                    c.rot = tidy((item.base + 90.0 * e.turn[i] as f64) % 360.0);
                }
            }
            continue;
        }
        unplaced.push(item.reference.clone());
        let here = [crate::engine::Move { item: i, at: item.home, turn: item.home_turn }];
        if item.placed && !e.legal(&here) {
            let b = item.geo[item.home_turn as usize].bounds;
            (c.x, c.y) = (tidy(waiting_at[0] - b[0]), tidy(waiting_at[1] - b[1]));
            waiting_at[0] += b[2] - b[0] + 1.5;
        }
    }
    unplaced.sort_by(|a, b| natural_cmp(a, b));

    let decoupling: Vec<Decoupling> = p
        .pairs
        .iter()
        .zip(&p.links)
        .filter(|(_, l)| e.on[l.cap] && e.on[l.part])
        .map(|(pair, l)| Decoupling {
            cap: pair.cap.clone(),
            reference: pair.part.clone(),
            pin: pair.pin.clone(),
            net: pair.net.clone(),
            bulk: pair.bulk,
            distance: tidy(dist(e.pin(p.items[l.cap].pins[l.cap_slot]), e.pin(p.items[l.part].pins[l.part_slot]))),
        })
        .collect();

    let old = &project.board.as_ref().expect("checked when the work began").components;
    let new = &after.board.as_ref().expect("still there").components;
    let mut moved: Vec<usize> = p.movable.iter().copied().filter(|&i| old[p.items[i].comp] != new[p.items[i].comp]).collect();
    moved.sort_by(|&a, &b| natural_cmp(&p.items[a].reference, &p.items[b].reference));
    let changes: Vec<Change> = moved
        .iter()
        .map(|&i| {
            let r = &p.items[i].reference;
            Change { id: format!("c:{r}"), kind: "move".into(), text: describe(e, i, &old[p.items[i].comp], &new[p.items[i].comp], &decoupling), items: vec![format!("c:{r}")] }
        })
        .collect();

    let before = measure(project, netlist);
    let now = if changes.is_empty() { before.clone() } else { measure(&after, netlist) };
    let report = Report {
        placed: changes.len().saturating_sub(unplaced.iter().filter(|r| changes.iter().any(|c| c.items[0][2..] == ***r)).count()),
        before,
        after: now,
        unplaced,
        kept: p.kept.iter().map(|(r, why)| Kept { reference: r.clone(), why: why.clone() }).collect(),
        decoupling,
    };
    let title = if report.placed == 0 { "Place components".to_string() } else { format!("Place {}", plural(report.placed, "component", "components")) };
    Placed { proposal: Proposal { title, summary: summary(&report), project: after, changes }, report }
}

fn describe(e: &Engine, i: usize, old: &electura_core::BoardComponent, new: &electura_core::BoardComponent, decoupling: &[Decoupling]) -> String {
    let item = &e.p.items[i];
    let r = &item.reference;
    if !e.on[i] {
        return format!("Move {r} beside the board: there is no room for it");
    }
    if let Some(d) = decoupling.iter().find(|d| d.cap == *r) {
        return format!("Place {r} at {} pin {} ({}), {:.1} mm away", d.reference, d.pin, d.net, d.distance);
    }
    if item.placed {
        let turned = (new.rot - old.rot).rem_euclid(360.0);
        let by = dist([old.x, old.y], [new.x, new.y]);
        return match (by > 1e-6, turned > 1e-6) {
            (true, true) => format!("Move {r} by {by:.1} mm and turn it {turned:.0}°"),
            (false, true) => format!("Turn {r} by {turned:.0}°"),
            _ => format!("Move {r} by {by:.1} mm"),
        };
    }
    // The nearest component it is connected to.
    let mut nearest: Option<(f64, usize)> = None;
    for &net in &item.nets {
        for &pin in &e.p.nets[net].pins {
            let j = e.p.pins[pin].item;
            // Ground is everywhere and says nothing.
            if j != i && e.on[j] && e.p.nets[net].weight >= 0.5 {
                let d = apart(&e.boxes[i], &e.boxes[j]);
                if nearest.is_none_or(|n| d < n.0) {
                    nearest = Some((d, j));
                }
            }
        }
    }
    match nearest {
        Some((d, j)) if d < 5.0 => format!("Place {r} next to {}", e.p.items[j].reference),
        _ => format!("Place {r} on the board"),
    }
}

fn summary(r: &Report) -> String {
    let mut out = Vec::new();
    if r.placed == 0 && r.unplaced.is_empty() {
        out.push("No better arrangement found; everything stays where it is.".to_string());
    } else {
        out.push(format!(
            "Connections {:.0} mm → {:.0} mm, crossings {} → {}.",
            r.before.length, r.after.length, r.before.crossings, r.after.crossings
        ));
    }
    let small: Vec<&Decoupling> = r.decoupling.iter().filter(|d| !d.bulk).collect();
    if !small.is_empty() {
        let near = small.iter().filter(|d| d.distance <= 3.0).count();
        out.push(format!("{near} of {} within 3 mm of the supply pin.", plural(small.len(), "decoupling capacitor", "decoupling capacitors")));
    }
    if !r.unplaced.is_empty() {
        out.push(format!("No room for {}: make the board larger or let go of something that is locked.", listed(&r.unplaced)));
    }
    let mut reasons: Vec<&str> = r.kept.iter().map(|k| k.why.as_str()).collect();
    reasons.dedup();
    reasons.sort();
    reasons.dedup();
    for why in reasons {
        let names: Vec<String> = r.kept.iter().filter(|k| k.why == why).map(|k| k.reference.clone()).collect();
        let (stay, why) = if names.len() == 1 { ("stays", why.to_string()) } else { ("stay", why.replace("it is", "they are").replace("to it", "to them").replace("its footprint is", "their footprints are")) };
        out.push(format!("{} {stay}: {why}.", listed(&names)));
    }
    out.join(" ")
}
