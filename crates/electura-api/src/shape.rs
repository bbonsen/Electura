//! The shape of the board: round and cut corners, arcs, and cut-outs of every shape.

use crate::args::{arg, change, opt, out, project};
use crate::{Area, Command};
use electura_core::shape::{cutout_rings, outline_ring, Drawn, Edit, Ring};
use electura_core::{Board, Project};
use serde::Deserialize;
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "shape.read",
            about: "{project, config?} or {rings: [{pts: [[x, y]], shape?: {corners?: [{at, fillet|chamfer}], arcs?: [{at, angle}]}}]} -> {rings: [{points, corners: [{cut?, size, most, middle}], sides: [{angle, radius?, length, middle, points}], circle?: {at, d}, slot?: {from, to, d}}]}: what closed lines look like with their round and cut corners and arcs. Of a project: the outline, then the cut-outs. `points` follow the curves within 0.002 mm; `size` is what a corner got, `most` what there is room for.",
            run: read,
        },
        Command {
            name: "shape.edit",
            about: "{project, config?, of: 'outline'|number of a cut-out, edits} -> {project, ring, …} or {ring: {pts, shape?}, edits} -> {ring, …}, with what shape.read says about it: change corners and sides. Edits, done in order: {do: 'fillet', radius, corners?}, {do: 'chamfer', length, corners?}, {do: 'sharp', corners?}, {do: 'arc', side, angle|radius|to: [x, y]}, {do: 'straight', side}, {do: 'insert', side, at: [x, y]}, {do: 'remove', corner}. Corners and sides count from 0, side i runs from corner i to the next; without `corners` all of them. Angles are in degrees, clockwise on screen.",
            run: edit,
        },
        Command {
            name: "shape.make",
            about: "{kind: 'circle', at: [x, y], d} or {kind: 'slot', from: [x, y], to: [x, y], d} or {kind: 'rect', from, to, radius?} -> {ring}, or with {project, config?} -> {project, of}: a round, a long or a rectangular cut-out. With a project it is added to the board; `of` is its number. Mounting holes are components with a hole as footprint; a round cut-out is milled.",
            run: make,
        },
    ],
    jobs: &[],
};

fn told(ring: Ring) -> Value {
    let mut v = json!({ "points": ring.points(), "corners": ring.corners(), "sides": ring.side_list() });
    if let Some((at, d)) = ring.circle() {
        v["circle"] = json!({ "at": at, "d": d });
    }
    if let Some((from, to, d)) = ring.slot() {
        v["slot"] = json!({ "from": from, "to": to, "d": d });
    }
    v
}

fn board(p: &mut Project) -> Result<&mut Board, String> {
    p.board.as_mut().ok_or_else(|| "the project has no board".into())
}

fn read(args: &Value) -> Result<Value, String> {
    if let Some(rings) = opt::<Vec<Drawn>>(args, "rings")? {
        return Ok(json!({ "rings": rings.iter().map(|r| told(r.ring())).collect::<Vec<_>>() }));
    }
    let mut p = project(args)?;
    let b = board(&mut p)?;
    Ok(json!({ "rings": std::iter::once(outline_ring(b)).chain(cutout_rings(b)).map(told).collect::<Vec<_>>() }))
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Which {
    Cutout(usize),
    Outline(String),
}

fn edit(args: &Value) -> Result<Value, String> {
    let edits: Vec<Edit> = arg(args, "edits")?;
    let apply = |ring: &mut Drawn| edits.iter().enumerate().try_for_each(|(i, e)| ring.edit(e).map_err(|m| format!("edit {}: {m}", i + 1)));
    let reply = |ring: &Drawn| {
        let mut v = told(ring.ring());
        v["ring"] = json!(ring);
        v
    };
    if let Some(mut ring) = opt::<Drawn>(args, "ring")? {
        apply(&mut ring)?;
        return Ok(reply(&ring));
    }
    let which: Which = arg(args, "of")?;
    let (changed, mut said) = change(args, |p| {
        let b = board(p)?;
        let ring = match &which {
            Which::Outline(name) if name == "outline" => {
                let mut ring = Drawn { pts: b.outline.clone(), shape: b.outline_shape.clone() };
                apply(&mut ring)?;
                b.set_outline(ring.clone());
                ring
            }
            Which::Outline(name) => return Err(format!("'of' is 'outline' or the number of a cut-out, not '{name}'")),
            Which::Cutout(i) => {
                let pts = b.cutouts.get(*i).ok_or_else(|| format!("there is no cut-out {i}: they are numbered from 0"))?.clone();
                let mut ring = Drawn { pts, shape: b.cutout_shapes.get(*i).cloned().unwrap_or_default() };
                apply(&mut ring)?;
                b.cutouts[*i] = ring.pts.clone();
                b.set_cutout_shape(*i, ring.shape.clone());
                ring
            }
        };
        Ok(reply(&ring))
    })?;
    said["project"] = out(&changed)?;
    Ok(said)
}

fn make(args: &Value) -> Result<Value, String> {
    let size = |v: f64| if v.is_finite() && v > 0.0 { Ok(v) } else { Err("'d' has to be larger than 0".to_string()) };
    let ring = match arg::<String>(args, "kind")?.as_str() {
        "circle" => Drawn::circle(arg(args, "at")?, size(arg(args, "d")?)?),
        "slot" => Drawn::slot(arg(args, "from")?, arg(args, "to")?, size(arg(args, "d")?)?),
        "rect" => {
            let (a, b): ([f64; 2], [f64; 2]) = (arg(args, "from")?, arg(args, "to")?);
            let (x1, y1, x2, y2) = (a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1]));
            if x1 == x2 || y1 == y2 {
                return Err("'from' and 'to' have to be opposite corners".into());
            }
            let mut ring = Drawn { pts: vec![[x1, y1], [x2, y1], [x2, y2], [x1, y2]], ..Default::default() };
            if let Some(r) = opt(args, "radius")? {
                ring.edit(&Edit::Fillet { corners: None, radius: Some(r), to: None, step: None })?;
            }
            ring
        }
        other => return Err(format!("'kind' is circle, slot or rect, not '{other}'")),
    };
    if args.get("project").is_none_or(Value::is_null) {
        return Ok(json!({ "ring": ring }));
    }
    let (changed, of) = change(args, |p| {
        let b = board(p)?;
        b.add_cutout(ring);
        Ok(b.cutouts.len() - 1)
    })?;
    Ok(json!({ "project": out(&changed)?, "of": of }))
}
