//! Placement and routing together: connects the placer and the router to
//! [`electura_core::cooptimise`]. With `config`, on the layout that configuration uses, as with
//! `place.run` and `autoroute.run`.

use crate::args::project;
use crate::{Area, JobKind};
use electura_autoroute::Router;
use electura_core::cooptimise::{Arrangement, Blocker, CoOptimiser, Open, Options, PlaceRequest, Places, Routes, Routing, Work};
use electura_core::job::{Budget, Job, Progress};
use electura_core::Project;
use electura_place::Placer;
use serde::Deserialize;
use serde_json::Value;

pub const AREA: Area = Area {
    commands: &[],
    jobs: &[JobKind {
        name: "autoboard.run",
        about: "{project, config?, place?: waiting|all|none, components?: [ref], within?: mm, drawn?, seed?, room?: 0..3, effort?} -> a proposal with {report: {routed, open: [{net, from, to, fromItem, toItem, why, blockers: [{item, text, at}]}], placed: [ref], unplaced: [ref], moved: [{ref, by, turned}], length, vias, arrangements, attempts}}: place the components that wait beside the board (or all, or none), route everything, and where a connection stays open move components by up to `within` mm (2 when not given, 0 for not at all) until it fits. Only `components` are placed or moved, when given. Locked components, tracks and vias stay, and so do tracks drawn by hand unless `drawn` is true. The preview is {components: [[ref, x, y, rot]], lines: [[layer, width, x1, y1, x2, y2]], vias: [[x, y, diameter]]}. Apply it with the same `config`.",
        start,
    }],
};

fn start(args: &Value) -> Result<Box<dyn Job>, String> {
    // Everything beside the project is optional and may be null.
    let given: serde_json::Map<String, Value> =
        ["place", "components", "within", "drawn", "seed", "room", "effort"].iter().filter_map(|k| Some((k.to_string(), args.get(k).filter(|v| !v.is_null())?.clone()))).collect();
    let options = Options::deserialize(Value::Object(given)).map_err(|e| format!("options: {e}"))?;
    Ok(Box::new(CoOptimiser::new(ThePlacer, TheRouter, &project(args)?, &options)?))
}

struct ThePlacer;
struct TheRouter;

/// A job of one of the two crates, and whether it is done.
struct Under<J> {
    job: J,
    done: bool,
}

impl<J: Job> Under<J> {
    fn new(job: J) -> Box<Under<J>> {
        Box::new(Under { job, done: false })
    }

    fn step(&mut self, budget: &Budget) -> Progress {
        let progress = self.job.step(budget);
        self.done = progress.done;
        progress
    }

    /// The job, brought to its end; `None` when it has nothing worth keeping.
    fn ended(mut self) -> Option<J> {
        if !self.done {
            self.job.cancel(true)?;
        }
        Some(self.job)
    }
}

impl Work<Arrangement> for Under<Placer> {
    fn step(&mut self, budget: &Budget) -> Progress {
        Under::step(self, budget)
    }

    fn end(self: Box<Self>) -> Option<Arrangement> {
        Some(Arrangement { project: self.ended()?.finish().proposal.project })
    }
}

impl Places for ThePlacer {
    fn place(&self, project: &Project, r: &PlaceRequest) -> Result<Box<dyn Work<Arrangement>>, String> {
        let options = electura_place::Options { components: Some(r.components.clone()), within: r.within, seed: r.seed, room: r.room, effort: r.effort, ..Default::default() };
        Ok(Under::new(Placer::new(project, &options)?))
    }
}

impl Work<Routing> for Under<Router> {
    fn step(&mut self, budget: &Budget) -> Progress {
        Under::step(self, budget)
    }

    fn end(self: Box<Self>) -> Option<Routing> {
        let routed = self.ended()?.finish();
        let blocker = |b: electura_autoroute::Blocker| Blocker { item: b.item, text: b.text, at: b.at };
        let open = routed.report.open.into_iter().map(|l| Open {
            net: l.net,
            from: l.from,
            to: l.to,
            from_item: l.from_item,
            to_item: l.to_item,
            from_layer: l.from_layer,
            to_layer: l.to_layer,
            why: l.why,
            blockers: l.blockers.into_iter().map(blocker).collect(),
        });
        Some(Routing { open: open.collect(), project: routed.proposal.project })
    }
}

impl Routes for TheRouter {
    fn route(&self, project: &Project, effort: f64) -> Result<Box<dyn Work<Routing>>, String> {
        Ok(Under::new(Router::new(project, &electura_autoroute::Options { effort, ..Default::default() })?))
    }
}
