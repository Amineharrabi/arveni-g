//! What is true about every pixel, before anybody draws: which way the surface faces, whose it is, where on it we are, and whether the light gets there.
//! Nothing in here has a color. Looks read it to decide where a mark goes, how heavy it is, and what hides it.
use crate::{tools::{reads, Canvas, Shape, Step, Store}, view::{View, P}, wgsl};
use bytemuck::{Pod, Zeroable};
use g_core::*;
use g_render::{gpu::*, solid::{self, LightRig, ShadowMap, Wood}};
use rayon::prelude::*;
use wgpu::*;

/// Whose something is. In textures and strokes it is one number, together with the patch: [`Who::code`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Nobody, Ground,
    /// One of `Stage::headlands`
    Land(usize),
    /// One of `State::trees`. Patch 0 is its wood, patch n + 1 is its lobe n, or patch 1 all its leaves.
    Tree(usize),
    /// Leaves in the air
    Loose,
    /// One of `State::actors` and one of `State::props`, with the number of the patch. A small disc counts as the patch it sits on.
    Actor(usize), Prop(usize),
}
impl Who {
    pub fn code(self, patch: usize) -> u32 {
        let (kind, i) = match self { Who::Nobody => (0, 0), Who::Ground => (1, 0), Who::Land(i) => (2, i), Who::Tree(i) => (3, i), Who::Loose => (4, 0), Who::Actor(i) => (5, i), Who::Prop(i) => (6, i) };
        kind << 28 | (i as u32 & 4095) << 16 | patch.min(65535) as u32
    }
    pub fn read(code: u32) -> (Who, usize) {
        let i = (code >> 16 & 4095) as usize;
        (match code >> 28 { 1 => Who::Ground, 2 => Who::Land(i), 3 => Who::Tree(i), 4 => Who::Loose, 5 => Who::Actor(i), 6 => Who::Prop(i), _ => Who::Nobody }, (code & 65535) as usize)
    }
}

/// How far along and across its rows every point of a patch lies, in meters. Measured when the shot begins and kept, so marks stay where they are when a limb stretches.
#[derive(Clone, Debug, Default)]
pub struct Ruler { x: Vec<f32>, y: Vec<f32> }
impl Ruler {
    pub fn of(p: &Patch) -> Ruler {
        if p.nu < 2 || p.nv < 2 || p.p.len() < p.nu * p.nv { return Ruler::default(); }
        let gap = |a: usize, b: usize| len(sub(p.p[a], p.p[b])) as f32;
        let sum = |steps: Vec<f32>| { let mut s = 0.0; std::iter::once(0.0).chain(steps.into_iter().map(move |d| { s += d; s })).collect() };
        let row = |j: usize| -> Vec<f32> { (1..p.nu).map(|i| gap(j * p.nu + i, j * p.nu + i - 1)).collect() };
        let longest = (0..p.nv).map(row).max_by(|a, b| a.iter().sum::<f32>().total_cmp(&b.iter().sum())).unwrap_or_default();
        Ruler { x: sum(longest), y: sum((1..p.nv).map(|j| (0..p.nu).map(|i| gap(j * p.nu + i, (j - 1) * p.nu + i)).sum::<f32>() / p.nu as f32).collect()) }
    }
    /// Only the way from top to bottom. The rows of a ball get so narrow at both ends that marks along them would turn into dots.
    pub(crate) fn ball(p: &Patch) -> Ruler { Ruler { x: vec![], ..Ruler::of(p) } }
    fn fits(&self, p: &Patch) -> bool { self.x.len() == p.nu && self.y.len() == p.nv }
    /// Meters at a place given as `Patch::sample` takes it
    pub fn at(&self, u: f64, v: f64) -> [f64; 2] {
        let read = |a: &[f32], u: f64| { let x = clamp01(u) * a.len().saturating_sub(1) as f64; let i = x as usize; match (a.get(i), a.get((i + 1).min(a.len().saturating_sub(1)))) { (Some(a), Some(b)) => mix(*a as f64, *b as f64, x.fract()), _ => 0.0 } };
        [read(&self.x, u), read(&self.y, v)]
    }
}

/// What stands for the leaves of a tree
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crown { /** thousands of small ones, with gaps between them */ Leaves, /** one ball for each lobe, a calm shape to draw on and to hide things behind */ Lobes, Bare }

/// What goes into the facts
#[derive(Clone, Copy)]
pub struct Show<'s> {
    pub crown: Crown, pub loose: bool,
    /// Small flat things such as suckers and buttons. They roughen the edge of a thin limb.
    pub discs: bool,
    /// How many branches of each tree the tracer follows, the trunk first and then the heaviest ones. The facts always show all of its wood.
    pub limbs: usize,
    /// Without it everything counts as lit, and that is quicker
    pub shadow: bool,
    /// Says no to patches that the look draws in another way, such as parts of an eye
    pub keep: &'s (dyn Fn(Who, &Patch) -> bool + Sync),
}
impl Default for Show<'_> { fn default() -> Self { Show { crown: Crown::Leaves, loose: true, discs: true, limbs: 0, shadow: true, keep: &|_, _| true } } }

