//! One black in a few dilutions, one red, and at the edges of the day one wash of color. What color somebody has in the script only decides how dark they are.
use arveni::model::Time;
use g_core::*;
use g_draw::Who;
use g_render::{gpu::*, shade::{Palette, Ramps}};
use wgpu::*;

/// The sheet and what goes onto it
#[derive(Clone, Copy, Debug)]
pub struct Paints { pub paper: V3, pub ink: V3, pub wash: V3, pub red: V3 }
impl Paints {
    pub fn of(time: Time) -> Paints {
        let of = |[paper, ink, wash, red]: [&str; 4]| Paints { paper: hex(paper), ink: hex(ink), wash: hex(wash), red: hex(red) };
        match time {
            Time::Dawn => of(["#f5e9df", "#29252b", "#e9b8a6", "#b8432f"]),
            Time::Day => of(["#f4efe3", "#1c1b1e", "#837e7c", "#b8352a"]),
            Time::Dusk => of(["#efddc2", "#2a2023", "#d98e5f", "#b23a22"]),
            Time::Night => of(["#edebe2", "#14161c", "#8c929b", "#a3322b"]),
        }
    }
    /// How much of each part of the light a layer takes away, so that one full layer over the paper has the color of `c`
    pub fn takes(&self, c: V3) -> V3 { std::array::from_fn(|i| -(c[i] / self.paper[i]).clamp(1e-3, 1.0).ln()) }
}
/// White of shells, for whoever stands on something dark
pub const SHELL: V3 = [0.957, 0.937, 0.89];

/// How much ink there is in a tone: dark, middle, light
pub const TONES: [f64; 3] = [0.6, 0.32, 0.1];
pub fn gray(c: V3) -> f64 { c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11 }
fn tone(c: V3) -> usize { let g = gray(c); if g < 0.42 { 0 } else if g < 0.7 { 1 } else { 2 } }

/// How a part is painted
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// One stroke along its middle, without an outline
    Stroke,
    /// A thin band that lies on something, such as the line along a shell
    Band,
    /// An outline, and a wash that doesn't quite fit into it
    Round,
    /// Only the wash
    Wash,
    /// Only the outline: what shines by itself stays paper
    Bare,
    /// Drawn elsewhere, or not at all
    Skip,
}
#[derive(Clone, Copy, Debug)]
pub struct Part { pub way: Way, pub tone: f64, pub red: bool, pub hard: bool, /** from one side to the other at the beginning, in meters. Marks on it are measured by this, or they would swim when it breathes */ pub size: f64, /** half of how thick a limb is at the beginning, for the same reason */ pub thick: f64 }
/// How everybody and everything is painted. Decided once for the whole film, so nobody changes in the middle of it.
pub struct Cast { actors: Vec<Vec<Part>>, props: Vec<Vec<Part>> }

