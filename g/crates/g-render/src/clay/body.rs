//! People, things and what they wear. The world shapes them; here they are pressed together out of pieces: what is
//! set into a face is pushed in, so the skin comes up around it, and suckers are pellets.
use super::still::{lay, sheet};
use arveni::model::EyeKind;
use g_core::{eyes::{EyeState, ACROSS, ALONG, EYE}, *};

/// A patch with its surface measured in meters. `seed` makes the marks of one piece differ from those of the next.
fn piece(out: &mut Mesh, p: &Patch, seed: usize) {
    if p.nu < 2 || p.nv < 2 { return; }
    let (row, col) = (p.nv / 2 * p.nu, p.nu / 4);
    let along = |a: usize, step: usize, n: usize| (1..n).map(|k| len(sub(p.p[a + k * step], p.p[a + (k - 1) * step]))).sum::<f64>();
    let (w, h) = (along(row, 1, p.nu) / (p.nu - 1) as f64, along(col, p.nu, p.nv) / (p.nv - 1) as f64);
    let small = matches!(p.mat, Mat::Eye | Mat::Iris | Mat::Pupil | Mat::Glint | Mat::Line);
    let about: Vec<V3> = (0..p.nu * p.nv).map(|k| {
        let (x, y) = ((k % p.nu) as f64, (k / p.nu) as f64);
        // Small pieces only need to know where their edges are
        if p.mat == Mat::Light { [0.0, 0.0, p.glow] } else if small { [0.0, x / (p.nu - 1) as f64 * 2.0 - 1.0, y / (p.nv - 1) as f64 * 2.0 - 1.0] } else { [0.0, x * w, y * h] }
    }).collect();
    lay(out, p, &about, Mesh::code(p.mat, p.tint) + 8192.0 * (seed % 2000) as f32);
}

pub fn actor(a: &Actor, index: usize, out: &mut Mesh) {
    let mut last = Piece::Hill;
    let mut seed = index * 130;
    for p in &a.patches {
        if p.piece != last { (seed, last) = (seed + 1, p.piece); }
        match &p.spine { Some((c, r)) if p.mat == Mat::Skin && p.nv > 3 => piece(out, &rolled(p, c, r), seed), _ => piece(out, p, seed) }
    }
    for e in &a.eyes { if let (Some(ps), Some(skin)) = (a.patches.get(e.patches.clone()), a.patches.get(e.patches.start + EYE - 1)) { rim(e, ps, skin.tint, seed, out); } }
    for (i, d) in a.discs.iter().enumerate() {
        let (x, k) = (norm(cross(d.n, [0.3, 1.0, 0.2])), Mesh::code(d.mat, d.tint) + 8192.0 * ((seed + i) % 2000) as f32);
        let y = cross(x, d.n);
        sheet(out, k, [10, 4], mad(d.p, d.n, -d.r), true, |u, v| {
            let ([w, high], (s, c)) = ([[1.0, -0.05], [0.96, 0.2], [0.62, 0.24], [0.0, 0.08]][(v * 3.0).round() as usize], (u * TAU).sin_cos());
            (add(d.p, add(mul(d.n, high * d.r), add(mul(x, c * w * d.r), mul(y, s * w * d.r)))), [0.0, c * w * d.r, s * w * d.r])
        });
    }
}
pub fn prop(h: &Prop, index: usize, out: &mut Mesh) { for (i, p) in h.patches.iter().enumerate() { piece(out, p, 1500 + index * 11 + i); } }

