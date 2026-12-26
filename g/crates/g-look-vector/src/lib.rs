//! Flat modern illustration. Nothing here is a render with an outline around it: every tree, cloud and blade of grass
//! is redrawn as a shape someone could have cut with a knife, lit in flat steps with hard edges, and stacked from far to near.
mod body;
mod far;
mod palette;
mod plants;
mod shape;
mod title;
mod tree;
mod wgsl;

use arveni::model::{Cover, LandForm};
use body::{Cast, Solid};
use far::Air;
use g_core::*;
use g_render::{gpu::*, look::*, shade::{Light, FOG}, solid::*};
use palette::Palette;
use plants::{Bed, Plant, Sort};
use shape::{Flat, View, FLAT};
use std::{collections::HashMap, ops::Range};
use title::{Sight, Words};
use tree::{Art, Now, Order};
use wgpu::*;

pub const LOOK: LookInfo = LookInfo {
    name: "vector",
    doc: "Flat modern illustration: bold color, leaf-edged shapes, long shadows. A poster that moves",
    motion: Motion { stiffness: 260.0, damping: 9.0, exaggerate: 1.55, hold: 1 },
    open: |gpu, stage| Ok(Box::new(Vector::new(gpu, stage)?)),
};

/// Drawn at twice the size with four samples a pixel, so edges and fine lines stay clean while they move
const FINE: u32 = 2;
const SAMPLES: u32 = 4;
/// Ten bits a color at half the memory of floats. Nothing here is brighter than white.
const PAINT: TextureFormat = TextureFormat::Rgb10a2Unorm;

/// What is decided once for a shot, so that nothing changes places while it runs
struct Plan { trees: Vec<Order>, plants: Vec<Plant>, titles: Vec<Words>, hidden: Vec<bool> }

/// Something solid that plants and other things are sorted around
enum Layer { Tree(usize), Cast(usize) }

/// A buffer that grows when it has to
struct Room { buffer: Option<Buffer>, usage: BufferUsages }
impl Room {
    fn new(usage: BufferUsages) -> Room { Room { buffer: None, usage: usage | BufferUsages::COPY_DST } }
    fn set<T: bytemuck::Pod>(&mut self, gpu: &Gpu, data: &[T]) {
        let need = std::mem::size_of_val(data) as u64;
        if self.buffer.as_ref().is_none_or(|b| b.size() < need) {
            self.buffer = Some(gpu.device.create_buffer(&BufferDescriptor { label: None, size: (need + need / 3).next_multiple_of(16).max(256), usage: self.usage, mapped_at_creation: false }));
        }
        if let (Some(b), false) = (&self.buffer, data.is_empty()) { gpu.queue.write_buffer(b, 0, bytemuck::cast_slice(data)); }
    }
}

type Draw = (RenderPipeline, BindGroup);
struct Draws { back: Draw, flat: Draw, hill: Draw, blade: Draw, flower: Draw, hull: Draw, body: Draw, last: Draw, cast_flat: Draw, cast_body: Draw, rise_flat: Draw, rise_body: Draw }

struct Vector<'a> {
    gpu: &'a Gpu, stage: &'a dyn Stage, pal: Palette,
    fine: Tex, depth: Tex, big: Tex, out: Tex,
    scene: Buffer, shadow: ShadowMap, /** the same view from below, one pixel large unless the place is nothing */ under: Tex, rig: LightRig, sun: V3,
    draws: Draws,
    hill: (Buffer, Buffer, u32), blossom: (Buffer, u32),
    trees: Vec<Art<'a>>, wind: Timeline,
    plans: HashMap<usize, Plan>,
    flat: Flat, solid: Solid,
    flat_v: Room, flat_i: Room, body_v: Room, body_i: Room, shade_v: Room, hull_i: Room, blades: Room, flowers: Room,
}

