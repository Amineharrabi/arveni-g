//! The light and color rules looks share: palettes for each time of day, five-step ramps, and the WGSL that uses them.
use crate::gpu::Gpu;
use arveni::model::{Cover, Film, LandForm, Moon, Species, Time};
use bytemuck::{Pod, Zeroable};
use g_core::*;
use wgpu::{Buffer, BufferDescriptor, BufferUsages};

/// Five steps from deep shadow to full light, the way a painter mixes a color
pub type Ramp = [V3; 5];

/// Mix a ramp around a base color. Shadows lean toward `shadow` by `depth`, lights toward `light` by `glare`. 1 is normal for both.
pub fn ramp_from(base: V3, shadow: V3, light: V3, depth: f64, glare: f64) -> Ramp {
    let shadow = mul(shadow, clamp(gray(base) / gray(shadow).max(1e-3), 0.3, 1.0)); // the shadow of something dark is not lighter than the thing
    [mix3(mul(base, 0.34), shadow, 0.5 * depth), mix3(mul(base, 0.66), shadow, 0.26 * depth), base, mix3(base, light, 0.42 * glare), mix3(base, light, 0.78 * glare)]
}
fn gray(c: V3) -> f64 { c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11 }

/// Sky colors from the horizon up. `rise` and `full` say between which elevations each next color comes in.
#[derive(Clone, Debug)]
pub struct SkyColors {
    pub steps: [V3; 5], pub rise: [f64; 4], pub full: [f64; 4],
    /// What the sky is multiplied by on the side away from the sun, and how much
    pub away: V3, pub away_amount: f64,
    /// Light around the sun or moon, and its strength
    pub glow: V3, pub glow_amount: f64,
    /// The sun or moon itself, and its size as an angle
    pub disc: V3, pub disc_size: f64,
    /// Clouds: where light hits them, where it doesn't, and close to the sun
    pub cloud_lit: V3, pub cloud_dark: V3, pub cloud_glow: V3,
    /// A low sun lights clouds from below
    pub cloud_from_below: bool,
    pub star: V3,
}

/// How strong each part of the light is
#[derive(Clone, Debug)]
pub struct Lamp { pub floor: f64, pub fill: f64, pub key: f64, pub rim: f64, /** sun shining through leaves and grass */ pub through: f64 }

/// Everything a time of day decides. Start from [`Palette::of`] and change what your look wants different.
#[derive(Clone, Debug)]
pub struct Palette {
    pub shadow: V3, pub light: V3,
    /// How far shadows lean toward `shadow`, and lights toward `light`. 1 is normal.
    pub depth: f64, pub glare: f64,
    /// Colors as they look in this light, by material. `Bark` and `Leaf` are the oak's.
    pub base: [V3; MATS],
    /// Leaf and bark of oak, pine and birch
    pub trees: [(V3, V3); 3],
    /// Ramps mixed by hand. They replace the automatic ones.
    pub mixed: Vec<(Mat, Ramp)>,
    /// What this light does to a daylight color: fade it toward gray, then multiply
    pub fade: f64, pub veil: V3,
    pub lamp: Lamp,
    pub sky: SkyColors,
    /// Deep water, how much of it shows through the reflection, and sparkles on it
    pub sea: V3, pub sea_amount: f64, pub glint: V3,
    /// How much air there is: haze per meter
    pub haze: f64,
    /// The white of an eye never gets darker than this. With the light behind somebody nothing else would show where they look.
    pub eyes: f64,
}

/// The ground in the light of one hour, as four colors to paint with. Any look may ask for it.
#[derive(Clone, Copy, Debug)]
pub struct Soil {
    /// Facing the light, lit as level ground is, and in shadow or turned away. Between `ground` and `shade` there is always a clear step.
    pub lit: V3, pub ground: V3, pub shade: V3,
    /// Level ground where it reaches the horizon
    pub far: V3,
    mid: V3, deep: V3,
}
impl Soil {
    pub fn of(cover: Cover, time: Time) -> Soil {
        let p = Palette::of(time);
        let mix = |[lit, ground, shade, deep]: [&str; 4]| { let (ground, shade) = (hex(ground), hex(shade)); Soil { lit: hex(lit), ground, shade, far: mix3(ground, p.sky.steps[0], 0.5), mid: mix3(shade, ground, 0.45), deep: hex(deep) } };
        match (cover, time) {
            (Cover::Grass, _) => { let r = p.ramp(p.base[Mat::Grass as usize]); Soil { lit: r[4], ground: r[3], shade: r[1], far: mix3(r[3], p.sky.steps[0], 0.5), mid: r[2], deep: r[0] } }
            (Cover::Sand, Time::Dawn) => mix(["#ffe3b0", "#eac092", "#a88896", "#6b5b80"]),
            (Cover::Sand, Time::Day) => mix(["#f6dfa9", "#dcb67a", "#a47c63", "#64485a"]),
            (Cover::Sand, Time::Dusk) => mix(["#ffc684", "#e39a63", "#8c5a66", "#4a3052"]),
            (Cover::Sand, Time::Night) => mix(["#98a4c4", "#6c7899", "#353f66", "#161c38"]),
            (Cover::Snow, Time::Dawn) => mix(["#fff3e0", "#f6dcd4", "#a9a8d2", "#6c6fab"]),
            (Cover::Snow, Time::Day) => mix(["#ffffff", "#f1f5fa", "#9fb0d6", "#6279b0"]),
            (Cover::Snow, Time::Dusk) => mix(["#ffe0bf", "#f0c3b0", "#8a86b8", "#4d4d85"]),
            (Cover::Snow, Time::Night) => mix(["#b9cdf2", "#8fa6d6", "#43568f", "#212d5c"]),
        }
    }
    /// The ground of a film. Fog lies on it and makes it paler everywhere, or whoever stands in thick fog would stand on a dark block.
    pub fn here(stage: &dyn Stage) -> Soil {
        let (film, time) = (stage.film(), stage.sky().time);
        let (mut s, air) = (Soil::of(stage.cover(), time), Palette::of(time).sky.steps[0]);
        // The dark bands of a green plain have to show in poor light too
        if stage.cover() == Cover::Grass && film.place.land.form != LandForm::Hill { s.deep = mul(s.deep, 0.72); }
        for c in [&mut s.lit, &mut s.ground, &mut s.shade, &mut s.far, &mut s.mid, &mut s.deep] { *c = mix3(*c, air, 0.35 * soft_light(film)); }
        s
    }
    pub fn ramp(&self) -> Ramp { [self.deep, self.shade, self.mid, self.ground, self.lit] }
}

