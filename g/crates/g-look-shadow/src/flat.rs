//! What is left of a surface when it is pressed flat: its outline on the picture, and how far every point of it is from there.
use crate::cut::*;
use g_core::*;
use g_draw::{View, P};

/// How a body stands on the picture: a point it turns around, its turn, and pixels at 1080 lines per meter when the shot began.
/// Grain and holes are laid out in these axes, so they stay on the piece while it moves, tilts or comes closer.
#[derive(Clone, Copy, Debug)]
pub struct Pin { pub at: P, pub roll: f64, pub zoom: f64 }
impl Pin {
    pub fn on(&self, p: P) -> P { let (s, c) = self.roll.sin_cos(); let q = minus(p, self.at); [(q[0] * c + q[1] * s) * self.zoom, (q[1] * c - q[0] * s) * self.zoom] }
}

/// A flat piece
pub struct Flat {
    pub tris: Vec<[Corner; 3]>,
    /// The stretches of its outline
    pub rim: Vec<[P; 2]>,
}
impl Flat {
    /// `None` if nothing of it is in front of the lens. Of a closed surface only the near side counts, so no place is covered twice.
    /// Open ends of tubes and cups are closed: card has no inside.
    pub fn of(p: &Patch, v: &View, pin: &Pin, lies: bool) -> Option<Flat> {
        let (nu, nv) = (p.nu, p.nv);
        if nu < 2 || nv < 2 || p.p.len() < nu * nv { return None; }
        let same = |a: V3, b: V3| len(sub(a, b)) < 1e-6;
        let wrap = (0..nv).all(|j| same(p.p[j * nu], p.p[j * nu + nu - 1])) && nu > 3;
        let around = nv > 3 && (0..nu).all(|i| same(p.p[i], p.p[(nv - 1) * nu + i]));
        let px: Vec<V3> = p.p.iter().map(|q| v.px(*q)).collect();
        let eye = v.cam.eye;
        // Does the grid turn its outside toward its normals?
        let mut turn = 0.0;
        let normal = |t: [usize; 3]| cross(sub(p.p[t[1]], p.p[t[0]]), sub(p.p[t[2]], p.p[t[0]]));
        let halves = |j: usize, i: usize| { let (a, c) = (j * nu + i, (j + 1) * nu + i); [[a, a + 1, c + 1], [a, c + 1, c]] };
        for j in 0..nv - 1 { for i in 0..nu - 1 { for t in halves(j, i) { turn += dot(normal(t), p.n[t[0]]); } } }
        let turn = if turn < 0.0 { -1.0 } else { 1.0 };
        // 1 toward us, -1 away, 0 for what has no size
        let facing = |t: [usize; 3]| {
            let n = normal(t);
            if len(n) < 1e-14 || t.iter().any(|k| !px[*k][0].is_finite()) { return 0i8; }
            if turn * dot(n, sub(eye, p.p[t[0]])) > 0.0 { 1 } else { -1 }
        };
        let (rows, cols) = (nv - 1, nu - 1);
        let mut face = vec![[0i8; 2]; rows * cols];
        for j in 0..rows { for i in 0..cols {
            let f = halves(j, i).map(facing);
            face[j * cols + i] = [if f[0] == 0 { f[1] } else { f[0] }, if f[1] == 0 { f[0] } else { f[1] }];
        } }
        // Both sides of an open sheet can be seen, unless it lies on something
        let both = !wrap && !lies;
        let shown = |f: i8| f > 0 || both && f < 0;
        let mut rim: Vec<[P; 2]> = Vec::new();
        let q = |k: usize| [px[k][0], px[k][1]];
        let mut edge = |a: usize, b: usize, f: i8, g: i8| if (shown(f) != shown(g) || both && f != g) && q(a)[0].is_finite() && q(b)[0].is_finite() && dist(q(a), q(b)) > 1e-3 { rim.push([q(a), q(b)]); };
        for j in 0..rows { for i in 0..cols {
            let (f, a, c) = (face[j * cols + i], j * nu + i, (j + 1) * nu + i);
            edge(a, c + 1, f[0], f[1]);
            // To the right and above. The first ones have a left and a lower side too.
            let right = if i + 1 < cols { face[j * cols + i + 1][1] } else if wrap { face[j * cols][1] } else { 0 };
            edge(a + 1, c + 1, f[0], right);
            if i == 0 && !wrap { edge(a, c, f[1], 0); }
        } }
        // The rings between rows, and the lids over open ends
        let mut tris: Vec<[Corner; 3]> = Vec::new();
        let mid = mul(p.p.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / p.p.len() as f64);
        let lid = |j: usize, tris: &mut Vec<[V3; 3]>| -> i8 {
            let ring = &p.p[j * nu..j * nu + cols];
            let hub = mul(ring.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / cols as f64);
            if !wrap || around || ring.iter().all(|q| len(sub(*q, hub)) < 1e-4) { return 0; }
            let mut n = (0..cols).fold([0.0; 3], |s, i| add(s, cross(sub(ring[i], hub), sub(ring[(i + 1) % cols], hub))));
            if dot(n, sub(hub, mid)) < 0.0 { n = mul(n, -1.0); }
            if dot(n, sub(eye, hub)) <= 0.0 { return -1; }
            for i in 0..cols { tris.push([hub, ring[i], ring[(i + 1) % cols]]); }
            1
        };
        let mut lids = Vec::new();
        let ends = [lid(0, &mut lids), lid(nv - 1, &mut lids)];
        for j in 0..=rows { for i in 0..cols {
            let below = if j > 0 { face[(j - 1) * cols + i][1] } else if around { face[(rows - 1) * cols + i][1] } else { ends[0] };
            let above = if j < rows { face[j * cols + i][0] } else if around { continue } else { ends[1] };
            if j == 0 && around { edge(i, i + 1, face[i][0], below); } else { edge(j * nu + i, j * nu + i + 1, below, above); }
        } }
        if rim.is_empty() { return None; }
        let rim32: Vec<[f32; 5]> = rim.iter().map(|[a, b]| { let d = minus(*b, *a); [a[0] as f32, a[1] as f32, d[0] as f32, d[1] as f32, 1.0 / ((d[0] * d[0] + d[1] * d[1]).max(1e-12) as f32)] }).collect();
        let far = |p: P| {
            let (x, y) = (p[0] as f32, p[1] as f32);
            rim32.iter().map(|[ax, ay, dx, dy, k]| { let (u, w) = (x - ax, y - ay); let t = ((u * dx + w * dy) * k).clamp(0.0, 1.0); let (u, w) = (u - t * dx, w - t * dy); u * u + w * w }).fold(f32::MAX, f32::min).sqrt() as f64
        };
        let mut known = vec![-1.0f64; nu * nv];
        let mut corner = |k: usize| { if known[k] < 0.0 { known[k] = far(q(k)); } Corner { at: q(k), edge: known[k], on: pin.on(q(k)) } };
        for j in 0..rows { for i in 0..cols { for (t, f) in halves(j, i).into_iter().zip(face[j * cols + i]) {
            if shown(f) && t.iter().all(|k| px[*k][0].is_finite()) && len(normal(t)) > 0.0 { tris.push(t.map(&mut corner)); }
        } } }
        tris.extend(lids.iter().filter_map(|t| { let c = t.map(|p| v.at(p)); c.iter().all(|p| p[0].is_finite()).then(|| c.map(|p| Corner { at: p, edge: far(p), on: pin.on(p) })) }));
        if tris.is_empty() { return None; }
        Some(Flat { tris, rim })
    }
    /// Pixels to the edge, above 0 inside
    pub fn deep(&self, p: P) -> f64 {
        let (mut inside, mut best) = (false, f64::MAX);
        for [a, b] in &self.rim {
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) { inside = !inside; }
            best = best.min(near(p, *a, *b).0);
        }
        if inside { best } else { -best }
    }
    /// How far it is from a point inside to the outline in some direction. The nearest one, if there are more.
    pub fn reach(&self, from: P, to: P) -> f64 {
        self.rim.iter().filter_map(|[a, b]| {
            let (d, q) = (minus(*b, *a), minus(*a, from));
            let k = to[0] * d[1] - to[1] * d[0];
            if k.abs() < 1e-9 { return None; }
            let (t, u) = ((q[0] * d[1] - q[1] * d[0]) / k, (q[0] * to[1] - q[1] * to[0]) / k);
            (t > 0.0 && (-1e-6..=1.0 + 1e-6).contains(&u)).then_some(t)
        }).fold(f64::MAX, f64::min)
    }
}
