//! What grows on the table: crowns of pressed pellets on lumps of clay, and what was pinched out of the ground.
use super::{clays::*, still::{code, sheet}, table::Table};
use crate::solid::Wood;
use arveni::model::{Amount, Species};
use g_core::*;
use rayon::prelude::*;

/// One pellet of a crown: on which lobe it sits and where, how large it is, and how it was pressed on
#[derive(Clone, Copy)]
struct Pellet { lobe: usize, n: V3, at: f64, r: f64, turn: f64, seed: usize }

/// A tree as somebody would build it: a wire wrapped in clay, lumps for the crown, and pellets pressed onto those from below upward
pub struct Grown<'a> { wood: Wood<'a>, pellets: Vec<Pellet>, bits: (Bit, Bit), seed: usize }

/// Thinner wood than this nobody can roll
const TWIG: f64 = 0.034;

impl<'a> Grown<'a> {
    pub fn new(tree: &'a Tree, index: usize) -> Self {
        let mut pellets = Vec::new();
        let many = match tree.species { Species::Oak => 900, Species::Pine => 0, Species::Birch => 700 };
        let area: f64 = tree.lobes.iter().map(|l| l.r * l.r).sum::<f64>().max(1e-6);
        for (k, l) in tree.lobes.iter().enumerate() {
            if tree.species == Species::Pine { break; }
            let n = ((many as f64 * l.r * l.r / area).round() as usize).max(5);
            // Points spread evenly over a ball
            for i in 0..n {
                let y = 1.0 - (i as f64 + 0.5) / n as f64 * 2.0;
                let (s, c) = (i as f64 * 2.399963 + k as f64).sin_cos();
                let w = (1.0 - y * y).sqrt();
                let d = [c * w, y, s * w];
                let p = mad(l.c, d, 0.9 * l.r);
                if tree.lobes.iter().enumerate().any(|(j, o)| j != k && len(sub(p, o.c)) < 0.72 * o.r) { continue; }
                let h = |q: i64| hash(i as i64 * 7 + q, k as i64 + 90 * index as i64);
                pellets.push(Pellet { lobe: k, n: norm(add(d, mul([h(1) - 0.5, h(2) - 0.5, h(3) - 0.5], 0.36))), at: 0.9 + 0.1 * h(4), r: l.r * (2.35 / (n as f64).sqrt()).min(0.6) * (0.7 + 0.6 * h(5)), turn: h(6) * TAU, seed: k * 37 + i });
            }
        }
        // Low ones first: the higher ones lie over them like tiles
        pellets.sort_by(|a, b| (tree.lobes[a.lobe].c[1] + a.n[1]).total_cmp(&(tree.lobes[b.lobe].c[1] + b.n[1])));
        Grown { wood: Wood::new(tree), pellets, bits: species(tree.species), seed: 300 * (index + 1) }
    }

    pub fn build(&self, pose: &TreePose, wind: V3, own: u8, out: &mut Mesh) {
        let tree = self.wood.tree;
        self.bark(&pose.nodes, own, out);
        if tree.species == Species::Pine { return self.tiers(pose, wind, own, out); }
        for (k, l) in pose.lobes.iter().enumerate() {
            sheet(out, code(own, self.bits.0, self.seed + 900 + k), [19, 11], l.c, true, |u, v| {
                let ((s, c), (sv, cv)) = ((u * TAU).sin_cos(), (v * TAU / 2.0).sin_cos());
                let d = [c * sv, cv, s * sv];
                (mad(l.c, d, l.r * (0.88 + 0.13 * noise(d[0] * 1.6 + k as f64, d[1] * 1.6, d[2] * 1.6))), [-0.2, 5.0, 5.0])
            });
        }
        for q in &self.pellets {
            let (Some(l), w) = (pose.lobes.get(q.lobe), pose.lobe_wind.get(q.lobe).copied().unwrap_or(0.0)) else { continue };
            // Their lower edges stand off a little, and more of them where the wind gets under
            let n = norm(add(q.n, add([0.0, 0.28, 0.0], mul(wind, 0.35 * w * (q.turn * 3.0).sin()))));
            let long = if tree.species == Species::Birch { 1.3 } else { 1.0 };
            pellet(out, code(own, self.bits.0, self.seed + q.seed), mad(l.c, q.n, l.r * q.at), n, q.turn, [q.r * long, q.r], 0.16 * (hash(q.seed as i64, 5) - 0.5));
        }
    }

