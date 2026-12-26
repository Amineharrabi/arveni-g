//! The drawer of colored paper: one set for each time of day.
use crate::table::Lamp;
use crate::tree::LAMP;
use arveni::model::{Cover, LandForm, Species, Time};
use g_core::{eyes::{Mark, Role}, *};
use g_render::shade::{Palette, Soil};

pub struct Paints {
    /// From the top of the sky down to the horizon
    pub sky: [V3; 7],
    /// Rings of the sun or moon, from outside in
    pub halo: V3, pub sun: V3, pub core: V3,
    pub cloud: V3, pub cloud_back: V3,
    pub far: [V3; 3], pub glint: V3, /** from the horizon to the shore */ pub sea: [V3; 7],
    pub bark: V3, pub bark_lit: V3, pub slit: V3,
    /// Dark to light
    pub leaf: [V3; 6],
    /// Far to near
    pub hill: [V3; 8],
    pub petals: [V3; 2], pub pistil: V3, pub rust: V3,
    pub letter: V3, pub letter2: V3, pub backing: V3,
    /// Pale core of torn paper, and how much the core takes on the color of the sheet
    pub torn: (V3, f64),
    pub lamp: Lamp, pub glow: f64, pub dim: f64,
    /// The night is a lightbox: moon, stars and sparkles are openings
    pub lightbox: bool,
    /// The lamp stands behind the whole stack. All that stands up is dark on our side, with one hot edge.
    pub behind: bool,
    /// A green hill in clear air, the way films have always shown it. Bodies there keep the pattern they always had.
    pub usual: bool,
    /// The ground as it is cut anywhere but on a green hill
    pub soil: Option<Earth>,
    /// Tracing paper that hangs in the air as fog
    pub milk: V3,
    light: Palette,
    /// How much each tint is lost before a pine
    lost: Vec<f64>,
}
/// Papers for ground that is flat, or bare, or both. Two that lie on each other are never the same.
#[derive(Clone, Copy, Debug)]
pub struct Earth {
    /// In the light, and in the dark: bands, steep sides, and everything a body keeps the light from
    pub lit: [V3; 2], pub dark: [V3; 2], pub shadow: V3,
    /// Where it reaches the horizon
    pub far: V3,
    /// The core of thick card, which shows where it is cut
    pub core: Option<V3>,
}
fn all<const N: usize>(c: [&str; N]) -> [V3; N] { c.map(hex) }
/// A place between the colors of a list, 0 to 1
pub fn along<const N: usize>(c: &[V3; N], x: f64) -> V3 {
    let x = clamp01(x) * (N - 1) as f64;
    let i = (x as usize).min(N - 2);
    mix3(c[i], c[i + 1], x - i as f64)
}