/// Colors of characters and other painted things in plain daylight
fn daylight(m: Mat) -> &'static str {
    match m {
        Mat::Skin => "#ee6a4d", Mat::Spot => "#b8423f", Mat::Blush => "#f4866a", Mat::Sucker => "#ffd3b0", Mat::Eye => "#fff3dc", Mat::Iris => "#e2a03c",
        Mat::Pupil => "#1c1428", Mat::Glint => "#ffffff", Mat::Line => "#4a1a2c", Mat::Felt => "#2c3660", Mat::Band => "#f0dcb4", Mat::Lining => "#191a30",
        Mat::Plain => "#e9e2d3", Mat::Wood => "#b07a45", Mat::Metal => "#8b939c", Mat::Cloth => "#f0e3c6", Mat::Glass => "#b9dbe6", Mat::Stone => "#9b968c", Mat::Light => "#ffc861",
        _ => "#ffffff",
    }
}

impl Palette {
    pub fn of(time: Time) -> Palette {
        // grass, sea, headland, flower, title; then leaf and bark of oak, pine and birch
        let p = |shadow, light, glare, fade, veil, natural: [&str; 5], trees: [[&str; 2]; 3], lamp, sky, sea, sea_amount, glint, haze| {
            let mut p = Palette { shadow: hex(shadow), light: hex(light), depth: 1.0, glare, base: [[1.0; 3]; MATS], trees: trees.map(|t| (hex(t[0]), hex(t[1]))), mixed: Vec::new(), fade, veil, lamp, sky, sea: hex(sea), sea_amount, glint: hex(glint), haze, eyes: 0.0 };
            for m in Mat::ALL { p.base[m as usize] = p.lit(hex(daylight(m))); }
            for (m, c) in [Mat::Grass, Mat::Sea, Mat::Headland, Mat::Flower, Mat::Title].into_iter().zip(natural) { p.base[m as usize] = hex(c); }
            (p.base[Mat::Leaf as usize], p.base[Mat::Bark as usize]) = p.trees[0];
            p
        };
        let lamp = |floor, fill, key, rim, through| Lamp { floor, fill, key, rim, through };
        match time {
            Time::Dusk => p("#2b2f5e", "#ffd27a", 1.0, 0.0, [1.0; 3],
                ["#6d8743", "#8d86ac", "#8a76a2", "#f7d9c0", "#fff1d0"], [["#66803a", "#7a5140"], ["#47703f", "#74503f"], ["#8a9640", "#d8bfa6"]],
                lamp(0.07, 0.2, 0.6, 0.6, 0.3),
                SkyColors {
                    steps: [[0.99, 0.75, 0.49], [0.95, 0.56, 0.45], [0.71, 0.43, 0.56], [0.36, 0.33, 0.57], [0.19, 0.23, 0.45]],
                    rise: [0.02, 0.13, 0.3, 0.6], full: [0.17, 0.36, 0.66, 1.15],
                    away: [0.8, 0.83, 1.06], away_amount: 0.55, glow: [1.0, 0.83, 0.5], glow_amount: 0.95, disc: [1.0, 0.95, 0.76], disc_size: 0.068,
                    cloud_lit: [0.98, 0.62, 0.5], cloud_dark: [0.56, 0.42, 0.62], cloud_glow: [1.0, 0.86, 0.6], cloud_from_below: true, star: [1.0, 0.95, 0.86],
                }, "#4c548c", 0.38, "#ffd485", 0.0026),
            Time::Dawn => p("#514c86", "#ffe2ac", 0.9, 0.0, [1.02, 0.98, 1.0],
                ["#84a05c", "#a6a9cc", "#a99bc2", "#fff0ee", "#fffaf0"], [["#7a9a52", "#85604f"], ["#5b8a5c", "#7e5c4e"], ["#a3b45c", "#ecd9cc"]],
                lamp(0.1, 0.23, 0.56, 0.5, 0.26),
                SkyColors {
                    steps: [[1.0, 0.87, 0.66], [0.99, 0.75, 0.68], [0.88, 0.67, 0.77], [0.64, 0.62, 0.82], [0.43, 0.51, 0.77]],
                    rise: [0.01, 0.11, 0.27, 0.55], full: [0.15, 0.33, 0.62, 1.15],
                    away: [0.86, 0.9, 1.05], away_amount: 0.5, glow: [1.0, 0.9, 0.64], glow_amount: 0.9, disc: [1.0, 0.97, 0.84], disc_size: 0.06,
                    cloud_lit: [1.0, 0.78, 0.74], cloud_dark: [0.72, 0.62, 0.8], cloud_glow: [1.0, 0.92, 0.74], cloud_from_below: true, star: [1.0, 0.98, 0.94],
                }, "#7583b8", 0.4, "#ffe9b8", 0.0032),
            Time::Day => p("#2f4d80", "#fff0b4", 0.74, 0.0, [1.0; 3],
                ["#6f9f45", "#5fa9bd", "#7f9fb0", "#fff6ee", "#fffdf5"], [["#5a8c3a", "#8c6549"], ["#3f7a4c", "#7f5b45"], ["#8cab45", "#efe7d8"]],
                lamp(0.09, 0.18, 0.54, 0.22, 0.12),
                SkyColors {
                    steps: [[0.83, 0.92, 0.95], [0.62, 0.82, 0.93], [0.4, 0.66, 0.88], [0.25, 0.5, 0.8], [0.15, 0.36, 0.68]],
                    rise: [0.0, 0.1, 0.28, 0.6], full: [0.14, 0.34, 0.66, 1.2],
                    away: [0.93, 0.97, 1.0], away_amount: 0.3, glow: [1.0, 0.98, 0.88], glow_amount: 0.75, disc: [1.0, 1.0, 0.95], disc_size: 0.055,
                    cloud_lit: [1.0, 0.99, 0.96], cloud_dark: [0.68, 0.78, 0.9], cloud_glow: [1.0, 0.99, 0.94], cloud_from_below: false, star: [1.0; 3],
                }, "#2f8db0", 0.62, "#f4fbff", 0.0018),
            // Moonlight: cool and quiet, but every color can still be told apart
            Time::Night => p("#1e295c", "#b4ccff", 0.66, 0.16, [0.74, 0.77, 1.0],
                ["#2f5a5e", "#2c4a80", "#30477a", "#c4d2f6", "#f6eccf"], [["#2f5e58", "#4b4a68"], ["#23504f", "#46465f"], ["#47756a", "#a3b0cc"]],
                lamp(0.14, 0.2, 0.58, 0.5, 0.12),
                SkyColors {
                    steps: [[0.3, 0.44, 0.64], [0.2, 0.32, 0.56], [0.12, 0.21, 0.45], [0.075, 0.14, 0.34], [0.045, 0.09, 0.25]],
                    rise: [0.0, 0.1, 0.28, 0.6], full: [0.16, 0.38, 0.7, 1.2],
                    away: [0.78, 0.8, 0.9], away_amount: 0.5, glow: [0.62, 0.76, 0.95], glow_amount: 0.5, disc: [0.99, 0.96, 0.86], disc_size: 0.05,
                    cloud_lit: [0.42, 0.54, 0.76], cloud_dark: [0.15, 0.22, 0.43], cloud_glow: [0.7, 0.8, 0.95], cloud_from_below: false, star: [0.93, 0.95, 1.0],
                }, "#122a58", 0.38, "#d8e6ff", 0.0024),
        }
    }
    /// The palette of a film: its hour, what lies on its ground, and where its light stands
    pub fn here(stage: &dyn Stage) -> Palette {
        let mut p = Palette::of(stage.sky().time);
        // A green hill in clear air has the plain colors of its hour
        let place = &stage.film().place;
        if (stage.cover(), place.land.form) != (Cover::Grass, LandForm::Hill) || place.fog > 0.0 { p.mixed.push((Mat::Grass, Soil::here(stage).ramp())); }
        if stage.sky().behind { p.lamp = Lamp { floor: 0.05, fill: 0.1, key: 0.22, rim: 1.0, through: p.lamp.through }; p.eyes = 0.45; }
        // Where fog glows all around, nothing stays as dark as in clear air
        p.lamp.floor += soft_light(stage.film()) * if stage.sky().behind { 0.26 } else { 0.07 };
        // A pale title on a pale color could not be read
        if let Some(c) = stage.plain() { if gray(c) > 0.45 { p.base[Mat::Title as usize] = mul(c, 0.24); } }
        p
    }
    /// How a color that was chosen in daylight looks in this light
    pub fn lit(&self, c: V3) -> V3 { let g = gray(c); std::array::from_fn(|i| clamp01(mix(c[i], g, self.fade) * self.veil[i])) }
    pub fn set(&mut self, mat: Mat, color: &str) -> &mut Self {
        self.base[mat as usize] = hex(color);
        match mat { Mat::Leaf => self.trees[0].0 = hex(color), Mat::Bark => self.trees[0].1 = hex(color), _ => {} }
        self
    }
    pub fn ramp(&self, base: V3) -> Ramp { ramp_from(base, self.shadow, self.light, self.depth, self.glare) }

