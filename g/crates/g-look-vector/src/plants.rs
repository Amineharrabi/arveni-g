//! Grass and flowers. They are planted once per shot, where its cameras look, and drawn far to near.
//! The card draws the blades. All it needs to know is where each one stands and how far it bends.
use arveni::model::{Amount, Cover, Frame};
use g_core::*;
use rayon::prelude::*;

struct Blade { x: f64, h: f64, lean: f64, wide: f64 }
struct Flower { hue: f64, turn: f64 }
pub struct Plant { p: V3, h: f64, tip: f64, blades: Vec<Blade>, flower: Option<Flower> }

/// The slopes catch the light from here at every time of day. The shader of the hill knows the same direction.
pub const LIGHT: V3 = [-0.8003, 0.5002, 0.3301];
/// The ground's normal over a few steps, so that bands of light are long and simple
pub fn broad(stage: &dyn Stage, x: f64, z: f64) -> V3 {
    const E: f64 = 1.7;
    norm([stage.height(x - E, z) - stage.height(x + E, z), 2.0 * E, stage.height(x, z - E) - stage.height(x, z + E)])
}

/// Foot 3, offset, height, half width, bend, tone
pub const BLADE: usize = 8;
/// Middle 3, foot 3, size, turn, hue
pub const FLOWER: usize = 9;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort { Blades, Flowers }
/// Instances for this frame, and in which order to draw them
#[derive(Default)]
pub struct Bed { pub blades: Vec<f32>, pub flowers: Vec<f32>, pub runs: Vec<Vec<(Sort, u32, u32)>> }

