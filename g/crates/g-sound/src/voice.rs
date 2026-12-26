//! Instruments. Each is small and soft, and none is a recording.
use crate::dsp::*;
use g_core::math::*;

/// The thumb piano belongs to the storyteller. Characters get the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color { Tine, Whistle, Harp, Felt, Glass, Wood, Reed }
use Color::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice { pub color: Color, /** around 1 */ pub bright: f64, pub pan: f64 }
pub const TELLER: Voice = Voice { color: Tine, bright: 1.0, pan: 0.0 };

#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub at: f64,
    /// Semitones above the root of the film
    pub pitch: f64,
    /// How long it is held. Struck instruments ring on by themselves and are damped here.
    pub len: f64,
    pub vel: f64, pub pan: f64, pub room: f64, pub voice: Voice,
}

pub fn hz(root: f64, pitch: f64) -> f64 { root * 2f64.powf(pitch / 12.0) }

pub fn render(n: &Note, root: f64, seed: i64, out: &mut Vec<f64>) {
    let b = n.voice.bright;
    let up = |f: f64| f * if matches!(n.voice.color, Glass | Whistle) { 2.0 } else { 1.0 }; // these two live an octave higher
    let f = up(hz(root, n.pitch));
    out.clear();
    // Partials are (times the pitch, loudness, fading speed)
    match n.voice.color {
        Tine => struck(&[(1.0, 1.0, 3.1), (2.0, 0.28, 5.5), (5.4, 0.13 * b, 17.0)], f, n, 0.004, 1.0, out),
        Harp => {
            // Plucked a fifth of the way along the string
            let p: Vec<_> = (1..=10).map(|k| { let k = k as f64; (k * (1.0 + 0.00012 * k * k), (k * 0.66).sin().abs() / (k * 0.61) * b.powf(k - 1.0), 2.0 + 0.75 * k) }).collect();
            struck(&p, f, n, 0.003, 0.68, out)
        }
        Felt => {
            // Two strings a hair apart make each note breathe
            let p: Vec<_> = (0..14).map(|i| { let k = (i / 2 + 1) as f64; (k * (1.0 + 0.0002 * k * k) * if i % 2 == 0 { 1.0007 } else { 0.9993 }, 0.5 * (0.46 * b).powf(k - 1.0), 1.5 + 0.9 * k) }).collect();
            struck(&p, f, n, 0.009, 0.95, out)
        }
        Glass => struck(&[(1.0, 1.0, 2.2), (2.0, 0.06, 3.0), (2.76, 0.20 * b, 6.0), (5.4, 0.07 * b, 11.0)], f, n, 0.005, 0.86, out),
        Wood => struck(&[(1.0, 1.0, 5.2), (3.93, 0.20 * b, 13.0), (9.4, 0.05 * b, 42.0)], f, n, 0.004, 1.33, out),
        Reed => blown(&[1.0, 0.05, 0.34 * b, 0.03, 0.14 * b, 0.015, 0.05 * b], f, n, 0.045, 0.02, 0.0025, 0.51, seed, out),
        Whistle => blown(&[1.0, 0.13 * b, 0.05 * b], f, n, 0.05, 0.05, 0.004, 0.50, seed, out),
    }
}

/// Anything hit or plucked: partials that fade by themselves
fn struck(partials: &[(f64, f64, f64)], f: f64, n: &Note, attack: f64, gain: f64, out: &mut Vec<f64>) {
    let len = clamp(n.len, 0.12, 3.6);
    let count = (len * SR) as usize;
    let faster = (f / 440.0).max(0.2).powf(0.25); // high notes ring shorter
    let mut tones: Vec<Tone> = partials.iter()
        .map(|&(k, amp, fade)| (k * f, amp, fade))
        .filter(|p| p.0 < 11000.0)
        .map(|(pitch, amp, fade)| Tone::new(pitch, 0.0, amp * n.vel * gain * (1.0 - smooth(6000.0, 11000.0, pitch)), fade * faster))
        .collect();
    let damp = (len * 0.35).min(0.4);
    out.extend((0..count).map(|i| tones.iter_mut().map(Tone::next).sum::<f64>() * swell(i as f64 / SR, len, attack, damp)));
}

