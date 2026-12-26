//! Hard shapes, each built once around its own middle: a bar stands along y, a disc and a ring lie flat, a box looks along z.
use crate::flesh::tube;
use g_core::*;
use std::f64::consts::PI;

/// A position and three axes. A mirrored one is left-handed, and everything in it is mirrored too.
#[derive(Clone, Copy, Debug)]
pub struct Frame { pub p: V3, pub x: V3, pub y: V3, pub z: V3 }
impl Frame {
    pub const HOME: Frame = Frame { p: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] };
    pub fn dir(&self, v: V3) -> V3 { add(mul(self.x, v[0]), add(mul(self.y, v[1]), mul(self.z, v[2]))) }
    pub fn at(&self, v: V3) -> V3 { add(self.p, self.dir(v)) }
    /// This frame, and then the other one inside it
    pub fn then(&self, o: &Frame) -> Frame { Frame { p: self.at(o.p), x: self.dir(o.x), y: self.dir(o.y), z: self.dir(o.z) } }
    /// A direction and a point as this frame sees them
    pub fn into_dir(&self, v: V3) -> V3 { [dot(self.x, v), dot(self.y, v), dot(self.z, v)] }
    pub fn local(&self, p: V3) -> V3 { self.into_dir(sub(p, self.p)) }
    pub fn seen_from(&self, o: &Frame) -> Frame { Frame { p: o.local(self.p), x: o.into_dir(self.x), y: o.into_dir(self.y), z: o.into_dir(self.z) } }
    /// Turned around a point and an axis, both given outside
    pub fn turned(&self, about: V3, axis: V3, by: f64) -> Frame {
        let r = |v| rotate(v, axis, by);
        Frame { p: add(about, r(sub(self.p, about))), x: r(self.x), y: r(self.y), z: r(self.z) }
    }
    /// Mirrored left to right, at this x
    pub fn mirrored(&self, x: f64) -> Frame {
        let m = |v: V3| [-v[0], v[1], v[2]];
        Frame { p: [2.0 * x - self.p[0], self.p[1], self.p[2]], x: m(self.x), y: m(self.y), z: m(self.z) }
    }
    pub fn moved(&self, by: V3) -> Frame { Frame { p: add(self.p, by), ..*self } }
    pub fn patch(&self, q: &Patch) -> Patch {
        Patch { p: q.p.iter().map(|p| self.at(*p)).collect(), n: q.n.iter().map(|n| self.dir(*n)).collect(), spine: q.spine.as_ref().map(|(l, r)| (l.iter().map(|p| self.at(*p)).collect(), r.clone())), ..*q }
    }
}

const FLAT: Piece = Piece::Hill; // replaced by whoever uses the shape
fn grid(nu: usize, nv: usize, at: impl Fn(usize, usize) -> (V3, V3)) -> Patch {
    let (mut p, mut n) = (Vec::with_capacity(nu * nv), Vec::with_capacity(nu * nv));
    for j in 0..nv { for i in 0..nu { let (a, b) = at(i, j); p.push(a); n.push(b); } }
    Patch { mat: Mat::Plain, tint: 0, piece: FLAT, nu, nv, p, n, spine: None, glow: 0.0 }
}

