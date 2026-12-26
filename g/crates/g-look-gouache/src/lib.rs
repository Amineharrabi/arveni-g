//! Gouache: the picture is built from brush strokes and nothing else.
//! Every stroke is anchored to a point on something in the world, so when a tree sways its paint sways with it
//! instead of crawling across the screen.
mod body;
mod brush;
mod color;
mod far;
mod field;
mod ground;
mod letters;
mod shader;
mod stroke;
mod tree;

use arveni::model::Time;
use bytemuck::{Pod, Zeroable};
use g_core::*;
use g_render::{gpu::*, look::*, shade::*, solid::*};
use std::collections::HashMap;
use stroke::*;
use wgpu::*;

pub const LOOK: LookInfo = LookInfo {
    name: "gouache",
    doc: "Thick paint: every pixel belongs to a brush stroke that sticks to what it paints",
    motion: Motion { stiffness: 150.0, damping: 11.0, exaggerate: 1.1, hold: 1 },
    open: |gpu, stage| Ok(Box::new(Gouache::new(gpu, stage)?)),
};

const HDR: TextureFormat = TextureFormat::Rgba16Float;
/// How thick the paint lies
const BODY: TextureFormat = TextureFormat::R16Float;
const WHO: TextureFormat = TextureFormat::R32Uint;

/// What the whole-picture shaders know. One for each body, and one for the rest.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Info { size: [f32; 2], scale: f32, px: f32, anchor: [f32; 2], who: u32, /** 1 on a flat page, whose color nothing may touch */ page: u32, /** saturation, contrast */ grade: [f32; 4] }

/// Everything that is decided once per shot
struct Plan { far: far::Far, field: field::Field, bodies: body::Bodies }
/// A body's own numbers on the card
struct Slot { info: Buffer, mass: BindGroup, detail: BindGroup }

struct Gouache<'a> {
    gpu: &'a Gpu, stage: &'a dyn Stage, world: WorldPass<'a>,
    canvas: Tex, body: Tex, who: Tex, out: Tex,
    paint: (RenderPipeline, BindGroup), wash: (RenderPipeline, BindGroup), finish: (RenderPipeline, BindGroup), mark: (RenderPipeline, BindGroup),
    mass: RenderPipeline, detail: RenderPipeline,
    info: Buffer, slots: Vec<Slot>,
    trees: Vec<tree::Painted<'a>>, plans: HashMap<usize, Plan>, letters: letters::Letters,
    /** the ground in parts, see [`ground::parts`] */ parts: Option<(Buffer, u32)>, open: bool,
    pile: Pile, strokes: Vec<Stroke>, solid: Vec<[f32; 4]>, stream: Stream, solids: Stream,
    grade: [f32; 4],
}

impl<'a> Gouache<'a> {
    fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Self> {
        let time = stage.sky().time;
        let world = WorldPass::new(gpu, stage, color::palette(stage), PassOpts { backdrop: shader::BACKDROP, ..Default::default() })?;
        let materials = world.info.as_ref().ok_or("gouache needs to know what every pixel is made of")?;
        let (w, h, plain) = (gpu.width, gpu.height, TexOpts::default());
        let canvas = gpu.texture(w, h, HDR, plain);
        let body = gpu.texture(w, h, BODY, plain);
        let who = gpu.texture(w, h, WHO, plain);
        let out = gpu.texture(w, h, TextureFormat::Rgba8Unorm, TexOpts { copy: true, ..plain });
        let info = gpu.uniform(12);

        let both = [(HDR, Some(OVER)), (BODY, Some(OVER))];
        let layout = VertexBufferLayout { array_stride: (FLOATS * 4) as u64, step_mode: VertexStepMode::Instance, attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4] };
        let shader = gpu.shader(&[SCENE, SKY, shader::PAINT].concat());
        let pipe = gpu.pipeline(Pipe { targets: &both, buffers: &[layout], topology: PrimitiveTopology::TriangleStrip, ..Pipe::new(&shader) });
        let bind = gpu.bind(&pipe, 0, &[Bind::Buffer(&world.scene), Bind::Buffer(&world.ramp_buffer), Bind::Tex(&world.shadow.tex.view), Bind::Sampler(&world.shadow.compare),
            Bind::Tex(&brush::make(gpu)), Bind::Sampler(&gpu.sampler(|s| s.anisotropy_clamp = 4)), Bind::Tex(&world.depth.view), Bind::Tex(&materials.view), Bind::Tex(&who.view), Bind::Tex(&brush::broad(gpu)), Bind::Tex(&world.color.view)]);
        let paint = (pipe, bind);

