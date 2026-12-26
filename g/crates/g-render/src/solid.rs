//! The solid world: everything as triangles, the light framed around what the camera sees, and the
//! "world pass", a plainly lit picture that looks can show, paint over or sample from.
use crate::{gpu::*, shade::*};
use arveni::model::{LandForm, Species};
use g_core::*;
use rayon::prelude::*;
use std::{cell::RefCell, sync::{Arc, Mutex}};
use wgpu::*;

// ------------------------------------------------------------------ meshes
// The color slot of a vertex carries tone (added to the light) and a place on the surface in meters,
// so shaders can add grain that sticks to things while they move. For grass it is tone and height above the ground.

fn vertex(out: &mut [f32], p: V3, n: V3, c: V3, code: f32) {
    let f = |v: V3| v.map(|x| x as f32);
    let (p, n, c) = (f(p), f(n), f(c));
    out.copy_from_slice(&[p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], c[2], code]);
}

/// Direction of a branch at a joint, and two axes around it
#[derive(Clone, Copy, Debug)]
pub struct Frame { pub axis: V3, pub a: V3, pub b: V3 }
/// A closed ring of points around a joint. The last point repeats the first.
pub struct Ring { pub p: Vec<V3>, pub n: Vec<V3> }

/// The skin of one tree, planned once. Only the joints move afterwards.
pub struct Wood<'a> {
    pub tree: &'a Tree,
    /// The branch that carries on through each joint. `u32::MAX` at the tips.
    pub heir: Vec<u32>,
    /// Radius at each joint. Side branches widen where they leave thicker wood, as real ones do.
    pub width: Vec<f64>,
    /// Branches almost as thick as the wood they leave. They share its last ring, so a fork has no collar.
    fork: Vec<bool>,
    /// Joints, parents always before children
    order: Vec<u32>,
    /// Branch pieces grouped by how many sides they have: thick wood gets more
    groups: Vec<(usize, Vec<u32>)>,
    flare: f64,
}
impl<'a> Wood<'a> {
    pub fn new(tree: &'a Tree) -> Self {
        let n = tree.pos.len();
        let parent = |i: usize| tree.parent.get(i).copied().filter(|&p| (p as usize) < n && p as usize != i);
        let (mut heir, mut kids) = (vec![u32::MAX; n], vec![Vec::new(); n]);
        for i in 0..n { if let Some(p) = parent(i) {
            kids[p as usize].push(i as u32);
            let h = &mut heir[p as usize];
            if *h == u32::MAX || tree.load[i] > tree.load[*h as usize] { *h = i as u32; }
        } }
        let mut order: Vec<u32> = (0..n as u32).filter(|&i| parent(i as usize).is_none()).collect();
        let mut at = 0;
        while at < order.len() { let i = order[at] as usize; order.extend(&kids[i]); at += 1; }
        // Along each branch: how far from its fork we are, and how thick the wood is that it left
        let (mut width, mut fork) = (tree.radius.clone(), vec![(1e9, 0.0f64); n]);
        for &i in &order { let i = i as usize; if let Some(p) = parent(i) {
            let (p, step) = (p as usize, tree.reach[i] - tree.reach[p as usize]);
            fork[i] = if heir[p] == i as u32 { (fork[p].0 + step, fork[p].1) } else { (step, width[p]) };
            let (d, thick) = fork[i];
            if thick > 0.0 { width[i] += (thick * 0.88 - width[i]).max(0.0) * (-d / (thick * 1.25)).exp(); }
        } }
        let twin = (0..n).map(|i| parent(i).is_some_and(|p| heir[p as usize] != i as u32 && tree.radius[i] > 0.5 * tree.radius[p as usize])).collect();
        let mut groups: Vec<(usize, Vec<u32>)> = [24, 16, 8, 5].map(|s| (s, Vec::new())).into();
        for &i in &order { if parent(i as usize).is_some() {
            let r = tree.radius[i as usize];
            groups[if r > 0.2 { 0 } else if r > 0.09 { 1 } else if r > 0.035 { 2 } else { 3 }].1.push(i);
        } }
        Wood { tree, heir, width, fork: twin, order, groups, flare: match tree.species { Species::Oak => 0.95, Species::Pine => 0.6, Species::Birch => 0.45 } }
    }

    /// Axes at every joint, carried from the root upward so the skin never twists
    pub fn frames(&self, nodes: &[V3]) -> Vec<Frame> {
        let mut out = vec![Frame { axis: [0.0, 1.0, 0.0], a: [1.0, 0.0, 0.0], b: [0.0, 0.0, -1.0] }; nodes.len()];
        let mut forks = vec![[0.0; 3]; nodes.len()];
        for &i in &self.order { let i = i as usize; if self.fork[i] { let p = self.tree.parent[i] as usize; forks[p] = add(forks[p], norm(sub(nodes[i], nodes[p]))); } }
        for &i in &self.order {
            let (i, h) = (i as usize, self.heir[i as usize]);
            let p = self.tree.parent[i] as usize;
            let came = if p < nodes.len() { norm(sub(nodes[i], nodes[p])) } else { [0.0, 1.0, 0.0] };
            // A joint faces halfway between the wood below and the wood above it. At a fork, above is both ways.
            let axis = if h == u32::MAX { came } else { norm(add(came, norm(add(norm(sub(nodes[h as usize], nodes[i])), forks[i])))) };
            out[i] = carry(if p < nodes.len() { out[p].a } else { [1.0, 0.0, 0.0] }, if len(axis) < 0.5 { came } else { axis });
        }
        out
    }
    /// How far the bark is from the middle of the branch. Roots flare at the ground and ridges run up the trunk.
    pub fn swell(&self, node: usize, p: V3, angle: f64) -> f64 {
        let t = self.tree;
        let low = 1.0 - smooth(0.35, 1.15, t.reach[node] / t.trunk_h.max(0.1)); // gone before the first fork
        if low <= 0.0 { return 1.0; }
        let up = (p[1] - t.base[1]).max(0.0);
        1.0 + low * (self.flare * (-up / 0.42).exp() * (0.75 + 0.45 * (angle * 5.0 + 1.0).cos()) + 0.05 * (angle * 9.0).sin())
    }
    /// Bark around a joint. `grow` makes it wider than it is, for outlines.
    pub fn ring(&self, frames: &[Frame], nodes: &[V3], i: usize, sides: usize, grow: f64) -> Ring {
        self.around(frames[i], nodes[i], i, self.width[i] * grow, sides)
    }
    fn around(&self, f: Frame, c: V3, node: usize, r: f64, sides: usize) -> Ring {
        let (mut p, mut n) = (Vec::with_capacity(sides + 1), Vec::with_capacity(sides + 1));
        for k in 0..=sides {
            let t = (k % sides) as f64 / sides as f64 * TAU;
            let d = add(mul(f.a, t.cos()), mul(f.b, t.sin()));
            p.push(mad(c, d, r * self.swell(node, c, t)));
            n.push(d);
        }
        Ring { p, n }
    }

