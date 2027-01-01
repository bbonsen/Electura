//! The board as a solid: bodies for its components, what lies on the board, and what runs into what.
//!
//! Everything here is in millimetres with x to the right, **y up** and z up, seen from the top side:
//! the directions mechanical programs use, and not those of the board (y down). The underside of the
//! board is at z = 0.
//!
//! One shape is enough for all of it: a [`Solid`] is a flat [`Profile`], with holes where it has any,
//! drawn out along an axis. [`mesh`] turns it into triangles to look at, [`step`] writes it as an exact
//! solid, and [`collide`] looks where two of them meet.
//!
//! * [`body`] makes the body of a component from its footprint: the outline of the package, its pads
//!   and what its name says.
//! * [`model`] says which detailed model a component has and where it stands. Hosts that find its file
//!   show that instead; `electura-step` reads it.
//! * [`layers`] makes the board itself from what is plotted on it.

pub mod body;
pub mod collide;
pub mod layers;
pub mod mesh;
pub mod model;
pub mod step;
pub mod triangulate;

use crate::netlist::{Component, Netlist};
use crate::{Board, BoardComponent, BoardSide, FootprintModel, Project};
use body::{Basis, Body};
use std::collections::BTreeSet;

/// What something is made of, which decides how it looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Material {
    Laminate,
    /// Solder mask on bare laminate.
    Mask,
    /// Solder mask with copper under it.
    MaskOnCopper,
    /// Copper that is not covered, with its finish.
    Pad,
    /// Copper inside the board.
    Copper,
    Silk,
    /// Moulded packages.
    Epoxy,
    /// Leads, pins, end caps, cans.
    Metal,
    /// Capacitors and inductors without a package.
    Ceramic,
    /// The top of chip resistors.
    Resistor,
    PlasticDark,
    PlasticLight,
    PlasticGreen,
    /// Boards of modules.
    Module,
    Lens,
    Sleeve,
}

impl Material {
    pub const ALL: [Material; 16] = [
        Material::Laminate,
        Material::Mask,
        Material::MaskOnCopper,
        Material::Pad,
        Material::Copper,
        Material::Silk,
        Material::Epoxy,
        Material::Metal,
        Material::Ceramic,
        Material::Resistor,
        Material::PlasticDark,
        Material::PlasticLight,
        Material::PlasticGreen,
        Material::Module,
        Material::Lens,
        Material::Sleeve,
    ];

    /// Red, green and blue from 0 to 255 as a screen shows them.
    pub fn color(self) -> [u8; 3] {
        match self {
            Material::Laminate => [186, 164, 110],
            Material::Mask => [16, 82, 46],
            Material::MaskOnCopper => [46, 140, 78],
            Material::Pad => [222, 184, 98],
            Material::Copper => [190, 116, 68],
            Material::Silk => [240, 240, 234],
            Material::Epoxy => [52, 54, 60],
            Material::Metal => [200, 203, 208],
            Material::Ceramic => [172, 138, 100],
            Material::Resistor => [38, 40, 46],
            Material::PlasticDark => [44, 45, 49],
            Material::PlasticLight => [226, 222, 208],
            Material::PlasticGreen => [58, 132, 84],
            Material::Module => [30, 74, 120],
            Material::Lens => [206, 70, 58],
            Material::Sleeve => [40, 54, 92],
        }
    }

    /// Whether it shines like metal.
    pub fn metal(self) -> bool {
        matches!(self, Material::Pad | Material::Copper | Material::Metal)
    }
}

/// A closed line in a plane. In an outline it runs counter-clockwise, in a hole clockwise; the makers of
/// profiles see to that.
#[derive(Clone, Debug, PartialEq)]
pub enum Loop {
    Points(Vec<[f64; 2]>),
    Circle { at: [f64; 2], r: f64 },
    /// What a round tool leaves on its way from `a` to `b`.
    Slot { a: [f64; 2], b: [f64; 2], r: f64 },
    /// Lines and arcs, of which a positive angle is counter-clockwise here: y points up.
    Path(Vec<crate::shape::Piece>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub outline: Loop,
    pub holes: Vec<Loop>,
}

/// Where a profile lies in space: its zero and the directions of its two axes, which are at right
/// angles and one long. The solid grows towards [`Frame::w`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub o: [f64; 3],
    pub u: [f64; 3],
    pub v: [f64; 3],
}

impl Frame {
    /// Flat on the board, `z` above it.
    pub fn level(z: f64) -> Frame {
        Frame { o: [0.0, 0.0, z], u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0] }
    }

    pub fn w(&self) -> [f64; 3] {
        cross(self.u, self.v)
    }

    /// The point `p` of the profile, `t` along the axis.
    pub fn at(&self, p: [f64; 2], t: f64) -> [f64; 3] {
        let w = self.w();
        std::array::from_fn(|i| self.o[i] + self.u[i] * p[0] + self.v[i] * p[1] + w[i] * t)
    }

    /// A direction of the profile's plane.
    pub fn along(&self, d: [f64; 2]) -> [f64; 3] {
        std::array::from_fn(|i| self.u[i] * d[0] + self.v[i] * d[1])
    }
}

/// A profile drawn out by `length`.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub frame: Frame,
    pub profile: Profile,
    pub length: f64,
    pub material: Material,
}

pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