/// The start of every shader: see `Frame` in [`crate::wgsl::FRAME`]
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Frame { vp: [f32; 16], light: [f32; 16], under: [f32; 16], eye: [f32; 4], ahead: [f32; 4], right: [f32; 4], up: [f32; 4], key: [f32; 4], sun: [f32; 4], size: [f32; 4], px: [f32; 4], page: [f32; 4], real: [f32; 4] }

/// Position first, because the shadow map only reads that. Then normal, direction of the row, place in meters, whose it is, material code.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Vert { p: [f32; 3], n: [i16; 4], t: [i16; 4], at: [f32; 2], who: u32, code: u32 }
const VERT: VertexBufferLayout<'static> = VertexBufferLayout { array_stride: std::mem::size_of::<Vert>() as u64, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![0 => Float32x3, 1 => Snorm16x4, 2 => Snorm16x4, 3 => Float32x2, 4 => Uint32, 5 => Uint32] };

/// On pages and in plain places: how far a shadow reaches from what throws it, in meters along the light, and how many pixels wide the map for it is
const CLOSE: f64 = 0.6;
const UNDER: u32 = 2048;

const DRAW: &str = "
@group(1) @binding(0) var shadowMap: texture_depth_2d;
@group(1) @binding(1) var shadowSampler: sampler_comparison;
@group(1) @binding(2) var underMap: texture_depth_2d;
@vertex fn underVs(@location(0) p: vec3f) -> @builtin(position) vec4f { return F.under * vec4f(p, 1.0); }
struct V { @builtin(position) pos: vec4f, @location(0) p: vec3f, @location(1) n: vec3f, @location(2) t: vec3f, @location(3) at: vec2f, @location(4) @interpolate(flat) who: vec2u };
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) t: vec4f, @location(3) at: vec2f, @location(4) who: u32, @location(5) code: u32) -> V { return V(onPicture(p), p, n.xyz, t.xyz, at, vec2u(who, code)); }
// Trees and leaves in the air come as plain meshes. The number of the instance says whose they are.
@vertex fn meshVs(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) c: vec3f, @location(3) code: f32, @builtin(instance_index) who: u32) -> V { return V(onPicture(p), p, n, vec3f(0.0), c.yz, vec2u(who, u32(code + 0.5))); }
struct O { @location(0) form: vec4f, @location(1) place: vec4f, @location(2) who: vec2u };
// 1 in the light, 0 in shadow, and only a hair in between
fn lit(p: vec3f, n: vec3f, kind: u32) -> f32 {
  if (kind == LAND) { return 1.0; }
  let ground = kind == GROUND; let toSun = dot(n, F.sun.xyz); if (toSun <= 0.0) { return 0.0; }
  let close = ground && F.page.w > 0.5; let q = select(F.light * vec4f(p + n * 0.03, 1.0), F.under * vec4f(p, 1.0), close); let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
  if (max(abs(q.x), abs(q.y)) >= 1.0 || q.z <= 0.0 || q.z >= 1.0) { return 1.0; }
  if (close) {
    // Where there is no ground, a shadow stays close to the body that throws it: only what hangs less than CLOSE meters above counts
    let at = uv * vec2f(textureDimensions(underMap)) - 0.5; let f = fract(at); let deep = 1.0 / length(vec3f(F.under[0].z, F.under[1].z, F.under[2].z)); var s = 0.0;
    for (var i = 0; i < 4; i++) {
      let c = vec2i(i & 1, i >> 1); let z = textureLoad(underMap, vec2i(floor(at)) + c, 0); let w = mix(1.0 - f, f, vec2f(c));
      s += w.x * w.y * f32(z > 0.0 && (q.z - z) * deep < CLOSE);
    }
    return 1.0 - smoothstep(0.25, 0.75, s);
  }
  let slope = F.px.z * sqrt(max(1.0 - toSun * toSun, 0.0)) / max(toSun, 0.12); let z = q.z - (0.01 + 1.5 * slope) / F.px.w;
  var s = 0.0;
  for (var i = 0; i < 4; i++) { s += textureSampleCompareLevel(shadowMap, shadowSampler, uv + (vec2f(f32(i & 1), f32(i >> 1)) - 0.5) / vec2f(textureDimensions(shadowMap)), z); }
  return smoothstep(0.25, 0.75, s * 0.25);
}
@fragment fn fs(i: V) -> O {
  let v = normalize(F.eye.xyz - i.p); let n0 = normalize(i.n); let n = select(-n0, n0, dot(n0, v) > -0.15);
  // Where the row runs on the picture: from its own direction, or else from how the place changes from pixel to pixel
  let dx = dpdx(i.at); let dy = dpdy(i.at); var way = vec2f(dy.y, -dx.y); way *= select(1.0, -1.0, dot(way, vec2f(dx.x, dy.x)) < 0.0);
  if (dot(i.t, i.t) > 0.01) { let a = onPicture(i.p); let b = F.vp * vec4f(i.t, 0.0); way = (b.xy * a.w - a.xy * b.w) * vec2f(F.size.x, -F.size.y); }
  return O(vec4f(n, dot(n, F.key.xyz)), vec4f(i.at, atan2(way.y, way.x + 1e-12), lit(i.p, n, kindOf(i.who))), i.who);
}";