    /// Where the piece of wood that ends at a joint begins, and where it ends
    pub fn piece(&self, frames: &[Frame], nodes: &[V3], i: usize, sides: usize) -> (Ring, Ring) {
        let p = self.tree.parent[i] as usize;
        // The main branch and its equals continue their parent's ring. Side branches start hidden inside the parent.
        let from = if self.heir[p] == i as u32 || self.fork[i] { self.ring(frames, nodes, p, sides, 1.0) } else {
            let f = carry(frames[p].a, norm(sub(nodes[i], nodes[p])));
            self.around(f, nodes[p], i, (self.width[p] * 0.7).min(self.width[i] * 1.5), sides)
        };
        (from, self.ring(frames, nodes, i, sides, 1.0))
    }

    pub fn floats(&self) -> usize { self.groups.iter().map(|(s, g)| s * 6 * g.len()).sum::<usize>() * STRIDE }
    /// Write the bark into `out`, which must be [`Wood::floats`] long
    pub fn write(&self, nodes: &[V3], tint: u8, out: &mut [f32]) {
        let (t, frames, code) = (self.tree, self.frames(nodes), Mesh::code(Mat::Bark, tint));
        let mut rest = out;
        for (sides, group) in &self.groups {
            let one = sides * 6 * STRIDE;
            let (here, after) = std::mem::take(&mut rest).split_at_mut(one * group.len());
            rest = after;
            here.par_chunks_mut(one).zip(group).for_each(|(out, &i)| {
                let i = i as usize;
                let p = t.parent[i] as usize;
                let (from, to) = self.piece(&frames, nodes, i, *sides);
                for (k, quad) in out.chunks_exact_mut(6 * STRIDE).enumerate() {
                    let v = |r: &Ring, k: usize, at: usize| (r.p[k], r.n[k], [0.0, k as f64 / *sides as f64, t.reach[at]]);
                    let c = [v(&from, k, p), v(&from, k + 1, p), v(&to, k + 1, i), v(&to, k, i)];
                    for (o, j) in quad.chunks_exact_mut(STRIDE).zip([0, 1, 2, 0, 2, 3]) { vertex(o, c[j].0, c[j].1, c[j].2, code); }
                }
            });
        }
    }
}
/// Turn a set of axes to a new direction with as little spin as possible
fn carry(a: V3, axis: V3) -> Frame {
    let mut a = mad(a, axis, -dot(a, axis));
    if len(a) < 1e-3 { a = cross(axis, if axis[2].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] }); }
    let a = norm(a);
    Frame { axis, a, b: cross(axis, a) }
}

/// Vertices per leaf: four triangles, enough for a shape that isn't a diamond
const LEAF: usize = 12;
pub fn foliage_floats(tree: &Tree) -> usize { tree.leaves.len() * LEAF * STRIDE }
/// Write a tree's leaves into `out`, which must be [`foliage_floats`] long. Oak leaves are full, birch leaves hang, pine has needles.
pub fn foliage(tree: &Tree, pose: &TreePose, wind: V3, tint: u8, out: &mut [f32]) {
    let code = Mesh::code(Mat::Leaf, tint);
    out.par_chunks_mut(LEAF * STRIDE).zip(&tree.leaves).enumerate().for_each(|(i, (out, l))| {
        let p = pose.leaves.get(i).copied().unwrap_or(l.p);
        let w = pose.lobe_wind.get(l.lobe as usize).copied().unwrap_or(0.0);
        let turn = l.seed * 40.0;
        let hang = match tree.species { Species::Birch => -0.9, Species::Oak => 0.15, Species::Pine => 0.3 };
        let lean = add([turn.sin(), hang, turn.cos()], mul(wind, w * 1.3)); // leaves stream when it blows
        let tone = (hash(i as i64, 3) - 0.5) * 0.17 - l.depth * 0.16 + 0.03;
        if tree.species == Species::Pine {
            let mut out = out.chunks_exact_mut(STRIDE);
            for k in 0..4 {
                let t = turn + k as f64 * 1.7;
                let d = norm(add(add(mul(l.n, 0.55), [t.sin() * 0.8, 0.12, t.cos() * 0.8]), mul(wind, w * 0.5)));
                let side = mul(norm(cross(d, [0.2, 0.3, 1.0])), l.size * 0.09);
                for q in [add(p, side), mad(p, d, l.size * 1.5), sub(p, side)] { if let Some(o) = out.next() { vertex(o, q, l.n, [tone + 0.03 * k as f64, 0.0, 0.0], code); } }
            }
            return;
        }
        // In the plane of the leaf, folded a little along its middle
        let mut a = mad(lean, l.n, -dot(lean, l.n) * 0.8);
        if len(a) < 1e-3 { a = cross(l.n, [0.0, 0.4, 1.0]); }
        let a = norm(a);
        let b = norm(cross(a, l.n));
        let (s, wide) = (l.size, if tree.species == Species::Birch { 0.46 } else { 0.56 });
        let at = |x: f64, y: f64| add(mad(p, a, x * s), mad(mul(b, y * s * wide), l.n, -0.22 * s * y.abs()));
        let nl = |y: f64| norm(mad(l.n, b, y * 0.4));
        let q = [(at(-1.0, 0.0), l.n), (at(-0.35, -0.86), nl(-1.0)), (at(-0.35, 0.86), nl(1.0)), (at(0.36, -0.7), nl(-1.0)), (at(0.36, 0.7), nl(1.0)), (at(1.0, 0.0), l.n)];
        for (o, j) in out.chunks_exact_mut(STRIDE).zip([0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4]) { vertex(o, q[j].0, q[j].1, [tone, 0.0, 0.0], code); }
    });
}