        // The shared code declares its own bindings. These shaders have others, so they only take the parts without.
        let parts = Parts::of(SCENE);
        let shader = gpu.shader(&[parts.names, FULLSCREEN, parts.noise, shader::WHOLE].concat());
        let full = |fs, targets: &[(TextureFormat, Option<BlendState>)]| gpu.pipeline(Pipe { vs: "full", fs, targets, ..Pipe::new(&shader) });
        let bare = stage.film().place.page.is_some() || stage.plain().is_some();
        let wash = full(if bare { "washPage" } else { "wash" }, &[(HDR, None)]);
        let soft = gpu.sampler(|_| {});
        let wash = { let b = gpu.bind(&wash, 0, &[Bind::Tex(&world.color.view), if bare { Bind::Tex(&materials.view) } else { Bind::Skip }, if bare { Bind::Skip } else { Bind::Sampler(&soft) }, Bind::Buffer(&info)]); (wash, b) };
        let finish = full("finish", &[(TextureFormat::Rgba8Unorm, None)]);
        let finish = { let b = gpu.bind(&finish, 0, &[Bind::Tex(&canvas.view), Bind::Tex(&body.view), Bind::Skip, Bind::Buffer(&info)]); (finish, b) };
        let (mass, detail) = (full("mass", &both), full("detail", &both));

        let layout = VertexBufferLayout { array_stride: 16, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![0 => Float32x4] };
        let mark = gpu.pipeline(Pipe { targets: &[(WHO, None)], buffers: &[layout], depth: Some(Depth { write: false, compare: CompareFunction::LessEqual }), ..Pipe::new(&gpu.shader(&[parts.scene, shader::WHO].concat())) });
        let mark = { let b = gpu.bind(&mark, 0, &[Bind::Buffer(&world.scene)]); (mark, b) };
        let parts = ground::parts(stage);
        let parts = (!parts.is_empty()).then(|| {
            let b = gpu.device.create_buffer(&BufferDescriptor { label: None, size: parts.len() as u64 * 16, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false });
            gpu.queue.write_buffer(&b, 0, bytemuck::cast_slice(&parts));
            (b, parts.len() as u32)
        });
        gpu.check()?;
        Ok(Gouache {
            parts, open: ground::open(stage),
            grade: if time == Time::Night { [1.12, 0.26, 0.0, 0.0] } else { [1.1, 0.32, 0.0, 0.0] },
            gpu, stage, world, canvas, body, who, out, paint, wash, finish, mark, mass, detail, info, slots: Vec::new(),
            trees: tree::plan(stage), plans: HashMap::new(), letters: Default::default(), pile: Pile::default(), strokes: Vec::new(), solid: Vec::new(), stream: Stream::default(), solids: Stream::default(),
        })
    }

    /// Work out every stroke of this moment, in painting order. Returns the bodies, farthest first, and for each the number of strokes behind it.
    fn compose(&mut self, state: &State) -> (Vec<body::Group>, Vec<u32>, u32) {
        let stage = self.stage;
        let palette = &self.world.palette;
        let plan = self.plans.entry(state.shot).or_insert_with(|| Plan { far: far::plan(stage, state.shot, palette), field: field::plan(stage, state.shot), bodies: body::plan(stage, state.shot) });
        let (sight, pile) = (Sight::new(&state.cam), &mut self.pile);
        pile.clear();
        self.solid.clear();
        self.strokes.clear();
        let mut groups = body::gather(stage, state, &mut self.solid);
        let page = state.page.is_some() || stage.plain().is_some();
        if !page { far::lay(&plan.far, state, pile); }
        self.letters.lay(stage, state, pile);
        if state.page.is_none() { field::lay(&plan.field, stage, state, &sight, &groups, pile); }
        tree::lay(&self.trees, stage, state, &sight, pile);
        let cuts = pile.sort(&groups.iter().map(|g| g.depth).collect::<Vec<_>>(), &mut self.strokes);
        let scenery = self.strokes.len() as u32;
        body::lay(&plan.bodies, state, &mut groups, &mut self.strokes);
        (groups, cuts, scenery)
    }

    /// Room on the card for one more body
    fn slot(&mut self) -> Res<()> {
        let info = self.gpu.uniform(12);
        let materials = self.world.info.as_ref().ok_or("gouache needs to know what every pixel is made of")?;
        let bind = |p| self.gpu.bind(p, 0, &[Bind::Tex(&self.world.color.view), Bind::Tex(&materials.view), Bind::Skip, Bind::Buffer(&info), Bind::Tex(&self.who.view)]);
        let (mass, detail) = (bind(&self.mass), bind(&self.detail));
        self.slots.push(Slot { info, mass, detail });
        Ok(())
    }
}