/// The nearest pixel of each block of four, for the processor
const SMALL: &str = "
@fragment fn fs(i: Full) -> @location(0) vec2u { let p = floor(i.pos.xy) * 2.0; return vec2u(whoAt(p).x, bitcast<u32>(farAt(p))); }";

/// The facts of one moment, as textures for the card and at half size for the processor
pub struct Facts<'a> {
    pub gpu: &'a Gpu, pub stage: &'a dyn Stage,
    /// Rgba16Float: normal, and how much of the key light it gets, -1 to 1
    pub form: Tex,
    /// Rgba16Float: meters along the row and across the rows, direction of the row on the picture (radians, clockwise from the right), and 1 in the light or 0 in shadow.
    /// On the ground the meters are x and z of the world. On a page and in a plain place the ground is still in here, but only to catch shadows: draw it where it has some, and nothing of it elsewhere.
    pub place: Tex,
    /// Rg32Uint: [`Who::code`], and material + 32 * tint. All zero is the sky.
    pub who: Tex,
    pub depth: Tex,
    /// Where things land on the picture, for the moment that was drawn last
    pub view: View,
    pub(crate) layout: BindGroupLayout, pub(crate) bind: BindGroup,
    /// Toward what throws the shadows
    sun: V3,
    frame: Buffer, rig: LightRig, shadow: ShadowMap, wood: Vec<Wood<'a>>, small: Canvas, shrink: Option<Step>, pub(crate) map: Option<Map>,
    shadows: BindGroup, inner: BindGroup, pipe: RenderPipeline, mesh_pipe: RenderPipeline, cast: (RenderPipeline, BindGroup),
    /// Seen from the light but from below: what is nearest to the ground wins. Only for pages and plain places.
    under: Option<(Tex, [RenderPipeline; 2])>,
    /// The hill for the shadow map, then hill and headlands with their numbers of points
    hill: (Buffer, u32), still: (Buffer, Buffer, [u32; 2]), body: (Store, Store), mesh: Mesh, trees: Store,
    rulers: Option<(usize, Vec<Vec<Ruler>>, Vec<Vec<Ruler>>)>,
}

