//! Four inks. Who gets which, and how much of the black block stays on it.
use arveni::model::Time;
use g_core::{eyes::lightness, *};
use g_draw::{apart, portrait};
use g_render::shade::{Palette, Ramps};
use std::collections::HashMap;

/// Paper, the black block, the color of the scenery and the color of whoever the film is about
#[derive(Clone, Copy, Debug)]
pub struct Inks { pub paper: V3, pub key: V3, pub a: V3, pub b: V3 }
/// What the black ink turns into where the page is dark
pub const PALE: &str = "#F1E6CF";
impl Inks {
    pub fn of(time: Time) -> Inks {
        let i = |c: [&str; 4]| { let [paper, key, a, b] = c.map(hex); Inks { paper, key, a, b } };
        i(match time {
            Time::Day => ["#F1E6CF", "#1D1B1A", "#6FA79B", "#D8492F"],
            Time::Dawn => ["#F6EBDD", "#2A2430", "#E9A79A", "#4F8A97"],
            Time::Dusk => ["#F3E3C6", "#221820", "#E58B3C", "#A62F3B"],
            Time::Night => ["#DDE3DC", "#101722", "#2E6A86", "#E7BE5A"],
        })
    }
}

/// The color block and the black one on one part of a body
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone { /** share of the scenery's ink, of the other one, nothing, and 1 where something is printed at all. On a page: the script's own color */ pub dye: [f64; 4], /** how dark it is by itself: 0 is cut free almost everywhere, 1 stays black but for its highlights */ pub dark: f64 }
pub const PAPER: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
const A: [f64; 4] = [1.0, 0.0, 0.0, 1.0];
const B: [f64; 4] = [0.0, 1.0, 0.0, 1.0];

/// Every material of every actor and prop, decided once for the film: whoever changes color between two shots is somebody else
pub struct Dress { pub actors: Vec<HashMap<(u8, u8), Tone>>, pub props: Vec<HashMap<(u8, u8), Tone>> }
impl Dress {
    pub fn new(stage: &dyn Stage) -> Dress {
        let (film, state) = (stage.film(), stage.at(0.0));
        let page = film.place.page.is_some();
        let ramps = Ramps::new(stage, &Palette::of(Time::Day));
        let mut seen = vec![0.0; state.actors.len()];
        for s in &film.shots { if let Some(x) = seen.get_mut(stage.at(s.start + 0.5 * s.dur).focus) { *x += s.dur; } }
        let hero = (0..seen.len()).min_by(|a, b| seen[*b].total_cmp(&seen[*a]));
        // Where there is no scenery, its ink is free for the others
        let other = if stage.plain().is_some() { A } else { PAPER };
        let of = |patches: &[Patch], own: [f64; 4]| -> HashMap<(u8, u8), Tone> {
            let main = portrait(&ramps, patches);
            patches.iter().map(|p| {
                let c = ramps.of(p.mat, p.tint)[2];
                let light = lightness(c) / 100.0;
                let same = apart(c, main) < 0.07;
                let dye = if page { [c[0], c[1], c[2], 1.0] } else if same { own } else if light > 0.72 || own != PAPER { if light < 0.45 { own } else { PAPER } } else { A };
                let dark = 1.0 - smooth(0.12, 0.82, light);
                // Whatever has a plate of its own is told by that, and not by how dark it is
                ((p.mat as u8, p.tint), Tone { dye, dark: if page { dark * 0.7 } else if same && own != PAPER { dark.min(0.45) } else { dark } })
            }).collect()
        };
        Dress {
            actors: state.actors.iter().enumerate().map(|(i, a)| of(&a.patches, if Some(i) == hero { B } else { other })).collect(),
            props: state.props.iter().map(|h| of(&h.patches, PAPER)).collect(),
        }
    }
    pub fn of(&self, actor: bool, i: usize, mat: Mat, tint: u8) -> Tone {
        (if actor { &self.actors } else { &self.props }).get(i).and_then(|d| d.get(&(mat as u8, tint))).copied().unwrap_or(Tone { dye: PAPER, dark: 0.4 })
    }
}