    /// Every ramp of one color set
    fn dress(&self, tint: &Tint) -> [Ramp; MATS] {
        let mut base = self.base;
        let mut put = |m: Mat, c: V3| base[m as usize] = self.lit(c);
        if let Some(s) = tint.skin {
            // The rest of the body follows from its skin, so a teal body has no red spots
            put(Mat::Skin, s);
            put(Mat::Spot, [s[0] * 0.77, s[1] * 0.63, s[2] * 0.82]);
            put(Mat::Blush, mix3(s, [1.0, 0.62, 0.56], 0.38));
            put(Mat::Sucker, mix3(s, [1.0, 0.93, 0.8], 0.76));
            put(Mat::Line, mix3(mul(s, 0.25), [0.29, 0.1, 0.17], 0.6));
        }
        if let Some(f) = tint.felt { put(Mat::Felt, f); put(Mat::Lining, mix3(mul(f, 0.35), [0.1, 0.1, 0.19], 0.6)); }
        if let Some(b) = tint.band { put(Mat::Band, b); }
        if let Some(c) = tint.paint { for m in BUILT { put(m, c); } }
        if let Some(c) = tint.eye { put(Mat::Eye, c); put(Mat::Light, c); }
        if let Some(c) = tint.mark { put(Mat::Pupil, c); put(Mat::Line, c); }
        let mut out = base.map(|b| self.ramp(b));
        for (m, r) in &self.mixed { out[*m as usize] = *r; }
        // Drawn features stay flat, and whites never go black
        for m in [Mat::Pupil, Mat::Glint, Mat::Line] { out[m as usize] = [base[m as usize]; 5]; }
        out[Mat::Eye as usize][0] = out[Mat::Eye as usize][1];
        for c in &mut out[Mat::Eye as usize] { let g = gray(*c); if g < self.eyes { *c = mix3(*c, [1.0; 3], (self.eyes - g) / (1.0 - g)); } }
        out
    }
}

/// Which color set a kind of tree uses. They are stored after the ones characters bring.
pub fn tree_tint(stage: &dyn Stage, species: Species) -> u8 { (stage.tints().len().clamp(1, 253) + species as usize) as u8 }

/// All ramps of a film, by color set and material. The same numbers go to the shaders.
#[derive(Clone, Debug)]
pub struct Ramps { pub sets: Vec<[Ramp; MATS]> }
impl Ramps {
    pub fn new(stage: &dyn Stage, p: &Palette) -> Ramps {
        let mut sets: Vec<_> = stage.tints().iter().take(253).map(|t| p.dress(t)).collect();
        if sets.is_empty() { sets.push(p.dress(&Tint::default())); }
        for (leaf, bark) in p.trees {
            let mut set = sets[0];
            for (m, own, oak) in [(Mat::Leaf, leaf, p.trees[0].0), (Mat::Bark, bark, p.trees[0].1)] {
                // A look that mixed its leaves by hand keeps that mix, shifted toward the species
                set[m as usize] = match p.mixed.iter().find(|x| x.0 == m) {
                    Some((_, r)) => std::array::from_fn(|k| mad(r[k], sub(own, oak), [0.35, 0.65, 1.0, 0.8, 0.45][k]).map(clamp01)),
                    None => p.ramp(own),
                };
            }
            sets.push(set);
        }
        Ramps { sets }
    }
    pub fn of(&self, mat: Mat, tint: u8) -> &Ramp { &self.sets[(tint as usize).min(self.sets.len() - 1)][mat as usize] }
    /// The same as `ramp` in WGSL
    pub fn color(&self, mat: Mat, tint: u8, light: f64) -> V3 {
        let x = clamp01(light) * 4.0;
        let i = (x as usize).min(3);
        let r = self.of(mat, tint);
        mix3(r[i], r[i + 1], smooth(0.0, 1.0, x - i as f64))
    }
    pub fn upload(&self, gpu: &Gpu) -> Buffer {
        let data: Vec<f32> = self.sets.iter().flatten().flatten().flat_map(|c| [c[0] as f32, c[1] as f32, c[2] as f32, 1.0]).collect();
        let b = gpu.device.create_buffer(&BufferDescriptor { label: None, size: data.len() as u64 * 4, usage: BufferUsages::STORAGE | BufferUsages::COPY_DST, mapped_at_creation: false });
        gpu.write(&b, &data);
        b
    }
}

