//! Clay: figures of a hand's length on a table in a studio, moved a little between two pictures.
//! One lamp stands close by, a painted board curves around the far side, and everything in between was rolled, pinched or cut from a few bars of clay.
mod body;
mod clays;
mod grown;
mod letters;
mod light;
mod shader;
mod still;
mod table;
pub mod title;

use crate::{gpu::*, look::*, solid::{cleared, depth_clear}};
use arveni::model::{LandForm, Time};
use g_core::*;
use light::*;
use shader::*;
use table::Table;
use wgpu::*;

pub const LOOK: LookInfo = LookInfo {
    name: "clay",
    doc: "Figures of modeling clay on a table in a studio, moved by hand between two pictures",
    motion: Motion { stiffness: 170.0, damping: 12.0, exaggerate: 1.0, hold: 2 },
    open: |gpu, stage| Ok(Box::new(Clay::new(gpu, stage)?)),
};

const COLOR: TextureFormat = TextureFormat::Rgba16Float;
const SAMPLES: u32 = 4;

/// Triangles that stay on the card for a while
struct Kept(Buffer, u32);
/// The set of one shot
struct Scenery { shot: usize, table: Table, meadow: grown::Meadow, ground: Option<Kept>, board: Option<Kept>, far: Vec<Option<Kept>>, feet: Mesh }

struct Clay<'a> {
    gpu: &'a Gpu, stage: &'a dyn Stage,
    own: u8, trees: Vec<grown::Grown<'a>>, letters: letters::Letters, scenery: Option<Scenery>,
    set: Buffer, moving: Stream, mesh: Mesh,
    cast: [(RenderPipeline, BindGroup); 2],
    /// What the lamps and the room see, one layer for each view, and what lies closest over a place that is nothing
    seen: Vec<TextureView>, under: Vec<TextureView>,
    draw: (RenderPipeline, BindGroup), focus: (RenderPipeline, BindGroup), finish: (RenderPipeline, BindGroup),
    many: TextureView, depth: TextureView, color: Tex, sharp: Tex, out: Tex,
}

