//! Round corners for tracks that are there already.

use crate::build::{patch, world, Patch};
use crate::curve::*;
use crate::path::Way;
use crate::session::WORK;
use crate::world::*;
use electura_core::netlist::Netlist;
use electura_core::Project;
use serde::Serialize;
use std::cell::Cell;

/// What came of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Round {
    pub patch: Patch,
    /// How many corners are round now.
    pub round: usize,
    /// Corners that had no room for the radius asked for.
    pub limited: Vec<Limited>,
    /// Tracks that are locked, and stay as they are.
    pub locked: Vec<String>,
}

/// Give the corners of tracks this radius, as far as there is room; 0 makes them sharp. Nothing else
/// is moved for it. Where something joins a track there is no corner to round.
pub fn round(project: &Project, netlist: &Netlist, ids: &[String], radius: f64) -> Result<Round, String> {
    let board = project.board.as_ref().ok_or("the project has no board")?;
    if !(radius.is_finite() && (0.0..=1000.0).contains(&radius)) {
        return Err("the radius has to be 0 or more".into());
    }
    let mut out = Round::default();
    let mut tracks = Vec::new();
    for id in ids {
        let n = board.tracks.iter().position(|t| t.id == *id).ok_or_else(|| format!("there is no track with the id '{id}'"))?;
        if board.tracks[n].locked { out.locked.push(id.clone()) } else { tracks.push(n) }
    }
    let mut w = world(project, netlist, &[])?;
    let mark = w.mark();
    let lines: Vec<Id> = w.all().filter(|(_, i)| !i.fixed && i.line().is_some_and(|l| l.sources.iter().any(|s| tracks.contains(s)))).map(|(id, _)| id).collect();
    for id in lines {
        w.relax(id);
        let Some(&(probe, ..)) = w.probes(id).first() else { continue };
        let line = w.get(id).line().expect("only lines").clone();
        let work = Cell::new(WORK);
        let (new, lost) = {
            let way = Way { w: &w, probe, solid: &|_| true, work: &work };
            let sharp = sharpen(&line.path(), &|_, _| true);
            let wants: Vec<Want> = sharp.wants.iter().map(|k| if (k.radius - radius).abs() < 1e-4 { *k } else { Want { radius, arc: None, ..*k } }).collect();
            let new = way.rounded(&sharp.pts, &wants, &sharp.rest, radius);
            let lost = !way.all_free(&new.pts);
            (new, lost)
        };
        if lost {
            // There is no room for the corners without their arcs.
            out.limited.extend(line.bows.iter().map(|b| Limited { at: b.arc.middle(), asked: radius, got: b.arc.radius }));
            if line.bows.is_empty() {
                out.limited.push(Limited { at: line.pts[line.pts.len() / 2], asked: radius, got: 0.0 });
            }
            continue;
        }
        let before = w.touching(id);
        let was = w.get(id).clone();
        if new.pts != line.pts {
            let mut item = was.clone();
            if let What::Line(l) = &mut item.what {
                (l.pts, l.bows, l.auto) = (new.pts.clone(), new.bows.clone(), false);
            }
            w.set(id, Some(item));
            let now = w.touching(id);
            if before.iter().any(|b| !now.contains(b)) {
                w.set(id, Some(was));
                out.limited.extend(new.bows.iter().map(|b| Limited { at: b.arc.middle(), asked: radius, got: 0.0 }));
                continue;
            }
        }
        out.round += new.bows.len();
        out.limited.extend(new.limited);
    }
    out.patch = patch(&w, mark);
    Ok(out)
}
