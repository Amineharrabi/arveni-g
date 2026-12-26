//! The clay itself: five bars for a whole landscape, whatever people brought with them, and the lamps of each hour.
use crate::shade::{Palette, Ramps};
use arveni::model::{Cover, Species, Time};
use g_core::*;

/// How a piece was made. The shader gives each its own surface.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// Cut or turned: built things
    Smooth,
    /// Touched again for every pose
    Skin,
    /// Small and pressed flat
    Face,
    /// Drawn into something soft with a blunt tool
    Groove,
    /// The slab everything stands on
    Ground,
    /// Pinched out of it
    Pinch,
    /// Smeared upward with a thumb
    Bark,
    /// A pellet pressed flat between two fingers
    Pellet,
    /// Rolled out under a palm
    Roll,
    /// Cut out of a slab
    Slab,
    Wire,
    /// Shines by itself
    Glow,
    /// Painted cardboard behind everything
    Board,
}

/// Everything that is scenery. These are the materials of a color set of its own, after those people bring.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bit { Ground, Dark, Pinch, Pinched, Oak, Pine, Birch, OakWood, PineWood, BirchWood, Dab, Sea, Deep, Foam, Field, Slope, Land, Coast, Cloud, Light, Seas, Star, Petal, Heart, Wire, Title, Board }
const BITS: usize = 27;

/// The lamps and the painted board of one hour
#[derive(Clone, Copy, Debug)]
pub struct Hour {
    /// The one color of the board, as paint
    pub paint: V3,
    /// Light of the lamp and of the bright room around the table, linear
    pub key: V3, pub room: V3,
    /// Where the lamp hangs: degrees to the left of whoever holds the camera, and up
    pub side: f64, pub high: f64,
    /// How much light the board gets everywhere, and how much more where its own lamp points
    pub wash: [f64; 2],
}
impl Hour {
    pub fn of(time: Time) -> Hour {
        let h = |paint: &str, key: V3, room: V3, side, high, wash| Hour { paint: hex(paint), key, room, side, high, wash };
        match time {
            Time::Dawn => h("#e0aa98", [2.5, 1.98, 1.5], [0.62, 0.56, 0.66], 62.0, 30.0, [0.5, 0.75]),
            Time::Day => h("#9fc0c6", [2.45, 2.3, 2.04], [0.68, 0.72, 0.76], 44.0, 50.0, [0.62, 0.62]),
            Time::Dusk => h("#c98a62", [2.6, 1.72, 0.98], [0.5, 0.46, 0.62], 66.0, 26.0, [0.36, 0.85]),
            Time::Night => h("#35507a", [1.1, 1.3, 1.66], [0.26, 0.34, 0.56], 52.0, 42.0, [0.34, 0.8]),
        }
    }
}

/// How the eye reads a color, back to what light does
pub fn linear(c: V3) -> V3 { c.map(|v| clamp01(v).powf(2.2)) }
/// Two bars kneaded into one
fn knead(a: V3, b: V3, t: f64) -> V3 { mix3(a, b, t) }

/// The bars a landscape is made of. Everything in it is one of them, or two kneaded together.
#[derive(Clone, Copy, Debug)]
pub struct Bars { pub ground: V3, pub green: V3, pub wood: V3, pub water: V3, pub pale: V3 }
impl Bars {
    pub fn of(cover: Cover) -> Bars {
        let green = hex("#8a9a52");
        let ground = match cover { Cover::Grass => green, Cover::Sand => hex("#d2b07c"), Cover::Snow => hex("#e4e9ee") };
        Bars { ground, green, wood: hex("#86593f"), water: hex("#5a88a0"), pale: hex("#ece2cd") }
    }
    #[cfg(test)]
    pub fn all(&self) -> [V3; 5] { [self.ground, self.green, self.wood, self.water, self.pale] }
    /// Which two bars a piece is made of, and how much of the second is in it
    pub fn mixture(&self, bit: Bit, cover: Cover) -> (V3, V3, f64) {
        let b = self;
        let (dark, slope) = match cover { Cover::Grass => ((b.water, 0.42), 0.3), Cover::Sand => ((b.wood, 0.4), 0.22), Cover::Snow => ((b.water, 0.3), 0.2) };
        match bit {
            Bit::Ground | Bit::Field => (b.ground, b.ground, 0.0),
            Bit::Dark => (b.ground, dark.0, dark.1),
            Bit::Slope => (b.ground, dark.0, slope),
            Bit::Pinch => (b.ground, b.pale, 0.05),
            Bit::Pinched => (b.ground, b.water, 0.13),
            Bit::Oak => (b.green, b.wood, 0.16),
            Bit::Pine => (b.green, b.water, 0.55),
            Bit::Birch => (b.green, b.pale, 0.26),
            Bit::OakWood => (b.wood, b.wood, 0.0),
            Bit::PineWood => (b.wood, b.pale, 0.14),
            Bit::BirchWood => (b.pale, b.water, 0.08),
            Bit::Dab => (b.wood, b.water, 0.5),
            Bit::Sea => (b.water, b.water, 0.0),
            Bit::Deep => (b.water, b.pale, 0.2),
            Bit::Foam => (b.water, b.pale, 0.7),
            Bit::Land => (b.water, b.pale, 0.42),
            Bit::Coast => (b.water, b.green, 0.5),
            Bit::Cloud => (b.pale, b.water, 0.08),
            Bit::Light | Bit::Star | Bit::Petal | Bit::Title | Bit::Board => (b.pale, b.pale, 0.0),
            Bit::Seas => (b.pale, b.water, 0.3),
            Bit::Heart => (b.wood, b.pale, 0.4),
            Bit::Wire => (b.wood, b.water, 0.6),
        }
    }
    pub fn color(&self, bit: Bit, cover: Cover) -> V3 { let (a, b, t) = self.mixture(bit, cover); knead(a, b, t) }
}

