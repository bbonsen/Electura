//! Solids as a STEP file (ISO 10303-21, AP214), the format mechanical programs share.
//!
//! The file is an assembly: the board, and every component by its reference. Components with the same
//! body share it. Holes are true cylinders and not many-sided, so that a program can measure them and put
//! a screw in.

use super::layers::{plate, Hole};
use super::{cross, mm, Frame, Loop, Placed, Placement, Solid};
use crate::{shape, Board};
use std::collections::HashMap;
use std::fmt::Write;

/// A thing of the assembly: solids of its own, or a model from another STEP file.
pub struct Part<'a> {
    pub name: String,
    pub about: String,
    pub solids: &'a [Solid],
    pub model: Option<&'a dyn Source>,
    /// Where it stands, once for each use, with the name it has there.
    pub uses: Vec<(String, Placement)>,
}

/// A STEP file whose records can stand in ours. `electura-step` reads such files.
pub trait Source {
    /// The records with the numbers after `last`.
    fn graft(&self, last: usize) -> Graft;
}

/// Records taken over from another file.
pub struct Graft {
    pub text: String,
    /// The highest number in it.
    pub last: usize,
    /// What the file is about: as a rule one product.
    pub roots: Vec<Root>,
}

/// A product in a graft: the numbers of its definition and of its shape, and of the coordinate system
/// that the shape is given in, with where that one lies.
#[derive(Clone, Copy, Debug)]
pub struct Root {
    pub definition: usize,
    pub shape: usize,
    pub zero: Option<(usize, Placement)>,
}

/// Text as the format wants it: in quotes, quotes doubled, anything beyond ASCII written as its number.
fn text(t: &str) -> String {
    let mut out = String::from("'");
    for c in t.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            c if (c as u32) < 0x10000 && !c.is_control() => {
                let _ = write!(out, "\\X2\\{:04X}\\X0\\", c as u32);
            }
            c if !c.is_control() => {
                let _ = write!(out, "\\X4\\{:08X}\\X0\\", c as u32);
            }
            _ => out.push(' '),
        }
    }
    out.push('\'');
    out
}

/// A number: always with a point, never `-0`.
fn real(v: f64) -> String {
    let v = (v * 1e9).round() / 1e9;
    let s = format!("{}", if v == 0.0 { 0.0 } else { v });
    if s.contains('.') { s } else { s + "." }
}

fn triple(v: [f64; 3]) -> String {
    format!("({},{},{})", real(v[0]), real(v[1]), real(v[2]))
}

struct Writer {
    data: String,
    last: usize,
    directions: HashMap<String, usize>,
    colors: HashMap<[u8; 3], usize>,
}

/// An edge of a face: which one, and whether it is walked from its first to its second corner.
#[derive(Clone, Copy)]
struct Side {
    edge: usize,
    forward: bool,
}

impl Side {
    fn back(self) -> Side {
        Side { forward: !self.forward, ..self }
    }
}

/// One piece of a closed line, walked with the material on the left: from corner to corner.
#[derive(Clone, Copy)]
enum Stretch {
    Straight,
    /// Around `at`; `ccw` says which way.
    Arc { at: [f64; 2], r: f64, ccw: bool },
}

impl Writer {
    fn put(&mut self, entity: &str) -> usize {
        self.last += 1;
        let _ = writeln!(self.data, "#{}={entity};", self.last);
        self.last
    }

    fn point(&mut self, p: [f64; 3]) -> usize {
        self.put(&format!("CARTESIAN_POINT('',{})", triple(p)))
    }

    fn direction(&mut self, d: [f64; 3]) -> usize {
        let t = triple(d);
        if let Some(id) = self.directions.get(&t) {
            return *id;
        }
        let id = self.put(&format!("DIRECTION('',{t})"));
        self.directions.insert(t, id);
        id
    }

