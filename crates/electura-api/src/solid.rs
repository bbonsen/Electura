//! The board in three dimensions: bodies, collisions, meshes to look at, and STEP.
//!
//! What lies on the board is taken from the same plot as the fabrication files, so the view shows what
//! will be made. Meshes travel as base64: points as three 32-bit floats, normals as three signed bytes,
//! materials as one byte, triangles as three 32-bit numbers, all little-endian. Coordinates are
//! millimetres with y up and z = 0 at the underside of the board.
//!
//! Detailed models are files that the host finds by the names `solid.parts` gives, in KiCad's folder or
//! elsewhere. The job `solid.models` reads them; with their sizes `solid.parts` leaves out the simple
//! bodies and says where each model stands, so that a model is read and sent once however often it is
//! used. `export.step` takes the same files and puts them into ours as they are.

use crate::args::{arg, opt, out, project};
use crate::{Area, Command, JobKind};
use electura_core::board::{bottom_layer, rotate};
use electura_core::job::{Budget, Job, Progress};
use electura_core::netlist::{netlist, Netlist};
use electura_core::pour::{pour, PouredZone};
use electura_core::solid::collide::collisions;
use electura_core::solid::layers::{self, Hole, Plotted};
use electura_core::solid::mesh::Mesh;
use electura_core::solid::{body::Basis, model, parts, step, Material, Placed};
use electura_core::{Board, BoardComponent, BoardSide, Footprint, FootprintModel, Project};
use electura_fab::plot::{plot, Draw, LayerKind, Object, Plot, Side, Stamp};
use electura_fab::{base64, preset, set::file_name};
use electura_step::graft::Original;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, VecDeque};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "solid.parts",
            about: "The bodies on the board: {project, config?, mesh?, sizes?: {file: [lowest corner, highest corner]}} -> {parts: [{ref, side, footprint, height, basis, x, y, models?: [{file, at}]}], collisions: [{a, b, height, x, y, z, message}], files, notFitted, thickness}. basis says where a height comes from: model, given (the part's property `height`), name, usual or guess. files are the detailed models the board asks for; those in sizes are shown instead of bodies, with their x, y and z axis and their zero in at.",
            run: bodies,
        },
        Command {
            name: "footprint.models",
            about: "{footprint, component?} -> [{file, offset?, rotate?, scale?}]: the detailed models a footprint has, or this component of the board: chosen in Electura, from its KiCad file, or the one KiCad names like the footprint.",
            run: |a| out(model::models(&arg::<Footprint>(a, "footprint")?, opt::<BoardComponent>(a, "component")?.as_ref())),
        },
        Command {
            name: "export.step",
            about: "The board with its components as a STEP file for mechanical programs: {project, config?, date?, models?: {file: text}} -> {name, text, parts, notFitted, notes}. models are the STEP files of detailed models, which are taken over as they are.",
            run: export,
        },
    ],
    jobs: &[
        JobKind {
            name: "solid.board",
            about: "{project, config?} -> {thickness, box, layers: {laminate, copper, covered, inner, mask, silk}}: the board without components as meshes.",
            start: |args| Ok(Box::new(Building::new(project(args)?)?)),
        },
        JobKind {
            name: "solid.models",
            about: "{files: {file: text}} -> {models: {file: {points, normals, colors, triangles, palette, size, skipped} or {error}}}: STEP files of components as meshes, at their own zero. skipped counts faces that could not be read.",
            start: |args| Ok(Box::new(Reading { todo: arg::<BTreeMap<String, String>>(args, "files")?.into_iter().collect(), all: 0, done: Default::default() })),
        },
    ],
};

fn board(project: &Project) -> Result<&Board, String> {
    project.board.as_ref().ok_or_else(|| "The project has no board yet.".into())
}

fn mesh(m: &Mesh) -> Value {
    let points: Vec<u8> = m.points.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    let normals: Vec<u8> = m.normals.iter().flatten().map(|v| *v as u8).collect();
    let triangles: Vec<u8> = m.triangles.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    json!({ "points": base64::encode(&points), "normals": base64::encode(&normals), "materials": base64::encode(&m.materials), "triangles": base64::encode(&triangles) })
}

