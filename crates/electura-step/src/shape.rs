//! From the records of a file to solids: which products there are, where they stand in each other, what
//! their faces are made of and in which colour.

use crate::curve::{fits, Curve, Spline};
use crate::face::{face, plane_of};
use crate::file::{File, Record, Value};
use crate::space::{distance, times, unit, Axes, P};
use crate::surface::{SplineSurface, Surface};
use crate::{Model, MAX_TRIANGLES, NEAR};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::rc::Rc;

/// Products within products.
const MAX_LEVELS: usize = 12;
/// How often anything may be used in one model.
const MAX_USES: usize = 20_000;
/// The largest size and coordinate, in millimetres: a kilometre.
const MAX_SIZE: f64 = 1e6;
/// Points on all edges together.
const MAX_WALKED: usize = 5_000_000;
/// A solid without a colour.
const GREY: [u8; 3] = [160, 162, 168];

/// A product that is not part of another one: the number of its definition and of its shape, and the
/// place its shape calls zero, if it names one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root {
    pub definition: u32,
    pub shape: u32,
    pub zero: Option<(u32, Axes)>,
}

/// One product within another.
struct Child {
    definition: u32,
    place: Axes,
}

/// How the products of a file belong together.
pub struct Tree {
    /// The shapes of each product.
    shapes: HashMap<u32, Vec<u32>>,
    children: HashMap<u32, Vec<Child>>,
    pub roots: Vec<Root>,
}

/// What lengths and angles of a shape are in, as millimetres and radians.
#[derive(Clone, Copy)]
struct Units {
    length: f64,
    angle: f64,
}

pub fn placement(file: &File, id: u32, length: f64) -> Option<Axes> {
    let r = file.get(id)?;
    let at = |v: &Value| triple(file, v);
    let o = times(at(r.arg(1))?, length);
    match r.kind() {
        "AXIS2_PLACEMENT_3D" => Some(Axes::new(o, at(r.arg(2)), at(r.arg(3)))),
        "AXIS1_PLACEMENT" => Some(Axes::new(o, at(r.arg(2)), None)),
        _ => None,
    }
}

/// The numbers of a point or a direction.
fn triple(file: &File, v: &Value) -> Option<P> {
    let r = file.follow(v)?;
    if !matches!(r.kind(), "CARTESIAN_POINT" | "DIRECTION") {
        return None;
    }
    let l = r.arg(1).list();
    Some([l.first()?.num()?, l.get(1)?.num()?, l.get(2)?.num()?])
}

/// The unit that a shape is measured in.
fn units(file: &File, shape: u32) -> Units {
    let mut out = Units { length: 1.0, angle: 1.0 };
    let Some(context) = file.get(shape).and_then(|r| file.follow(r.parts.first()?.1.iter().rev().find(|v| v.id().is_some())?)) else { return out };
    let Some(list) = context.part("GLOBAL_UNIT_ASSIGNED_CONTEXT") else { return out };
    for id in list.first().into_iter().flat_map(Value::ids) {
        let Some(r) = file.get(id) else { continue };
        if r.part("LENGTH_UNIT").is_some() {
            out.length = worth(file, &r, 0).map_or(1.0, |metres| metres * 1000.0);
        } else if r.part("PLANE_ANGLE_UNIT").is_some() {
            out.angle = worth(file, &r, 0).unwrap_or(1.0);
        }
    }
    out
}

/// A unit in metres or radians.
fn worth(file: &File, r: &Record, depth: usize) -> Option<f64> {
    if let Some(si) = r.part("SI_UNIT") {
        let Some(Value::Word(prefix)) = si.first() else { return Some(1.0) };
        return Some(match *prefix {
            "KILO" => 1e3,
            "DECI" => 1e-1,
            "CENTI" => 1e-2,
            "MILLI" => 1e-3,
            "MICRO" => 1e-6,
            "NANO" => 1e-9,
            _ => return None,
        });
    }
    // An inch is 25.4 of another unit.
    let measure = file.follow(r.part("CONVERSION_BASED_UNIT")?.get(1)?)?;
    let args = &measure.parts.iter().find(|(name, args)| name.contains("MEASURE_WITH_UNIT") && !args.is_empty())?.1;
    let of = file.follow(args.get(1)?)?;
    let v = args[0].num()? * if depth < 4 { worth(file, &of, depth + 1)? } else { return None };
    (v > 0.0).then_some(v)
}