/// The parts of the shared shader code that need no bindings
struct Parts { names: &'static str, scene: &'static str, noise: &'static str }
impl Parts {
    fn of(code: &'static str) -> Parts {
        let between = |from: &str, to: &str| code.find(from).and_then(|a| code[a..].find(to).map(|b| &code[a..a + b])).unwrap_or("");
        Parts { names: between("const M_GRASS", "struct Scene"), scene: between("struct Scene", "@group(0) @binding(0)"), noise: between("fn cell(", "fn ramp(") }
    }
}

/// The color that `finish` turns into this one. The one color of an empty place has to come out as the film says it.
fn ungraded(c: V3, grade: [f32; 4]) -> [f32; 3] {
    let (more, contrast) = (grade[0] as f64, grade[1] as f64);
    let c = c.map(|want| (0..24).fold((0.0, 1.0), |(lo, hi), _| { let x = (lo + hi) / 2.0; if mix(x, x * x * (3.0 - 2.0 * x), contrast) < want { (x, hi) } else { (lo, x) } }).0);
    let gray = dot(c, [0.3, 0.59, 0.11]);
    c.map(|x| clamp01(gray + (x - gray) / more) as f32)
}

/// Paint over what is there
fn onto(view: &TextureView) -> Option<RenderPassColorAttachment<'_>> {
    Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Load, store: StoreOp::Store } })
}

