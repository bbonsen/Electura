//! Board geometry shared by the editor, the design rule check, routing and the exporters:
//! where pads end up, what copper there is, and keeping the board in step with the schematic.
//!
//! Conventions (see also [`Board`]):
//!
//! * Millimetres, x to the right, y down, seen from the top side.
//! * Rotations are degrees clockwise on screen.
//! * Copper layer 0 is the top, `stackup.copper.len() - 1` the bottom.
//! * The schematic owns connectivity. A pad's net is the net of the symbol pin with the same
//!   number; tracks, vias and zones carry a net name.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::geom::convex_pieces;
use crate::model::*;
use crate::netlist::{natural_cmp, Netlist, Severity};

// ---------------------------------------------------------------------------------------------
// Shapes

/// A copper outline: the convex polygon `pts` grown by `r` on all sides.
///
/// One point is a circle, two points a track segment or oval pad, three or more a polygon with
/// rounded corners (sharp ones when `r` is 0). Every pad, track segment and via is one `Shape`,
/// which is what makes clearance checks uniform.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shape {
    pub pts: Vec<[f64; 2]>,
    pub r: f64,
}

impl Shape {
    pub fn circle(x: f64, y: f64, r: f64) -> Shape {
        Shape { pts: vec![[x, y]], r }
    }

    pub fn capsule(a: [f64; 2], b: [f64; 2], r: f64) -> Shape {
        Shape { pts: vec![a, b], r }
    }

    /// Bounding box `[x1, y1, x2, y2]`, the radius included.
    pub fn bbox(&self) -> [f64; 4] {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for p in &self.pts {
            b[0] = b[0].min(p[0] - self.r);
            b[1] = b[1].min(p[1] - self.r);
            b[2] = b[2].max(p[0] + self.r);
            b[3] = b[3].max(p[1] + self.r);
        }
        b
    }
}

/// Rotate a vector clockwise on screen (y down) by `deg` degrees.
pub fn rotate(x: f64, y: f64, deg: f64) -> (f64, f64) {
    let (s, c) = deg.to_radians().sin_cos();
    (x * c - y * s, x * s + y * c)
}

// ---------------------------------------------------------------------------------------------
// Pads and copper

/// A footprint pad at its place on the board.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedPad {
    /// Reference of the component the pad belongs to.
    #[serde(rename = "ref")]
    pub reference: String,
    pub number: String,
    /// Net name, empty when the pad is not connected to anything in the schematic.
    pub net: String,
    pub x: f64,
    pub y: f64,
    /// Degrees clockwise on screen.
    pub rot: f64,
    pub w: f64,
    pub h: f64,
    pub shape: PadShape,
    pub kind: PadKind,
    pub drill: Option<f64>,
    pub slot: Option<f64>,
    pub radius: Option<f64>,
    /// Outlines of a polygon pad relative to `x`, `y`, before `rot` is applied; already mirrored
    /// for a component on the bottom.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub polygons: Vec<Vec<[f64; 2]>>,
    /// Copper layers the pad is on, inclusive. Meaningless for [`PadKind::Npth`].
    pub first_layer: usize,
    pub last_layer: usize,
}

impl PlacedPad {
    /// The copper of the pad as convex shapes: one for the simple pad shapes, as many as it takes
    /// for a polygon pad.
    pub fn outlines(&self) -> Vec<Shape> {
        if self.shape != PadShape::Polygon {
            return vec![self.outline()];
        }
        let place = |p: [f64; 2]| {
            let (rx, ry) = rotate(p[0], p[1], self.rot);
            [self.x + rx, self.y + ry]
        };
        self.polygons
            .iter()
            .flat_map(|poly| convex_pieces(poly))
            .map(|piece| Shape { pts: piece.into_iter().map(place).collect(), r: 0.0 })
            .collect()
    }