fn bodies(args: &Value) -> Result<Value, String> {
    let project = project(args)?;
    let board = board(&project)?;
    let sizes: BTreeMap<String, [[f64; 3]; 2]> = opt(args, "sizes")?.unwrap_or_default();
    let found = parts(&project, board, &netlist(&project), &|file| sizes.get(file).copied());
    let wanted = opt::<bool>(args, "mesh")?.unwrap_or(false);
    let mut all = Mesh::default();
    let mut list = Vec::new();
    for p in &found.placed {
        let mut part = json!({
            "ref": p.comp.reference, "side": p.comp.side, "footprint": p.comp.footprint, "x": p.comp.x, "y": p.comp.y,
            "height": p.body.height, "basis": p.body.basis,
        });
        if !p.models.is_empty() {
            part["models"] = p.models.iter().map(|m| json!({ "file": m.file, "at": matrix(p, m) })).collect();
        } else if wanted {
            let first = (all.points.len(), all.triangles.len());
            p.body.solids.iter().for_each(|s| all.solid(&p.place.solid(s)));
            part["points"] = json!([first.0, all.points.len()]);
            part["triangles"] = json!([first.1, all.triangles.len()]);
        }
        list.push(part);
    }
    let mut reply = json!({ "parts": list, "collisions": collisions(&found.placed), "files": found.files, "notFitted": found.not_fitted, "thickness": board.stackup.thickness });
    if wanted {
        reply["mesh"] = mesh(&all);
        reply["materials"] = Material::ALL.iter().map(|m| json!({ "color": m.color(), "metal": m.metal() })).collect();
    }
    Ok(reply)
}

/// The axes of a model as it lies on the board, as long as it is scaled, and its zero.
fn matrix(p: &Placed, m: &FootprintModel) -> [f64; 12] {
    let at = model::placement(m).within(&p.place);
    let axes = [at.x, at.y, at.z()];
    std::array::from_fn(|i| if i < 9 { axes[i / 3][i % 3] * m.scale[i / 3] } else { at.o[i - 9] })
}

/// Reads one model in each step.
struct Reading {
    todo: VecDeque<(String, String)>,
    all: usize,
    done: Map<String, Value>,
}

impl Job for Reading {
    fn step(&mut self, budget: &Budget) -> Progress {
        self.all = self.all.max(self.todo.len());
        while let Some((file, text)) = self.todo.pop_front() {
            let model = match electura_step::read(&text) {
                Ok(m) => {
                    let about = json!({ "palette": m.palette, "size": m.extent(), "skipped": m.skipped });
                    let mut v = mesh(&Mesh { points: m.points, normals: m.normals, materials: m.colors, triangles: m.triangles });
                    if let (Some(v), Value::Object(about)) = (v.as_object_mut(), about) {
                        let colors = v.remove("materials").unwrap_or_default();
                        v.insert("colors".into(), colors);
                        v.extend(about);
                    }
                    v
                }
                Err(e) => json!({ "error": e }),
            };
            self.done.insert(file, model);
            if budget.spent() {
                break;
            }
        }
        let left = self.todo.len();
        let done = left == 0;
        Progress {
            done,
            progress: 1.0 - left as f64 / self.all.max(1) as f64,
            message: format!("{} of {} models", self.all - left, self.all),
            result: done.then(|| json!({ "models": std::mem::take(&mut self.done) })),
            preview: None,
        }
    }

    fn cancel(&mut self, _: bool) -> Option<Value> {
        None
    }
}

// ---- what is plotted -----------------------------------------------------------------------------------

fn plotted(project: &Project, list: &Netlist, pours: &[PouredZone]) -> Result<Plot, String> {
    let layers = bottom_layer(board(project)?) + 1;
    plot(project, list, pours, preset::find("generic", layers)?.0)
}