/// A patch with its surface measured in meters, for grain
pub fn patch(p: &Patch, out: &mut Mesh) {
    if p.nu < 2 || p.nv < 2 { return; }
    let (row, col) = (p.nv / 2 * p.nu, p.nu / 4);
    let along = |a: usize, step: usize, n: usize| (1..n).map(|k| len(sub(p.p[a + k * step], p.p[a + (k - 1) * step]))).sum::<f64>();
    let (w, h) = (along(row, 1, p.nu) / (p.nu - 1) as f64, along(col, p.nu, p.nv) / (p.nv - 1) as f64);
    let code = Mesh::code(p.mat, p.tint);
    for j in 0..p.nv - 1 { for i in 0..p.nu - 1 {
        for (x, y) in [(i, j), (i + 1, j), (i + 1, j + 1), (i, j), (i + 1, j + 1), (i, j + 1)] {
            let k = y * p.nu + x;
            // What shines has no grain, but it has a strength
            out.v(p.p[k], p.n[k], code, if p.mat == Mat::Light { [0.0, 0.0, p.glow] } else { [0.0, x as f64 * w, y as f64 * h] });
        }
    } }
}
pub fn actor(a: &Actor, out: &mut Mesh) {
    for p in &a.patches { patch(p, out); }
    for d in &a.discs { out.disc(d); }
}
pub fn prop(h: &Prop, out: &mut Mesh) { for p in &h.patches { patch(p, out); } }

/// Leaves in the air, curled and turning
pub fn loose(leaves: &[LooseLeaf], tint: u8, out: &mut Mesh) {
    let code = Mesh::code(Mat::Leaf, tint);
    for f in leaves {
        let s = f.size * f.fade;
        if s < 1e-3 { continue; }
        let a = norm([f.spin.cos(), f.spin.sin(), 0.3]);
        let b = norm(cross(a, [f.tilt.sin(), 0.2, f.tilt.cos()]));
        let n = cross(a, b);
        let tone = (hash(f.seed, 4) - 0.5) * 0.2;
        // Close to the lens these are big, so they get a real outline: widest before the middle, pointed, with a stem
        const N: usize = 8;
        let half = |x: f64| 0.54 * (1.0 - x * x).max(0.0).powf(0.75) * (1.0 - 0.22 * x);
        let at = |x: f64, y: f64| { let w = y * half(x); (mad(add(f.p, add(mul(a, x * s), mul(b, w * s))), n, s * (0.34 * x * x - 0.26 * w.abs())), norm(add(n, add(mul(a, -0.6 * x), mul(b, 0.4 * y))))) };
        for k in 0..N { for y in [-1.0, 1.0] {
            let (x0, x1) = (k as f64 / N as f64 * 2.0 - 1.0, (k + 1) as f64 / N as f64 * 2.0 - 1.0);
            for (x, y) in [(x0, 0.0), (x1, 0.0), (x1, y), (x0, 0.0), (x1, y), (x0, y)] { let (p, n) = at(x, y); out.v(p, n, code, [tone + 0.06 * y, 0.0, 0.0]); }
        } }
        let (foot, end, thin) = (at(-0.96, 0.0).0, mad(at(-1.0, 0.0).0, add(a, mul(n, -0.5)), -0.4 * s), mul(b, 0.035 * s));
        out.tri(sub(foot, thin), add(foot, thin), end, n, code, [tone - 0.15, 0.0, 0.0]);
    }
}

/// Distant land. The ridge comes from the world; below it the slopes fold and lean toward us, so light has something to rest on.
/// `level` is where it comes out of the sea or the plain: [`Stage::level`].
pub fn headlands(lands: &[Headland], level: f64, out: &mut Mesh) {
    const ROWS: usize = 14;
    for h in lands { if h.ridge.len() > 1 {
        let n = h.ridge.len();
        // Each ridge point gives a few columns, for folds finer than the ridge itself
        let wide = (n - 1) * 3 + 1;
        let p = Patch::build(Mat::Headland, Piece::Hill, wide, ROWS, PatchSpec { outward: None, wrap: false }, |u, v| {
            let r = spline(&h.ridge, u);
            let (az, tall) = (r[0].atan2(-r[2]), (r[1] - level).max(0.0));
            let fold = fbm(az * 9.0 + h.index as f64 * 7.0, v * 0.9, 4.0) * tall * 0.42 * (v * (1.6 - v)).min(0.6);
            let near = 1.0 - (tall * (1.1 * v + 0.6 * v * v) + fold) / h.dist.max(1.0);
            [r[0] * near, level - 0.5 + (tall + 0.5) * (1.0 - v * v * (0.35 + 0.65 * v)), r[2] * near]
        });
        let mut p = p;
        for (n, q) in p.n.iter_mut().zip(&p.p) {
            if dot(*n, *q) > 0.0 { *n = mul(*n, -1.0); } // face the viewer
            *n = norm(add(*n, mul(norm([-q[0], 0.6 * h.dist, -q[2]]), 1.1))); // seen through this much air, folds are soft
        }
        out.patch(&p);
    } }
}