    /// Whoever builds one of these makes skirts of drops, each skirt smaller than the one below
    fn tiers(&self, pose: &TreePose, wind: V3, own: u8, out: &mut Mesh) {
        let t = self.wood.tree;
        let (foot, tip) = (t.base[1] + 0.75 * t.trunk_h, t.base[1] + t.height);
        // The trunk bends in the wind, and all skirts with it
        let bent = |y: f64| {
            let (mut best, mut by) = (f64::MAX, [0.0; 3]);
            for (l, o) in pose.lobes.iter().zip(&t.lobes) { let d = (o.c[1] - y).abs(); if d < best { (best, by) = (d, sub(l.c, o.c)); } }
            mul(by, clamp01((y - t.base[1]) / t.height).powi(2).max(0.15))
        };
        const TIERS: usize = 12;
        let step = (tip - foot) / TIERS as f64;
        for k in 0..TIERS {
            let u = k as f64 / TIERS as f64;
            let y = foot + step * (k as f64 + 0.5);
            let wide = t.spread * 0.95 * (1.0 - u).powf(0.9) + 0.06 * t.spread;
            let c = add([t.base[0], y, t.base[2]], bent(y));
            sheet(out, code(own, self.bits.0, self.seed + 900 + k), [25, 5], sub(c, [0.0, step, 0.0]), true, |a, v| {
                let (s, k) = (a * TAU).sin_cos();
                let w = wide * (0.3 + 0.5 * v);
                (add(c, [k * w, step * (1.1 - 1.2 * v), s * w]), [-0.12, 5.0, 5.0])
            });
            // As many drops as it takes for each to lie on the edge of the next
            let long = 1.9 * step.min(0.9 * wide);
            let n = ((TAU * wide / (0.5 * long)).round() as usize).max(6);
            for i in 0..n {
                let h = |q: i64| hash((k * 80 + i * 3) as i64, q + self.seed as i64);
                let a = (i as f64 + 0.5 * (k % 2) as f64 + 0.35 * (h(1) - 0.5)) / n as f64 * TAU;
                let (s, co) = a.sin_cos();
                let lift = 0.1 * step * (i % 2) as f64;
                let p = add(c, [co * (0.72 * wide + lift), 0.35 * step + lift, s * (0.72 * wide + lift)]);
                let down = norm(add([co, -1.05 - 0.3 * h(4), s], mul(wind, 0.12 * pose.lobe_wind.first().copied().unwrap_or(0.0))));
                drop(out, code(own, self.bits.0, self.seed + k * 40 + i), p, down, [long * (0.9 + 0.25 * h(2)), 0.36 * long], 0.16 * (h(3) - 0.5));
            }
        }
        let c = add([t.base[0], tip - 0.05 * t.height, t.base[2]], bent(tip));
        drop(out, code(own, self.bits.0, self.seed + 77), c, [0.02, 1.0, 0.1], [0.075 * t.height, 0.045 * t.height], 0.05);
    }

    fn bark(&self, nodes: &[V3], own: u8, out: &mut Mesh) {
        let (w, t) = (&self.wood, self.wood.tree);
        let frames = w.frames(nodes);
        let code = code(own, self.bits.1, self.seed);
        let start = out.a.len();
        let list: Vec<usize> = (0..nodes.len()).filter(|i| t.parent[*i] != u32::MAX && w.width[*i] > TWIG).collect();
        out.a.par_extend(list.par_iter().flat_map_iter(|&i| {
            let p = t.parent[i] as usize;
            let sides = if w.width[i] > 0.2 { 24 } else if w.width[i] > 0.08 { 14 } else { 8 };
            let (from, to) = w.piece(&frames, nodes, i, sides);
            let mut m = Mesh::default();
            for k in 0..sides {
                let v = |r: &crate::solid::Ring, k: usize, at: usize| (r.p[k], r.n[k], [0.0, k as f64 / sides as f64 * TAU * w.width[at], t.reach[at]]);
                let c = [v(&from, k, p), v(&from, k + 1, p), v(&to, k + 1, i), v(&to, k, i)];
                for j in [0, 1, 2, 0, 2, 3] { m.v(c[j].0, c[j].1, code, c[j].2); }
            }
            m.a.into_iter()
        }));
        debug_assert!(out.a.len() >= start);
    }