impl Tree {
    pub fn of(file: &File) -> Tree {
        // A product has a description of its shape, and that one or more shapes. Shapes that are said to
        // be the same are one.
        let described: HashMap<u32, u32> = file.all("PRODUCT_DEFINITION_SHAPE").filter_map(|(id, r)| Some((id, r.arg(2).id()?))).collect();
        let mut same: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut placed: HashMap<u32, (u32, u32, u32)> = HashMap::new();
        for (id, r) in file.all("SHAPE_REPRESENTATION_RELATIONSHIP") {
            let args = r.part("REPRESENTATION_RELATIONSHIP").unwrap_or_else(|| r.parts.first().map_or(&[], |p| p.1.as_slice()));
            let Some((a, b)) = args.get(2).and_then(Value::id).zip(args.get(3).and_then(Value::id)) else { continue };
            match r.part("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION").and_then(|t| t.first()?.id()) {
                Some(t) => {
                    placed.insert(id, (a, b, t));
                }
                None => {
                    same.entry(a).or_default().push(b);
                    same.entry(b).or_default().push(a);
                }
            }
        }
        let mut shapes: HashMap<u32, Vec<u32>> = HashMap::new();
        for (_, r) in file.all("SHAPE_DEFINITION_REPRESENTATION") {
            let Some((product, shape)) = r.arg(0).id().and_then(|d| described.get(&d)).zip(r.arg(1).id()) else { continue };
            let list = shapes.entry(*product).or_default();
            let mut todo = vec![shape];
            while let Some(s) = todo.pop() {
                if !list.contains(&s) && list.len() < 100 {
                    list.push(s);
                    todo.extend(same.get(&s).into_iter().flatten());
                }
            }
        }
        // Where a product stands within another one.
        let mut uses: HashMap<u32, (u32, u32)> = HashMap::new();
        for (id, r) in file.all("NEXT_ASSEMBLY_USAGE_OCCURRENCE") {
            if let Some(pair) = r.arg(3).id().zip(r.arg(4).id()) {
                uses.insert(id, pair);
            }
        }
        let mut places: HashMap<u32, Axes> = HashMap::new();
        for (_, r) in file.all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
            let Some((relation, item)) = r.arg(0).id().zip(r.arg(1).id().and_then(|d| described.get(&d))) else { continue };
            let (Some((a, b, t)), Some((_, child))) = (placed.get(&relation), uses.get(item)) else { continue };
            let Some(t) = file.get(*t).filter(|t| t.kind() == "ITEM_DEFINED_TRANSFORMATION") else { continue };
            let Some((one, two)) = t.arg(2).id().zip(t.arg(3).id()) else { continue };
            // The child comes first as a rule, but not with every program.
            let turned = shapes.get(child).is_some_and(|s| s.contains(b) && !s.contains(a));
            let ((from, in_from), (to, in_to)) = if turned { ((two, b), (one, a)) } else { ((one, a), (two, b)) };
            if let Some((from, to)) = placement(file, from, units(file, *in_from).length).zip(placement(file, to, units(file, *in_to).length)) {
                places.insert(*item, from.inverse().within(&to));
            }
        }
        let mut children: HashMap<u32, Vec<Child>> = HashMap::new();
        let mut order: Vec<(&u32, &(u32, u32))> = uses.iter().collect();
        order.sort();
        for (id, (parent, child)) in order {
            children.entry(*parent).or_default().push(Child { definition: *child, place: places.get(id).copied().unwrap_or(Axes::HERE) });
        }
        let inner: HashSet<u32> = uses.values().map(|u| u.1).collect();
        let mut definitions: Vec<u32> = shapes.keys().copied().collect();
        definitions.sort_unstable();
        let root = |d: &u32| {
            let shape = shapes[d][0];
            let size = units(file, shape).length;
            let zero = file.get(shape).and_then(|r| r.parts.first()?.1.iter().flat_map(Value::ids).find_map(|i| Some((i, placement(file, i, size)?))));
            Root { definition: *d, shape, zero }
        };
        let roots = definitions.iter().filter(|d| !inner.contains(d)).map(root).collect();
        Tree { shapes, children, roots }
    }
}