const AROUND: usize = 25;
/// Turned on a lathe: rows of radius, height and the slope of the surface there
fn lathe(rows: &[(f64, f64, [f64; 2])], bow: impl Fn(f64) -> (V3, f64)) -> Patch {
    grid(AROUND, rows.len(), |i, j| {
        let (s, c) = (i as f64 / (AROUND - 1) as f64 * TAU).sin_cos();
        let (r, y, [out, up]) = rows[j];
        let (shift, slope) = bow(y);
        // A bow leans the cross section along with the line
        let tip = |v: V3| rotate(v, [1.0, 0.0, 0.0], slope);
        (add(shift, tip([s * r, 0.0, c * r])), tip([s * out, up, c * out]))
    })
}
/// A closed rod from `-long / 2` to `long / 2`, `a` thick at the start and `b` at the end, bowed toward z
pub fn bar(long: f64, a: f64, b: f64, bend: f64) -> Patch {
    let (ra, rb, h) = (a / 2.0, b / 2.0, long / 2.0);
    let slope = norm([long, ra - rb, 0.0]);
    let side = [slope[0], slope[1]];
    let edge = |r: f64| (0.18 * r).min(0.1 * long);
    let (ea, eb) = (edge(ra), edge(rb));
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let n = if bend == 0.0 { 6 } else { 16 };
    let mut rows = vec![(0.0, -h, [0.0, -1.0]), (ra - ea, -h, [0.0, -1.0]), (ra - 0.3 * ea, -h + 0.3 * ea, [half, -half])];
    for k in 0..=n { let v = k as f64 / n as f64; rows.push((mix(ra, rb, v), mix(-h + ea, h - eb, v), side)); }
    rows.extend([(rb - 0.3 * eb, h - 0.3 * eb, [half, half]), ((rb - eb).max(0.0), h, [0.0, 1.0]), (0.0, h, [0.0, 1.0])]);
    let bow = |y: f64| { let v = clamp(y / h.max(1e-9), -1.0, 1.0); ([0.0, y, bend * long * (1.0 - v * v)], if bend == 0.0 { 0.0 } else { (-2.0 * bend * long * v / h.max(1e-9)).atan() }) };
    let mut p = lathe(&rows, bow);
    if long > 3.0 * a.max(b) { p.spine = Some((rows.iter().map(|r| bow(r.1).0).collect(), rows.iter().map(|r| r.0.max(0.2 * ra.min(rb.max(0.3 * ra)))).collect())); }
    p
}
pub fn disc(size: f64, thick: f64) -> Patch {
    let (r, h) = (size / 2.0, thick / 2.0);
    let e = (0.3 * h).min(0.1 * r);
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let rows = [(0.0, -h, [0.0, -1.0]), (0.5 * r, -h, [0.0, -1.0]), (r - e, -h, [0.0, -1.0]), (r - 0.3 * e, -h + 0.3 * e, [half, -half]), (r, -h + e, [1.0, 0.0]), (r, h - e, [1.0, 0.0]), (r - 0.3 * e, h - 0.3 * e, [half, half]), (r - e, h, [0.0, 1.0]), (0.5 * r, h, [0.0, 1.0]), (0.0, h, [0.0, 1.0])];
    // More corners around, because it may be large in the picture
    let n = 49;
    grid(n, rows.len(), |i, j| { let (s, c) = (i as f64 / (n - 1) as f64 * TAU).sin_cos(); let (r, y, [out, up]) = rows[j]; ([s * r, y, c * r], [s * out, up, c * out]) })
}
pub fn ring(size: f64, thick: f64) -> Patch {
    let (t, r) = (thick / 2.0, (size / 2.0 - thick / 2.0).max(thick / 4.0));
    let (nu, nv) = (11, 49);
    let line = |j: usize| { let (s, c) = (j as f64 / (nv - 1) as f64 * TAU).sin_cos(); [s, 0.0, c] };
    let mut p = grid(nu, nv, |i, j| {
        let (out, (s, c)) = (line(j), (i as f64 / (nu - 1) as f64 * TAU).sin_cos());
        let n = add(mul(out, c), [0.0, s, 0.0]);
        (add(mul(out, r), mul(n, t)), n)
    });
    p.spine = Some(((0..nv).map(|j| mul(line(j), r)).collect(), vec![t; nv]));
    p
}
/// A ball, or a pebble with three different sizes: wide, tall, long
pub fn ball(size: V3) -> Patch {
    let (nu, nv) = (29, 17);
    let r = mul(size, 0.5);
    grid(nu, nv, |i, j| {
        let ((s, c), (sv, cv)) = ((i as f64 / (nu - 1) as f64 * TAU).sin_cos(), ((j as f64 / (nv - 1) as f64 - 0.5) * PI).sin_cos());
        let d = [s * cv, sv, c * cv];
        ([d[0] * r[0], d[1] * r[1], d[2] * r[2]], norm([d[0] / r[0], d[1] / r[1], d[2] / r[2]]))
    })
}
/// A block with rounded edges: wide, tall, long
pub fn block(size: V3, round: f64) -> Patch {
    let h = mul(size, 0.5);
    let least = h[0].min(h[1]).min(h[2]);
    let r = (round * least).max((0.03 * least).min(0.004)).min(0.999 * least);
    let core = [h[0] - r, h[1] - r, h[2] - r];
    const M: usize = 3; // steps in a quarter turn
    let (nu, half) = (4 * (M + 1) + 1, 2 * (M + 1));
    let nv = half + 2;
    grid(nu, nv, |i, j| {
        let k = i % (nu - 1);
        let (corner, step) = (k / (M + 1), (k % (M + 1)) as f64 / M as f64);
        let (s, c) = ((corner as f64 + step) * PI / 2.0).sin_cos();
        let at = [[1.0, 1.0], [1.0, -1.0], [-1.0, -1.0], [-1.0, 1.0]][corner];
        // The corner between z and x comes first, and it goes around from there
        let flat = [s, 0.0, c];
        let (sx, sz) = (at[0], at[1]);
        if j == 0 || j == nv - 1 { let y = if j == 0 { -1.0 } else { 1.0 }; return ([0.0, y * h[1], 0.0], [0.0, y, 0.0]); }
        let row = j - 1;
        let (top, q) = (row > M, (row % (M + 1)) as f64 / M as f64);
        let (sv, cv) = (if top { q * PI / 2.0 } else { (q - 1.0) * PI / 2.0 }).sin_cos();
        let n = [flat[0] * cv, sv, flat[2] * cv];
        ([sx * core[0] + n[0] * r, if top { core[1] } else { -core[1] } + n[1] * r, sz * core[2] + n[2] * r], n)
    })
}
/// Like a brim or a plate: much wider than high
pub fn lies_flat(outline: &[[f64; 2]]) -> bool {
    let range = |k: usize| outline.iter().map(|p| p[k]).fold(f64::MIN, f64::max) - outline.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
    range(1) < 0.35 * range(0)
}
/// Turned on a lathe from an outline of radius and height, `s` times as big. Its middle is where the outline's zero is.
/// `curl` rolls the outer edge up, more at the sides than in front.
pub fn spun(outline: &[[f64; 2]], curl: f64, s: f64) -> Patch {
    const NU: usize = 33;
    let (first, last) = (outline[0], outline[outline.len() - 1]);
    let chord = [last[0] - first[0], last[1] - first[1]];
    let long = chord[0].hypot(chord[1]).max(1e-9);
    let straight = outline.iter().all(|p| ((p[0] - first[0]) * chord[1] - (p[1] - first[1]) * chord[0]).abs() / long < 0.03 * long);
    let flat = lies_flat(outline);
    let steps = outline.len() - 1;
    let nv = if flat { (2 * steps + 1).max(5) } else if straight { 3 } else { (3 * steps).max(12) };
    let (near, far) = outline.iter().fold((f64::MAX, 0.0f64), |(a, b), p| (a.min(p[0]), b.max(p[0])));
    let (from, run) = (mix(near, far, 4.0 / 31.0), (far - near) * 26.0 / 31.0);
    let mut p = Patch::build(Mat::Plain, FLAT, NU, nv, PatchSpec { outward: None, wrap: true }, |a, v| {
        let [w, y] = spline(outline, v);
        let (sa, ca) = (a * TAU).sin_cos();
        let rolled = if curl > 0.0 && w > from && run > 1e-6 { curl * ((w - from) / run).powi(2) * (0.35 + ca.powi(2)) } else { 0.0 };
        let w = w.max(0.0);
        [ca * w * s, (y + rolled) * s, sa * w * s]
    });
    // Outside is where the outline has it on its way down. A flat thing shows its top.
    let down = if chord[1] > 0.0 && !flat { -1.0 } else { 1.0 };
    for j in 0..nv {
        let (a, b) = (spline(outline, j.saturating_sub(1) as f64 / (nv - 1) as f64), spline(outline, (j + 1).min(nv - 1) as f64 / (nv - 1) as f64));
        let out = if flat { [0.0, 1.0] } else { [(a[1] - b[1]) * down, (b[0] - a[0]) * down] };
        for i in 0..NU {
            let (sa, ca) = (i as f64 / (NU - 1) as f64 * TAU).sin_cos();
            let n = &mut p.n[j * NU + i];
            if dot(*n, [ca * out[0], out[1], sa * out[0]]) < 0.0 { *n = mul(*n, -1.0); }
        }
    }
    p
}
/// Flat cloth or paper: wide and long, a hair thick
pub fn sheet(wide: f64, long: f64) -> Patch { grid(13, 13, |i, j| ([(i as f64 / 12.0 - 0.5) * wide, 0.0, (j as f64 / 12.0 - 0.5) * long], [0.0, 1.0, 0.0])) }