// ------------------------------------------------------------------- light

pub const SHADOW: u32 = 4096;
/// Puts the shadow map where the camera looks. Its size is fixed for a whole shot and it moves in whole pixels, so shadows never crawl.
pub struct LightRig { dir: V3, r: V3, u: V3, shots: RefCell<Vec<Option<f64>>> }
impl LightRig {
    /// `sun` points toward the light. A look may cheat it.
    pub fn new(sun: V3) -> Self {
        let mut f = norm(mul(sun, -1.0));
        if f[1].abs() > 0.998 || len(f) < 0.5 { f = norm([0.05, -1.0, -0.03]); } // straight down has no sideways
        let r = norm(cross(f, [0.0, 1.0, 0.0]));
        LightRig { dir: f, r, u: cross(r, f), shots: RefCell::default() }
    }
    /// Stretch bounds to hold a ball. Bounds run along the light's right, up and forward: two numbers each.
    fn hold(&self, b: &mut [f64; 6], p: V3, r: f64) {
        for (k, axis) in [self.r, self.u, self.dir].into_iter().enumerate() {
            let x = dot(p, axis);
            b[k * 2] = b[k * 2].min(x - r);
            b[k * 2 + 1] = b[k * 2 + 1].max(x + r);
        }
    }
    /// Bounds of what a camera sees
    fn seen(&self, stage: &dyn Stage, cam: &Cam) -> [f64; 6] {
        let mut b = [1e9, -1e9, 1e9, -1e9, 1e9, -1e9];
        // Where a grid of view rays meets the ground
        for j in 0..=8 { for i in 0..=8 {
            let (x, y) = (i as f64 / 4.0 - 1.0, j as f64 / 4.0 - 1.0);
            let mut z = 0.6;
            while z < 42.0 {
                let p = cam.unproject(x, y, z);
                if p[1] < stage.height(p[0], p[2]) { self.hold(&mut b, p, 0.3); break; }
                z *= 1.09;
            }
        } }
        for l in stage.trees().iter().flat_map(|t| &t.lobes) { if cam.depth(l.c) < 60.0 && in_view(cam, l.c, l.r) { self.hold(&mut b, l.c, l.r * 1.15); } }
        if b[0] > b[1] { self.hold(&mut b, cam.target, 4.0); }
        b
    }
    fn need(b: &[f64; 6]) -> f64 { ((b[1] - b[0]).max(b[3] - b[2]) * 0.5 * 1.12).clamp(6.0, 30.0) }
    pub fn frame(&self, stage: &dyn Stage, state: &State) -> Light {
        let mut b = self.seen(stage, &state.cam);
        for a in &state.actors { if in_view(&state.cam, a.middle, a.scale * 1.3) { self.hold(&mut b, a.middle, a.scale * 1.3); } }
        let mut shots = self.shots.borrow_mut();
        if shots.len() <= state.shot { shots.resize(state.shot + 1, None); }
        let planned = *shots[state.shot].get_or_insert_with(|| stage.cams(state.shot).iter().step_by(3).map(|c| Self::need(&self.seen(stage, c))).fold(6.0, f64::max));
        // Something outside the plan, such as a high leap: grow in steps, so it happens rarely
        let mut half: f64 = planned;
        while half < Self::need(&b) - 1e-9 { half *= 1.2; }
        let half = half.min(30.0);
        let texel = 2.0 * half / SHADOW as f64;
        let snap = |x: f64| (x / texel).round() * texel;
        let c = add(add(mul(self.r, snap((b[0] + b[1]) / 2.0)), mul(self.u, snap((b[2] + b[3]) / 2.0))), mul(self.dir, (b[4] + b[5]) / 2.0));
        let deep = 200.0;
        Light { m: ortho(c, self.dir, half, deep), texel, deep }
    }
}
fn in_view(cam: &Cam, c: V3, r: f64) -> bool { let q = cam.project(c); let m = r * cam.s / q[2].max(0.3); q[2] > 0.1 && q[0].abs() < 1.0 + m / cam.aspect && q[1].abs() < 1.0 + m }

/// How far the ground has gone over into what is painted behind it, 0 to 1. It ends somewhere, but nobody may see where.
/// The hill needs none of this: it falls away before it ends.
pub fn dissolve(stage: &dyn Stage, p: V3) -> f64 {
    match stage.film().place.land.form { LandForm::Hill | LandForm::Nothing => 0.0, _ => smooth(40.0, 46.0, p[0].abs()).max(smooth(-21.0, -26.5, p[2])) }
}

/// Wind piles sand and snow up around whatever stands in it for long, further on the side it blows to. Without these heaps
/// trunks end in a hard edge, which only grass hides.
pub fn drifts(stage: &dyn Stage, out: &mut Mesh) {
    if stage.ripples().is_none() { return; }
    let wind = stage.wind_dir();
    for t in stage.trees() {
        let (b, r) = (t.base, t.trunk_r);
        let (high, wide) = (0.07 + 0.2 * r, 0.2 + 1.2 * r); // narrow, or it would bury the arms of whoever sits beside a trunk
        out.patch(&Patch::build(Mat::Grass, Piece::Hill, 33, 9, PatchSpec { outward: Some([b[0], b[1] - 50.0, b[2]]), wrap: true }, |u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let far = r + v * wide * (1.0 + 0.8 * (c * wind[0] + s * wind[2]).max(0.0));
            let (x, z) = (b[0] + far * c, b[2] + far * s);
            [x, stage.height(x, z) - 0.01 + (high + 0.01) * (1.0 - v) * (1.0 - v), z]
        }));
    }
}