    /// The copper outline of a pad with a simple shape; the box around it for a polygon pad.
    pub fn outline(&self) -> Shape {
        let (w, h) = (self.w.max(0.0), self.h.max(0.0));
        let at = |x: f64, y: f64| {
            let (rx, ry) = rotate(x, y, self.rot);
            [self.x + rx, self.y + ry]
        };
        let long_axis = |r: f64| {
            // An oval is a segment along its longer side grown by half the shorter side.
            if w >= h {
                Shape::capsule(at(-(w / 2.0 - r), 0.0), at(w / 2.0 - r, 0.0), r)
            } else {
                Shape::capsule(at(0.0, -(h / 2.0 - r)), at(0.0, h / 2.0 - r), r)
            }
        };
        match self.shape {
            PadShape::Round | PadShape::Oval => {
                let r = w.min(h) / 2.0;
                if (w - h).abs() < 1e-9 {
                    Shape::circle(self.x, self.y, r)
                } else {
                    long_axis(r)
                }
            }
            PadShape::Rect | PadShape::RoundRect | PadShape::Polygon => {
                let r = if self.shape == PadShape::RoundRect {
                    (self.radius.unwrap_or(0.25).clamp(0.0, 0.5)) * w.min(h)
                } else {
                    0.0
                };
                let (hx, hy) = (w / 2.0 - r, h / 2.0 - r);
                Shape { pts: vec![at(-hx, -hy), at(hx, -hy), at(hx, hy), at(-hx, hy)], r }
            }
        }
    }
}

/// What a piece of copper belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Owner {
    Pad {
        #[serde(rename = "ref")]
        reference: String,
        number: String,
    },
    /// Segment `segment` (from point `segment` to `segment + 1`) of the track with this id.
    Track { id: Id, segment: usize },
    Via { id: Id },
}

impl Owner {
    /// The id the editor selects for this owner: a component reference, a track id or a via id.
    pub fn item(&self) -> &str {
        match self {
            Owner::Pad { reference, .. } => reference,
            Owner::Track { id, .. } | Owner::Via { id } => id,
        }
    }

    /// How a message names the owner: `R1 pad 2`, `a track`, `a via`.
    pub fn describe(&self) -> String {
        match self {
            Owner::Pad { reference, number } => format!("{reference} pad {number}"),
            Owner::Track { .. } => "a track".to_string(),
            Owner::Via { .. } => "a via".to_string(),
        }
    }
}

/// One piece of copper: a pad, one segment of a track, or a via.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopperItem {
    pub shape: Shape,
    /// Copper layers the item is on, inclusive.
    pub first_layer: usize,
    pub last_layer: usize,
    /// Net name; empty for an unconnected pad.
    pub net: String,
    pub owner: Owner,
    /// Which convex piece of its pad this is; 0 for everything that is in one piece.
    pub piece: usize,
    /// Where a connection to it would start: the position of a pad or via, the middle of a track
    /// segment.
    pub at: [f64; 2],
}

impl CopperItem {
    pub fn on_layer(&self, layer: usize) -> bool {
        self.first_layer <= layer && layer <= self.last_layer
    }

    pub fn shares_layer(&self, other: &CopperItem) -> bool {
        self.first_layer <= other.last_layer && other.first_layer <= self.last_layer
    }
}

/// Net of every component pad: `(reference, pad number)` -> net name.
pub fn pad_nets(netlist: &Netlist) -> BTreeMap<(String, String), String> {
    let mut map = BTreeMap::new();
    for net in &netlist.nets {
        for node in &net.nodes {
            map.insert((node.reference.clone(), node.pin.clone()), net.name.clone());
        }
    }
    map
}

/// Index of the bottom copper layer.
pub fn bottom_layer(board: &Board) -> usize {
    board.stackup.copper.len().max(1) - 1
}