/// Direction in the sky from azimuth and elevation, as in [`SkyState`]
pub fn aim(az: f64, el: f64) -> V3 { [az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()] }

/// What the shaders know about this moment. The first six vectors sit where the prototype had them; `extra` belongs to the look.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Scene {
    pub vp: [f32; 16], pub light: [f32; 16],
    /// xyz, and: film time, lens (1 / tan(fov / 2)), aspect
    pub eye: [f32; 4], pub sun: [f32; 4], pub key: [f32; 4],
    /// Width, height, and one over each
    pub size: [f32; 4],
    pub extra: [f32; 4],
    pub forward: [f32; 4],
    /// Floor, fill, key, rim
    pub lamp: [f32; 4],
    /// Haze per meter, where haze starts, light through leaves, sea or not
    pub air: [f32; 4],
    /// Shadow map: meters per pixel, meters deep. Then the disc (0 sun, 1 crescent, 2 full moon) and the number of clouds.
    pub map: [f32; 4],
    pub rise: [f32; 4], pub full: [f32; 4],
    pub sky: [[f32; 4]; 5],
    pub away: [f32; 4], pub glow: [f32; 4], pub disc: [f32; 4],
    pub sea: [f32; 4], pub glint: [f32; 4],
    /// Colors; w is 1 when the clouds are lit from above, -1 from below
    pub cloud_lit: [f32; 4], pub cloud_dark: [f32; 4], pub cloud_glow: [f32; 4],
    /// Azimuth, elevation, width, height
    pub clouds: [[f32; 4]; 12],
    /// The birch's color set, whose bark has marks. How high we are above the plain that reaches the horizon. How much fog, and where it starts.
    pub tags: [f32; 4],
    /// The one color there is instead of a landscape, and 1 on a flat page or 2 in a place that is nothing
    pub page: [f32; 4],
    /// The ground: 0 hill, 1 flat, 2 dunes; 0 grass, 1 sand, 2 snow. Then 1 if the light is behind whoever we look at, and how far fog washes shadows out.
    pub place: [f32; 4],
    /// Ripples: waves per meter in x and z, their tilt, or all 0
    pub waves: [f32; 4],
}
/// Fog sends the light from everywhere: shadows go pale in it, 0 to 1
fn soft_light(film: &Film) -> f64 { 0.85 * smooth(0.0, 1.0, film.place.fog) }
fn f4(v: V3, w: f64) -> [f32; 4] { [v[0] as f32, v[1] as f32, v[2] as f32, w as f32] }
impl Scene {
    pub fn new(stage: &dyn Stage, p: &Palette, cam: &Cam, t: f64, size: [u32; 2], light: &Light) -> Scene {
        let (s, k, film) = (stage.sky(), &p.sky, stage.film());
        let m = |m: &M4| m.map(|x| x as f32);
        let four = |v: [f64; 4]| v.map(|x| x as f32);
        let mut clouds = [[0.0; 4]; 12];
        for (o, c) in clouds.iter_mut().zip(&s.clouds) { *o = four([c.az, c.el, c.w, c.h]); }
        let disc = match (s.time, s.moon) { (Time::Night, Moon::Crescent) => 1.0, (Time::Night, Moon::Full) => 2.0, _ => 0.0 };
        let above = if k.cloud_from_below { -1.0 } else { 1.0 };
        let land = &film.place.land;
        // The hill's plain is so far down that nobody can tell how far, and its waves were drawn for this height
        let high = if land.form == LandForm::Hill { 14.0 } else { (cam.eye[1] - stage.level()).max(0.1) };
        let waves = stage.ripples().map_or([0.0; 4], |r| [r.across[0] / r.long, r.across[2] / r.long, r.tilt, 0.0]);
        let plain = stage.plain();
        Scene {
            vp: m(&cam.vp), light: m(&light.m), eye: f4(cam.eye, t), sun: f4(s.light, cam.s), key: f4(s.key, cam.aspect),
            size: [size[0] as f32, size[1] as f32, 1.0 / size[0] as f32, 1.0 / size[1] as f32], extra: [0.0; 4], forward: f4(cam.f, 0.0),
            lamp: four([p.lamp.floor, p.lamp.fill, p.lamp.key, p.lamp.rim]), air: four([if plain.is_some() { 0.0 } else { p.haze }, 14.0, p.lamp.through, if film.place.sea { 1.0 } else { 0.0 }]),
            map: four([light.texel, light.deep, disc, s.clouds.len().min(12) as f64]), rise: four(k.rise), full: four(k.full), sky: k.steps.map(|c| f4(c, 1.0)),
            away: f4(k.away, k.away_amount), glow: f4(k.glow, k.glow_amount), disc: f4(k.disc, k.disc_size), sea: f4(p.sea, p.sea_amount), glint: f4(p.glint, 1.0),
            cloud_lit: f4(k.cloud_lit, above), cloud_dark: f4(k.cloud_dark, above), cloud_glow: f4(k.cloud_glow, above), clouds, tags: four([tree_tint(stage, Species::Birch) as f64, high, film.place.fog, 0.0]),
            page: plain.map_or([0.0; 4], |c| f4(c, 2.0)), place: four([land.form as u8 as f64, land.of as u8 as f64, s.behind as u8 as f64, soft_light(film)]), waves: four(waves),
        }
    }
    pub const FLOATS: usize = std::mem::size_of::<Scene>() / 4;
    /// Where `extra` starts, in bytes, for looks that change only that
    pub const EXTRA: u64 = 48 * 4;
    pub fn floats(&self) -> &[f32] { bytemuck::cast_slice(std::slice::from_ref(self)) }
}