impl<'a> Clay<'a> {
    fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Self> {
        let set = gpu.uniform(FLOATS);
        let clays = clays::all(stage);
        let list = gpu.device.create_buffer(&BufferDescriptor { label: None, size: clays.len() as u64 * 4, usage: BufferUsages::STORAGE | BufferUsages::COPY_DST, mapped_at_creation: false });
        gpu.write(&list, &clays);

        // One texture for each lamp, with a layer for every place on it
        let nothing = stage.plain().is_some();
        let map = |side: u32, layers: usize| {
            let t = gpu.texture(side, side, DEPTH, TexOpts { layers: layers as u32, ..TexOpts::default() });
            let all = t.texture.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..Default::default() });
            let each: Vec<_> = (0..layers as u32).map(|k| t.texture.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2), base_array_layer: k, array_layer_count: Some(1), ..Default::default() })).collect();
            (all, each)
        };
        let (near, far, dome) = (map(SIDE[0], NEARS), map(SIDE[1], FARS), map(SIDE[2], DOMES));
        let under = if nothing { map(SIDE[3], DOMES) } else { let (all, _) = map(4, 2); (all, Vec::new()) };

        let shader = gpu.shader(&[SET, CAST].concat());
        let cast = [CompareFunction::Less, CompareFunction::Greater].map(|compare| {
            let pipe = gpu.pipeline(Pipe { buffers: &[MESH_LAYOUT], depth: Some(Depth { write: true, compare }), ..Pipe::new(&shader) });
            let bind = gpu.bind(&pipe, 0, &[Bind::Buffer(&set)]);
            (pipe, bind)
        });
        let plain = TexOpts::default();
        let closer = gpu.sampler(|s| s.compare = Some(CompareFunction::LessEqual));
        let pipe = gpu.pipeline(Pipe { buffers: &[MESH_LAYOUT], targets: &[(COLOR, None)], depth: Some(Depth::default()), samples: SAMPLES, ..Pipe::new(&gpu.shader(&[SET, crate::shade::FOG, CLAY].concat())) });
        let bind = gpu.bind(&pipe, 0, &[Bind::Buffer(&set), Bind::Buffer(&list), Bind::Tex(&near.0), Bind::Tex(&far.0), Bind::Tex(&dome.0), Bind::Sampler(&closer), Bind::Tex(&under.0)]);
        let draw = (pipe, bind);

        let (w, h) = (gpu.width, gpu.height);
        let many = gpu.texture(w, h, COLOR, TexOpts { samples: SAMPLES, ..plain }).view;
        let depth = gpu.texture(w, h, DEPTH, TexOpts { samples: SAMPLES, usage: TextureUsages::TEXTURE_BINDING, ..plain }).view;
        let (color, sharp) = (gpu.texture(w, h, COLOR, plain), gpu.texture(w, h, COLOR, plain));
        let out = gpu.texture(w, h, TextureFormat::Rgba8Unorm, TexOpts { copy: true, ..plain });
        let pipe = gpu.pipeline(Pipe { vs: "full", targets: &[(COLOR, None)], ..Pipe::new(&gpu.shader(&[SET, FULLSCREEN, FOCUS].concat())) });
        let bind = gpu.bind(&pipe, 0, &[Bind::Buffer(&set), Bind::Tex(&color.view), Bind::Tex(&depth)]);
        let focus = (pipe, bind);
        let pipe = gpu.pipeline(Pipe { vs: "full", targets: &[(TextureFormat::Rgba8Unorm, None)], ..Pipe::new(&gpu.shader(&[SET, FULLSCREEN, FINISH].concat())) });
        let bind = gpu.bind(&pipe, 0, &[Bind::Buffer(&set), Bind::Tex(&sharp.view), Bind::Sampler(&gpu.sampler(|_| {}))]);
        let finish = (pipe, bind);
        gpu.check()?;
        Ok(Clay {
            gpu, stage, own: clays::own(stage), trees: stage.trees().iter().enumerate().map(|(i, t)| grown::Grown::new(t, i)).collect(), letters: Default::default(), scenery: None,
            set, moving: Stream::default(), mesh: Mesh::default(), cast, seen: [near.1, far.1, dome.1].concat(), under: under.1, draw, focus, finish, many, depth, color, sharp, out,
        })
    }

    fn keep(&self, m: &Mesh) -> Option<Kept> {
        if m.a.is_empty() { return None; }
        let b = self.gpu.device.create_buffer(&BufferDescriptor { label: None, size: m.a.len() as u64 * 4, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false });
        self.gpu.write(&b, &m.a);
        Some(Kept(b, m.count()))
    }
    /// Is there no landscape at all?
    fn bare(&self) -> bool { self.stage.film().place.page.is_some() || self.stage.plain().is_some() }

    /// Set the table for this shot, unless it stands there already
    fn prepare(&mut self, state: &State) {
        if self.scenery.as_ref().is_some_and(|s| s.shot == state.shot) { return; }
        let table = Table::new(self.stage, state.shot, state);
        let mut feet = Mesh::default();
        if self.stage.film().place.page.is_none() { for t in &self.trees { t.foot(self.stage, self.own, &mut feet); } }
        let ground = self.keep(&still::ground(self.stage, &table, self.own));
        let (board, far) = if self.bare() { (None, vec![None]) } else {
            (self.keep(&still::board(&table, self.own)), (0..still::TIDES).map(|k| self.keep(&still::far(self.stage, &table, self.own, k))).collect())
        };
        self.scenery = Some(Scenery { shot: state.shot, meadow: grown::Meadow::new(self.stage, state.shot, &table), table, ground, board, far, feet });
    }

    /// Everything the shaders have to know, in the order of [`SET`]
    fn set(&self, t: &Table, state: &State, pose: u32) -> Vec<f32> {
        let (stage, cam, sky, place) = (self.stage, &state.cam, self.stage.sky(), &self.stage.film().place);
        let (w, h) = (self.gpu.width as f64, self.gpu.height as f64);
        let mut hour = clays::Hour::of(if self.bare() { Time::Day } else { sky.time });
        if sky.behind { (hour.key, hour.room, hour.wash) = (mul(hour.key, 1.5), mul(hour.room, 1.25), [hour.wash[0] + 0.3, hour.wash[1] + 0.25]); }
        let color = state.page.as_ref().map(|p| p.color).or(stage.plain());
        let mode = if state.page.is_some() { 1.0 } else if color.is_some() { 2.0 } else { 0.0 };
        let ground = clays::linear(clays::Bars::of(stage.cover()).ground);
        // The board has its lamp where the sun or the moon is
        let l = sky.light;
        let pool = t.on(l[0].atan2(-l[2]), clamp(l[1], -1.0, 1.0).asin().clamp(0.05, 0.4)).0;
        // As sharp as whoever this is about, from front to back. How soft the board gets is what a photograph of something this small would show.
        let who = state.actors.get(state.focus);
        let (z, size) = who.map_or((len(sub(cam.target, cam.eye)), 1.0), |a| (cam.depth(a.middle), a.scale));
        let (first, last) = ((z - 0.9 * size).max(0.3 * z).max(0.15), (z + 0.9 * size).max(state.clear / 0.8 + 0.4 * size));
        let (first, last) = (first.min(last), last);
        let full = mix(14.0, 22.0, smooth(12.0, 3.0, last)) * h / 1080.0 / 2.0;
        let blur = if mode > 0.0 { [0.0; 3] } else { [full / (1.0 / last - 1.0 / t.deep.max(1.6 * last)), 1.15 * full, 3.0 * h / 1080.0] };
        let mut out: Vec<f32> = cam.vp.map(|x| x as f32).to_vec();
        let mut put = |v: V3, w: f64| out.extend([v[0] as f32, v[1] as f32, v[2] as f32, w as f32]);
        put(cam.eye, cam.s * h);
        put(cam.f, pose as f64);
        put([w, h, 1.0 / w], 1.0 / h);
        put(t.board.o, t.board.r);
        put(pool, 0.75 * t.wide);
        put(t.lamp, t.bulb);
        put(t.middle, t.near);
        let reach = len(sub(t.beam, t.back));
        put(t.beam, 0.05 * reach);
        put(t.back, t.far);
        let hang = len(sub(t.lamp, t.middle));
        put(hour.key, hang);
        put(hour.room, reach);
        put(clays::linear(hour.paint), hour.wash[0]);
        put(ground, hour.wash[1]);
        put(t.shift(cam), 32.0 * self.own as f64);
        put([place.fog, state.clear, sky.behind as u8 as f64], 0.85 * smooth(0.0, 1.0, place.fog));
        put(color.unwrap_or_default(), mode);
        put([place.land.form as u8 as f64, place.land.of as u8 as f64, 0.0], 0.0);
        let r = stage.ripples();
        put(r.map_or([0.0; 3], |r| [r.across[0] / r.long, r.across[2] / r.long, r.tilt]), 0.0);
        let (near, far) = (planes(hang, t.near), planes(reach, t.far));
        put([near[0], near[1], far[0]], far[1]);
        put([first, last, 0.0], 0.0);
        put(blur, 0.0);
        for m in views(t) { for c in m.chunks(4) { put([c[0], c[1], c[2]], c[3]); } }
        for d in domes() { put(d, 0.0); }
        out
    }
}
/// Numbers in [`SET`]
const FLOATS: usize = 16 + 21 * 4 + VIEWS * 16 + DOMES * 4;