impl<'a> Vector<'a> {
    fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Self> {
        let (w, h) = (gpu.width * FINE, gpu.height * FINE);
        let many = TexOpts { samples: SAMPLES, ..Default::default() };
        let (fine, depth, big) = (gpu.texture(w, h, PAINT, many), gpu.texture(w, h, DEPTH, many), gpu.texture(w, h, PAINT, TexOpts::default()));
        let out = gpu.texture(gpu.width, gpu.height, TextureFormat::Rgba8Unorm, TexOpts { copy: true, ..Default::default() });
        let pal = Palette::here(stage);
        let scene = gpu.uniform(FLOATS);
        let (hill, form) = ground(gpu, stage);
        let table = pal.table(stage.tints());
        let tones = still(gpu, &table, BufferUsages::STORAGE);
        let shadow = ShadowMap::new(gpu);
        let map = if stage.plain().is_some() { SHADOW } else { 1 };
        let under = gpu.texture(map, map, DEPTH, TexOpts::default());

        let attr = |loc: u32, floats: u64, format| VertexAttribute { shader_location: loc, offset: floats * 4, format };
        use VertexFormat::{Float32 as F1, Float32x3 as F3, Float32x4 as F4};
        let layout = |floats: usize, step_mode, attributes| VertexBufferLayout { array_stride: floats as u64 * 4, step_mode, attributes };
        let (each, one) = (VertexStepMode::Vertex, VertexStepMode::Instance);
        let (flat_at, hill_at, body_at) = ([attr(0, 0, F3), attr(1, 3, F4)], [attr(0, 0, F3), attr(1, 3, F3)], [attr(0, 0, F3), attr(1, 3, F3), attr(2, 6, F3)]);
        let (blade_at, petal_at, flower_at) = ([attr(0, 0, F3), attr(1, 3, F4), attr(2, 7, F1)], [attr(0, 0, F3)], [attr(1, 0, F3), attr(2, 3, F3), attr(3, 6, F3)]);
        let shader = |parts: &[&str]| gpu.shader(&[&[FOG, wgsl::COMMON], parts].concat().concat());
        let (over, solid) = ([(PAINT, Some(OVER))], [(PAINT, None)]);
        // Flat shapes hide behind solid ones but not behind each other: they are painted in order
        let seen = Some(Depth { write: false, compare: CompareFunction::LessEqual });
        let near = Some(Depth { write: true, compare: CompareFunction::LessEqual });
        let pipe = |s: &ShaderModule, vs, fs, targets, buffers: &[VertexBufferLayout], depth| gpu.pipeline(Pipe { vs, fs, targets, buffers, depth, samples: SAMPLES, ..Pipe::new(s) });
        let plain = |p: RenderPipeline| { let b = gpu.bind(&p, 0, &[Bind::Buffer(&scene)]); (p, b) };
        let shaded = |p: RenderPipeline| { let b = gpu.bind(&p, 0, &[Bind::Buffer(&scene), Bind::Tex(&shadow.tex.view), Bind::Sampler(&shadow.compare)]); (p, b) };
        let grown = |p: RenderPipeline| { let b = gpu.bind(&p, 0, &[Bind::Buffer(&scene), Bind::Tex(&shadow.tex.view), Bind::Sampler(&shadow.compare), Bind::Buffer(&form)]); (p, b) };
        let toned = |p: RenderPipeline| { let b = gpu.bind(&p, 0, &[Bind::Buffer(&scene), Bind::Buffer(&tones)]); (p, b) };
        let hills = |p: RenderPipeline| { let b = gpu.bind(&p, 0, &[Bind::Buffer(&scene), Bind::Tex(&shadow.tex.view), Bind::Sampler(&shadow.compare), Bind::Buffer(&form), Bind::Tex(&under.view)]); (p, b) };
        let rise = |floats: usize| {
            let highest = Some(Depth { write: true, compare: CompareFunction::Greater });
            plain(gpu.pipeline(Pipe { vs: "vs", buffers: &[layout(floats, each, &petal_at)], depth: highest, ..Pipe::new(&shader(&[wgsl::RISE])) }))
        };
        let ground = wgsl::ground();
        let bodies = shader(&[wgsl::BODY]);
        let body_layout = [layout(body::VERT, each, &body_at)];
        let last = gpu.pipeline(Pipe { vs: "full", targets: &[(TextureFormat::Rgba8Unorm, None)], ..Pipe::new(&gpu.shader(&[FULLSCREEN, wgsl::FINAL].concat())) });
        let draws = Draws {
            back: plain(pipe(&shader(&[FULLSCREEN, wgsl::PLAIN, wgsl::BACK]), "full", "fs", &solid, &[], Some(Depth { write: false, compare: CompareFunction::Always }))),
            flat: plain(pipe(&shader(&[wgsl::FLAT]), "vs", "fs", &over, &[layout(FLAT, each, &flat_at)], seen)),
            hill: hills(pipe(&shader(&[wgsl::SHADOW, wgsl::PLAIN, &ground, wgsl::HILL]), "vs", "fs", &solid, &[layout(6, each, &hill_at)], near)),
            blade: grown(pipe(&shader(&[wgsl::SHADOW, wgsl::PLAIN, &ground, wgsl::BLADE]), "vs", "fs", &over, &[layout(plants::BLADE, one, &blade_at)], seen)),
            flower: shaded(pipe(&shader(&[wgsl::SHADOW, wgsl::FLOWER]), "vs", "fs", &over, &[layout(3, each, &petal_at), layout(plants::FLOWER, one, &flower_at)], seen)),
            hull: toned(pipe(&bodies, "hullVs", "hullFs", &solid, &body_layout, near)),
            body: toned(pipe(&bodies, "vs", "fs", &solid, &body_layout, near)),
            last: { let b = gpu.bind(&last, 0, &[Bind::Tex(&big.view)]); (last, b) },
            cast_flat: shadow.caster(gpu, FLAT as u64 * 4), cast_body: shadow.caster(gpu, 12), rise_flat: rise(FLAT), rise_body: rise(3),
        };
        gpu.check()?;

        let blossom = plants::blossom();
        let sun = shade_dir(stage);
        Ok(Vector {
            hill, blossom: (still(gpu, &blossom, BufferUsages::VERTEX), blossom.len() as u32 / 3),
            trees: stage.trees().iter().map(Art::new).collect(), wind: stage.timeline(), rig: LightRig::new(sun),
            gpu, stage, pal, fine, depth, big, out, scene, shadow, under, sun, draws,
            plans: HashMap::new(), flat: Flat::default(), solid: Solid::default(),
            flat_v: Room::new(BufferUsages::VERTEX), flat_i: Room::new(BufferUsages::INDEX), body_v: Room::new(BufferUsages::VERTEX), body_i: Room::new(BufferUsages::INDEX), shade_v: Room::new(BufferUsages::VERTEX),
            hull_i: Room::new(BufferUsages::INDEX), blades: Room::new(BufferUsages::VERTEX), flowers: Room::new(BufferUsages::VERTEX),
        })
    }