    /// A coordinate system: zero, the upright axis and the first one.
    fn axes(&mut self, o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> usize {
        let (o, z, x) = (self.point(o), self.direction(z), self.direction(x));
        self.put(&format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"))
    }

    fn vertex(&mut self, p: [f64; 3]) -> usize {
        let at = self.point(p);
        self.put(&format!("VERTEX_POINT('',#{at})"))
    }

    fn line(&mut self, a: ([f64; 3], usize), b: ([f64; 3], usize)) -> usize {
        let d: [f64; 3] = std::array::from_fn(|i| b.0[i] - a.0[i]);
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let (p, dir) = (self.point(a.0), self.direction(d.map(|v| v / l)));
        let vector = self.put(&format!("VECTOR('',#{dir},1.)"));
        let line = self.put(&format!("LINE('',#{p},#{vector})"));
        self.put(&format!("EDGE_CURVE('',#{},#{},#{line},.T.)", a.1, b.1))
    }

    fn bound(&mut self, sides: &[Side], outer: bool) -> usize {
        let list: Vec<String> = sides.iter().map(|s| (s.edge, if s.forward { ".T." } else { ".F." })).map(|(e, f)| format!("#{}", self.put(&format!("ORIENTED_EDGE('',*,*,#{e},{f})")))).collect();
        let edges = self.put(&format!("EDGE_LOOP('',({}))", list.join(",")));
        self.put(&format!("{}('',#{edges},.T.)", if outer { "FACE_OUTER_BOUND" } else { "FACE_BOUND" }))
    }

    fn face(&mut self, bounds: &[usize], surface: usize, same: bool) -> usize {
        let list: Vec<String> = bounds.iter().map(|b| format!("#{b}")).collect();
        self.put(&format!("ADVANCED_FACE('',({}),#{surface},{})", list.join(","), if same { ".T." } else { ".F." }))
    }

    /// The walls along one closed line. Returns its edges at the bottom and at the top, in the order they
    /// are walked with the material on the left.
    fn walls(&mut self, f: &Frame, length: f64, corners: &[[f64; 2]], stretches: &[Stretch], faces: &mut Vec<usize>) -> [Vec<Side>; 2] {
        let w = f.w();
        let n = corners.len();
        let ends: Vec<[([f64; 3], usize); 2]> = corners.iter().map(|c| [0.0, length].map(|t| f.at(*c, t)).map(|p| (p, self.vertex(p)))).collect();
        let upright: Vec<usize> = ends.iter().map(|[a, b]| self.line(*a, *b)).collect();
        let mut out = [Vec::new(), Vec::new()];
        for i in 0..n {
            let j = (i + 1) % n;
            let mut edges = [0; 2];
            let (surface, same) = match stretches[i] {
                Stretch::Straight => {
                    for k in 0..2 {
                        edges[k] = self.line(ends[i][k], ends[j][k]);
                    }
                    let d = [corners[j][0] - corners[i][0], corners[j][1] - corners[i][1]];
                    let l = d[0].hypot(d[1]);
                    let along = f.along([d[0] / l, d[1] / l]);
                    let axes = self.axes(ends[i][0].0, cross(along, w), along);
                    (self.put(&format!("PLANE('',#{axes})")), true)
                }
                Stretch::Arc { at, r, ccw } => {
                    for (k, t) in [0.0, length].into_iter().enumerate() {
                        let axes = self.axes(f.at(at, t), w, f.u);
                        let circle = self.put(&format!("CIRCLE('',#{axes},{})", real(r)));
                        edges[k] = self.put(&format!("EDGE_CURVE('',#{},#{},#{circle},{})", ends[i][k].1, ends[j][k].1, if ccw { ".T." } else { ".F." }));
                    }
                    let axes = self.axes(f.at(at, 0.0), w, f.u);
                    (self.put(&format!("CYLINDRICAL_SURFACE('',#{axes},{})", real(r))), ccw)
                }
            };
            let [low, high] = edges.map(|edge| Side { edge, forward: true });
            let sides = [low, Side { edge: upright[j], forward: true }, high.back(), Side { edge: upright[i], forward: false }];
            let bound = self.bound(&sides, true);
            faces.push(self.face(&[bound], surface, same));
            out[0].push(low);
            out[1].push(high);
        }
        out
    }

    fn solid(&mut self, s: &Solid) -> usize {
        let f = s.frame;
        let mut faces = Vec::new();
        let mut rims = Vec::new();
        for (l, outer) in std::iter::once((&s.profile.outline, true)).chain(s.profile.holes.iter().map(|h| (h, false))) {
            let (corners, stretches) = pieces(l, outer);
            rims.push(self.walls(&f, s.length, &corners, &stretches, &mut faces));
        }
        let w = f.w();
        for (k, z) in [(0, 0.0), (1, s.length)] {
            let bounds: Vec<usize> = rims
                .iter()
                .enumerate()
                .map(|(i, rim)| {
                    // Seen from outside, the underside is walked the other way round.
                    let sides: Vec<Side> = if k == 1 { rim[1].clone() } else { rim[0].iter().rev().map(|s| s.back()).collect() };
                    self.bound(&sides, i == 0)
                })
                .collect();
            let axes = self.axes(f.at([0.0, 0.0], z), if k == 1 { w } else { w.map(|v| -v) }, f.u);
            let plane = self.put(&format!("PLANE('',#{axes})"));
            faces.push(self.face(&bounds, plane, true));
        }
        let list: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
        let shell = self.put(&format!("CLOSED_SHELL('',({}))", list.join(",")));
        self.put(&format!("MANIFOLD_SOLID_BREP('',#{shell})"))
    }

    fn style(&mut self, color: [u8; 3]) -> usize {
        if let Some(id) = self.colors.get(&color) {
            return *id;
        }
        let [r, g, b] = color.map(|v| real((f64::from(v) / 255.0 * 1e4).round() / 1e4));
        let rgb = self.put(&format!("COLOUR_RGB('',{r},{g},{b})"));
        let fill = self.put(&format!("FILL_AREA_STYLE_COLOUR('',#{rgb})"));
        let area = self.put(&format!("FILL_AREA_STYLE('',(#{fill}))"));
        let surface = self.put(&format!("SURFACE_STYLE_FILL_AREA(#{area})"));
        let side = self.put(&format!("SURFACE_SIDE_STYLE('',(#{surface}))"));
        let usage = self.put(&format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
        let id = self.put(&format!("PRESENTATION_STYLE_ASSIGNMENT((#{usage}))"));
        self.colors.insert(color, id);
        id
    }

    /// A product with its shape. Returns its definition and what its shape belongs to.
    fn product(&mut self, name: &str, about: &str, contexts: [usize; 2], representation: usize) -> usize {
        let product = self.put(&format!("PRODUCT({n},{n},{},(#{}))", text(about), contexts[0], n = text(name)));
        self.put(&format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"));
        let formation = self.put(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        let definition = self.put(&format!("PRODUCT_DEFINITION('design','',#{formation},#{})", contexts[1]));
        let shape = self.put(&format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
        self.put(&format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{representation})"));
        definition
    }
}

/// The corners of a closed line and what runs between them, with the material on the left.
fn pieces(l: &Loop, outer: bool) -> (Vec<[f64; 2]>, Vec<Stretch>) {
    match l {
        Loop::Points(p) => {
            // An edge shorter than this is none to the programs that read the file.
            let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-4;
            let mut p = p.clone();
            p.dedup_by(|a, b| near(*a, *b));
            while p.len() > 1 && near(p[0], p[p.len() - 1]) {
                p.pop();
            }
            let n = p.len();
            (p, vec![Stretch::Straight; n])
        }
        Loop::Circle { at, r } => (vec![[at[0] + r, at[1]]], vec![Stretch::Arc { at: *at, r: *r, ccw: outer }]),
        Loop::Path(path) => {
            let path = path.iter().filter(|p| p.length() >= 1e-4);
            path.map(|p| (p.from(), if let shape::Piece::Arc(a) = p { Stretch::Arc { at: a.centre, r: a.radius, ccw: a.angle > 0.0 } } else { Stretch::Straight })).unzip()
        }
        Loop::Slot { a, b, r } => {
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let n = [(b[1] - a[1]) / l * r, -(b[0] - a[0]) / l * r];
            // Counter-clockwise: along the right side, around `b`, back on the left side, around `a`.
            let corners = vec![[a[0] + n[0], a[1] + n[1]], [b[0] + n[0], b[1] + n[1]], [b[0] - n[0], b[1] - n[1]], [a[0] - n[0], a[1] - n[1]]];
            let arc = |at: &[f64; 2]| Stretch::Arc { at: *at, r: *r, ccw: outer };
            if outer {
                (corners, vec![Stretch::Straight, arc(b), Stretch::Straight, arc(a)])
            } else {
                (corners.into_iter().rev().collect(), vec![Stretch::Straight, arc(b), Stretch::Straight, arc(a)])
            }
        }
    }
}

/// A component that is shown by models instead of its simple body: which, by their place in the list of
/// models, and where each stands on the component.
pub type Models = Vec<(usize, Placement)>;

/// The board and what stands on it as an assembly, with zero at the lower left corner of the board on
/// its underside. `models` has the models there are, each with its name, and `chosen` says for a
/// component which of them it has; without any it gets its simple body.
pub fn assembly(name: &str, board: &Board, holes: &[Hole], parts: &[Placed], models: &[(String, &dyn Source)], chosen: &dyn Fn(&Placed) -> Models, date: Option<&str>) -> String {
    let edge = shape::bounds(board);
    let zero = if edge[0].is_finite() { [edge[0], -edge[3]] } else { [0.0; 2] };
    let shifted = |p: Placement| Placement { o: [p.o[0] - zero[0], p.o[1] - zero[1], p.o[2]], ..p };
    let plate = plate(board, holes);
    let flat = Placement::HERE;
    let mut list = vec![Part { name: "Board".into(), about: format!("Circuit board, {} mm", mm(board.stackup.thickness)), solids: &plate, model: None, uses: vec![("Board".into(), shifted(flat))] }];
    let mut taken: Vec<Part> = models.iter().map(|(name, m)| Part { name: name.clone(), about: String::new(), solids: &[], model: Some(*m), uses: Vec::new() }).collect();
    // The same footprint has the same body unless someone gave a part another height.
    let mut known: Vec<(&str, f64)> = Vec::new();
    for p in parts {
        let own = chosen(p);
        if !own.is_empty() {
            for (i, at) in own {
                taken[i].uses.push((p.comp.reference.clone(), shifted(at.within(&p.place))));
            }
            continue;
        }
        let key = (p.comp.footprint.as_str(), p.body.height);
        let place = (p.comp.reference.clone(), shifted(p.place));
        if let Some(i) = known.iter().position(|k| *k == key) {
            list[i + 1].uses.push(place);
            continue;
        }
        let plain = key.0.rsplit(':').next().unwrap_or(key.0);
        let again = known.iter().any(|k| k.0 == key.0);
        known.push(key);
        list.push(Part {
            name: if again { format!("{plain}, {} mm high", mm(key.1)) } else { plain.to_string() },
            about: format!("{} mm high", mm(key.1)),
            solids: &p.body.solids,
            model: None,
            uses: vec![place],
        });
    }
    list.extend(taken.into_iter().filter(|t| !t.uses.is_empty()));
    write(name, &list, date)
}

/// Write the assembly `name`. `date` is the time as `2026-12-30T12:00:00`, if the host tells it.
pub fn write(name: &str, parts: &[Part], date: Option<&str>) -> String {
    let mut w = Writer { data: String::new(), last: 0, directions: HashMap::new(), colors: HashMap::new() };
    let application = w.put("APPLICATION_CONTEXT('core data for automotive mechanical design processes')");
    w.put(&format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{application})"));
    let contexts = [w.put(&format!("PRODUCT_CONTEXT('',#{application},'mechanical')")), w.put(&format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{application},'design')"))];
    let mm = w.put("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
    let rad = w.put("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let sr = w.put("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let fine = w.put(&format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#{mm},'distance_accuracy_value','confusion accuracy')"));
    let space = w.put(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{fine}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr}))REPRESENTATION_CONTEXT('','3D'))"
    ));
    let zero = w.axes([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);

    // Every part once, then its uses.
    let flat = Placement::HERE;
    let mut styled = Vec::new();
    let mut places = vec![zero];
    let mut made = Vec::new();
    for part in parts {
        if let Some(model) = part.model {
            let graft = model.graft(w.last);
            w.data.push_str(&graft.text);
            w.last = graft.last;
            for root in graft.roots {
                // Where the shape's own zero comes to lie, so that the whole lies right.
                let (from, own) = root.zero.unwrap_or((zero, flat));
                for (reference, p) in &part.uses {
                    let own = own.within(p);
                    let at = w.axes(own.o, own.z(), own.x);
                    places.push(at);
                    made.push((reference, root.definition, root.shape, from, at));
                }
            }
            continue;
        }
        let mut items = vec![format!("#{zero}")];
        for s in part.solids {
            let solid = w.solid(s);
            let style = w.style(s.material.color());
            styled.push(format!("#{}", w.put(&format!("STYLED_ITEM('color',(#{style}),#{solid})"))));
            items.push(format!("#{solid}"));
        }
        let shape = w.put(&format!("ADVANCED_BREP_SHAPE_REPRESENTATION({},({}),#{space})", text(&part.name), items.join(",")));
        let definition = w.product(&part.name, &part.about, contexts, shape);
        for (reference, p) in &part.uses {
            let at = w.axes(p.o, p.z(), p.x);
            places.push(at);
            made.push((reference, definition, shape, zero, at));
        }
    }
    let list: Vec<String> = places.iter().map(|p| format!("#{p}")).collect();
    let whole = w.put(&format!("SHAPE_REPRESENTATION({},({}),#{space})", text(name), list.join(",")));
    let assembly = w.product(name, "", contexts, whole);
    for (i, (reference, definition, shape, from, at)) in made.into_iter().enumerate() {
        let shift = w.put(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{at})"));
        let relation = w.put(&format!(
            "(REPRESENTATION_RELATIONSHIP('','',#{shape},#{whole})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{shift})SHAPE_REPRESENTATION_RELATIONSHIP())"
        ));
        let use_ = w.put(&format!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('{}',{r},{r},#{assembly},#{definition},$)", i + 1, r = text(reference)));
        let placed = w.put(&format!("PRODUCT_DEFINITION_SHAPE('Placement','Placement of an item',#{use_})"));
        w.put(&format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{relation},#{placed})"));
    }
    w.put(&format!("MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({}),#{space})", styled.join(",")));

    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Circuit board with its components'),'2;1');\nFILE_NAME({},{},(''),(''),'Electura','Electura','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        text(&format!("{name}.step")),
        text(date.unwrap_or("")),
        w.data
    )
}