pub fn plant(stage: &dyn Stage, shot: usize) -> Vec<Plant> {
    if stage.film().place.page.is_some() || stage.cover() != Cover::Grass || stage.plain().is_some() { return vec![]; }
    let cams = stage.cams(shot);
    let Some(mid) = cams.get(cams.len() / 2) else { return vec![] };
    let place = &stage.film().place;
    let wide = stage.film().shots.get(shot).is_some_and(|s| s.camera.frame == Frame::Wide);
    let tall = if place.long_grass { 1.0 } else { 0.55 };
    let many = match place.flowers { Amount::None => 0.0, Amount::Few => 0.5, Amount::Some => 1.0, Amount::Many => 1.7 };
    // Where grass grows, three random numbers, and how high it stands within its clump
    let mut spots: Vec<([f64; 5], f64, bool)> = Vec::new();
    if wide {
        // From afar single tufts look like a pattern. So grass gathers in a few drifts, mostly along the edges of light
        // on the ground, where it helps the drawing. The ground between them stays clean.
        let mut set: Vec<[f64; 2]> = Vec::new();
        for [x, z, a, b, c] in stage.scatter(shot, 320, 71 + shot as i64 * 19, 7.0, 32.0) {
            let mut r = Rng::new((a * 1e6) as i64);
            let q = mid.project([x, stage.height(x, z), z]);
            if q[2] < 3.0 { continue; }
            let s = [q[0] * mid.aspect, q[1]];
            let edge = |at: f64| (-((dot(broad(stage, x, z), LIGHT) - at) / 0.025).powi(2)).exp();
            let corner = smooth(0.5, 1.0, q[0].abs()) * smooth(-0.3, -0.8, q[1]);
            if a > 0.2 + 0.7 * edge(0.43).max(edge(0.545)) + 0.5 * corner || set.iter().any(|o| ((o[0] - s[0]) / 1.5).hypot((o[1] - s[1]) / 0.6) < 0.15) || set.len() >= 36 { continue; }
            set.push(s);
            let (long, n) = ((0.45 + 1.6 * b * b) * (0.55 + 0.035 * q[2]), 7 + (18.0 * b * b + 7.0 * c) as usize);
            let f = norm([mid.f[0], 0.0, mid.f[2]]);
            for _ in 0..n {
                // Dense in the middle, a few strays at the ends
                let (u, v) = ((r.next() + r.next() + r.next()) / 1.5 - 1.0, r.next() - 0.5);
                let q = add([x, 0.0, z], add(mul(mid.r, u * long), mul(f, v * long * 0.7)));
                spots.push(([q[0], q[2], r.next(), r.next(), r.next()], 1.4 * (1.0 - 0.62 * u.abs().powf(1.3)), true));
            }
        }
    } else {
        let n = if stage.film().shots.get(shot).is_some_and(|s| s.camera.frame == Frame::Close) { 560 } else { 1250 };
        spots.extend(stage.scatter(shot, n, 71 + shot as i64 * 19, 2.6, 24.0).into_iter().map(|s| (s, 1.0, false)));
    }
    // Trees stand in grass, not on a cut
    for (k, t) in stage.trees().iter().enumerate() {
        for i in 0..16 {
            let mut r = Rng::new(i + 7000 + 100 * k as i64);
            let (s, c) = ((i as f64 + r.next()) / 16.0 * TAU).sin_cos();
            let d = t.trunk_r * (1.5 + 1.4 * r.next()) + 0.12;
            spots.push(([t.base[0] + c * d, t.base[2] + s * d, r.next(), r.next(), 0.2 + r.next()], 0.7 + 0.4 * r.next(), true));
        }
    }
    // A row along the skyline, so the hill never ends in a bare edge
    for i in 0..300 {
        let mut r = Rng::new(i + 5000);
        let x = -30.0 + i as f64 * 0.22 + r.next() * 0.2;
        let (mut z, mut best) = (-1.0, f64::MIN);
        for k in 0..48 {
            let q = -9.0 + k as f64 * 0.25;
            let p = [x, stage.height(x, q), q];
            let s = dot(sub(p, mid.eye), mid.u) / mid.depth(p).max(0.1);
            if s > best { (best, z) = (s, q); }
        }
        if r.next() < 0.8 { let dz = (r.next() - 0.7) * 0.5; spots.push(([x, z + dz, r.next(), r.next(), r.next()], if wide { mix(0.55, 1.2, 0.5 + 0.5 * noise(x * 0.55, 3.0, 1.0)) } else { 1.0 }, false)); }
    }
    let mut out: Vec<(f64, Plant)> = spots.into_iter().filter_map(|([x, z, a, b, c], swell, clump)| {
        let high = stage.grows(x, z);
        if high <= 0.0 { return None; }
        let p = [x, stage.height(x, z) + 0.004, z];
        let mut r = Rng::new((a * 1e6) as i64);
        let flower = c < 0.13 * many * if clump { 0.6 } else { 1.0 };
        // Nothing may stand right in front of the lens
        if cams.iter().any(|k| { let q = k.project(p); q[2] > 0.0 && q[2] < 2.1 && q[0].abs() < 1.5 }) { return None; }
        if !clump && !flower && noise(x * 0.42 + 9.0, z * 0.55, 4.0) + (a - 0.5) * 0.5 < -0.02 { return None; } // grass grows in drifts
        let hue = if r.next() < 0.55 { 0.0 } else { 1.0 };
        let n = if flower { 2 } else { 3 + (b * 3.0) as usize };
        let blades = (0..n).map(|k| {
            let q = (k as f64 - (n - 1) as f64 / 2.0) / n as f64;
            let (h, lean) = (0.62 + 0.38 * (1.0 - q.abs() * 1.5) + r.next() * 0.2, q * 1.25 + (r.next() - 0.5) * 0.25);
            Blade { x: q * 0.62, h: h * if flower { 0.6 } else { 1.0 }, lean, wide: 1.0 }
        }).collect();
        let h = (if flower { 0.3 } else { 0.2 } + a * 0.26) * swell * tall * high;
        Some((mid.depth(p), Plant { p, h, tip: if b > 0.45 { 0.0 } else { 1.0 }, blades, flower: flower.then_some(Flower { hue, turn: b * 6.0 }) }))
    }).collect();
    if wide { out.extend(border(stage, shot, cams, many).into_iter().map(|p| (mid.depth(p.p), p))); }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|p| p.1).collect()
}

