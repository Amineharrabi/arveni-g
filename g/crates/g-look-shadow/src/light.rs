//! The lamp, the cloth, and a handful of dyes. A thing has no color of its own here, only a color of light that it lets through.
use arveni::model::Time;
use g_core::*;
use g_draw::apart;

#[derive(Clone, Debug)]
pub struct Light {
    /// The cloth in front of the lamp, and in the corners
    pub mid: V3, pub edge: V3,
    /// What lets no light through, and the dyes for hide. The second is that of plants, the third that of sand.
    pub hide: V3, pub dyes: [V3; 4],
    /// Hide that nobody has dyed
    pub bare: V3,
    /// How much of the light passes the cloth around a disc that is cut out of it, and how much is left of it in the corners
    pub sheet: f64, pub low: f64,
}
impl Light {
    pub fn of(time: Time, snow: bool) -> Light {
        let l = |[mid, edge, hide]: [&str; 3], dyes: [&str; 4], bare: &str, [sheet, low]: [f64; 2]| Light { mid: hex(mid), edge: hex(edge), hide: hex(hide), dyes: dyes.map(hex), bare: hex(bare), sheet, low };
        let mut light = match time {
            Time::Day => l(["#fff1c9", "#e3913c", "#1a0f0a"], ["#d23420", "#3e8a3c", "#eda01c", "#2a6f9c"], "#f2dcab", [0.93, 0.5]),
            Time::Dawn => l(["#ffe3d0", "#c77e86", "#1d1018"], ["#cc3f63", "#4f8f66", "#f0ae4c", "#5468ac"], "#f3d8c4", [0.91, 0.42]),
            Time::Dusk => l(["#ffc46b", "#8e2f1b", "#160808"], ["#dc3418", "#6d7a22", "#f2a02c", "#2f7f78"], "#f4cf96", [0.88, 0.32]),
            Time::Night => l(["#cfe3e8", "#1c3a57", "#05080f"], ["#2f86b8", "#7a4fa8", "#ecc95a", "#c8466c"], "#dfe3dc", [0.82, 0.33]),
        };
        // Over snow the light is cold, or white hills would look like sand
        if snow && matches!(time, Time::Day | Time::Dawn) { light.edge = mix3(light.edge, hex("#84b0e2"), 0.9); light.mid = mix3(light.mid, [1.0; 3], 0.65); }
        light
    }
    /// The light through something that is dyed like this in daylight. Whoever was cast for a dye gets that one, everything else the nearest.
    pub fn through(&self, c: V3, cast: Option<usize>) -> V3 {
        let near = || (0..self.dyes.len() + 2).min_by(|a, b| apart(c, self.dye(*a)).total_cmp(&apart(c, self.dye(*b)))).unwrap_or(0);
        // Black, gray and white stay what they are
        let i = cast.filter(|_| strength(c) > 0.14).unwrap_or_else(near);
        if i > self.dyes.len() { return self.hide; }
        // Two dyes in one hide would be gray, but hide is dipped only once: it gets the strength of the dye, whatever its own color was
        let (d, m) = (self.dye(i), mix3(c, self.dye(i), 0.7));
        let (strong, now) = (strength(d).max(0.8 * strength(c)), strength(m).max(0.02));
        let (g, k) = (gray(m), (strong / now).min(2.2));
        let t = m.map(|x| clamp(g + (x - g) * k, 0.03, 1.0));
        mul(t, clamp(0.88 / t[0].max(t[1]).max(t[2]), 0.6, 1.25))
    }
    fn dye(&self, i: usize) -> V3 { self.dyes.get(i).copied().unwrap_or(if i == self.dyes.len() { self.bare } else { self.hide }) }
    /// A thinner gel of a color: `strong` 0 is no gel at all
    pub fn gel(&self, c: V3, strong: f64) -> V3 { let top = c[0].max(c[1]).max(c[2]).max(0.01); mix3([1.0; 3], mul(c, 1.0 / top), strong) }
}
pub fn gray(c: V3) -> f64 { c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11 }
fn strength(c: V3) -> f64 { c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]) }

#[cfg(test)]
#[test]
fn dyes_stay_apart_at_every_hour_and_black_stays_black() {
    for time in [Time::Day, Time::Dawn, Time::Dusk, Time::Night] {
        for snow in [false, true] {
            let light = Light::of(time, snow);
            // Even somebody gray-blue gets the dye it was cast for
            let four: Vec<V3> = (0..4).map(|i| light.through([0.3, 0.42, 0.5], Some(i))).collect();
            for i in 0..4 {
                assert!(four[i].iter().all(|x| *x >= 0.02 && *x <= 1.0) && four[i].iter().any(|x| *x > 0.5), "{time:?}: {:?} lets no light through", four[i]);
                for j in 0..i { assert!(apart(four[i], four[j]) > 0.12, "{time:?}: dyes {i} and {j}"); }
            }
            assert!(gray(light.through([0.02, 0.02, 0.03], Some(1))) < 0.12);
        }
    }
}
