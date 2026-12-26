//! Creatures and props. Each goes down in one go: first its whole shape, then broad strokes, then small ones along the form, then the face.
use crate::stroke::*;
use g_core::{eyes::MouthState, *};
use rayon::prelude::*;
use std::ops::Range;

/// A stroke that belongs to a spot on a patch and stays there while the patch bends
struct Touch { patch: u32, u: f64, v: f64, e: f64, f: f64, long: f64, wide: f64, across: bool, /** near the end of a limb: a brush with a round end */ tip: bool, tone: f64, layer: u8 }
/// A stroke on an eye or a mouth. It covers a share of its area, however wide that is open right now: middle and size, in parts of the whole.
struct Dab { patch: u32, u: f64, v: f64, du: f64, dv: f64, seed: f64 }
/// How to paint one creature or prop. `area` is the size its lids had, and `sheet` says which patches are thin and have two sides.
#[derive(Default)]
struct Coat { touches: Vec<Touch>, face: Vec<Dab>, area: Vec<Option<f64>>, sheet: Vec<bool> }
pub struct Bodies { actors: Vec<Coat>, props: Vec<Coat> }

pub fn plan(stage: &dyn Stage, shot: usize) -> Bodies {
    // The opening of the shot decides, so a moment looks the same however one gets there
    let state = stage.at(stage.film().shots.get(shot).map_or(0.0, |s| s.start));
    let (seed, broad) = (stage.film().seed as i64, crate::ground::open(stage));
    // Pixels per meter in a picture 1080 pixels high, seen from the nearest camera
    let px = |p: V3| stage.cams(shot).iter().map(|c| c.s * 540.0 / len(sub(p, c.eye)).max(0.5)).fold(1.0, f64::max);
    let all = |patches: &[Patch], eyes: &[EyeState], mouths: &[MouthState], px: f64, seed: i64| {
        let mut out = Coat { face: face(patches, eyes, mouths, px, seed), ..Default::default() };
        // What covers an eye may have no size yet, so it gets as many strokes as it needs at its largest
        let most: Vec<(usize, Patch)> = eyes.iter().flat_map(|e| {
            let acts = [e.clone(), EyeState { lid: 1.0, sleep: 0.0, ..e.clone() }, EyeState { lid: 1.0, sleep: 1.0, ..e.clone() }, EyeState { lid: 0.0, startle: 0.0, smile: 1.7, ..e.clone() }].map(|e| g_core::eyes::patches(&e));
            e.patches.clone().enumerate().filter_map(move |(k, at)| Some((at, acts.iter().map(|a| &a[k]).filter(|p| lid(p)).max_by(|a, b| area(a).total_cmp(&area(b)))?.clone())))
        }).collect();
        for (k, p) in patches.iter().enumerate() {
            let p = most.iter().find(|(at, _)| *at == k).map_or(p, |(_, p)| p);
            cover(p, k as u32, px, broad, seed + k as i64 * 37, &mut out.touches);
            out.area.push(lid(p).then(|| area(p)));
            let sum = p.n.iter().fold([0.0; 3], |a, n| add(a, *n));
            out.sheet.push(matches!(p.mat, Mat::Felt | Mat::Cloth) && len(sum) > 0.75 * p.n.len() as f64);
        }
        out.touches.sort_by_key(|t| t.layer);
        out
    };
    Bodies {
        actors: state.actors.iter().enumerate().map(|(i, a)| all(&a.patches, &a.eyes, &a.mouths, px(a.middle), seed + 7700 + i as i64 * 9176)).collect(),
        props: state.props.iter().enumerate().map(|(i, h)| all(&h.patches, &[], &[], px(h.p), seed + 4400 + i as i64 * 9176)).collect(),
    }
}

fn lid(p: &Patch) -> bool { p.mat == Mat::Skin && matches!(p.piece, Piece::Eye(_)) }
fn area(p: &Patch) -> f64 {
    let at = |i: usize, j: usize| p.p[j * p.nu + i];
    (0..p.nv.saturating_sub(1)).flat_map(|j| (0..p.nu.saturating_sub(1)).map(move |i| (i, j))).map(|(i, j)| 0.5 * len(cross(sub(at(i + 1, j + 1), at(i, j)), sub(at(i, j + 1), at(i + 1, j))))).sum()
}

