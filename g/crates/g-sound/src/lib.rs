//! Every sound comes from the film's own timeline: its wind, its steps, its cues.
//! `story` decides what is played, `voice` plays it, `air` is the place, `room` and `master` finish it.
use arveni::model::{Film, Time};
use g_core::Timeline;

mod air;
mod body;
mod dsp;
mod master;
mod room;
mod story;
mod voice;
#[cfg(test)]
mod tests;

pub const RATE: u32 = 48_000;

/// What the timeline doesn't say about the place. Night has its own mode, level and crickets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting { pub time: Time, pub sea: bool, /** outdoors there is wind, on a flat page there is nothing */ pub open: bool }
impl Default for Setting { fn default() -> Self { Setting { time: Time::Dusk, sea: true, open: true } } }
impl From<&Film> for Setting { fn from(f: &Film) -> Self { Setting { time: f.place.sky.time, sea: f.place.sea, open: f.place.page.is_none() } } }
impl Setting { fn night(self) -> bool { self.time == Time::Night } }

/// Compose the soundtrack for a film at dusk by the sea. Prefer [`compose_in`] when the film is at hand.
/// Returns left and right, each -1 to 1, exactly as long as the film.
pub fn compose(timeline: &Timeline, seed: u32) -> [Vec<f32>; 2] { compose_in(timeline, seed, Setting::default()) }

/// Compose the soundtrack for a place: `compose_in(&timeline, film.seed, Setting::from(&film))`
pub fn compose_in(timeline: &Timeline, seed: u32, setting: Setting) -> [Vec<f32>; 2] {
    let score = story::read(timeline, seed, setting);
    let mut mix = dsp::Mix::new(samples(timeline));
    play(&mut mix, &score, seed);
    if setting.open { air::blow(&mut mix, timeline, &score.hushes, seed, setting); }
    master::finish(room::echo(mix, setting.night()), setting.night())
}

fn samples(timeline: &Timeline) -> usize {
    if timeline.dur.is_finite() { (timeline.dur.max(0.0) * RATE as f64).round() as usize } else { 0 }
}

/// Everything but the air
fn play(mix: &mut dsp::Mix, score: &story::Score, seed: u32) {
    let mut sound = Vec::new();
    for (i, n) in score.notes.iter().enumerate() {
        voice::render(n, score.root, i as i64 ^ (seed as i64) << 20, &mut sound);
        mix.add(n.at, &sound, n.pan, 1.0, n.room);
    }
    for (i, s) in score.sounds.iter().enumerate() {
        body::render(s, !(i as i64) ^ (seed as i64) << 20, &mut sound);
        mix.add(s.at, &sound, s.pan, s.gain, s.room);
    }
    for p in &score.pads { voice::pad(mix, p, score.root, &score.hushes); }
}