/// Dark leaves and a few flowers close to the lens, high in the lower corners and low between them. They give a wide picture its front.
fn border(stage: &dyn Stage, shot: usize, cams: &[Cam], many: f64) -> Vec<Plant> {
    let mut out = Vec::new();
    // Where the lower edge of a picture meets the ground, straight ahead
    let reach = |c: &Cam| { let f = norm([c.f[0], 0.0, c.f[2]]); (0..260).map(|j| 1.0 + 0.1 * j as f64).find(|d| { let p = mad(c.eye, f, *d); c.project([p[0], stage.height(p[0], p[2]), p[2]])[1] > -1.0 }).unwrap_or(0.0) };
    // They stand around the widest view of the shot. When the camera moves in, it passes them.
    let Some(cam) = cams.iter().step_by((cams.len() / 6).max(1)).max_by(|a, b| reach(a).total_cmp(&reach(b))) else { return out };
    let level = norm([cam.f[0], 0.0, cam.f[2]]);
    for (k, side) in [-1.0, 1.0].into_iter().enumerate() {
        let mut r = Rng::new(9000 + 31 * shot as i64 + k as i64);
        // One corner is fuller than the other
        let full = if (shot + k) % 2 == 0 { 1.0 } else { 0.66 };
        for i in 0..34 {
            let u = (i as f64 + r.next()) / 34.0;
            let (x, back) = (side * (1.1 - 0.78 * full * u.powf(1.15)), i % 2);
            // Its foot stands just below the picture
            let at = |d: f64| { let p = add(cam.eye, add(mul(level, d), mul(cam.r, x * cam.aspect * d / cam.s))); [p[0], stage.height(p[0], p[2]), p[2]] };
            let low = -1.04 - 0.1 * r.next() - 0.08 * (1 - back) as f64;
            let Some(d) = (0..240).map(|j| 2.4 + 0.1 * j as f64).find(|d| cam.project(at(*d))[1] > low) else { continue };
            let (p, half) = (at(d), d / cam.s);
            if cams.iter().any(|c| { let q = c.project(p); q[2] > 0.0 && q[2] < 1.8 && q[0].abs() < 1.4 }) { continue; }
            let high = (0.07 + 0.33 * full * (1.0 - u).powf(1.7)) * (0.65 + 0.6 * r.next()) + 0.08 * back as f64 * (1.0 - u);
            let h = ((high - low - 1.0) * half).clamp(0.1, 2.2);
            let flower = r.next() < 0.2 * many.min(1.4) && u > 0.08 && u < 0.8;
            let n = if flower { 0 } else { 2 + (r.next() * 3.0) as usize };
            let blades = (0..n).map(|j| {
                let q = j as f64 - (n - 1) as f64 / 2.0;
                // Broad leaves stay low, thin ones stand out
                let broad = r.next() < 0.45;
                Blade { x: q * 2.2 * half / 1.6, h: (if broad { 0.55 } else { 0.8 }) + 0.3 * r.next(), lean: q * 0.42 - side * 0.25 + (r.next() - 0.5) * 0.7, wide: if broad { 2.6 + 1.6 * r.next() } else { 1.0 } }
            }).collect();
            out.push(Plant { p, h, tip: if back == 1 { 4.0 } else { 3.0 }, blades, flower: flower.then_some(Flower { hue: (r.next() < 0.5) as u8 as f64, turn: r.next() * 6.0 }) });
        }
    }
    out
}

/// Where a face is on the picture, how wide, how far away, and how high up its chin is
struct Face { x: f64, half: f64, z: f64, chin: f64 }

