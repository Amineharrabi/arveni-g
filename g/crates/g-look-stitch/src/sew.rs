//! How a needle goes through a shape: satin between two edges, stem stitch along a line, and never through something that stands in front.
use crate::thread::*;
use g_core::*;
use g_draw::{View, P};

/// Whose every second pixel is, how far away, and whether something keeps the light from it
pub struct Seen { pub w: usize, pub h: usize, pub a: Vec<[u32; 2]> }
#[derive(Clone, Copy)]
pub struct Spot { pub who: u32, pub far: f64, pub dark: bool }
impl Seen {
    pub const PACK: &'static str = "
@fragment fn fs(i: Full) -> @location(0) vec2u {
  let p = floor(i.pos.xy) * 2.0; let who = whoAt(p); let n = formAt(p).xyz;
  // Ground that turns away from the light lies in nobody's shadow
  let dark = placeAt(p).w < 0.5 && (kindOf(who) != GROUND || dot(n, F.sun.xyz) > 0.03);
  return vec2u(who.x, (bitcast<u32>(farAt(p)) & 0xfffffffeu) | u32(dark));
}";
    /// `None` outside of the picture
    pub fn at(&self, p: P) -> Option<Spot> {
        let (x, y) = (p[0] * 0.5, p[1] * 0.5);
        if !(x >= 0.0 && y >= 0.0 && x < self.w as f64 && y < self.h as f64) { return None; }
        let [who, far] = *self.a.get(y as usize * self.w + x as usize)?;
        Some(Spot { who, far: f32::from_bits(far & !1) as f64, dark: far & 1 == 1 })
    }
}

/// Everything a hand has to know while it sews one picture
pub struct Hand<'s> { pub view: View, pub seen: &'s Seen, pub key: V3, pub pose: i64, pub k: f64, /** the light stands behind them */ pub behind: bool }

/// The widest and the narrowest thread, the longest stitch and the usual thread, in pixels at 1080 lines
pub const THICK: f64 = 5.5;
pub const THIN: f64 = 2.8;
pub const LONG: f64 = 42.0;
pub const USUAL: f64 = 3.8;

impl Hand<'_> {
    /// A needle never finds the same hole twice: ends move a little from pose to pose. That is the life in it.
    pub fn alive(&self, s: Stitch, seed: i64) -> Stitch {
        let j = |n: i64| (hash(seed.wrapping_mul(7) + n, self.pose) - 0.5) * 1.4 * self.k;
        Stitch { a: [s.a[0] + j(0), s.a[1] + j(1)], b: [s.b[0] + j(2), s.b[1] + j(3)], twist: hash(seed, 91), ..s }
    }
    /// The longest part of a stitch that can be seen. Threads end where something begins to hide them, they are never cut lengthwise.
    pub fn clip(&self, s: Stitch, open: impl Fn(P, f64) -> bool) -> Option<Stitch> {
        let n = ((s.long() / (3.0 * self.k)).ceil() as usize).clamp(2, 40);
        let ok = |i: usize| { let t = i as f64 / n as f64; open(s.at(t), t) };
        let (mut best, mut from) = ((0, 0), None);
        for i in 0..=n + 1 {
            if i <= n && ok(i) { from.get_or_insert(i); } else if let Some(f) = from.take() { if i - f > best.1 - best.0 { best = (f, i); } }
        }
        let (f, to) = best;
        if to == 0 || to - f < 2 { return None; }
        if f == 0 && to == n + 1 { return Some(s); }
        // Between the last open place and the first hidden one
        let find = |mut inside: f64, mut outside: f64| { for _ in 0..4 { let m = 0.5 * (inside + outside); if open(s.at(m), m) { inside = m; } else { outside = m; } } inside };
        let a = if f == 0 { 0.0 } else { find(f as f64 / n as f64, (f - 1) as f64 / n as f64) };
        let b = if to > n { 1.0 } else { find((to - 1) as f64 / n as f64, to as f64 / n as f64) };
        let left = s.part(a, b);
        Some(Stitch { wide: s.wide * smooth(2.0, 7.0, left.long() / self.k), ..left }).filter(Stitch::sound)
    }
    /// Which of three threads: 0 dark, 1 middle, 2 light. Every stitch has its own opinion, so where one ends and the next begins is never a line.
    pub fn tone(&self, n: V3, dark: bool, seed: i64) -> usize {
        let light = (dot(n, self.key) + 0.32) / 1.32 - if dark { 0.24 } else { 0.0 } + (hash(seed, 5) - 0.5) * 0.24;
        if light < 0.34 { 0 } else if light > 0.80 { 2 } else { 1 }
    }
}

