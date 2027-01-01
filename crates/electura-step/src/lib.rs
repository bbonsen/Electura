//! 3D models of components: what makers and KiCad give out as STEP files.
//!
//! [`read`] turns such a file into triangles with colours, to look at. [`graft`] takes the file as it is
//! into the STEP file of a board, where it stays an exact solid.
//!
//! The reader is made for components: solids bounded by planes, cylinders, cones, spheres, rings, turned
//! and drawn-out curves and splines, with their colours, in any unit, and parts put together from others.
//! It was written from the public description of the format; KiCad's geometry kernel is the judge
//! (`tests/kicad.rs`). A model is not trusted: its size, its depth and what becomes of it have limits,
//! and a face that makes no sense is left out and counted.

mod curve;
mod face;
mod file;
pub mod graft;
mod shape;
mod space;
mod surface;

/// The largest file that is read. KiCad's largest model has 9 MB.
pub const MAX_BYTES: usize = 64_000_000;
/// Records in a file.
const MAX_RECORDS: usize = 3_000_000;
/// Triangles of one model. More than that is a model of a machine and not of a component.
const MAX_TRIANGLES: usize = 2_000_000;
/// How far flat pieces may stray from what is round, in millimetres.
const NEAR: f64 = 0.01;

/// A model to look at, in millimetres, as it lies in its file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub points: Vec<[f32; 3]>,
    /// Where the surface faces at each point, 127 being one.
    pub normals: Vec<[i8; 3]>,
    /// The colour of each point: an index into `palette`.
    pub colors: Vec<u8>,
    /// Three points each, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// Red, green and blue from 0 to 255 as a screen shows them.
    pub palette: Vec<[u8; 3]>,
    /// Faces of which nothing could be made.
    pub skipped: usize,
}

impl Model {
    fn point(&mut self, p: space::P, n: space::P, color: u8) -> u32 {
        self.points.push(p.map(|v| v as f32));
        self.normals.push(n.map(|v| (v * 127.0).round().clamp(-127.0, 127.0) as i8));
        self.colors.push(color);
        self.points.len() as u32 - 1
    }

    /// The lowest and the highest corner of the box around it.
    pub fn extent(&self) -> Option<[[f64; 3]; 2]> {
        let first = self.points.first()?.map(f64::from);
        Some(self.points.iter().fold([first; 2], |[lo, hi], p| [std::array::from_fn(|i| lo[i].min(p[i].into())), std::array::from_fn(|i| hi[i].max(p[i].into()))]))
    }

    fn corners(&self) -> impl Iterator<Item = [space::P; 3]> + '_ {
        self.triangles.iter().map(|t| t.map(|i| self.points[i as usize].map(f64::from)))
    }

    /// What the triangles enclose, in cubic millimetres, when they are closed.
    pub fn volume(&self) -> f64 {
        self.corners().map(|[a, b, c]| space::dot(a, space::cross(b, c)) / 6.0).sum()
    }

    /// How far its skin is from being closed: 0 for closed solids, whatever their shape, and more when
    /// faces are missing or the wrong way round.
    ///
    /// On a closed skin everything that faces one way is matched by something that faces the other way,
    /// and the volume is the same whether one adds it up along x, y or z.
    pub fn open(&self) -> f64 {
        let Some([lo, hi]) = self.extent() else { return 0.0 };
        let (from, size) = (space::middle(lo, hi), space::distance(lo, hi).max(1e-9) / 2.0);
        let (mut sum, mut moments, mut all) = ([0.0; 3], [[0.0; 3]; 3], 0.0);
        for [a, b, c] in self.corners() {
            let n = space::cross(space::sub(b, a), space::sub(c, a));
            let at = space::sub(space::times(space::add(space::add(a, b), c), 1.0 / 3.0), from);
            sum = space::add(sum, n);
            all += space::length(n);
            for (i, row) in moments.iter_mut().enumerate() {
                *row = space::add(*row, space::times(n, at[i] / size));
            }
        }
        let volume = (moments[0][0] + moments[1][1] + moments[2][2]) / 3.0;
        let off = (0..9).map(|i| (moments[i / 3][i % 3] - if i % 4 == 0 { volume } else { 0.0 }).abs()).fold(0.0, f64::max);
        if all > 0.0 { space::length(sum).max(off) / all } else { 0.0 }
    }
}

/// Read a STEP file as triangles.
pub fn read(text: &str) -> Result<Model, String> {
    let file = file::File::read(text)?;
    let model = shape::model(&file)?;
    if model.triangles.is_empty() {
        return Err("There is no solid in this STEP file.".into());
    }
    Ok(model)
}