fn hand(m: Mat) -> Hand {
    match m {
        Mat::Skin | Mat::Spot | Mat::Blush | Mat::Sucker => Hand::Skin,
        Mat::Eye | Mat::Iris | Mat::Pupil | Mat::Glint => Hand::Face,
        Mat::Line => Hand::Groove,
        Mat::Light => Hand::Glow,
        _ => Hand::Smooth,
    }
}
fn scenery(bit: Bit) -> Hand {
    match bit {
        Bit::Ground | Bit::Dark => Hand::Ground,
        Bit::Pinch | Bit::Pinched => Hand::Pinch,
        Bit::Oak | Bit::Pine | Bit::Birch | Bit::Petal | Bit::Heart | Bit::Star => Hand::Pellet,
        Bit::OakWood | Bit::PineWood | Bit::BirchWood | Bit::Dab => Hand::Bark,
        Bit::Sea | Bit::Deep | Bit::Foam => Hand::Roll,
        Bit::Field | Bit::Slope | Bit::Land | Bit::Coast | Bit::Light | Bit::Seas | Bit::Title => Hand::Slab,
        Bit::Cloud => Hand::Roll,
        Bit::Wire => Hand::Wire,
        Bit::Board => Hand::Board,
    }
}

/// Materials in a color set, seen or not
pub const ROOM: usize = 32;
/// Number of the color set that is the scenery
pub fn own(stage: &dyn Stage) -> u8 { stage.tints().len().clamp(1, 253) as u8 }
pub fn species(s: Species) -> (Bit, Bit) { match s { Species::Oak => (Bit::Oak, Bit::OakWood), Species::Pine => (Bit::Pine, Bit::PineWood), Species::Birch => (Bit::Birch, Bit::BirchWood) } }

/// Every clay of a film for the shader: its color, linear, and by whose hand it was made
pub fn all(stage: &dyn Stage) -> Vec<f32> {
    let mut out = Vec::new();
    let mut put = |c: V3, h: Hand| { let c = linear(c); out.extend([c[0] as f32, c[1] as f32, c[2] as f32, h as u8 as f32]); };
    // Colors in daylight are colors of clay. Whatever the hour does to them, its lamps do.
    for set in Ramps::new(stage, &Palette::of(Time::Day)).sets.iter().take(own(stage) as usize) {
        for m in 0..ROOM { match Mat::ALL.get(m) { Some(m) => put(set[*m as usize][2], hand(*m)), None => put([0.5; 3], Hand::Smooth) } }
    }
    let (bars, cover) = (Bars::of(stage.cover()), stage.cover());
    for b in 0..ROOM { match BIT.get(b) { Some(b) => put(bars.color(*b, cover), scenery(*b)), None => put([0.5; 3], Hand::Smooth) } }
    out
}
pub const BIT: [Bit; BITS] = [Bit::Ground, Bit::Dark, Bit::Pinch, Bit::Pinched, Bit::Oak, Bit::Pine, Bit::Birch, Bit::OakWood, Bit::PineWood, Bit::BirchWood, Bit::Dab, Bit::Sea, Bit::Deep, Bit::Foam,
    Bit::Field, Bit::Slope, Bit::Land, Bit::Coast, Bit::Cloud, Bit::Light, Bit::Seas, Bit::Star, Bit::Petal, Bit::Heart, Bit::Wire, Bit::Title, Bit::Board];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_dull_bars_make_a_landscape() {
        for cover in [Cover::Grass, Cover::Sand, Cover::Snow] {
            let bars = Bars::of(cover);
            for (i, b) in BIT.iter().enumerate() {
                assert_eq!(*b as usize, i);
                let c = bars.color(*b, cover);
                let (hi, lo) = (c.iter().copied().fold(0.0, f64::max), c.iter().copied().fold(1.0, f64::min));
                assert!((hi - lo) / hi <= 0.55, "{b:?} on {cover:?} is too strong: {c:?}");
                let (x, y, _) = bars.mixture(*b, cover);
                assert!(bars.all().contains(&x) && bars.all().contains(&y));
            }
        }
        for t in [Time::Dawn, Time::Day, Time::Dusk, Time::Night] { let p = Hour::of(t).paint; let (hi, lo) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2])); assert!((hi - lo) / hi <= 0.57, "{t:?}"); }
    }
}