pub fn model(file: &File) -> Result<Model, String> {
    let tree = Tree::of(file);
    let mut b = Builder { file, units: Units { length: 1.0, angle: 1.0 }, edges: HashMap::new(), colors: colors(file), made: HashMap::new(), out: Model::default(), uses: 0, walked: 0 };
    for r in &tree.roots {
        b.product(&tree, r.definition, &Axes::HERE, 0)?;
    }
    if b.out.triangles.is_empty() {
        // Without products: everything that is there.
        for kind in SOLIDS {
            for (id, _) in file.all(kind) {
                b.item(id, &Axes::HERE, 0)?;
            }
        }
    }
    Ok(b.out)
}

/// The kinds of things a shape may have in it that are solids, or at least have a skin.
const SOLIDS: [&str; 4] = ["MANIFOLD_SOLID_BREP", "FACETED_BREP", "BREP_WITH_VOIDS", "SHELL_BASED_SURFACE_MODEL"];

/// The colour of everything that has one of its own: solids, skins and faces.
fn colors(file: &File) -> HashMap<u32, [u8; 3]> {
    let mut out = HashMap::new();
    let mut known: HashMap<u32, Option<[u8; 3]>> = HashMap::new();
    for kind in ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"] {
        for (_, r) in file.all(kind) {
            let Some(item) = r.parts.iter().find(|p| p.0 == "STYLED_ITEM" || p.0 == kind).and_then(|p| p.1.get(2)?.id()) else { continue };
            let found = r.arg(1).ids().find_map(|s| *known.entry(s).or_insert_with(|| color(file, s, 0)));
            if let Some(c) = found {
                out.insert(item, c);
            }
        }
    }
    out
}

/// The colour a style leads to. That of lines is passed over.
fn color(file: &File, id: u32, depth: usize) -> Option<[u8; 3]> {
    let r = file.get(id)?;
    match r.kind() {
        "COLOUR_RGB" => Some([1, 2, 3].map(|i| (r.arg(i).num().unwrap_or(0.5) * 255.0).round().clamp(0.0, 255.0) as u8)),
        "DRAUGHTING_PRE_DEFINED_COLOUR" | "PRE_DEFINED_COLOUR" => {
            let Value::Text(name) = r.arg(0) else { return None };
            Some(match *name {
                "red" => [255, 0, 0],
                "green" => [0, 255, 0],
                "blue" => [0, 0, 255],
                "yellow" => [255, 255, 0],
                "magenta" => [255, 0, 255],
                "cyan" => [0, 255, 255],
                "black" => [0, 0, 0],
                "white" => [255, 255, 255],
                _ => return None,
            })
        }
        "CURVE_STYLE" | "POINT_STYLE" => None,
        _ if depth > 8 => None,
        _ => r.parts.iter().flat_map(|p| &p.1).flat_map(|v| v.id().into_iter().chain(v.ids()).collect::<Vec<_>>()).find_map(|i| color(file, i, depth + 1)),
    }
}