impl Paints {
    /// Papers for a film: its hour, what its ground is made of, and where its light stands
    pub fn here(stage: &dyn Stage) -> Paints {
        let sky = stage.sky();
        let mut p = Paints::of(sky.time);
        let (cover, form) = (stage.cover(), stage.film().place.land.form);
        if (cover, form) != (Cover::Grass, LandForm::Hill) {
            let s = Soil::here(stage);
            let h = &p.hill;
            p.soil = Some(match cover {
                Cover::Grass => Earth { lit: [along(h, 0.27), along(h, 0.37)], dark: [along(h, 0.6), along(h, 0.68)], shadow: along(h, 0.72), far: along(h, 0.04), core: None },
                Cover::Sand => Earth { lit: [mix3(s.ground, s.lit, 0.42), mix3(s.ground, s.shade, 0.07)], dark: [mix3(s.shade, s.ground, 0.14), s.shade], shadow: mix3(s.shade, s.ground, 0.05), far: s.far, core: None },
                Cover::Snow => Earth { lit: [mix3(s.ground, s.lit, 0.5), mix3(s.ground, s.shade, 0.08)], dark: [mix3(s.shade, s.ground, 0.3), mix3(s.shade, s.ground, 0.14)], shadow: mix3(s.shade, s.ground, 0.12), far: s.far, core: Some(s.lit) },
            });
        }
        p.usual = p.soil.is_none() && !sky.behind && stage.film().place.fog <= 0.0;
        if sky.behind { p.turn_around(); }
        p
    }
    /// The lamp goes behind the stack: the sky glows through, and paper that stands in front of it shows us its dark side
    fn turn_around(&mut self) {
        self.behind = true;
        let deep = mix3(self.lamp.shadow, self.sky[0], 0.35);
        let dim = |c: V3, k: f64| mix3(mul(c, 1.0 - 0.62 * k), deep, 0.45 * k);
        for c in self.leaf.iter_mut().chain([&mut self.bark, &mut self.bark_lit, &mut self.slit, &mut self.rust]) { *c = dim(*c, 0.85); }
        for c in self.petals.iter_mut().chain([&mut self.pistil]) { *c = dim(*c, 0.45); }
        for (i, c) in self.far.iter_mut().enumerate() { *c = dim(*c, 0.1 + 0.12 * i as f64); }
        for (i, c) in self.sea.iter_mut().enumerate() { *c = dim(*c, 0.08 * i as f64); }
        for (i, c) in self.hill.iter_mut().enumerate() { *c = dim(*c, 0.2 + 0.07 * i as f64); }
        if let Some(e) = &mut self.soil {
            for c in &mut e.lit { *c = dim(*c, 0.36); }
            for c in e.dark.iter_mut().chain([&mut e.shadow]) { *c = dim(*c, 0.6); }
        }
        self.lamp = Lamp { near: mul(self.lamp.near, 1.05), far: mul(self.lamp.far, 0.86), from: [-0.4, -0.917], ..self.lamp };
        (self.glow, self.dim) = (self.glow.max(0.12), self.dim + 0.06);
    }
    pub fn of(time: Time) -> Paints {
        let (light, lost, behind, usual, soil) = (Palette::of(time), Vec::new(), false, true, None);
        let lamp = Lamp { at: [0.33, 0.27], near: [1.1, 1.055, 0.985], far: [0.74, 0.7, 0.76], shadow: [0.15, 0.075, 0.13], edge: [1.0, 0.95, 0.86], from: LAMP, hot: hex("#ffd873") };
        let torn = ([0.97, 0.92, 0.84], 0.0);
        match time {
            Time::Dusk => Paints {
                sky: all(["#3f3d6b", "#5f4f86", "#8f6592", "#c67f8b", "#e9a183", "#f2bf8d", "#f7d8a8"]),
                halo: hex("#f6b765"), sun: hex("#fbd273"), core: hex("#fff0c4"), cloud: hex("#fbe3cb"), cloud_back: hex("#eab4a4"),
                far: all(["#b98aa0", "#9a7498", "#7c628e"]), glint: hex("#fbd98c"),
                sea: all(["#8f82a8", "#7d79a5", "#6b6f9e", "#5a6595", "#4b5a89", "#3e4e7b", "#33436c"]),
                bark: hex("#6f4a3a"), bark_lit: hex("#93674b"), slit: hex("#54362f"),
                leaf: all(["#28473f", "#355a43", "#476e44", "#628347", "#8c9a48", "#c2a64a"]),
                hill: all(["#b9a552", "#9c9a4b", "#7d8b45", "#5f7a43", "#486a44", "#365a45", "#294a42", "#203b3a"]),
                petals: all(["#fdeedd", "#f3a7a0"]), pistil: hex("#f0b445"), rust: hex("#c9713a"),
                letter: hex("#fdf0d9"), letter2: hex("#fef0cc"), backing: hex("#7a4a72"), torn, lamp, glow: 0.0, dim: 0.3, lightbox: false, behind, usual, soil, milk: hex("#fae3c0"), light, lost,
            },
            Time::Dawn => Paints {
                sky: all(["#8387bd", "#a096c8", "#c3a3c8", "#e2b2c0", "#f3c2b2", "#f9d3ae", "#fde5bc"]),
                halo: hex("#fbc78d"), sun: hex("#fddb93"), core: hex("#fff5d4"), cloud: hex("#fff0e6"), cloud_back: hex("#ecbfcc"),
                far: all(["#c0abca", "#a693c0", "#8d7fb2"]), glint: hex("#ffe9b4"),
                sea: all(["#b3a8cc", "#9d9cc9", "#898fc1", "#7682b7", "#6575aa", "#56679b", "#4a5a8c"]),
                bark: hex("#7a5548"), bark_lit: hex("#a37a63"), slit: hex("#5a3c37"),
                leaf: all(["#2e5a52", "#3d7053", "#568654", "#7c9d58", "#aab45f", "#dcc070"]),
                hill: all(["#d2c97c", "#b3bd69", "#92ac5e", "#719857", "#558453", "#417051", "#325e4e", "#274d48"]),
                petals: all(["#fff6ec", "#f7a9ac"]), pistil: hex("#f4bb52"), rust: hex("#d98a56"),
                letter: hex("#fffaf0"), letter2: hex("#fff3dc"), backing: hex("#7d5f9e"), torn,
                lamp: Lamp { near: [1.08, 1.05, 1.0], far: [0.8, 0.77, 0.84], shadow: [0.17, 0.11, 0.2], hot: hex("#ffe49a"), ..lamp }, glow: 0.0, dim: 0.22, lightbox: false, behind, usual, soil, milk: hex("#fdeedb"), light, lost,
            },
            Time::Day => Paints {
                sky: all(["#2f77b4", "#4a93c8", "#6bafd8", "#90c8e2", "#b5dce9", "#d5ecea", "#ecf4e2"]),
                halo: hex("#f8d873"), sun: hex("#fce58e"), core: hex("#fff7d2"), cloud: hex("#fefbf2"), cloud_back: hex("#cbe1ec"),
                far: all(["#a5c8c8", "#83b1b2", "#62979b"]), glint: hex("#f2fbf4"),
                sea: all(["#7dc2cf", "#60b1c6", "#48a0bd", "#378eb0", "#2b7ba1", "#236b92", "#1e5c82"]),
                bark: hex("#7a5541"), bark_lit: hex("#a37757"), slit: hex("#573a2e"),
                leaf: all(["#1f5a45", "#2c7048", "#438a48", "#6ba349", "#9dbb4b", "#d3cb58"]),
                hill: all(["#c6d162", "#a5c255", "#84b14e", "#639d4b", "#478849", "#347449", "#276247", "#1e5042"]),
                petals: all(["#fff8ec", "#f8968d"]), pistil: hex("#f6b63d"), rust: hex("#d9803f"),
                letter: hex("#fffbf2"), letter2: hex("#fff4d8"), backing: hex("#2a6fa8"), torn: ([0.98, 0.96, 0.91], 0.0),
                lamp: Lamp { near: [1.08, 1.06, 1.01], far: [0.82, 0.83, 0.86], shadow: [0.06, 0.1, 0.17], hot: hex("#fff6d0"), ..lamp }, glow: 0.0, dim: 0.2, lightbox: false, behind, usual, soil, milk: hex("#f1f7f3"), light, lost,
            },
            Time::Night => Paints {
                sky: all(["#0b1434", "#101e47", "#162a5b", "#1d3872", "#284a89", "#35609f", "#477ab3"]),
                halo: hex("#5f8fc9"), sun: hex("#9dbde2"), core: hex("#ece2bd"), cloud: hex("#6189c2"), cloud_back: hex("#31538f"),
                far: all(["#2b5189", "#213f72", "#19315e"]), glint: hex("#e6f0ff"),
                sea: all(["#31609b", "#284f86", "#204275", "#1a3664", "#152c54", "#112346", "#0e1b39"]),
                bark: hex("#2c3158"), bark_lit: hex("#4c598c"), slit: hex("#191b39"),
                leaf: all(["#0f2f3f", "#16414c", "#205759", "#2f6e68", "#4c8d7e", "#8cbca0"]),
                hill: all(["#4b8189", "#3a6e79", "#2d5d6b", "#234c5d", "#1a3d4f", "#143143", "#0f2637", "#0b1c2d"]),
                petals: all(["#e8eeff", "#aab6ea"]), pistil: hex("#f3d58a"), rust: hex("#8a6a74"),
                letter: hex("#f1e8cc"), letter2: hex("#eee0ba"), backing: hex("#223f7c"), torn: ([0.6, 0.76, 0.95], 0.45),
                lamp: Lamp { near: [1.16, 1.17, 1.16], far: [0.6, 0.64, 0.78], shadow: [0.015, 0.03, 0.1], edge: [0.76, 0.88, 1.0], hot: hex("#dcecff"), ..lamp }, glow: 0.1, dim: 0.34, lightbox: true, behind, usual, soil, milk: hex("#6f97c8"), light, lost,
            },
        }
    }