/// The pads of one component at their place on the board.
pub fn component_pads(
    board: &Board,
    comp: &BoardComponent,
    footprint: &Footprint,
    nets: &BTreeMap<(String, String), String>,
) -> Vec<PlacedPad> {
    let bottom = bottom_layer(board);
    footprint
        .pads
        .iter()
        .map(|pad| {
            let (x, y) = comp.transform(pad.x, pad.y);
            let flipped = comp.side == BoardSide::Bottom;
            let (first_layer, last_layer) = match pad.kind {
                PadKind::Smd => {
                    let on_bottom = (pad.side == BoardSide::Bottom) != flipped;
                    if on_bottom {
                        (bottom, bottom)
                    } else {
                        (0, 0)
                    }
                }
                PadKind::Through | PadKind::Npth => (0, bottom),
            };
            PlacedPad {
                reference: comp.reference.clone(),
                number: pad.number.clone(),
                net: nets.get(&(comp.reference.clone(), pad.number.clone())).cloned().unwrap_or_default(),
                x,
                y,
                rot: comp.rotation_of(pad.rot),
                w: pad.w,
                h: pad.h,
                shape: pad.shape,
                kind: pad.kind,
                drill: pad.drill,
                slot: pad.slot,
                radius: pad.radius,
                polygons: if flipped {
                    pad.polygons.iter().map(|poly| poly.iter().map(|p| [-p[0], p[1]]).collect()).collect()
                } else {
                    pad.polygons.clone()
                },
                first_layer,
                last_layer,
            }
        })
        .collect()
}

/// The copper of a library footprint's pad, in footprint coordinates.
pub fn pad_shapes(pad: &Pad) -> Vec<Shape> {
    let fp = Footprint { pads: vec![pad.clone()], ..Default::default() };
    component_pads(&Board::default(), &BoardComponent::default(), &fp, &BTreeMap::new()).iter().flat_map(PlacedPad::outlines).collect()
}

/// Every pad on the board. Components whose footprint is not in the project are skipped.
pub fn placed_pads(project: &Project, netlist: &Netlist) -> Vec<PlacedPad> {
    let Some(board) = &project.board else { return Vec::new() };
    let nets = pad_nets(netlist);
    let mut pads = Vec::new();
    for comp in &board.components {
        if let Some(fp) = project.footprints.get(&comp.footprint) {
            pads.extend(component_pads(board, comp, fp, &nets));
        }
    }
    pads
}

/// All pad, track and via copper on the board. Zones are not included: their copper depends on
/// everything else. Non-plated holes carry no copper and are left out.
pub fn copper_items(project: &Project, netlist: &Netlist) -> Vec<CopperItem> {
    let Some(board) = &project.board else { return Vec::new() };
    let mut items = Vec::new();
    for pad in placed_pads(project, netlist) {
        if pad.kind == PadKind::Npth {
            continue;
        }
        for (piece, shape) in pad.outlines().into_iter().enumerate() {
            items.push(CopperItem {
                shape,
                first_layer: pad.first_layer,
                last_layer: pad.last_layer,
                net: pad.net.clone(),
                owner: Owner::Pad { reference: pad.reference.clone(), number: pad.number.clone() },
                piece,
                at: [pad.x, pad.y],
            });
        }
    }
    for track in &board.tracks {
        for (i, seg) in track.pts.windows(2).enumerate() {
            items.push(CopperItem {
                shape: Shape::capsule(seg[0], seg[1], track.width / 2.0),
                first_layer: track.layer,
                last_layer: track.layer,
                net: track.net.clone(),
                owner: Owner::Track { id: track.id.clone(), segment: i },
                piece: 0,
                at: [(seg[0][0] + seg[1][0]) / 2.0, (seg[0][1] + seg[1][1]) / 2.0],
            });
        }
    }
    for via in &board.vias {
        items.push(CopperItem {
            shape: Shape::circle(via.x, via.y, via.diameter / 2.0),
            first_layer: via.from.min(via.to),
            last_layer: via.from.max(via.to),
            net: via.net.clone(),
            owner: Owner::Via { id: via.id.clone() },
            piece: 0,
            at: [via.x, via.y],
        });
    }
    items
}

// ---------------------------------------------------------------------------------------------
// Extents

