//! The board as layers of flashes, lines and areas: what the writers turn into files.
//!
//! Positions are board coordinates, millimetres with y down. Copper of zones comes in from outside
//! ([`electura_core::pour::pour`]) and is drawn as it is, outlines with their holes.

use std::collections::BTreeMap;

use electura_core::board::{bottom_layer, component_box, component_pads, pad_nets, rotate, PlacedPad, Shape};
use electura_core::geom::{box_gap, overlaps_polygon, point_in_polygon, points_box, self_intersects, signed_area2};
use electura_core::netlist::Netlist;
use electura_core::pour::{Area, PouredZone};
use electura_core::shape::{self, Piece};
use electura_core::teardrop;
use electura_core::{Board, BoardComponent, BoardSide, Fill, Graphic, PadKind, PadShape, Project};

use crate::font;
use crate::preset::{Preset, UnplatedSlots};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayerKind {
    /// Copper layer, 0 at the top.
    Copper(usize),
    Mask(Side),
    Paste(Side),
    Silk(Side),
    Outline,
}

/// [`BoardSide`] with an order, so that it can be a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Top,
    Bottom,
}

impl From<BoardSide> for Side {
    fn from(s: BoardSide) -> Self {
        if s == BoardSide::Bottom {
            Side::Bottom
        } else {
            Side::Top
        }
    }
}

/// What a flash or line is for; the names are those of Gerber's aperture functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Use {
    ViaPad,
    ComponentPad,
    SmdPad,
    Conductor,
    Material,
    Profile,
}

/// An outline grown by a radius; unlike [`Shape`] it need not be convex when the radius is 0.
pub type Blob = Shape;