/// Is this patch something that is drawn on a face?
fn feature(p: &Patch) -> bool { matches!(p.piece, Piece::Eye(_) | Piece::Mouth) && matches!(p.mat, Mat::Eye | Mat::Pupil | Mat::Glint | Mat::Light) }
/// The strokes that fill the areas of a face. Small eyes are one touch of a small brush, and in large ones we see how they were filled.
/// Lines have none: they are drawn in one go, in the shader.
fn face(patches: &[Patch], eyes: &[EyeState], mouths: &[MouthState], px: f64, seed: i64) -> Vec<Dab> {
    let mut out = Vec::new();
    let all = eyes.iter().map(|e| (&e.patches, e.r)).chain(mouths.iter().map(|m| (&m.patches, m.r)));
    for (at, r) in all { for k in at.clone() {
        let Some(p) = patches.get(k).filter(|p| feature(p)) else { continue };
        let mut rng = Rng::new(seed + 977 + k as i64 * 53);
        let large = 2.0 * r * px; // in pixels
        let (rows, du) = match p.mat {
            Mat::Eye => (clamp(large / 22.0, 2.0, 6.0), 0.62),
            Mat::Pupil => (clamp(large / 40.0, 1.0, 4.0), 0.75),
            _ => (1.0, 0.9),
        };
        let (rows, columns) = (rows as usize, if du < 0.7 { 3 } else if du < 0.8 { 2 } else { 1 });
        let mut order: Vec<(f64, usize, usize)> = (0..rows).flat_map(|j| (0..columns).map(move |i| (j, i))).map(|(j, i)| (rng.next(), j, i)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, j, i) in order {
            let jitter = |r: f64| (r - 0.5) * 0.5;
            let (u, v) = ((i as f64 + 0.5 + jitter(rng.next())) / columns as f64, (j as f64 + 0.5 + jitter(rng.next())) / rows as f64);
            out.push(Dab { patch: k as u32, u, v, du: du * (0.8 + 0.5 * rng.next()), dv: 1.5 / rows as f64, seed: rng.next() });
        }
    } }
    out
}
/// Bent strokes across an eye or a mouth, as it is open now
fn features(patches: &[Patch], coat: &Coat, cam: &Cam, group: u32) -> Vec<Stroke> {
    coat.face.iter().filter_map(|d| {
        let p = patches.get(d.patch as usize).filter(|p| feature(p))?;
        let at = |u: f64, v: f64| p.sample(u, v);
        let (u0, u1, v0, v1) = (clamp01(d.u - d.du / 2.0), clamp01(d.u + d.du / 2.0), clamp01(d.v - d.dv / 2.0), clamp01(d.v + d.dv / 2.0));
        let (a, m, b) = (at(u0, d.v).p, at((u0 + u1) / 2.0, d.v), at(u1, d.v).p);
        let (low, high) = (at(d.u, v0).p, at(d.u, v1).p);
        let (along, wide) = (sub(b, a), len(sub(high, low)));
        let long = len(along);
        if long < 1e-5 || wide < 1e-5 || dot(m.n, norm(sub(cam.eye, m.p))) < 0.0 { return None; }
        // How far its middle lies off the straight line between its ends, for somebody who looks at it
        let (dir, level) = (mul(along, 1.0 / long), mul(add(a, b), 0.5));
        let sag = dot(sub(m.p, level), norm(cross(mul(cam.f, -1.0), dir))) / long;
        let mut s = Stroke::new(mix3(m.p, level, 0.5), Mesh::code(p.mat, p.tint) + clamp(sag, -0.45, 0.45) as f32, dir, long * 1.12, m.n, wide, d.seed);
        if p.mat == Mat::Light { s = s.tone(p.glow); }
        if matches!(p.mat, Mat::Glint | Mat::Light) || wide > 0.6 * long { s = s.with(FILBERT, d.seed); }
        let show = smooth(3.0, 7.0, wide * cam.s * 540.0 / cam.depth(m.p).max(0.2));
        (show > 0.02).then(|| s.alpha(show).of(mark(group, 0)))
    }).collect()
}