impl Look for Gouache<'_> {
    fn draw(&mut self, state: &State, _: u32) -> Res<()> {
        let (groups, cuts, scenery) = self.compose(state);
        while self.slots.len() < groups.len() { self.slot()?; }
        let gpu = self.gpu;
        let (w, h) = (gpu.width as f32, gpu.height as f32);
        let scale = h / 1080.0;
        let mut enc = gpu.encoder();
        // Leaves in the air are strokes and nothing else. As solid things they would cut holes into whoever they pass,
        // and a low sun would draw the shadow of each into a dark streak, meters away from anything one can see.
        let solid = State { loose: vec![], ..state.clone() };
        let mut scene = self.world.draw(&mut enc, &solid, Show::default())?;
        scene.extra = [scale, self.open as u8 as f32, 0.0, 0.0];
        if let (Some(c), None) = (self.stage.plain(), &state.page) { scene.page[..3].copy_from_slice(&ungraded(c, self.grade)); }
        gpu.write(&self.world.scene, scene.floats());
        let info = Info { size: [w, h], scale, px: 1.0, anchor: [0.0; 2], who: 0, page: (state.page.is_some() || self.stage.plain().is_some()) as u32, grade: self.grade };
        gpu.queue.write_buffer(&self.info, 0, bytemuck::bytes_of(&info));
        for (g, slot) in groups.iter().zip(&self.slots) {
            let anchor = [(g.anchor[0] as f32 * 0.5 + 0.5) * w, (0.5 - g.anchor[1] as f32 * 0.5) * h];
            gpu.queue.write_buffer(&slot.info, 0, bytemuck::bytes_of(&Info { anchor, px: g.px as f32 * h * 0.5, who: g.id, ..info }));
        }
        let solids = self.solids.set(gpu, bytemuck::cast_slice(&self.solid));
        let strokes = self.stream.set(gpu, bytemuck::cast_slice(&self.strokes));

        {   // Who is where
            let depth = RenderPassDepthStencilAttachment { view: &self.world.depth.view, depth_ops: Some(Operations { load: LoadOp::Load, store: StoreOp::Store }), stencil_ops: None };
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[cleared(&self.who.view, None, Color::BLACK)], depth_stencil_attachment: Some(depth), ..Default::default() });
            pass.set_pipeline(&self.mark.0);
            pass.set_bind_group(0, &self.mark.1, &[]);
            if let Some((b, n)) = &self.parts { pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..*n, 0..1); }
            if let Some(b) = &solids {
                pass.set_vertex_buffer(0, b.slice(..));
                pass.draw(0..self.solid.len() as u32, 0..1);
            }
        }
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[cleared(&self.canvas.view, None, Color::BLACK)], ..Default::default() });
            pass.set_pipeline(&self.wash.0);
            pass.set_bind_group(0, &self.wash.1, &[]);
            pass.draw(0..3, 0..1);
        }
        enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[cleared(&self.body.view, None, Color { r: 0.4, g: 0.0, b: 0.0, a: 1.0 })], ..Default::default() });
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[onto(&self.canvas.view), onto(&self.body.view)], ..Default::default() });
            if let Some(b) = &strokes { pass.set_vertex_buffer(0, b.slice(..)); }
            let lay = |pass: &mut RenderPass, from: u32, to: u32| if to > from && strokes.is_some() {
                pass.set_pipeline(&self.paint.0);
                pass.set_bind_group(0, &self.paint.1, &[]);
                pass.draw(0..4, from..to);
            };
            let mut done = 0;
            for ((g, cut), slot) in groups.iter().zip(&cuts).zip(&self.slots) {
                lay(&mut pass, done, *cut);
                done = *cut;
                let Some([x, y, wide, high]) = pixels(g.area, gpu, 24.0 * scale) else { continue };
                let over = |pass: &mut RenderPass, pipe: &RenderPipeline, bind: &BindGroup| {
                    pass.set_scissor_rect(x, y, wide, high);
                    pass.set_pipeline(pipe);
                    pass.set_bind_group(0, bind, &[]);
                    pass.draw(0..3, 0..1);
                    pass.set_scissor_rect(0, 0, gpu.width, gpu.height);
                };
                over(&mut pass, &self.mass, &slot.mass);
                lay(&mut pass, g.strokes.start, g.strokes.end);
                over(&mut pass, &self.detail, &slot.detail);
                lay(&mut pass, g.face.start, g.face.end);
            }
            lay(&mut pass, done, scenery);
        }
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[cleared(&self.out.view, None, Color::BLACK)], ..Default::default() });
            pass.set_pipeline(&self.finish.0);
            pass.set_bind_group(0, &self.finish.1, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
    fn output(&self) -> &Tex { &self.out }
}

/// A rectangle on the screen in whole pixels, with some room around it. None if it is outside.
fn pixels(area: [f64; 4], gpu: &Gpu, room: f32) -> Option<[u32; 4]> {
    let (w, h) = (gpu.width as f64, gpu.height as f64);
    let x = |x: f64, by: f64| ((x * 0.5 + 0.5) * w + by).clamp(0.0, w) as u32;
    let y = |y: f64, by: f64| ((0.5 - y * 0.5) * h + by).clamp(0.0, h) as u32;
    let r = room as f64;
    let (x0, x1, y0, y1) = (x(area[0], -r), x(area[1], r), y(area[3], -r), y(area[2], r));
    (x1 > x0 && y1 > y0).then(|| [x0, y0, x1 - x0, y1 - y0])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_shared_shader_still_has_the_parts_we_take() {
        let p = Parts::of(SCENE);
        assert!(p.names.contains("M_TITLE") && p.scene.contains("tags") && p.noise.contains("fn vnoise") && !p.noise.contains("@group"));
        assert_eq!(std::mem::size_of::<Info>(), 48);
        assert_eq!(std::mem::size_of::<Stroke>(), FLOATS * 4);
    }
}
