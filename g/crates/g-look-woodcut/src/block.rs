//! The solid things, printed onto both plates at twice the size of the picture. They hide each other here, so every edge is as clean as the plates are fine.
use crate::{inks::*, knife};
use arveni::model::Species;
use bytemuck::{Pod, Zeroable};
use g_core::{eyes::{lightness, marks, mouth_marks, Mark, Role}, *};
use g_draw::{Canvas, Facts, Ruler, Store, Who};
use g_render::{gpu::*, solid::{depth_clear, Wood}};
use rayon::prelude::*;
use wgpu::*;

/// So many pixels of a plate for one of the picture
pub const FINE: u32 = 2;
/// The black block and the color blocks
pub struct Plates { pub key: Canvas, pub dye: Canvas, depth: Tex }
impl Plates {
    pub fn new(gpu: &Gpu) -> Plates {
        let (w, h) = (gpu.width * FINE, gpu.height * FINE);
        Plates { key: Canvas::new(gpu, w, h, TextureFormat::R8Unorm, 1), dye: Canvas::new(gpu, w, h, TextureFormat::Rgba8Unorm, 1), depth: gpu.texture(w, h, DEPTH, TexOpts::default()) }
    }
    pub fn begin<'e>(&self, enc: &'e mut CommandEncoder, fresh: bool) -> RenderPass<'e> {
        let ops = Operations { load: if fresh { LoadOp::Clear(Color::TRANSPARENT) } else { LoadOp::Load }, store: StoreOp::Store };
        let targets = [&self.key.tex, &self.dye.tex].map(|t| Some(RenderPassColorAttachment { view: &t.view, depth_slice: None, resolve_target: None, ops }));
        let mut depth = depth_clear(&self.depth.view, StoreOp::Store);
        if !fresh { depth.depth_ops = Some(Operations { load: LoadOp::Load, store: StoreOp::Store }); }
        enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &targets, depth_stencil_attachment: Some(depth), ..Default::default() }).forget_lifetime()
    }
}

/// What the shaders of [`knife`] know about the moment
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Scene { pub vp: [f32; 16], pub eye: [f32; 4], pub key: [f32; 4], pub size: [f32; 4], pub px: [f32; 4], pub place: [f32; 4], pub waves: [f32; 4], pub light: [f32; 4], pub ahead: [f32; 4], pub right: [f32; 4], pub up: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Vert { p: [f32; 3], n: [i16; 4], t: [i16; 4], s: [i16; 4], at: [f32; 2], ink: [f32; 4], more: [f32; 4] }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Blade { /** middle, and half its length in meters */ pub p: [f32; 4], /** where it points on the picture, its width compared to its length, and meters it lies further back */ pub way: [f32; 4], pub ink: [f32; 4] }

/// How a patch is cut. The numbers are those in [`knife`].
#[derive(Clone, Copy, PartialEq)]
enum Way { Around = 0, Hard = 1, Ink = 2, Bare = 3, Land = 4, Bark = 5, Birch = 6 }

pub struct Block<'a> {
    gpu: &'a Gpu, stage: &'a dyn Stage,
    scene: Buffer, bind: BindGroup, body: RenderPipeline, ground: RenderPipeline, sky: RenderPipeline, leaf: RenderPipeline,
    /// Triangles of the ground out to the horizon, and the far land
    still: (Store, u32, Store, u32), bodies: (Store, Store, u32), blades: (Store, u32), wood: Vec<Wood<'a>>,
}