/// The light's own view of the world
#[derive(Clone, Copy, Debug)]
pub struct Light { pub m: M4, /** meters per shadow map pixel */ pub texel: f64, /** meters from its near side to its far side */ pub deep: f64 }

/// Needs bindings 0 to 3 of group 0: the [`Scene`], the ramps (`Ramps::upload`), the shadow map and its comparison sampler.
/// A pipeline only has to bind what its entry points use.
pub const SCENE: &str = "
const M_GRASS = 0; const M_LEAF = 1; const M_BARK = 2; const M_SKIN = 3; const M_SPOT = 4; const M_BLUSH = 5; const M_SUCKER = 6; const M_EYE = 7; const M_IRIS = 8; const M_PUPIL = 9;
const M_GLINT = 10; const M_LINE = 11; const M_FELT = 12; const M_BAND = 13; const M_LINING = 14; const M_SEA = 15; const M_HEADLAND = 16; const M_FLOWER = 17; const M_TITLE = 18;
const M_PLAIN = 19; const M_WOOD = 20; const M_METAL = 21; const M_CLOTH = 22; const M_GLASS = 23; const M_STONE = 24; const M_LIGHT = 25;
const MATS = 26;
struct Scene {
  vp: mat4x4f, light: mat4x4f, eye: vec4f, sun: vec4f, key: vec4f, size: vec4f, extra: vec4f, forward: vec4f,
  lamp: vec4f, air: vec4f, map: vec4f, rise: vec4f, full: vec4f, sky: array<vec4f, 5>, away: vec4f, glow: vec4f, disc: vec4f, sea: vec4f, glint: vec4f,
  cloudLit: vec4f, cloudDark: vec4f, cloudGlow: vec4f, clouds: array<vec4f, 12>, tags: vec4f, page: vec4f, place: vec4f, waves: vec4f,
};
@group(0) @binding(0) var<uniform> S: Scene;
@group(0) @binding(1) var<storage, read> R: array<vec4f>;
@group(0) @binding(2) var shadowMap: texture_depth_2d;
@group(0) @binding(3) var shadowSampler: sampler_comparison;

// A material code is mat + 32 * tint
fn matOf(code: f32) -> i32 { return i32(code + 0.5) & 31; }
fn tintOf(code: f32) -> i32 { return i32(code + 0.5) >> 5u; }

// Whole number arithmetic is the same on every card. The usual fract(sin(x) * 43758.5) is not: two sides of one
// cell can round differently and get unrelated values, which shows as tiles.
fn cell(p: vec2i) -> f32 {
  var v = bitcast<vec2u>(p) * 1664525u + 1013904223u; v.x += v.y * 1664525u; v.y += v.x * 1664525u;
  v ^= v >> vec2u(16u); v.x += v.y * 1664525u; v.y += v.x * 1664525u; v ^= v >> vec2u(16u);
  return f32(v.x >> 8u) / 16777216.0;
}
// Any number to one from 0 to 1. Numbers within 1/256 of each other can share a value.
fn hash2(p: vec2f) -> f32 { return cell(vec2i(floor(p * 256.0))); }
fn hash1(n: f32) -> f32 { return hash2(vec2f(n, 0.0)); }
fn vnoise(p: vec2f) -> f32 {
  let c = floor(p); let i = vec2i(c); let f = p - c; let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(cell(i), cell(i + vec2i(1, 0)), u.x), mix(cell(i + vec2i(0, 1)), cell(i + vec2i(1, 1)), u.x), u.y);
}
fn fbm2(p: vec2f) -> f32 { return vnoise(p) * 0.55 + vnoise(p * 2.03 + 7.1) * 0.29 + vnoise(p * 4.1 + 3.7) * 0.16; }

fn ramp(code: f32, l: f32) -> vec3f {
  let x = clamp(l, 0.0, 1.0) * 4.0; let i = min(3.0, floor(x));
  let tint = min(tintOf(code), i32(arrayLength(&R)) / (MATS * 5) - 1); let k = (tint * MATS + matOf(code)) * 5 + i32(i);
  return mix(R[k].rgb, R[k + 1].rgb, smoothstep(0.0, 1.0, x - i));
}

// 1 in the light, 0 in shadow. The samples spread along the surface itself, so wide ones don't shade it by accident.
// Pass a zero normal for things without a clear surface, such as leaves.
fn shadowOn(p: vec3f, n: vec3f, spread: f32) -> f32 {
  let q = S.light * vec4f(p, 1.0); let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
  let edge = max(abs(q.x), abs(q.y));
  if (edge >= 1.0 || q.z <= 0.0 || q.z >= 1.0) { return 1.0; }
  let half_ = S.map.x * 2048.0; let T = transpose(mat3x3f(S.light[0].xyz, S.light[1].xyz, S.light[2].xyz));
  let away = -dot(n, T[2]) * S.map.y;
  let slope = clamp(vec2f(dot(n, T[0]), dot(n, T[1])) * half_ / max(away, 0.1), vec2f(-8.0), vec2f(8.0));
  let gap = max(spread * 0.0062 / S.map.x, 0.8); // in map pixels
  let bias = select(0.03 + 0.8 * S.map.x * (1.0 + length(slope)), 0.1, dot(n, n) < 0.01);
  var s = 0.0;
  for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
    let o = vec2f(f32(x), f32(y)) * gap; let w = (3.0 - abs(f32(x))) * (3.0 - abs(f32(y)));
    let z = q.z + (dot(o * vec2f(1.0, -1.0) * S.map.x, slope) - bias) / S.map.y;
    s += w * textureSampleCompareLevel(shadowMap, shadowSampler, uv + o / 4096.0, z);
  } }
  return mix(s / 81.0, 1.0, smoothstep(0.9, 1.0, edge));
}
fn shadowAt(p: vec3f, spread: f32) -> f32 { return shadowOn(p, vec3f(0.0), spread); }