    fn plan(stage: &dyn Stage, trees: &[Art], s: &State) -> Plan {
        let cams = stage.cams(s.shot);
        let mid = cams.get(cams.len() / 2).unwrap_or(&s.cam);
        Plan { trees: trees.iter().map(|t| t.order(mid)).collect(), plants: plants::plant(stage, s.shot), titles: Self::titles(stage, trees, s), hidden: far::behind_trunks(stage, mid) }
    }

    /// Every title of a shot in its own piece of open sky. Lettering needs a calm sky for the whole shot, also before it arrives.
    fn titles(stage: &dyn Stage, trees: &[Art], s: &State) -> Vec<Words> {
        let (cams, light) = (stage.cams(s.shot), stage.sky().light);
        let Some(shot) = stage.film().shots.get(s.shot) else { return vec![] };
        let at: Vec<f64> = shot.events.iter().filter(|e| matches!(e.act, arveni::model::Act::Title { .. })).map(|e| e.t).collect();
        at.iter().enumerate().filter_map(|(i, from)| {
            let (start, to) = (s.t - s.tau, at.get(i + 1).copied().unwrap_or(shot.dur));
            let title = stage.at(start + (from + 0.02).min(shot.dur - 1e-3)).title?;
            let sights: Vec<Sight> = (0..5).filter_map(|k| {
                let t = mix(*from, to, k as f64 / 4.0);
                let cam = cams.get((t / shot.dur * (cams.len() - 1) as f64).round() as usize)?;
                // An ellipse around something in the world, in half pictures
                let round = |p: V3, w: f64, h: f64| { let q = cam.project(p); (q[2] > 0.3).then_some([q[0] * cam.aspect, q[1], w * cam.s / q[2], h * cam.s / q[2]]) };
                let who = stage.at(start + t.min(shot.dur - 1e-3)).actors;
                let mut things: Vec<[f64; 4]> = trees.iter().flat_map(|t| t.bulk()).filter_map(|(p, w, h)| round(p, w, h))
                    .chain(who.iter().filter_map(|a| round(mix3(a.root, a.top, 0.5), 0.7 * a.scale, 0.65 * len(sub(a.top, a.root))))).collect();
                let disc = if light[1] > -0.02 { round(mad(cam.eye, light, 1000.0), 75.0, 75.0) } else { None };
                things.extend(disc);
                // Where nothing grows trunks are clean shapes, and letters don't hide behind them
                if bare(stage) { things.extend(stage.trees().iter().filter_map(|t| round(add(t.base, [0.0, 0.8 * t.trunk_h, 0.0]), 1.6 * t.trunk_r, 0.9 * t.trunk_h))); }
                let level = norm([cam.f[0], 0.0, cam.f[2]]);
                // Where there is nothing there is no horizon, only the ground below the letters
                let floor = if stage.plain().is_some() { let p = mad(cam.eye, level, title.depth); [p[0], stage.level(), p[2]] } else { mad(cam.eye, level, 1000.0) };
                Some(Sight { cam, things, floor: cam.project(floor)[1], light: disc.map(|d| d[0]) })
            }).collect();
            Some(Words::new(title, &sights))
        }).collect()
    }

