//! Every color of the look, mixed by hand for each time of day. Few colors, far apart: that is what makes it read as a poster.
use arveni::model::{Cover, LandForm, Species, Time};
use g_core::{eyes::Role, *};

/// One leafy mass: its body, a mid tone and where the light lands
#[derive(Clone, Copy)]
pub struct Tone { pub body: V3, pub mid: V3, pub light: V3 }
impl Tone { fn to(self, c: V3, k: f64) -> Tone { Tone { body: mix3(self.body, c, k * 0.7), mid: mix3(self.mid, c, k), light: mix3(self.light, c, k * 0.8) } } }

#[derive(Clone, Copy)]
pub struct Wood { pub dark: V3, pub mid: V3, pub lit: V3, pub rim: V3 }

#[derive(Clone)]
pub struct Palette {
    /// From the horizon up
    pub sky: [V3; 6],
    /// Rings of light around the sun or moon, and the disc itself
    pub halo: V3, pub inner: V3, pub disc: V3, pub crater: V3,
    /// How strong each ring is, from the widest in
    pub rings: [f64; 3],
    /// Shelves of water from the horizon down, or of land when there is no sea
    pub sea: [V3; 7], pub land: [V3; 7],
    /// Lit ground near and far, where it leans away, where it catches light, where it faces it, and its shining edge
    pub ground: [V3; 6],
    /// The same ground in shadow: near, far, catching light, facing it
    pub shade: [V3; 4],
    /// Level ground lies in a few wide bands up to the horizon. The first is the near ground itself, the third is the one color nobody expects at this hour.
    pub plain: [V3; 5],
    /// What everything goes over into where there is fog
    pub mist: V3,
    /// Blade root and two tips, then root and tip in shadow
    pub grass: [V3; 5],
    /// Two kinds of flower, and the same in shadow. Then the heart, lit and dark.
    pub petals: [V3; 4], pub heart: [V3; 2],
    pub back: V3, pub leaf: [Tone; 3], pub gold: V3,
    /// What pines and birches lean toward, and how far
    pine: (V3, f64), birch: (V3, f64),
    wood: Wood, white: Wood,
    /// Cloud tops low and high in the sky, undersides low and high, and close to the sun
    pub cloud: [V3; 5],
    /// Two ridges for each range, far to near
    pub ranges: [[V3; 2]; 3], pub warm: V3,
    /// Dashes on the water: in the light's path far and near, and elsewhere far and near
    pub glitter: [V3; 4],
    /// Leaves close to the lens, from the nearest back to where they meet the shaded ground
    pub near: [V3; 4],
    pub title: V3, pub title_side: V3, pub star: V3, pub air: V3,
    /// Loose leaves, dark and light half
    pub fall: [[V3; 2]; 4],
    /// What the shadow and light sides of a body lean toward, and the hot line along its edge
    pub shadow: V3, pub glow: V3, pub rim: V3,
    /// Outline, as a multiple of the color it surrounds
    pub ink: V3,
    /// What the light does to a color that was chosen in daylight, and how much
    veil: V3, veiled: f64,
    /// The light stands behind everybody
    pub behind: bool,
}