impl<'a> Block<'a> {
    pub fn new(facts: &Facts<'a>, plates: &Plates) -> Res<Block<'a>> {
        let (gpu, stage) = (facts.gpu, facts.stage);
        let module = gpu.shader(&knife::code());
        let scene = gpu.uniform(std::mem::size_of::<Scene>() / 4);
        let seen = ShaderStages::VERTEX_FRAGMENT;
        let tex = |binding, sample_type| BindGroupLayoutEntry { binding, visibility: seen, ty: BindingType::Texture { sample_type, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None };
        let layout = gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &[
            BindGroupLayoutEntry { binding: 0, visibility: seen, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            tex(1, TextureSampleType::Float { filterable: false }), tex(2, TextureSampleType::Uint)] });
        let bind = gpu.device.create_bind_group(&BindGroupDescriptor { label: None, layout: &layout, entries: &[
            BindGroupEntry { binding: 0, resource: scene.as_entire_binding() }, BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&facts.place.view) }, BindGroupEntry { binding: 2, resource: BindingResource::TextureView(&facts.who.view) }] });
        let whole = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let make = |vs: &str, fs: &str, buffer: Option<VertexBufferLayout<'static>>, deep: bool| gpu.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None, layout: Some(&whole), vertex: VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &buffer.map(|b| vec![Some(b)]).unwrap_or_default() },
            primitive: PrimitiveState::default(), depth_stencil: Some(DepthStencilState { format: DEPTH, depth_write_enabled: Some(deep), depth_compare: Some(if deep { CompareFunction::Less } else { CompareFunction::Always }), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), fragment: Some(FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[plates.key.format, plates.dye.format].map(|format| Some(ColorTargetState { format, blend: Some(OVER), write_mask: ColorWrites::ALL })) }), multiview_mask: None, cache: None,
        });
        const BODY: [VertexAttribute; 7] = vertex_attr_array![0 => Float32x3, 1 => Snorm16x4, 2 => Snorm16x4, 3 => Snorm16x4, 4 => Float32x2, 5 => Float32x4, 6 => Float32x4];
        const FLOOR: [VertexAttribute; 2] = vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        const BLADE: [VertexAttribute; 3] = vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
        let per = |stride: usize, attributes: &'static [VertexAttribute], step_mode| Some(VertexBufferLayout { array_stride: stride as u64, step_mode, attributes });
        let mut still = (Store::new(BufferUsages::VERTEX), 0, Store::new(BufferUsages::VERTEX), 0);
        let floor = floor(stage);
        still.1 = floor.len() as u32;
        still.0.set(gpu, &floor);
        let land = lands(stage);
        still.3 = land.len() as u32;
        still.2.set(gpu, &land);
        let block = Block {
            body: make("bodyVs", "bodyFs", per(std::mem::size_of::<Vert>(), &BODY, VertexStepMode::Vertex), true), ground: make("groundVs", "groundFs", per(24, &FLOOR, VertexStepMode::Vertex), true),
            sky: make("skyVs", "skyFs", None, false), leaf: make("leafVs", "leafFs", per(std::mem::size_of::<Blade>(), &BLADE, VertexStepMode::Instance), true),
            still, bodies: (Store::new(BufferUsages::VERTEX), Store::new(BufferUsages::INDEX), 0), blades: (Store::new(BufferUsages::VERTEX), 0), wood: stage.trees().iter().map(Wood::new).collect(), gpu, stage, scene, bind,
        };
        gpu.check()?;
        Ok(block)
    }

    pub fn aim(&self, scene: &Scene) { self.gpu.write(&self.scene, bytemuck::cast_slice(std::slice::from_ref(scene))); }

    /// Send everybody and every tree. `blades` are leaves, which lie on the trees and hide each other like everything else.
    pub fn load(&mut self, facts: &mut Facts, state: &State, dress: &Dress, blades: &[Blade]) {
        let mut parts: Vec<(Vec<Vert>, Vec<u32>)> = Vec::new();
        let mut list: Vec<(Who, usize, &Patch, Tone, Way, Ruler)> = Vec::new();
        for (i, a) in state.actors.iter().enumerate() { for (n, p) in a.patches.iter().enumerate().filter(|(n, _)| !in_face(a, *n)) {
            let tone = dress.of(true, i, p.mat, p.tint);
            list.push((Who::Actor(i), n, p, tone, way(p), facts.ruler(state.shot, Who::Actor(i), n)));
        } }
        for (i, h) in state.props.iter().enumerate() { for (n, p) in h.patches.iter().enumerate() {
            list.push((Who::Prop(i), n, p, dress.of(false, i, p.mat, p.tint), way(p), facts.ruler(state.shot, Who::Prop(i), n)));
        } }
        parts.par_extend(list.par_iter().map(|(who, n, p, tone, way, ruler)| {
            let face = match who { Who::Actor(i) => cleared(&state.actors[*i]), _ => vec![] };
            grid(p, ruler, *tone, *way, (who.code(*n) >> 4 ^ *n as u32) % 1021, &face)
        }));
        for (k, w) in self.wood.iter().enumerate().take(if state.page.is_none() { state.trees.len() } else { 0 }) { parts.push(bark(w, &state.trees[k], k)); }
        for (i, a) in state.actors.iter().enumerate() { for d in &a.discs { parts.push(disc(d, dress.of(true, i, d.mat, d.tint), state.cam.eye)); } }
        let (mut v, mut n) = (Vec::with_capacity(parts.iter().map(|p| p.0.len()).sum()), Vec::with_capacity(parts.iter().map(|p| p.1.len()).sum()));
        for (a, b) in parts { let first = v.len() as u32; v.extend(a); n.extend(b.into_iter().map(|i| i + first)); }
        self.bodies.2 = n.len() as u32;
        self.bodies.0.set(self.gpu, &v);
        self.bodies.1.set(self.gpu, &n);
        self.blades.1 = blades.len() as u32;
        self.blades.0.set(self.gpu, blades);
    }

    pub fn sky(&self, pass: &mut RenderPass) { pass.set_pipeline(&self.sky); pass.set_bind_group(0, &self.bind, &[]); pass.draw(0..3, 0..1); }
    /// The ground, and what lies behind it
    pub fn ground(&self, pass: &mut RenderPass, state: &State) {
        pass.set_bind_group(0, &self.bind, &[]);
        let land = state.page.is_none() && self.stage.plain().is_none();
        if let Some(b) = self.still.2.get().filter(|_| land && self.still.3 > 0) { pass.set_pipeline(&self.body); pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..self.still.3, 0..1); }
        if let Some(b) = self.still.0.get() { pass.set_pipeline(&self.ground); pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..self.still.1, 0..1); }
    }
    pub fn bodies(&self, pass: &mut RenderPass) {
        pass.set_bind_group(0, &self.bind, &[]);
        if let (Some(v), Some(i), true) = (self.bodies.0.get(), self.bodies.1.get(), self.bodies.2 > 0) { pass.set_pipeline(&self.body); pass.set_vertex_buffer(0, v.slice(..)); pass.set_index_buffer(i.slice(..), IndexFormat::Uint32); pass.draw_indexed(0..self.bodies.2, 0, 0..1); }
        if let Some(b) = self.blades.0.get().filter(|_| self.blades.1 > 0) { pass.set_pipeline(&self.leaf); pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..6, 0..self.blades.1); }
    }
}

