//! Creatures and props. They stay solid, so they can turn and overlap, but they are colored in flat steps like everything else.
use crate::{far::Air, palette::Palette};
use g_core::{eyes::{EyeState, Role}, *};
use rayon::prelude::*;

/// Position 3, normal 3, how far along an arm (or from -1 to -2: how far out on a brim), how high on the body, material code.
/// What is painted on a face is flat: its color stands in place of the normal, and 4 to 5 in place of the arm says how much it is in shade. 3 there is a lid.
/// The fraction of the material code is how much fog lies over the whole body.
pub const VERT: usize = 9;
#[derive(Default)]
pub struct Solid { pub v: Vec<f32>, pub i: Vec<u32>, /** triangles that get an outline */ pub hull: Vec<u32>, /** where each point is when it throws a shadow */ pub shade: Vec<f32> }
impl Solid {
    fn add(&mut self, o: &Solid) {
        let first = (self.v.len() / VERT) as u32;
        self.v.extend_from_slice(&o.v);
        self.i.extend(o.i.iter().map(|i| i + first));
        self.hull.extend(o.hull.iter().map(|i| i + first));
    }
    pub fn clear(&mut self) { self.v.clear(); self.i.clear(); self.hull.clear(); self.shade.clear(); }
}

/// Which triangles belong to one body, and where it is drawn between the plants and trees
#[derive(Clone, Debug)]
pub struct Cast { pub z: f64, pub body: std::ops::Range<u32>, pub hull: std::ops::Range<u32> }