#[derive(Clone, Debug, PartialEq)]
pub enum Stamp {
    Round { d: f64 },
    /// Width, height, and the turn clockwise on screen.
    Rect { w: f64, h: f64, rot: f64 },
    Oval { w: f64, h: f64, rot: f64 },
    /// The union of blobs around the point of the flash.
    Free(Vec<Blob>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Flash { at: [f64; 2], stamp: Stamp },
    Line { pts: Vec<[f64; 2]>, width: f64 },
    /// Lines and arcs, each from where the one before it ends.
    Path { path: Vec<Piece>, width: f64 },
    Area(Area),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub draw: Draw,
    pub used: Use,
    pub net: Option<String>,
    /// Component and pad number.
    pub pin: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub kind: LayerKind,
    pub objects: Vec<Object>,
}

/// A drilled or routed hole.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub at: [f64; 2],
    /// Finished diameter, or the width of a slot.
    pub d: f64,
    /// Where the tool starts and ends in a slot.
    pub slot: Option<[[f64; 2]; 2]>,
    pub plated: bool,
    pub via: bool,
    /// Copper layers it goes through, inclusive.
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plot {
    pub layers: Vec<Layer>,
    pub holes: Vec<Hole>,
    /// The corner of the board that is (0, 0) in every file: the lower left one, in board
    /// coordinates.
    pub origin: [f64; 2],
    /// Components whose name found no free place on the silkscreen.
    pub unnamed: Vec<String>,
}

/// Where a slot runs: along the longer side of its pad.
pub fn slot_ends(pad: &PlacedPad) -> Option<[[f64; 2]; 2]> {
    let (d, length) = (pad.drill?, pad.slot?);
    if length <= d {
        return None;
    }
    let half = (length - d) / 2.0;
    let (dx, dy) = if pad.h > pad.w { rotate(0.0, half, pad.rot) } else { rotate(half, 0.0, pad.rot) };
    Some([[pad.x - dx, pad.y - dy], [pad.x + dx, pad.y + dy]])
}

/// The outline of a slot as a closed line.
fn slot_outline([a, b]: [[f64; 2]; 2], d: f64) -> Vec<[f64; 2]> {
    let start = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
    let mut pts = arc(b, d / 2.0, start - 90.0, start + 90.0);
    pts.extend(arc(a, d / 2.0, start + 90.0, start + 270.0));
    pts.push(pts[0]);
    pts
}

/// Points along an arc in the direction of growing angle, at most 2 µm off.
fn arc(c: [f64; 2], r: f64, a1: f64, a2: f64) -> Vec<[f64; 2]> {
    let sweep = (a2 - a1).abs();
    let step = 2.0 * (1.0 - (0.002 / r.max(1e-6)).min(0.5)).acos().to_degrees();
    let n = ((sweep / step.max(0.5)).ceil() as usize).max(2);
    (0..=n)
        .map(|i| {
            let (s, co) = (a1 + (a2 - a1) * i as f64 / n as f64).to_radians().sin_cos();
            [c[0] + r * co, c[1] + r * s]
        })
        .collect()
}

/// The lines of a drawing, and its area when it is filled. Texts are drawn by [`text`].
fn graphic(shape: &Graphic) -> (Vec<Vec<[f64; 2]>>, bool) {
    match shape {
        Graphic::Line { pts, closed, fill, .. } => {
            let mut pts = pts.clone();
            if *closed && pts.len() > 2 {
                pts.push(pts[0]);
            }
            (vec![pts], *closed && *fill == Fill::Solid)
        }
        Graphic::Rect { x, y, w, h, fill, .. } => {
            (vec![vec![[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h], [*x, *y]]], *fill == Fill::Solid)
        }
        Graphic::Circle { cx, cy, r, fill, .. } => {
            let mut pts = arc([*cx, *cy], *r, 0.0, 360.0);
            let last = pts.len() - 1;
            pts[last] = pts[0];
            (vec![pts], *fill == Fill::Solid)
        }
        Graphic::Arc { cx, cy, r, a1, a2, .. } => {
            let end = if a2 < a1 { a2 + 360.0 } else { *a2 };
            (vec![arc([*cx, *cy], *r, *a1, end)], false)
        }
        Graphic::Text { x, y, text, size, anchor, .. } => {
            // The size of a text is the height of its capitals, as the check and KiCad have it.
            let height = *size;
            let left = match anchor.as_str() {
                "start" => *x,
                "end" => x - font::width(text, height),
                _ => x - font::width(text, height) / 2.0,
            };
            (font::lines(text, height).into_iter().map(|l| l.into_iter().map(|p| [p[0] + left, p[1] + y]).collect()).collect(), false)
        }
    }
}

/// The copper of a pad, grown by `grow`.
pub(crate) fn stamp(pad: &PlacedPad, grow: f64) -> Stamp {
    let (w, h) = (pad.w + 2.0 * grow, pad.h + 2.0 * grow);
    // Where the pad stands in board coordinates does not matter for a stamp.
    let at_zero = PlacedPad { x: 0.0, y: 0.0, ..pad.clone() };
    match pad.shape {
        PadShape::Round | PadShape::Oval if (pad.w - pad.h).abs() < 1e-9 => Stamp::Round { d: w },
        PadShape::Round | PadShape::Oval => Stamp::Oval { w, h, rot: pad.rot },
        // Grown by the same distance all round, a corner becomes an arc.
        PadShape::Rect if grow <= 0.0 => Stamp::Rect { w, h, rot: pad.rot },
        PadShape::RoundRect | PadShape::Rect => {
            let outline = at_zero.outline();
            Stamp::Free(vec![Shape { r: outline.r + grow, pts: outline.pts }])
        }
        PadShape::Polygon if grow.abs() < 1e-9 => Stamp::Free(
            // Whole outlines rather than convex pieces: no seams between pieces.
            pad.polygons
                .iter()
                .map(|poly| Shape {
                    pts: poly
                        .iter()
                        .map(|p| {
                            let (x, y) = rotate(p[0], p[1], pad.rot);
                            [x, y]
                        })
                        .collect(),
                    r: 0.0,
                })
                .collect(),
        ),
        PadShape::Polygon => Stamp::Free(at_zero.outlines().into_iter().map(|s| Shape { r: s.r + grow, ..s }).collect()),
    }
}

/// The silkscreen a component's name has to stay clear of, and the names already there.
struct Names<'a> {
    board: &'a Board,
    /// Openings in the solder mask, by side, and holes on both.
    taken: [Vec<[f64; 4]>; 2],
}