/// The spans of a shape along parallel lines, a `gap` apart and counted from `mid`. An outline inside of another one that runs the other way is a hole.
pub fn satin(shape: &[Vec<P>], way: P, mid: P, gap: f64, mut put: impl FnMut(P, P, i64)) {
    let own: Vec<Vec<P>> = shape.iter().map(|o| o.iter().map(|p| { let d = [p[0] - mid[0], p[1] - mid[1]]; [d[0] * way[0] + d[1] * way[1], d[1] * way[0] - d[0] * way[1]] }).collect()).collect();
    let (lo, hi) = own.iter().flatten().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    if !(lo.is_finite() && hi.is_finite() && hi > lo && (hi - lo) / gap < 4000.0) { return; }
    let mut hits: Vec<(f64, i32)> = Vec::new();
    let (first, last) = ((lo / gap).ceil() as i64, (hi / gap).floor() as i64);
    let falls = way[0] * FALL[1] - way[1] * FALL[0] >= 0.0;
    for n in 0..=last - first {
        let i = if falls { first + n } else { last - n };
        let y = i as f64 * gap;
        hits.clear();
        for o in &own { for (k, a) in o.iter().enumerate() {
            let b = o[(k + 1) % o.len()];
            if (a[1] <= y) != (b[1] <= y) { hits.push((a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]), if b[1] > a[1] { 1 } else { -1 })); }
        } }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut wind, mut from) = (0, 0.0);
        for (x, w) in &hits {
            if wind == 0 { from = *x; }
            wind += w;
            if wind == 0 && *x > from { let at = |x: f64| [mid[0] + x * way[0] - y * way[1], mid[1] + x * way[1] + y * way[0]]; put(at(from), at(*x), i); }
        }
    }
}
/// A long thread as several shorter ones that end at different places in every row
pub fn shorten(s: Stitch, most: f64, seed: i64, mut put: impl FnMut(Stitch, i64)) {
    let n = (s.long() / most + 0.3 * (hash(seed, 11) - 0.5)).ceil().max(1.0);
    let at = |i: f64| if i <= 0.0 { 0.0 } else if i >= n { 1.0 } else { (i + 0.44 * (hash(seed, 20 + i as i64) - 0.5)) / n };
    // Where one piece meets the next it hardly dips, or a row of three would be darker than a row of one
    let s = if n > 1.0 { Stitch { arch: 0.5 * s.arch, ..s } } else { s };
    for i in 0..n as i64 { put(s.part((at(i as f64) - 0.02).max(0.0), (at(i as f64 + 1.0) + 0.02).min(1.0)), seed.wrapping_mul(31) + i); }
}