/// Decide how one patch is painted. Over grass everything is small, so bodies are too. On open ground they take a broad brush, and then
/// each stroke is one plane of the form.
fn cover(p: &Patch, patch: u32, px: f64, broad: bool, seed: i64, out: &mut Vec<Touch>) {
    let lid = lid(p);
    if !matches!(p.mat, Mat::Skin | Mat::Felt | Mat::Plain | Mat::Wood | Mat::Metal | Mat::Cloth | Mat::Stone) || p.nu < 2 || p.nv < 2 { return; }
    let at = |i: usize, j: usize| p.p[j * p.nu + i];
    // Area of each band between two rows, how thick the patch is there, and how long it runs
    let (mut sum, mut run) = (0.0, 0.0);
    let mut thick = Vec::with_capacity(p.nv);
    let bands: Vec<f64> = (0..p.nv - 1).map(|j| {
        let (mut girth, mut middle) = (0.0, [[0.0; 3]; 2]);
        for i in 0..p.nu - 1 {
            girth += len(sub(at(i + 1, j), at(i, j)));
            sum += 0.5 * len(cross(sub(at(i + 1, j + 1), at(i, j)), sub(at(i, j + 1), at(i + 1, j))));
            for (k, m) in middle.iter_mut().enumerate() { *m = add(*m, mul(at(i, j + k), 1.0 / (p.nu - 1) as f64)); }
        }
        run += len(sub(middle[1], middle[0]));
        thick.push(girth / TAU);
        sum
    }).collect();
    if sum < 1e-7 { return; }
    let fat = thick.iter().copied().fold(1e-6, f64::max);
    let limb = p.spine.is_some() && p.mat != Mat::Felt && run > 3.2 * fat;
    let a = sum.sqrt();
    // Length and width of a stroke, how many times over they cover the patch, and when they go down
    let felt = p.mat == Mat::Felt;
    // Plates, wheels and balls are painted around, not from the middle out
    let turned = p.mat as u8 >= Mat::Plain as u8 && p.spine.is_none() && len(sub(at(0, 0), at(p.nu / 2, 0))) < 1e-6;
    let rounds: &[(f64, f64, f64, u8)] = &if lid { vec![(0.3 * a, 0.1 * a, 1.7, 4)] }
        else if broad && limb { vec![((0.26 * a).min(1.8 * fat), (0.14 * a).min(0.95 * fat), 1.4, 0), ((0.18 * a).min(1.3 * fat), (0.08 * a).min(0.5 * fat), 1.1, 3)] }
        else if broad { vec![(0.21 * a, 0.095 * a, 2.4, if felt { 5 } else { 1 }), (0.15 * a, 0.055 * a, 1.5, if felt { 6 } else { 2 })] }
        else if limb { vec![((0.217 * a).min(1.3 * fat), (0.1 * a).min(0.6 * fat), 1.2, 0), ((0.17 * a).min(1.1 * fat), (0.05 * a).min(0.33 * fat), 1.5, 3)] }
        else { vec![(0.158 * a, 0.055 * a, 2.6, if felt { 5 } else { 1 }), (0.092 * a, 0.026 * a, 2.0, if felt { 6 } else { 2 })] };
    let mut r = Rng::new(seed);
    for &(long, wide, times, layer) in rounds {
        // Far away a painter takes fewer, bolder strokes
        let small = if matches!(layer, 0 | 1 | 5) { 4.6 } else { 2.3 } * if broad { 2.2 } else { 1.0 };
        let grow = clamp(small / (wide * px), 1.0, 2.6);
        let (long, wide) = (long * grow.sqrt(), wide * grow);
        let n = (times * sum / (long * wide * 0.7 * if limb { 0.72 } else { 1.0 })).clamp(6.0, 2600.0) as usize;
        for _ in 0..n {
            let want = r.next() * sum;
            let j = bands.partition_point(|b| *b < want).min(bands.len() - 1);
            let v = (j as f64 + r.next()) / (p.nv - 1) as f64;
            let (u, e, f) = (r.next(), r.next(), r.next());
            let taper = if limb { 0.22 + 0.78 * thick[j] / fat } else { 1.0 };
            let (long, wide) = (long * (0.7 + 0.6 * f) * mix(0.4, 1.0, taper), wide * (0.75 + 0.5 * e) * taper);
            // The last strokes end where the limb ends
            let end = if limb { 1.0 - 0.4 * long / run } else { 1.0 };
            out.push(Touch {
                patch, u, v: v.min(end), e, f, long, wide, across: lid || felt || turned, tip: limb && v > 0.8,
                tone: (e - 0.5) * 0.12 + if layer == 3 { 0.03 } else if layer == 6 { 0.02 } else { 0.0 }, layer,
            });
        }
    }
}