impl<'a> Facts<'a> {
    pub fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Facts<'a>> {
        let (w, h, plain, float) = (gpu.width, gpu.height, TexOpts::default(), TextureFormat::Rgba16Float);
        let (form, place, who, depth) = (gpu.texture(w, h, float, TexOpts { copy: true, ..plain }), gpu.texture(w, h, float, TexOpts { copy: true, ..plain }), gpu.texture(w, h, TextureFormat::Rg32Uint, TexOpts { copy: true, ..plain }), gpu.texture(w, h, DEPTH, plain));
        let (frame, shadow, soft) = (gpu.uniform(std::mem::size_of::<Frame>() / 4), ShadowMap::new(gpu), gpu.sampler(|_| {}));
        let uniform = BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let sampler = |binding, kind| BindGroupLayoutEntry { binding, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Sampler(kind), count: None };
        let layout_of = |entries: &[BindGroupLayoutEntry]| gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries });
        let layout = layout_of(&[uniform, reads(gpu, 1, &form), reads(gpu, 2, &place), reads(gpu, 3, &who), reads(gpu, 4, &depth), sampler(5, SamplerBindingType::Filtering)]);
        let group = |layout: &BindGroupLayout, items: &[Bind]| {
            let entries: Vec<_> = items.iter().enumerate().filter_map(|(i, b)| Some(BindGroupEntry { binding: i as u32, resource: match b { Bind::Buffer(b) => b.as_entire_binding(), Bind::Tex(v) => BindingResource::TextureView(v), Bind::Sampler(s) => BindingResource::Sampler(s), Bind::Skip => return None } })).collect();
            gpu.device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries: &entries })
        };
        let bind = group(&layout, &[Bind::Buffer(&frame), Bind::Tex(&form.view), Bind::Tex(&place.view), Bind::Tex(&who.view), Bind::Tex(&depth.view), Bind::Sampler(&soft)]);
        // While the facts are being drawn nobody can read them, so this pass has a smaller first group
        let (inner, dark) = (layout_of(&[uniform]), layout_of(&[reads(gpu, 0, &shadow.tex), sampler(1, SamplerBindingType::Comparison), reads(gpu, 2, &shadow.tex)]));
        let module = gpu.shader(&[&wgsl::head(), &format!("const CLOSE = {CLOSE:?};\n"), DRAW].concat());
        let both = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&inner), Some(&dark)], immediate_size: 0 });
        let targets = [float, float, TextureFormat::Rg32Uint].map(|format| Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL }));
        let make = |vs, buffer: VertexBufferLayout<'static>| gpu.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None, layout: Some(&both), vertex: VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[Some(buffer)] },
            primitive: PrimitiveState::default(), depth_stencil: Some(DepthStencilState { format: DEPTH, depth_write_enabled: Some(true), depth_compare: Some(CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), fragment: Some(FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &targets }), multiview_mask: None, cache: None,
        });
        let (pipe, mesh_pipe) = (make("vs", VERT), make("meshVs", MESH_LAYOUT));
        let bare = stage.plain().is_some() || stage.film().place.page.is_some();
        let alone = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&inner)], immediate_size: 0 });
        let below = |stride: u64| gpu.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None, layout: Some(&alone), vertex: VertexState { module: &module, entry_point: Some("underVs"), compilation_options: Default::default(), buffers: &[Some(VertexBufferLayout { array_stride: stride, attributes: &VERT.attributes[..1], ..VERT })] },
            primitive: PrimitiveState::default(), depth_stencil: Some(DepthStencilState { format: DEPTH, depth_write_enabled: Some(true), depth_compare: Some(CompareFunction::Greater), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), fragment: None, multiview_mask: None, cache: None,
        });
        let under = bare.then(|| (gpu.texture(UNDER, UNDER, DEPTH, plain), [below(VERT.array_stride), below(MESH_LAYOUT.array_stride)]));
        gpu.check()?;

        let once = |data: &[u8], usage| { let b = gpu.device.create_buffer(&BufferDescriptor { label: None, size: (data.len() as u64).next_multiple_of(16).max(16), usage: usage | BufferUsages::COPY_DST, mapped_at_creation: false }); gpu.queue.write_buffer(&b, 0, data); b };
        // Low sun grazes the hill, and its own coarse shape would throw jagged shadows on it. So what throws them lies a bit deeper.
        let mut floor = Mesh::default();
        floor.patch(&Patch { p: stage.hill().p.iter().map(|p| [p[0], p[1] - 0.25, p[2]]).collect(), ..stage.hill().clone() });
        let hill = (once(bytemuck::cast_slice(&floor.a), BufferUsages::VERTEX), floor.count());
        let (mut v, mut i) = grid(stage.hill(), Who::Ground.code(0), None);
        for (v, p) in v.iter_mut().zip(&stage.hill().p) { v.at = [p[0] as f32, p[2] as f32]; }
        let ground = i.len() as u32;
        for (k, land) in stage.headlands().iter().enumerate() { if let Some(p) = curtain(land) { join((&mut v, &mut i), grid(&p, Who::Land(k).code(0), None)); } }
        let still = (once(bytemuck::cast_slice(&v), BufferUsages::VERTEX), once(bytemuck::cast_slice(&i), BufferUsages::INDEX), [ground, i.len() as u32]);
        let sun = stage.shadows();
        let below = under.as_ref().map_or(&shadow.tex.view, |u| &u.0.view);
        let mut facts = Facts {
            inner: group(&inner, &[Bind::Buffer(&frame)]), shadows: group(&dark, &[Bind::Tex(&shadow.tex.view), Bind::Sampler(&shadow.compare), Bind::Tex(below)]), cast: shadow.caster(gpu, VERT.array_stride),
            rig: LightRig::new(sun), sun, under, wood: stage.trees().iter().map(Wood::new).collect(), small: Canvas::new(gpu, w.div_ceil(2), h.div_ceil(2), TextureFormat::Rg32Uint, 1), shrink: None, map: None,
            view: View::new(stage.cams(0).first().copied().unwrap_or_else(|| stage.at(0.0).cam), w as f64, h as f64),
            body: (Store::new(BufferUsages::VERTEX), Store::new(BufferUsages::INDEX)), mesh: Mesh::default(), trees: Store::new(BufferUsages::VERTEX), rulers: None,
            gpu, stage, form, place, who, depth, layout, bind, frame, shadow, pipe, mesh_pipe, hill, still,
        };
        facts.shrink = Some(facts.step(Shape::Full, SMALL, &facts.small, None, &[]));
        gpu.check()?;
        Ok(facts)
    }

    /// Meters on the surface of a patch in this shot. Give it to the tracer, and its lines know where they are.
    pub fn ruler(&mut self, shot: usize, who: Who, patch: usize) -> Ruler {
        self.measure(shot);
        let Some((_, actors, props)) = &self.rulers else { return Ruler::default() };
        match who { Who::Actor(i) => actors.get(i), Who::Prop(i) => props.get(i), _ => None }.and_then(|r| r.get(patch)).cloned().unwrap_or_default()
    }
    fn measure(&mut self, shot: usize) {
        if self.rulers.as_ref().is_some_and(|r| r.0 == shot) { return; }
        let s = self.stage.at(self.stage.film().shots.get(shot).map_or(0.0, |s| s.start));
        self.rulers = Some((shot, s.actors.par_iter().map(|a| a.patches.iter().map(Ruler::of).collect()).collect(), s.props.par_iter().map(|h| h.patches.iter().map(Ruler::of).collect()).collect()));
    }

    /// Tell the shaders about this moment. [`Facts::draw`] does it too, so only looks that draw no facts need this.
    pub fn aim(&mut self, state: &State, pose: u32) { self.aim_at(state, pose, [0.0; 16]); }
    fn aim_at(&mut self, state: &State, pose: u32, under: M4) {
        let (gpu, stage, cam, sky) = (self.gpu, self.stage, &state.cam, self.stage.sky());
        let light = self.rig.frame(stage, state);
        self.shadow.aim(gpu, &light);
        self.view = View::new(*cam, gpu.width as f64, gpu.height as f64);
        let f = |v: V3, w: f64| [v[0] as f32, v[1] as f32, v[2] as f32, w as f32];
        let m = |m: &M4| m.map(|x| x as f32);
        let gray = |c: V3| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
        let (page, real, kind) = match (&state.page, stage.plain()) { (Some(p), _) => (p.color, p.real, 2.0), (None, Some(c)) => (c, c, 1.0), _ => ([0.0; 3], [0.0; 3], 0.0) };
        let frame = Frame {
            vp: m(&cam.vp), light: m(&light.m), under: m(&under), eye: f(cam.eye, state.t), ahead: f(cam.f, cam.s), right: f(cam.r, cam.aspect), up: f(cam.u, pose as f64), key: f(sky.key, state.shot as f64), sun: f(self.sun, (sky.time == arveni::model::Time::Night) as u8 as f64),
            size: [gpu.width as f32, gpu.height as f32, 1.0 / gpu.width as f32, 1.0 / gpu.height as f32], px: [self.view.k as f32, self.view.foc as f32, light.texel as f32, light.deep as f32], page: f(page, kind), real: f(real, gray(real)),
        };
        gpu.write(&self.frame, bytemuck::cast_slice(std::slice::from_ref(&frame)));
        self.map = None;
    }

    /// Draw the facts of one moment. They are ready for every pass that is submitted after this.
    pub fn draw(&mut self, state: &State, pose: u32, show: &Show) -> Res<()> {
        for (w, p) in self.wood.iter().zip(&state.trees) { if p.nodes.len() != w.tree.pos.len() { return Err(format!("a tree has {} joints but its pose has {}", w.tree.pos.len(), p.nodes.len())); } }
        self.measure(state.shot);
        let land = state.page.is_none() && self.stage.plain().is_none();
        let ranges = self.plants(state, show);
        let (v, i) = self.bodies(state, show);
        // Leaves are too high up to count, and there are too many of them to ask
        let trunks: Vec<_> = ranges.iter().filter(|r| matches!(Who::read(r.1), (Who::Tree(_), 0))).map(|r| r.0.clone()).collect();
        let close = if self.under.is_some() && show.shadow { self.close(&state.cam, &v, &trunks) } else { None };
        self.aim_at(state, pose, close.unwrap_or_default());
        let gpu = self.gpu;
        let trees = self.trees.set(gpu, &self.mesh.a);
        let body = self.body.0.set(gpu, &v).zip(self.body.1.set(gpu, &i));
        let mut enc = gpu.encoder();
        {
            let mut pass = self.shadow.begin(&mut enc);
            if show.shadow {
                pass.set_vertex_buffer(0, self.hill.0.slice(..));
                pass.draw(0..self.hill.1, 0..1);
                if let Some(b) = trees { pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..self.mesh.count(), 0..1); }
                if let Some((v, n)) = body { pass.set_pipeline(&self.cast.0); pass.set_bind_group(0, &self.cast.1, &[]); pass.set_vertex_buffer(0, v.slice(..)); pass.set_index_buffer(n.slice(..), IndexFormat::Uint32); pass.draw_indexed(0..i.len() as u32, 0, 0..1); }
            }
        }
        if let Some((tex, pipes)) = &self.under {
            let ops = Some(Operations { load: LoadOp::Clear(0.0), store: StoreOp::Store });
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { depth_stencil_attachment: Some(RenderPassDepthStencilAttachment { view: &tex.view, depth_ops: ops, stencil_ops: None }), ..Default::default() });
            pass.set_bind_group(0, &self.inner, &[]);
            if let Some((v, n)) = body.filter(|_| close.is_some()) { pass.set_pipeline(&pipes[0]); pass.set_vertex_buffer(0, v.slice(..)); pass.set_index_buffer(n.slice(..), IndexFormat::Uint32); pass.draw_indexed(0..i.len() as u32, 0, 0..1); }
            if let Some(b) = trees.filter(|_| close.is_some()) { pass.set_pipeline(&pipes[1]); pass.set_vertex_buffer(0, b.slice(..)); for r in trunks { pass.draw(r, 0..1); } }
        }
        {
            let targets = [&self.form, &self.place, &self.who].map(|t| solid::cleared(&t.view, None, Color::TRANSPARENT));
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &targets, depth_stencil_attachment: Some(solid::depth_clear(&self.depth.view, StoreOp::Store)), ..Default::default() });
            pass.set_bind_group(0, &self.inner, &[]);
            pass.set_bind_group(1, &self.shadows, &[]);
            pass.set_pipeline(&self.pipe);
            if let Some((v, n)) = body { pass.set_vertex_buffer(0, v.slice(..)); pass.set_index_buffer(n.slice(..), IndexFormat::Uint32); pass.draw_indexed(0..i.len() as u32, 0, 0..1); }
            let (v, n, [ground, all]) = &self.still;
            pass.set_vertex_buffer(0, v.slice(..));
            pass.set_index_buffer(n.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..if land { *all } else { *ground }, 0, 0..1);
            if let Some(b) = trees { pass.set_pipeline(&self.mesh_pipe); pass.set_vertex_buffer(0, b.slice(..)); for (range, who) in ranges { pass.draw(range, who..who + 1); } }
        }
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }

    /// How the light sees everything that is close enough to the ground to throw a shadow into the picture. `None` if nothing is.
    /// It is fitted around that alone: the map for the whole landscape has pixels as wide as a finger. Its size changes in steps and it moves in whole pixels, so edges stay where they are.
    fn close(&self, cam: &Cam, v: &[Vert], trunks: &[std::ops::Range<u32>]) -> Option<M4> {
        // Straight down has no sideways
        let way = if self.sun[1] > 0.998 { norm([0.05, -1.0, -0.03]) } else { mul(self.sun, -1.0) };
        let axes = { let r = norm(cross(way, [0.0, 1.0, 0.0])); [r, cross(r, way), way] };
        let none = [[f64::MAX, f64::MIN]; 3];
        let hold = |b: [[f64; 2]; 3], p: [f32; 3]| {
            let p = p.map(|x| x as f64);
            let [x, y, z] = [cam.r, cam.u, cam.f].map(|a| dot(sub(p, cam.eye), a));
            let wide = z.max(0.0) / cam.s + 2.0 * CLOSE;
            if z < -CLOSE || x.abs() > wide * cam.aspect.max(1.0) || y.abs() > wide || p[1] - self.stage.height(p[0], p[2]) > CLOSE * way[1].abs() + 0.05 { return b; }
            [0, 1, 2].map(|k| { let x = dot(p, axes[k]); [b[k][0].min(x), b[k][1].max(x)] })
        };
        let both = |a: [[f64; 2]; 3], b: [[f64; 2]; 3]| [0, 1, 2].map(|k| [a[k][0].min(b[k][0]), a[k][1].max(b[k][1])]);
        let bodies = v.par_iter().fold(|| none, |b, v| hold(b, v.p)).reduce(|| none, both);
        let wood = |r: &std::ops::Range<u32>| self.mesh.a[r.start as usize * STRIDE..r.end as usize * STRIDE].par_chunks_exact(STRIDE).fold(|| none, |b, v| hold(b, [v[0], v[1], v[2]])).reduce(|| none, both);
        let b = trunks.iter().map(wood).fold(bodies, both);
        if b[0][0] > b[0][1] { return None; }
        let need = 0.55 * (b[0][1] - b[0][0]).max(b[1][1] - b[1][0]);
        let half = 1.25f64.powf((need.max(0.2).ln() / 1.25f64.ln()).ceil());
        let texel = 2.0 * half / UNDER as f64;
        let [x, y] = [0, 1].map(|k| (0.5 * (b[k][0] + b[k][1]) / texel).round() * texel);
        // The ground beyond them has to fit too
        let (from, to) = (b[2][0] - 0.1, b[2][1] + CLOSE + 0.2);
        Some(ortho(add(add(mul(axes[0], x), mul(axes[1], y)), mul(way, 0.5 * (from + to))), way, half, to - from))
    }
    /// Wood and leaves as triangles, and whose they are
    fn plants(&mut self, state: &State, show: &Show) -> Vec<(std::ops::Range<u32>, u32)> {
        let (stage, a) = (self.stage, &mut self.mesh.a);
        let trees = if state.page.is_none() { state.trees.len().min(self.wood.len()) } else { 0 };
        let leafy = |t: &Tree| if show.crown == Crown::Leaves { solid::foliage_floats(t) } else { 0 };
        a.resize(self.wood[..trees].iter().map(|w| w.floats() + leafy(w.tree)).sum(), 0.0);
        let (mut rest, mut out, mut from) = (&mut a[..], Vec::new(), 0);
        for (k, (w, pose)) in self.wood.iter().zip(&state.trees).take(trees).enumerate() {
            let tint = g_render::shade::tree_tint(stage, w.tree.species);
            let (bark, after) = std::mem::take(&mut rest).split_at_mut(w.floats());
            let (leaves, after) = after.split_at_mut(leafy(w.tree));
            w.write(&pose.nodes, tint, bark);
            if !leaves.is_empty() { solid::foliage(w.tree, pose, stage.wind_dir(), tint, leaves); }
            for (part, len) in [(0, bark.len()), (1, leaves.len())] { let n = (len / STRIDE) as u32; out.push((from..from + n, Who::Tree(k).code(part))); from += n; }
            rest = after;
        }
        if show.loose && state.page.is_none() { solid::loose(&state.loose, 0, &mut self.mesh); out.push((from..self.mesh.count(), Who::Loose.code(0))); }
        out
    }
    /// Every patch that `show` lets in, with whose it is and its meters
    pub(crate) fn patches<'s>(&'s self, state: &'s State, show: &'s Show) -> impl Iterator<Item = (u32, &'s Patch, Option<&'s Ruler>)> {
        let rulers = self.rulers.as_ref();
        let actors = state.actors.iter().enumerate().map(move |(i, a)| (Who::Actor(i), &a.patches, rulers.and_then(|r| r.1.get(i))));
        let props = state.props.iter().enumerate().map(move |(i, h)| (Who::Prop(i), &h.patches, rulers.and_then(|r| r.2.get(i))));
        actors.chain(props).flat_map(move |(who, patches, rulers)| patches.iter().enumerate().filter(move |(_, p)| (show.keep)(who, p)).map(move |(n, p)| (who.code(n), p, rulers.and_then(|r| r.get(n)))))
    }
    /// Actors, props and round crowns
    fn bodies(&self, state: &State, show: &Show) -> (Vec<Vert>, Vec<u32>) {
        let crowns = crowns(state, show);
        let all: Vec<_> = self.patches(state, show).chain(crowns.iter().map(|(w, p)| (*w, p, None))).collect();
        let done: Vec<_> = all.par_iter().map(|(who, p, r)| grid(p, *who, *r)).collect();
        let (mut v, mut i) = (Vec::new(), Vec::new());
        for part in done { join((&mut v, &mut i), part); }
        for (k, a) in state.actors.iter().enumerate() { for d in a.discs.iter().filter(|_| show.discs) {
            let n = a.patches.iter().position(|p| p.piece == d.piece);
            join((&mut v, &mut i), disc(d, Who::Actor(k).code(n.unwrap_or(65535))));
        } }
        (v, i)
    }

    /// The trunk of a tree and its heaviest branches, as patches like those of any limb, thickest end first
    pub fn limbs(&self, state: &State, tree: usize, most: usize) -> Vec<Patch> {
        let (Some(w), Some(pose)) = (self.wood.get(tree), state.trees.get(tree)) else { return vec![] };
        let t = w.tree;
        if pose.nodes.len() != t.pos.len() || most == 0 { return vec![]; }
        let from = |i: usize| t.parent[i] as usize;
        let mut first: Vec<usize> = (0..t.pos.len()).filter(|&i| from(i) >= t.pos.len() || w.heir[from(i)] != i as u32).collect();
        first.sort_by(|a, b| t.load[*b].total_cmp(&t.load[*a]));
        first.truncate(most);
        let frames = w.frames(&pose.nodes);
        first.into_iter().enumerate().filter_map(|(k, i)| {
            // The trunk has roots and ridges that a coarse ring would cut off
            let sides = if k == 0 { 24 } else { 12 };
            let line: Vec<usize> = (from(i) < t.pos.len()).then(|| from(i)).into_iter().chain(std::iter::successors(Some(i), |i| Some(w.heir[*i] as usize).filter(|h| *h < t.pos.len()))).collect();
            if line.len() < 2 { return None; }
            // Where it leaves thicker wood it is as thick as itself, not as the wood
            let rings: Vec<_> = line.iter().map(|&k| w.ring(&frames, &pose.nodes, k, sides, (w.width[i] / w.width[k].max(1e-9)).min(1.0))).collect();
            Some(Patch { mat: Mat::Bark, tint: g_render::shade::tree_tint(self.stage, t.species), piece: Piece::Hill, nu: sides + 1, nv: line.len(), p: rings.iter().flat_map(|r| r.p.iter().copied()).collect(), n: rings.iter().flat_map(|r| r.n.iter().copied()).collect(), spine: Some((line.iter().map(|&k| pose.nodes[k]).collect(), line.iter().map(|&k| w.width[k].min(w.width[i])).collect())), glow: 0.0 })
        }).collect()
    }

    /// The same facts at half size, here on the processor. Waits for the card, once for each moment.
    pub fn map(&mut self) -> Res<&Map> {
        if self.map.is_none() {
            let mut enc = self.gpu.encoder();
            if let Some(s) = &self.shrink { s.fill(&mut self.small.begin(&mut enc, Some([0.0; 4]))); }
            self.gpu.queue.submit([enc.finish()]);
            self.map = Some(Map { w: self.small.tex.texture.width() as usize, h: self.small.tex.texture.height() as usize, a: crate::tools::read(self.gpu, &self.small.tex)? });
        }
        self.map.as_ref().ok_or_else(|| "there are no facts yet".into())
    }
}