/// `layers` are distances of solid things, far to near. What grows between two of them is drawn between them.
pub fn grow(plants: &[Plant], stage: &dyn Stage, s: &State, layers: &[f64]) -> Bed {
    struct Up { layer: usize, blades: Vec<f32>, flower: Option<[f32; FLOWER]> }
    let (cam, dir) = (&s.cam, stage.wind_dir());
    let across = dot(dir, cam.r);
    // How far each body reaches to the left and right. Heads count, waving arms don't.
    let reach: Vec<[f64; 2]> = s.actors.iter().map(|a| {
        let all = a.patches.iter().filter(|p| matches!(p.piece, Piece::Head | Piece::Made(_))).flat_map(|p| p.p.iter().step_by(5)).map(|p| dot(sub(*p, a.root), cam.r));
        let [lo, hi] = all.fold([-0.35 * a.scale, 0.35 * a.scale], |[lo, hi], x| [lo.min(x), hi.max(x)]);
        [(lo + hi) / 2.0, (hi - lo) / 2.0]
    }).collect();
    let faces: Vec<Face> = s.actors.iter().filter_map(|a| {
        let (first, rest) = (a.eyes.first()?, a.eyes.iter());
        let seen: Vec<(V3, f64)> = rest.map(|e| { let q = cam.project(e.c); (q, e.r * cam.s / q[2].max(0.2)) }).collect();
        let z = cam.depth(first.c);
        let (lo, hi) = seen.iter().fold((f64::MAX, f64::MIN), |(l, h), (q, r)| (l.min(q[0] - r / cam.aspect), h.max(q[0] + r / cam.aspect)));
        let under = seen.iter().map(|(q, r)| q[1] - r).fold(f64::MAX, f64::min);
        // On stalks the eyes are far from the mouth, so the chin is looked for halfway to the ground
        let foot = cam.project(a.root)[1];
        (z > 0.3).then_some(Face { x: (lo + hi) / 2.0, half: (hi - lo) / 2.0, z: z + 0.1 * a.scale, chin: mix(under, foot, if a.body == Body::Made { 0.6 } else { 0.25 }) })
    }).collect();
    let up: Vec<Option<Up>> = plants.par_iter().map(|g| {
        let q = cam.project(g.p);
        if q[2] < 0.4 || q[0].abs() > 1.15 + 0.6 * cam.s / q[2] || q[1] > 1.1 || q[1] < -1.1 - 1.1 * cam.s / q[2] { return None; }
        let down = stage.trample(s, g.p[0], g.p[2]);
        // What grows between us and a face stays below the chin
        let below = |x: f64, more: f64| faces.iter().filter(|f| q[2] < f.z).map(|f| {
            let room = (f.chin - q[1]) * q[2] / cam.s - more;
            mix(room, 9.0, smooth(0.0, 0.9 * f.half + 0.05, (x - f.x).abs() - f.half - more * cam.s / q[2] / cam.aspect))
        }).fold(9.0, f64::min);
        let (w, hum) = (stage.wind_at(g.p, s.t), 0.05 * (s.t * 3.0 + g.p[0] * 2.0).sin());
        let full = g.h * mix(0.35, 1.0, down);
        let h = full.min(below(q[0], 0.0).max(0.03));
        let blow = across * w * 0.75 + hum;
        let foot = g.p.map(|x| x as f32);
        let mut blades = Vec::with_capacity((g.blades.len() + 1) * BLADE);
        let mut put = |x: f64, tall: f64, wide: f64, bend: f64, tone: f64| { blades.extend(foot); blades.extend([x, tall, wide, bend, tone].map(|x| x as f32)); };
        for b in &g.blades { put(b.x * 0.13, h * b.h, (0.019 + 0.02 * g.h) * b.wide, b.lean * 0.55 + blow, g.tip); }
        let flower = g.flower.as_ref().and_then(|f| {
            // A flower never stands in front of a body
            let hides = s.actors.iter().zip(&reach).map(|(a, [mid, half])| {
                let (k, off) = (a.scale / 0.92, sub(g.p, a.root));
                let before = -dot(off, cam.f) / k;
                smooth(-0.1, 0.1, before) * (1.0 - smooth(1.3, 1.6, before)) * (1.0 - smooth(0.0, 0.5 * k, (dot(off, cam.r) - mid).abs() - half))
            }).fold(0.0, f64::max);
            let hides = smooth(0.0, 0.7, hides);
            if hides > 0.97 { return None; }
            let bend = 0.055 + blow;
            let size = (0.038 + g.h * 0.035) * smooth(0.25, 0.8, down) * (1.0 - hides);
            let tall = full * 1.15 * (1.0 - 0.7 * hides);
            let room = below(q[0] + bend * tall * cam.s / q[2] / cam.aspect, 1.2 * size);
            // Where there is no room for a stem there is no flower
            let (tall, size) = (tall.min(room.max(0.02)), size * smooth(0.04, 0.12, room));
            // Half a flower is a flower, a speck is dirt
            let size = size * smooth(0.2, 0.5, size / (0.038 + g.h * 0.035));
            if size < 0.004 { return None; }
            put(0.0, tall, 0.007, bend, 2.0);
            let top = add(g.p, add(mul(cam.r, bend * tall), [0.0, tall * (1.0 - 0.18 * bend.abs().min(1.0)), 0.0]));
            let c = mad(top, cam.f, -0.01);
            Some([c[0], c[1], c[2], g.p[0], g.p[1], g.p[2], size, f.turn + 0.15 * (s.t * 2.0 + g.p[0]).sin(), f.hue].map(|x| x as f32))
        });
        Some(Up { layer: layers.iter().filter(|z| **z >= q[2]).count(), blades, flower })
    }).collect();
    let mut bed = Bed { runs: vec![Vec::new(); layers.len() + 1], ..Default::default() };
    for layer in 0..=layers.len() {
        for g in up.iter().flatten().filter(|g| g.layer == layer) {
            let runs = &mut bed.runs[layer];
            let mut add = |sort, all: &mut Vec<f32>, new: &[f32], size: usize| {
                let from = (all.len() / size) as u32;
                all.extend_from_slice(new);
                let to = (all.len() / size) as u32;
                match runs.last_mut() { Some((s, _, end)) if *s == sort && *end == from => *end = to, _ => runs.push((sort, from, to)) }
            };
            add(Sort::Blades, &mut bed.blades, &g.blades, BLADE);
            if let Some(f) = &g.flower { add(Sort::Flowers, &mut bed.flowers, f, FLOWER); }
        }
    }
    bed
}