const NAME_HEIGHT: f64 = 1.0;
const NAME_GAP: f64 = 0.2;

impl Names<'_> {
    /// A free place next to the component's box: the middle of the text.
    fn place(&mut self, comp: &BoardComponent, body: [f64; 4], line: f64) -> Option<[f64; 2]> {
        let (w, h) = (font::width(&comp.reference, NAME_HEIGHT) + line, NAME_HEIGHT + line);
        let (cx, cy) = ((body[0] + body[2]) / 2.0, (body[1] + body[3]) / 2.0);
        let spots = [
            [cx, body[1] - NAME_GAP - h / 2.0],
            [cx, body[3] + NAME_GAP + h / 2.0],
            [body[0] - NAME_GAP - w / 2.0, cy],
            [body[2] + NAME_GAP + w / 2.0, cy],
            [cx, cy],
        ];
        let taken = &mut self.taken[comp.side as usize];
        let (outline, cutouts) = (shape::outline(self.board), shape::cutouts(self.board));
        let free = |c: &[f64; 2]| {
            let b = [c[0] - w / 2.0, c[1] - h / 2.0, c[0] + w / 2.0, c[1] + h / 2.0];
            let corners = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]];
            let on_board = outline.len() < 3
                || (corners.iter().all(|p| point_in_polygon(*p, &outline)) && !outline.iter().any(|p| p[0] > b[0] && p[0] < b[2] && p[1] > b[1] && p[1] < b[3]));
            let shape = Shape { pts: corners.to_vec(), r: 0.0 };
            on_board && !cutouts.iter().any(|c| overlaps_polygon(&shape, c)) && taken.iter().all(|t| box_gap(t, &b) >= 0.1)
        };
        let spot = spots.into_iter().find(free)?;
        taken.push([spot[0] - w / 2.0, spot[1] - h / 2.0, spot[0] + w / 2.0, spot[1] + h / 2.0]);
        Some(spot)
    }
}

/// The layer a drawing of the board itself belongs to, from the name the layer list uses.
fn drawing_layer(name: &str, board: &Board) -> Option<LayerKind> {
    let side = |s: &str| if s == "bottom" { Side::Bottom } else { Side::Top };
    Some(match name.split_once('-') {
        Some(("silk", s)) => LayerKind::Silk(side(s)),
        Some(("mask", s)) => LayerKind::Mask(side(s)),
        Some(("paste", s)) => LayerKind::Paste(side(s)),
        _ if name == "edge" => LayerKind::Outline,
        _ => {
            let layer: usize = name.strip_prefix("cu")?.parse().ok()?;
            (layer <= bottom_layer(board)).then_some(LayerKind::Copper(layer))?
        }
    })
}

struct Sheets {
    map: BTreeMap<LayerKind, Vec<Object>>,
    silk_width: f64,
}

impl Sheets {
    fn add(&mut self, kind: LayerKind, object: Object) {
        self.map.entry(kind).or_default().push(object);
    }