    /// The boughs of a pine come down to where the cast stands, and somebody in their color can hardly be found before them.
    /// Then they are cut from darker paper. `cast` has everybody's tint and skin.
    pub fn make_room(&mut self, cast: &[(u8, V3)]) {
        let gray = |c: V3| dot(c, [0.3, 0.59, 0.11]);
        let hue = |c: V3| c.map(|x| x / gray(c).max(0.02) - 1.0);
        let leaf = self.leaves(Species::Pine)[3];
        for &(tint, skin) in cast {
            let skin = self.lit(skin);
            let light = gray(skin) - gray(leaf);
            if light < 0.0 { continue; }
            let i = tint as usize;
            if self.lost.len() <= i { self.lost.resize(i + 1, 0.0); }
            self.lost[i] = (1.0 - smooth(0.24, 0.36, len(sub(hue(skin), hue(leaf))))) * (1.0 - smooth(0.15, 0.27, light));
        }
    }
    /// How much somebody with this tint is lost before a pine, 0 to 1
    pub fn alike(&self, tint: u8) -> f64 { self.lost.get(tint as usize).copied().unwrap_or(0.0) }
    /// Moonlight falls on whoever has the color of the night
    pub fn moonlit(&self, tint: u8, c: V3) -> V3 { if self.lightbox { mul(c, 1.0 + 0.32 * self.alike(tint)).map(clamp01) } else { c } }