/// Stretched over lines that each go from one end to the other. The rows between them hang a little.
pub fn spread(lines: &[Vec<V3>], closed: bool, sag: f64, flutter: impl Fn(f64, f64) -> f64) -> Patch {
    const BETWEEN: usize = 6;
    let n = lines.len();
    let spans = if closed { n } else { n - 1 };
    let (nu, nv) = (lines[0].len(), spans * BETWEEN + 1);
    let at = |i: usize, j: usize| -> V3 {
        let (k, f) = ((j / BETWEEN).min(spans - 1), j as f64 / BETWEEN as f64);
        let f = f - k as f64;
        let l = |k: i64| { let k = if closed { k.rem_euclid(n as i64) } else { k.clamp(0, n as i64 - 1) } as usize; lines[k][i] };
        // Cloth between ribs is straight across, not a smooth hump
        mix3(l(k as i64), l(k as i64 + 1), f)
    };
    let mut p: Vec<V3> = Vec::with_capacity(nu * nv);
    for j in 0..nv { for i in 0..nu { p.push(at(i, j)); } }
    let normal = |p: &[V3], i: usize, j: usize| {
        let g = |i: usize, j: usize| p[j * nu + i];
        let du = sub(g((i + 1).min(nu - 1), j), g(i.saturating_sub(1), j));
        let (a, b) = if closed { ((j + 1) % (nv - 1), (j + nv - 2) % (nv - 1)) } else { ((j + 1).min(nv - 1), j.saturating_sub(1)) };
        norm(cross(du, sub(g(i, a), g(i, b))))
    };
    let flat: Vec<V3> = (0..nv).flat_map(|j| (0..nu).map(move |i| (i, j))).map(|(i, j)| normal(&p, i, j)).collect();
    for j in 0..nv { for i in 0..nu {
        let (u, f) = (i as f64 / (nu - 1) as f64, (j % BETWEEN) as f64 / BETWEEN as f64);
        let wide = len(sub(at(i, (j / BETWEEN) * BETWEEN), at(i, ((j / BETWEEN + 1) * BETWEEN).min(nv - 1))));
        let k = 4.0 * f * (1.0 - f) * wide;
        p[j * nu + i] = mad(mad(p[j * nu + i], [0.0, -1.0, 0.0], sag * k), flat[j * nu + i], flutter(u, j as f64 / (nv - 1) as f64) * k);
    } }
    let n = (0..nv).flat_map(|j| (0..nu).map(move |i| (i, j))).map(|(i, j)| normal(&p, i, j)).collect();
    Patch { mat: Mat::Cloth, tint: 0, piece: FLAT, nu, nv, p, n, spine: None, glow: 0.0 }
}