    fn uniforms(&self, s: &State, light: &Light) {
        let (cam, pal, sky) = (&s.cam, &self.pal, self.stage.sky());
        let place = &self.stage.film().place;
        let (sea, land) = (place.sea, &place.land);
        let moon = sky.time == arveni::model::Time::Night;
        let (kind, r) = match (moon, sky.moon) { (false, _) => (0.0, 4.05), (true, arveni::model::Moon::Crescent) => (1.0, 3.9), (true, arveni::model::Moon::Full) => (2.0, 4.3) };
        let mut u: Vec<f32> = Vec::with_capacity(FLOATS);
        u.extend(cam.vp.iter().chain(&light.m).map(|x| *x as f32));
        let mut four = |v: V3, w: f64| u.extend([v[0], v[1], v[2], w].map(|x| x as f32));
        four(cam.eye, s.t);
        four(sky.light, 0.0);
        four(sky.key, 0.0);
        four(cam.r, cam.aspect / cam.s);
        four(cam.u, 1.0 / cam.s);
        four(cam.f, 0.0);
        four([(self.gpu.width * FINE) as f64, (self.gpu.height * FINE) as f64, 3.0 / (1080.0 * cam.s)], 1.0 / light.texel);
        four([kind, sea as u8 as f64, self.trees.len().min(CROWNS) as f64], (land.form != LandForm::Hill) as u8 as f64);
        four(pal.rings, r);
        let colors = pal.sky.iter().chain(if sea { &pal.sea } else { &pal.land }).chain([&pal.halo, &pal.inner, &pal.disc, &pal.crater])
            .chain(&pal.ground).chain(&pal.shade).chain(&pal.grass).chain(&pal.petals).chain(&pal.heart).chain([&pal.ink]).chain(&pal.near);
        for c in colors { four(*c, 1.0); }
        for k in 0..CROWNS { let (c, w, h) = self.trees.get(k).map_or(([0.0; 3], 1.0, 1.0), |t| t.crown()); four(c, w); four([h, 0.0, 0.0], 0.0); }
        let page = s.page.as_ref().map(|p| p.color).or_else(|| self.stage.plain());
        four(page.unwrap_or_default(), page.is_some() as u8 as f64);
        let form = if s.page.is_some() { LandForm::Hill } else { land.form };
        // The hill in clear air has a sky of its own. Everything newer is bolder.
        let bold = form != LandForm::Hill || land.of != Cover::Grass || place.fog > 0.0 || sky.behind;
        four([form as u8 as f64, match land.of { Cover::Grass => 0.0, Cover::Sand => 1.0, Cover::Snow => 2.0 }, sky.behind as u8 as f64], bold as u8 as f64);
        four([if s.page.is_some() { 0.0 } else { place.fog }, s.clear, cam.eye[1] - self.stage.level()], sky.light[1]);
        let waves = self.stage.ripples().map(|r| (r.across[0] / r.long, r.across[2] / r.long));
        four([waves.map_or(0.0, |w| w.0), waves.map_or(0.0, |w| w.1), waves.is_some() as u8 as f64], 0.0);
        for c in [&pal.mist].into_iter().chain(&pal.plain) { four(*c, 1.0); }
        debug_assert_eq!(u.len(), FLOATS);
        self.gpu.write(&self.scene, &u);
    }
}