/// Where the block has to be cleared so that a face can be read. Features that are light themselves stand in the black as they are.
fn cleared(a: &Actor) -> Vec<(V3, f64)> {
    let dark = |m: &Mark| matches!(m.role, Role::Lid | Role::Light | Role::Glint) || lightness(m.color) < 45.0;
    a.eyes.iter().filter(|e| marks(e).iter().all(dark)).map(|e| (e.c, e.r)).chain(a.mouths.iter().filter(|m| mouth_marks(m).first().is_some_and(dark)).map(|m| (m.c, 0.8 * m.r))).collect()
}
/// Eyes and mouths are cut from their marks, so their patches stay out
pub fn in_face(a: &Actor, patch: usize) -> bool { a.eyes.iter().any(|e| e.patches.contains(&patch)) || a.mouths.iter().any(|m| m.patches.contains(&patch)) }
fn way(p: &Patch) -> Way { match p.mat { Mat::Spot | Mat::Lining => Way::Ink, Mat::Sucker | Mat::Band => Way::Bare, Mat::Light => Way::Around, m if BUILT.contains(&m) => Way::Hard, _ => Way::Around } }
fn short(v: V3, w: f64) -> [i16; 4] { [v[0], v[1], v[2], w].map(|x| (clamp(x, -1.0, 1.0) * 32767.0) as i16) }