/// Ground by itself: see [`Palette::ground`], [`Palette::shade`], the four further bands of [`Palette::plain`], and [`Palette::land`]
struct Earth { ground: [V3; 6], shade: [V3; 4], bands: [V3; 4], land: [V3; 7] }
fn earth(ground: [&str; 5], shade: [&str; 4], bands: [&str; 4], land: [&str; 7]) -> Earth {
    // It has one color from near to far
    let [near, away, light, face, edge] = h(ground);
    Earth { ground: [near, near, away, light, face, edge], shade: h(shade), bands: h(bands), land: h(land) }
}
/// Sand and snow for a poster. Each hour has one color nobody expects: at dawn the shadows are aqua, at noon coral or ultramarine,
/// at dusk petrol, and at night whatever faces the moon is as warm as peach.
fn soil(cover: Cover, time: Time) -> Earth {
    match (cover, time) {
        (Cover::Snow, Time::Dawn) => earth(["#ffe4da", "#f8cfd2", "#fff2dc", "#fffbea", "#ffffff"], ["#79c3cc", "#93d2d2", "#86cbd0", "#a9dcd6"],
            ["#e8b8d0", "#fff6e0", "#9fc6dc", "#ffe9c8"], ["#fff0d2", "#ffdccc", "#f3c0cc", "#d8a9d2", "#b9a0da", "#9c9ade", "#86a0dc"]),
        (Cover::Snow, Time::Day) => earth(["#f2faff", "#d4e6ff", "#ffffff", "#ffffff", "#ffffff"], ["#6f8cf0", "#86a0f6", "#7c96f3", "#9db4fa"],
            ["#b4ccfb", "#ffffff", "#ff8f7f", "#d8f2f4"], ["#eafaf8", "#d3ecfa", "#b9d8fb", "#a0c0f8", "#8aa9f3", "#7894ec", "#6a84e2"]),
        (Cover::Snow, Time::Dusk) => earth(["#f7a3b4", "#d97aa8", "#ffc4a8", "#ffe0ae", "#fff4c4"], ["#3a4aa8", "#4f60ba", "#4756b2", "#6a78c8"],
            ["#a45cb0", "#ffc9a0", "#4a3a98", "#ff9a70"], ["#ffb27a", "#f98a86", "#df6c9a", "#b957a6", "#8d49ac", "#663ea6", "#493596"]),
        (Cover::Snow, Time::Night) => earth(["#7c8eea", "#5a68cc", "#a5baff", "#dff0ff", "#fff2d2"], ["#2a2a88", "#36389c", "#323292", "#4a4eb4"],
            ["#454ab0", "#ffc4a0", "#3a3a9c", "#8a76e0"], ["#9c84ee", "#8078e2", "#686cd2", "#5560c0", "#4752ac", "#3b4498", "#313884"]),
        (_, Time::Dawn) => earth(["#ffc39c", "#f3a58f", "#ffdca6", "#fff0bf", "#fffbe4"], ["#4f9bb0", "#62aeba", "#5ba6b6", "#79bdc0"],
            ["#e8958f", "#ffe2a8", "#b89ad0", "#ffd9b0"], ["#ffdcae", "#ffc3a6", "#f0a5a8", "#d094b8", "#ae88c0", "#8f7fc0", "#767ab8"]),
        (_, Time::Day) => earth(["#ffce5c", "#f7b04e", "#ffdf85", "#ffeeb0", "#fffbe0"], ["#e0685c", "#ec7f66", "#e5735f", "#f08f6e"],
            ["#f29a4a", "#fff0b8", "#e0685c", "#ffe08a"], ["#fff2c4", "#ffe39a", "#ffcf74", "#f7b25c", "#ee955a", "#e07a58", "#cf665a"]),
        (_, Time::Dusk) => earth(["#f28a45", "#dd6a48", "#ffab55", "#ffcf70", "#fff0a0"], ["#14466e", "#1f5f80", "#1a5478", "#2c7488"],
            ["#b8446a", "#ffb75e", "#6a2f86", "#ff9a52"], ["#ff9f55", "#ee6f62", "#cf4f7a", "#a83f86", "#7f3488", "#5c2c82", "#432678"]),
        (_, Time::Night) => earth(["#6248b4", "#4a389c", "#8d68d0", "#ffc4a0", "#fff0d0"], ["#1b1550", "#251c66", "#211a5e", "#33287c"],
            ["#3a2c8c", "#f0a08c", "#33267e", "#8a5fd4"], ["#8a5ad8", "#6b46c0", "#5238a6", "#3f2d8e", "#312577", "#261d64", "#1d1753"]),
    }
}
/// How light a color is, 0 to 1
pub fn gray(c: V3) -> f64 { 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2] }
fn h<const N: usize>(c: [&str; N]) -> [V3; N] { c.map(hex) }
fn tones(c: [&str; 9]) -> [Tone; 3] { let c = h(c); [0, 3, 6].map(|i| Tone { body: c[i], mid: c[i + 1], light: c[i + 2] }) }
fn wood(c: [&str; 4]) -> Wood { let [dark, mid, lit, rim] = h(c); Wood { dark, mid, lit, rim } }