/// A line of points with the length up to each of them
pub struct Path { pub p: Vec<P>, long: Vec<f64> }
impl Path {
    pub fn new(p: Vec<P>) -> Path { let mut long = vec![0.0]; for w in p.windows(2) { long.push(long[long.len() - 1] + far(w[0], w[1])); } Path { p, long } }
    pub fn long(&self) -> f64 { self.long.last().copied().unwrap_or(0.0) }
    /// Between which two points, and how far along
    pub fn place(&self, s: f64) -> (usize, f64) {
        if self.long.len() < 2 { return (0, 0.0); }
        let i = self.long.partition_point(|l| *l <= s).clamp(1, self.long.len() - 1);
        (i - 1, clamp01((s - self.long[i - 1]) / (self.long[i] - self.long[i - 1]).max(1e-9)))
    }
    pub fn at(&self, s: f64) -> P { if self.p.len() < 2 { return self.p.first().copied().unwrap_or([0.0; 2]); } let (i, t) = self.place(s); along(self.p[i], self.p[i + 1], t) }
    pub fn way(&self, s: f64) -> P { let (a, b) = (self.at(s - 1.0), self.at(s + 1.0)); let l = far(a, b).max(1e-9); [(b[0] - a[0]) / l, (b[1] - a[1]) / l] }
}
/// Stem stitch: every stitch begins beside the middle of the one before it, so that a line looks like a cord. `wide(s)` is the thread there, 0 for none.
/// `n` stitches, or as many as fit if it is 0.
pub fn stem(path: &Path, step: f64, slant: f64, ink: V3, seed: i64, wide: impl Fn(f64) -> f64, mut put: impl FnMut(Stitch, i64)) {
    let all = path.long();
    let n = (all / step).round().max(1.0);
    for i in 0..n as i64 {
        let (a, b) = (i as f64 / n * all, ((i as f64 + 1.9) / n * all).min(all));
        let w = wide(0.5 * (a + b));
        if w < 0.6 || b - a < 1.0 { continue; }
        let (p, q, va, vb) = (path.at(a), path.at(b), path.way(a), path.way(b));
        let (p, q) = ([p[0] - va[1] * slant, p[1] + va[0] * slant], [q[0] + vb[1] * slant, q[1] - vb[0] * slant]);
        let m = path.at(0.5 * (a + b));
        let l = far(p, q).max(1e-9);
        let bow = (m[0] - 0.5 * (p[0] + q[0])) * -(q[1] - p[1]) / l + (m[1] - 0.5 * (p[1] + q[1])) * (q[0] - p[0]) / l;
        put(Stitch { bow, arch: 0.22, ..Stitch::new(p, q, w, ink) }, seed.wrapping_mul(1009) + i);
    }
}
/// Running stitch, or back stitch if there is no room between
pub fn running(path: &Path, on: f64, gap: f64, wide: f64, ink: V3, seed: i64, mut put: impl FnMut(Stitch, i64)) {
    let all = path.long();
    let n = (all / (on + gap)).round().max(1.0);
    for i in 0..n as i64 {
        let (a, b) = ((i as f64 + 0.5 * gap / (on + gap)) / n * all, (i as f64 + 1.0 - 0.5 * gap / (on + gap)) / n * all);
        let (p, q, m) = (path.at(a), path.at(b), path.at(0.5 * (a + b)));
        let l = far(p, q).max(1e-9);
        let bow = (m[0] - 0.5 * (p[0] + q[0])) * -(q[1] - p[1]) / l + (m[1] - 0.5 * (p[1] + q[1])) * (q[0] - p[0]) / l;
        put(Stitch { bow, ..Stitch::new(p, q, wide, ink) }, seed.wrapping_mul(1013) + i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn satin_leaves_holes_open_and_covers_the_rest() {
        let ring = |r: f64, s: f64| (0..64).map(|i| { let a = s * i as f64 / 64.0 * TAU; [50.0 + r * a.cos(), 50.0 + r * a.sin()] }).collect::<Vec<P>>();
        let mut area = 0.0;
        satin(&[ring(40.0, 1.0), ring(20.0, -1.0)], [0.6, 0.8], [50.0; 2], 0.5, |a, b, _| {
            area += far(a, b) * 0.5;
            let m = along(a, b, 0.5);
            assert!((19.0..41.0).contains(&far(m, [50.0; 2])) || far(a, b) < 1.0, "{m:?}");
        });
        assert!((area / (TAU / 2.0 * 1200.0) - 1.0).abs() < 0.02, "{area}");
    }
    #[test]
    fn no_piece_of_a_long_thread_is_long() {
        // With its uneven ends and what it lies over the next one
        for seed in 0..50 { shorten(Stitch::new([0.0; 2], [400.0, 30.0], 3.0, [0.0; 3]), 42.0, seed, |s, _| assert!(s.long() < 1.8 * 42.0, "{}", s.long())); }
    }
}