    /// Leaves of a tree, dark to light. The drawer holds the oak's; the others lean toward their own green.
    pub fn leaves(&self, s: Species) -> [V3; 6] {
        let shift = |by: V3| self.leaf.map(|c| [c[0] * by[0], c[1] * by[1], c[2] * by[2]].map(clamp01));
        match s {
            Species::Oak => self.leaf,
            Species::Pine => {
                // A dark shape in the night, so somebody stands out before it
                let c = shift(if self.lightbox { [0.62, 0.72, 0.86] } else { [0.8, 0.94, 1.12] });
                // Away from the light it also turns to the blue of the shade
                let lost = self.lost.iter().copied().fold(0.0, f64::max);
                [c[0], c[1], c[2], mix3(c[2], c[3], 0.7), c[3], mix3(c[3], c[4], 0.7)].map(|c| mix3(c, [c[0] * 0.6, c[1] * 0.56, c[2] * 0.72], lost))
            }
            Species::Birch => { let c = shift([1.13, 1.08, 0.95]); [c[1], c[2], c[3], mix3(c[3], c[4], 0.6), c[4], c[5]] }
        }
    }
    /// Bark, its lit side and its marks
    pub fn wood(&self, s: Species) -> [V3; 3] {
        match s { Species::Birch => { let white = self.light.lit(hex("#f3e8da")); [[white[0] * 0.8, white[1] * 0.79, white[2] * 0.84], white, mix3(self.slit, [0.1, 0.08, 0.12], 0.4)] } Species::Pine => [mix3(self.bark, self.slit, 0.35), mix3(self.bark, self.bark_lit, 0.75), self.slit], Species::Oak => [self.bark, self.bark_lit, self.slit] }
    }
    /// What a cut edge catches
    pub fn edge(&self) -> V3 { self.lamp.edge }
    /// A color chosen in daylight, as it looks in this light
    pub fn lit(&self, c: V3) -> V3 {
        let c = self.plain(c);
        if self.behind { mix3(mul(c, 0.62), mix3(self.lamp.shadow, self.sky[0], 0.4), 0.3) } else { c }
    }
    /// What an eye or a mouth is cut from. It can be seen in any light, also on a dark face in front of the sun.
    pub fn mark(&self, m: &Mark) -> V3 {
        let c = mix3(m.color, self.plain(m.color), 0.55);
        if !self.behind { return c; }
        let pale = matches!(m.role, Role::Field | Role::Light | Role::Glint);
        let (dim, gray) = (mul(c, if pale { 0.86 } else { 0.8 }), dot(c, [0.3, 0.59, 0.11]));
        if pale && gray > 0.3 { mix3(dim, [1.0; 3], clamp01((0.56 - 0.86 * gray) / (1.0 - 0.86 * gray).max(0.05))) } else { dim }
    }
    /// The same if the light were not behind it: for what must be seen in any light
    pub fn plain(&self, c: V3) -> V3 { let l = self.light.lit(c); if self.lightbox { mix3(l, c, 0.42) } else { l } }
}
