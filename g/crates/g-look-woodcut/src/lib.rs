//! A woodcut in two colors. The black block carries the picture, and light is what the knife took away from it.
//!
//! [`block`] prints everything solid onto two plates twice as fine as the picture: `key`, the black block, and `dye`, the color blocks. The cuts on it
//! are WGSL in [`knife`]. What isn't a surface is drawn with strokes by [`marks`], [`far`], [`field`] and [`title`]. At the end [`PRESS`] prints the plates onto paper,
//! one after the other and not quite in register. [`inks`] says who gets which ink.
mod block;
mod far;
mod field;
mod inks;
mod knife;
mod marks;
mod title;

use arveni::model::{Cover, LandForm, Time};
use block::{Block, Plates, Scene, FINE};
use g_core::*;
use g_draw::*;
use g_render::{gpu::*, look::*};
use wgpu::TextureFormat;

pub const LOOK: LookInfo = LookInfo {
    name: "woodcut",
    doc: "Black block and two colors. Light is what the knife took away",
    motion: Motion { stiffness: 200.0, damping: 14.0, exaggerate: 1.3, hold: 2 },
    open: |gpu, stage| Ok(Box::new(Woodcut::new(gpu, stage)?)),
};

/// How much black there is around a place, for lines that must know what they part
const AROUND: &str = "
@group(1) @binding(0) var key: texture_2d<f32>;
@fragment fn fs(i: Full) -> @location(0) vec4f {
  var s = 0.0; for (var y = 0; y < 4; y++) { for (var x = 0; x < 4; x++) { s += textureSampleLevel(key, soft, i.uv + (vec2f(f32(x), f32(y)) - 1.5) * 1.0 * F.size.zw, 0.0).r; } }
  return vec4f(s / 16.0, 0.0, 0.0, 1.0);
}";

/// Paper, the scenery's ink, the other one, and black on top. Each block lies a little beside the others, for the whole film in the same way.
const PRESS: &str = "
@group(1) @binding(0) var keyPlate: texture_2d<f32>;
@group(1) @binding(1) var dyePlate: texture_2d<f32>;
const TAPS = array<vec3f, 9>(vec3f(0.0, 0.0, 0.25), vec3f(0.7, 0.0, 0.125), vec3f(-0.7, 0.0, 0.125), vec3f(0.0, 0.7, 0.125), vec3f(0.0, -0.7, 0.125), vec3f(0.7, 0.7, 0.0625), vec3f(-0.7, 0.7, 0.0625), vec3f(0.7, -0.7, 0.0625), vec3f(-0.7, -0.7, 0.0625));
fn keyAt(p: vec2f) -> f32 { var s = 0.0; for (var i = 0; i < 9; i++) { s += TAPS[i].z * textureSampleLevel(keyPlate, soft, (p + TAPS[i].xy) * F.size.zw, 0.0).r; } return s; }
fn dyeAt(p: vec2f) -> vec4f { return textureSampleLevel(dyePlate, soft, p * F.size.zw, 0.0); }
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = i.pos.xy; let q = p / F.px.x; let page = F.page.w > 1.5; let dark = page && F.real.w < 0.4;
  // Ink swells a little into the corners and gives way at the edges, where the wood is worn
  let worn = 0.22 * (vnoise(q * 0.55) - 0.5); let k = smoothstep(0.32, 0.68, keyAt(p) + worn * 0.6);
  // The grain of the plank shows only inside of flat ink, forty times as long as it is wide
  let bend = 26.0 * vnoise(q * vec2f(0.0021, 0.0057)) + 5.0 * vnoise(q * vec2f(0.006, 0.03));
  let plank = vnoise(vec2f(q.x * 0.0062, (q.y + bend) * 0.25)) * (0.6 + 0.8 * vnoise(q * vec2f(0.004, 0.02) + 9.0)); let grain = 0.08 * smoothstep(0.5, 0.85, plank);
  if (page) {
    let d = dyeAt(p - vec2f(-2.0, 2.0) * F.px.x); var c = mix(F.page.rgb, d.rgb / max(d.a, 1e-3), d.a);
    return vec4f(mix(c, select(KEY, LIGHT, dark), k * (1.0 - grain * 0.6)), 1.0);
  }
  let a = dyeAt(p - vec2f(2.5, -1.5) * F.px.x).r; let b = dyeAt(p - vec2f(-2.0, 2.0) * F.px.x).g;
  let sheet = select(PAPER, F.page.rgb, F.page.w > 0.5); let paper = sheet * select(0.975 + 0.05 * fibers(q), 1.0, F.page.w > 0.5);
  var c = paper * mix(vec3f(1.0), INK_A / PAPER, a * (1.0 - grain)); c = mix(c, c * 0.25 + INK_B * 0.75, b); c = mix(c, INK_B, b * (1.0 - grain));
  return vec4f(mix(c, KEY, k * (1.0 - grain)), 1.0);
}";

