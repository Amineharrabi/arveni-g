//! Vectors, curves, cameras and deterministic randomness.
//! The random functions match the JavaScript prototype bit for bit, so a seed grows the same world in both.
use std::f64::consts::PI;

pub type V3 = [f64; 3];
pub const TAU: f64 = PI * 2.0;

pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn mul(a: V3, s: f64) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
/// a + b * s
pub fn mad(a: V3, b: V3, s: f64) -> V3 { [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s] }
pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn len(a: V3) -> f64 { dot(a, a).sqrt() }
pub fn norm(a: V3) -> V3 { let l = len(a); if l == 0.0 { a } else { [a[0] / l, a[1] / l, a[2] / l] } }
pub fn mix(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
pub fn mix3(a: V3, b: V3, t: f64) -> V3 { [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)] }
pub fn clamp(x: f64, a: f64, b: f64) -> f64 { x.max(a).min(b) }
pub fn clamp01(x: f64) -> f64 { clamp(x, 0.0, 1.0) }
pub fn smooth(a: f64, b: f64, x: f64) -> f64 { let t = clamp01((x - a) / (b - a)); t * t * (3.0 - 2.0 * t) }

pub fn rotate(v: V3, axis: V3, angle: f64) -> V3 {
    let (s, c) = angle.sin_cos();
    add(add(mul(v, c), mul(cross(axis, v), s)), mul(axis, dot(axis, v) * (1.0 - c)))
}

/// A seeded stream of numbers in 0..1
#[derive(Clone)]
pub struct Rng(u32);
impl Rng {
    pub fn new(seed: i64) -> Self { Rng((seed as u64).wrapping_mul(0x9e37_79b1) as u32) }
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) as f64 / 4294967296.0
    }
}

fn hash3(x: i64, y: i64, z: i64) -> f64 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ (z as u32).wrapping_mul(2147483647);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h ^ (h >> 16)) as f64 / 4294967296.0
}
/// The same two whole numbers always give the same value in 0..1
pub fn hash(i: i64, j: i64) -> f64 { hash3(i, j, 7) }

/// Smooth noise in -1..1
pub fn noise(x: f64, y: f64, z: f64) -> f64 {
    let (xf, yf, zf) = (x.floor(), y.floor(), z.floor());
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v, w) = (ease(x - xf), ease(y - yf), ease(z - zf));
    let (xi, yi, zi) = (xf as i64, yf as i64, zf as i64);
    let c = |i, j, k| hash3(xi + i, yi + j, zi + k);
    let face = |k| mix(mix(c(0, 0, k), c(1, 0, k), u), mix(c(0, 1, k), c(1, 1, k), u), v);
    mix(face(0), face(1), w) * 2.0 - 1.0
}
pub fn fbm(x: f64, y: f64, z: f64) -> f64 {
    noise(x, y, z) * 0.55 + noise(x * 2.1, y * 2.1, z * 2.1) * 0.28 + noise(x * 4.3, y * 4.3, z * 4.3) * 0.17
}

pub fn bezier(a: V3, b: V3, c: V3, d: V3, t: f64) -> V3 {
    let s = 1.0 - t;
    let (x, y, z, w) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
    std::array::from_fn(|i| a[i] * x + b[i] * y + c[i] * z + d[i] * w)
}

/// A smooth curve through evenly spaced points
pub fn spline<const N: usize>(points: &[[f64; N]], t: f64) -> [f64; N] {
    let n = points.len() - 1;
    let f = clamp01(t) * n as f64;
    let i = (f.floor() as usize).min(n - 1);
    let u = f - i as f64;
    let p = |k: isize| points[k.clamp(0, n as isize) as usize];
    let i = i as isize;
    let (a, b, c, d) = (p(i - 1), p(i), p(i + 1), p(i + 2));
    std::array::from_fn(|k| {
        let (a, b, c, d) = (a[k], b[k], c[k], d[k]);
        0.5 * (2.0 * b + (c - a) * u + (2.0 * a - 5.0 * b + 4.0 * c - d) * u * u + (3.0 * b - a - 3.0 * c + d) * u * u * u)
    })
}