impl Palette {
    pub fn of(time: Time) -> Palette {
        match time {
            Time::Dusk => Palette {
                sky: h(["#ffcc63", "#ff8c45", "#f2546e", "#ab3699", "#522694", "#211761"]),
                halo: hex("#ffdb80"), inner: hex("#ffe38c"), disc: hex("#fff6cc"), crater: hex("#ffe9b0"), rings: [0.16, 0.22, 0.34],
                sea: h(["#ffb266", "#f87970", "#d64f8a", "#a33c9e", "#7530a0", "#542796", "#3e2084"]),
                land: h(["#ff9a62", "#f0697c", "#c94b8e", "#9a3c94", "#6f3290", "#4f2a86", "#3a2478"]),
                ground: h(["#178482", "#25a08a", "#14707c", "#3eb88c", "#74cb80", "#d6ec80"]),
                shade: h(["#0e3e6a", "#125274", "#135478", "#1a687e"]),
                grass: h(["#1b8a80", "#8fd877", "#38b487", "#0f4468", "#1b6a7c"]),
                petals: h(["#ffe9c9", "#ff7fa8", "#a98bc4", "#9a4391"]), heart: h(["#ffb93b", "#a3557a"]),
                back: hex("#0a2f4d"), leaf: tones(["#0c4257", "#0f5f68", "#1b8576", "#0f5563", "#148075", "#46b07a", "#12666b", "#1f9a7f", "#a5d468"]), gold: hex("#ffd35c"),
                pine: (hex("#0d5a70"), 0.34), birch: (hex("#d9c74e"), 0.36),
                wood: wood(["#33154a", "#4d1f5c", "#a4405f", "#ff9d5c"]), white: wood(["#6d3f86", "#a765a0", "#f3b9a0", "#fff0cf"]),
                cloud: h(["#c2478f", "#7a35a5", "#ff8a5c", "#d65a9c", "#ffd98a"]),
                ranges: [h(["#f0697c", "#d9548a"]), h(["#a33f95", "#83338f"]), h(["#6b2b8c", "#4d2380"])], warm: hex("#ff9a6a"),
                glitter: h(["#fff0b8", "#ffcf6b", "#ffb27a", "#a957c0"]),
                near: h(["#0a2a4c", "#0f4468", "#17627a", "#1f7d84"]),
                title: hex("#fff4d6"), title_side: hex("#7a2a8f"), star: hex("#ffe9ff"), air: hex("#fff3dc"),
                fall: [h(["#1b8576", "#46b07a"]), h(["#3aa67b", "#a5d468"]), h(["#e8903a", "#ffd35c"]), h(["#148075", "#7cc96f"])],
                shadow: hex("#7d1470"), glow: hex("#ffb25e"), rim: hex("#fff0a8"), ink: [0.62, 0.55, 0.78], plain: h(["#178482", "#0f5a78", "#e2487c", "#3d2f86", "#ff8a5c"]), mist: hex("#ff9a62"), veil: [1.0; 3], veiled: 0.0, behind: false,
            },
            Time::Dawn => Palette {
                sky: h(["#fff0b4", "#ffcfa0", "#ffa3a0", "#dd92c8", "#9a8fe0", "#6a86dc"]),
                halo: hex("#fff3c4"), inner: hex("#fff6d0"), disc: hex("#fffdf0"), crater: hex("#fff0c8"), rings: [0.24, 0.3, 0.42],
                sea: h(["#ffe0b0", "#ffb9a8", "#f29bb4", "#cf8cc8", "#a285d6", "#7c80d6", "#6576c8"]),
                land: h(["#ffd3a6", "#fbb0a0", "#d99cae", "#a89fb8", "#7fa6b0", "#63a69c", "#4f9c8a"]),
                ground: h(["#3fae92", "#5cc79a", "#349a90", "#7ddba0", "#a9e69a", "#fff3a8"]),
                shade: h(["#33709c", "#4287a8", "#3f84a6", "#55a0ae"]),
                grass: h(["#3aa88e", "#c8ec8a", "#62cd98", "#316d98", "#4a93a6"]),
                petals: h(["#fffaf0", "#ff8fa6", "#b7b0e2", "#b56ab0"]), heart: h(["#ffb648", "#c07898"]),
                back: hex("#1d5a74"), leaf: tones(["#22687a", "#2a8486", "#46ac8c", "#267c82", "#34a08c", "#7fce8c", "#2c9088", "#48ba92", "#d8f08a"]), gold: hex("#ffe27a"),
                pine: (hex("#1e7488"), 0.36), birch: (hex("#f0dd6a"), 0.34),
                wood: wood(["#5a3a6e", "#7c4c7c", "#cf7a7c", "#ffd09a"]), white: wood(["#8d78b8", "#c39cc8", "#fbdccb", "#fffbe8"]),
                cloud: h(["#f7a6b8", "#b99ae0", "#ffd0a8", "#f5b4cc", "#fff2c0"]),
                ranges: [h(["#ffb7a4", "#f29aae"]), h(["#d792c4", "#b484cc"]), h(["#9a82d4", "#7a78cc"])], warm: hex("#ffd6a8"),
                glitter: h(["#fffbe2", "#fff0b0", "#ffd8b8", "#c4a8ec"]),
                near: h(["#1f5480", "#2f6f96", "#3a86a0", "#4a9ca4"]),
                title: hex("#fffdf2"), title_side: hex("#d8567c"), star: hex("#ffffff"), air: hex("#fffdf4"),
                fall: [h(["#34a08c", "#7fce8c"]), h(["#48ba92", "#d8f08a"]), h(["#f5a24c", "#ffe27a"]), h(["#2c9088", "#8fdc94"])],
                shadow: hex("#86288e"), glow: hex("#ffd59a"), rim: hex("#fffbd0"), ink: [0.66, 0.58, 0.8], plain: h(["#3fae92", "#2f8f98", "#ff9fa6", "#5f9fc0", "#ffe0b0"]), mist: hex("#ffe6c4"), veil: [1.0, 0.97, 1.0], veiled: 0.4, behind: false,
            },
            Time::Day => Palette {
                sky: h(["#e4f8ec", "#aeeae6", "#6fd2ea", "#36aee6", "#1f8bdc", "#1a6fcb"]),
                halo: hex("#fffde8"), inner: hex("#fffbd8"), disc: hex("#fffbe6"), crater: hex("#fff3c0"), rings: [0.2, 0.24, 0.36],
                sea: h(["#c6f3e6", "#7fdcd8", "#43c0cf", "#27a3c4", "#1b86b4", "#176da2", "#13598c"]),
                land: h(["#c9f0d4", "#9fe0b4", "#74cc94", "#52b57e", "#389c70", "#278464", "#1d6e5a"]),
                ground: h(["#3da652", "#56bd58", "#2f9450", "#84d35c", "#a9de5e", "#f4f79a"]),
                shade: h(["#15665e", "#1c7a64", "#1c7862", "#2a9068"]),
                grass: h(["#379e54", "#c4ea66", "#6fcb5a", "#14615c", "#2b8a68"]),
                petals: h(["#ffffff", "#ff6f91", "#a9cfe6", "#b9598f"]), heart: h(["#ffc22e", "#b98a4a"]),
                back: hex("#0d4a4c"), leaf: tones(["#125650", "#177052", "#2c9a55", "#176850", "#249052", "#63c052", "#1e7c50", "#3bae52", "#c4e65c"]), gold: hex("#ffe85e"),
                pine: (hex("#0f6660"), 0.36), birch: (hex("#e0e04e"), 0.34),
                wood: wood(["#4a2a3c", "#6d3b40", "#b8683f", "#ffc070"]), white: wood(["#7f8fb4", "#b9c4d6", "#f3f1e6", "#ffffff"]),
                cloud: h(["#ffffff", "#ffffff", "#cdeef4", "#b4dff4", "#ffffff"]),
                ranges: [h(["#a5dcd8", "#86cbd0"]), h(["#5fb4bc", "#4a9fb0"]), h(["#35898f", "#287682"])], warm: hex("#c8efdc"),
                glitter: h(["#ffffff", "#eafcf4", "#dcf8f0", "#6fd0dc"]),
                near: h(["#0b4a4e", "#12605a", "#1c7a5c", "#2a9358"]),
                title: hex("#fffdf0"), title_side: hex("#f0523d"), star: hex("#ffffff"), air: hex("#ffffff"),
                fall: [h(["#177052", "#2c9a55"]), h(["#3bae52", "#c4e65c"]), h(["#f2a02c", "#ffe85e"]), h(["#249052", "#7ccc56"])],
                shadow: hex("#5a2a86"), glow: hex("#ffd489"), rim: hex("#fffce0"), ink: [0.6, 0.55, 0.74], plain: h(["#3da652", "#1f8a63", "#ffdf5a", "#2aa08a", "#c9f0c4"]), mist: hex("#d4f1ee"), veil: [1.0; 3], veiled: 0.0, behind: false,
            },
            // A poster at night: indigo and violet, and one hot color that nothing else may use for long
            Time::Night => Palette {
                sky: h(["#a86be8", "#7a4bd6", "#5134b4", "#35258f", "#22196c", "#150f4a"]),
                halo: hex("#b99aff"), inner: hex("#e3c8ff"), disc: hex("#fff2d2"), crater: hex("#f3d3c6"), rings: [0.17, 0.2, 0.3],
                sea: h(["#8f5be0", "#6f45cc", "#5638b6", "#432d9e", "#342485", "#281c6e", "#1e165a"]),
                land: h(["#8a5ad8", "#6b46c0", "#5238a6", "#3f2d8e", "#312577", "#261d64", "#1d1753"]),
                ground: h(["#2c3f9e", "#3450b4", "#26358c", "#4a72cf", "#6a98e2", "#cfe0ff"]),
                shade: h(["#171452", "#1c1a62", "#1d1c68", "#25267a"]),
                grass: h(["#2d439f", "#8fbcf4", "#4e7ad4", "#161350", "#2a2c84"]),
                petals: h(["#f1eaff", "#c98cff", "#6a5cb8", "#6d3aa6"]), heart: h(["#ffc27a", "#8a5aa6"]),
                back: hex("#120f42"), leaf: tones(["#17154f", "#20246e", "#2c3f98", "#1e2168", "#2c3c98", "#5784dc", "#29368c", "#456ac6", "#a6d2fa"]), gold: hex("#eef0ff"),
                pine: (hex("#1c2f7c"), 0.3), birch: (hex("#93a4ff"), 0.22),
                wood: wood(["#160f42", "#2a1a62", "#5b3aa6", "#c9a2ff"]), white: wood(["#3a2c86", "#7460c4", "#cdbcf6", "#fff2e0"]),
                cloud: h(["#4b34a8", "#33248a", "#8a5ede", "#5d42bc", "#d3b0ff"]),
                ranges: [h(["#6a44c6", "#573ab2"]), h(["#46309e", "#38288a"]), h(["#2b2074", "#211a62"])], warm: hex("#9a68e6"),
                glitter: h(["#fff2d2", "#ffd9b0", "#b48cff", "#6a52d0"]),
                near: h(["#100d40", "#1a1a62", "#25308a", "#3548a8"]),
                title: hex("#fff4e0"), title_side: hex("#ff5a4e"), star: hex("#f6ecff"), air: hex("#e6dcff"),
                fall: [h(["#3148a0", "#5a86d8"]), h(["#4a68c4", "#8fc0f2"]), h(["#9a7ae0", "#e0ccff"]), h(["#2f3f9a", "#6a94e0"])],
                shadow: hex("#2a1272"), glow: hex("#ffc6a8"), rim: hex("#ffe9d8"), ink: [0.5, 0.42, 0.78], plain: h(["#2c3f9e", "#1d2878", "#e88ab0", "#221a6c", "#6a49c8"]), mist: hex("#8157d8"), veil: [0.76, 0.7, 1.1], veiled: 0.62, behind: false,
            },
        }
    }