pub struct Woodcut<'a> {
    facts: Facts<'a>, plates: Plates, block: Block<'a>, out: Canvas,
    near: Pair, shrink: Step, soften: [Swap; 2], /** strokes on the black block, and on the color blocks */ knife: [Step; 2], press: Step,
    sky: Pen, floor: Pen, top: Pen, dress: inks::Dress, field: Option<field::Field>, title: title::Words,
}

impl<'a> Woodcut<'a> {
    pub fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Woodcut<'a>> {
        let facts = Facts::new(gpu, stage)?;
        let (plates, out) = (Plates::new(gpu), Canvas::output(gpu));
        let near = Pair::new(gpu, gpu.width.div_ceil(4), gpu.height.div_ceil(4), TextureFormat::R8Unorm);
        let ink = inks::Inks::of(stage.sky().time);
        let c = |name: &str, c: V3| format!("const {name} = vec3f({:?}, {:?}, {:?});\n", c[0], c[1], c[2]);
        let press = [c("PAPER", ink.paper), c("KEY", ink.key), c("INK_A", ink.a), c("INK_B", ink.b), c("LIGHT", hex(inks::PALE)), PRESS.into()].concat();
        Ok(Woodcut {
            block: Block::new(&facts, &plates)?, shrink: facts.step(Shape::Full, AROUND, near.now(), None, &[&plates.key.tex]), soften: near.blur(&facts, 6.0, "1.0"),
            knife: [facts.step(Shape::Pen, &marks::strokes(true), &plates.key, Some(OVER), &[&near.now().tex]), facts.step(Shape::Pen, &marks::strokes(false), &plates.dye, Some(OVER), &[&near.now().tex])],
            press: facts.step(Shape::Full, &press, &out, None, &[&plates.key.tex, &plates.dye.tex]), dress: inks::Dress::new(stage),
            sky: Pen::default(), floor: Pen::default(), top: Pen::default(), field: None, title: title::Words::default(), facts, plates, out, near,
        })
    }

    fn scene(&self, state: &State) -> Scene {
        let (stage, cam, view) = (self.facts.stage, &state.cam, &self.facts.view);
        let (sky, film) = (stage.sky(), stage.film());
        let f = |v: V3, w: f64| [v[0] as f32, v[1] as f32, v[2] as f32, w as f32];
        let (w, h) = ((self.facts.gpu.width * FINE) as f64, (self.facts.gpu.height * FINE) as f64);
        let kind = match &state.page { Some(p) if dark(p) => 3.0, Some(_) => 2.0, None => stage.plain().is_some() as u8 as f64 };
        let waves = stage.ripples().map_or([0.0; 3], |r| [r.across[0] / r.long, r.across[2] / r.long, r.long]);
        Scene {
            vp: cam.vp.map(|x| x as f32), eye: f(cam.eye, state.t), key: f(sky.key, sky.behind as u8 as f64), size: [w, h, 1.0 / w, 1.0 / h].map(|x| x as f32),
            px: [view.k * FINE as f64, view.foc / view.k, film.place.fog, state.clear].map(|x| x as f32),
            place: [match sky.time { Time::Dawn => 0.0, Time::Day => 1.0, Time::Dusk => 2.0, Time::Night => 3.0 }, match stage.cover() { Cover::Grass => 0.0, Cover::Sand => 1.0, Cover::Snow => 2.0 }, match film.place.land.form { LandForm::Hill => 0.0, LandForm::Flat => 1.0, LandForm::Dunes => 2.0, LandForm::Nothing => 3.0 }, kind as f32],
            waves: [waves[0] as f32, waves[1] as f32, waves[2] as f32, (film.seed % 997) as f32], light: f(sky.light, far::disc(sky.time)), ahead: f(cam.f, cam.s), right: f(cam.r, cam.aspect), up: f(cam.u, film.place.sea as u8 as f64),
        }
    }
}