/// A belt around round things that lie in one plane, given as middles and radii. `n` is the way their axes point.
pub fn belt(rounds: &[(V3, f64)], n: V3, thick: f64, wide: f64) -> Patch {
    let e1 = crate::flesh::across(n);
    let e2 = cross(n, e1);
    let at = rounds[0].0;
    // The outline of all of them: how far each direction reaches
    const STEPS: usize = 96;
    let mut line: Vec<V3> = (0..=STEPS).map(|k| {
        let (s, c) = (k as f64 / STEPS as f64 * TAU).sin_cos();
        let d = add(mul(e1, c), mul(e2, s));
        let far = |r: &(V3, f64)| dot(sub(r.0, at), d) + r.1;
        let r = rounds.iter().max_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(&rounds[0]);
        let flat = sub(r.0, mul(n, dot(sub(r.0, at), n)));
        mad(flat, d, r.1 + thick / 2.0)
    }).collect();
    let last = line.len() - 1;
    line[last] = line[0];
    let rad = vec![1.0; line.len()];
    let out: Vec<V3> = (0..=STEPS).map(|k| { let (s, c) = (k as f64 / STEPS as f64 * TAU).sin_cos(); add(mul(e1, c), mul(e2, s)) }).collect();
    let mut p = grid(9, line.len(), |i, j| {
        let (s, c) = (i as f64 / 8.0 * TAU).sin_cos();
        // Nearly a rectangle
        let q = |v: f64| v.signum() * v.abs().powf(0.4);
        (add(line[j], add(mul(n, 0.5 * wide * q(c)), mul(out[j], 0.5 * thick * q(s)))), norm(add(mul(n, c), mul(out[j], s))))
    });
    p.spine = Some((line, rad.iter().map(|_| 0.5 * thick.max(wide)).collect()));
    p
}

/// A shell or horn: it coils around x and gets thinner toward the middle
pub fn coil(size: f64, turns: f64) -> Patch {
    let r = size / 2.0;
    let n = (28.0 * turns) as usize + 8;
    let mut pts = Vec::new();
    let mut rad = Vec::new();
    for k in 0..=n {
        let v = k as f64 / n as f64;
        let g = (-1.9 * v).exp();
        let (s, c) = (v * turns * TAU - 0.4).sin_cos();
        let t = 0.42 * r * g;
        pts.push([0.5 * r * v * v, -c * (r * g - t), s * (r * g - t)]);
        rad.push(t);
    }
    tube(Mat::Plain, FLAT, 15, pts, rad, [1.0, 0.0, 0.0], 1.0).0
}