/// Anything with breath in it: harmonics that open up with the pressure, a little air, a late vibrato
#[allow(clippy::too_many_arguments)]
fn blown(harmonics: &[f64], f: f64, n: &Note, attack: f64, air: f64, vibrato: f64, gain: f64, seed: i64, out: &mut Vec<f64>) {
    let (hold, fall) = (clamp(n.len, 0.08, 6.0), 0.16);
    let len = hold + fall;
    let attack = attack.min(hold * 0.6);
    // High notes are rounder, as they are on the real ones
    let harmonics: Vec<f64> = harmonics.iter().enumerate().map(|(k, a)| a / (1.0 + (f * (k + 1) as f64 / 2800.0).powi(2))).take_while(|a| *a > 1e-4).collect();
    let (mut noise, mut tube, mut phase) = (Noise::new(seed), Filter::new(f * 1.5, 1.2), 0.0f64);
    out.extend((0..(len * SR) as usize).map(|i| {
        let t = i as f64 / SR;
        let press = swell(t, len, attack, fall) * (1.0 - 0.25 * smooth(0.1, 1.2, t));
        let scoop = -0.012 * (1.0 - smooth(0.0, 0.07, t)); // slides up into the note
        phase += TAU * f / SR * (1.0 + scoop + vibrato * smooth(0.25, 0.7, t) * (TAU * 5.0 * t).sin());
        let (s, c) = phase.sin_cos();
        let (mut re, mut im, mut open, mut y) = (1.0, 0.0, 1.0, 0.0);
        for amp in &harmonics {
            (re, im) = (re * c - im * s, im * c + re * s);
            y += amp * open * im;
            open *= press;
        }
        (y + tube.band(noise.white()) * air * (1.0 + 2.0 * (-t * 30.0).exp())) * press * n.vel * gain
    }));
}

/// A held chord, spread between the ears and always slightly in motion
#[derive(Clone, Debug)]
pub struct Pad { pub at: f64, pub len: f64, pub notes: [f64; 4], pub bass: f64, pub gain: f64, pub rise: f64, pub fall: f64 }

pub fn pad(bus: &mut Mix, p: &Pad, root: f64, hushes: &[f64]) {
    let (start, total) = ((p.at.max(0.0) * SR) as usize, bus.len());
    let count = (p.len * SR) as usize;
    let hushes: Vec<f64> = hushes.iter().copied().filter(|h| *h > p.at - 2.0 && *h < p.at + p.len).collect();
    struct Part { tone: Tone, side: [f64; 2], rate: f64, phase: f64 }
    let mut parts = Vec::new();
    for (i, &note) in p.notes.iter().chain([&p.bass]).enumerate() {
        let (f, low, j) = (hz(root, note), i == p.notes.len(), i as f64);
        // Where a note falls in the film sets its phase, so chords never start in step
        let turn = |k: f64| (p.at * 3.7 + j * 1.9 + k * 2.3) % TAU;
        let copies: &[(f64, f64)] = if low { &[(1.0, 0.0)] } else { &[(0.997, -0.7), (1.0, 0.0), (1.0035, 0.7)] };
        for &(tune, pan) in copies {
            for (k, amp) in if low { [(1.0, 0.75), (2.0, 0.34), (3.0, 0.12)] } else { [(1.0, 0.42), (2.0, 0.085), (3.0, 0.03)] } {
                parts.push(Part { tone: Tone::new(f * tune * k, turn(k + tune * 40.0), amp * p.gain, 0.0), side: place(pan), rate: 0.13 + 0.05 * j, phase: turn(9.0) });
            }
        }
    }
    const STEP: usize = 64;
    let level = |i: usize| {
        let t = i as f64 / SR;
        // A chord is a breath, not a carpet: it settles back once it has been heard
        swell(t, p.len, p.rise, p.fall) * (1.0 - 0.6 * smooth(1.5, 6.5, t)) * hushes.iter().map(|h| hush(p.at + t - h)).fold(1.0, f64::min)
    };
    let mut now = level(0);
    for from in (0..count).step_by(STEP) {
        let next = level(from + STEP);
        let sway: Vec<f64> = parts.iter().map(|q| 1.0 + 0.3 * (TAU * q.rate * from as f64 / SR + q.phase).sin()).collect();
        let sway2: Vec<f64> = parts.iter().map(|q| 1.0 + 0.3 * (TAU * q.rate * (from + STEP) as f64 / SR + q.phase).sin()).collect();
        for i in from..(from + STEP).min(count) {
            if start + i >= total { return; }
            let u = (i - from) as f64 / STEP as f64;
            let mut y = [0.0; 2];
            for ((q, a), b) in parts.iter_mut().zip(&sway).zip(&sway2) {
                let v = q.tone.next() * mix(*a, *b, u);
                y[0] += v * q.side[0];
                y[1] += v * q.side[1];
            }
            let g = mix(now, next, u);
            for ear in 0..2 {
                bus.dry[ear][start + i] += (y[ear] * g) as f32;
                bus.wet[ear][start + i] += (y[ear] * g * 0.5) as f32;
            }
        }
        now = next;
    }
}
/// The music holds its breath when someone is startled
pub fn hush(since: f64) -> f64 { 1.0 - 0.8 * smooth(-0.03, 0.06, since) * (1.0 - smooth(0.5, 1.4, since)) }