fn draw(area: &mut layers::Area, objects: &[Object]) {
    for o in objects {
        match &o.draw {
            Draw::Line { pts, width } => area.lines(pts, *width),
            Draw::Path { path, width } => {
                let pts: Vec<[f64; 2]> = electura_core::shape::points_of(path).into_iter().chain(path.last().map(|p| p.to())).collect();
                area.lines(&pts, *width);
            }
            Draw::Area(a) => area.outline(&a.outline, &a.holes),
            Draw::Flash { at, stamp } => {
                let placed = |pts: &[[f64; 2]], rot: f64| -> Vec<[f64; 2]> {
                    let turned = pts.iter().map(|p| rotate(p[0], p[1], rot));
                    turned.map(|(x, y)| [at[0] + x, at[1] + y]).collect()
                };
                match stamp {
                    Stamp::Round { d } => area.grown(&[*at], d / 2.0),
                    Stamp::Rect { w, h, rot } => {
                        let (x, y) = (w / 2.0, h / 2.0);
                        area.outline(&placed(&[[-x, -y], [x, -y], [x, y], [-x, y]], *rot), &[]);
                    }
                    Stamp::Oval { w, h, rot } => {
                        let half = (w - h).abs() / 2.0;
                        let end = if w > h { [half, 0.0] } else { [0.0, half] };
                        area.grown(&placed(&[[-end[0], -end[1]], end], *rot), w.min(*h) / 2.0);
                    }
                    Stamp::Free(blobs) => {
                        for b in blobs {
                            let pts = placed(&b.pts, 0.0);
                            // Without a radius an outline may be of any shape.
                            if b.r <= 0.0 { area.outline(&pts, &[]) } else { area.grown(&pts, b.r) }
                        }
                    }
                }
            }
        }
    }
}

fn holes(plot: &Plot, vias: bool) -> Vec<Hole> {
    let used = plot.holes.iter().filter(|h| vias || !h.via);
    used.map(|h| {
        let [a, b] = h.slot.unwrap_or([h.at, h.at]);
        Hole { a, b, d: h.d, plated: h.plated, from: h.from, to: h.to }
    })
    .collect()
}

fn drawing(plot: &Plot) -> Plotted {
    let mut out = Plotted { holes: holes(plot, true), ..Default::default() };
    for layer in &plot.layers {
        let side = |s: Side| usize::from(s == Side::Bottom);
        match layer.kind {
            LayerKind::Copper(i) => {
                out.copper.resize_with(out.copper.len().max(i + 1), Default::default);
                draw(&mut out.copper[i], &layer.objects);
            }
            LayerKind::Mask(s) => draw(&mut out.openings[side(s)], &layer.objects),
            LayerKind::Silk(s) => draw(&mut out.silk[side(s)], &layer.objects),
            LayerKind::Paste(_) | LayerKind::Outline => {}
        }
    }
    out
}

/// Builds the board in three steps: the zones, the plot, the meshes.
struct Building {
    project: Project,
    pours: Option<Vec<PouredZone>>,
    drawing: Option<Plotted>,
}

impl Building {
    fn new(project: Project) -> Result<Building, String> {
        if board(&project)?.outline.len() < 3 {
            return Err("The board has no outline yet.".into());
        }
        // What can go wrong does so here, before the work.
        preset::find("generic", bottom_layer(board(&project)?) + 1)?;
        Ok(Building { project, pours: None, drawing: None })
    }

    fn meshes(&self, drawing: &Plotted) -> Option<Value> {
        let board = self.project.board.as_ref()?;
        let l = layers::layers(board, drawing);
        let e = electura_core::shape::bounds(board);
        Some(json!({
            "thickness": board.stackup.thickness,
            "box": [e[0], -e[3], e[2], -e[1]],
            "layers": { "laminate": mesh(&l.laminate), "copper": mesh(&l.copper), "covered": mesh(&l.covered), "inner": mesh(&l.inner), "mask": mesh(&l.mask), "silk": mesh(&l.silk) },
        }))
    }
}