struct Builder<'a> {
    file: &'a File<'a>,
    units: Units,
    edges: HashMap<u32, Option<Rc<Vec<P>>>>,
    colors: HashMap<u32, [u8; 3]>,
    /// Solids that were cut up before, as the triangles and points they have in the model.
    made: HashMap<u32, [usize; 4]>,
    out: Model,
    uses: usize,
    walked: usize,
}

impl Builder<'_> {
    fn product(&mut self, tree: &Tree, definition: u32, at: &Axes, depth: usize) -> Result<(), String> {
        if depth > MAX_LEVELS {
            return Err("The parts of this model are nested too deeply.".into());
        }
        for shape in tree.shapes.get(&definition).into_iter().flatten() {
            self.shape(*shape, at, depth)?;
        }
        for c in tree.children.get(&definition).into_iter().flatten() {
            self.product(tree, c.definition, &c.place.within(at), depth + 1)?;
        }
        Ok(())
    }

    fn shape(&mut self, id: u32, at: &Axes, depth: usize) -> Result<(), String> {
        let Some(r) = self.file.get(id) else { return Ok(()) };
        let of = units(self.file, id);
        if (of.length, of.angle) != (self.units.length, self.units.angle) {
            self.units = of;
            self.edges.clear();
        }
        for item in r.parts.iter().flat_map(|p| &p.1).flat_map(Value::ids) {
            self.item(item, at, depth)?;
        }
        Ok(())
    }

    fn item(&mut self, id: u32, at: &Axes, depth: usize) -> Result<(), String> {
        let Some(r) = self.file.get(id) else { return Ok(()) };
        self.uses += 1;
        if self.uses > MAX_USES || depth > MAX_LEVELS {
            return Err("This model is made of too many parts.".into());
        }
        if let Some(mapped) = r.part("MAPPED_ITEM") {
            // A shape used once more in another place.
            let source = mapped.get(1).and_then(|v| self.file.follow(v));
            let Some((origin, shape)) = source.as_ref().and_then(|s| s.arg(0).id().zip(s.arg(1).id())) else { return Ok(()) };
            let length = self.units.length;
            let (from, to) = (placement(self.file, origin, length), mapped.get(2).and_then(Value::id).and_then(|t| placement(self.file, t, length)));
            let place = from.zip(to).map_or(Axes::HERE, |(from, to)| from.inverse().within(&to));
            let before = self.units;
            self.shape(shape, &place.within(at), depth + 1)?;
            if before.length != self.units.length || before.angle != self.units.angle {
                self.units = before;
                self.edges.clear();
            }
            return Ok(());
        }
        let Some(shells) = self.shells(&r) else { return Ok(()) };
        let [t0, t1, p0, p1] = match self.made.get(&id) {
            Some(made) => *made,
            None => {
                let (t, p) = (self.out.triangles.len(), self.out.points.len());
                let own = self.colors.get(&id).copied();
                for (shell, same) in shells {
                    self.shell(shell, same, own)?;
                }
                let made = [t, self.out.triangles.len(), p, self.out.points.len()];
                self.made.insert(id, made);
                // Cut up where it lies; now it goes to its place.
                if *at != Axes::HERE {
                    for i in made[2]..made[3] {
                        self.out.points[i] = at.out(self.out.points[i].map(f64::from)).map(|v| v as f32);
                        self.out.normals[i] = turned(at, self.out.normals[i]);
                    }
                    self.made.remove(&id);
                }
                return Ok(());
            }
        };
        let shift = self.out.points.len() - p0;
        for i in p0..p1 {
            self.out.points.push(at.out(self.out.points[i].map(f64::from)).map(|v| v as f32));
            self.out.normals.push(turned(at, self.out.normals[i]));
            self.out.colors.push(self.out.colors[i]);
        }
        for i in t0..t1 {
            self.out.triangles.push(self.out.triangles[i].map(|k| k + shift as u32));
        }
        self.room()
    }

    fn room(&self) -> Result<(), String> {
        if self.out.triangles.len() > MAX_TRIANGLES { Err("This model has more detail than Electura shows.".into()) } else { Ok(()) }
    }

    /// The skins of a solid, and whether each faces outwards as it is.
    fn shells(&self, r: &Record) -> Option<Vec<(u32, bool)>> {
        let args = SOLIDS.iter().find_map(|k| r.part(k))?;
        // In a record of several parts the name is a part by itself.
        let args = if r.parts.len() == 1 { args.get(1..)? } else { args };
        let mut list: Vec<u32> = args.first().and_then(Value::id).into_iter().collect();
        list.extend(args.iter().flat_map(Value::ids));
        if let Some(more) = r.part("MANIFOLD_SOLID_BREP").filter(|_| r.parts.len() > 1) {
            list.extend(more.iter().filter_map(Value::id));
            list.dedup();
        }
        Some(
            list.into_iter()
                .filter_map(|id| {
                    let s = self.file.get(id)?;
                    if s.kind() == "ORIENTED_CLOSED_SHELL" { Some((s.arg(2).id()?, s.arg(3).is("T"))) } else { Some((id, true)) }
                })
                .collect(),
        )
    }

    fn shell(&mut self, id: u32, outward: bool, color: Option<[u8; 3]>) -> Result<(), String> {
        let Some(r) = self.file.get(id) else { return Ok(()) };
        let own = self.colors.get(&id).copied().or(color);
        for f in r.arg(1).ids() {
            let c = self.colors.get(&f).copied().or(own).unwrap_or(GREY);
            let c = self.paint(c);
            if self.face(f, outward, c).is_none() {
                self.out.skipped += 1;
            }
            self.room()?;
        }
        Ok(())
    }

    /// The number of a colour. When there are too many, the nearest there is.
    fn paint(&mut self, c: [u8; 3]) -> u8 {
        let all = &mut self.out.palette;
        let far = |a: &[u8; 3]| (0..3).map(|i| (i32::from(a[i]) - i32::from(c[i])).pow(2)).sum::<i32>();
        if let Some(i) = all.iter().position(|a| *a == c) {
            return i as u8;
        }
        if all.len() < 64 {
            all.push(c);
            return all.len() as u8 - 1;
        }
        (0..all.len()).min_by_key(|i| far(&all[*i])).unwrap_or(0) as u8
    }

    fn face(&mut self, id: u32, outward: bool, color: u8) -> Option<()> {
        let r = self.file.get(id)?;
        if r.kind() == "ORIENTED_FACE" {
            let same = r.arg(3).is("T");
            return self.face(r.arg(2).id().filter(|i| *i != id)?, outward == same, color);
        }
        let mut lines = Vec::new();
        for b in r.arg(1).ids() {
            let b = self.file.get(b)?;
            let mut line = self.line(b.arg(1).id()?)?;
            // A face that is turned round has its edges the other way, too.
            if b.arg(2).is("F") != !outward {
                line.reverse();
            }
            if line.len() > 1 {
                lines.push(line);
            }
        }
        let (surface, same) = match r.kind() {
            "ADVANCED_FACE" | "FACE_SURFACE" => (self.surface(r.arg(2).id()?, 0)?, r.arg(3).is("T")),
            _ => (plane_of(lines.first()?)?, true),
        };
        face(&mut self.out, &surface, same == outward, &lines, color).then_some(())
    }

    /// A closed line as points, the last one not being the first again. A single corner has one point.
    fn line(&mut self, id: u32) -> Option<Vec<P>> {
        let r = self.file.get(id)?;
        match r.kind() {
            "VERTEX_LOOP" => Some(Vec::new()),
            "POLY_LOOP" => r.arg(1).list().iter().map(|v| self.point(v)).collect(),
            "EDGE_LOOP" => {
                let mut out: Vec<P> = Vec::new();
                for o in r.arg(1).ids() {
                    let o = self.file.get(o)?;
                    let edge = self.edge(o.arg(3).id()?)?;
                    let n = edge.len() - 1;
                    if o.arg(4).is("F") { out.extend(edge[1..].iter().rev()) } else { out.extend(&edge[..n]) }
                }
                Some(out)
            }
            _ => None,
        }
    }

    fn point(&self, v: &Value) -> Option<P> {
        triple(self.file, v).map(|p| times(p, self.units.length)).filter(|p| p.iter().all(|c| c.abs() <= MAX_SIZE))
    }

    fn corner(&self, v: &Value) -> Option<P> {
        self.point(self.file.follow(v).filter(|r| r.kind() == "VERTEX_POINT")?.arg(1))
    }

    /// An edge from its first corner to its second, both included.
    fn edge(&mut self, id: u32) -> Option<Rc<Vec<P>>> {
        if let Some(known) = self.edges.get(&id) {
            return known.clone();
        }
        let made = if self.walked < MAX_WALKED { self.walk(id).map(Rc::new) } else { None };
        self.walked += made.as_ref().map_or(0, |m| m.len());
        self.edges.insert(id, made.clone());
        made
    }

    fn walk(&self, id: u32) -> Option<Vec<P>> {
        let r = self.file.get(id)?;
        if r.kind() != "EDGE_CURVE" {
            return None;
        }
        let (a, b) = (self.corner(r.arg(1))?, self.corner(r.arg(2))?);
        let forward = !r.arg(4).is("F");
        let mut out = vec![a];
        if let Some(curve) = r.arg(3).id().and_then(|c| self.curve(c, 0)).filter(|c| !matches!(c, Curve::Line { .. })) {
            let closed = r.arg(1) == r.arg(2) || distance(a, b) < 1e-7;
            let (from, mut to) = (curve.nearest(a), curve.nearest(b));
            if let Some(p) = curve.period() {
                let gap = if forward { to - from } else { from - to };
                let gap = if closed { p } else { gap.rem_euclid(p) };
                to = if forward { from + gap } else { from - gap };
            } else if closed {
                return Some(out);
            }
            // A closed spline is known from its beginning to its end only.
            let base = curve.range().filter(|_| curve.period().is_some_and(|p| p != TAU));
            match base {
                Some([lo, hi]) => {
                    let p = hi - lo;
                    let mut stops = vec![from];
                    let between = (((from.min(to) - lo) / p).floor() as i64..=((from.max(to) - lo) / p).ceil() as i64).map(|k| lo + p * k as f64);
                    let mut seams: Vec<f64> = between.filter(|t| *t > from.min(to) + p * 1e-9 && *t < from.max(to) - p * 1e-9).collect();
                    if !forward {
                        seams.reverse();
                    }
                    stops.extend(seams);
                    stops.push(to);
                    for w in stops.windows(2) {
                        let turn = (((w[0] + w[1]) / 2.0 - lo) / p).floor() * p;
                        out.extend(curve.between(w[0] - turn, w[1] - turn, NEAR).into_iter().map(|t| curve.at(t)));
                        out.push(curve.at((w[1] - turn).clamp(lo, hi)));
                    }
                    out.pop();
                }
                None => out.extend(curve.between(from, to, NEAR).into_iter().map(|t| curve.at(t))),
            }
        }
        out.push(b);
        Some(out)
    }

    fn axes(&self, v: &Value) -> Option<Axes> {
        placement(self.file, v.id()?, self.units.length)
    }

    fn size(&self, v: &Value) -> Option<f64> {
        v.num().map(|r| r * self.units.length).filter(|r| *r > 0.0 && *r <= MAX_SIZE)
    }

    fn vector(&self, v: &Value) -> Option<P> {
        let r = self.file.follow(v).filter(|r| r.kind() == "VECTOR")?;
        Some(times(unit(triple(self.file, r.arg(1))?)?, self.size(r.arg(2)).unwrap_or(1.0)))
    }

    fn curve(&self, id: u32, depth: usize) -> Option<Curve> {
        let r = self.file.get(id)?;
        if depth > 4 {
            return None;
        }
        Some(match r.kind() {
            "LINE" => Curve::Line { o: self.point(r.arg(1))?, d: self.vector(r.arg(2))? },
            "CIRCLE" => Curve::Ellipse { at: self.axes(r.arg(1))?, a: self.size(r.arg(2))?, b: self.size(r.arg(2))? },
            "ELLIPSE" => Curve::Ellipse { at: self.axes(r.arg(1))?, a: self.size(r.arg(2))?, b: self.size(r.arg(3))? },
            "HYPERBOLA" => Curve::Hyperbola { at: self.axes(r.arg(1))?, a: self.size(r.arg(2))?, b: self.size(r.arg(3))? },
            "PARABOLA" => Curve::Parabola { at: self.axes(r.arg(1))?, f: self.size(r.arg(2))? },
            "POLYLINE" => {
                let p: Vec<P> = r.arg(1).list().iter().map(|v| self.point(v)).collect::<Option<_>>()?;
                if p.len() < 2 {
                    return None;
                }
                Curve::Chain(p)
            }
            "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" | "TRIMMED_CURVE" => self.curve(r.arg(1).id()?, depth + 1)?,
            _ => Curve::Spline(self.spline(&r)?),
        })
    }

    fn spline(&self, r: &Record) -> Option<Spline> {
        // One record with everything, or one part with the curve and one with the knots.
        let whole = ["B_SPLINE_CURVE_WITH_KNOTS", "BEZIER_CURVE", "QUASI_UNIFORM_CURVE", "UNIFORM_CURVE"].contains(&r.kind());
        let base = if whole { r.parts.first()?.1.get(1..)? } else { r.part("B_SPLINE_CURVE")? };
        let knots = r.part("B_SPLINE_CURVE_WITH_KNOTS").map(|k| if whole { k.get(6..).unwrap_or(&[]) } else { k });
        let degree = count_of(base.first()?)?;
        let points = self.weighted(base.get(1)?.list(), r.part("RATIONAL_B_SPLINE_CURVE").and_then(|w| w.first()).map(Value::list))?;
        let knots = match knots {
            Some(k) => repeated(k.first()?, k.get(1)?)?,
            None => usual(degree, points.len(), r.part("UNIFORM_CURVE").is_some(), r.part("BEZIER_CURVE").is_some()),
        };
        fits(degree, &knots, points.len()).then_some(Spline { degree, points, knots })
    }

    /// Control points with their weights multiplied in.
    fn weighted(&self, points: &[Value], weights: Option<&[Value]>) -> Option<Vec<[f64; 4]>> {
        if weights.is_some_and(|w| w.len() != points.len()) {
            return None;
        }
        let one = |(i, v): (usize, &Value)| {
            let (p, w) = (self.point(v)?, weights.map_or(Some(1.0), |w| w[i].num())?);
            (w > 0.0).then_some([p[0] * w, p[1] * w, p[2] * w, w])
        };
        points.iter().enumerate().map(one).collect()
    }

    fn surface(&self, id: u32, depth: usize) -> Option<Surface> {
        let r = self.file.get(id)?;
        if depth > 4 {
            return None;
        }
        Some(match r.kind() {
            "PLANE" => Surface::Plane(self.axes(r.arg(1))?),
            "CYLINDRICAL_SURFACE" => Surface::Cylinder(self.axes(r.arg(1))?, self.size(r.arg(2))?),
            "CONICAL_SURFACE" => {
                let k = (r.arg(3).num()? * self.units.angle).tan();
                Surface::Cone(self.axes(r.arg(1))?, Some(r.arg(2).num()?.max(0.0) * self.units.length).filter(|r| *r <= MAX_SIZE)?, Some(k).filter(|k| k.abs() > 1e-9 && k.abs() < 1e6)?)
            }
            "SPHERICAL_SURFACE" => Surface::Sphere(self.axes(r.arg(1))?, self.size(r.arg(2))?),
            "TOROIDAL_SURFACE" | "DEGENERATE_TOROIDAL_SURFACE" => Surface::Torus(self.axes(r.arg(1))?, self.size(r.arg(2))?, self.size(r.arg(3))?),
            "SURFACE_OF_REVOLUTION" => Surface::Turned(self.axes(r.arg(2))?, self.curve(r.arg(1).id()?, 0)?),
            "SURFACE_OF_LINEAR_EXTRUSION" => Surface::Drawn(self.curve(r.arg(1).id()?, 0)?, self.vector(r.arg(2))?),
            "RECTANGULAR_TRIMMED_SURFACE" => self.surface(r.arg(1).id()?, depth + 1)?,
            _ => self.spline_surface(&r)?,
        })
    }

    fn spline_surface(&self, r: &Record) -> Option<Surface> {
        let whole = ["B_SPLINE_SURFACE_WITH_KNOTS", "BEZIER_SURFACE", "QUASI_UNIFORM_SURFACE", "UNIFORM_SURFACE"].contains(&r.kind());
        let base = if whole { r.parts.first()?.1.get(1..)? } else { r.part("B_SPLINE_SURFACE")? };
        let knots = r.part("B_SPLINE_SURFACE_WITH_KNOTS").map(|k| if whole { k.get(8..).unwrap_or(&[]) } else { k });
        let degree = [count_of(base.first()?)?, count_of(base.get(1)?)?];
        let rows = base.get(2)?.list();
        let count = [rows.len(), rows.first()?.list().len()];
        let weights = r.part("RATIONAL_B_SPLINE_SURFACE").and_then(|w| w.first()).map(Value::list);
        let mut points = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            if row.list().len() != count[1] {
                return None;
            }
            points.extend(self.weighted(row.list(), match weights { Some(w) => Some(w.get(i)?.list()), None => None })?);
        }
        let knots = match knots {
            Some(k) => [repeated(k.first()?, k.get(2)?)?, repeated(k.get(1)?, k.get(3)?)?],
            None => [0, 1].map(|a| usual(degree[a], count[a], r.part("UNIFORM_SURFACE").is_some(), r.part("BEZIER_SURFACE").is_some())),
        };
        (0..2).all(|a| fits(degree[a], &knots[a], count[a])).then(|| Surface::Spline(Box::new(SplineSurface::new(degree, count, points, knots))))
    }
}