/// A limb is one roll of clay. Where the world bends it like a pipe it is bent like clay instead, and its open ends are rounded.
fn rolled(p: &Patch, spine: &[V3], r: &[f64]) -> Patch {
    let (nu, n) = (p.nu, p.nv);
    let mut c = spine.to_vec();
    let turn = |c: &[V3], j: usize| if j == 0 || j + 1 >= n { 0.0 } else { clamp(dot(norm(sub(c[j], c[j - 1])), norm(sub(c[j + 1], c[j]))), -1.0, 1.0).acos() };
    let sharp: Vec<f64> = (0..n).map(|j| smooth(0.3, 0.8, turn(spine, j))).collect();
    let soft: Vec<f64> = (0..n).map(|j| (j.saturating_sub(3)..(j + 4).min(n)).map(|k| sharp[k] * (1.0 - 0.25 * (k as f64 - j as f64).abs())).fold(0.0, f64::max)).collect();
    for _ in 0..4 { let old = c.clone(); for j in 1..n - 1 { c[j] = mix3(old[j], mul(add(old[j - 1], old[j + 1]), 0.5), 0.7 * soft[j]); } }
    let along = |c: &[V3], j: usize| norm(sub(c[(j + 1).min(n - 1)], c[j.saturating_sub(1)]));
    // Every ring turns with the middle line
    let mut rows: Vec<Vec<(V3, V3)>> = (0..n).map(|j| {
        let (a, b) = (along(spine, j), along(&c, j));
        let (axis, angle) = (cross(a, b), clamp(dot(a, b), -1.0, 1.0).acos());
        let carry = |v: V3| if len(axis) < 1e-6 { v } else { rotate(v, norm(axis), angle) };
        (0..nu).map(|i| (add(c[j], carry(sub(p.p[j * nu + i], spine[j]))), carry(p.n[j * nu + i]))).collect()
    }).collect();
    let full = r.iter().copied().fold(0.0, f64::max);
    let round = |row: &[(V3, V3)], m: V3, r: f64, way: V3| -> Vec<Vec<(V3, V3)>> { (1..=4).map(|k| {
        let (s, w) = (k as f64 / 4.0 * TAU / 4.0).sin_cos();
        row.iter().map(|(p, _)| { let d = sub(*p, m); (add(mad(m, d, w), mul(way, 0.85 * s * r)), norm(add(mul(norm(d), w), mul(way, s)))) }).collect()
    }).collect() };
    // A last ring that is much smaller than the one before is already half a cap
    let (last, full_end) = if r[n - 1] < 0.7 * r[n - 2] { (n - 2, r[n - 2]) } else { (n - 1, r[n - 1]) };
    if r[n - 1] > 0.03 * full { rows.truncate(last + 1); let cap = round(&rows[last], c[last], full_end, along(&c, last)); rows.extend(cap); }
    if r[0] > 0.12 * full { let mut cap = round(&rows[0], c[0], r[0], mul(along(&c, 0), -1.0)); cap.reverse(); cap.extend(rows); rows = cap; }
    // One more ring between every two, on a curve through them
    let nv = rows.len();
    let at = |j: isize, i: usize| rows[j.clamp(0, nv as isize - 1) as usize][i];
    let (mut q, mut m) = (Vec::with_capacity(nu * nv * 2), Vec::with_capacity(nu * nv * 2));
    for j in 0..nv as isize {
        for i in 0..nu { let (p, n) = at(j, i); q.push(p); m.push(n); }
        if j + 1 < nv as isize { for i in 0..nu {
            let (a, b, c, d) = (at(j - 1, i), at(j, i), at(j + 1, i), at(j + 2, i));
            q.push(sub(mul(add(b.0, c.0), 0.5625), mul(add(a.0, d.0), 0.0625)));
            m.push(norm(add(b.1, c.1)));
        } }
    }
    Patch { p: q, n: m, nv: 2 * nv - 1, spine: None, ..p.clone() }
}

