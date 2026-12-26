//! From what happens to what is played.
//!
//! All melody lives in one five-note scale, so nothing can clash. Its major side is home. Its minor side, one step
//! lower in the same scale, is worry when something is lost, and it is where nights begin. Chords move underneath.
use crate::{air::wind_at, body::{Kind, Sound}, voice::*, Setting};
use arveni::model::{Act, Time};
use g_core::{math::*, Cue, Timeline};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chord { Home, Open, Low, Search, Lean, Silence }
use Chord::*;
impl Chord {
    /// Four middle notes and a bass, in semitones above the root
    fn notes(self) -> ([f64; 4], f64) {
        match self {
            Home => ([0.0, 7.0, 14.0, 16.0], -12.0),
            Open => ([0.0, 4.0, 9.0, 14.0], -7.0),
            Low => ([-3.0, 4.0, 7.0, 12.0], -3.0),
            Search => ([2.0, 9.0, 12.0, 19.0], -10.0),
            Lean => ([2.0, 7.0, 9.0, 14.0], -5.0),
            Silence => ([0.0; 4], 0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood { Rest, Lost, Found }

pub struct Score {
    /// Pitch of the home note, in hertz
    pub root: f64,
    pub notes: Vec<Note>, pub pads: Vec<Pad>, pub sounds: Vec<Sound>,
    /// Moments when everything holds its breath
    pub hushes: Vec<f64>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub chords: Vec<(f64, Chord)>,
}

const SCALE: [i32; 5] = [0, 2, 4, 7, 9];
/// A step of the five-note scale to semitones. Five steps are an octave.
pub fn step(s: i32) -> f64 { (SCALE[s.rem_euclid(5) as usize] + 12 * s.div_euclid(5)) as f64 }

/// The film's own tune. The seed picks one, and it comes back when things turn out well.
const TUNES: [[i32; 5]; 5] = [[5, 9, 7, 10, 8], [5, 7, 10, 9, 7], [7, 8, 10, 8, 9], [9, 7, 5, 8, 10], [5, 8, 7, 9, 7]];
const TUNE_AT: [f64; 5] = [0.0, 0.48, 0.96, 1.2, 1.92];
const TUNE_LEN: f64 = 1.92;

/// How long a jump lasts and when the arms close on the prop, as the world plays it
const AIR: f64 = 0.95;
const GRAB: f64 = 0.44;
/// How long a prop takes from one head to the next, or from a hand to a head
const FROM_HEAD: f64 = 1.95;
const FROM_HAND: f64 = 1.4;
/// A sleeper's breath, in step with the picture
const BREATH: f64 = TAU / 2.3;

/// Everyone who does something, with an instrument chosen by name
struct Cast { all: Vec<(String, Voice, f64)>, /** those who can play a tune */ players: Vec<Voice> }
impl Cast {
    fn new(tl: &Timeline, cues: &[Cue]) -> Self {
        let mut c = Cast { all: Vec::new(), players: Vec::new() };
        for cue in cues {
            match &cue.act {
                Act::Gust { .. } | Act::Breeze { .. } | Act::Title { .. } => {}
                Act::Lift | Act::Tumble => { c.meet(&cue.who); }
                act => {
                    c.join(&cue.who);
                    if let Act::Give { to, .. } = act { c.join(to); }
                }
            }
        }
        for (_, who) in &tl.steps { c.meet(who); }
        c
    }
    fn join(&mut self, who: &str) { let v = self.meet(who); if !self.players.contains(&v) { self.players.push(v); } }
    fn meet(&mut self, who: &str) -> Voice {
        if let Some(found) = self.all.iter().find(|a| a.0 == who) { return found.1; }
        const COLORS: [Color; 6] = [Color::Whistle, Color::Harp, Color::Felt, Color::Glass, Color::Wood, Color::Reed];
        let h = name_hash(who);
        let part = |shift: u32| (h >> shift & 255) as f64 / 255.0;
        // Two characters share a color only when all are taken
        let free = |c: &Color| self.all.len() >= COLORS.len() || self.all.iter().all(|a| a.1.color != *c);
        let color = (0..COLORS.len()).map(|i| COLORS[(h as usize + i) % COLORS.len()]).find(free).unwrap_or(Color::Harp);
        let voice = Voice { color, bright: mix(0.85, 1.12, part(8)), pan: mix(-0.35, 0.35, part(16)) };
        self.all.push((who.to_string(), voice, mix(0.85, 1.2, part(12))));
        voice
    }
    fn voice(&self, who: &str) -> Voice { self.all.iter().find(|a| a.0 == who).map_or(TELLER, |a| a.1) }
    fn size(&self, who: &str) -> f64 { self.all.iter().find(|a| a.0 == who).map_or(1.0, |a| a.2) }
}
fn name_hash(name: &str) -> u32 {
    let mut h = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h ^ (h >> 12)
}

/// A few notes that belong together. When two want the same moment, the lighter one waits, shortens or stays silent.
struct Phrase { at: f64, weight: u8, /** seconds it may be late */ wait: f64, notes: Vec<Note> }
impl Phrase {
    fn end(&self) -> f64 { self.at + self.notes.iter().map(|n| n.at + n.len.min(0.25)).fold(0.0, f64::max) }
}
/// Weight of phrases tied to the picture. They never move.
const TIED: u8 = 5;

struct Pen { phrases: Vec<Phrase>, sounds: Vec<Sound> }
impl Pen {
    /// Notes are (seconds after `at`, step, length)
    fn line(&mut self, at: f64, weight: u8, wait: f64, voice: Voice, vel: f64, notes: &[(f64, i32, f64)]) {
        self.play(at, weight, wait, notes.iter().map(|&(t, s, len)| tone(t, s, len, vel, voice)).collect());
    }
    fn play(&mut self, at: f64, weight: u8, wait: f64, notes: Vec<Note>) { if !notes.is_empty() { self.phrases.push(Phrase { at, weight, wait, notes }); } }
    fn sound(&mut self, at: f64, kind: Kind, size: f64, len: f64, gain: f64, pan: f64) {
        self.sounds.push(Sound { at, kind, size, len, gain, pan, room: 0.3 });
    }
}
fn tone(at: f64, s: i32, len: f64, vel: f64, voice: Voice) -> Note { Note { at, pitch: step(s), len, vel, pan: voice.pan, room: 0.35, voice } }

pub fn read(tl: &Timeline, seed: u32, set: Setting) -> Score {
    let night = set.night();
    // Each time of day has its own home note
    let root = hz(146.83, match set.time { Time::Dusk => 0.0, Time::Day => 2.0, Time::Dawn | Time::Night => 3.0 });
    let dur = if tl.dur.is_finite() { tl.dur.max(0.0) } else { 0.0 };
    let mut cues: Vec<Cue> = tl.cues.iter().filter(|c| c.t >= 0.0 && c.t < dur).cloned().collect();
    cues.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut shots: Vec<(f64, f64)> = tl.shots.iter().filter(|s| s.0 >= 0.0 && s.0 < dur && s.1 > 0.0).map(|s| (s.0, (s.0 + s.1).min(dur))).collect();
    shots.sort_by(|a, b| a.0.total_cmp(&b.0));
    if shots.is_empty() { shots.push((0.0, dur)); }
    let shot_at = |t: f64| shots.iter().rev().find(|s| s.0 <= t + 1e-6).copied().unwrap_or(shots[0]);
    let cast = Cast::new(tl, &cues);
    // Does the same one do something else around the same time?
    let near = |t: f64, who: &str, back: f64, ahead: f64, is: &dyn Fn(&Act) -> bool| cues.iter().find(|c| c.who == who && c.t >= t - back && c.t <= t + ahead && is(&c.act)).map(|c| c.t);

    // ------------------------------------------------- what is lost, and when it is found
    let mut loose: BTreeSet<&str> = BTreeSet::new();
    let mut moods = vec![(0.0, Mood::Rest)];
    let mut marks: Vec<(f64, Chord)> = Vec::new();
    let mut hushes = Vec::new();
    let mut runs: Vec<(f64, f64)> = Vec::new();
    for c in &cues {
        match &c.act {
            Act::Lift | Act::Tumble => if loose.insert(&c.who) { moods.push((c.t, Mood::Lost)); marks.push((c.t, Low)); },
            Act::Watch { target } if loose.contains(target.as_str()) => marks.push((c.t, Search)),
            Act::Catch { target } => {
                let at = near(c.t, &c.who, 1.0, 0.0, &|a| *a == Act::Leap).unwrap_or(c.t) + GRAB;
                loose.remove(target.as_str());
                if loose.is_empty() { moods.push((at, Mood::Found)); marks.push((at, Home)); } else { marks.push((at, Open)); }
            }
            Act::Wear { target } => {
                loose.remove(target.as_str());
                // The oldest way to say amen
                if loose.is_empty() { moods.push((c.t, Mood::Found)); marks.push((c.t, Open)); marks.push((c.t + 1.0, Home)); }
            }
            Act::Give { target, .. } => {
                loose.remove(target.as_str());
                let there = c.t + passing(tl, &cues, target, c.t);
                marks.push((c.t, Lean));
                marks.push((there, Home));
                if loose.is_empty() { moods.push((there, Mood::Found)); }
            }
            Act::Startle => if hushes.last().is_none_or(|h| c.t - h > 0.2) { hushes.push(c.t) },
            Act::Chase { .. } => {
                let end = cues.iter().find(|d| d.who == c.who && d.t > c.t && matches!(d.act, Act::Leap | Act::Catch { .. })).map_or(dur, |d| d.t).min(shot_at(c.t).1);
                // One run at a time is enough for any film
                if end - c.t > 0.5 && runs.last().is_none_or(|r| r.1 <= c.t + 0.05) { runs.push((c.t, end)); }
            }
            _ => {}
        }
    }
    moods.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mood_at = |t: f64| moods.iter().rev().find(|m| m.0 <= t + 1e-6).map_or(Mood::Rest, |m| m.1);
    // One step down in the scale turns the same tune from major to minor
    let side = |t: f64| match mood_at(t) { Mood::Found => 0, Mood::Lost => -1, Mood::Rest => if night { -1 } else { 0 } };

    let mut pen = Pen { phrases: Vec::new(), sounds: Vec::new() };
    let mut last_smile: Option<(f64, &str)> = None;
    for c in &cues {
        let (t, who, voice, s) = (c.t, c.who.as_str(), cast.voice(&c.who), side(c.t));
        let end = shot_at(t).1;
        match &c.act {
            Act::Title { text, by_word } => title(&mut pen, t, end, text, *by_word, s, TUNES[(seed as usize + 4) % 5]),
            Act::Doze => {
                // Whoever sleeps goes on sleeping, through any cut, until they do something else
                let until = cues.iter().find(|d| d.who == c.who && d.t > t).map_or(dur, |d| d.t);
                for k in 0.. {
                    let exhale = t + BREATH * (k as f64 + 0.25);
                    if exhale + 0.9 > until || k > 2000 { break; }
                    let soft = 0.35 + 0.65 * (-(k as f64) / 5.0).exp(); // the ear gets used to it
                    if k > 0 { pen.sound(exhale - 1.12, Kind::In, cast.size(who), 1.05, 0.019 * soft, voice.pan * 0.5); }
                    pen.sound(exhale, Kind::Out, cast.size(who), 1.35f64.min(until - exhale), 0.022 * soft, voice.pan * 0.5);
                    if k % 3 == 1 && k < 12 { pen.line(exhale + 0.1, 1, 0.8, voice, 0.035, &[(0.0, 7 + s, 0.8), (0.7, 5 + s, 1.3)]); }
                }
            }
            Act::Wake => if near(t, who, 0.35, 0.35, &|a| *a == Act::Startle).is_none() {
                pen.line(t, 3, 0.5, voice, 0.065, &[(0.0, 5 + s, 0.4), (0.18, 8 + s, 1.2)]);
            },
            Act::Startle => {
                pen.sound(t + 0.02, Kind::Gasp, cast.size(who), 0.3, 0.055, voice.pan * 0.5);
                pen.line(t + 0.16, TIED, 0.0, voice, 0.11, &[(0.0, 12, 0.18), (0.11, 14, 0.4)]);
                pen.line(t + 0.16, TIED, 0.0, TELLER, 0.055, &[(0.0, 12, 0.5), (0.11, 14, 0.7)]);
            }
            Act::Smile => {
                let answer = last_smile.is_some_and(|(before, other)| t - before < 2.5 && other != who);
                last_smile = Some((t, who));
                let (a, b, under) = if answer { (10, 12, 8) } else { (8, 10, 7) };
                pen.play(t + 0.05, 4, 1.0, vec![
                    tone(0.0, a + s, 0.34, 0.080, voice), tone(0.34, b + s, 1.4, 0.090, voice), tone(0.36, under + s, 1.4, 0.045, TELLER), tone(0.38, b + 5 + s, 1.2, 0.022, TELLER),
                ]);
            }
            Act::Watch { target } => {
                let lost = !safe(&cues, target, t);
                let (vel, notes): (f64, &[(f64, i32, f64)]) = match target.as_str() {
                    _ if lost => (0.075, &[(0.0, 9, 0.5), (0.4, 8, 0.5), (0.8, 6, 1.4)]),
                    "sky" => (0.045, &[(0.0, 10, 0.9), (0.8, 14, 1.8)]),
                    "viewer" => (0.045, &[(0.0, 9, 0.2), (0.14, 10, 1.0)]),
                    _ => (0.070, &[(0.0, 7, 0.3), (0.26, 9, 0.3), (0.52, 8, 1.0)]),
                };
                let notes: Vec<_> = notes.iter().map(|&(a, k, len)| (a, k + s, len)).collect();
                pen.line(t + 0.15, 2, 1.5, voice, vel, &notes);
            }
            Act::Wave { .. } => pen.line(t + 0.1, 3, 0.6, voice, 0.070, &[(0.0, 9 + s, 0.16), (0.17, 10 + s, 0.16), (0.34, 9 + s, 0.16), (0.51, 10 + s, 0.16), (0.85, 12 + s, 1.2)]),
            Act::Glide { .. } => {
                pen.sound(t, Kind::Slide, cast.size(who), 3.2f64.min(end - t), 0.022, voice.pan);
                pen.line(t + 0.1, 2, 0.6, voice, 0.080, &[(0.0, 2 + s, 0.6), (0.6, 4 + s, 0.6), (1.2, 5 + s, 0.6), (1.8, 7 + s, 1.3)]);
            }
            Act::Lift => {
                pen.sound(t - 0.05, Kind::Puff, 1.0, 0.5, 0.10, 0.1);
                // Off it goes
                let run = (0..8).map(|k| Note { pan: 0.2 - k as f64 * 0.12, ..tone(k as f64 * 0.062, 6 + k, 1.2, 0.05 + 0.006 * k as f64, TELLER) }).collect();
                pen.play(t, TIED, 0.0, run);
                pen.line(t + 0.75, 2, 0.3, voice, 0.045, &[(0.0, 8 + s, 0.4), (0.4, 6 + s, 0.8)]);
            }
            Act::Tumble => {
                let busy = near(t, who, 0.35, 0.35, &|a| *a == Act::Lift).is_some() || runs.iter().any(|r| t >= r.0 - 0.35 && t < r.1);
                if !busy { pen.line(t + 0.1, 2, 0.8, voice, 0.045, &[(0.0, 7 + s, 0.22), (0.22, 5 + s, 0.22), (0.44, 6 + s, 0.4), (0.88, 4 + s, 0.9)]); }
            }
            Act::Chase { .. } => if let Some(&(a, b)) = runs.iter().find(|r| r.0 == t) { chase(&mut pen, &mut marks, a, b, voice) },
            Act::Leap => leap(&mut pen, t),
            Act::Catch { .. } => {
                let jumped = near(t, who, 1.0, 0.0, &|a| *a == Act::Leap);
                if jumped.is_none() { leap(&mut pen, t); }
                // Got it: a wide chord, rolled so quickly it lands as one
                let grab = [(5, -0.4), (9, 0.4), (12, 0.0), (15, 0.2)];
                let mut notes: Vec<_> = grab.iter().enumerate().map(|(i, &(k, pan))| Note { pan, room: 0.5, ..tone(i as f64 * 0.013, k, 3.0, 0.105, TELLER) }).collect();
                notes.push(Note { room: 0.5, ..tone(0.0, 10, 1.6, 0.075, voice) });
                pen.play(jumped.unwrap_or(t) + GRAB, TIED, 0.0, notes);
            }
            Act::Wear { .. } => {
                let notes = [9, 10, 12, 10].iter().enumerate().flat_map(|(j, &k)| {
                    let (at, len): (f64, f64) = (j as f64 * 0.3, if j == 3 { 2.6 } else { 1.2 });
                    [Note { room: 0.5, ..tone(at, k, len.min(0.3 + j as f64 * 0.4), 0.090, voice) }, Note { pan: 0.2 - 0.1 * j as f64, room: 0.5, ..tone(at, k, len, 0.070, TELLER) }]
                });
                pen.play(t + 0.1, 4, 0.3, notes.collect());
            }
            Act::Give { target, to } => give(&mut pen, t, passing(tl, &cues, target, t), voice, cast.voice(to)),
            Act::Gust { .. } => {
                // The first gust after a title takes the letters with it
                let before = |a: &Cue| a.t >= shot_at(t).0 && a.t < t;
                let shown = cues.iter().rfind(|a| before(a) && matches!(a.act, Act::Title { .. }));
                if shown.is_some_and(|a| !cues.iter().any(|g| before(g) && g.t > a.t && matches!(g.act, Act::Gust { .. }))) {
                    let run = [12, 14, 13, 15, 14, 17].iter().enumerate().map(|(i, &k)| Note { pan: 0.1 - i as f64 * 0.16, room: 0.7, ..tone(i as f64 * 0.09, k + s, 0.9, 0.030 - 0.003 * i as f64, TELLER) });
                    pen.play(t + 0.3, 1, 0.3, run.collect());
                }
            }
            _ => {} // the wind itself says it, and machines have no voice yet
        }
    }
    footfalls(&mut pen, tl, &cast, dur);

    // ------------------------------------------------------------------- chords and the ending
    let busy_until = pen.phrases.iter().filter(|p| p.weight >= 4).map(Phrase::end).fold(0.0, f64::max);
    let tune = TUNES[(seed as usize + 4) % 5];
    let coda = dur - TUNE_LEN - 1.6;
    let lost = mood_at(dur) == Mood::Lost;
    let ends = dur >= 7.0 && busy_until + 0.8 < coda;
    if ends {
        let (s, last) = (side(dur), if lost { tune[4] } else if mood_at(dur) == Mood::Found || !night { 10 } else { 9 });
        let lead = cast.players.first().copied().unwrap_or(TELLER);
        let mut notes: Vec<_> = (0..5).map(|i| Note { room: 0.5, ..tone(TUNE_AT[i], if i == 4 { last } else { tune[i] + s }, if i == 4 { 1.6 } else { 0.46 }, 0.075, lead) }).collect();
        // A second character walks along below
        if let Some(&other) = cast.players.get(1) { notes.extend([0, 2, 4].map(|i| tone(TUNE_AT[i], if i == 4 { last - 2 } else { tune[i] + s - 2 }, 0.9, 0.050, other))); }
        notes.push(Note { room: 0.6, ..tone(TUNE_AT[4], last + 5, 1.6, 0.035, TELLER) });
        pen.play(coda, 4, 0.0, notes);
        marks.push((coda, if lost { Search } else { Open }));
        if !lost { marks.push((coda + TUNE_LEN, if mood_at(dur) == Mood::Found || !night { Home } else { Low })); }
    }
    let chords = harmony(marks, &shots, dur, night, &mood_at);
    let pads = chords.iter().enumerate().filter(|(_, c)| c.1 != Silence).map(|(i, &(at, chord))| {
        let end = chords.get(i + 1).map_or(dur, |c| c.0);
        let (found, run) = (mood_at(at) == Mood::Found, runs.iter().any(|r| at >= r.0 && at < r.1));
        let (rise, fall): (f64, f64) = if found && chord == Home { (0.35, 1.2) } else if run { (0.25, 0.4) } else { (1.2, 1.1) };
        let len = end - at + fall;
        let (notes, bass) = chord.notes();
        // Keep the bass between about 65 and 130 hertz, where small speakers still give a hint of it
        let mut bass = bass;
        while hz(root, bass) < 64.0 { bass += 12.0; }
        while hz(root, bass) >= 131.0 { bass -= 12.0; }
        let gain = 0.020 * if night { 0.8 } else { 1.0 } * if found { 1.4 } else if run { 0.8 } else { 1.0 };
        Pad { at, len, notes, bass, gain, rise: rise.min(len * 0.4), fall: fall.min(len * 0.5) }
    }).collect();

    let Pen { phrases, sounds } = pen;
    let mut notes = arrange(phrases, dur, |taken| filler(taken, dur, seed, &cast, tune, &side));
    // Nights are quieter, and a storm is no place for a loud tune
    for n in &mut notes { n.vel *= if night { 0.85 } else { 1.0 } * (1.0 + 0.15 * smooth(0.5, 1.0, wind_at(tl, n.at))); }
    Score { root, notes, pads, sounds, hushes, chords }
}

/// Is this thing safe on someone's head or in someone's hand at time `t`?
fn safe(cues: &[Cue], thing: &str, t: f64) -> bool {
    cues.iter().take_while(|c| c.t <= t).fold(true, |so_far, c| match &c.act {
        Act::Lift | Act::Tumble if c.who == thing => false,
        Act::Catch { target } | Act::Wear { target } | Act::Give { target, .. } if target == thing => true,
        _ => so_far,
    })
}

/// How long this prop will be on its way when it is given at time `t`
fn passing(tl: &Timeline, cues: &[Cue], thing: &str, t: f64) -> f64 {
    // The world knows best. Without it, the usual time has to do.
    if let Some(way) = tl.gifts.iter().find(|g| (g.0 - t).abs() < 1e-6).map(|g| g.1 - g.0).filter(|w| (0.3..6.0).contains(w)) { return way; }
    let last = cues.iter().rfind(|c| c.t < t && matches!(&c.act, Act::Catch { target } | Act::Wear { target } | Act::Give { target, .. } if target == thing));
    if last.is_some_and(|c| matches!(c.act, Act::Catch { .. })) { FROM_HAND } else { FROM_HEAD }
}

fn title(pen: &mut Pen, t: f64, end: f64, text: &str, by_word: bool, s: i32, tune: [i32; 5]) {
    const LETTERS: [i32; 7] = [5, 7, 9, 9, 10, 9, 12];
    let mut notes = Vec::new();
    if by_word {
        let words = text.split_whitespace().count();
        for i in 0..words {
            let k = if i + 1 == words { 7 } else { [5, 7, 6][i % 3] };
            for (j, up) in [0, 2, 4].into_iter().enumerate() { notes.push(tone(i as f64 * WORD + j as f64 * 0.035, k + up + s, 2.2, 0.085, TELLER)); }
        }
    } else {
        let last = text.chars().count().saturating_sub(1);
        let vel = 0.12 * (7.0 / (last + 1).max(7) as f64).powf(0.3);
        for (i, _) in text.chars().enumerate().filter(|(_, c)| !c.is_whitespace()) {
            let k = if i == last { 12 } else { LETTERS[i % 7] };
            notes.push(Note { pan: (-0.5 + i as f64 * 0.1).min(0.5), ..tone(i as f64 * 0.1, k + s, 2.2, vel, TELLER) });
        }
    }
    let done = notes.iter().map(|n| n.at).fold(0.0, f64::max);
    pen.play(t + 0.18, TIED, 0.0, notes);
    // Then the film's tune, alone
    let at = t + 0.18 + done + 0.92;
    let notes = (0..5).filter(|&i| at + TUNE_AT[i] < end - 0.1).map(|i| Note { pan: if i % 2 == 0 { 0.2 } else { -0.2 }, ..tone(TUNE_AT[i], tune[i] + s, 2.2, 0.078, TELLER) }).collect();
    pen.play(at, 3, 0.5, notes);
}
/// Seconds between words of a title that arrives word by word
const WORD: f64 = 0.35;

/// Running: a quick pattern over chords that lean forward, counted backward so the last one lands on the leap
fn chase(pen: &mut Pen, marks: &mut Vec<(f64, Chord)>, a: f64, b: f64, voice: Voice) {
    const BEAT: f64 = 0.15;
    const RUN: [i32; 16] = [5, 7, 9, 7, 10, 9, 7, 9, 4, 7, 8, 7, 9, 8, 7, 8];
    let count = ((b - a - 0.12) / BEAT).ceil() as usize;
    let mut notes = Vec::with_capacity(count * 2);
    for k in 0..count {
        let (at, left) = (k as f64 * BEAT, count - 1 - k);
        let (bar, pos) = (left / 8, 7 - left % 8);
        let chord = [Lean, Search, Open, Low][bar % 4];
        if pos == 0 || k == 0 { marks.push((a + at, chord)); }
        let near = 1.0 - (bar as f64 / 3.0).min(1.0); // grows toward the leap
        let s = RUN[15 - left % 16] - 1 + (bar == 0) as i32;
        // Every so often the pattern takes a breath
        if !(bar > 0 && pos == 5 || bar % 4 == 3 && pos == 3) {
            let vel = (0.058 + 0.034 * (k % 4 == 0) as u8 as f64) * mix(0.85, 1.12, near);
            notes.push(Note { pan: 0.35 * (k as f64 * 0.9).sin(), room: 0.18, ..tone(at, s, 0.9, vel, TELLER) });
            if pos % 4 == 0 || pos == 3 { notes.push(Note { room: 0.2, ..tone(at, s, 0.22, 0.060 * mix(0.8, 1.1, near), voice) }); }
        }
        if pos % 4 == 0 {
            let low = chord.notes().1 + 12.0;
            let pitch = if pos == 4 { low + if low > 4.0 { -5.0 } else { 7.0 } } else { low };
            notes.push(Note { pitch, pan: 0.0, room: 0.15, ..tone(at, 0, 1.2, 0.115, Voice { bright: 0.3, ..TELLER }) });
        }
    }
    pen.play(a, TIED, 0.0, notes);
}

fn leap(pen: &mut Pen, t: f64) {
    pen.sound(t - 0.02, Kind::Puff, 1.0, 0.6, 0.07, 0.0);
    pen.play((t - 0.02).max(0.0), TIED, 0.0, (0..7).map(|j| tone(j as f64 * 0.055, 7 + j, 0.8, 0.055 + 0.004 * j as f64, TELLER)).collect());
    pen.sound(t + AIR, Kind::Land, 1.0, 0.26, 0.13, 0.0);
}

/// Handing over a prop is a small ceremony: a slow call and a low drum while it is on its way,
/// and an answer from the one who receives it at the moment it arrives
fn give(pen: &mut Pen, t: f64, way: f64, from: Voice, to: Voice) {
    let drum = |at: f64, pitch: f64, vel: f64| Note { pitch, pan: 0.0, room: 0.5, ..tone(at, 0, 1.4, vel, Voice { color: Color::Wood, bright: 0.4, pan: 0.0 }) };
    let mut notes = vec![drum(0.0, -5.0, 0.08), drum(way * 0.5, -5.0, 0.06), drum(way, 0.0, 0.10), drum(way + 0.02, -12.0, 0.08)];
    notes.extend([(0.0, 5, 0.20), (0.25, 5, 0.10), (0.375, 6, 0.10), (0.5, 8, 0.42)].map(|(a, k, len)| Note { room: 0.45, ..tone(a * way, k, len * way, 0.085, from) }));
    notes.extend([(0.0, 10, 0.26), (0.28, 13, 1.7)].map(|(a, k, len)| Note { room: 0.5, ..tone(way + a, k, len, 0.085, to) }));
    notes.extend([(0.0, 7, 0.050, from), (0.28, 12, 0.050, TELLER), (0.31, 15, 0.045, TELLER), (0.34, 17, 0.035, TELLER)].map(|(a, k, vel, v)| Note { room: 0.6, ..tone(way + a, k, 2.2, vel, v) }));
    pen.play(t, TIED, 0.0, notes);
}

fn footfalls(pen: &mut Pen, tl: &Timeline, cast: &Cast, dur: f64) {
    let mut steps: Vec<_> = tl.steps.iter().filter(|s| s.0 >= 0.0 && s.0 < dur).collect();
    steps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut before = -1.0;
    for (i, (t, who)) in steps.into_iter().enumerate() {
        // Many feet at once are one softer sound
        let crowd = smooth(0.0, 0.08, t - before);
        before = *t;
        if crowd < 0.1 { continue; }
        let r = hash(i as i64, 41);
        // Whoever goes to see somebody treads more softly than in a chase
        let going = tl.cues.iter().filter(|c| c.who == *who && c.t <= *t && matches!(c.act, Act::Chase { .. } | Act::Glide { .. })).max_by(|a, b| a.t.total_cmp(&b.t));
        let tread = if going.is_some_and(|c| matches!(c.act, Act::Glide { .. })) { 0.05 } else { 0.085 };
        pen.sound(*t, Kind::Step, cast.size(who) * mix(0.88, 1.18, r), 0.13, tread * mix(0.75, 1.1, hash(i as i64, 42)) * mix(0.4, 1.0, crowd), 0.15 + cast.voice(who).pan * 0.3 + 0.2 * (r - 0.5));
    }
}

/// Chords for the whole film: the story's own, one at each cut, and slow changes where nothing happens
fn harmony(mut marks: Vec<(f64, Chord)>, shots: &[(f64, f64)], dur: f64, night: bool, mood_at: &dyn Fn(f64) -> Mood) -> Vec<(f64, Chord)> {
    let calm = |i: usize, t: f64| match (mood_at(t), i % 4) {
        (Mood::Lost, 0 | 2) => Search,
        (Mood::Lost, _) => Low,
        (_, 1) => Open,
        (_, 3) => Silence,
        (Mood::Rest, _) if night => Low,
        _ => Home,
    };
    marks.retain(|m| m.0 < dur);
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut story: Vec<(f64, Chord)> = Vec::new();
    for m in marks {
        // Of two at nearly the same moment the later one is what the listener is left with
        if story.last().is_some_and(|l| m.0 - l.0 < 0.3) { story.pop(); }
        story.push(m);
    }
    let mut cuts = Vec::new();
    for (i, s) in shots.iter().enumerate() {
        let clear = |m: &(f64, Chord)| m.0 > s.0 + 1.2 || m.0 < s.0 - 1.0;
        let last: f64 = cuts.last().map_or(-9.0, |c: &(f64, Chord)| c.0);
        if story.iter().all(clear) && s.0 - last > 1.5 { cuts.push((s.0, calm(i % 2, s.0))); }
    }
    let mut all: Vec<_> = story.into_iter().chain(cuts).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    if all.first().is_none_or(|f| f.0 > 0.0) { all.insert(0, (0.0, calm(0, 0.0))); }
    let mut out: Vec<(f64, Chord)> = Vec::new();
    for (i, &(t, chord)) in all.iter().enumerate() {
        if out.last().is_none_or(|l| l.1 != chord) { out.push((t, chord)); }
        let next = all.get(i + 1).map_or(dur, |n| n.0);
        let slow = 6.4;
        let parts = ((next - t) / slow).floor() as usize;
        for k in 1..parts { let at = t + k as f64 * (next - t) / parts as f64; out.push((at, calm(k, at))); }
    }
    out
}

/// A little of the tune wherever the film is quiet for long, with room around it
fn filler(taken: &[(f64, f64)], dur: f64, seed: u32, cast: &Cast, tune: [i32; 5], side: &dyn Fn(f64) -> i32) -> Vec<Phrase> {
    let mut out = Vec::new();
    let mut r = Rng::new(seed as i64 * 17 + 3);
    let mut from = 0.0;
    for next in taken.iter().copied().chain([(dur - 0.4, dur)]) {
        while next.0 - from > 6.5 {
            let at = from + 2.6 + 2.0 * r.next();
            let first = (r.next() * 3.0) as usize;
            let count = (2 + (r.next() * 3.0) as usize).min(5 - first);
            let voice = match (r.next() * (cast.players.len() + 1) as f64) as usize { 0 => TELLER, i => cast.players[(i - 1).min(cast.players.len() - 1)] };
            let notes: Vec<_> = (0..count).map(|i| tone(TUNE_AT[first + i] - TUNE_AT[first], tune[first + i] + side(at), 1.0, 0.055, voice)).collect();
            let p = Phrase { at, weight: 0, wait: 0.0, notes };
            from = p.end() + 1.5;
            if p.end() + 1.0 > next.0 { break; }
            out.push(p);
        }
        from = next.1.max(from);
    }
    out
}

/// Settle who plays when, then return single notes in film time
fn arrange(mut phrases: Vec<Phrase>, dur: f64, fill: impl Fn(&[(f64, f64)]) -> Vec<Phrase>) -> Vec<Note> {
    phrases.sort_by(|a, b| b.weight.cmp(&a.weight).then(a.at.total_cmp(&b.at)));
    let mut taken: Vec<(f64, f64)> = Vec::new();
    let mut kept: Vec<Phrase> = Vec::new();
    for mut p in phrases {
        if p.weight == TIED {
            // Tied phrases may overlap, but a crowd doing the same thing is not louder than a few
            if taken.iter().filter(|t| t.0 < p.end() && t.1 > p.at).count() >= 3 { continue; }
        } else {
            let gap = 0.12;
            let latest = p.at + p.wait;
            let blocked = |p: &Phrase| taken.iter().filter(|t| t.0 < p.end() + gap && t.1 + gap > p.at).map(|t| t.1 + gap).reduce(f64::max);
            while let Some(free) = blocked(&p) { p.at = free + 1e-6; if p.at > latest { break; } }
            if p.at > latest { continue; }
        }
        taken.push((p.at, p.end()));
        kept.push(p);
    }
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    kept.extend(fill(&taken));
    let mut notes: Vec<Note> = kept.iter().flat_map(|p| p.notes.iter().map(|n| Note { at: p.at + n.at, ..*n })).filter(|n| n.at >= 0.0 && n.at < dur - 0.02).collect();
    notes.sort_by(|a, b| a.at.total_cmp(&b.at));
    notes
}
