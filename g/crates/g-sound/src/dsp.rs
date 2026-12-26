//! The small parts every sound is made of.
use g_core::math::*;

pub const SR: f64 = crate::RATE as f64;

/// A dry signal and what is sent to the room, left and right
pub struct Mix { pub dry: [Vec<f32>; 2], pub wet: [Vec<f32>; 2] }
impl Mix {
    pub fn new(n: usize) -> Self { Mix { dry: [vec![0.0; n], vec![0.0; n]], wet: [vec![0.0; n], vec![0.0; n]] } }
    pub fn len(&self) -> usize { self.dry[0].len() }
    /// Place a mono sound at a time. `pan` is -1 left to 1 right, `room` how much of it echoes.
    pub fn add(&mut self, at: f64, sound: &[f64], pan: f64, gain: f64, room: f64) {
        if at < 0.0 || !at.is_finite() { return; }
        let i = (at * SR) as usize;
        if i >= self.len() { return; }
        let n = sound.len().min(self.len() - i);
        let sides = place(pan);
        for ear in 0..2 {
            let g = sides[ear] * gain;
            for (o, s) in self.dry[ear][i..i + n].iter_mut().zip(sound) { *o += (s * g) as f32; }
            for (o, s) in self.wet[ear][i..i + n].iter_mut().zip(sound) { *o += (s * g * room) as f32; }
        }
    }
}
/// Equal loudness anywhere between the ears
pub fn place(pan: f64) -> [f64; 2] { let a = (clamp(pan, -1.0, 1.0) + 1.0) * TAU / 8.0; [a.cos(), a.sin()] }

/// Smooth rise over `rise` seconds and fall over the last `fall` seconds, zero at both ends
pub fn swell(t: f64, len: f64, rise: f64, fall: f64) -> f64 { smooth(0.0, rise.max(1e-6), t) * (1.0 - smooth(len - fall.max(1e-6), len, t)) }

/// One state-variable filter for every job. Its pitch may move without clicking.
#[derive(Clone, Copy, Default)]
pub struct Filter { g: f64, k: f64, a: f64, b: f64 }
impl Filter {
    pub fn new(freq: f64, q: f64) -> Self { let mut f = Filter::default(); f.tune(freq, q); f }
    pub fn tune(&mut self, freq: f64, q: f64) { self.g = (TAU / 2.0 * clamp(freq, 5.0, SR * 0.45) / SR).tan(); self.k = 1.0 / q; }
    /// Low, band and high. The band passes its center at full level.
    pub fn split(&mut self, x: f64) -> [f64; 3] {
        let v3 = x - self.b;
        let v1 = (self.a + self.g * v3) / (1.0 + self.g * (self.g + self.k));
        let v2 = self.b + self.g * v1;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        [v2, v1 * self.k, x - self.k * v1 - v2]
    }
    pub fn low(&mut self, x: f64) -> f64 { self.split(x)[0] }
    pub fn band(&mut self, x: f64) -> f64 { self.split(x)[1] }
    pub fn high(&mut self, x: f64) -> f64 { self.split(x)[2] }
}

pub struct Noise { rng: Rng, b: [f64; 3] }
impl Noise {
    pub fn new(seed: i64) -> Self { Noise { rng: Rng::new(seed), b: [0.0; 3] } }
    /// Every frequency alike, -1 to 1
    pub fn white(&mut self) -> f64 { self.rng.next() * 2.0 - 1.0 }
    /// Softer toward the top, like most noise outdoors
    pub fn pink(&mut self) -> f64 {
        let (w, b) = (self.white(), &mut self.b);
        b[0] = 0.99765 * b[0] + w * 0.0990460;
        b[1] = 0.96300 * b[1] + w * 0.2965164;
        b[2] = 0.57000 * b[2] + w * 1.0526913;
        b[0] + b[1] + b[2] + w * 0.1848
    }
}

/// Steady noise between two frequencies, about 1 loud on average
pub struct Band { noise: Noise, f: [Filter; 4], gain: f64 }
impl Band {
    pub fn new(seed: i64, low: f64, high: f64) -> Self {
        let q = std::f64::consts::FRAC_1_SQRT_2;
        let new = |seed, gain| Band { noise: Noise::new(seed), f: [Filter::new(low, q), Filter::new(low, q), Filter::new(high, q), Filter::new(high, q)], gain };
        // Measure a stretch of it, always the same one, so the level never depends on the seed
        let (mut probe, n) = (new(77, 1.0), 2 * SR as usize);
        let power: f64 = (0..n).map(|_| probe.next().powi(2)).sum::<f64>() / n as f64;
        let mut band = new(seed, 1.0 / power.sqrt());
        for _ in 0..2400 { band.next(); } // let the filters settle
        band
    }
    pub fn next(&mut self) -> f64 {
        let x = self.noise.pink();
        let x = self.f[0].high(x);
        let x = self.f[1].high(x);
        let x = self.f[2].low(x);
        self.f[3].low(x) * self.gain
    }
}

/// A sine that costs four multiplications a sample and may fade by itself
#[derive(Clone, Copy)]
pub struct Tone { re: f64, im: f64, c: f64, s: f64 }
impl Tone {
    /// `fade` is in e-folds per second
    pub fn new(freq: f64, phase: f64, amp: f64, fade: f64) -> Self {
        let (s, c) = (TAU * freq / SR).sin_cos();
        let r = (-fade / SR).exp();
        Tone { re: amp * phase.cos(), im: amp * phase.sin(), c: c * r, s: s * r }
    }
    #[inline]
    pub fn next(&mut self) -> f64 {
        let y = self.im;
        (self.re, self.im) = (self.re * self.c - self.im * self.s, self.im * self.c + self.re * self.s);
        y
    }
}