/// Skin that came up around an eye when it was pushed in. Around a hole it goes down into the dark instead.
fn rim(e: &EyeState, patches: &[Patch], tint: u8, seed: usize, out: &mut Mesh) {
    // The piece that was pushed in. Folds of skin have an edge of their own, and a line is only drawn.
    let slot = match e.kind { EyeKind::Bead => 3, EyeKind::Tall | EyeKind::Almond => 0, EyeKind::Wedge | EyeKind::Slit | EyeKind::Hollow => 1, EyeKind::Level | EyeKind::Heavy | EyeKind::Line => return };
    let slot = if e.kind == EyeKind::Tall && patches[0].p[0] == patches[0].p[ALONG - 1] { 1 } else { slot };
    let Some(p) = patches.get(slot).filter(|p| p.p.len() == ALONG * ACROSS && len(sub(p.p[0], p.p[ALONG - 1])) > 0.2 * e.r) else { return };
    let mid = ACROSS / 2;
    let around: Vec<[f64; 2]> = (0..ALONG).map(|i| (i, ACROSS - 1)).chain([(ALONG - 1, mid)]).chain((0..ALONG).rev().map(|i| (i, 0))).chain([(0, mid)])
        .map(|(i, j)| { let q = sub(p.p[j * ALONG + i], e.c); [dot(q, e.x) / e.r, dot(q, e.y) / e.r] }).collect();
    let n = around.len();
    let middle = around.iter().fold([0.0; 2], |m, q| [m[0] + q[0] / n as f64, m[1] + q[1] / n as f64]);
    // Away from the piece at every point of its outline, evened out so that corners stay round
    let out_of: Vec<[f64; 2]> = (0..n).map(|i| {
        let mut d = [0.0; 2];
        for k in 1..=3 { let (a, b) = (around[(i + n - k) % n], around[(i + k) % n]); let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-6); d = [d[0] - (b[1] - a[1]) / l, d[1] + (b[0] - a[0]) / l]; }
        let c = [around[i][0] - middle[0], around[i][1] - middle[1]];
        let s = if d[0] * c[0] + d[1] * c[1] < 0.0 { -1.0 } else { 1.0 };
        let l = d[0].hypot(d[1]).max(1e-6) * s;
        [d[0] / l, d[1] / l]
    }).collect();
    let deep = e.kind == EyeKind::Hollow;
    // How far from the outline, and how high over the skin, in radii of the eye
    let shape: [[f64; 2]; 6] = if deep { [[0.05, -0.02], [0.0, 0.045], [-0.05, 0.05], [-0.1, 0.045], [-0.16, 0.04], [-0.2, 0.036]] } else { let w = if e.kind == EyeKind::Bead { 1.5 } else { 1.0 }; [[-0.03, 0.02], [0.02, 0.05 * w], [0.07 * w, 0.085 * w], [0.13 * w, 0.07 * w], [0.2 * w, 0.03 * w], [0.28 * w, -0.03]] };
    let code = Mesh::code(Mat::Skin, tint) + 8192.0 * ((seed + 900) % 2000) as f32;
    let at = |i: usize, k: usize| {
        let (q, d, [far, high]) = (around[i % n], out_of[i % n], shape[k]);
        let (x, y) = (q[0] + d[0] * far, q[1] + d[1] * far);
        mad(e.c, add(add(mul(e.x, x), mul(e.y, y)), mul(e.out, e.bed.at(x, y)[0] + high)), e.r)
    };
    let mut ring = Patch::build(Mat::Skin, Piece::Mouth, n + 1, shape.len(), PatchSpec { outward: Some(mad(e.c, e.out, -9.0 * e.r)), wrap: true }, |u, v| at((u * n as f64).round() as usize, (v * 5.0).round() as usize));
    if deep {
        // The wall of the hole faces its middle, and it gets darker the deeper it goes
        for k in 0..shape.len() { for i in 0..=n { let d = out_of[i % n]; let t = k as f64 / 5.0; let m = &mut ring.n[k * (n + 1) + i]; *m = norm(add(mul(*m, 1.0 - 0.8 * t), mul(add(mul(e.x, d[0]), mul(e.y, d[1])), -1.3 * t))); } }
    }
    let about: Vec<V3> = (0..(n + 1) * shape.len()).map(|k| { let t = (k / (n + 1)) as f64 / 5.0; [if deep { -0.55 * t } else { -0.4 * (1.0 - 5.0 * t).max(0.0) }, 5.0, 5.0] }).collect();
    lay(out, &ring, &about, code);
}

/// Leaves in the air are pellets too
pub fn loose(leaves: &[LooseLeaf], own: u8, bit: super::clays::Bit, out: &mut Mesh) {
    for f in leaves {
        let s = f.size * f.fade;
        if s < 1e-3 { continue; }
        let a = norm([f.spin.cos(), f.spin.sin(), 0.3]);
        let n = norm(cross(a, norm(cross(a, [f.tilt.sin(), 0.2, f.tilt.cos()]))));
        super::grown::pellet(out, super::still::code(own, bit, 30 + f.seed.unsigned_abs() as usize), f.p, n, f.spin, [1.15 * s, 0.8 * s], 0.2 * (hash(f.seed, 4) - 0.5));
    }
}
