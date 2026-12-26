//! The place itself: wind that follows the film's wind, leaves, the sea, and crickets at night.
use crate::{dsp::*, voice::hush, Setting};
use g_core::{math::*, Timeline};

/// Wind strength at any time, whatever the script handed over
pub fn wind_at(tl: &Timeline, t: f64) -> f64 {
    let get = |i: usize| tl.wind.get(i).or(tl.wind.last()).copied().filter(|w| w.is_finite()).unwrap_or(0.0).clamp(0.0, 1.2);
    if !(tl.rate.is_finite() && tl.rate > 0.0) { return get(0); }
    let x = (t.max(0.0) * tl.rate).min(tl.wind.len() as f64);
    let i = x.floor();
    mix(get(i as usize), get(i as usize + 1), x - i)
}

const STEP: usize = 48;

pub fn blow(bus: &mut Mix, tl: &Timeline, hushes: &[f64], seed: u32, set: Setting) {
    let salt = |k: i64| seed as i64 * 1009 + k;
    let level = if set.night() { 0.8 } else { 1.0 };
    for ear in 0..2 {
        // Gusts cross the picture from right to left, so one ear hears them first
        let early = if ear == 1 { 0.05 } else { -0.05 };
        let k = ear as i64 * 10;
        let mut bands = [(110.0, 280.0), (260.0, 800.0), (800.0, 2200.0), (2500.0, 7000.0), (150.0, 900.0), (1400.0, 5200.0)].map(|(a, b)| (a, b));
        if !set.sea { bands[4] = bands[0]; }
        let mut bands: Vec<Band> = bands.iter().enumerate().map(|(i, &(a, b))| Band::new(salt(k + i as i64), a, b)).collect();
        let (mut howl, mut breeze) = (Filter::new(400.0, 7.0), Noise::new(salt(k + 7)));
        // Hard cuts may jump the wind. Air can't.
        let mut felt = wind_at(tl, early);
        let mut gains = [0.0; 7];
        for from in (0..bus.len()).step_by(STEP) {
            let t = (from + STEP) as f64 / SR;
            let w = wind_at(tl, t + early);
            felt += (w - felt) * (1.0 - (-(STEP as f64) / SR / if w > felt { 0.11 } else { 0.30 }).exp());
            let air = felt * (0.95 + 0.26 * noise(t * 1.4, ear as f64 * 0.4, seed as f64));
            let flutter = 0.68 + 0.3 * (t * 9.0 + 2.0 * (t * 3.1).sin()).sin() + 0.35 * noise(t * 13.0, 5.0 + ear as f64, seed as f64) * felt;
            // No two waves come in alike
            let drift = 1.6 * noise(t * 0.06, 3.0, seed as f64);
            let swell = |period: f64, turn: f64| 0.5 + 0.5 * (t * TAU / period - turn + drift).sin();
            let (sea, crest) = if set.sea { (0.1 + 0.6 * swell(6.4, 1.0) + 0.3 * swell(9.1, 2.6 + early * 9.0), swell(6.4, 1.5 + early * 6.0)) } else { (0.0, 0.0) };
            howl.tune(330.0 + 620.0 * air + 60.0 * noise(t * 0.8, 9.0, seed as f64), 7.0);
            let next = [
                0.024 * air.powf(1.3), 0.027 * air.powf(1.8), 0.011 * air.powf(2.4), 0.007 * air * air * flutter,
                0.010 * sea, 0.0018 * crest.powi(4) * (0.6 + 0.6 * noise(t * 0.16, 7.0, seed as f64)), 0.030 * air.powf(2.6),
            ].map(|g| g * level);
            if from == 0 { gains = next; }
            for i in from..(from + STEP).min(bus.len()) {
                let u = (i - from) as f64 / STEP as f64;
                let mut y = howl.band(breeze.pink()) * mix(gains[6], next[6], u);
                for (b, band) in bands.iter_mut().enumerate() { y += band.next() * mix(gains[b], next[b], u); }
                bus.dry[ear][i] += y as f32;
            }
            gains = next;
        }
    }
    if set.night() { crickets(bus, tl, hushes, seed) }
}

/// Crickets stop when a gust comes and start again one by one
fn crickets(bus: &mut Mix, tl: &Timeline, hushes: &[f64], seed: u32) {
    // They are used to the usual breeze of the place. It takes more than that to scare them.
    let mut winds: Vec<f64> = (0..=100).map(|i| wind_at(tl, tl.dur * i as f64 / 100.0)).collect();
    winds.sort_by(f64::total_cmp);
    let usual = winds[30];
    let scare = usual.max(0.12) + 0.05;
    let level = 0.010 * (1.0 - 0.9 * smooth(0.3, 0.75, usual));
    // How safe it feels, 100 times a second
    let calm: Vec<f64> = (0..=bus.len() / (SR as usize / 100)).scan(None, |safe: &mut Option<f64>, i| {
        let t = i as f64 / 100.0;
        let quiet = (1.0 - smooth(scare, scare + 0.14, wind_at(tl, t))) * hushes.iter().map(|h| hush(t - h)).fold(1.0, f64::min);
        let s = safe.unwrap_or(quiet);
        let s = s + (quiet - s) * if quiet < s { 0.05 } else { 0.0045 };
        *safe = Some(s);
        *safe
    }).collect();
    let dur = bus.len() as f64 / SR;
    let mut chirp = Vec::new();
    for (i, &(pitch, period, pan, loud)) in [(4350.0, 0.78, -0.75, 1.0), (4020.0, 1.13, 0.6, 0.7), (4710.0, 0.94, 0.15, 0.4), (3790.0, 1.37, -0.3, 0.3)].iter().enumerate() {
        let (mut r, brave) = (Rng::new(seed as i64 * 31 + 400 + i as i64), 0.35 + 0.17 * i as f64);
        let mut t = 0.3 + r.next() * period;
        while t < dur {
            let c = calm[((t * 100.0) as usize).min(calm.len() - 1)];
            // Now and then one rests for a moment
            let rests = noise(t * 0.22, i as f64 * 7.0, seed as f64) < -0.28;
            if c > brave && !rests {
                let (len, f) = (0.12, pitch * (1.0 + 0.006 * (r.next() - 0.5)));
                chirp.clear();
                chirp.extend((0..(len * SR) as usize).map(|k| {
                    let t = k as f64 / SR;
                    let pulse = (TAU / 2.0 * (t / 0.04).fract()).sin().powi(2);
                    (TAU * f * t).sin() * pulse * swell(t, len, 0.03, 0.03)
                }));
                bus.add(t, &chirp, pan, level * loud * smooth(brave, 1.0, c).sqrt(), 0.5);
            }
            t += period * (0.94 + 0.12 * r.next());
        }
    }
}