/// The shadow map itself. Draw casters into it, then bind `tex` and `compare` as bindings 2 and 3 of [`SCENE`].
pub struct ShadowMap {
    pub tex: Tex, pub compare: Sampler, light: Buffer, mesh: RenderPipeline, mesh_bind: BindGroup,
    /// The same view of the same things, but from below: what is nearest to the ground wins. One pixel large unless it is needed.
    pub under: Tex, under_mesh: RenderPipeline, under_bind: BindGroup,
}
const CAST: &str = "
@group(0) @binding(0) var<uniform> m: mat4x4f;
@vertex fn vs(@location(0) p: vec3f) -> @builtin(position) vec4f { return m * vec4f(p, 1.0); }
// The ground sinks a little here, so its flat facets never shade themselves. Its curve is shaded by its normals instead.
@vertex fn meshVs(@location(0) p: vec3f, @location(1) code: f32) -> @builtin(position) vec4f {
  return m * vec4f(p - vec3f(0.0, select(0.0, 0.07, (i32(code + 0.5) & 31) == 0), 0.0), 1.0);
}";
impl ShadowMap {
    pub fn new(gpu: &Gpu) -> Self { ShadowMap::with(gpu, false) }
    /// `under` makes room for the view from below, which a place that is nothing needs for its shadows
    pub fn with(gpu: &Gpu, under: bool) -> Self {
        let shader = gpu.shader(CAST);
        let layout = VertexBufferLayout { array_stride: (STRIDE * 4) as u64, step_mode: VertexStepMode::Vertex, attributes: &[
            VertexAttribute { format: VertexFormat::Float32x3, offset: 0, shader_location: 0 }, VertexAttribute { format: VertexFormat::Float32, offset: 36, shader_location: 1 }] };
        let mesh = gpu.pipeline(Pipe { vs: "meshVs", buffers: &[layout.clone()], depth: Some(Depth::default()), ..Pipe::new(&shader) });
        let under_mesh = gpu.pipeline(Pipe { vs: "meshVs", buffers: &[layout], depth: Some(Depth { write: true, compare: CompareFunction::Greater }), ..Pipe::new(&shader) });
        let size = if under { SHADOW } else { 1 };
        let light = gpu.uniform(16);
        ShadowMap {
            tex: gpu.texture(SHADOW, SHADOW, DEPTH, TexOpts::default()), compare: gpu.sampler(|d| d.compare = Some(CompareFunction::Less)),
            under: gpu.texture(size, size, DEPTH, TexOpts::default()),
            mesh_bind: gpu.bind(&mesh, 0, &[Bind::Buffer(&light)]), under_bind: gpu.bind(&under_mesh, 0, &[Bind::Buffer(&light)]), mesh, under_mesh, light,
        }
    }
    /// A pipeline for casters with their own vertex layout. Positions come first in each vertex.
    pub fn caster(&self, gpu: &Gpu, stride: u64) -> (RenderPipeline, BindGroup) {
        let layout = VertexBufferLayout { array_stride: stride, step_mode: VertexStepMode::Vertex, attributes: &[VertexAttribute { format: VertexFormat::Float32x3, offset: 0, shader_location: 0 }] };
        let pipe = gpu.pipeline(Pipe { buffers: &[layout], depth: Some(Depth::default()), ..Pipe::new(&gpu.shader(CAST)) });
        let bind = gpu.bind(&pipe, 0, &[Bind::Buffer(&self.light)]);
        (pipe, bind)
    }
    pub fn aim(&self, gpu: &Gpu, light: &Light) { gpu.write(&self.light, &light.m.map(|x| x as f32)); }
    /// Start an empty map. Meshes in [`MESH_LAYOUT`] can be drawn right away.
    pub fn begin<'e>(&self, enc: &'e mut CommandEncoder) -> RenderPass<'e> {
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor { depth_stencil_attachment: Some(depth_clear(&self.tex.view, StoreOp::Store)), ..Default::default() });
        pass.set_pipeline(&self.mesh);
        pass.set_bind_group(0, &self.mesh_bind, &[]);
        pass
    }
    /// Start the empty view from below. Draw only what stands on the ground into it, not the ground.
    pub fn begin_under<'e>(&self, enc: &'e mut CommandEncoder) -> RenderPass<'e> {
        let ops = Some(Operations { load: LoadOp::Clear(0.0), store: StoreOp::Store });
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor { depth_stencil_attachment: Some(RenderPassDepthStencilAttachment { view: &self.under.view, depth_ops: ops, stencil_ops: None }), ..Default::default() });
        pass.set_pipeline(&self.under_mesh);
        pass.set_bind_group(0, &self.under_bind, &[]);
        pass
    }
}
pub fn depth_clear(view: &TextureView, store: StoreOp) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment { view, depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store }), stencil_ops: None }
}
/// An attachment that starts out in one color
pub fn cleared<'a>(view: &'a TextureView, resolve: Option<&'a TextureView>, color: Color) -> Option<RenderPassColorAttachment<'a>> {
    let store = if resolve.is_some() { StoreOp::Discard } else { StoreOp::Store };
    Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: resolve, ops: Operations { load: LoadOp::Clear(color), store } })
}

// -------------------------------------------------------------- world pass

/// `touch` may bend the normal of a surface: position, normal, place on the surface in meters, material code.
pub const PLAIN: &str = "fn touch(p: vec3f, n: vec3f, at: vec2f, code: f32) -> vec3f { return n; }";
/// `backdrop` is everything behind the solid world. This one is bare sky, and below it the sea, a valley or a plain.
pub const OPEN_SKY: &str = "fn backdrop(d: vec3f) -> vec3f { if (d.y > 0.0) { return skyColor(d); } return below(d); }";

