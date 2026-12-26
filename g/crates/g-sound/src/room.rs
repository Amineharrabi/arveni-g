//! One room for everything: a short, dark echo. Twelve delays feed each other and lose their brightness as they go.
use crate::dsp::*;
use g_core::math::TAU;

/// Lengths without common factors, so no pitch rings longer than another
const LINES: [usize; 12] = [1433, 1693, 1997, 2251, 2549, 2857, 3169, 3491, 3853, 4243, 4673, 5147];
const N: usize = LINES.len();
/// Short delays that blur every attack before it enters
const SPREAD: [[usize; 4]; 2] = [[113, 197, 331, 487], [127, 211, 307, 509]];
const WAIT: [usize; 2] = [240, 311];

struct Delay { buf: Vec<f64>, i: usize }
impl Delay {
    fn new(n: usize) -> Self { Delay { buf: vec![0.0; n], i: 0 } }
    fn read(&self) -> f64 { self.buf[self.i] }
    fn write(&mut self, x: f64) { self.buf[self.i] = x; self.i += 1; if self.i == self.buf.len() { self.i = 0; } }
}

/// Dry sound plus its echo
pub fn echo(bus: Mix, night: bool) -> [Vec<f32>; 2] {
    let Mix { mut dry, wet } = bus;
    let (seconds, dark) = if night { (2.7, 2600.0) } else { (2.1, 3200.0) };
    let mut lines = LINES.map(Delay::new);
    let keep = LINES.map(|n| 10f64.powf(-3.0 * n as f64 / SR / seconds));
    let (soft, dull) = (1.0 - (-TAU * 5200.0 / SR).exp(), 1.0 - (-TAU * dark / SR).exp());
    let (mut held, mut shade) = ([0.0; N], [[0.0; 2]; 2]);
    let (mut waits, mut spread) = (WAIT.map(Delay::new), SPREAD.map(|s| s.map(Delay::new)));
    let mut rumble = [Filter::new(150.0, 0.7), Filter::new(150.0, 0.7)]; // low notes stay clear
    for i in 0..dry[0].len() {
        let mut x = [0.0; 2];
        for ear in 0..2 {
            let mut y = waits[ear].read();
            waits[ear].write(rumble[ear].high(wet[ear][i] as f64));
            for d in &mut spread[ear] { let z = d.read(); let v = y + 0.62 * z; d.write(v); y = z - 0.62 * v; }
            x[ear] = y;
        }
        let mut out = [0.0; N];
        for k in 0..N { held[k] += (lines[k].read() - held[k]) * soft; out[k] = held[k] * keep[k]; }
        let shared = out.iter().sum::<f64>() * 2.0 / N as f64;
        for k in 0..N { lines[k].write(x[k % 2] * if k % 4 < 2 { 0.41 } else { -0.41 } + out[k] - shared); }
        for ear in 0..2 {
            // Each ear hears its own lines, and a little of the others
            let own: f64 = (0..N / 2).map(|k| out[k * 2 + ear] * if k % 3 == 1 { -1.0 } else { 1.0 }).sum();
            let y = own + 0.35 * (out[1 - ear] - out[N - 1 - ear]);
            let s = &mut shade[ear];
            s[0] += (y - s[0]) * dull;
            s[1] += (s[0] - s[1]) * dull;
            dry[ear][i] += (s[1] * 1.25) as f32;
        }
    }
    dry
}
