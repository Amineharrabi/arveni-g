//! The last step: level, peaks and the very end.
use crate::dsp::*;
use g_core::math::*;

/// True peak ceiling, a little under -1 dB
const CEILING: f64 = 0.84;

pub fn finish(mut x: [Vec<f32>; 2], night: bool) -> [Vec<f32>; 2] {
    let n = x[0].len();
    let dur = n as f64 / SR;
    let (rise, fall) = (0.4f64.min(dur * 0.25), 0.9f64.min(dur * 0.45));
    for ear in &mut x {
        let mut settle = Filter::new(24.0, 0.7); // nothing below hearing, and no offset
        for (i, s) in ear.iter_mut().enumerate() {
            let t = i as f64 / SR;
            let end = 1.0 - smooth(dur - fall, dur - 1.5 / SR, t);
            *s = (settle.high(*s as f64) * smooth(0.0, rise, t) * end) as f32;
        }
    }
    // Quiet films may stay quiet: turn up by a little at most, but always down as far as needed
    let target = if night { -18.5 } else { -16.0 };
    let mut gain = 1.0f64;
    let (top, mut out) = (peaks(&x), [Vec::new(), Vec::new()]);
    for pass in 0..3 {
        out = limit(&x, &top, gain);
        let off = target - loudness(&out);
        if pass == 2 || !off.is_finite() || off.abs() < 0.1 { break; }
        let next = (gain * 10f64.powf(off / 20.0)).min(MOST);
        if (next / gain - 1.0).abs() < 1e-3 { break; }
        gain = next;
    }
    out
}
const MOST: f64 = 4.0;

/// Integrated loudness in LUFS, as broadcasters measure it (ITU-R BS.1770)
pub fn loudness(x: &[Vec<f32>; 2]) -> f64 {
    let hop = SR as usize / 10;
    let mut power = vec![0.0; x[0].len().div_ceil(hop)];
    for ear in x {
        let mut head = Two::new([1.53512485958697, -2.69169618940638, 1.19839281085285], [-1.69065929318241, 0.73248077421585]);
        let mut low = Two::new([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621]);
        for (i, s) in ear.iter().enumerate() { power[i / hop] += low.next(head.next(*s as f64)).powi(2); }
    }
    let size = power.len().clamp(1, 4);
    let blocks: Vec<f64> = power.windows(size).map(|w| w.iter().sum::<f64>() / (size * hop) as f64).collect();
    let db = |p: f64| -0.691 + 10.0 * p.log10();
    let mean = |floor: f64| {
        let kept: Vec<f64> = blocks.iter().copied().filter(|p| *p > 0.0 && db(*p) > floor).collect();
        kept.iter().sum::<f64>() / kept.len() as f64
    };
    db(mean(db(mean(-70.0)) - 10.0))
}
struct Two { b: [f64; 3], a: [f64; 2], z: [f64; 2] }
impl Two {
    fn new(b: [f64; 3], a: [f64; 2]) -> Self { Two { b, a, z: [0.0; 2] } }
    fn next(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z = [self.b[1] * x - self.a[0] * y + self.z[1], self.b[2] * x - self.a[1] * y];
        y
    }
}

/// Loudest point of each sample's neighborhood, between samples too
fn peaks(x: &[Vec<f32>; 2]) -> Vec<f32> {
    const TAPS: usize = 16;
    let phases: [[f64; TAPS]; 3] = std::array::from_fn(|p| {
        let mut h: [f64; TAPS] = std::array::from_fn(|k| {
            let d = k as f64 - (TAPS / 2 - 1) as f64 - (p + 1) as f64 / 4.0;
            let w = (TAU / 4.0 * d / (TAPS / 2) as f64).cos();
            (d * TAU / 2.0).sin() / (d * TAU / 2.0) * w * w
        });
        let sum: f64 = h.iter().sum();
        h.iter_mut().for_each(|v| *v /= sum);
        h
    });
    let n = x[0].len();
    (0..n).map(|i| {
        let mut top = 0f64;
        for ear in x {
            top = top.max((ear[i] as f64).abs());
            for h in &phases {
                let y: f64 = h.iter().enumerate().map(|(k, h)| h * (i + k).checked_sub(TAPS / 2 - 1).and_then(|j| ear.get(j)).copied().unwrap_or(0.0) as f64).sum();
                top = top.max(y.abs());
            }
        }
        top as f32
    }).collect()
}

/// Turn up, and lean back before anything gets too loud
fn limit(x: &[Vec<f32>; 2], top: &[f32], gain: f64) -> [Vec<f32>; 2] {
    const AHEAD: usize = 240;
    let n = x[0].len();
    let need: Vec<f64> = top.iter().map(|&p| (CEILING / (p as f64 * gain).max(1e-9)).min(1.0)).collect();
    // The least allowed within reach on both sides, let go slowly, then averaged into a smooth curve
    let mut least = Vec::with_capacity(n + 2 * AHEAD);
    let mut line: std::collections::VecDeque<usize> = Default::default();
    let mut held = 1.0f64;
    for i in 0..n + 2 * AHEAD {
        if i < n {
            while line.back().is_some_and(|&j| need[j] >= need[i]) { line.pop_back(); }
            line.push_back(i);
        }
        while line.front().is_some_and(|&j| j + 2 * AHEAD < i) { line.pop_front(); }
        let m = line.front().map_or(1.0, |&j| need[j]); // over i - 2 AHEAD ..= i
        held = m.min(held + (1.0 - held) * 1.7e-4);
        least.push(held);
    }
    let width = 2 * AHEAD + 1;
    let mut sum: f64 = least.iter().take(2 * AHEAD).sum::<f64>() + 1.0;
    let mut out = [Vec::with_capacity(n), Vec::with_capacity(n)];
    for i in 0..n {
        // least[i ..= i + 2 AHEAD] all cover sample i
        sum += least[i + 2 * AHEAD] - if i == 0 { 1.0 } else { least[i - 1] };
        let g = gain * sum / width as f64;
        for ear in 0..2 { out[ear].push((x[ear][i] as f64 * g).clamp(-1.0, 1.0) as f32); }
    }
    out
}
