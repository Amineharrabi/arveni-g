//! The shape language: flat colored outlines that face the viewer, and edges made of leaf tips.
use g_core::*;

/// Color with opacity
pub type Ink = [f64; 4];
pub fn ink(c: V3) -> Ink { [c[0], c[1], c[2], 1.0] }
pub fn faded(c: V3, a: f64) -> Ink { [c[0], c[1], c[2], a] }

/// Who looks at a flat shape: the camera, or the sun when it casts a shadow
#[derive(Clone, Copy)]
pub struct View { pub r: V3, pub u: V3, pub f: V3 }
impl View {
    pub fn of(c: &Cam) -> View { View { r: c.r, u: c.u, f: c.f } }
    pub fn along(f: V3) -> View { let r = norm(cross(f, [0.0, 1.0, 0.0])); View { r, u: cross(r, f), f } }
    /// A point moved sideways and up on the picture
    pub fn at(&self, p: V3, x: f64, y: f64) -> V3 { add(p, add(mul(self.r, x), mul(self.u, y))) }
    pub fn dir(&self, a: f64) -> V3 { let (s, c) = a.sin_cos(); add(mul(self.r, c), mul(self.u, s)) }
}

/// Flat colored triangles in the world. Position 3, color 4 with its opacity multiplied in.
#[derive(Default, Clone)]
pub struct Flat { pub v: Vec<f32>, pub i: Vec<u32> }
pub const FLAT: usize = 7;
impl Flat {
    pub fn clear(&mut self) { self.v.clear(); self.i.clear(); }
    pub fn put(&mut self, p: V3, c: Ink) -> u32 {
        let k = c[3];
        self.v.extend([p[0], p[1], p[2], c[0] * k, c[1] * k, c[2] * k, k].map(|x| x as f32));
        (self.v.len() / FLAT - 1) as u32
    }
    /// An outline filled from a point inside it
    pub fn fan(&mut self, edge: &[V3], center: V3, color: impl Fn(V3) -> Ink) {
        let c = self.put(center, color(center));
        for p in edge { self.put(*p, color(*p)); }
        let n = edge.len() as u32;
        for i in 0..n { self.i.extend([c, c + 1 + i, c + 1 + (i + 1) % n]); }
    }
    pub fn fill(&mut self, edge: &[V3], center: V3, c: Ink) { self.fan(edge, center, |_| c); }
    /// The band between two lines
    pub fn strip(&mut self, a: &[V3], b: &[V3], ca: Ink, cb: Ink) {
        let first = (self.v.len() / FLAT) as u32;
        for (p, q) in a.iter().zip(b) { self.put(*p, ca); self.put(*q, cb); }
        for k in 0..(a.len().min(b.len()) as u32).saturating_sub(1) { let o = first + 2 * k; self.i.extend([o, o + 1, o + 3, o, o + 3, o + 2]); }
    }
    /// Lay so much of one color over everything from this point on
    pub fn veil(&mut self, from: usize, c: V3, k: f64) {
        if k <= 0.0 { return; }
        for v in self.v[from * FLAT..].chunks_exact_mut(FLAT) { for i in 0..3 { v[3 + i] += (c[i] as f32 * v[6] - v[3 + i]) * k as f32; } }
    }
    pub fn count(&self) -> usize { self.v.len() / FLAT }
    pub fn add(&mut self, other: &Flat) {
        let first = (self.v.len() / FLAT) as u32;
        self.v.extend_from_slice(&other.v);
        self.i.extend(other.i.iter().map(|i| i + first));
    }
}

/// Where along the tip of a leaf the outline has its points: dense where it turns
const TIP: [f64; 18] = [0.0, 0.012, 0.035, 0.07, 0.12, 0.18, 0.25, 0.33, 0.42, 0.51, 0.6, 0.67, 0.74, 0.81, 0.87, 0.92, 0.96, 0.985];
/// One point of a leafy edge: its angle, how far out the mass is there, how far the leaf sticks out, which leaf, and how close to its point
#[derive(Clone, Copy)]
pub struct Tip { a: f64, base: f64, tip: f64, k: f64, x: f64 }