const WORLD: &str = "
struct V { @builtin(position) pos: vec4f, @location(0) @interpolate(perspective, centroid) world: vec3f, @location(1) @interpolate(perspective, centroid) n: vec3f, @location(2) @interpolate(perspective, centroid) c: vec3f, @location(3) @interpolate(flat) code: f32 };
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) c: vec3f, @location(3) m: f32) -> V { return V(S.vp * vec4f(p, 1.0), p, n, c, m); }
struct O { @location(0) color: vec4f, @location(1) info: vec4f };
// Birch bark peels in short dark dashes around the trunk
fn marks(code: f32, at: vec2f) -> f32 {
  let bent = at + (vec2f(vnoise(at * vec2f(24.0, 9.0)), vnoise(at * vec2f(19.0, 14.0) + 4.0)) - 0.5) * vec2f(0.05, 0.06);
  let dash = vnoise(vec2f(bent.x * 7.0, bent.y * 15.0)); let old = smoothstep(0.9, 0.1, at.y);
  let blur = clamp(fwidth(dash), 0.02, 0.3); // no harder than a pixel
  let birch = matOf(code) == M_BARK && tintOf(code) == i32(S.tags.x + 0.5);
  return select(0.0, -0.5 * smoothstep(0.74 - blur, 0.76 + blur, dash) - 0.4 * old * smoothstep(0.35, 0.7, vnoise(vec2f(at.x * 11.0 + 5.0, at.y * 4.0))), birch);
}
@group(0) @binding(4) var underMap: texture_depth_2d;
// How close things are above the ground here, 0 to 1. Nothing further up than .6 m counts.
fn touching(p: vec3f) -> f32 {
  let q = S.light * vec4f(p, 1.0); if (max(abs(q.x), abs(q.y)) >= 1.0) { return 0.0; }
  // The samples stay on a grid, and only their weights move with us, or the shadow would have steps
  let gap = max(round(0.035 / S.map.x), 1.0); let at = (q.xy * vec2f(0.5, -0.5) + 0.5) * 4096.0 / gap; let k = floor(at); var s = 0.0;
  for (var y = -3; y <= 4; y++) { for (var x = -3; x <= 4; x++) {
    let o = k + vec2f(f32(x), f32(y)); let z = textureLoad(underMap, vec2i(o * gap), 0); let w = max(4.0 - abs(o.x - at.x), 0.0) * max(4.0 - abs(o.y - at.y), 0.0);
    if (z > 0.0) { s += w * clamp(1.0 - (q.z - z) * S.map.y / 0.6, 0.0, 1.0); }
  } }
  return s / 256.0;
}
@fragment fn fs(i: V) -> O {
  let m = matOf(i.code); let ground = m == M_GRASS;
  if (S.page.w > 1.5 && ground) { return O(vec4f(S.page.rgb * (1.0 - 0.55 * touching(i.world)), 0.0), vec4f(0.0, 1.0, 0.0, 1.0)); }
  if (S.page.w > 0.5 && ground) {
    // A page is no ground. It only catches shadows: a clear one where things touch it, and a wide faint one.
    let up = vec3f(0.0, 1.0, 0.0); let lit = 0.45 * shadowOn(i.world + up * 0.004, up, 2.5) + 0.55 * shadowOn(i.world + up * 0.004, up, 9.0);
    return O(vec4f(S.page.rgb * mix(vec3f(0.7, 0.69, 0.71), vec3f(1.0), lit), 0.0), vec4f(0.0, 1.0, 0.0, 1.0));
  }
  // Grass is as light as the ground it grows from. Lit tips would tear long shadows to pieces.
  let up = select(0.0, 0.85 * i.c.y, ground);
  let n = touch(i.world, normalize(i.n), i.c.yz, i.code);
  let l = lightOver(i.world - vec3f(0.0, up, 0.0), n, select(n, normalize(i.n), S.waves.z > 0.0), i.code, 1.6) + i.c.x + marks(i.code, i.c.yz) + select(0.0, bands(i.world, i.n), ground);
  // Alpha says how much of a contact shadow belongs here: all of it, except up on the blades. They stand in no corner.
  let rest = 1.0 - 0.85 * smoothstep(0.0, 0.02, up);
  var c = ramp(i.code, l);
  // A lamp that is off is dull. One that is on shows its own color all over, a little lighter where it looks at us.
  if (m == M_LIGHT) { let at = max(dot(normalize(i.n), normalize(S.eye.xyz - i.world)), 0.0); c = mix(c * 0.72, mix(ramp(i.code, 0.5), vec3f(1.0), 0.05 + 0.3 * at * at), i.c.z); }
  // Fog never touches a title, and a lamp shines through half of it
  c = hazy(c, i.world, S.tags.z * select(select(1.0, 0.5, m == M_LIGHT), 0.0, m == M_TITLE));
  // The ground ends where nobody can see it: there it already looks like what is behind it
  if (ground && i.c.z > 0.0) { c = mix(c, backdrop(normalize(i.world - S.eye.xyz)), i.c.z); }
  return O(vec4f(c, rest), vec4f(f32(m + 1) / 32.0, l, f32(tintOf(i.code)) / 256.0, 1.0));
}
struct B { @builtin(position) pos: vec4f, @location(0) d: vec3f };
@vertex fn backVs(@builtin(vertex_index) i: u32) -> B {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
  let right = normalize(cross(S.forward.xyz, vec3f(0.0, 1.0, 0.0))); let up = cross(right, S.forward.xyz);
  return B(vec4f(p, 0.99999, 1.0), S.forward.xyz + right * p.x * S.key.w / S.sun.w + up * p.y / S.sun.w);
}
@fragment fn backFs(i: B) -> O {
  if (S.page.w > 0.5) { return O(vec4f(S.page.rgb, 0.0), vec4f(0.0, 1.0, 0.0, 1.0)); }
  let d = normalize(i.d); let water = wet(d) > 0.5;
  return O(vec4f(backdrop(d), 1.0), vec4f(select(0.0, f32(M_SEA + 1) / 32.0, water), select(1.0, 0.5, water), 0.0, 1.0));
}";