fn grow(b: &mut [f64; 4], x: f64, y: f64) {
    b[0] = b[0].min(x);
    b[1] = b[1].min(y);
    b[2] = b[2].max(x);
    b[3] = b[3].max(y);
}

const EMPTY_BOX: [f64; 4] = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];

fn graphic_box(g: &Graphic, b: &mut [f64; 4]) {
    match g {
        Graphic::Line { pts, .. } => pts.iter().for_each(|p| grow(b, p[0], p[1])),
        Graphic::Rect { x, y, w, h, .. } => {
            grow(b, *x, *y);
            grow(b, x + w, y + h);
        }
        Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => {
            grow(b, cx - r, cy - r);
            grow(b, cx + r, cy + r);
        }
        Graphic::Text { .. } => {}
    }
}

/// Extent of a footprint in its own coordinates, `[x1, y1, x2, y2]`: its courtyard when it has
/// one, else its pads and body drawing. `None` for an empty footprint.
pub fn footprint_box(fp: &Footprint) -> Option<[f64; 4]> {
    let mut b = EMPTY_BOX;
    for g in fp.graphics.iter().filter(|g| g.layer == "courtyard") {
        graphic_box(&g.shape, &mut b);
    }
    if !b[0].is_finite() {
        for pad in &fp.pads {
            let e = pad.extent();
            grow(&mut b, e[0], e[1]);
            grow(&mut b, e[2], e[3]);
        }
        for g in fp.graphics.iter().filter(|g| g.layer == "fab" || g.layer == "silk") {
            graphic_box(&g.shape, &mut b);
        }
    }
    b[0].is_finite().then_some(b)
}

/// The area a placed component occupies, as an axis-aligned box in board coordinates.
pub fn component_box(comp: &BoardComponent, fp: &Footprint) -> Option<[f64; 4]> {
    let f = footprint_box(fp)?;
    let mut b = EMPTY_BOX;
    for (x, y) in [(f[0], f[1]), (f[2], f[1]), (f[2], f[3]), (f[0], f[3])] {
        let (bx, by) = comp.transform(x, y);
        grow(&mut b, bx, by);
    }
    Some(b)
}

// ---------------------------------------------------------------------------------------------
// Rules

/// The rules that apply to one net: the board defaults, overridden by its net class.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetRules {
    /// Name of the net class, empty for the default rules.
    pub class: String,
    pub clearance: f64,
    pub track_width: f64,
}

/// `*` matches any run of characters; everything else must match exactly.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

pub fn rules_for(rules: &DesignRules, net: &str) -> NetRules {
    for (name, class) in &rules.classes {
        if class.nets.iter().any(|pattern| wildcard_match(pattern, net)) {
            return NetRules {
                class: name.clone(),
                clearance: class.clearance.unwrap_or(rules.clearance),
                track_width: class.track_width.unwrap_or(rules.track_width),
            };
        }
    }
    NetRules { class: String::new(), clearance: rules.clearance, track_width: rules.track_width }
}

// ---------------------------------------------------------------------------------------------
// Issues

/// A problem found on the board, with a place to point at.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardIssue {
    pub severity: Severity,
    /// Stable machine-readable rule name, e.g. `clearance`.
    pub code: String,
    pub message: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Copper layer the problem is on, when it is on one.
    pub layer: Option<usize>,
    /// Component references, track ids and via ids involved.
    pub items: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// Keeping the board in step with the schematic

/// What [`sync`] changed and what it could not place.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    /// References of components put on the board.
    pub added: Vec<String>,
    /// References of components taken off because the schematic no longer has them.
    pub removed: Vec<String>,
    /// References whose footprint or reference changed.
    pub changed: Vec<String>,
    /// Components that have no footprint assigned.
    pub without_footprint: Vec<String>,
    /// `[reference, footprint]` of components whose footprint could not be found.
    pub unknown_footprint: Vec<[String; 2]>,
    /// Components that are not numbered yet (`R?`) and therefore cannot be placed.
    pub unannotated: usize,
}