const NONE: Part = Part { way: Way::Skip, tone: 0.0, red: false, hard: false, size: 1.0, thick: 1.0 };
impl Cast {
    pub fn new(stage: &dyn Stage) -> Cast {
        let (state, ramps) = (stage.at(0.0), Ramps::new(stage, &Palette::of(Time::Day)));
        let color = |p: &Patch| ramps.of(p.mat, p.tint)[2];
        // Nobody should be as dark as their neighbor in the picture if it can be helped
        let mains: Vec<V3> = state.actors.iter().map(|a| g_draw::portrait(&ramps, &a.patches)).collect();
        let mut order: Vec<usize> = (0..mains.len()).collect();
        order.sort_by(|a, b| gray(mains[*a]).total_cmp(&gray(mains[*b])));
        let mut own: Vec<usize> = mains.iter().map(|c| tone(*c)).collect();
        for w in order.windows(2) { if own[w[0]] == own[w[1]] && own[w[1]] < 2 && mains.len() < 4 { own[w[1]] += 1; } }
        if let [a, b] = order[..] { if own[a] == own[b] { own[a] = 1; } }
        let actors = state.actors.iter().enumerate().map(|(i, a)| {
            let face: Vec<_> = a.eyes.iter().map(|e| e.patches.clone()).chain(a.mouths.iter().map(|m| m.patches.clone())).collect();
            a.patches.iter().enumerate().map(|(n, p)| {
                if face.iter().any(|r| r.contains(&n)) { return NONE; }
                let c = tone(color(p));
                part(p, TONES[if c == tone(mains[i]) { own[i] } else { c }], a.body == Body::Built, false)
            }).collect()
        }).collect();
        let props = state.props.iter().enumerate().map(|(i, h)| h.patches.iter().map(|p| part(p, TONES[tone(color(p))], true, i == 0)).collect()).collect();
        Cast { actors, props }
    }
    pub fn of(&self, who: Who, patch: usize) -> Part {
        match who { Who::Actor(i) => self.actors.get(i), Who::Prop(i) => self.props.get(i), _ => None }.and_then(|p| p.get(patch)).copied().unwrap_or(NONE)
    }
    fn size(&self) -> [u32; 2] { [self.actors.iter().chain(&self.props).map(|p| p.len()).max().unwrap_or(0).clamp(32, 8192) as u32, (1 + self.actors.len() + self.props.len()).min(8192) as u32] }
}
/// Middle and radius of a patch
pub fn ball(p: &Patch) -> (V3, f64) {
    let c = mul(p.p.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / p.p.len().max(1) as f64);
    (c, p.p.iter().map(|q| len(sub(*q, c))).fold(0.0, f64::max))
}
/// A part by its shape and what it is made of
fn part(p: &Patch, tone: f64, built: bool, red: bool) -> Part {
    let wide = |j: usize| (1..p.nu).map(|i| len(sub(p.p[j * p.nu + i], p.p[j * p.nu + i - 1]))).sum::<f64>();
    let long = |line: &[V3]| line.windows(2).map(|w| len(sub(w[1], w[0]))).sum::<f64>();
    let hard = built || BUILT.contains(&p.mat);
    let way = match (&p.spine, p.mat) {
        (_, Mat::Light) => Way::Bare,
        (Some((line, rad)), _) if long(line) > 2.6 * rad.iter().copied().fold(0.0, f64::max) && (tone > 0.2 || hard) => Way::Stroke,
        (_, Mat::Cloth) => Way::Wash,
        (None, Mat::Spot) if p.nu < 9 && p.nv > 12 && long(&(0..p.nv).map(|j| p.p[j * p.nu + p.nu / 2]).collect::<Vec<_>>()) > 5.0 * wide(p.nv / 2) => Way::Band,
        (None, Mat::Spot | Mat::Blush) => Way::Wash,
        _ => Way::Round,
    };
    Part { way, tone: match p.mat { Mat::Metal => 0.85, Mat::Spot => (tone + 0.25).min(0.8), _ => tone }, red, hard, size: (2.0 * ball(p).1).max(1e-3), thick: p.spine.as_ref().map_or(1.0, |s| s.1.iter().copied().fold(1e-3, f64::max)) }
}

/// What the shaders have to know about every part, and about the moment: one row for each actor and prop, after a row of its own for everything else
pub struct Table { pub tex: Tex, w: u32, h: u32, data: Vec<[f32; 4]> }
impl Table {
    pub fn new(gpu: &Gpu, cast: &Cast) -> Table {
        let [w, h] = cast.size();
        Table { tex: gpu.texture(w, h, TextureFormat::Rgba32Float, TexOpts::default()), w, h, data: vec![[0.0; 4]; (w * h) as usize] }
    }
    pub fn clear(&mut self, moment: &[[f64; 4]]) { self.data.fill([0.0; 4]); for (to, m) in self.data.iter_mut().zip(moment) { *to = m.map(|x| x as f32); } }
    /// `row` counts actors, then props
    pub fn set(&mut self, row: usize, patch: usize, v: [f64; 4]) {
        if patch < self.w as usize && row + 1 < self.h as usize { self.data[(row + 1) * self.w as usize + patch] = v.map(|x| x as f32); }
    }
    pub fn send(&self, gpu: &Gpu) {
        gpu.queue.write_texture(self.tex.texture.as_image_copy(), bytemuck::cast_slice(&self.data), TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.w * 16), rows_per_image: Some(self.h) }, Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 });
    }
}