/// Numbers in the scene uniform: see [`wgsl::COMMON`]
const FLOATS: usize = 312;
/// So many crowns let flecks of light through. Further trees just throw a plain shadow.
const CROWNS: usize = 4;

/// Is there ground where no grass hides how things meet it? Everywhere but on the green hill
fn bare(stage: &dyn Stage) -> bool { stage.cover() != Cover::Grass || stage.film().place.land.form != LandForm::Hill }

/// Where shadows come from. Real light this low would throw them out of the picture, light from above would hide them.
fn shade_dir(stage: &dyn Stage) -> V3 {
    let (sky, form) = (stage.sky(), stage.film().place.land.form);
    // Contact only shows where things touch the ground, and for that the light stands almost above them
    if form == LandForm::Nothing { return norm([-0.25, 1.0, 0.2]); }
    let light = if form == LandForm::Hill && !sky.behind { sky.light } else { stage.shadows() };
    if light != sky.light || sky.behind { return light; }
    let (az, el) = (light[0].atan2(-light[2]), light[1].clamp(-1.0, 1.0).asin());
    let el = (1.52 * el).clamp(0.225, 0.56);
    // Straight at the viewer they would only be stubs, so they always lean to one side
    let az = if az.abs() < 0.5 { 0.5 * if az > 0.0 { 1.0 } else { -1.0 } } else { az };
    [az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()]
}

fn still<T: bytemuck::Pod>(gpu: &Gpu, data: &[T], usage: BufferUsages) -> Buffer {
    let mut room = Room::new(usage);
    room.set(gpu, if data.is_empty() { &[] } else { data });
    room.buffer.unwrap_or_else(|| gpu.uniform(4))
}