fn source_keys(c: &crate::netlist::Component) -> Vec<String> {
    c.units.iter().map(|u| format!("{}|{}", u.path, u.part)).collect()
}

/// Bring the board in step with the schematic: add the components that are new, drop the ones
/// that are gone, follow footprint changes and renumbering. Placement, tracks and locks of
/// components that stay are kept. A board is created when the project has none.
///
/// `resolve` supplies footprints that are not in the project yet (the generated standard
/// packages); footprints it returns are added to the project.
pub fn sync(project: &mut Project, resolve: &dyn Fn(&str) -> Option<Footprint>) -> SyncReport {
    let netlist = crate::netlist::netlist(project);
    let mut report = SyncReport::default();
    let mut board = project.board.take().unwrap_or_default();

    // Which components belong on the board, with their footprints at hand.
    let mut wanted: Vec<&crate::netlist::Component> = Vec::new();
    for c in &netlist.components {
        if c.reference.contains('?') {
            report.unannotated += 1;
            continue;
        }
        let name = c.footprint.trim();
        if name.is_empty() {
            report.without_footprint.push(c.reference.clone());
            continue;
        }
        if !project.footprints.contains_key(name) {
            match resolve(name) {
                Some(mut fp) => {
                    fp.id = name.to_string();
                    project.footprints.insert(name.to_string(), fp);
                }
                None => {
                    report.unknown_footprint.push([c.reference.clone(), name.to_string()]);
                    continue;
                }
            }
        }
        wanted.push(c);
    }

    // Match existing components: by the schematic part first, so renumbering keeps the place.
    let mut old: Vec<Option<BoardComponent>> = std::mem::take(&mut board.components).into_iter().map(Some).collect();
    let mut kept: Vec<BoardComponent> = Vec::new();
    let mut fresh: Vec<&crate::netlist::Component> = Vec::new();
    let mut matched: Vec<(usize, &crate::netlist::Component)> = Vec::new();
    let mut claimed = BTreeSet::new();
    for c in &wanted {
        let keys = source_keys(c);
        let by_source = old.iter().position(|o| o.as_ref().is_some_and(|o| !o.source.is_empty() && keys.contains(&o.source)));
        if let Some(i) = by_source {
            claimed.insert(i);
            matched.push((i, c));
        }
    }
    let by_source: BTreeSet<&str> = matched.iter().map(|(_, c)| c.reference.as_str()).collect();
    for c in &wanted {
        if by_source.contains(c.reference.as_str()) {
            continue;
        }
        let by_ref = old.iter().enumerate().position(|(i, o)| !claimed.contains(&i) && o.as_ref().is_some_and(|o| o.reference == c.reference));
        match by_ref {
            Some(i) => {
                claimed.insert(i);
                matched.push((i, c));
            }
            None => fresh.push(c),
        }
    }
    matched.sort_by_key(|(i, _)| *i);
    for (i, c) in matched {
        let mut comp = old[i].take().expect("claimed once");
        let name = c.footprint.trim();
        if comp.reference != c.reference || comp.footprint != name {
            report.changed.push(c.reference.clone());
        }
        comp.reference = c.reference.clone();
        comp.footprint = name.to_string();
        comp.source = source_keys(c).into_iter().next().unwrap_or_default();
        kept.push(comp);
    }
    report.removed = old.into_iter().flatten().map(|o| o.reference).collect();
    board.components = kept;

    // A first outline, roomy enough for the parts, so there is something to place them in.
    fresh.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));
    let boxes: Vec<[f64; 4]> = fresh
        .iter()
        .map(|c| project.footprints.get(c.footprint.trim()).and_then(footprint_box).unwrap_or([-1.0, -1.0, 1.0, 1.0]))
        .collect();
    if board.outline.len() < 3 {
        let area: f64 = boxes.iter().map(|b| (b[2] - b[0] + 2.0) * (b[3] - b[1] + 2.0)).sum();
        let side = ((area * 3.0).sqrt() / 5.0).ceil().max(6.0) * 5.0;
        let (w, h) = ((side * 1.25 / 5.0).ceil() * 5.0, side);
        board.outline = vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    }

    // New components wait in rows below the board, in reference order.
    let mut ob = EMPTY_BOX;
    board.outline.iter().for_each(|p| grow(&mut ob, p[0], p[1]));
    for comp in &board.components {
        if let Some(b) = project.footprints.get(&comp.footprint).and_then(|fp| component_box(comp, fp)) {
            // Only what already waits below the board pushes the new rows down.
            if b[1] > ob[3] {
                ob[3] = ob[3].max(b[3]);
            }
        }
    }
    let gap = 1.5;
    let row_width = (ob[2] - ob[0]).max(40.0);
    let (mut x, mut y, mut row_h) = (ob[0], ob[3] + 4.0, 0.0f64);
    for (c, b) in fresh.iter().zip(&boxes) {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if x > ob[0] && x + w > ob[0] + row_width {
            x = ob[0];
            y += row_h + gap;
            row_h = 0.0;
        }
        // Whole tenths of a millimetre keep the numbers readable.
        let round = |v: f64| (v * 10.0).round() / 10.0;
        board.components.push(BoardComponent {
            reference: c.reference.clone(),
            footprint: c.footprint.trim().to_string(),
            x: round(x - b[0]),
            y: round(y - b[1]),
            source: source_keys(c).into_iter().next().unwrap_or_default(),
            ..Default::default()
        });
        report.added.push(c.reference.clone());
        x += w + gap;
        row_h = row_h.max(h);
    }

    project.board = Some(board);
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn component_transform_rotates_clockwise_and_flips() {
        let mut c = BoardComponent { x: 10.0, y: 5.0, ..Default::default() };
        assert!(close(c.transform(1.0, 0.0), (11.0, 5.0)));
        c.rot = 90.0;
        assert!(close(c.transform(1.0, 0.0), (10.0, 6.0)));
        c.rot = 0.0;
        c.side = BoardSide::Bottom;
        assert!(close(c.transform(1.0, 2.0), (9.0, 7.0)));
        c.rot = 90.0;
        assert!(close(c.transform(1.0, 0.0), (10.0, 4.0)));
        assert_eq!(c.rotation_of(30.0), 60.0);
    }

    #[test]
    fn pad_outlines() {
        let pad = |shape, w, h, rot| PlacedPad {
            reference: "R1".into(),
            number: "1".into(),
            net: String::new(),
            x: 1.0,
            y: 2.0,
            rot,
            w,
            h,
            shape,
            kind: PadKind::Smd,
            drill: None,
            slot: None,
            radius: None,
            polygons: Vec::new(),
            first_layer: 0,
            last_layer: 0,
        };
        assert_eq!(pad(PadShape::Round, 1.0, 1.0, 0.0).outline(), Shape::circle(1.0, 2.0, 0.5));
        let oval = pad(PadShape::Oval, 2.0, 1.0, 0.0).outline();
        assert_eq!(oval, Shape::capsule([0.5, 2.0], [1.5, 2.0], 0.5));
        let rect = pad(PadShape::Rect, 2.0, 1.0, 90.0).outline();
        assert_eq!(rect.r, 0.0);
        let b = rect.bbox();
        assert!((b[0] - 0.5).abs() < 1e-9 && (b[2] - 1.5).abs() < 1e-9 && (b[1] - 1.0).abs() < 1e-9 && (b[3] - 3.0).abs() < 1e-9);
        let rr = pad(PadShape::RoundRect, 2.0, 1.0, 0.0).outline();
        assert_eq!(rr.r, 0.25);
        assert_eq!(rr.bbox(), [0.0, 1.5, 2.0, 2.5]);
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("+*V", "+3V3V"));
        assert!(wildcard_match("GND", "GND"));
        assert!(!wildcard_match("GND", "GNDA"));
        assert!(wildcard_match("*", ""));
        assert!(wildcard_match("USB_*", "USB_DP"));
        assert!(!wildcard_match("USB_*", "USB"));
    }
}