// How bright a surface reads, 0 to 1. The sun is often low, so form comes from the cheated key light.
fn lightAt(p: vec3f, n0: vec3f, code: f32, spread: f32) -> f32 { return lightOver(p, n0, n0, code, spread); }
// The same for a surface with a fine pattern in its normal `n0`. `smooth_` is the one without it: shadows fall on that, or their edges would fray.
fn lightOver(p: vec3f, n0: vec3f, smooth_: vec3f, code: f32, spread: f32) -> f32 {
  let m = matOf(code); let v = normalize(S.eye.xyz - p); let n = select(-n0, n0, dot(n0, v) > -0.15);
  let toSun = dot(n, S.sun.xyz); var sh: f32;
  // Leaves let light through. Round things catch it a little past their edge, which gives them a warm side when the sun is low.
  if (m == M_LEAF) { sh = shadowOn(p + n * 0.04, vec3f(0.0), spread); }
  else if (m == M_HEADLAND) { sh = smoothstep(-0.05, 0.11, toSun); if (sh > 0.0) { sh *= shadowOn(p + n * 0.02, n, spread); } }
  // A low sun only grazes the hill. The ground is lit until it really turns away, or long shadows would drown in shade.
  else if (m == M_GRASS) { sh = smoothstep(-0.14, -0.02, toSun); if (sh > 0.0) { let g = select(-smooth_, smooth_, dot(n0, v) > -0.15); sh *= shadowOn(p + g * 0.02, normalize(g + S.sun.xyz * 0.45), spread); } }
  else { sh = smoothstep(-0.32, 0.02, toSun); if (sh > 0.0) { sh *= shadowOn(p + n * 0.04, normalize(n + S.sun.xyz * 0.45), spread); } }
  return lightOn(v, n, m, sh, distance(S.eye.xyz, p));
}
// The same without asking what is in the way: `v` points to the viewer, `sh` is 1 in the light and 0 in shadow
fn lightOn(v: vec3f, n: vec3f, m: i32, open: f32, dist: f32) -> f32 {
  let toSun = dot(n, S.sun.xyz); let sh = mix(open, 0.7, S.place.w);
  let wrap = clamp((dot(n, S.key.xyz) + 0.32) / 1.32, 0.0, 1.0);
  var l = S.lamp.x + S.lamp.y * (0.5 + 0.5 * n.y) + S.lamp.z * wrap * mix(0.42, 1.0, sh);
  if (S.place.z > 0.5) {
    // The light is behind: one hot edge on the side it comes from, and it is a line, not a glow. On thin limbs far away it stays two pixels wide.
    if (m == M_TITLE) { return 0.3 + 0.5 * wrap; }
    let nv = max(dot(n, v), 0.0); let wide = clamp(sqrt(50.0 * dist / (S.sun.w * S.size.y)), 0.34, 0.7);
    if (m > M_LEAF) { l += S.lamp.w * smoothstep(wide, wide * 0.6, nv) * smoothstep(0.1, 0.4, dot(n, S.key.xyz)) * mix(0.3, 1.0, sh); }
  } else {
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * max(0.0, toSun * 0.7 + 0.45);
    l += rim * mix(0.12, S.lamp.w, sh);
  }
  // Hard smooth things mirror the light, and the bright sky at their edges
  if (m == M_METAL || m == M_GLASS) {
    let h = max(dot(reflect(-v, n), S.key.xyz), 0.0);
    l = 0.5 + (l - 0.5) * 1.25 - 0.06 + (0.55 * pow(h, 18.0) + 0.16 * pow(h, 4.0)) * mix(0.4, 1.0, sh);
  }
  // Cloth is thin: some of the light comes through from behind
  if (m == M_CLOTH) { l += 0.16 * max(-toSun, 0.0) + 0.05; }
  if (m == M_LEAF || (m == M_GRASS && S.place.y < 0.5)) {
    // Level ground shows us nothing but its tips against the light. All of it would drown the bands.
    l += S.air.z * select(1.0, 0.35, m == M_GRASS && S.place.x > 0.5) * sh * pow(max(dot(-v, S.sun.xyz), 0.0), 3.0);
  }
  return l;
}
// Where the ground is dark by itself, 0 to 1: `Stage::dark` in g-core
fn dark(p: vec3f, n: vec3f) -> f32 {
  if (S.place.x > 1.5) { return smoothstep(0.97, 0.85, n.y); }
  if (S.place.x < 0.5) { return 0.0; }
  let z = p.z + 1.9 * sin(p.x * 0.11 + 1.0) + 0.8 * sin(p.x * 0.29 + 4.0);
  return smoothstep(-6.5, -8.0, z) - smoothstep(-25.0, -30.0, z) + smoothstep(-58.0, -70.0, z) - smoothstep(-130.0, -190.0, z);
}
// How much light that takes away. Pale snow needs a deeper band to show it, and ground that faces away from the light a shallower one.
fn bands(p: vec3f, n: vec3f) -> f32 {
  return -dark(p, n) * select(select(select(0.36, 0.44, S.place.y > 1.5), 0.28, S.place.z > 0.5), 0.2, S.place.x > 1.5);
}
";