impl Solid {
    /// The smallest upright box around it: the lowest and the highest corner.
    pub fn extent(&self) -> [[f64; 3]; 2] {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut take = |p: [f64; 2], r: f64| {
            for t in [0.0, self.length] {
                let at = self.frame.at(p, t);
                for i in 0..3 {
                    // A circle in this plane reaches so far along the axis i.
                    let reach = r * self.frame.u[i].hypot(self.frame.v[i]);
                    lo[i] = lo[i].min(at[i] - reach);
                    hi[i] = hi[i].max(at[i] + reach);
                }
            }
        };
        match &self.profile.outline {
            Loop::Points(pts) => pts.iter().for_each(|p| take(*p, 0.0)),
            Loop::Circle { at, r } => take(*at, *r),
            Loop::Slot { a, b, r } => [a, b].into_iter().for_each(|p| take(*p, *r)),
            Loop::Path(p) => crate::shape::points_of(p).iter().for_each(|p| take(*p, 0.0)),
        }
        [lo, hi]
    }

    /// Whether it stands upright on the board, so that its profile is what one sees from above.
    pub fn upright(&self) -> bool {
        self.frame.w()[2].abs() > 0.999_999
    }
}

/// How a component stands on the board: turned about the upright axis and, on the bottom side, turned
/// over. A body is never mirrored, although its footprint is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub o: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
}

impl Placement {
    pub const HERE: Placement = Placement { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0] };

    pub fn of(comp: &BoardComponent, thickness: f64) -> Placement {
        let (s, c) = comp.rot.to_radians().sin_cos();
        let bottom = comp.side == BoardSide::Bottom;
        let k = if bottom { -1.0 } else { 1.0 };
        Placement { o: [comp.x, -comp.y, if bottom { 0.0 } else { thickness }], x: [k * c, -k * s, 0.0], y: [s, c, 0.0] }
    }

    pub fn z(&self) -> [f64; 3] {
        cross(self.x, self.y)
    }

    pub fn turn(&self, d: [f64; 3]) -> [f64; 3] {
        let z = self.z();
        std::array::from_fn(|i| self.x[i] * d[0] + self.y[i] * d[1] + z[i] * d[2])
    }

    pub fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let d = self.turn(p);
        std::array::from_fn(|i| self.o[i] + d[i])
    }

    /// The same place when what it is given in stands at `outer`.
    pub fn within(&self, outer: &Placement) -> Placement {
        Placement { o: outer.point(self.o), x: outer.turn(self.x), y: outer.turn(self.y) }
    }

    pub fn solid(&self, s: &Solid) -> Solid {
        Solid { frame: Frame { o: self.point(s.frame.o), u: self.turn(s.frame.u), v: self.turn(s.frame.v) }, ..s.clone() }
    }
}

/// A component with its body, where it stands.
#[derive(Clone, Debug)]
pub struct Placed<'a> {
    pub comp: &'a BoardComponent,
    pub place: Placement,
    /// Also when it is shown by models: then it is as high as they are.
    pub body: Body,
    /// The models that are there, to be shown instead of the body.
    pub models: Vec<FootprintModel>,
}

/// What stands on a board, and what does not.
#[derive(Clone, Debug, Default)]
pub struct Parts<'a> {
    pub placed: Vec<Placed<'a>>,
    /// Components that are not fitted; they have no body.
    pub not_fitted: Vec<String>,
    /// The files of all models that would be shown if they were there.
    pub files: BTreeSet<String>,
}

/// The size of a model by the name of its file: its lowest and highest corner. `None` when there is no
/// such file.
pub type Sizes<'a> = &'a dyn Fn(&str) -> Option<[[f64; 3]; 2]>;

/// The components of a board with their bodies. Mounting holes, test points, logos and other things
/// without a part on them are left out, and so is what waits beside the board.
pub fn parts<'a>(project: &'a Project, board: &'a Board, netlist: &Netlist, sizes: Sizes) -> Parts<'a> {
    let mut out = Parts::default();
    let edge = crate::shape::bounds(board);
    for comp in &board.components {
        let Some(fp) = project.footprints.get(&comp.footprint) else { continue };
        let part: Option<&Component> = netlist.components.iter().find(|c| c.reference == comp.reference && !comp.free);
        let given = part.and_then(|c| c.props.get(body::HEIGHT)).and_then(|t| body::read_height(t));
        let wanted = model::models(fp, Some(comp));
        let found: Vec<([[f64; 3]; 2], FootprintModel)> = wanted.iter().filter_map(|m| Some((model::extent(m, sizes(&m.file)?), m.clone()))).collect();
        let around = found.iter().map(|f| f.0).reduce(|a, b| [std::array::from_fn(|i| a[0][i].min(b[0][i])), std::array::from_fn(|i| a[1][i].max(b[1][i]))]);
        let height = around.map(|a| a[1][2]).filter(|h| *h > 0.01);
        let simple = body::body(fp, height.or(given), board.stackup.thickness).map(|b| Body { basis: if height.is_some() { Basis::Model } else { b.basis }, ..b });
        let beside = crate::board::component_box(comp, fp).is_some_and(|b| edge[0].is_finite() && crate::geom::box_gap(&b, &edge) > 0.0);
        if beside {
            continue;
        }
        if part.is_some_and(|c| c.dnp) {
            if simple.is_some() {
                out.not_fitted.push(comp.reference.clone());
            }
            continue;
        }
        out.files.extend(wanted.into_iter().map(|m| m.file));
        let Some(body) = simple.or_else(|| model::block(around?)) else { continue };
        out.placed.push(Placed { comp, place: Placement::of(comp, board.stackup.thickness), body, models: found.into_iter().map(|f| f.1).collect() });
    }
    out
}

/// A length as people write it: at most two decimals.
pub(crate) fn mm(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}