/// The hill's grid: how many points in x and z, then its left edge, width, near edge and depth in meters
const GRID: [f64; 6] = [520.0, 250.0, -48.0, 94.0, 25.0, 48.0];
/// The ground, and what the card has to know about each point of it.
/// A hill is finer than the shared one, because its skyline has to be a clean curve, and what the card knows is how far it turns to the light: broad normals make
/// the bands of light long and simple. On a plain it is where grass grows. Dunes are the shared ones, whose edges are sharp.
fn ground(gpu: &Gpu, stage: &dyn Stage) -> ((Buffer, Buffer, u32), Buffer) {
    use rayon::prelude::*;
    let [nx, nz, west, wide, south, deep] = GRID;
    let (cols, rows) = (nx as usize, nz as usize);
    let form = stage.film().place.land.form;
    let v: Vec<[f32; 6]> = (0..cols * rows).into_par_iter().map(|k| {
        let (x, z) = (west + (k % cols) as f64 / (nx - 1.0) * wide, south - (k / cols) as f64 / (nz - 1.0) * deep);
        let n = if form == LandForm::Hill { plants::broad(stage, x, z) } else { [0.0, 1.0, 0.0] };
        [x, stage.height(x, z), z, n[0], n[1], n[2]].map(|x| x as f32)
    }).collect();
    let know: Vec<f32> = v.par_iter().map(|v| if form == LandForm::Flat { stage.grows(v[0] as f64, v[2] as f64) as f32 } else { plants::LIGHT.iter().zip(&v[3..]).map(|(a, b)| *a as f32 * b).sum() }).collect();
    let (v, i) = if form == LandForm::Dunes { shared(stage.hill()) } else { (v, net(cols, rows)) };
    ((still(gpu, &v, BufferUsages::VERTEX), still(gpu, &i, BufferUsages::INDEX), i.len() as u32), still(gpu, &know, BufferUsages::STORAGE))
}
/// The triangles of a grid
fn net(cols: usize, rows: usize) -> Vec<u32> {
    (0..rows - 1).flat_map(|j| (0..cols - 1).flat_map(move |i| { let a = (j * cols + i) as u32; let c = a + cols as u32; [a, a + 1, c + 1, a, c + 1, c] })).collect()
}
/// The ground all looks share, for its sharp edges. Its small bumps would cut the areas of light and dark into scraps,
/// so normals are smoothed over a few meters, first along the rows and then along the columns, but never across an edge.
fn shared(p: &Patch) -> (Vec<[f32; 6]>, Vec<u32>) {
    use rayon::prelude::*;
    // An edge has all its points twice, a few millimeters apart. Where it runs out both sides of it look the same way.
    let edge = |a: usize, b: usize| len(sub(p.p[a], p.p[b])) < 0.02 && dot(p.n[a], p.n[b]) < 0.996;
    let along = |n: &[V3], step: usize, at: fn(usize, usize) -> usize, count: usize| -> Vec<V3> {
        (0..n.len()).into_par_iter().map(|k| {
            let mut sum = n[k];
            for back in [false, true] {
                let (mut q, mut i) = (k, at(k, p.nu));
                for d in 1..=8 {
                    if if back { i == 0 } else { i + 1 == count } { break; }
                    let next = if back { q - step } else { q + step };
                    if edge(q, next) { break; }
                    (q, i) = (next, if back { i - 1 } else { i + 1 });
                    sum = mad(sum, n[q], (-(d * d) as f64 / 18.0).exp());
                }
            }
            norm(sum)
        }).collect()
    };
    let n = along(&along(&p.n, 1, |k, nu| k % nu, p.nu), p.nu, |k, nu| k / nu, p.nv);
    (p.p.iter().zip(&n).map(|(p, n)| [p[0], p[1], p[2], n[0], n[1], n[2]].map(|x| x as f32)).collect(), net(p.nu, p.nv))
}