/// One piece of a body, ready to be turned into triangles
enum Bit<'a> { Skin(&'a Patch), Lid(&'a Patch, &'a EyeState, /** points of the skin around it, and which way they face */ Vec<(V3, V3)>), Paint(&'a Patch, V3, /** axes and size of an eye that is a little ball */ Option<&'a EyeState>), Discs(&'a Actor, usize) }
/// What all pieces of one body have in common: how finely it is drawn, where the ground is and how tall it stands, and its share of fog
#[derive(Clone, Copy)]
struct Whole { k: usize, floor: f64, tall: f64, fog: f64 }
impl Whole {
    /// The last numbers of a point
    fn rest(&self, p: V3, how: f64, code: f32) -> [f32; 3] { [how as f32, ((p[1] - self.floor) / self.tall) as f32, code + 0.9 * self.fog as f32] }
}

/// Bodies with the props they wear or hold, and props in the air by themselves
pub fn pose(stage: &dyn Stage, pal: &Palette, s: &State, air: &Air, out: &mut Solid) -> Vec<Cast> {
    out.clear();
    let mut casts = Vec::new();
    let mut add = |z: f64, k: usize, root: V3, tall: f64, jumps: bool, bits: Vec<Bit>| {
        let (from, hull) = (out.i.len() as u32, out.hull.len() as u32);
        let whole = Whole { k, floor: root[1], tall, fog: air.over(add(root, [0.0, 0.5 * tall, 0.0])) };
        let done: Vec<Solid> = bits.par_iter().map(|b| match b { Bit::Skin(p) => skin(p, whole, None), Bit::Lid(p, e, around) => skin(p, whole, Some(lid(p, e, around))), Bit::Paint(p, c, e) => paint(p, whole, *c, *e), Bit::Discs(a, at) => discs(a, *at, s.cam.eye, whole) }).collect();
        let first = out.v.len();
        for d in &done { out.add(d); }
        // Under a low sun a small hop throws the shadow meters away, and it flickers. So it stays closer than it should.
        let foot = out.v[first..].chunks_exact(VERT).map(|v| v[1]).fold(f32::MAX, f32::min);
        let down = if jumps { 0.8 * (foot - stage.height(root[0], root[2]) as f32).max(0.0) } else { 0.0 };
        out.shade.extend(out.v[first..].chunks_exact(VERT).flat_map(|v| [v[0], v[1] - down, v[2]]));
        casts.push(Cast { z, body: from..out.i.len() as u32, hull: hull..out.hull.len() as u32 });
    };
    // Curves are drawn as finely as they are seen
    let fine = |p: V3, size: f64| if size * s.cam.s / s.cam.depth(p).max(0.3) > 0.42 { 3 } else { 2 };
    for (i, a) in s.actors.iter().enumerate() {
        let faces = |at: usize| a.eyes.iter().any(|e| e.patches.contains(&at)) || a.mouths.iter().any(|m| m.patches.contains(&at));
        let mut bits: Vec<Bit> = a.patches.iter().enumerate().map(|(at, p)| {
            // Faces are painted in the colors that were mixed for them. Only lids are skin.
            if let Some(e) = a.eyes.iter().find(|e| e.patches.contains(&at)) {
                let slot = at - e.patches.start;
                return match eyes::mats(e.kind)[slot].0 { Role::Lid => Bit::Lid(p, e, around(a, e, &faces)), role => Bit::Paint(p, pal.face(e.colors[slot], role), (role == Role::Field).then_some(e)) };
            }
            match a.mouths.iter().find(|m| m.patches.contains(&at)) { Some(m) => { let slot = at - m.patches.start; Bit::Paint(p, pal.face(m.colors[slot], eyes::MOUTH_MATS[slot].0), None) } None => Bit::Skin(p) }
        }).collect();
        for (at, p) in a.patches.iter().enumerate() { if matches!(p.piece, Piece::Arm(_)) { bits.push(Bit::Discs(a, at)); } }
        for h in s.props.iter().filter(|h| h.owner == Some(i) && h.mode != PropMode::Air) { bits.extend(h.patches.iter().map(|p| Bit::Skin(p))); }
        add(s.cam.depth(a.root), fine(a.middle, 1.25 * a.scale), a.root, 1.25 * a.scale, true, bits);
    }
    for h in s.props.iter().filter(|h| h.owner.is_none() || h.mode == PropMode::Air) {
        add(s.cam.depth(h.p), fine(h.p, 0.7 * h.scale), mad(h.p, [0.0, 1.0, 0.0], -0.4 * h.scale), 0.8 * h.scale, false, h.patches.iter().map(|p| Bit::Skin(p)).collect());
    }
    casts
}

/// Points of a patch in between, and how many there are to a row and in a column
fn fill(out: &mut Solid, nu: usize, nv: usize) {
    out.i.reserve((nu - 1) * (nv - 1) * 6);
    for j in 0..nv - 1 { for i in 0..nu - 1 { let (a, c) = ((j * nu + i) as u32, ((j + 1) * nu + i) as u32); out.i.extend([a, a + 1, c + 1, a, c + 1, c]); } }
}

/// One area of a face in one color. An eye that stands out like a ball has a crescent of shade on the side away from the light.
/// It belongs to the eye and not to the head, so both eyes have the same.
fn paint(raw: &Patch, w: Whole, color: V3, eye: Option<&EyeState>) -> Solid {
    let mut out = Solid::default();
    let (nu, nv) = (raw.nu, raw.nv);
    // What can't be seen has all its points in one place
    if nu < 2 || nv < 2 || raw.p.len() < nu * nv || len(sub(raw.p[nv / 2 * nu], raw.p[nv / 2 * nu + nu / 2])) < 1e-7 { return out; }
    let p = refine(&raw.p, nu, nv, w.k, false);
    let code = Mesh::code(raw.mat, raw.tint);
    let shade: Option<Box<dyn Fn(V3) -> f64>> = eye.filter(|e| e.bulge > 0.0).map(|e| {
        let on = |p: V3| { let d = sub(p, e.c); [dot(d, e.x), dot(d, e.y)] };
        let (lo, hi) = raw.p.iter().map(|p| on(*p)).fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, b), q| ([a[0].min(q[0]), a[1].min(q[1])], [b[0].max(q[0]), b[1].max(q[1])]));
        let (mid, half) = ([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0], [((hi[0] - lo[0]) / 2.0).max(1e-6), ((hi[1] - lo[1]) / 2.0).max(1e-6)]);
        let key = { let k = [dot(e.key, e.x), dot(e.key, e.y)]; let l = k[0].hypot(k[1]).max(1e-6); [0.26 * k[0] / l, 0.26 * k[1] / l] };
        Box::new(move |p: V3| { let q = on(p); 0.5 + ((q[0] - mid[0]) / half[0] - key[0]).hypot((q[1] - mid[1]) / half[1] - key[1]) - 1.03 }) as Box<dyn Fn(V3) -> f64>
    });
    out.v.reserve(p.len() * VERT);
    for q in &p {
        out.v.extend([q[0], q[1], q[2], color[0], color[1], color[2]].map(|x| x as f32));
        out.v.extend(w.rest(*q, 4.0 + shade.as_ref().map_or(0.0, |s| clamp01(s(*q))), code));
    }
    fill(&mut out, (nu - 1) * w.k + 1, (nv - 1) * w.k + 1);
    out
}