    /// Colors for a film
    pub fn here(stage: &dyn Stage) -> Palette {
        let (sky, place) = (stage.sky(), &stage.film().place);
        let mut p = Palette::of(sky.time);
        p.behind = sky.behind;
        if stage.cover() != Cover::Grass {
            let e = soil(stage.cover(), sky.time);
            (p.ground, p.shade, p.land) = (e.ground, e.shade, e.land);
            p.plain = [e.ground[0], e.bands[0], e.bands[1], e.bands[2], e.bands[3]];
        } else if place.land.form == LandForm::Flat { p.ground[1] = p.ground[0]; p.shade[1] = p.shade[0]; }
        if place.fog > 0.0 {
            // Light comes from everywhere in it: nothing is as dark as in clear air
            for c in p.ground.iter_mut().chain(&mut p.plain) { *c = mix3(*c, p.mist, 0.22 * smooth(0.0, 1.0, place.fog)); }
            // Petrol under orange air would be mud, so at dusk shadows go over into wine first
            let wine = (sky.time == Time::Dusk).then(|| hex("#b83a66"));
            for (i, c) in p.shade.iter_mut().enumerate() { *c = mix3(*c, wine.unwrap_or(p.ground[[0, 1, 3, 4][i]]), if wine.is_some() { 0.85 } else { 0.45 } * smooth(0.0, 0.7, place.fog)); }
        }
        // Pale letters can't be read on a pale color
        if let Some(c) = stage.plain() { if gray(c) > 0.45 { p.title = mul(c, 0.2); p.title_side = hex("#ff5a4e"); } }
        p
    }

