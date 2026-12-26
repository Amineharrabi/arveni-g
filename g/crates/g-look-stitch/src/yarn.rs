//! The basket: which cloth, and which threads. A film has few of them, and none is ever mixed or faded. What is darker is sewn with a darker thread.
use arveni::model::{Cover, Species, Time};
use g_core::{eyes::lightness, *};
use g_render::shade::{tree_tint, Palette, Ramps, Soil};

/// Dark, middle and light thread of one color
pub type Trio = [V3; 3];

#[derive(Clone, Debug)]
pub struct Yarn {
    pub cloth: V3,
    /// For outlines
    pub outline: V3,
    pub leaf: [V3; 2], pub water: V3, pub wood: V3, pub metal: V3, pub cream: V3,
    pub cloud: V3, pub land: V3,
    /// What the ground is sewn with: a dark thread and a light one
    pub soil: [V3; 2],
    /// For the darning in shadows, and for letters, so that both can be seen on this cloth
    pub shade: V3, pub letter: V3,
    time: Time, dyes: Vec<Vec<Trio>>,
}
/// The same color looks different at another hour
fn hour(time: Time, c: V3) -> V3 {
    let g = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    match time {
        Time::Day => c,
        Time::Dawn => [c[0], c[1] * 0.95, mix(c[2], 0.75, 0.08)],
        Time::Dusk => [c[0], c[1] * 0.88, c[2] * 0.86],
        Time::Night => [mix(c[0], g, 0.12) * 0.80, mix(c[1], g, 0.12) * 0.86, mix(c[2], g, 0.12) * 0.98],
    }
}
impl Yarn {
    pub fn here(stage: &dyn Stage) -> Yarn {
        let film = stage.film();
        let page = film.place.page.as_ref().map(|p| p.color.rgb);
        // A place that is nothing has no hour
        let time = if page.is_some() || stage.plain().is_some() { Time::Day } else { stage.sky().time };
        let [cloth, outline, dark, light, water, wood, metal] = match time {
            Time::Dawn => ["#EBD3C6", "#4A3546", "#7F9A6A", "#B08FA8", "#8FA3C0", "#8A6250", "#E3B25A"],
            Time::Day => ["#E8DFCB", "#2E3440", "#5E8C4A", "#8FB05A", "#4F8FA8", "#7A5238", "#D8A93A"],
            Time::Dusk => ["#D9A184", "#3A1F33", "#6F6A35", "#8C3F52", "#5A4478", "#6A3A30", "#F0C04A"],
            Time::Night => ["#1F2B4A", "#0D1428", "#3F7A74", "#5F84B8", "#8FA8D0", "#6B6488", "#EFE3B8"],
        }.map(hex);
        let cream = hex(if time == Time::Night { "#EFE3B8" } else { "#FFF6E2" });
        let cloth = stage.plain().or(page).unwrap_or(cloth);
        let pale = lightness(cloth) > 45.0;
        let soil = match stage.cover() {
            Cover::Grass => [dark, light],
            of => { let s = Soil::of(of, time); [mix3(s.shade, outline, 0.2), if of == Cover::Snow { cream } else { s.lit }] }
        };
        let cloud = match time { Time::Day => water, Time::Dawn | Time::Night => light, Time::Dusk => cream };
        let trio = |c: V3| -> Trio {
            let c = hour(time, c);
            // On cloth of its own color a thread is lost
            let c = if page.is_some() || (lightness(c) - lightness(cloth)).abs() > 9.0 { c } else if pale { mul(c, 0.94) } else { mix3(c, cream, 0.22) };
            if stage.sky().behind { [mix3(mul(c, 0.34), outline, 0.35), mix3(mul(c, 0.5), outline, 0.25), mul(c, 0.7)] } else { [mul(c, 0.72), c, mix3(mul(c, 1.1), cream, 0.26)] }
        };
        let mut dyes: Vec<Vec<Trio>> = Ramps::new(stage, &Palette::of(Time::Day)).sets.iter().map(|set| set.iter().map(|r| trio(r[2])).collect()).collect();
        // Trees are scenery: they take the scenery's threads. Only a birch brings its own.
        for of in [Species::Oak, Species::Pine] { if let Some(set) = dyes.get_mut(tree_tint(stage, of) as usize) {
            set[Mat::Leaf as usize] = if of == Species::Pine { [mul(dark, 0.55), mul(dark, 0.72), dark] } else { [mul(dark, 0.72), dark, light] };
            set[Mat::Bark as usize] = [mul(wood, 0.72), wood, mix3(wood, cream, 0.3)];
        } }
        let shade = if pale { outline } else { mul(cloth, 0.45) };
        Yarn { cloth, outline, leaf: [dark, light], water, wood, metal, cream, cloud, land: dark, soil, shade, letter: if pale { outline } else { cream }, time, dyes }
    }
    pub fn of(&self, mat: Mat, tint: u8) -> &Trio { &self.dyes[(tint as usize).min(self.dyes.len() - 1)][mat as usize] }
    /// All of them, by color set and then by material
    pub fn sets(&self) -> &[Vec<Trio>] { &self.dyes }
    /// For a mark of an eye or a mouth, whose color is given as it looks by day
    pub fn face(&self, c: V3) -> V3 { hour(self.time, c) }
}