/// The outline of a leafy mass: convex sides that meet in points
pub fn leafy(r: &mut Rng, tips: usize, amp: f64) -> Vec<Tip> {
    let w: Vec<f64> = (0..tips).map(|_| 0.7 + r.next() * 0.6).collect();
    let sum: f64 = w.iter().sum();
    let bend = [r.next() * TAU, r.next() * TAU, 0.05 + r.next() * 0.04, 0.03 + r.next() * 0.03];
    let mut a = r.next() * TAU;
    let mut out = Vec::with_capacity(tips * TIP.len());
    for (k, w) in w.iter().enumerate() {
        let (span, tall) = (w / sum * TAU, amp * (0.75 + r.next() * 0.5));
        for u in TIP {
            let (x, q) = (if u < 0.6 { u / 0.6 } else { 1.0 - (u - 0.6) / 0.4 }, a + u * span);
            out.push(Tip { a: q, base: 1.0 + bend[2] * (2.0 * q + bend[0]).sin() + bend[3] * (3.0 * q + bend[1]).sin(), tip: tall * (x.max(0.0).powf(0.62) - 0.45), k: k as f64, x });
        }
        a += span;
    }
    out
}

/// What the air does to an outline. `push` leans it, `hang` pulls its lower half down.
#[derive(Clone, Copy)]
pub struct Air { pub wind: f64, pub t: f64, pub ph: f64, pub push: [f64; 2], pub squash: f64, pub hang: f64 }

/// A leafy edge set down on the plane that `x` and `y` span
pub fn ring(edge: &[Tip], c: V3, r: f64, x: V3, y: V3, o: &Air) -> Vec<V3> {
    edge.iter().map(|e| {
        let far = r * (e.base + e.tip * (1.0 + 0.22 * o.wind * (o.t * 6.5 + e.k * 1.9 + o.ph).sin()));
        let (s, k) = e.a.sin_cos();
        let (mut px, mut py) = (k * far, s * far * o.squash);
        if o.hang > 0.0 && py < 0.0 { let d = -py / r; px *= 1.0 - 0.3 * o.hang * d * d; py *= 1.0 + o.hang * 0.75 * d; }
        px += o.push[0] * (0.12 * py + 0.05 * e.x * r) + 0.02 * o.wind * r * (o.t * 4.0 + e.k).sin();
        py += o.push[1] * 0.08 * py;
        add(c, add(mul(x, px), mul(y, py)))
    }).collect()
}

/// A pointed leaf, two tones folded along its rib
#[allow(clippy::too_many_arguments)]
pub fn leaf(out: &mut Flat, c: V3, along: V3, across: V3, size: f64, dark: V3, light: V3, fat: f64) {
    const N: usize = 12;
    let (mut l, mut m, mut r) = ([[0.0; 3]; N + 1], [[0.0; 3]; N + 1], [[0.0; 3]; N + 1]);
    for i in 0..=N {
        // Points crowd at both ends, where the outline turns fastest
        let u = 0.5 - 0.5 * (i as f64 / N as f64 * TAU / 2.0).cos();
        let w = (TAU / 2.0 * u.powf(0.85)).sin().max(0.0).powf(0.85) * fat * size;
        let q = mad(mad(c, along, (u - 0.5) * 2.0 * size), across, 0.12 * size * (TAU / 2.0 * u).sin());
        (l[i], m[i], r[i]) = (mad(q, across, w), q, mad(q, across, -w));
    }
    out.strip(&l, &m, ink(light), ink(light));
    out.strip(&m, &r, ink(dark), ink(dark));
}

/// A bar with round ends, `w` and `h` being half its size. Its color runs from the bottom to the top.
#[allow(clippy::too_many_arguments)]
pub fn pill(out: &mut Flat, c: V3, right: V3, up: V3, w: f64, h: f64, low: Ink, high: Ink) {
    const N: usize = 10;
    let mut edge = Vec::with_capacity(2 * N + 2);
    for side in [1.0, -1.0] { for i in 0..=N {
        let (sin, cos) = (-side * TAU / 4.0 + i as f64 / N as f64 * TAU / 2.0).sin_cos();
        edge.push(add(c, add(mul(right, side * (w - h).max(0.0) + cos * h), mul(up, sin * h))));
    } }
    let at = |p: V3| { let k = clamp01(0.5 + dot(sub(p, c), up) / (2.0 * h.max(1e-9) * dot(up, up))); std::array::from_fn(|i| mix(low[i], high[i], k)) };
    out.fan(&edge, c, at);
}