    /// Where a trunk meets the slab somebody smeared it down with a thumb, all the way around
    pub fn foot(&self, stage: &dyn Stage, own: u8, out: &mut Mesh) {
        let t = self.wood.tree;
        let (b, r) = (t.base, t.trunk_r);
        let turn = |a: f64| 0.55 + 0.45 * (a * (5.0 + (r * 9.0).floor().min(9.0)) + self.seed as f64).cos().abs();
        sheet(out, code(own, self.bits.1, self.seed + 1), [49, 8], [b[0], b[1] - 30.0, b[2]], true, |u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let far = 0.85 * r + (0.16 + 1.05 * r) * v * turn(u * TAU);
            let (x, z) = (b[0] + far * c, b[2] + far * s);
            let y = stage.height(x, z) - 0.012 + (0.16 + 0.75 * r) * (1.0 - v).powf(2.6) + 0.02 * (1.0 - v);
            ([x, y, z], [0.0, u * TAU * far, v * 0.5])
        });
    }
}

/// A round pellet, pressed flat with a thumb: a raised rim, and hollow in the middle
pub fn pellet(out: &mut Mesh, code: f32, c: V3, n: V3, turn: f64, [long, wide]: [f64; 2], tone: f64) {
    let a = norm(cross(n, if n[1].abs() > 0.95 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    let b = cross(a, n);
    let (st, ct) = turn.sin_cos();
    let (a, b) = (add(mul(a, ct), mul(b, st)), sub(mul(b, ct), mul(a, st)));
    let r = long.min(wide);
    const ROWS: [[f64; 2]; 6] = [[0.9, -0.1], [1.0, 0.03], [0.93, 0.15], [0.7, 0.13], [0.35, 0.07], [0.0, 0.05]];
    sheet(out, code, [19, ROWS.len()], mad(c, n, -3.0 * r), true, |u, v| {
        let ([k, high], t) = (ROWS[(v * 5.0).round() as usize], u * TAU);
        let (s, q) = t.sin_cos();
        let k2 = k * (1.0 + 0.05 * (3.0 * t + turn).sin());
        (add(c, add(mul(n, high * r), add(mul(a, q * k2 * long), mul(b, s * k2 * wide)))), [tone, q * k, s * k])
    });
}
/// A drop, pressed flat, its thin end hidden where it was put on
pub fn drop(out: &mut Mesh, code: f32, c: V3, way: V3, [long, wide]: [f64; 2], tone: f64) {
    let way = norm(way);
    let side = norm(cross(way, [0.0, 1.0, 0.0]));
    let side = if len(side) < 0.5 { [1.0, 0.0, 0.0] } else { side };
    let n = cross(side, way);
    sheet(out, code, [13, 11], mad(c, n, -0.6 * wide), false, |u, v| {
        // From the thin end to the round one, and across
        let (x, y) = (-(v * TAU / 2.0).cos(), -(u * TAU / 2.0).cos());
        let half = (1.0 - x * x).max(0.0).sqrt() * (0.72 + 0.28 * x);
        let up = 0.24 * (1.0 - y * y).max(0.0).sqrt() * (0.35 + half) * (1.0 - 0.25 * (1.0 - y * y));
        (add(c, add(mul(way, 0.5 * long * (x + 0.35)), add(mul(side, wide * half * y), mul(n, wide * up - 0.1 * long * x * x)))), [tone, x, y * half])
    });
}

/// Points of one shot where something was pinched out of the slab, or pressed onto it
#[derive(Clone, Copy)]
struct Spot { p: V3, n: V3, r: [f64; 3], high: f64 }
#[derive(Default)]
pub struct Meadow { cones: Vec<Spot>, flowers: Vec<Spot> }
impl Meadow {
    pub fn new(stage: &dyn Stage, shot: usize, table: &Table) -> Meadow {
        if stage.cams(shot).is_empty() || stage.film().place.page.is_some() || stage.plain().is_some() { return Meadow::default(); }
        let spread = |n, seed, near, far| -> Vec<Spot> {
            stage.scatter(shot, n, seed + shot as i64, near, far).into_iter().filter_map(|[x, z, a, b, c]| {
                let high = stage.grows(x, z);
                let deep = dot(sub([x, 0.0, z], table.eye), table.ahead);
                (high > 0.0 && deep < table.deep - 0.4).then(|| Spot { p: [x, table.plain(stage, x, z).0.max(stage.height(x, z)), z], n: stage.ground_normal(x, z), r: [a, b, c], high })
            }).collect()
        };
        // Pinched next to each other, never into each other
        let mut cones: Vec<Spot> = Vec::new();
        for s in spread(760, 61, 1.9, 34.0) {
            if cones.len() == 380 { break; }
            let d = len(sub(s.p, table.eye));
            if cones.iter().all(|o| len(sub(o.p, s.p)) > 0.055 + 0.021 * d) { cones.push(s); }
        }
        let some = match stage.film().place.flowers { Amount::None => 0, Amount::Few => 12, Amount::Some => 26, Amount::Many => 60 };
        let mut flowers: Vec<Spot> = Vec::new();
        for s in spread(some * 3, 97, 2.6, 24.0) { if flowers.len() < some && noise(s.p[0] * 0.5, s.p[2] * 0.5, 8.0) > -0.2 && flowers.iter().all(|o| len(sub(o.p, s.p)) > 0.3) { flowers.push(s); } }
        Meadow { cones, flowers }
    }

    pub fn build(&self, stage: &dyn Stage, state: &State, own: u8, out: &mut Mesh) {
        let (cam, tall) = (&state.cam, if stage.film().place.long_grass { 1.0 } else { 0.62 });
        let wind = stage.wind_dir();
        for (i, g) in self.cones.iter().enumerate() {
            let z = cam.depth(g.p);
            if z < 0.8 { continue; }
            let w = stage.wind_at(g.p, state.t);
            let low = stage.trample(state, g.p[0], g.p[2]);
            // Farther ones are pinched larger, or nobody would see that they were pinched
            let h = g.high.sqrt() * tall * (0.13 + 0.2 * g.r[0] * g.r[0]) * (0.8 + 0.028 * z) * mix(0.25, 1.0, low) * smooth(0.8, 1.8, z);
            let thick = h * (0.34 + 0.14 * g.r[1]) * (1.0 + 0.5 * (1.0 - low));
            let turn = g.r[2] * TAU;
            let lean = add(mul(wind, 0.12 + 0.6 * w), mul([turn.cos(), 0.0, turn.sin()], 0.3));
            let (sa, ca) = (turn * 1.7).sin_cos();
            let bit = if g.r[1] < 0.4 { Bit::Pinched } else { Bit::Pinch };
            sheet(out, code(own, bit, i), [11, 7], sub(g.p, [0.0, h, 0.0]), true, |u, v| {
                let (s, c) = (u * TAU).sin_cos();
                // Wide where it comes out of the slab, flat where the fingers were
                let k = (1.0 - v).powf(1.25);
                let r = thick * (0.2 * (1.0 - v.powi(6)).max(0.0).sqrt() + 0.5 * k + 0.6 * (1.0 - v).powi(6));
                let flat = mix(1.0, 0.5, smooth(0.15, 0.6, v));
                let (x, y) = (c * r, s * r * flat);
                let mid = mad([0.0, h * v - 0.03 * (1.0 - v), 0.0], lean, h * v * v);
                let p = add(add(g.p, mid), [x * ca - y * sa, 0.0, x * sa + y * ca]);
                (p, [0.1 * (v - 0.35) + 0.12 * (g.r[0] - 0.5), u * TAU * 0.3 * h, v * h])
            });
        }
        // Three pellets pressed onto the slab, and a small one where they meet
        for (i, f) in self.flowers.iter().enumerate() {
            let z = cam.depth(f.p);
            if z < 1.2 { continue; }
            let s = 0.055 * (0.8 + 0.5 * f.r[0]) * (0.75 + 0.05 * z);
            let up = norm(add(f.n, add(mul(norm(sub(cam.eye, f.p)), 0.55), mul([f.r[1] - 0.5, 0.0, f.r[2] - 0.5], 0.3))));
            let c = mad(f.p, f.n, 0.03 + 0.5 * s);
            let a = norm(cross(up, [0.2, 0.1, 1.0]));
            let b = cross(a, up);
            for k in 0..3 {
                let t = k as f64 / 3.0 * TAU + f.r[2] * TAU;
                let d = add(mul(a, t.cos()), mul(b, t.sin()));
                pellet(out, code(own, Bit::Petal, 700 + i * 4 + k), mad(c, d, 0.86 * s), norm(mad(up, d, -0.2)), t, [0.8 * s, 0.7 * s], 0.0);
            }
            pellet(out, code(own, Bit::Heart, 703 + i * 4), mad(c, up, 0.16 * s), up, 0.0, [0.36 * s, 0.36 * s], 0.0);
        }
    }
}