#[derive(Clone, Copy)]
pub struct PassOpts<'a> {
    /// 1, or 4 for smooth edges. With 4 there is no `info`, because materials can't be averaged.
    pub samples: u32,
    /// WGSL for `touch` and `backdrop`: see [`PLAIN`] and [`OPEN_SKY`]
    pub touch: &'a str, pub backdrop: &'a str,
}
impl Default for PassOpts<'_> { fn default() -> Self { PassOpts { samples: 1, touch: PLAIN, backdrop: OPEN_SKY } } }

/// What to put into one drawing of the world
#[derive(Clone, Copy)]
pub struct Show<'a> {
    pub trees: bool, pub leaves: bool, pub ground: bool, pub far: bool, pub cast: bool,
    /// More triangles from the look. The first ones cast shadows, those after `cast_until` vertices don't.
    pub extra: Option<(&'a Mesh, u32)>,
}
impl Default for Show<'_> { fn default() -> Self { Show { trees: true, leaves: true, ground: true, far: true, cast: true, extra: None } } }

/// Draws the shadow map and the lit world into textures.
/// `color` is the picture. `info` holds (material + 1) / 32, light, and tint / 256; 0 is sky. `depth` goes with [`SKY`]'s `linearDepth`.
pub struct WorldPass<'a> {
    pub palette: Palette, pub ramps: Ramps,
    /// The [`Scene`] and ramp buffers, for a look's own shaders
    pub scene: Buffer, pub ramp_buffer: Buffer,
    pub shadow: ShadowMap,
    pub color: Tex, pub info: Option<Tex>, pub depth: Tex,
    pub mesh: Mesh,
    gpu: &'a Gpu, stage: &'a dyn Stage, rig: LightRig, wood: Vec<Wood<'a>>,
    /// The smooth-edged color before it is averaged
    fine: Option<Tex>,
    ground: Buffer, ground_count: u32, far_count: u32,
    moving: Option<Buffer>, staging: Arc<Mutex<Vec<Buffer>>>, main: RenderPipeline, back: RenderPipeline, bind: BindGroup, back_bind: BindGroup,
}
impl<'a> WorldPass<'a> {
    pub fn new(gpu: &'a Gpu, stage: &'a dyn Stage, palette: Palette, o: PassOpts) -> Res<WorldPass<'a>> {
        let (w, h, hdr) = (gpu.width, gpu.height, TextureFormat::Rgba16Float);
        let ramps = Ramps::new(stage, &palette);
        let (scene, ramp_buffer, shadow) = (gpu.uniform(Scene::FLOATS), ramps.upload(gpu), ShadowMap::with(gpu, stage.plain().is_some()));
        let shader = gpu.shader(&[SCENE, SKY, o.touch, o.backdrop, WORLD].concat());
        let targets = &[(hdr, None), (hdr, None)][..if o.samples > 1 { 1 } else { 2 }];
        let main = gpu.pipeline(Pipe { targets, buffers: &[MESH_LAYOUT], depth: Some(Depth::default()), samples: o.samples, ..Pipe::new(&shader) });
        let back = gpu.pipeline(Pipe { vs: "backVs", fs: "backFs", targets, depth: Some(Depth { write: false, compare: CompareFunction::Less }), samples: o.samples, ..Pipe::new(&shader) });
        gpu.check()?;
        // The hill and the far land never move: they are uploaded once
        let mut still = Mesh::default();
        still.patch(stage.hill());
        if still.a.is_empty() { return Err("the hill has no surface to draw".into()); }
        drifts(stage, &mut still);
        let ground_count = still.count();
        for v in still.a.chunks_exact_mut(STRIDE) { v[8] = dissolve(stage, [v[0], v[1], v[2]].map(f64::from)) as f32; }
        headlands(stage.headlands(), stage.level(), &mut still);
        let ground = gpu.device.create_buffer(&BufferDescriptor { label: None, size: still.a.len() as u64 * 4, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false });
        gpu.write(&ground, &still.a);
        let bind = gpu.bind(&main, 0, &[Bind::Buffer(&scene), Bind::Buffer(&ramp_buffer), Bind::Tex(&shadow.tex.view), Bind::Sampler(&shadow.compare), Bind::Tex(&shadow.under.view)]);
        let back_bind = gpu.bind(&back, 0, &[Bind::Buffer(&scene), Bind::Buffer(&ramp_buffer)]);
        let one = TexOpts::default();
        let many = TexOpts { samples: o.samples, usage: TextureUsages::TEXTURE_BINDING, ..one };
        Ok(WorldPass {
            rig: LightRig::new(stage.shadows()), wood: stage.trees().iter().map(Wood::new).collect(),
            color: gpu.texture(w, h, hdr, one), info: (o.samples == 1).then(|| gpu.texture(w, h, hdr, one)), depth: gpu.texture(w, h, DEPTH, many),
            fine: (o.samples > 1).then(|| gpu.texture(w, h, hdr, TexOpts { samples: o.samples, ..one })),
            palette, ramps, scene, ramp_buffer, shadow, mesh: Mesh::default(), gpu, stage, ground, ground_count, far_count: still.count() - ground_count, moving: None, staging: Arc::default(), main, back, bind, back_bind,
        })
    }

    /// Everything that moves, as triangles. Trees come first because their size never changes.
    fn build(&mut self, state: &State, show: &Show) {
        let (stage, a) = (self.stage, &mut self.mesh.a);
        let trees = if show.trees { state.trees.len().min(self.wood.len()) } else { 0 };
        let leafy = |t: &Tree| if show.leaves { foliage_floats(t) } else { 0 };
        let fixed = self.wood[..trees].iter().map(|w| w.floats() + leafy(w.tree)).sum();
        a.truncate(fixed);
        a.resize(fixed, 0.0);
        let mut rest = &mut a[..];
        for (w, pose) in self.wood.iter().zip(&state.trees).take(trees) {
            let tint = tree_tint(stage, w.tree.species);
            let (bark, after) = std::mem::take(&mut rest).split_at_mut(w.floats());
            let (leaves, after) = after.split_at_mut(leafy(w.tree));
            w.write(&pose.nodes, tint, bark);
            if show.leaves { foliage(w.tree, pose, stage.wind_dir(), tint, leaves); }
            rest = after;
        }
        let m = &mut self.mesh;
        loose(&state.loose, stage.trees().first().map_or(0, |t| tree_tint(stage, t.species)), m);
        for x in &state.actors { actor(x, m); }
        for x in &state.props { prop(x, m); }
    }

    /// Send the moving triangles through staging memory that is kept from frame to frame.
    /// `Queue::write_buffer` takes new memory every time, and beyond about 32 MB a frame that alone costs 40 ms.
    /// wgpu's own `StagingBelt` does the same as this, but it panics when the card is lost.
    fn upload(&mut self, enc: &mut CommandEncoder) -> Res<Option<Buffer>> {
        const PIECE: usize = 1 << 21; // floats, so 8 MB
        let (device, a) = (&self.gpu.device, &self.mesh.a);
        if a.is_empty() { return Ok(None); }
        let need = a.len() as u64 * 4;
        let buffer = match self.moving.take() {
            Some(b) if b.size() >= need => b,
            _ => device.create_buffer(&BufferDescriptor { label: None, size: (need + need / 3).next_multiple_of(16), usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false }),
        };
        for (i, piece) in a.chunks(PIECE).enumerate() {
            let free = self.staging.lock().map_err(|_| "the staging memory was left in a bad state")?.pop();
            let from = free.unwrap_or_else(|| device.create_buffer(&BufferDescriptor { label: None, size: PIECE as u64 * 4, usage: BufferUsages::MAP_WRITE | BufferUsages::COPY_SRC, mapped_at_creation: true }));
            let size = piece.len() as u64 * 4;
            from.slice(..size).get_mapped_range_mut().map_err(|e| format!("could not send triangles to the graphics card. It may be lost or out of memory: {e}"))?.copy_from_slice(bytemuck::cast_slice(piece));
            from.unmap();
            enc.copy_buffer_to_buffer(&from, 0, &buffer, (i * PIECE * 4) as u64, size);
            // Free again once the card has read it
            let (pool, again) = (self.staging.clone(), from.clone());
            enc.map_buffer_on_submit(&from, MapMode::Write, .., move |ok| if let (Ok(()), Ok(mut free)) = (ok, pool.lock()) { free.push(again); });
        }
        self.moving = Some(buffer.clone());
        Ok(Some(buffer))
    }

    /// Draw one moment. Submit `enc` before drawing another: they share one [`Scene`].
    pub fn draw(&mut self, enc: &mut CommandEncoder, state: &State, show: Show) -> Res<Scene> {
        let gpu = self.gpu;
        for (w, p) in self.wood.iter().zip(&state.trees) { if p.nodes.len() != w.tree.pos.len() { return Err(format!("a tree has {} joints but its pose has {}", w.tree.pos.len(), p.nodes.len())); } }
        self.build(state, &show);
        let mut casting = self.mesh.count();
        if let Some((extra, first)) = show.extra { casting += first.min(extra.count()); self.mesh.a.extend_from_slice(&extra.a); }
        let count = self.mesh.count();
        let buffer = self.upload(enc)?;
        let light = self.rig.frame(self.stage, state);
        let mut scene = Scene::new(self.stage, &self.palette, &state.cam, state.t, [gpu.width, gpu.height], &light);
        if let Some(p) = &state.page { scene.page = [p.color[0] as f32, p.color[1] as f32, p.color[2] as f32, 1.0]; }
        scene.tags[3] = state.clear as f32;
        gpu.write(&self.scene, scene.floats());
        self.shadow.aim(gpu, &light);
        {
            let mut pass = self.shadow.begin(enc);
            if show.cast {
                if show.ground { pass.set_vertex_buffer(0, self.ground.slice(..)); pass.draw(0..self.ground_count, 0..1); }
                if let Some(b) = &buffer { pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..casting, 0..1); }
            }
        }
        if let (true, Some(b)) = (show.cast && self.stage.plain().is_some(), &buffer) {
            let mut pass = self.shadow.begin_under(enc);
            pass.set_vertex_buffer(0, b.slice(..));
            pass.draw(0..casting, 0..1);
        }
        let mut colors = vec![match &self.fine { Some(f) => cleared(&f.view, Some(&self.color.view), Color::BLACK), None => cleared(&self.color.view, None, Color::BLACK) }];
        if let Some(i) = &self.info { colors.push(cleared(&i.view, None, Color::BLACK)); }
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &colors, depth_stencil_attachment: Some(depth_clear(&self.depth.view, StoreOp::Store)), ..Default::default() });
        // Solid things first: the sky then only costs what is left of the picture
        pass.set_pipeline(&self.main);
        pass.set_bind_group(0, &self.bind, &[]);
        if let Some(b) = &buffer { pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..count, 0..1); }
        pass.set_vertex_buffer(0, self.ground.slice(..));
        let (g, all) = (self.ground_count, self.ground_count + self.far_count);
        pass.draw(if show.ground { 0 } else { g }..if show.far { all } else { g }, 0..1);
        pass.set_pipeline(&self.back);
        pass.set_bind_group(0, &self.back_bind, &[]);
        pass.draw(0..3, 0..1);
        Ok(scene)
    }
}