fn skin(raw: &Patch, w: Whole, lid: Option<Vec<V3>>) -> Solid {
    let (nu, nv, k) = (raw.nu, raw.nv, w.k);
    let mut out = Solid::default();
    if nu < 2 || nv < 2 || raw.p.len() < nu * nv { return out; }
    let mut own: Option<(Vec<V3>, Vec<V3>)> = None;
    let limb = matches!(raw.piece, Piece::Arm(_));
    if let (true, Some((spine, _))) = (limb, &raw.spine) { own = Some(flow(raw, spine)); }
    if raw.mat == Mat::Spot && raw.piece == Piece::Spot {
        // Spots start at a pole that has no normal of its own
        let mean = norm(raw.n[nu * (nv - 1)..].iter().fold([0.0; 3], |q, n| add(q, *n)));
        own = Some((raw.p.clone(), raw.n.iter().enumerate().map(|(i, n)| if i < nu { mean } else { *n }).collect()));
    }
    let folded = lid.is_some();
    if let Some(n) = lid { own = Some((raw.p.clone(), n)); }
    let (p, n) = own.as_ref().map_or((&raw.p, &raw.n), |o| (&o.0, &o.1));
    let mid = nv / 2 * nu;
    let wrap = len(sub(p[mid], p[mid + nu - 1])) < 1e-4;
    let (p, n) = (refine(p, nu, nv, k, wrap), refine(n, nu, nv, k, wrap));
    let (nu, nv) = ((nu - 1) * k + 1, (nv - 1) * k + 1);
    let code = Mesh::code(raw.mat, raw.tint);
    out.v.reserve(nu * nv * VERT);
    for (i, (p, n)) in p.iter().zip(&n).enumerate() {
        let tuck = if folded { 3.0 } else if limb { 0.001 + (i / nu) as f64 / (nv - 1) as f64 } else if raw.mat == Mat::Light { 10.0 + raw.glow } else if raw.piece == Piece::Rim { -1.0 - (i / nu) as f64 / (nv - 1) as f64 } else { 0.0 };
        let n = norm(*n);
        out.v.extend([p[0], p[1], p[2], n[0], n[1], n[2]].map(|x| x as f32));
        out.v.extend(w.rest(*p, tuck, code));
    }
    fill(&mut out, nu, nv);
    let edged = BUILT.contains(&raw.mat) || raw.mat == Mat::Skin && matches!(raw.piece, Piece::Head | Piece::Arm(_) | Piece::Made(_) | Piece::Eye(_));
    if edged { out.hull = out.i.clone(); }
    out
}

/// The skin an eye sits on: on a head its front, on a stalk the ball at its end
fn around(a: &Actor, e: &EyeState, face: &dyn Fn(usize) -> bool) -> Vec<(V3, V3)> {
    a.patches.iter().enumerate().filter(|(at, p)| !face(*at) && matches!(p.piece, Piece::Eye(_)) == e.stalk && !matches!(p.piece, Piece::Arm(_)))
        .flat_map(|(_, p)| p.p.iter().zip(&p.n)).filter(|(p, n)| len(sub(**p, e.c)) < 2.6 * e.r && dot(**n, sub(e.view, **p)) > 0.0).map(|(p, n)| (*p, *n)).collect()
}

/// Which way a lid faces for the light. It takes the light of the skin that would be seen in its place, folds that stand out too, or every
/// blink would cut steps of its own into the face. What shows a fold is the line that is drawn along it.
fn lid(raw: &Patch, e: &EyeState, around: &[(V3, V3)]) -> Vec<V3> {
    raw.p.iter().map(|p| {
        let look = norm(sub(*p, e.view));
        let far = |p: V3, q: V3| { let d = sub(p, q); (dot(d, d) - dot(d, look).powi(2)) / (0.3 * e.r).powi(2) };
        let next = around.iter().map(|(q, _)| far(*p, *q)).fold(f64::MAX, f64::min);
        let n = around.iter().fold([0.0; 3], |sum, (q, n)| mad(sum, *n, (next - far(*p, *q)).exp()));
        if around.is_empty() { e.out } else { norm(n) }
    }).collect()
}