/// One flower facing the viewer: x, y, and 1 for its heart. Petals are drops with a dent, not circles.
pub fn blossom() -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    let mut tri = |a: [f64; 2], b: [f64; 2], c: [f64; 2], k: f64| for p in [a, b, c] { out.extend([p[0] as f32, p[1] as f32, k as f32]); };
    const N: usize = 24;
    for k in 0..5 {
        let (s, c) = (k as f64 / 5.0 * TAU).sin_cos();
        let at = |i: usize| -> [f64; 2] {
            let a = i as f64 / N as f64 * TAU;
            let (sa, ca) = a.sin_cos();
            let (x, y) = (0.62 + 0.46 * ca - 0.07 * (-(sa * sa) * 14.0).exp() * (ca > 0.0) as u8 as f64, 0.44 * sa * (1.0 + 0.16 * ca));
            [x * c - y * s, x * s + y * c]
        };
        let m = [0.62 * c, 0.62 * s];
        for i in 0..N { tri(m, at(i), at(i + 1), 0.0); }
    }
    for i in 0..20 { let at = |i: usize| { let (s, c) = (i as f64 / 20.0 * TAU).sin_cos(); [0.34 * c, 0.34 * s] }; tri([0.0; 2], at(i), at(i + 1), 1.0); }
    out
}