impl Look for Clay<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        self.prepare(state);
        let (gpu, stage, own) = (self.gpu, self.stage, self.own);
        let mut mesh = std::mem::take(&mut self.mesh);
        mesh.a.clear();
        let Some(s) = &self.scenery else { return Ok(()) };
        if state.page.is_none() {
            mesh.a.extend_from_slice(&s.feet.a);
            for (t, p) in self.trees.iter().zip(&state.trees) { t.build(p, stage.wind_dir(), own, &mut mesh); }
            s.meadow.build(stage, state, own, &mut mesh);
            let leaf = stage.trees().first().map_or(clays::Bit::Oak, |t| clays::species(t.species).0);
            body::loose(&state.loose, own, leaf, &mut mesh);
        }
        for (i, a) in state.actors.iter().enumerate() { body::actor(a, i, &mut mesh); }
        for (i, p) in state.props.iter().enumerate() { body::prop(p, i, &mut mesh); }
        self.letters.build(stage, &s.table, state, own, &mut mesh);
        let moving = self.moving.set(gpu, &mesh.a);
        let count = mesh.count();
        self.mesh = mesh;
        gpu.write(&self.set, &self.set(&s.table, state, pose));

        let flat = stage.film().place.land.form == LandForm::Flat && !self.bare();
        // The sea is pushed on at every other pose
        let far = &s.far[pose as usize / 2 % s.far.len()];
        let mut enc = gpu.encoder();
        let views = self.seen.iter().enumerate().map(|v| (v, 0)).chain(self.under.iter().enumerate().map(|(i, v)| ((NEARS + FARS + i, v), 1)));
        for ((i, view), kind) in views {
            let mut at = depth_clear(view, StoreOp::Store);
            if kind == 1 { at.depth_ops = Some(Operations { load: LoadOp::Clear(0.0), store: StoreOp::Store }); }
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { depth_stencil_attachment: Some(at), ..Default::default() });
            pass.set_pipeline(&self.cast[kind].0);
            pass.set_bind_group(0, &self.cast[kind].1, &[]);
            let i = i as u32;
            if let Some(b) = &moving { pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..count, i..i + 1); }
            if let (Some(Kept(b, n)), true) = (far, (NEARS..NEARS + FARS).contains(&(i as usize))) { pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..*n, i + 64..i + 65); }
        }
        {
            let c = state.page.as_ref().map(|p| p.color).or(stage.plain()).unwrap_or_default();
            let mut onto = cleared(&self.many, Some(&self.color.view), Color { r: c[0], g: c[1], b: c[2], a: 0.0 });
            if let Some(o) = &mut onto { o.ops.store = StoreOp::Discard; }
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[onto], depth_stencil_attachment: Some(depth_clear(&self.depth, StoreOp::Store)), ..Default::default() });
            pass.set_pipeline(&self.draw.0);
            pass.set_bind_group(0, &self.draw.1, &[]);
            if let Some(b) = &moving { pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..count, 0..1); }
            for (kept, along) in [(&s.ground, flat as u32), (far, 1), (&s.board, 1)] { if let Some(Kept(b, n)) = kept { pass.set_vertex_buffer(0, b.slice(..)); pass.draw(0..*n, along..along + 1); } }
        }
        for ((pipe, bind), to) in [(&self.focus, &self.sharp), (&self.finish, &self.out)] {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[cleared(&to.view, None, Color::BLACK)], ..Default::default() });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
    fn output(&self) -> &Tex { &self.out }
}