/// A patch as triangles that know which way their rows run
fn grid(p: &Patch, ruler: &Ruler, tone: Tone, way: Way, seed: u32, face: &[(V3, f64)]) -> (Vec<Vert>, Vec<u32>) {
    let (nu, nv) = (p.nu, p.nv);
    if nu < 2 || nv < 2 || p.p.len() < nu * nv || p.n.len() < nu * nv { return Default::default(); }
    let wrap = len(sub(p.p[nv / 2 * nu], p.p[nv / 2 * nu + nu - 1])) < 1e-6;
    let along = |i: usize, j: usize| { let (l, r) = if wrap { (if i == 0 { nu - 2 } else { i - 1 }, if i == nu - 1 { 1 } else { i + 1 }) } else { (i.saturating_sub(1), (i + 1).min(nu - 1)) }; sub(p.p[j * nu + r], p.p[j * nu + l]) };
    let girth = ruler.at(1.0, 0.5)[0].max(1e-3);
    let v = (0..nv * nu).map(|k| {
        let (i, j) = (k % nu, k / nu);
        let mut t = along(i, j);
        if len(t) < 1e-7 { t = along(i, if j * 2 < nv { j + 1 } else { j - 1 }); }
        let s = sub(p.p[(j + 1).min(nv - 1) * nu + i], p.p[j.saturating_sub(1) * nu + i]);
        // Around a face the block is cleared, or nobody could read it
        let lift = face.iter().map(|(c, r)| 1.0 - smooth(1.25 * r, 2.3 * r, len(sub(p.p[k], *c)))).fold(if p.mat == Mat::Light { p.glow } else { 0.0 }, f64::max);
        Vert { p: p.p[k].map(|x| x as f32), n: short(p.n[k], lift), t: short(norm(t), 0.0), s: short(norm(s), 0.0), at: ruler.at(i as f64 / (nu - 1) as f64, j as f64 / (nv - 1) as f64).map(|x| x as f32), ink: tone.dye.map(|x| x as f32), more: [way as u8 as f32, seed as f32, girth as f32, tone.dark as f32] }
    }).collect();
    (v, (0..nv - 1).flat_map(|j| (0..nu - 1).flat_map(move |i| { let (a, c) = ((j * nu + i) as u32, ((j + 1) * nu + i) as u32); [a, a + 1, c + 1, a, c + 1, c] })).collect())
}
/// A small flat disc. Seen from the side it would only be a sliver, so it shrinks away first.
fn disc(d: &Disc, tone: Tone, eye: V3) -> (Vec<Vert>, Vec<u32>) {
    const N: u32 = 12;
    let r = d.r * smooth(0.1, 0.4, dot(d.n, norm(sub(eye, d.p))));
    if r < 1e-5 { return Default::default(); }
    let a = norm(cross(d.n, [0.3, 1.0, 0.2]));
    let b = cross(a, d.n);
    let at = |x: f64, y: f64| Vert { p: add(mad(d.p, d.n, 0.1 * r), add(mul(a, x * r), mul(b, y * r))).map(|x| x as f32), n: short(d.n, 0.0), t: short(a, 0.0), s: short(b, 0.0), ink: tone.dye.map(|x| x as f32), more: [Way::Bare as u8 as f32, 0.0, 1.0, 0.0], ..Vert::default() };
    (std::iter::once(at(0.0, 0.0)).chain((0..N).map(|k| { let (s, c) = (k as f64 / N as f64 * TAU).sin_cos(); at(c, s) })).collect(), (0..N).flat_map(|k| [0, k + 1, (k + 1) % N + 1]).collect())
}
/// Wood. Cuts run along it, so its rows are upright lines. Birch bark is paper with short black bars across.
fn bark(w: &Wood, pose: &TreePose, nth: usize) -> (Vec<Vert>, Vec<u32>) {
    let t = w.tree;
    if pose.nodes.len() != t.pos.len() { return Default::default(); }
    let mut a = vec![0.0f32; w.floats()];
    w.write(&pose.nodes, 0, &mut a);
    let way = if t.species == Species::Birch { Way::Birch } else { Way::Bark };
    let point = |q: &[f32]| [q[0] as f64, q[1] as f64, q[2] as f64];
    let mut v: Vec<Vert> = Vec::with_capacity(a.len() / STRIDE);
    let mut rest = &a[..];
    // Every joint of the wood is a ring of flat pieces, two triangles each
    while rest.len() >= 6 * STRIDE {
        let sides = (1.0 / (rest[STRIDE + 7] - rest[7]).max(0.01)).round() as usize;
        let (ring, after) = rest.split_at((sides * 6 * STRIDE).min(rest.len()));
        rest = after;
        // Its lower and its upper edge. Both are shared with the joint next to it, so whatever comes from them alone never jumps.
        let edge = [0, 5].map(|k| ring.chunks_exact(6 * STRIDE).map(|q| point(&q[k * STRIDE..])).collect::<Vec<V3>>());
        let girth = [0, 1].map(|e: usize| (0..sides).map(|k| len(sub(edge[e][k], edge[e][(k + 1) % sides]))).sum::<f64>());
        for (i, quad) in ring.chunks_exact(6 * STRIDE).enumerate() { for (k, q) in quad.chunks_exact(STRIDE).enumerate() {
            let (e, i) = (usize::from([2, 4, 5].contains(&k)), i + usize::from([1, 2, 4].contains(&k)));
            let around = norm(sub(edge[e][(i + 1) % sides], edge[e][(i + sides - 1) % sides]));
            v.push(Vert { p: [q[0], q[1], q[2]], n: short([q[3] as f64, q[4] as f64, q[5] as f64], girth[e] / knife::WOOD), s: short(around, 0.0), at: [q[7], q[8]], ink: [0.0, 0.0, 0.0, 1.0], more: [way as u8 as f32, 200.0 + 31.0 * nth as f32, 1.0, 0.45], ..Vert::default() });
        } }
    }
    let i = (0..v.len() as u32).collect();
    (v, i)
}