impl Job for Building {
    fn step(&mut self, _: &Budget) -> Progress {
        let going = |progress: f64, message: &str| Progress { progress, message: message.into(), ..Default::default() };
        if let Some(drawing) = &self.drawing {
            return Progress { done: true, progress: 1.0, message: "The board is built".into(), result: self.meshes(drawing), preview: None };
        }
        let Some(pours) = &self.pours else {
            self.pours = Some(pour(&self.project));
            return going(0.3, "Drawing the layers");
        };
        // The one error a plot has, a project without a board, is out of the way.
        self.drawing = Some(plotted(&self.project, &netlist(&self.project), pours).map(|p| drawing(&p)).unwrap_or_default());
        going(0.5, "Building the board")
    }

    fn cancel(&mut self, _: bool) -> Option<Value> {
        None
    }
}

// ---- STEP ----------------------------------------------------------------------------------------------

fn export(args: &Value) -> Result<Value, String> {
    let project = project(args)?;
    let board = board(&project)?;
    if board.outline.len() < 3 {
        return Err("The board has no outline yet.".into());
    }
    let date: Option<String> = opt(args, "date")?;
    let list = netlist(&project);
    let files: BTreeMap<String, String> = opt(args, "models")?.unwrap_or_default();
    // A file that is no solid, or not a whole STEP file, is as good as none.
    let models: BTreeMap<&str, ([[f64; 3]; 2], Original)> = files.iter().filter_map(|(f, t)| Some((f.as_str(), (electura_step::read(t).ok()?.extent()?, Original::read(t).ok()?)))).collect();
    let found = parts(&project, board, &list, &|file| models.get(file).map(|m| m.0));
    // The holes do not depend on the copper of the zones.
    let holes = holes(&plotted(&project, &list, &[])?, false);
    let names: Vec<&str> = models.keys().copied().collect();
    let sources: Vec<(String, &dyn step::Source)> = models.iter().map(|(file, m)| (title(file), &m.1 as &dyn step::Source)).collect();
    // An assembly can shift and turn a part, but not stretch it.
    let scaled = |p: &Placed| p.models.iter().any(|m| m.scale != [1.0; 3]);
    let chosen = |p: &Placed| -> step::Models {
        let of = |m: &FootprintModel| Some((names.binary_search(&m.file.as_str()).ok()?, model::placement(m)));
        if scaled(p) { Vec::new() } else { p.models.iter().filter_map(of).collect() }
    };
    let text = step::assembly(&project.name, board, &holes, &found.placed, &sources, &chosen, date.as_deref());
    let mut notes = Vec::new();
    let of = |which: &dyn Fn(&Placed) -> bool| found.placed.iter().filter(|p| which(p)).map(|p| p.comp.reference.as_str()).collect::<Vec<_>>().join(", ");
    let stretched = of(&scaled);
    if !stretched.is_empty() {
        notes.push(format!("These have a simple body, because their model is not used at its own size: {stretched}."));
    }
    let without = of(&|p| p.models.is_empty());
    if !files.is_empty() && !without.is_empty() {
        notes.push(format!("These have a simple body, because there is no model for them: {without}."));
    }
    let guessed: Vec<&str> = found.placed.iter().filter(|p| p.body.basis == Basis::Guess).map(|p| p.comp.reference.as_str()).collect();
    if !guessed.is_empty() {
        notes.push(format!("The height of these is a guess; enter it as the property 'height' of the part: {}.", guessed.join(", ")));
    }
    let count = |s: BoardSide| found.placed.iter().filter(|p| p.comp.side == s).count();
    Ok(json!({
        "name": format!("{}.step", file_name(&project.name)),
        "text": text,
        "parts": { "top": count(BoardSide::Top), "bottom": count(BoardSide::Bottom) },
        "notFitted": out(&found.not_fitted)?,
        "notes": notes,
    }))
}

/// How a model is called in the file: by its name without the ending.
fn title(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.rsplit_once('.').map_or(name, |n| n.0).to_string()
}
