//! The wind of the whole film.
use arveni::model::{Act, Film};
use g_core::*;

/// How fast the front of a gust crosses the hill, in meters per second
const FRONT: f64 = 16.0;
const RATE: f64 = 240.0;

struct Gust {
    a: f64, b: f64, power: f64,
    /// Already blowing when the shot opens: the cut hides the change
    from_cut: bool,
    /// A later shot that opens with "calm" or "breeze" silences it on that cut
    stop: f64,
}
struct Breeze { t: f64, power: f64, from_cut: bool }

/// The wind of the whole film: breezes, and gusts that travel across the hill
pub struct Wind {
    pub dir: V3,
    gusts: Vec<Gust>,
    breezes: Vec<Breeze>,
    /// Steady wind at the start of the film
    first: f64,
    /// How far the waves in the air have moved by each moment
    travel: Vec<f64>,
}

impl Wind {
    pub fn new(film: &Film) -> Wind {
        let (mut gusts, mut breezes) = (Vec::<Gust>::new(), Vec::new());
        for shot in &film.shots { for e in shot.events.iter().filter(|e| e.who == "wind") {
            let (t, from_cut) = (shot.start + e.t, e.t == 0.0);
            match e.act {
                Act::Gust { power, dur } => gusts.push(Gust { a: t, b: t + dur, power, from_cut, stop: f64::INFINITY }),
                Act::Breeze { power } => {
                    // Asking for a breeze or calm means now, so it also ends gusts that began earlier
                    for g in gusts.iter_mut().filter(|g| g.a < t) { if from_cut { g.stop = g.stop.min(t); } else { g.b = g.b.min(t); } }
                    breezes.push(Breeze { t, power, from_cut });
                }
                _ => {}
            }
        } }
        let mut w = Wind { dir: norm([-0.94, 0.0, -0.34]), gusts, breezes, first: film.place.breeze, travel: vec![0.0] };
        // Strong wind carries its waves faster. Adding that up keeps them moving smoothly however late in the film the wind changes.
        let speed = |s: f64| 0.9 + s * 1.3;
        let (mut far, mut last) = (0.0, speed(w.strength(0.0)));
        for i in 1..=((film.dur.max(0.0) + 2.0) * RATE) as usize {
            let now = speed(w.strength(i as f64 / RATE));
            far += (last + now) * 0.5 / RATE;
            last = now;
            w.travel.push(far);
        }
        w
    }

    /// Strength where a change arrives `lag` seconds after the middle of the hill feels it
    fn blow(&self, t: f64, lag: f64) -> f64 {
        let u = t - lag;
        let step = |at: f64| if t >= at { 1.0 } else { 0.0 };
        let base = self.breezes.iter().fold(self.first, |s, b| mix(s, b.power, if b.from_cut { step(b.t) } else { smooth(b.t, b.t + 1.2, u) }));
        self.gusts.iter().fold(base, |s, g| {
            let rise = if g.from_cut { step(g.a) } else { smooth(g.a, g.a + 0.55, u) };
            let fall = if t >= g.stop { 1.0 } else { smooth(g.b - 0.1, g.b + 0.9, u) };
            s.max(mix(base, g.power, rise * (1.0 - fall)))
        })
    }

    fn travelled(&self, t: f64) -> f64 {
        let x = t * RATE;
        let i = (x.max(0.0) as usize).min(self.travel.len().saturating_sub(2));
        match (self.travel.get(i), self.travel.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * (x - i as f64),
            _ => t,
        }
    }

    /// Overall strength, 0 to 1. It changes smoothly, except on a cut between shots.
    pub fn strength(&self, t: f64) -> f64 { self.blow(t, 0.0) }

    /// Strength at a place, with gusts arriving upwind first
    pub fn at(&self, p: V3, t: f64) -> f64 { self.now(t).at(p) }

    /// The same as `at`, for asking about many places at one moment
    pub fn now(&self, t: f64) -> Air<'_> { Air { wind: self, t, travelled: self.travelled(t) } }
}

/// The air at one moment
pub struct Air<'a> { wind: &'a Wind, t: f64, travelled: f64 }
impl Air<'_> {
    pub fn at(&self, p: V3) -> f64 {
        let along = p[0] * self.wind.dir[0] + p[2] * self.wind.dir[2];
        let s = self.wind.blow(self.t, clamp(along / FRONT, -1.5, 1.5));
        let wave = noise(along * 0.16 - self.travelled, p[1] * 0.12, p[2] * 0.1);
        let fine = noise(along * 0.55 - self.t * 2.6, p[1] * 0.4, p[2] * 0.4 + 9.0);
        s * (0.72 + 0.55 * wave + 0.2 * fine)
    }
}