macro_rules! fog_wgsl { () => { "
fn fog(amount: f32, clear: f32, dist: f32) -> f32 {
  if (amount <= 0.0) { return 0.0; }
  let deep = max(dist - clear, 0.0); return 1.0 - exp(-0.02 * exp(2.3 * amount) * deep * deep / max(deep + 0.4 * clear, 1e-6));
}
" } }
/// How much fog hides, 0 to 1: [`g_core::fog`] in WGSL, for looks with a scene of their own. It is part of [`SKY`].
pub const FOG: &str = fog_wgsl!();

/// Sky, haze, water, clouds and level ground for every time of day. Goes after [`SCENE`].
pub const SKY: &str = concat!(fog_wgsl!(), "
fn sunAngle(d: vec3f) -> f32 { return acos(clamp(dot(d, S.sun.xyz), -1.0, 1.0)); }
// The air itself: no disc, no clouds
fn skyBase(d: vec3f) -> vec3f {
  let e = asin(clamp(d.y, -1.0, 1.0)); let ang = sunAngle(d);
  var c = S.sky[0].rgb;
  for (var i = 0; i < 4; i++) { c = mix(c, S.sky[i + 1].rgb, smoothstep(S.rise[i], S.full[i], e)); }
  c = mix(c, c * S.away.rgb, (1.0 - exp(-ang * 1.5)) * S.away.w);
  return mix(c, S.glow.rgb, clamp(exp(-ang * 5.2) * S.glow.w, 0.0, 1.0));
}
// The color everything far away goes over into
fn mist(d: vec3f) -> vec3f { return skyBase(normalize(vec3f(d.x, 0.045, d.z))); }
// How much fog hides the sky: a layer 12 m deep, which we look through at an angle
fn skyFog(d: vec3f) -> f32 { return fog(S.tags.z, S.tags.w, 12.0 / max(d.y, 0.001)); }
// With the sun or the moon. Fog never hides these completely.
fn skyColor(d: vec3f) -> vec3f {
  let hid = skyFog(d); let c = mix(skyBase(d), mist(d), hid); let r = S.disc.w; let ang = sunAngle(d); let seen = 1.0 - min(hid, 0.8);
  if (ang > r * 1.15) { return c; }
  if (S.map.z < 0.5) { return mix(c, S.disc.rgb, smoothstep(r * 1.1, r * 0.91, ang) * seen); }
  let right = normalize(cross(S.sun.xyz, vec3f(0.0, 1.0, 0.0))); let up = cross(right, S.sun.xyz);
  let q = vec2f(dot(d, right), dot(d, up)) / sin(r);
  // Its dark seas, roughly where they are
  let o = q + (vec2f(vnoise(q * 3.0), vnoise(q * 3.0 + 9.0)) - 0.5) * 0.22; var seas = 0.0;
  let spots = array<vec3f, 7>(vec3f(-0.3, 0.36, 0.34), vec3f(0.22, 0.4, 0.2), vec3f(0.4, 0.14, 0.25), vec3f(-0.55, -0.02, 0.27), vec3f(-0.22, -0.3, 0.2), vec3f(0.62, -0.08, 0.13), vec3f(0.3, -0.12, 0.15));
  for (var i = 0; i < 7; i++) { seas = max(seas, smoothstep(1.25, 0.65, distance(o, spots[i].xy) / spots[i].z)); }
  let face = S.disc.rgb * mix(vec3f(1.0), vec3f(0.87, 0.88, 0.94), seas) * (1.0 - 0.07 * dot(q, q));
  var m = face;
  if (S.map.z < 1.5) { m = mix(mix(c, face, 0.09), face, smoothstep(0.9, 0.96, length(q - vec2f(0.46, 0.2)))); }
  return mix(c, m, smoothstep(1.02, 0.98, length(q)) * seen);
}
// Things far away take on the color of the air behind them
fn haze(c: vec3f, p: vec3f) -> vec3f { return hazy(c, p, S.tags.z); }
// The same with an own amount of fog, for what shines through it
fn hazy(c: vec3f, p: vec3f, amount: f32) -> vec3f {
  let v = p - S.eye.xyz; let dist = length(v);
  return mix(c, mist(v / dist), mix(1.0 - exp(-max(dist - S.air.y, 0.0) * S.air.x), 1.0, fog(amount, S.tags.w, dist)));
}
// Water for directions below the horizon
fn seaColor(d: vec3f) -> vec3f {
  let mirror = normalize(vec3f(d.x, max(0.02, -d.y * 1.4), d.z));
  let away = acos(clamp(dot(normalize(d.xz), normalize(S.sun.xz + vec2f(1e-4, 0.0))), -1.0, 1.0));
  let c = mix(skyBase(mirror) * vec3f(0.74, 0.74, 0.9), S.sea.rgb, S.sea.w);
  let far = S.tags.y / max(0.002, -d.y); let ripple = vnoise(vec2f(d.x * far * 0.12, far * 0.5 + S.eye.w * 0.6));
  let low = smoothstep(1.1, 0.3, S.sun.y); // a high sun leaves no path on the water
  let sea = mix(c, S.glint.rgb, clamp(smoothstep(0.5, 0.78, ripple) * exp(-away * 9.0) + 0.35 * exp(-away * 12.0), 0.0, 1.0) * mix(0.25, 1.0, low));
  return mix(sea, mist(d), fog(S.tags.z, S.tags.w, far));
}
// How much of the sky is behind a cloud here, for things that clouds should cover
fn clouded(d: vec3f) -> f32 {
  let az = atan2(d.x, -d.z); let el = asin(clamp(d.y, -1.0, 1.0)); var a = 0.0;
  for (var i = 0; i < i32(S.map.w); i++) { let k = S.clouds[i]; a = max(a, smoothstep(1.25, 0.95, length(vec2f((az - k.x) / k.z, (el - k.y) / (k.w * 1.25))))); }
  return a;
}
// What lies beyond the hill when there is no sea: a wide valley going soft in the distance
fn valleyColor(d: vec3f) -> vec3f {
  let far = S.tags.y / max(0.004, -d.y); let q = vec2f(d.x, d.z) * far * 0.012;
  let fold = fbm2(q * vec2f(1.0, 2.2) + 5.0);
  return haze(ramp(0.0, 0.26 + 0.3 * fold), S.eye.xyz + d * (far + 60.0));
}
// Water lies beyond this z on a plain: `Stage::shore` in g-core
fn shore(x: f32) -> f32 { return -40.0 + 3.0 * sin(x * 0.045) + 1.2 * sin(x * 0.13 + 2.0); }
// Is there water? 0 to 1, because the shore is a clean line only if pixels on it are a bit of both
fn wet(d: vec3f) -> f32 {
  if (S.air.w < 0.5 || d.y >= 0.0) { return 0.0; }
  if (S.place.x < 0.5) { return 1.0; }
  let far = S.tags.y / max(0.002, -d.y); let p = S.eye.xyz + d * far;
  let pixel = 2.0 * far * far / (S.tags.y * S.sun.w * S.size.y); // how much ground one of them covers
  return clamp((shore(p.x) - p.z) / pixel + 0.5, 0.0, 1.0);
}
// Dunes behind dunes, counted from the horizon toward us: each is a wide light slope and a narrow dark one
fn duneRow(p: vec3f) -> f32 { return (p.z + 0.3 * p.x + 11.0 * sin(p.x * 0.019 + 0.6) + 5.0 * sin(p.x * 0.047 + 2.0)) / 46.0; }
// A point of the plain that reaches the horizon. `w` says how many rows of dunes fall into one pixel or one stroke.
fn plainAt(p: vec3f, w: f32) -> vec3f {
  let v = S.eye.xyz - p; let dist = length(v);
  var l = lightOn(v / dist, vec3f(0.0, 1.0, 0.0), M_GRASS, 1.0, dist) + bands(p, vec3f(0.0, 1.0, 0.0));
  if (S.place.x > 1.5) {
    let f = fract(duneRow(p));
    let shape = 0.05 * f - 0.2 * smoothstep(0.62, 0.62 + clamp(w, 0.02, 0.3), f) * smoothstep(1.0, 0.94, f);
    l += mix(shape, -0.04, smoothstep(0.3, 0.8, w));
  }
  return haze(ramp(0.0, l), p);
}
// Level ground all the way to the horizon, lit like the ground we stand on, so nobody sees where one becomes the other
fn plainColor(d: vec3f) -> vec3f {
  let p = S.eye.xyz + d * S.tags.y / max(0.002, -d.y);
  return plainAt(p, fwidth(duneRow(p)));
}
// Everything below the horizon that is not solid
fn below(d: vec3f) -> vec3f {
  if (S.place.x < 0.5) { if (S.air.w > 0.5) { return seaColor(d); } return valleyColor(d); }
  let sea = wet(d); var c = plainColor(d);
  if (sea > 0.0) { c = mix(c, seaColor(d), sea); }
  return c;
}
// Where a point lies in the small waves of sand and snow: `Ripples::phase` in g-core
fn ripplePhase(p: vec3f) -> f32 { return dot(S.waves.xy, p.xz) + 0.9 * sin(0.55 * p.x + 1.3 * p.z) + 0.5 * sin(1.9 * p.x - 0.7 * p.z + 2.0); }
// Those waves, by tilting the ground's normal
fn rippled(p: vec3f, n: vec3f) -> vec3f {
  if (S.waves.z <= 0.0) { return n; }
  let k = ripplePhase(p);
  // Gone where they are too fine to draw, and on the steep side of a dune, where sand slides
  let on = smoothstep(12.0, 4.0, distance(S.eye.xyz, p)) * smoothstep(0.86, 0.95, n.y) * smoothstep(0.45, 0.2, fwidth(k));
  let across = S.waves.xy / max(length(S.waves.xy), 1e-4);
  let tilted = n - vec3f(across.x, 0.0, across.y) * S.waves.z * on * sin(6.2832 * k);
  // A low light would leave the far side of every wave in the dark, and draw dashes. They only take part in the key light.
  return normalize(tilted + S.sun.xyz * max(dot(n - tilted, S.sun.xyz), 0.0));
}
// Drawn-out wisps of cloud
fn cloudy(c0: vec3f, d: vec3f) -> vec3f {
  var c = c0; let az = atan2(d.x, -d.z); let el = asin(clamp(d.y, -1.0, 1.0));
  for (var i = 0; i < i32(S.map.w); i++) {
    let k = S.clouds[i]; let q = vec2f((az - k.x) / k.z, (el - k.y) / (k.w * 1.5));
    if (abs(q.x) > 1.4 || abs(q.y) > 1.6) { continue; }
    let body = 1.0 - q.x * q.x - q.y * q.y * select(0.55, 2.2, q.y < 0.0) + (fbm2(vec2f(az * 13.0 + k.x * 40.0, el * 46.0)) - 0.5) * 1.5;
    let sunward = exp(-abs(az - atan2(S.sun.x, -S.sun.z)) * 1.6);
    let tint = mix(S.cloudDark.rgb, mix(S.cloudLit.rgb, S.cloudGlow.rgb, sunward), smoothstep(-0.55, 0.75, q.y * S.cloudLit.w));
    c = mix(c, tint, smoothstep(0.05, 0.75, body) * 0.82 * (1.0 - skyFog(d)));
  }
  return c;
}
// Distance along the view from a value in a depth texture
fn linearDepth(z: f32) -> f32 { return 0.1 * 4000.0 / (4000.0 - z * 3999.9); }
");

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn material_numbers_match_the_shader() {
        for m in Mat::ALL {
            let line = format!("const M_{} = {};", format!("{m:?}").to_uppercase(), m as u8);
            assert!(SCENE.contains(&line), "{line}");
        }
        assert!(SCENE.contains(&format!("const MATS = {MATS};")));
        assert_eq!(std::mem::offset_of!(Scene, extra) as u64, Scene::EXTRA);
        assert_eq!(Scene::FLOATS % 4, 0);
    }
    #[test]
    fn lit_ground_and_ground_in_shadow_are_a_clear_step_apart() {
        // Lightness as an eye sees it, 0 to 1
        let light = |c: V3| { let c = c.map(|x| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) });
            let m = |a: V3| dot(a, c).cbrt(); 0.2104542553 * m([0.4122214708, 0.5363325363, 0.0514459929]) + 0.793617785 * m([0.2119034982, 0.6806995451, 0.1073969566]) - 0.0040720468 * m([0.0883024619, 0.2817188376, 0.6299787005]) };
        for of in [Cover::Grass, Cover::Sand, Cover::Snow] { for t in [Time::Dawn, Time::Day, Time::Dusk, Time::Night] {
            let s = Soil::of(of, t);
            let [lit, ground, shade, far] = [s.lit, s.ground, s.shade, s.far].map(light);
            assert!(lit >= ground && ground - shade > 0.12, "{of:?} {t:?}: lit {lit:.2} ground {ground:.2} shade {shade:.2}");
            assert!(far > shade, "{of:?} {t:?}: far {far:.2}");
            assert!(s.ramp().windows(2).all(|w| light(w[1]) > light(w[0])), "{of:?} {t:?}");
        } }
    }
    #[test]
    fn coral_keeps_the_spots_it_always_had() {
        // Spots and suckers derived from a skin must land near the hand-picked ones for coral
        let p = Palette::of(Time::Dusk);
        let own = p.dress(&Tint { skin: Some(hex("#ee6a4d")), ..Default::default() });
        for m in [Mat::Skin, Mat::Spot, Mat::Blush, Mat::Sucker, Mat::Line] {
            let d = len(sub(own[m as usize][2], p.base[m as usize]));
            assert!(d < 0.07, "{m:?} is {d} away");
        }
    }
    #[test]
    fn no_time_of_day_has_black_shadows_or_muddy_steps() {
        for t in [Time::Dawn, Time::Day, Time::Dusk, Time::Night] {
            let p = Palette::of(t);
            for m in [Mat::Grass, Mat::Leaf, Mat::Bark, Mat::Skin, Mat::Felt, Mat::Eye, Mat::Flower] {
                let r = p.dress(&Tint::default())[m as usize];
                assert!(gray(r[0]) > 0.1, "{t:?} {m:?} shadow {:?}", r[0]);
                assert!(r.windows(2).all(|w| gray(w[1]) >= gray(w[0]) - 0.07), "{t:?} {m:?} must get lighter step by step");
                assert!(t != Time::Night || (r[0][2] > r[0][0] && r[4][2] > r[4][0]), "moonlight is cool: {m:?} {r:?}");
            }
        }
    }
}