/// Suckers of one arm. Seen from the side they would only be slivers, so they shrink away first.
fn discs(a: &Actor, at: usize, eye: V3, w: Whole) -> Solid {
    let mut out = Solid::default();
    let tube = &a.patches[at];
    let (p, _) = tube.spine.as_ref().map_or((vec![], vec![]), |(s, _)| flow(tube, s));
    if p.is_empty() { return out; }
    let nu = tube.nu;
    let mid = |v: &[V3], j: usize| mul(v[j * nu..j * nu + nu - 1].iter().fold([0.0; 3], |q, p| add(q, *p)), 1.0 / (nu - 1) as f64);
    let own = || a.discs.iter().filter(|d| d.piece == tube.piece);
    // They start at the sixth ring, and there is one on every ring, or on every other one
    let step = (tube.nv - 1).saturating_sub(6).div_ceil(own().count().max(1));
    for (i, d) in own().enumerate() {
        let j = (i * step + 6).min(tube.nv - 1);
        let c = add(mid(&p, j), sub(d.p, mid(&tube.p, j)));
        let r = d.r * smooth(0.12, 0.45, dot(d.n, norm(sub(eye, c))));
        if r <= 1e-5 { continue; }
        let x = norm(cross(d.n, [0.3, 1.0, 0.2]));
        let y = cross(x, d.n);
        let first = (out.v.len() / VERT) as u32;
        const N: u32 = 14;
        for k in 0..=N {
            let (s, q) = ((k as f64 - 1.0) / N as f64 * TAU).sin_cos();
            let p = if k == 0 { c } else { add(c, add(mul(x, q * r), mul(y, s * r))) };
            out.v.extend([p[0], p[1], p[2], d.n[0], d.n[1], d.n[2]].map(|x| x as f32));
            out.v.extend(w.rest(p, 0.0, Mesh::code(d.mat, d.tint)));
        }
        for k in 0..N { out.i.extend([first, first + 1 + k, first + 1 + (k + 1) % N]); }
    }
    out
}

/// An arm as one flowing line: irons out the elbow where the foot lands, and ends in a point
fn flow(tube: &Patch, spine: &[V3]) -> (Vec<V3>, Vec<V3>) {
    const K: [f64; 7] = [0.05, 0.12, 0.2, 0.26, 0.2, 0.12, 0.05];
    let (nu, nv) = (tube.nu, tube.nv);
    let run = |a: &[V3]| -> Vec<V3> { (0..a.len()).map(|i| {
        let (j, c) = (i / nu, i % nu);
        if j < 3 { return a[i]; }
        (0..7).fold([0.0; 3], |q, k| mad(q, a[(j as i64 + k as i64 - 3).clamp(0, nv as i64 - 1) as usize * nu + c], K[k]))
    }).collect() };
    let (mut p, n) = (run(&run(&tube.p)), run(&tube.n));
    let end = mad(spine[nv - 1], sub(spine[nv - 1], spine[nv - 2]), 0.7);
    for q in &mut p[(nv - 1) * nu..] { *q = end; }
    (p, n)
}

/// Curved forms stay curved in close-up: `k` steps along a smooth curve between each two points
fn refine(a: &[V3], nu: usize, nv: usize, k: usize, wrap: bool) -> Vec<V3> {
    let w: Vec<[f64; 4]> = (0..k).map(|i| { let t = i as f64 / k as f64; let (a, b) = (t * t, t * t * t); [-0.5 * t + a - 0.5 * b, 1.0 - 2.5 * a + 1.5 * b, 0.5 * t + 2.0 * a - 1.5 * b, -0.5 * a + 0.5 * b] }).collect();
    let blend = |q: [&V3; 4], w: &[f64; 4]| -> V3 { std::array::from_fn(|c| q[0][c] * w[0] + q[1][c] * w[1] + q[2][c] * w[2] + q[3][c] * w[3]) };
    let u = (nu - 1) * k + 1;
    // First along each row, then from row to row
    let mut wide = Vec::with_capacity(u * nv);
    for row in a.chunks_exact(nu).take(nv) {
        for i in 0..nu - 1 {
            let q = if wrap { [&row[(i + nu - 2) % (nu - 1)], &row[i], &row[i + 1], &row[(i + 2) % (nu - 1)]] } else { [&row[i.saturating_sub(1)], &row[i], &row[i + 1], &row[(i + 2).min(nu - 1)]] };
            wide.extend(w.iter().map(|w| blend(q, w)));
        }
        wide.push(row[nu - 1]);
    }
    let line = |j: usize| &wide[j * u..(j + 1) * u];
    let mut out = Vec::with_capacity(u * ((nv - 1) * k + 1));
    for j in 0..nv - 1 {
        let (a, b, c, d) = (line(j.saturating_sub(1)), line(j), line(j + 1), line((j + 2).min(nv - 1)));
        for w in &w { out.extend((0..u).map(|i| blend([&a[i], &b[i], &c[i], &d[i]], w))); }
    }
    out.extend_from_slice(line(nv - 1));
    out
}