/// `first` is how many pieces of this group came before these
fn paint(patches: &[Patch], coat: &Coat, cam: &Cam, group: u32, first: usize) -> Vec<Stroke> {
    // A lid folds up to almost nothing when the eye opens, and its strokes shrink with it
    let size: Vec<f64> = patches.iter().zip(&coat.area).map(|(p, a)| a.map_or(1.0, |a| (area(p) / a.max(1e-9)).sqrt().clamp(0.1, 2.0))).collect();
    let done: Vec<Option<Stroke>> = coat.touches.par_iter().with_min_len(256).map(|t| {
        let p = patches.get(t.patch as usize)?;
        let mut q = p.sample(t.u, t.v);
        let seen = dot(q.n, norm(sub(cam.eye, q.p)));
        let size = *size.get(t.patch as usize)?;
        if seen < 0.0 && coat.sheet[t.patch as usize] { q.n = mul(q.n, -1.0); }
        else if seen < -0.15 { return None; }
        let (s, c) = ((t.e - 0.5) * 0.7).sin_cos();
        let (a, b) = if t.across { (q.across, q.dir) } else { (q.dir, q.across) };
        let stroke = Stroke::new(q.p, Mesh::code(p.mat, p.tint), norm(add(mul(a, c), mul(b, s))), t.long * size, q.n, t.wide * size, t.f).tone(t.tone);
        Some(if t.tip { stroke.with(FILBERT, t.e) } else { stroke }.of(mark(group, first + t.patch as usize + 1)))
    }).collect();
    done.into_iter().flatten().collect()
}

const BINS: usize = 64;
/// One body with whatever it wears
pub struct Group {
    pub id: u32,
    /// Its place among grass, leaves and trunks
    pub depth: f64,
    near: f64, far: f64,
    /// Left, right, bottom and top on the screen, -1 to 1
    pub area: [f64; 4],
    /// Where it meets the ground, seen from the camera, from its left to its right
    fronts: Vec<f64>,
    /// Its middle on the screen and pixels per meter there. Rough edges are measured from here, so they travel with it.
    pub anchor: [f64; 2], pub px: f64,
    pub strokes: Range<u32>,
    /// What goes over its eyes and mouth, last of all
    pub face: Range<u32>,
}
impl Group {
    /// How far away the front of this body is where `p` stands, if `p` stands next to it
    pub fn front(&self, sight: &Sight, p: V3, z: f64) -> Option<f64> {
        if z < self.near - 0.8 || z > self.far + 0.8 { return None; }
        let x = (sight.x(p) - self.area[0]) / (self.area[1] - self.area[0]);
        if !(0.0..1.0).contains(&x) { return None; }
        Some(self.fronts[((x * BINS as f64) as usize).min(BINS - 1)])
    }
}