/// "#rrggbb" to sRGB 0..1
pub fn hex(h: &str) -> V3 {
    let n = u32::from_str_radix(h.trim_start_matches('#'), 16).expect("a color like #aabbcc");
    [((n >> 16) & 255) as f64 / 255.0, ((n >> 8) & 255) as f64 / 255.0, (n & 255) as f64 / 255.0]
}

/// Column-major, clip depth 0..1, as WebGPU expects
pub type M4 = [f64; 16];
pub fn matmul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 { for r in 0..4 { for k in 0..4 { o[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k]; } } }
    o
}
fn view(eye: V3, f: V3, r: V3, u: V3) -> M4 {
    [r[0], u[0], -f[0], 0.0, r[1], u[1], -f[1], 0.0, r[2], u[2], -f[2], 0.0, -dot(r, eye), -dot(u, eye), dot(f, eye), 1.0]
}

pub const NEAR: f64 = 0.1;
pub const FAR: f64 = 4000.0;

#[derive(Clone, Copy, Debug)]
pub struct Cam {
    pub eye: V3, pub target: V3,
    /// Vertical field of view in degrees
    pub fov: f64,
    pub aspect: f64,
    /// Forward, right, up
    pub f: V3, pub r: V3, pub u: V3,
    /// 1 / tan(fov / 2)
    pub s: f64,
    pub vp: M4,
}
impl Cam {
    pub fn new(eye: V3, target: V3, fov: f64, aspect: f64) -> Self {
        let f = norm(sub(target, eye));
        let r = norm(cross(f, [0.0, 1.0, 0.0]));
        let u = cross(r, f);
        let s = 1.0 / (fov * PI / 360.0).tan();
        let proj = [s / aspect, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, FAR / (NEAR - FAR), -1.0, 0.0, 0.0, NEAR * FAR / (NEAR - FAR), 0.0];
        Cam { eye, target, fov, aspect, f, r, u, s, vp: matmul(&proj, &view(eye, f, r, u)) }
    }
    pub fn depth(&self, p: V3) -> f64 { dot(sub(p, self.eye), self.f) }
    /// Screen position in -1..1 and depth in meters
    pub fn project(&self, p: V3) -> V3 {
        let d = sub(p, self.eye);
        let z = dot(d, self.f);
        [dot(d, self.r) * self.s / self.aspect / z, dot(d, self.u) * self.s / z, z]
    }
    pub fn unproject(&self, x: f64, y: f64, z: f64) -> V3 {
        add(self.eye, add(mul(self.f, z), add(mul(self.r, x * z * self.aspect / self.s), mul(self.u, y * z / self.s))))
    }
}
/// The light's view, for shadow maps
pub fn ortho(center: V3, dir: V3, half: f64, depth: f64) -> M4 {
    let f = norm(dir);
    let r = norm(cross(f, [0.0, 1.0, 0.0]));
    let u = cross(r, f);
    let eye = mad(center, f, -depth / 2.0);
    matmul(&[1.0 / half, 0.0, 0.0, 0.0, 0.0, 1.0 / half, 0.0, 0.0, 0.0, 0.0, -1.0 / depth, 0.0, 0.0, 0.0, 0.0, 1.0], &view(eye, f, r, u))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_round_trip() {
        let c = Cam::new([1.0, 2.0, 9.0], [0.0, 1.0, 0.0], 40.0, 16.0 / 9.0);
        let p = c.project(c.unproject(0.3, -0.2, 7.0));
        assert!((p[0] - 0.3).abs() < 1e-9 && (p[1] + 0.2).abs() < 1e-9 && (p[2] - 7.0).abs() < 1e-9);
    }
    #[test]
    fn randomness_is_in_range_and_repeatable() {
        let (mut a, mut b) = (Rng::new(11), Rng::new(11));
        for _ in 0..1000 { let x = a.next(); assert!((0.0..1.0).contains(&x)); assert_eq!(x, b.next()); }
        assert_eq!(noise(1.5, -2.25, 0.75), noise(1.5, -2.25, 0.75));
    }
}