/// Is a page so dark that the black ink has to be a light one?
fn dark(p: &Sheet) -> bool { p.real[0] * 0.3 + p.real[1] * 0.59 + p.real[2] * 0.11 < 0.4 }

impl Look for Woodcut<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        let (gpu, stage) = (self.facts.gpu, self.facts.stage);
        let keep = |who: Who, p: &Patch| !matches!(who, Who::Actor(_)) || !matches!(p.piece, Piece::Eye(_) | Piece::Mouth) || p.mat == Mat::Skin;
        let show = Show { crown: Crown::Leaves, limbs: 14, loose: false, discs: false, keep: &keep, ..Show::default() };
        self.facts.draw(state, pose, &show)?;
        self.block.aim(&self.scene(state));
        let land = state.page.is_none() && stage.plain().is_none();
        for p in [&mut self.sky, &mut self.floor, &mut self.top] { p.clear(); }
        let view = self.facts.view;
        if land {
            if self.field.as_ref().is_none_or(|f| f.shot != state.shot) { self.field = Some(field::Field::new(stage, state, &view)); }
            far::sky(&mut self.sky, stage, state, &view);
        }
        let mut blades = Vec::new();
        if let Some(f) = self.field.as_ref().filter(|_| land) {
            f.water(&mut self.floor, stage, state, &view);
            f.grass(&mut self.floor, stage, state, &view);
            blades = f.leaves(stage, state, &view);
        }
        self.block.load(&mut self.facts, state, &self.dress, &blades);
        let chains = self.facts.chains(state, &show)?;
        marks::contours(&mut self.top, state, &chains, &view);
        if land { field::crest(&mut self.top, stage, &view); }
        marks::faces(&mut self.top, state, &view, &self.dress);
        if state.page.is_none() { marks::rays(&mut self.top, state, &view); }
        marks::loose(&mut self.top, state, &view);
        self.title.cut(&mut self.top, stage, state, &view);
        for p in [&mut self.sky, &mut self.floor, &mut self.top] { p.send(gpu); }

        let mut enc = gpu.encoder();
        self.block.sky(&mut self.plates.begin(&mut enc, true));
        self.strokes(&mut enc, &self.sky);
        self.block.ground(&mut self.plates.begin(&mut enc, false), state);
        self.strokes(&mut enc, &self.floor);
        self.block.bodies(&mut self.plates.begin(&mut enc, false));
        self.shrink.fill(&mut self.near.now().begin(&mut enc, Some([0.0; 4])));
        for s in &self.soften { self.near.run(&mut enc, s); }
        self.strokes(&mut enc, &self.top);
        self.press.fill(&mut self.out.begin(&mut enc, Some([0.0; 4])));
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
    fn output(&self) -> &Tex { &self.out.tex }
}
impl Woodcut<'_> {
    /// The same strokes on every plate
    fn strokes(&self, enc: &mut wgpu::CommandEncoder, pen: &Pen) {
        for (step, plate) in self.knife.iter().zip([&self.plates.key, &self.plates.dye]) { pen.draw(&mut plate.begin(enc, None), step); }
    }
}