/// Group everyone with their props, farthest first. Fills `solid` with triangles that say who is where: position and group number.
pub fn gather(stage: &dyn Stage, state: &State, solid: &mut Vec<[f32; 4]>) -> Vec<Group> {
    let props = |of: Option<usize>| state.props.iter().filter(move |h| h.owner.filter(|o| *o < state.actors.len()) == of);
    let mut all: Vec<(u32, V3, Vec<&Patch>, &[Disc])> = state.actors.iter().enumerate().map(|(i, a)| (i as u32 + 1, a.middle, a.patches.iter().chain(props(Some(i)).flat_map(|h| &h.patches)).collect(), &a.discs[..])).collect();
    for (i, h) in state.props.iter().enumerate() { if h.owner.is_none_or(|o| o >= state.actors.len()) { all.push(((state.actors.len() + i) as u32 + 1, h.p, h.patches.iter().collect(), &[])); } }
    let cam = &state.cam;
    let mut groups = Vec::new();
    for (id, middle, patches, discs) in all {
        let seen: Vec<(V3, V3)> = patches.iter().flat_map(|p| &p.p).map(|p| (*p, cam.project(*p))).collect();
        let mut g = Group { id, depth: cam.depth(middle), near: f64::MAX, far: 0.0, area: [f64::MAX, f64::MIN, f64::MAX, f64::MIN], fronts: vec![f64::MAX; BINS], anchor: [0.0; 2], px: 1.0, strokes: 0..0, face: 0..0 };
        for (_, q) in &seen {
            if q[2] < 0.15 { continue; }
            (g.near, g.far) = (g.near.min(q[2]), g.far.max(q[2]));
            g.area = [g.area[0].min(q[0]), g.area[1].max(q[0]), g.area[2].min(q[1]), g.area[3].max(q[1])];
        }
        let a = g.area;
        if g.near > g.far || a[0] > 1.1 || a[1] < -1.1 || a[2] > 1.1 || a[3] < -1.1 { continue; }
        for (p, q) in &seen {
            if q[2] < 0.15 || p[1] - stage.height(p[0], p[2]) > 0.3 { continue; }
            let b = ((q[0] - a[0]) / (a[1] - a[0]).max(1e-9) * BINS as f64) as usize;
            for b in b.saturating_sub(1)..=(b + 1).min(BINS - 1) { g.fronts[b.min(BINS - 1)] = g.fronts[b.min(BINS - 1)].min(q[2]); }
        }
        for f in &mut g.fronts { if *f == f64::MAX { *f = g.depth; } }
        let c = cam.project(middle);
        (g.anchor, g.px) = ([c[0], c[1]], cam.s / c[2].max(0.2));
        let v = |p: V3, w: u32| [p[0] as f32, p[1] as f32, p[2] as f32, w as f32];
        for (n, p) in patches.iter().enumerate() {
            let w = mark(id, if matches!(p.mat, Mat::Skin | Mat::Felt | Mat::Plain | Mat::Wood | Mat::Metal | Mat::Cloth | Mat::Stone) { n + 1 } else { 0 });
            for j in 0..p.nv - 1 { for i in 0..p.nu - 1 {
                let (a, c) = (j * p.nu + i, (j + 1) * p.nu + i);
                solid.extend([a, a + 1, c + 1, a, c + 1, c].map(|k| v(p.p[k], w)));
            } }
        }
        for d in discs {
            let a = norm(cross(d.n, [0.3, 1.0, 0.2]));
            let b = cross(a, d.n);
            let rim = |i: usize| { let t = i as f64 / 6.0 * TAU; add(d.p, add(mul(a, t.cos() * d.r), mul(b, t.sin() * d.r))) };
            for i in 0..6 { solid.extend([v(d.p, id), v(rim(i), id), v(rim(i + 1), id)]); }
        }
        groups.push(g);
    }
    groups.sort_by(|a, b| b.depth.total_cmp(&a.depth).then(a.id.cmp(&b.id)));
    groups
}

/// Add each group's strokes to the end of `out`: the body first, then its props
pub fn lay(plan: &Bodies, state: &State, groups: &mut [Group], out: &mut Vec<Stroke>) {
    let n = state.actors.len();
    for g in groups {
        let first = out.len() as u32;
        let who = g.id as usize - 1;
        let mut before = 0;
        if let (Some(a), Some(t)) = (state.actors.get(who), plan.actors.get(who)) { out.extend(paint(&a.patches, t, &state.cam, g.id, 0)); before = a.patches.len(); }
        for (i, h) in state.props.iter().enumerate() {
            let mine = match h.owner { Some(o) if o < n => o == who, _ => n + i == who };
            if let (true, Some(t)) = (mine, plan.props.get(i)) { out.extend(paint(&h.patches, t, &state.cam, g.id, before)); before += h.patches.len(); }
        }
        g.strokes = first..out.len() as u32;
        if let (Some(a), Some(t)) = (state.actors.get(who), plan.actors.get(who)) { out.extend(features(&a.patches, t, &state.cam, g.id)); }
        g.face = g.strokes.end..out.len() as u32;
    }
}