impl Look for Vector<'_> {
    fn output(&self) -> &Tex { &self.out }

    fn draw(&mut self, s: &State, _pose: u32) -> Res<()> {
        let (stage, pal, cam) = (self.stage, &self.pal, &s.cam);
        let plan = self.plans.entry(s.shot).or_insert_with(|| Self::plan(stage, &self.trees, s));
        let light = self.rig.frame(stage, s);
        let (view, along) = (View::of(cam), View::along(mul(self.sun, -1.0)));
        let key = stage.sky().key;
        let now = Now { view, key, t: s.t, wind: stage.wind_dir(), pal, bare: bare(stage).then_some(stage), cam: Some(cam) };
        let from_sun = Now { view: along, cam: None, ..now };

        // Every flat thing goes into one buffer, and is drawn from it piece by piece
        self.flat.clear();
        let mut mark = 0u32;
        let mut piece = |flat: &Flat| -> Range<u32> { let from = mark; mark = flat.i.len() as u32; from..mark };
        let boxes: Vec<[V3; 2]> = plan.titles.iter().map(|w| w.corners(cam)).collect();
        let clear = |i: usize, p: V3, w: f64, h: f64| !plan.hidden[i] && !boxes.iter().any(|[a, b]| {
            let q = cam.project(p);
            let (rx, ry) = (w * cam.s / q[2].max(1.0) / cam.aspect + 0.03, h * cam.s / q[2].max(1.0) + 0.03);
            q[2] > 0.0 && q[0] > a[0] - rx && q[0] < b[0] + rx && q[1] > a[1] - ry && q[1] < b[1] + ry
        });
        let air = Air { amount: if s.page.is_some() { 0.0 } else { stage.film().place.fog }, clear: s.clear, eye: cam.eye, color: pal.mist };
        far::sky(&mut self.flat, stage, pal, cam, s.t, &air, clear);
        let sky = piece(&self.flat);
        let ((trees, casters), casts) = rayon::join(
            || rayon::join(
                || -> Vec<Flat> { self.trees.iter().zip(&s.trees).zip(&plan.trees).map(|((a, p), o)| {
                    // Light from behind comes from where the sun stands in the picture, seen from each tree
                    let key = if pal.behind { norm(add(sub(stage.sky().light, norm(sub(a.tree.crown, cam.eye))), [0.0, 0.3, 0.0])) } else { key };
                    let mut f = a.draw(p, o, &Now { key, ..now });
                    f.veil(0, air.color, air.over(add(a.tree.base, [0.0, 1.2, 0.0])));
                    f
                }).collect() },
                || -> Vec<Flat> { self.trees.iter().zip(&s.trees).map(|(a, p)| a.cast(p, &from_sun)).collect() }),
            || body::pose(stage, pal, s, &air, &mut self.solid));
        let trees: Vec<Range<u32>> = trees.iter().map(|t| { self.flat.add(t); piece(&self.flat) }).collect();
        for t in &casters { self.flat.add(t); }
        let casters = piece(&self.flat);
        if let Some((t, w)) = s.title.as_ref().and_then(|t| Some((t, plan.titles.iter().find(|w| w.title.text == t.text && w.title.middle == t.middle)?))) { w.draw(&mut self.flat, t, pal); }
        let title = piece(&self.flat);
        let rate = self.wind.rate;
        let gusts = &self.wind.wind;
        far::wind(&mut self.flat, stage, pal, s, |t| gusts.get(((t * rate).max(0.0) as usize).min(gusts.len().saturating_sub(1))).copied().unwrap_or(0.0));
        far::leaves(&mut self.flat, stage, pal, s, &air);
        let front = piece(&self.flat);

        // Solid things from far to near. Plants grow between them.
        let mut layers: Vec<(f64, Layer)> = self.trees.iter().enumerate().map(|(i, t)| (cam.depth(t.tree.base), Layer::Tree(i)))
            .chain(casts.iter().enumerate().map(|(i, c)| (c.z + 0.12, Layer::Cast(i)))).collect();
        layers.sort_by(|a, b| b.0.total_cmp(&a.0));
        let depths: Vec<f64> = layers.iter().map(|l| l.0).collect();
        let bed = plants::grow(&plan.plants, stage, s, &depths);
        // Leaves never cover the title: it comes after the last tree
        let title_after = layers.iter().rposition(|l| matches!(l.1, Layer::Tree(_))).map_or(0, |i| i + 1);

        let gpu = self.gpu;
        self.uniforms(s, &light);
        self.shadow.aim(gpu, &light);
        self.flat_v.set(gpu, &self.flat.v);
        self.flat_i.set(gpu, &self.flat.i);
        self.body_v.set(gpu, &self.solid.v);
        self.body_i.set(gpu, &self.solid.i);
        self.shade_v.set(gpu, &self.solid.shade);
        self.hull_i.set(gpu, &self.solid.hull);
        self.blades.set(gpu, &bed.blades);
        self.flowers.set(gpu, &bed.flowers);

        let mut enc = gpu.encoder();
        let bodies = casts.iter().map(|c| c.body.end).max().unwrap_or(0);
        {
            let mut pass = self.shadow.begin(&mut enc);
            show(&mut pass, &self.draws.cast_body, &self.shade_v, &self.body_i, 0..bodies);
            show(&mut pass, &self.draws.cast_flat, &self.flat_v, &self.flat_i, casters.clone());
        }
        if stage.plain().is_some() {
            let ops = Some(Operations { load: LoadOp::Clear(0.0), store: StoreOp::Store });
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { depth_stencil_attachment: Some(RenderPassDepthStencilAttachment { view: &self.under.view, depth_ops: ops, stencil_ops: None }), ..Default::default() });
            show(&mut pass, &self.draws.rise_body, &self.shade_v, &self.body_i, 0..bodies);
            show(&mut pass, &self.draws.rise_flat, &self.flat_v, &self.flat_i, casters);
        }
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[cleared(&self.fine.view, Some(&self.big.view), Color::BLACK)],
                depth_stencil_attachment: Some(depth_clear(&self.depth.view, StoreOp::Discard)), ..Default::default()
            });
            let d = &self.draws;
            pass.set_pipeline(&d.back.0);
            pass.set_bind_group(0, &d.back.1, &[]);
            pass.draw(0..3, 0..1);
            let flat = |pass: &mut RenderPass, r: Range<u32>| show(pass, &d.flat, &self.flat_v, &self.flat_i, r);
            flat(&mut pass, sky);
            pass.set_pipeline(&d.hill.0);
            pass.set_bind_group(0, &d.hill.1, &[]);
            pass.set_vertex_buffer(0, self.hill.0.slice(..));
            pass.set_index_buffer(self.hill.1.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..self.hill.2, 0, 0..1);
            for k in 0..=layers.len() {
                if k > 0 { match &layers[k - 1].1 {
                    Layer::Tree(i) => if let Some(r) = trees.get(*i) { flat(&mut pass, r.clone()); },
                    Layer::Cast(i) => {
                        let Cast { body, hull, .. } = &casts[*i];
                        show(&mut pass, &d.hull, &self.body_v, &self.hull_i, hull.clone());
                        show(&mut pass, &d.body, &self.body_v, &self.body_i, body.clone());
                    }
                } }
                if k == title_after { flat(&mut pass, title.clone()); }
                self.garden(&mut pass, &bed, k);
            }
            flat(&mut pass, front);
        }
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[cleared(&self.out.view, None, Color::BLACK)], ..Default::default() });
            pass.set_pipeline(&self.draws.last.0);
            pass.set_bind_group(0, &self.draws.last.1, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
}