fn turned(at: &Axes, n: [i8; 3]) -> [i8; 3] {
    at.turn(n.map(f64::from)).map(|v| v.round().clamp(-127.0, 127.0) as i8)
}

fn count_of(v: &Value) -> Option<usize> {
    v.num().filter(|n| *n >= 0.0 && *n < 1000.0).map(|n| n as usize)
}

/// Knots from how often each comes.
fn repeated(times: &Value, knots: &Value) -> Option<Vec<f64>> {
    let (times, knots) = (times.list(), knots.list());
    if times.len() != knots.len() {
        return None;
    }
    let mut out = Vec::new();
    for (n, k) in times.iter().zip(knots) {
        let (n, k) = (count_of(n).filter(|n| *n <= 20)?, k.num()?);
        out.extend(std::iter::repeat_n(k, n));
    }
    Some(out)
}

/// The knots of a spline that does not say them.
fn usual(degree: usize, points: usize, uniform: bool, pieces: bool) -> Vec<f64> {
    let n = points + degree + 1;
    if uniform {
        return (0..n).map(|i| i as f64).collect();
    }
    let spans = points.saturating_sub(degree);
    if pieces {
        return (0..n).map(|i| ((i.max(1) - 1) / degree.max(1)).min(spans.div_ceil(degree.max(1))) as f64).collect();
    }
    (0..n).map(|i| i.saturating_sub(degree).min(spans) as f64).collect()
}