/// Who is where and how far away, at half the size of the picture
pub struct Map { pub w: usize, pub h: usize, a: Vec<[u32; 2]> }
impl Map {
    /// [`Who::code`] and meters, at a place in pixels of the whole picture. `None` outside of it.
    pub fn at(&self, p: P) -> Option<(u32, f64)> {
        let (x, y) = (p[0] * 0.5, p[1] * 0.5);
        if !(x >= 0.0 && y >= 0.0 && x < self.w as f64 && y < self.h as f64) { return None; }
        let [who, far] = *self.a.get(y as usize * self.w + x as usize)?;
        Some((who, f32::from_bits(far) as f64))
    }
}

fn join(to: (&mut Vec<Vert>, &mut Vec<u32>), (v, i): (Vec<Vert>, Vec<u32>)) {
    let first = to.0.len() as u32;
    to.0.extend(v);
    to.1.extend(i.into_iter().map(|k| k + first));
}
fn short(v: V3) -> [i16; 4] { let q = v.map(|x| (clamp(x, -1.0, 1.0) * 32767.0) as i16); [q[0], q[1], q[2], 0] }

/// A patch as triangles
fn grid(p: &Patch, who: u32, ruler: Option<&Ruler>) -> (Vec<Vert>, Vec<u32>) {
    let (nu, nv) = (p.nu, p.nv);
    if nu < 2 || nv < 2 || p.p.len() < nu * nv || p.n.len() < nu * nv { return (vec![], vec![]); }
    let own;
    let ruler = match ruler.filter(|r| r.fits(p)) { Some(r) => r, None => { own = Ruler::of(p); &own } };
    let code = p.mat as u32 + 32 * p.tint as u32;
    let wrap = len(sub(p.p[nv / 2 * nu], p.p[nv / 2 * nu + nu - 1])) < 1e-6;
    let along = |i: usize, j: usize| -> V3 {
        let (l, r) = if wrap { (if i == 0 { nu - 2 } else { i - 1 }, if i == nu - 1 { 1 } else { i + 1 }) } else { (i.saturating_sub(1), (i + 1).min(nu - 1)) };
        sub(p.p[j * nu + r], p.p[j * nu + l])
    };
    let v = (0..nv * nu).map(|k| {
        let (i, j) = (k % nu, k / nu);
        let mut t = along(i, j);
        // A row that has shrunk to a point runs the way its neighbor does
        if len(t) < 1e-7 { t = along(i, if j * 2 < nv { j + 1 } else { j - 1 }); }
        Vert { p: p.p[k].map(|x| x as f32), n: short(p.n[k]), t: short(norm(t)), at: [ruler.x[i], ruler.y[j]], who, code }
    }).collect();
    let i = (0..nv - 1).flat_map(|j| (0..nu - 1).flat_map(move |i| { let (a, c) = ((j * nu + i) as u32, ((j + 1) * nu + i) as u32); [a, a + 1, c + 1, a, c + 1, c] })).collect();
    (v, i)
}
fn disc(d: &Disc, who: u32) -> (Vec<Vert>, Vec<u32>) {
    const N: u32 = 9;
    let a = norm(cross(d.n, [0.3, 1.0, 0.2]));
    let b = cross(a, d.n);
    let at = |x: f64, y: f64| Vert { p: add(d.p, add(mul(a, x * d.r), mul(b, y * d.r))).map(|x| x as f32), n: short(d.n), t: short(a), at: [(x * d.r) as f32, (y * d.r) as f32], who, code: d.mat as u32 + 32 * d.tint as u32 };
    let v = std::iter::once(at(0.0, 0.0)).chain((0..N).map(|k| { let (s, c) = (k as f64 / N as f64 * TAU).sin_cos(); at(c, s) })).collect();
    (v, (0..N).flat_map(|k| [0, k + 1, (k + 1) % N + 1]).collect())
}
/// Wood up to where it disappears in a crown: a branch in the first one it comes to, the trunk in its last. It may poke out on the other side, and would be a black speck in the middle of the ball.
pub(crate) fn up_to(mut limb: Patch, trunk: bool, lobes: &[Lobe]) -> Patch {
    let Some((line, rad)) = &mut limb.spine else { return limb };
    let inside = |p: V3, k: f64| lobes.iter().any(|l| len(sub(p, l.c)) < k * l.r);
    let out = |p: &V3| !inside(*p, 1.0);
    let from = if trunk { line.iter().rposition(out) } else { line.iter().position(out) }.unwrap_or(0).max(1);
    let Some(end) = (from..line.len()).find(|i| inside(line[*i], 0.9)) else { return limb };
    line.truncate(end + 1);
    rad.truncate(end + 1);
    limb.nv = end + 1;
    limb.p.truncate(limb.nu * limb.nv);
    limb.n.truncate(limb.nu * limb.nv);
    limb
}
/// Every tree's crown as one ball for each lobe, if that is what `show` wants
pub(crate) fn crowns(state: &State, show: &Show) -> Vec<(u32, Patch)> {
    if show.crown != Crown::Lobes || state.page.is_some() { return vec![]; }
    state.trees.iter().enumerate().flat_map(|(k, t)| t.lobes.iter().enumerate().map(move |(n, l)| (Who::Tree(k).code(n + 1), ball(l)))).collect()
}
fn ball(l: &Lobe) -> Patch {
    Patch::build(Mat::Leaf, Piece::Hill, 25, 13, PatchSpec { outward: Some(l.c), wrap: true }, |u, v| { let ((s, c), (sv, cv)) = ((u * TAU).sin_cos(), (v * TAU / 2.0).sin_cos()); mad(l.c, [s * sv, cv, c * sv], l.r) })
}
/// Far land, as a sheet that hangs from its ridge to where it comes out of the sea or the plain, and faces the viewer
fn curtain(l: &Headland) -> Option<Patch> {
    let n = l.ridge.len();
    if n < 2 { return None; }
    let low = l.ridge.iter().map(|p| p[1]).fold(f64::MAX, f64::min) - 0.5;
    let p = l.ridge.iter().copied().chain(l.ridge.iter().map(|p| [p[0], low, p[2]])).collect::<Vec<V3>>();
    Some(Patch { mat: Mat::Headland, tint: 0, piece: Piece::Hill, nu: n, nv: 2, n: p.iter().map(|p| norm([-p[0], 0.0, -p[2]])).collect(), p, spine: None, glow: 0.0 })
}