    /// Lines of a drawing at their place, and the area inside when it is filled.
    fn lines(&mut self, kind: LayerKind, shape: &Graphic, width: f64, place: impl Fn([f64; 2]) -> [f64; 2]) {
        let width = if matches!(kind, LayerKind::Silk(_)) { width.max(self.silk_width) } else { width };
        let used = match kind {
            LayerKind::Outline => Use::Profile,
            LayerKind::Copper(_) => Use::Conductor,
            _ => Use::Material,
        };
        let (lines, filled) = graphic(shape);
        for line in lines.into_iter().filter(|l| !l.is_empty()) {
            let pts: Vec<[f64; 2]> = line.into_iter().map(&place).collect();
            if filled {
                self.add(kind, Object { draw: Draw::Area(Area { outline: pts.clone(), holes: vec![] }), used, net: None, pin: None });
            }
            self.add(kind, Object { draw: Draw::Line { pts, width }, used, net: None, pin: None });
        }
    }
}

const OUTLINE_WIDTH: f64 = 0.1;

/// Lay out every layer. `pours` is the copper of the zones.
pub fn plot(project: &Project, netlist: &Netlist, pours: &[PouredZone], preset: &Preset) -> Result<Plot, String> {
    let board = project.board.as_ref().ok_or("The project has no board yet.")?;
    let bottom = bottom_layer(board);
    let nets = pad_nets(netlist);
    let edge = shape::bounds(board);
    let origin = if edge[0].is_finite() { [edge[0], edge[3]] } else { [0.0, 0.0] };
    let mut sheets = Sheets { map: BTreeMap::new(), silk_width: preset.silk_width };
    let mut holes = Vec::new();
    use Side::{Bottom, Top};
    for kind in (0..=bottom).map(LayerKind::Copper) {
        sheets.map.insert(kind, Vec::new());
    }
    for side in [Top, Bottom] {
        for kind in [LayerKind::Mask(side), LayerKind::Paste(side), LayerKind::Silk(side)] {
            sheets.map.insert(kind, Vec::new());
        }
    }

    // Areas first: large things under small ones.
    for zone in pours.iter().filter(|z| z.layer <= bottom) {
        for area in zone.areas.iter().filter(|a| a.outline.len() >= 3) {
            let object = Object { draw: Draw::Area(area.clone()), used: Use::Conductor, net: Some(zone.net.clone()), pin: None };
            sheets.add(LayerKind::Copper(zone.layer), object);
        }
    }
    for drop in teardrop::teardrops(project, netlist).into_iter().filter(|d| d.layer <= bottom) {
        // Round a bend its sides can cross; the pieces cannot.
        let rings = if self_intersects(&drop.outline) { drop.pieces } else { vec![drop.outline] };
        for outline in rings {
            let object = Object { draw: Draw::Area(Area { outline, holes: Vec::new() }), used: Use::Conductor, net: Some(drop.net.clone()), pin: None };
            sheets.add(LayerKind::Copper(drop.layer), object);
        }
    }
    for t in board.tracks.iter().filter(|t| t.layer <= bottom && !t.pts.is_empty() && t.width > 0.0) {
        let draw = if t.arcs.is_empty() { Draw::Line { pts: t.pts.clone(), width: t.width } } else { Draw::Path { path: t.path(), width: t.width } };
        sheets.add(LayerKind::Copper(t.layer), Object { draw, used: Use::Conductor, net: Some(t.net.clone()), pin: None });
    }

    let mut names = Names { board, taken: [Vec::new(), Vec::new()] };
    let grow = |b: [f64; 4], m: f64| [b[0] - m, b[1] - m, b[2] + m, b[3] + m];
    for comp in &board.components {
        let Some(fp) = project.footprints.get(&comp.footprint) else { continue };
        for (pad, placed) in fp.pads.iter().zip(component_pads(board, comp, fp, &nets)) {
            let at = [placed.x, placed.y];
            let margin = pad.mask_margin.unwrap_or(preset.mask_margin);
            if let Some(d) = placed.drill.filter(|d| *d > 0.0 && pad.kind != PadKind::Smd) {
                let plated = pad.kind == PadKind::Through;
                let slot = slot_ends(&placed);
                if let (Some(ends), false, UnplatedSlots::Outline) = (slot, plated, preset.unplated_slots) {
                    let object = Object { draw: Draw::Line { pts: slot_outline(ends, d), width: OUTLINE_WIDTH }, used: Use::Profile, net: None, pin: None };
                    sheets.add(LayerKind::Outline, object);
                } else {
                    holes.push(Hole { at, d, slot, plated, via: false, from: 0, to: bottom });
                }
            }
            if pad.kind == PadKind::Npth {
                // No copper, but nothing may cover the hole either.
                let d = placed.drill.unwrap_or(placed.w.min(placed.h));
                let open = match slot_ends(&placed) {
                    Some([a, b]) => Draw::Line { pts: vec![a, b], width: d + 2.0 * margin },
                    None => Draw::Flash { at, stamp: Stamp::Round { d: d + 2.0 * margin } },
                };
                let r = d / 2.0 + margin;
                for side in [Top, Bottom] {
                    sheets.add(LayerKind::Mask(side), Object { draw: open.clone(), used: Use::Material, net: None, pin: None });
                    let ends = slot_ends(&placed).unwrap_or([at, at]);
                    names.taken[side as usize].push(grow(points_box(&ends), r));
                }
                continue;
            }
            let used = if pad.kind == PadKind::Through { Use::ComponentPad } else { Use::SmdPad };
            for layer in placed.first_layer..=placed.last_layer {
                let object = Object {
                    draw: Draw::Flash { at, stamp: stamp(&placed, 0.0) },
                    used,
                    net: Some(placed.net.clone()),
                    pin: Some((comp.reference.clone(), pad.number.clone())),
                };
                sheets.add(LayerKind::Copper(layer), object);
            }
            let sides = [(Top, placed.first_layer == 0), (Bottom, placed.last_layer == bottom && (bottom > 0 || pad.kind == PadKind::Through))];
            for (side, _) in sides.into_iter().filter(|s| s.1) {
                let object = |draw| Object { draw, used: Use::Material, net: None, pin: None };
                sheets.add(LayerKind::Mask(side), object(Draw::Flash { at, stamp: stamp(&placed, margin) }));
                for b in placed.outlines().iter().map(Shape::bbox) {
                    names.taken[side as usize].push(grow(b, margin));
                }
                if pad.kind != PadKind::Smd {
                    continue;
                }
                let whole = pad.paste.is_none_or(|p| p.coverage >= 1.0 && p.cols * p.rows <= 1);
                let any = pad.paste.is_none_or(|p| p.coverage > 0.0);
                if any && (whole || pad.shape == PadShape::Polygon) {
                    sheets.add(LayerKind::Paste(side), object(Draw::Flash { at, stamp: stamp(&placed, 0.0) }));
                    continue;
                }
                let windows = pad.paste_windows();
                for [x, y, w, h] in windows.iter().copied() {
                    let x = if comp.side == BoardSide::Bottom { -x } else { x };
                    let (dx, dy) = rotate(x, y, placed.rot);
                    // One window keeps the shape of a round pad; several are cut from its area.
                    let round = matches!(pad.shape, PadShape::Round | PadShape::Oval) && pad.paste.is_some_and(|p| p.cols * p.rows <= 1);
                    let stamp = match round {
                        true if (w - h).abs() < 1e-9 => Stamp::Round { d: w },
                        true => Stamp::Oval { w, h, rot: placed.rot },
                        // Paste comes loose from rounded corners more easily; the KiCad export
                        // gives these windows the same ones.
                        false if windows.len() > 1 => {
                            let r = (0.25 * w.min(h)).min(0.25);
                            let (x, y) = (w / 2.0 - r, h / 2.0 - r);
                            let pts = [[-x, -y], [x, -y], [x, y], [-x, y]].map(|p| rotate(p[0], p[1], placed.rot).into());
                            Stamp::Free(vec![Shape { pts: pts.to_vec(), r }])
                        }
                        false => Stamp::Rect { w, h, rot: placed.rot },
                    };
                    sheets.add(LayerKind::Paste(side), object(Draw::Flash { at: [at[0] + dx, at[1] + dy], stamp }));
                }
            }
        }
        for g in &fp.graphics {
            let kind = match g.layer.as_str() {
                "silk" => LayerKind::Silk(comp.side.into()),
                "edge" => LayerKind::Outline,
                _ => continue,
            };
            let width = if kind == LayerKind::Outline { OUTLINE_WIDTH } else { g.line_width() };
            sheets.lines(kind, &g.shape, width, |p| {
                let (x, y) = comp.transform(p[0], p[1]);
                [x, y]
            });
        }
    }

    for via in &board.vias {
        let (from, to) = (via.from.min(via.to), via.from.max(via.to).min(bottom));
        let at = [via.x, via.y];
        for layer in from..=to {
            let object = Object { draw: Draw::Flash { at, stamp: Stamp::Round { d: via.diameter } }, used: Use::ViaPad, net: Some(via.net.clone()), pin: None };
            sheets.add(LayerKind::Copper(layer), object);
        }
        // Vias are covered by the solder mask; only the hole itself is kept clear of print.
        holes.push(Hole { at, d: via.drill, slot: None, plated: true, via: true, from, to });
        for taken in &mut names.taken {
            taken.push(grow([via.x, via.y, via.x, via.y], via.drill / 2.0));
        }
    }

    for d in &board.drawings {
        if let Some(kind) = drawing_layer(&d.layer, board) {
            let width = if kind == LayerKind::Outline { d.width.unwrap_or(OUTLINE_WIDTH) } else { d.line_width() };
            let mirrored = matches!(kind, LayerKind::Silk(Bottom) | LayerKind::Mask(Bottom) | LayerKind::Paste(Bottom)) || (kind == LayerKind::Copper(bottom) && bottom > 0);
            // A text on the bottom is read from below: it turns around its own position.
            let axis = match (&d.shape, mirrored) {
                (Graphic::Text { x, .. }, true) => Some(*x),
                _ => None,
            };
            sheets.lines(kind, &d.shape, width, |p| axis.map_or(p, |x| [2.0 * x - p[0], p[1]]));
        }
    }

    // Names last, where there is room for them.
    let mut unnamed = Vec::new();
    for comp in board.components.iter().filter(|c| !c.free) {
        let Some(body) = project.footprints.get(&comp.footprint).and_then(|fp| component_box(comp, fp)) else { continue };
        let Some(c) = names.place(comp, body, preset.silk_width) else {
            unnamed.push(comp.reference.clone());
            continue;
        };
        let mirror = if comp.side == BoardSide::Bottom { -1.0 } else { 1.0 };
        let half = font::width(&comp.reference, NAME_HEIGHT) / 2.0;
        for line in font::lines(&comp.reference, NAME_HEIGHT) {
            let pts = line.into_iter().map(|p| [c[0] + mirror * (p[0] - half), c[1] + p[1]]).collect();
            let object = Object { draw: Draw::Line { pts, width: preset.silk_width }, used: Use::Material, net: None, pin: None };
            sheets.add(LayerKind::Silk(comp.side.into()), object);
        }
    }

    for ring in std::iter::once(shape::outline_ring(board)).chain(shape::cutout_rings(board)).filter(|r| r.pts.len() >= 3 && signed_area2(&r.points()).abs() > 0.0) {
        let draw = if ring.shape.is_plain() {
            Draw::Line { pts: ring.pts.iter().chain(&ring.pts[..1]).copied().collect(), width: OUTLINE_WIDTH }
        } else {
            Draw::Path { path: ring.path(), width: OUTLINE_WIDTH }
        };
        sheets.add(LayerKind::Outline, Object { draw, used: Use::Profile, net: None, pin: None });
    }

    let layers = sheets.map.into_iter().map(|(kind, objects)| Layer { kind, objects }).collect();
    Ok(Plot { layers, holes, origin, unnamed })
}
