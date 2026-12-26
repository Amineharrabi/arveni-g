//! Patches: grids of surface points. The world makes them, looks decide what to do with them.
//! A look can fill a patch, paint strokes along it, or cut it out of paper.
use crate::math::*;

/// What a surface is made of. The numbers are shared with the shaders.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mat {
    Grass, Leaf, Bark, Skin, Spot, Blush, Sucker, Eye, Iris, Pupil, Glint, Line, Felt, Band, Lining, Sea, Headland, Flower, Title,
    /// What built things are made of
    Plain, Wood, Metal, Cloth, Glass, Stone, Light,
}
/// What built things are made of. They all take the color of `Tint::paint`.
pub const BUILT: [Mat; 7] = [Mat::Plain, Mat::Wood, Mat::Metal, Mat::Cloth, Mat::Glass, Mat::Stone, Mat::Light];
pub const MATS: usize = 26;
impl Mat {
    pub const ALL: [Mat; MATS] = [Mat::Grass, Mat::Leaf, Mat::Bark, Mat::Skin, Mat::Spot, Mat::Blush, Mat::Sucker, Mat::Eye, Mat::Iris, Mat::Pupil,
        Mat::Glint, Mat::Line, Mat::Felt, Mat::Band, Mat::Lining, Mat::Sea, Mat::Headland, Mat::Flower, Mat::Title,
        Mat::Plain, Mat::Wood, Mat::Metal, Mat::Cloth, Mat::Glass, Mat::Stone, Mat::Light];
}

/// Which piece of a body this is, so looks can layer pieces correctly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    Hill, Head, Spot, /** which eye, 0 and 1 are the main pair */ Eye(u8), Mouth, Arm(u8), Inside, Rim, Cap, Wrap,
    /// Part number of a creature built in a make block
    Made(u8),
}

#[derive(Clone, Debug)]
pub struct Patch {
    pub mat: Mat,
    /// Which color set to use. 0 is the look's own; characters bring theirs. See `World::tints`.
    pub tint: u8,
    pub piece: Piece,
    /// Points per row, and number of rows
    pub nu: usize, pub nv: usize,
    pub p: Vec<V3>,
    pub n: Vec<V3>,
    /// For limbs: the center line and its thickness, one entry per row
    pub spine: Option<(Vec<V3>, Vec<f64>)>,
    /// How brightly it shines by itself, 0 to 1
    pub glow: f64,
}

pub struct PatchSpec { pub outward: Option<V3>, pub wrap: bool }

impl Patch {
    /// `at(u, v)` gives the surface point. Normals come from the grid and face away from `outward`.
    pub fn build(mat: Mat, piece: Piece, nu: usize, nv: usize, spec: PatchSpec, at: impl Fn(f64, f64) -> V3) -> Patch {
        let mut p = Vec::with_capacity(nu * nv);
        for j in 0..nv { for i in 0..nu { p.push(at(i as f64 / (nu - 1) as f64, j as f64 / (nv - 1) as f64)); } }
        let mut n = Vec::with_capacity(nu * nv);
        for j in 0..nv { for i in 0..nu {
            let right = if i + 1 < nu { i + 1 } else if spec.wrap { 1 } else { i };
            let left = if i > 0 { i - 1 } else if spec.wrap { nu - 2 } else { 0 };
            let du = sub(p[j * nu + right], p[j * nu + left]);
            let dv = sub(p[(j + 1).min(nv - 1) * nu + i], p[j.saturating_sub(1) * nu + i]);
            let here = p[j * nu + i];
            let mut m = cross(du, dv);
            if len(m) < 1e-9 { m = spec.outward.map_or([0.0, 1.0, 0.0], |o| sub(here, o)); }
            m = norm(m);
            if let Some(o) = spec.outward { if dot(m, sub(here, o)) < 0.0 { m = mul(m, -1.0); } }
            n.push(m);
        } }
        Patch { mat, tint: 0, piece, nu, nv, p, n, spine: None, glow: 0.0 }
    }
    pub fn tinted(mut self, tint: u8) -> Self { self.tint = tint; self }

    /// Point, normal, direction along v and direction along u, anywhere on the surface
    pub fn sample(&self, u: f64, v: f64) -> Sample {
        let (x, y) = (clamp01(u) * (self.nu - 1) as f64, clamp01(v) * (self.nv - 1) as f64);
        let (i, j) = ((x as usize).min(self.nu - 2), (y as usize).min(self.nv - 2));
        let (k, fx, fy) = (j * self.nu + i, x - i as f64, y - j as f64);
        let g = |a: &[V3]| mix3(mix3(a[k], a[k + 1], fx), mix3(a[k + self.nu], a[k + self.nu + 1], fx), fy);
        Sample { p: g(&self.p), n: norm(g(&self.n)), dir: norm(sub(self.p[k + self.nu], self.p[k])), across: norm(sub(self.p[k + 1], self.p[k])) }
    }
}
pub struct Sample { pub p: V3, pub n: V3, pub dir: V3, pub across: V3 }

/// A small flat disc on a surface, such as a sucker
#[derive(Clone, Copy, Debug)]
pub struct Disc { pub p: V3, pub n: V3, pub r: f64, pub mat: Mat, pub tint: u8, pub piece: Piece }

/// Floats per vertex: position 3, normal 3, color 3, material 1
pub const STRIDE: usize = 10;

/// Triangles ready for the GPU. The material number packs `mat + 32 * tint`.
#[derive(Default, Clone)]
pub struct Mesh { pub a: Vec<f32> }
impl Mesh {
    pub fn count(&self) -> u32 { (self.a.len() / STRIDE) as u32 }
    pub fn code(mat: Mat, tint: u8) -> f32 { mat as u8 as f32 + 32.0 * tint as f32 }
    pub fn v(&mut self, p: V3, n: V3, code: f32, c: V3) {
        self.a.extend_from_slice(&[p[0] as f32, p[1] as f32, p[2] as f32, n[0] as f32, n[1] as f32, n[2] as f32, c[0] as f32, c[1] as f32, c[2] as f32, code]);
    }
    pub fn tri(&mut self, a: V3, b: V3, c: V3, n: V3, code: f32, col: V3) { self.v(a, n, code, col); self.v(b, n, code, col); self.v(c, n, code, col); }
    pub fn patch(&mut self, p: &Patch) {
        let code = Mesh::code(p.mat, p.tint);
        for j in 0..p.nv - 1 { for i in 0..p.nu - 1 {
            let (a, c) = (j * p.nu + i, (j + 1) * p.nu + i);
            for k in [a, a + 1, c + 1, a, c + 1, c] { self.v(p.p[k], p.n[k], code, [0.0, 0.0, p.glow]); }
        } }
    }
    pub fn disc(&mut self, d: &Disc) {
        let a = norm(cross(d.n, [0.3, 1.0, 0.2]));
        let b = cross(a, d.n);
        let rim = |i: usize| { let t = (i % 9) as f64 / 9.0 * TAU; add(d.p, add(mul(a, t.cos() * d.r), mul(b, t.sin() * d.r))) };
        for i in 0..9 { self.tri(d.p, rim(i), rim(i + 1), d.n, Mesh::code(d.mat, d.tint), [0.0; 3]); }
    }
}