    /// The color of something painted on a face. What an eye looks out of never gets dark, or with the light behind somebody
    /// nobody could tell where they look.
    pub fn face(&self, c: V3, role: Role) -> V3 {
        let c = self.lit(c);
        let least = match role { Role::Field if self.behind => 0.62, Role::Field => 0.42, _ => 0.0 };
        let g = gray(c);
        if g < least { mix3(c, [1.0; 3], (least - g) / (1.0 - g)) } else { c }
    }

    pub fn leaves(&self, s: Species) -> [Tone; 3] {
        let tones = match s { Species::Oak => self.leaf, Species::Pine => self.leaf.map(|t| t.to(self.pine.0, self.pine.1)), Species::Birch => self.leaf.map(|t| t.to(self.birch.0, self.birch.1)) };
        if !self.behind { return tones; }
        // Against the light a crown is one dark shape, and only the side the light comes over still has its colors
        let [a, b, c] = tones;
        let dim = |t: Tone, k: f64, light: V3| Tone { body: mix3(self.back, t.body, k), mid: mix3(self.back, t.body, 0.5 + 0.5 * k), light };
        [dim(a, 0.25, mix3(self.back, a.body, 0.7)), dim(b, 0.4, b.body), dim(c, 0.55, mix3(c.light, self.gold, 0.45))]
    }
    pub fn bark(&self, s: Species) -> Wood {
        let w = if s == Species::Birch { self.white } else { self.wood };
        if self.behind { Wood { dark: w.dark, mid: mix3(w.dark, w.mid, 0.35), lit: mix3(w.dark, w.mid, 0.8), rim: w.rim } } else { w }
    }