/// The ground we stand on, and level land or water from there to the horizon
fn floor(stage: &dyn Stage) -> Vec<[[f32; 3]; 2]> {
    let h = stage.hill();
    let f = |v: V3| v.map(|x| x as f32);
    let mut out: Vec<_> = (0..h.nv - 1).flat_map(|j| (0..h.nu - 1).flat_map(move |i| { let (a, c) = (j * h.nu + i, (j + 1) * h.nu + i); [a, a + 1, c + 1, a, c + 1, c] })).map(|k| [f(h.p[k]), f(h.n[k])]).collect();
    if stage.film().place.page.is_none() && stage.plain().is_none() {
        // A little lower than the ground it carries on, so that the two never fight
        let y = stage.level() - 0.12;
        let q = |i: usize, j: usize| { let c = |k: usize| { let u = k as f64 / 24.0 * 2.0 - 1.0; u.signum() * u.abs().powi(4) * 3600.0 }; [f([c(i), y, c(j)]), [0.0, 1.0, 0.0]] };
        for j in 0..24 { for i in 0..24 { out.extend([q(i, j), q(i + 1, j), q(i + 1, j + 1), q(i, j), q(i + 1, j + 1), q(i, j + 1)]); } }
    }
    out
}
/// Far land hangs from its ridge like a curtain. Its meters are angles, because nobody will ever come closer.
fn lands(stage: &dyn Stage) -> Vec<Vert> {
    let mut out = Vec::new();
    for h in stage.headlands() {
        let low = h.ridge.iter().map(|p| p[1]).fold(f64::MAX, f64::min) - 1.0;
        let at = |i: usize, foot: bool| {
            let p = h.ridge[i];
            let deep = (p[1] - low) / h.dist;
            Vert { p: [p[0], if foot { low } else { p[1] }, p[2]].map(|x| x as f32), n: short(norm([-p[0], 0.0, -p[2]]), 0.0), at: [p[0].atan2(-p[2]) as f32, if foot { deep } else { 0.0 } as f32], ink: [1.0, 0.0, 0.0, 1.0], more: [Way::Land as u8 as f32, 5.0 * h.index as f32, 1.0, 0.0], ..Vert::default() }
        };
        for i in 1..h.ridge.len() { out.extend([at(i - 1, false), at(i, false), at(i, true), at(i - 1, false), at(i, true), at(i - 1, true)]); }
    }
    out
}
