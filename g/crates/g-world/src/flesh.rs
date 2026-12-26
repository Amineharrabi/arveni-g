//! What every body is made of: limbs, and ways to find a spot on a surface.
use g_core::*;
use std::f64::consts::PI;

pub type Ground<'a> = &'a (dyn Fn(f64, f64) -> f64 + Sync);
pub const Y: V3 = [0.0, 1.0, 0.0];

/// A body as it is right now
#[derive(Default)]
pub struct Flesh { pub patches: Vec<Patch>, pub discs: Vec<Disc>, pub eyes: Vec<EyeState>, pub mouths: Vec<MouthState>, pub tips: Vec<V3> }
impl Flesh {
    /// Put a face on that was made apart from the body
    pub fn wear(&mut self, face: Flesh) {
        let on = self.patches.len();
        let moved = |r: std::ops::Range<usize>| r.start + on..r.end + on;
        self.eyes.extend(face.eyes.into_iter().map(|e| EyeState { patches: moved(e.patches.clone()), ..e }));
        self.mouths.extend(face.mouths.into_iter().map(|m| MouthState { patches: moved(m.patches.clone()), ..m }));
        self.patches.extend(face.patches);
        self.tips.extend(face.tips);
        self.discs.extend(face.discs);
    }
}

pub fn flat(a: V3) -> V3 { [a[0], 0.0, a[2]] }
/// Forward and right for a heading. Heading 0 looks at +z, the usual side of the camera.
pub fn axes(yaw: f64) -> (V3, V3) { let (s, c) = yaw.sin_cos(); ([s, 0.0, c], [c, 0.0, -s]) }
pub fn heading(d: V3) -> f64 { d[0].atan2(d[2]) }
/// A list of numbers read at `x`, softened over `r` entries to both sides, so that it has no corners
pub fn soften(x: f64, r: f64, at: impl Fn(i64) -> f64) -> f64 {
    let (mut sum, mut w) = (0.0, 0.0);
    for i in (x - r).ceil() as i64..=(x + r).floor() as i64 { let g = (1.0 - ((i as f64 - x) / r).powi(2)).max(0.0).powi(2); sum += g * at(i); w += g; }
    if w > 0.0 { sum / w } else { at(x.round() as i64) }
}
pub fn wrap(a: f64) -> f64 { (a + PI).rem_euclid(TAU) - PI }
/// Any direction at right angles to `d`
pub fn across(d: V3) -> V3 { norm(cross(d, if d[1].abs() > 0.95 { [1.0, 0.0, 0.0] } else { Y })) }

/// A tube along `pts`, with thickness `rad` at each point. `side` fixes how it is rolled at the start.
/// Returns the patch and the up direction at each row.
pub fn tube(mat: Mat, piece: Piece, nu: usize, pts: Vec<V3>, rad: Vec<f64>, side: V3, oval: f64) -> (Patch, Vec<(V3, V3)>) {
    let last = pts.len() - 1;
    let mut side = side;
    let mut frames = Vec::with_capacity(pts.len());
    for i in 0..=last {
        let t = norm(sub(pts[(i + 1).min(last)], pts[i.saturating_sub(1)]));
        let next = norm(mad(side, t, -dot(side, t)));
        side = if len(next) < 0.5 { across(t) } else { next };
        frames.push((side, cross(side, t)));
    }
    let (mut p, mut n) = (Vec::with_capacity(nu * pts.len()), Vec::with_capacity(nu * pts.len()));
    for (i, (s, up)) in frames.iter().enumerate() {
        // Where it gets thinner its skin turns toward the end, or a round tip would have a crease across its crown
        let (a, b) = (i.saturating_sub(1), (i + 1).min(last));
        let (along, thinner) = (sub(pts[b], pts[a]), rad[a] - rad[b]);
        let lean = mul(norm(along), thinner / len(along).max(1e-9));
        for k in 0..nu {
            let (st, ct) = (k as f64 / (nu - 1) as f64 * TAU).sin_cos();
            p.push(add(pts[i], add(mul(*s, ct * rad[i]), mul(*up, st * rad[i] * oval))));
            n.push(norm(add(lean, add(mul(*s, ct), mul(*up, st)))));
        }
    }
    (Patch { mat, tint: 0, piece, nu, nv: last + 1, p, n, spine: Some((pts, rad)), glow: 0.0 }, frames)
}

/// A spot glued to a patch: it moves wherever that bit of surface goes
#[derive(Clone, Copy, Debug)]
pub struct Pin { pub patch: usize, k: usize, a: f64, b: f64, low: bool }
impl Pin {
    /// Where a ray leaves the surface for good
    pub fn cast(patches: &[Patch], which: usize, from: V3, dir: V3) -> Option<Pin> {
        let q = &patches[which];
        let (mut far, mut best) = (1e-6, None);
        for j in 0..q.nv - 1 { for i in 0..q.nu - 1 {
            let k = j * q.nu + i;
            let (p00, p10, p01, p11) = (q.p[k], q.p[k + 1], q.p[k + q.nu], q.p[k + q.nu + 1]);
            for low in [true, false] {
                let (o, e1, e2) = if low { (p00, sub(p10, p00), sub(p01, p00)) } else { (p11, sub(p01, p11), sub(p10, p11)) };
                let h = cross(dir, e2);
                let det = dot(e1, h);
                if det.abs() < 1e-14 { continue; }
                let s = sub(from, o);
                let a = dot(s, h) / det;
                let c = cross(s, e1);
                let (b, d) = (dot(dir, c) / det, dot(e2, c) / det);
                if a >= -1e-9 && b >= -1e-9 && a + b <= 1.0 + 1e-9 && d > far { far = d; best = Some(Pin { patch: which, k, a, b, low }); }
            }
        } }
        best
    }
    /// The same, but it always finds something: a ray that slips through an opening takes the nearest corner
    pub fn find(patches: &[Patch], which: usize, from: V3, dir: V3) -> Pin {
        Pin::cast(patches, which, from, dir).unwrap_or_else(|| {
            let q = &patches[which];
            let along = |k: usize| dot(norm(sub(q.p[k], from)), dir);
            let k = (0..(q.nv - 1) * q.nu).filter(|k| k % q.nu + 1 < q.nu).max_by(|a, b| along(*a).total_cmp(&along(*b))).unwrap_or(0);
            Pin { patch: which, k, a: 0.0, b: 0.0, low: true }
        })
    }
    /// Point and normal
    pub fn at(&self, patches: &[Patch]) -> (V3, V3) {
        let q = &patches[self.patch];
        let (o, i, j) = if self.low { (self.k, self.k + 1, self.k + q.nu) } else { (self.k + q.nu + 1, self.k + q.nu, self.k + 1) };
        let g = |v: &[V3]| add(mul(v[o], 1.0 - self.a - self.b), add(mul(v[i], self.a), mul(v[j], self.b)));
        (g(&q.p), norm(g(&q.n)))
    }
}