    /// How a color chosen in daylight looks in this light. Hot colors stay hot: they are what the picture is about.
    pub fn lit(&self, c: V3) -> V3 {
        let hot = smooth(0.12, 0.42, c[0] - c[1].max(c[2]));
        let k = self.veiled * (1.0 - 0.8 * hot);
        std::array::from_fn(|i| clamp01(c[i] * mix(1.0, self.veil[i], k)))
    }

    /// The four flat steps of a material: shadow, color, light, and the line of light on its edge
    fn steps(&self, m: Mat, t: &Tint) -> [V3; 4] {
        let base = |c: Option<V3>, own: &str| self.lit(c.unwrap_or_else(|| hex(own)));
        let vivid = |c: V3, k: f64| { let g = (c[0] + c[1] + c[2]) / 3.0; c.map(|x| clamp01(g + (x - g) * k)) };
        let s = vivid(base(t.skin, "#ee6a4d"), 1.32);
        let to = |a: V3, b: V3, k: f64| mix3(a, b, k);
        // Red falls into violet by itself and takes the warm light well. Purple, green and blue would go gray on the way,
        // so they darken and glow inside their own color. Yellow would go brown: it burns down to orange first.
        let top = s[0].max(s[1]).max(s[2]).max(1e-6);
        let green = smooth(-0.02, 0.08, (s[1] - s[0]) / top);
        let cool = green.max(1.0 - smooth(0.12, 0.5, (s[0] - s[2]) / top));
        let yellow = (1.0 - green) * smooth(0.45, 0.65, s[1] / top) * smooth(0.05, 0.25, (s[1] - s[2]) / top);
        let deep = [s[0] * mix(0.1, 0.3, smooth(0.0, 0.2, (s[0] - s[1]) / top)), s[1] * 0.4, s[2] * 0.72];
        let dark = to(to(self.shadow, [0.62 * s[0], 0.24 * s[1], 0.2 * s[2] + 0.25 * self.shadow[2]], yellow), deep, cool);
        // White has no color to keep, it takes the sky's
        let white = 1.0 - smooth(0.08, 0.34, 1.0 - s[0].min(s[1]).min(s[2]) / top);
        let dim = to(to(s, dark, 0.5), mul([0.7, 0.63, 0.9], top), white);
        let light = to(self.glow, to(mul(s, 1.0 / top), [1.0, 1.0, 0.94], 0.42), 0.85 * cool);
        let (felt, band) = (base(t.felt, "#2c3660"), base(t.band, "#f0dcb4"));
        let own = t.skin.is_some();
        let pale = mix(0.28, 1.0, smooth(0.08, 0.5, top));
        // Drawn on a body: they follow its color
        let hot = |k: f64, own_way: V3, c: &str, share: f64| if own { to(s, own_way, k) } else { to(s, self.lit(hex(c)), share) };
        match m {
            Mat::Skin => [dim, s, to(s, light, 0.62), self.rim],
            Mat::Spot => [hot(0.75, dark, "#5c0f66", 0.68), hot(0.55, mul(dark, 1.15), "#a3123f", 0.55), hot(0.42, dark, "#d8323a", 0.6), self.rim],
            Mat::Blush => [hot(mix(0.46, 0.66, cool), hex("#d8408e"), "#d02a86", 0.6), hot(mix(0.5, 0.76, cool), hex("#ff6f8f"), "#ff5f8f", 0.7), hot(mix(0.52, 0.8, cool), hex("#ff8f98"), "#ff7f8f", 0.7), hex("#ffd0c0")],
            Mat::Sucker => if own { [to(s, dark, 0.2), to(s, [1.0, 0.94, 0.86], 0.62), to(s, [1.0, 0.96, 0.88], 0.78), self.rim] } else { ["#d9659a", "#ffc3b4", "#ffe2c4", "#fff0c8"].map(|c| self.lit(hex(c))) },
            Mat::Eye => { let c = t.eye.map_or([1.0; 3], |c| self.lit(c)); [to(c, self.shadow, 0.28), c, c, c] }
            Mat::Iris => h(["#e88a1e", "#ffb62e", "#ffd057", "#ffd057"]),
            Mat::Pupil => [t.mark.map_or(hex("#260b3f"), |c| self.lit(c)); 4],
            Mat::Glint => [[1.0; 3]; 4],
            Mat::Line => [if let Some(c) = t.mark { self.lit(c) } else if own { mix3(mul(s, 0.22), hex("#3a0d45"), 0.55) } else { hex("#5a0d45") }; 4],
            Mat::Felt => {
                // Dark and cool felt catches a violet light, warm felt its own
                let warm = smooth(0.08, 0.24, felt[0] - felt[2]);
                let v = vivid(felt, 1.0 + 0.3 * warm);
                [to(v, mix3(hex("#150b45"), mul(self.shadow, 0.7), warm), mix(0.62, 0.5, warm)), to(v, hex("#2b2a86"), 0.5 * (1.0 - warm)), to(v, mix3(hex("#6f68e0"), hex("#ff8f7a"), warm), mix(0.62, 0.42, warm)), hex("#ffe2b4")]
            }
            Mat::Band => [to(band, to(self.shadow, hex("#d08ad0"), 0.45), 0.55), band, to(band, hex("#fff6dc"), 0.8), [1.0; 3]],
            Mat::Lining => { let l = if t.felt.is_some() { mix3(mul(felt, 0.3), hex("#1a0b3d"), 0.6) } else { hex("#23124f") }; [mul(l, 0.72), l, add(mul(l, 1.2), [0.02, 0.02, 0.05]), hex("#ffc27d")] }
            // The light on something black is gray, or nobody could tell that it is black
            Mat::Metal => [to(dim, self.shadow, 0.3), s, to(s, to(to(s, light, 0.6), [1.0; 3], 0.55), pale), to(s, self.rim, pale)],
            Mat::Glass => [to(s, dim, 0.4), to(s, [1.0; 3], 0.15), [1.0; 3], [1.0; 3]],
            Mat::Light => { let c = t.eye.or(t.paint).unwrap_or(hex("#ffc861")); [mul(c, 0.8), c, mix3(c, hex("#fffbe8"), if t.eye.is_some() { 0.25 } else { 0.8 }), [1.0; 3]] }
            Mat::Plain | Mat::Wood | Mat::Cloth | Mat::Stone => [dim, s, to(s, light, 0.45 * pale), to(s, self.rim, pale)],
            _ => [[1.0, 0.0, 1.0]; 4],
        }
    }

    /// The steps of every material in every color set. The fourth number says whether a material gets the hot line.
    pub fn table(&self, tints: &[Tint]) -> Vec<f32> {
        let plain = [Tint::default()];
        let sets = if tints.is_empty() { &plain[..] } else { tints };
        sets.iter().flat_map(|t| Mat::ALL.into_iter().flat_map(|m| {
            let edge = matches!(m, Mat::Skin | Mat::Spot | Mat::Felt | Mat::Band | Mat::Plain | Mat::Wood | Mat::Metal | Mat::Cloth | Mat::Stone) as u8 as f32;
            self.steps(m, t).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32, edge])
        }).collect::<Vec<_>>()).flatten().collect()
    }
}