impl Vector<'_> {
    /// Plants of one layer, in the order they stand
    fn garden(&self, pass: &mut RenderPass, bed: &Bed, layer: usize) {
        let (Some(blades), Some(flowers)) = (&self.blades.buffer, &self.flowers.buffer) else { return };
        let mut last = None;
        for (sort, from, to) in &bed.runs[layer] {
            let new = last != Some(*sort);
            last = Some(*sort);
            match sort {
                Sort::Blades => {
                    if new { pass.set_pipeline(&self.draws.blade.0); pass.set_bind_group(0, &self.draws.blade.1, &[]); pass.set_vertex_buffer(0, blades.slice(..)); }
                    pass.draw(0..54, *from..*to);
                }
                Sort::Flowers => {
                    if new { pass.set_pipeline(&self.draws.flower.0); pass.set_bind_group(0, &self.draws.flower.1, &[]); pass.set_vertex_buffer(0, self.blossom.0.slice(..)); pass.set_vertex_buffer(1, flowers.slice(..)); }
                    pass.draw(0..self.blossom.1, *from..*to);
                }
            }
        }
    }
}

fn show(pass: &mut RenderPass, d: &Draw, v: &Room, i: &Room, r: Range<u32>) {
    let (Some(v), Some(i)) = (&v.buffer, &i.buffer) else { return };
    if r.is_empty() { return; }
    pass.set_pipeline(&d.0);
    pass.set_bind_group(0, &d.1, &[]);
    pass.set_vertex_buffer(0, v.slice(..));
    pass.set_index_buffer(i.slice(..), IndexFormat::Uint32);
    pass.draw_indexed(r, 0, 0..1);
}
