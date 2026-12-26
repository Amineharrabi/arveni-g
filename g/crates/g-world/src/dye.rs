//! The color sets of a film. Every part that brings its own color gets one, and what is alike shares one.
use arveni::model::{Color, EyeKind, Make, Matter, Shape, Time};
use g_core::{eyes::*, *};

/// What skin looks like if nobody says anything: the look has its own mix for it, but eyes have to stand out from something
const SKIN: V3 = [0.933, 0.416, 0.302];

pub struct Colors { pub sets: Vec<Tint>, time: Time }
/// Colors of all areas of an eye or a mouth, and the set in which each of them is
#[derive(Clone, Copy, Debug)]
pub struct Dyed<const N: usize> { pub colors: [V3; N], pub tints: [u8; N] }

impl Colors {
    /// Set 0 is empty: coral skin, and ink felt with a cream band, are the look's own colors
    pub fn new(time: Time) -> Colors { Colors { sets: vec![Tint::default()], time } }
    pub fn set(&mut self, t: Tint) -> u8 {
        if let Some(i) = self.sets.iter().position(|s| *s == t) { return i as u8; }
        if self.sets.len() >= 200 { return 0; }
        self.sets.push(t);
        (self.sets.len() - 1) as u8
    }
    /// Everything that can be built, in one color
    pub fn paint(&mut self, c: &Color) -> u8 { self.set(Tint { paint: Some(c.rgb), skin: Some(c.rgb), felt: Some(c.rgb), band: Some(c.rgb), ..Tint::default() }) }
    /// The skin of a part, or that of the part it grows from
    pub fn skin(&mut self, c: Option<&Color>, above: Option<u8>) -> u8 {
        match (c, above) { (Some(c), _) => self.set(Tint { skin: Some(c.rgb).filter(|_| c.name != "coral"), ..Tint::default() }), (None, above) => above.unwrap_or(0) }
    }
    /// The same for what is on something built: without a color of its own, that has the color of what it is made of
    pub fn stuff(&mut self, of: Matter, tint: u8) -> u8 {
        let words = &arveni::words::words().make.of;
        let name = format!("{of:?}").to_lowercase();
        let own = self.sets[tint as usize].paint.or_else(|| words.0.iter().find(|(n, _)| *n == name).map(|(_, m)| hex(&m.color)));
        self.set(Tint { skin: own, ..self.sets[tint as usize].clone() })
    }
    fn of(&self, tint: u8) -> V3 { self.sets[tint as usize].skin.unwrap_or(SKIN) }

    /// Two materials of a face can wear different colors of one set, so only every further color of the same material needs another
    fn sort<const N: usize>(&mut self, on: u8, colors: [V3; N], mats: [(Role, Mat); N]) -> Dyed<N> {
        let mut own: [Vec<V3>; 2] = [vec![], vec![]];
        let place = mats.map(|(_, m)| match m { Mat::Eye | Mat::Light => Some(0), Mat::Pupil | Mat::Line => Some(1), _ => None });
        for (c, p) in colors.iter().zip(place) { if let Some(p) = p { if !own[p].contains(c) { own[p].push(*c); } } }
        let base = self.sets[on as usize].clone();
        let sets: Vec<u8> = (0..own[0].len().max(own[1].len())).map(|i| self.set(Tint { eye: own[0].get(i).or(own[0].last()).copied(), mark: own[1].get(i).or(own[1].last()).copied(), ..base.clone() })).collect();
        Dyed { colors, tints: std::array::from_fn(|k| place[k].and_then(|p| Some(sets[own[p].iter().position(|c| *c == colors[k])?])).unwrap_or(on)) }
    }
    /// Eyes on skin of this set. `own` is the color a script gives them.
    pub fn eyes(&mut self, kind: EyeKind, on: u8, own: Option<&Color>, make: &Make) -> Dyed<EYE> {
        let skin = self.of(on);
        let accent = make.parts.iter().filter(|p| !matches!(p.shape, Shape::Eyes { .. } | Shape::Stalks { .. } | Shape::Mouth { .. })).filter_map(|p| p.color.as_ref()).map(|c| c.rgb).find(|c| differs(*c, skin));
        self.sort(on, dyes(kind, skin, own.map(|c| c.rgb), accent, self.time), mats(kind))
    }
    pub fn mouth(&mut self, on: u8, own: Option<&Color>) -> Dyed<MOUTH> { self.sort(on, mouth_dyes(self.of(on), own.map(|c| c.rgb), self.time), MOUTH_MATS) }
}
