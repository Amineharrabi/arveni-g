//! Trees: wood cut in long strips, and foliage built leaf by leaf, each one shading the next.
use crate::paints::along;
use crate::place::{Blade, Scene};
use crate::stack::*;
use arveni::model::{Cover, Frame, Species};
use g_core::*;

/// Where the lamp hangs, seen from the table
pub const LAMP: P = [-0.86, -0.51];
const GOLDEN: f64 = 2.399963;

/// A leaf along a bent midrib. Its two halves catch the light differently, and its crease belongs to it.
#[allow(clippy::too_many_arguments)]
pub fn leaf(s: &mut Stack, at: P, a: f64, l: f64, fat: f64, bend: f64, lobed: bool, ink: V3, up: f64) {
    if !(at[0] > -l && at[1] > -l && at[0] < s.w + l && at[1] < s.h + l) { return; }
    let (d, c) = a.sin_cos();
    let n = if lobed { 15 } else { 6 };
    let on = |u: f64, side: f64| { let v = bend * u * u * l + side; [at[0] + c * u * l - d * v, at[1] + d * u * l + c * v] };
    let wide = |u: f64| if lobed { l * fat * (std::f64::consts::PI * u.powf(0.88)).sin().max(0.0).powf(0.62) * (1.0 + 0.23 * (u * TAU * 3.1 + 2.9).cos()) } else { l * fat * (std::f64::consts::PI * u.powf(0.72)).sin().max(0.0) };
    let facing = -d * LAMP[0] + c * LAMP[1];
    s.up(up);
    for side in [-1.0, 1.0] {
        s.ink(mul(ink, 1.0 + 0.065 * facing * side));
        for i in 0..n {
            let (u, v) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
            s.quad(on(u, 0.0), on(u, wide(u) * side), on(v, wide(v) * side), on(v, 0.0));
        }
    }
    if l > 20.0 * s.k {
        s.ink(mul(ink, 0.8));
        let rib: Vec<P> = (0..=5).map(|i| on(-0.13 + i as f64 * 0.2, 0.0)).collect();
        s.ribbon(&rib, &[0.022, 0.02, 0.017, 0.013, 0.009, 0.004].map(|k| k * l), false);
    }
}

impl Scene<'_> {
    pub fn tree(&self, st: &mut Stack, which: usize) {
        let (tree, Some(pose)) = (&self.stage.trees()[which], self.state.trees.get(which)) else { return };
        let (v, seed) = (&self.view, which as i64 * 1000);
        let foot = v.px(tree.base);
        if foot[2] < 0.8 || foot[0].is_nan() { return; }
        let start = st.sheets.len();
        let zoom = clamp(self.plan.open.px(tree.base)[2] / foot[2], 0.5, 2.0);
        // Order is decided once per shot, so no mass of leaves jumps in front of another
        let open = &self.plan.open;
        let mut order: Vec<usize> = (0..tree.lobes.len()).filter(|&i| pose.lobes.get(i).is_some_and(|l| v.px(l.c)[2] > 1.2)).collect();
        order.sort_by(|&a, &b| open.px(tree.lobes[b].c)[2].total_cmp(&open.px(tree.lobes[a].c)[2]));
        let trunk = open.px(add(tree.base, [0.0, tree.height * 0.5, 0.0]))[2];
        let reach = tree.lobes.iter().map(|l| dot(sub(l.c, tree.base), self.plan.r).abs()).fold(0.5, f64::max);
        let behind = order.iter().filter(|&&i| open.px(tree.lobes[i].c)[2] > trunk + 0.1 * reach).count();
        let job = Job { tree, pose, seed, zoom, reach, inks: self.paints.leaves(tree.species), close: self.plan.close, unit: v.unit(foot[2]) };
        // The first sheet that lies in front of the wood
        let mut above = start;
        match tree.species {
            Species::Pine => { self.wood(st, &job); above = st.sheets.len(); self.boughs(st, &job); }
            _ => {
                let n = order.len().max(2) as f64 - 1.0;
                for (i, &l) in order.iter().enumerate() {
                    if i == behind { self.wood(st, &job); above = st.sheets.len(); }
                    if tree.species == Species::Oak { self.oak_mass(st, &job, l, i as f64 / n); } else { self.birch_mass(st, &job, l, i as f64 / n); }
                }
                if behind == order.len() { self.wood(st, &job); above = st.sheets.len(); }
            }
        }
        if st.sheets.len() > start { st.lift(start, 34.0, 24.0, 0.3); above += 1; }
        // The grass at its foot belongs to the hill, so it has no part in the shadow of the tree, but leaves may hang in front of it
        let n = st.sheets.len();
        self.tuck(st, &job);
        let more = st.sheets.len() - n;
        st.sheets[above..].rotate_right(more);
    }

    /// A tree stands in the ground, not on it. A tuft of grass, out of the same strip of hill, grows in front of its foot.
    fn tuck(&self, st: &mut Stack, job: &Job) {
        let (v, plan, stage, tree) = (&self.view, self.plan, self.stage, job.tree);
        let (d, x, r) = (plan.along(tree.base), plan.beside(tree.base), tree.trunk_r);
        // Without a strip of ground there is nothing to grow out of. The trunk ends where it stands.
        if stage.plain().is_some() { return; }
        let Some(row) = plan.rows.iter().rev().find(|r| r.d >= d) else { return };
        let grass = stage.cover() == Cover::Grass;
        let near = d - 0.95 * r;
        if near - plan.along(v.cam.eye) < 0.7 { return; }
        let (ink, base) = self.paper_of(row);
        let at = |s: f64, d: f64, y: f64| v.at(add(plan.ground(stage, d, s), [0.0, y, 0.0]));
        let (half, every) = (3.1 * r + 0.16, row.wide * 0.5);
        let papers = [mix3(ink, along(&self.paints.hill, row.hue - 0.17), 0.45), mix3(ink, along(&self.paints.hill, row.hue + 0.2), 0.35)];
        let n = (half / every).ceil() as i64;
        for rank in 0..if grass { 2 } else { 0 } {
            let d = near - rank as f64 * 0.45 * r;
            st.sheet(ink, Cut { seed: job.seed + 191 + rank, gap: 5.0, warp: 0.9, dark: 0.4, relief: 6.0, pin: base.pin, zoom: base.zoom, ..Cut::default() }, |s| for i in -n..=n {
                let id = i * 2 + rank + job.seed;
                let q = clamp((i as f64 + 0.8 * (hash(id, 81) - 0.5)) / n as f64, -1.0, 1.0);
                // Lower before the trunk than beside it, and lower still toward the ends
                let h = row.tall.max(0.16) * (0.5 + 0.55 * hash(id, 82)) * (1.0 - 1.9 * (q.abs() - 0.62).max(0.0)) * if q.abs() < 0.5 { 0.86 } else { 1.0 };
                s.ink(mul(papers[(hash(id, 83) < 0.5) as usize], 0.96 + 0.08 * hash(id, 84)));
                self.blade(s, Blade { x: x + q * half, d, h, b: row.wide * mix(0.3, 0.55, hash(id, 85)), lean: 0.4 * q + (hash(id, 86) - 0.5) * 0.6, i: id, rise: 3.0 + 6.0 * hash(id, 87), flap: false });
            });
        }
        // The same paper as the strip, without an edge or a shadow, so it cannot be seen. It hides where trunk and blades end.
        let d = near - 0.45 * r;
        st.sheet(ink, Cut { dark: 0.0, edge: 0.0, relief: 0.0, ..base }, |s| {
            // It thins out downward, over the shadows that fall on the strip there
            let side = |i: usize| { let q = i as f64 / 8.0 - 1.0; (at(x + q * (half + 0.12), d, 0.0), 1.0 - smooth(0.86, 1.0, q.abs())) };
            let rows = [(0.0, 1.0), ((0.07 + 0.1 * r) * job.unit, 1.0), ((0.4 + 0.3 * r) * job.unit, 0.0)];
            for i in 0..16 { for y in rows.windows(2) {
                let [(a, u), (b, w)] = [i, i + 1].map(side);
                let p = |q: P, k: f64, y: (f64, f64)| ([q[0], q[1] + y.0], k * y.1);
                s.veil([p(a, u, y[0]), p(b, w, y[0]), p(b, w, y[1])]);
                s.veil([p(a, u, y[0]), p(b, w, y[1]), p(a, u, y[1])]);
            } }
            for i in if grass { -2 * n..=2 * n } else { 0..=-1 } {
                let id = i + 4 * job.seed;
                let (q, b, h) = ((i as f64 + 0.8 * (hash(id, 88) - 0.5)) / (2 * n) as f64 * 0.97, every * mix(0.3, 0.7, hash(id, 89)), row.tall * mix(0.06, 0.36, hash(id, 90)));
                s.tri(at(x + q * half - b, d, -0.03), at(x + q * half + b, d, -0.03), at(x + q * half + b * (hash(id, 91) - 0.5), d, h));
            }
        });
        if self.bare() { self.heap(st, tree.base, r, job.seed + 193); }
        // Little light gets between the grass and the wood
        let (mid, wide) = (at(x, d, 0.0), 2.6 * r * job.unit);
        st.shade(Cut { seed: job.seed + 190, gap: 3.0, blur: Some((0.24 * wide / st.k).clamp(2.0, 26.0)), dark: 0.42, jitter: 0.0, turn: 0.0, ..Cut::default() }, |s| s.disc([mid[0] + 0.08 * wide, mid[1]], wide, 0.13 * wide, 0.0, 30));
    }

    /// Strips of bark over dark cores, trunk to twig
    fn wood(&self, st: &mut Stack, job: &Job) {
        let (v, Job { tree, pose, .. }) = (&self.view, job);
        let [bark, lit, slit] = self.paints.wood(tree.species);
        let birch = tree.species == Species::Birch;
        let foot = v.at(tree.base);
        let flare = |n: usize| { let up = (pose.nodes[n][1] - tree.base[1]).max(0.0); if tree.reach[n] < tree.trunk_h * 1.3 { 1.0 + if birch { 0.45 } else { 0.85 } * (-up / (0.28 * tree.trunk_r / 0.2).max(0.15)).exp() } else { 1.0 } };
        // The trunk is cut off where its front meets the ground, a little lower on the picture than its middle does
        let front = v.at(self.plan.ground(self.stage, self.plan.along(tree.base) - 0.95 * tree.trunk_r, self.plan.beside(tree.base)));
        let floor = tree.base[1] - clamp((front[1] - foot[1]) / job.unit, 0.0, 0.5 * tree.trunk_r);
        let low = |i: usize| tree.reach[i] < tree.trunk_h * 1.3;
        let above = |j: usize, i: usize| {
            let (a, b, y) = (pose.nodes[j], pose.nodes[i], floor);
            if !low(i) || a[1] >= y { Some(a) } else if b[1] <= y + 1e-6 { None } else { Some(mix3(a, b, (y - a[1]) / (b[1] - a[1]))) }
        };
        let min = (0.9 * st.k / job.unit).max(match tree.species { Species::Birch => 0.006, Species::Oak => 0.045, Species::Pine => 0.02 });
        let limbs = |s: &mut Stack, min: f64, grow: f64, shift: f64, cut: f64, taper: bool| for i in 1..tree.pos.len() {
            let r = tree.radius[i];
            let j = tree.parent[i] as usize;
            if r < min || j >= tree.pos.len() { continue; }
            // Boughs hang from the stem of a pine, so its branches stay inside them
            if tree.species == Species::Pine && { let q = sub(tree.pos[i], tree.base); q[0].hypot(q[2]) > 0.1 + 0.09 * (tree.height - q[1]).max(0.0) } { continue; }
            // Cracks are long, not dashes
            if cut > 0.0 && noise(tree.reach[i] * 1.1, cut, r * 3.0) < 0.05 { continue; }
            let Some(p) = above(j, i) else { continue };
            let (a, b) = (v.px(p), v.px(pose.nodes[i]));
            if !(a[2] > 0.6 && b[2] > 0.6) { continue; }
            let (ra, rb) = (tree.radius[j] * flare(j) * v.unit(a[2]), r * flare(i) * v.unit(b[2]));
            let g = grow * if taper { smooth(min, min * 1.6, r) } else { 1.0 };
            let (wa, wb) = (ra.min(rb * 1.5) * g, rb * g);
            let ends = [[a[0] + ra * shift, a[1]], [b[0] + rb * shift, b[1]]];
            let (dx, dy) = (ends[1][0] - ends[0][0], ends[0][1] - ends[1][1]);
            let steep = dy / dx.hypot(dy).max(1e-6);
            if low(i) && steep > 0.5 && p[1] < tree.base[1] + 3.0 * tree.trunk_r {
                // However much the trunk leans, near the ground it is cut level with it
                let side = |q: P, w: f64, y: f64| {
                    let level = 1.0 - smooth(1.0, 3.0, (y - tree.base[1]) / tree.trunk_r);
                    let n = [mix(steep, 1.0 / steep, level) * w, (1.0 - level) * dx * steep / dy * w];
                    [[q[0] - n[0], q[1] - n[1]], [q[0] + n[0], q[1] + n[1]]]
                };
                let ([al, ar], [bl, br]) = (side(ends[0], wa, p[1]), side(ends[1], wb, pose.nodes[i][1]));
                s.quad(al, ar, br, bl);
            } else { s.ribbon(&ends, &[wa, wb], false); }
            // Joints are round, but none may reach below the ground
            if wb > 1.0 { for (q, w, y) in [(ends[0], wa, p[1]), (ends[1], wb, pose.nodes[i][1])] { s.disc(q, w, if low(i) { clamp((y - floor) * job.unit, 0.12 * w, w) } else { w }, 0.0, 12); } }
        };
        let thin = if birch { mix3(slit, bark, 0.25) } else { bark };
        let cut = Cut { seed: job.seed + 180, gap: 10.0, warp: 2.2, jitter: 0.4, turn: 0.0004, dark: 0.44, relief: 6.0, pin: Some(foot), zoom: job.zoom, ..Cut::default() };
        // The corner of a leaning piece may still reach down over the hill. Nothing comes out below the grass that covers the foot.
        let level = |s: &mut Stack, first: usize| {
            let r = tree.trunk_r;
            for p in s.v[first..].iter_mut().filter(|p| (p.at[0] as f64 - foot[0]).abs() < 3.0 * r * job.unit) {
                let side = self.plan.beside(tree.base) + (p.at[0] as f64 - foot[0]) / job.unit;
                let most = v.at(self.plan.ground(self.stage, self.plan.along(tree.base) - 1.4 * r, side))[1] + if self.stage.plain().is_some() { 0.0 } else { (0.07 + 0.1 * r) * job.unit };
                if most.is_finite() { p.at[1] = p.at[1].min(most as f32); }
            }
        };
        st.sheet(bark, cut, |s| {
            let first = s.v.len();
            self.roots(s, job, tree.trunk_r * if birch { 1.14 } else { 1.18 });
            if birch { s.ink(thin); limbs(s, min, 1.1, 0.0, 0.0, false); s.ink(bark); limbs(s, 0.035, 1.14, 0.0, 0.0, false); } else { limbs(s, min, 1.18, 0.0, 0.0, false); }
            s.ink(lit).up(2.5);
            limbs(s, 0.09, if birch { 0.62 } else { 0.38 }, if birch { -0.32 } else { -0.5 }, 0.0, true);
            s.ink(slit).up(2.5);
            if !birch { limbs(s, 0.16, 0.055, 0.34, 3.3, true); limbs(s, 0.16, 0.045, -0.04, 8.7, true); limbs(s, 0.2, 0.04, 0.66, 5.1, true); if job.close { limbs(s, 0.2, 0.026, 0.12, 11.9, true); limbs(s, 0.2, 0.03, -0.44, 6.7, true); limbs(s, 0.2, 0.024, 0.48, 14.3, true); } level(s, first); return; }
            // Birch bark: dark slits that lens in from the edges, and scars where branches were
            for i in 1..tree.pos.len() {
                let (j, r) = (tree.parent[i] as usize, tree.radius[i]);
                if r < 0.05 || j >= tree.pos.len() { continue; }
                let Some(p) = above(j, i) else { continue };
                let (a, b) = (v.px(p), v.px(pose.nodes[i]));
                if !(a[2] > 0.6 && b[2] > 0.6) { continue; }
                let gap = len(sub(tree.pos[i], tree.pos[j]));
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = dx.hypot(dy).max(1e-6);
                let (n, m) = ([-dy / l, dx / l], (gap / 0.13).ceil().min(6.0) as i64);
                for q in 0..m {
                    let id = i as i64 * 8 + q;
                    let u = (q as f64 + hash(id, job.seed + 6)) / m as f64;
                    if hash(id, job.seed + 5) > 0.72 || mix(p[1], pose.nodes[i][1], u) < tree.base[1] + 2.2 * tree.trunk_r { continue; }
                    let w = mix(tree.radius[j] * flare(j), r * flare(i), u) * v.unit(mix(a[2], b[2], u)) * 1.14;
                    let (long, side) = (w * (0.45 + 0.9 * hash(id, job.seed + 7)), if hash(id, job.seed + 8) < 0.5 { -1.0 } else { 1.0 });
                    let tall = (0.016 + 0.035 * hash(id, job.seed + 9).powi(2)) * v.unit(a[2]);
                    let c = [a[0] + dx * u, a[1] + dy * u];
                    let at = |x: f64, y: f64| [c[0] + n[0] * side * x + dx / l * y, c[1] + n[1] * side * x + dy / l * y];
                    s.quad(at(w, tall), at(w, -tall), at(w - long * 0.7, -tall * 0.5), at(w - long * 0.7, tall * 0.7));
                    s.tri(at(w - long * 0.7, -tall * 0.5), at(w - long * 0.7, tall * 0.7), at(w - long, 0.0));
                }
            }
            level(s, first);
        });
    }

    /// The foot of the trunk runs out into the ground in a few roots. `r`: half the width of the trunk above them
    fn roots(&self, s: &mut Stack, job: &Job, r: f64) {
        let (v, tree) = (&self.view, job.tree);
        let n = if tree.species == Species::Birch { 4 } else { 5 };
        for i in 0..n {
            // Spread over the side we see, one of them always far out to the left and one to the right
            let turn = mix(-0.08, 1.08, (i as f64 + 0.36 * (hash(i, job.seed + 60) - 0.5)) / (n - 1) as f64) * TAU / 2.0;
            let far = r * mix(1.7, 2.15, hash(i, job.seed + 61)) * mix(0.75, 1.0, turn.cos().abs());
            // None comes farther toward us than the grass that covers its end
            let way = sub(mul(self.plan.r, -turn.cos()), mul(self.plan.f, 0.45 * turn.sin()));
            let high = r * mix(1.0, 1.7, hash(i, job.seed + 62));
            let line: Vec<V3> = (0..=7).map(|j| {
                let u = j as f64 / 7.0;
                let p = mad(tree.base, way, mix(0.4 * r, far, u.powf(1.3)));
                let ground = self.stage.height(p[0], p[2]);
                v.px([p[0], mix(tree.base[1] + high * (1.0 - u).powi(2), ground - 0.04, u), p[2]])
            }).collect();
            if line.iter().any(|q| !(q[2] > 0.6)) { continue; }
            let wide: Vec<f64> = (0..=7).map(|j| { let u = j as f64 / 7.0; r * mix(0.5, 0.05, u.powf(0.8)) * job.unit }).collect();
            s.ribbon(&line.iter().map(|q| [q[0], q[1]]).collect::<Vec<P>>(), &wide, false);
        }
    }

    fn oak_mass(&self, st: &mut Stack, job: &Job, index: usize, q: f64) {
        let v = &self.view;
        let (l, wind) = (job.pose.lobes[index], job.pose.lobe_wind.get(index).copied().unwrap_or(0.0));
        let c = v.px(l.c);
        let u = v.unit(c[2]);
        let r = l.r * u * 1.08;
        if !(c[0] > -1.8 * r && c[0] < v.w + 1.8 * r && c[1] > -1.8 * r && c[1] < v.h + 1.8 * r) { return; }
        let (at, seed, close, id) = ([c[0], c[1]], job.seed + 200 + index as i64 * 3, job.close, index as f64);
        let sunny = clamp01(0.5 - 0.5 * dot(sub(job.tree.lobes[index].c, job.tree.base), self.plan.r) / job.reach);
        let k = &job.inks;
        // Deep inside, in the middle, and where the lamp hits
        let deep = mix3(mix3(k[0], k[2], q), k[3], sunny * 0.25);
        let mid = mix3(mix3(k[1], k[3], q), k[4], sunny * 0.3);
        let lit = mix3(k[4], k[5], sunny * 0.9);
        let mut dice = Rng::new(job.seed * 13 + index as i64 * 13 + 5);
        let mut roll = || dice.next();
        let flap = |i: usize| 0.1 * (self.state.t * 5.5 + i as f64 * 1.7 + id).sin() * (0.35 + wind);
        let lean = -0.55 * wind;
        let long = if close { 0.46 } else { 0.62 } * u * (l.r / 1.6).clamp(0.5, 1.15);
        let cut = Cut { seed, gap: 14.0, warp: 1.2, jitter: 0.7, turn: 0.0012, dark: 0.44, pin: Some(at), zoom: job.zoom, relief: 9.0, ..Cut::default() };
        st.sheet(deep, cut, |s| {
            let body: Vec<P> = (0..16).map(|i| { let a = i as f64 / 16.0 * TAU; let r = r * (0.84 + 0.1 * noise(i as f64 * 0.8, id, 0.0)); [at[0] + a.cos() * r, at[1] + a.sin() * r * 0.84] }).collect();
            s.fan(&body);
            let rim = (r * 5.6 / long).clamp(18.0, 60.0) as usize;
            for i in 0..rim {
                let a = i as f64 / rim as f64 * TAU + roll() * 0.16;
                let q = r * (0.66 + 0.16 * roll());
                let (turn, size, bend, tone, up) = (roll(), roll(), roll(), roll(), roll());
                leaf(s, [at[0] + a.cos() * q, at[1] + a.sin() * q * 0.84], a + (turn - 0.5) * 0.8 - lean * a.sin() * 0.5 + flap(i), long * (0.75 + size * 0.45), if close { 0.25 } else { 0.2 }, (bend - 0.5) * 0.5, close, mul(deep, 0.9 + 0.2 * tone), 1.0 + 4.0 * up);
            }
            // Where the upper leaves leave a gap one sees more leaves, not bare paper
            for i in 0..(2.6 * (r / long).powi(2)).clamp(12.0, 130.0) as usize {
                let (a, q) = (i as f64 * GOLDEN + 2.0 * id, r * 0.8 * roll().sqrt());
                let (turn, tone, bend) = (roll(), roll(), roll());
                leaf(s, [at[0] + a.cos() * q, at[1] + a.sin() * q * 0.84], a + (turn - 0.5) * 2.2, long * (0.7 + 0.4 * tone), if close { 0.27 } else { 0.22 }, (bend - 0.5) * 0.5, close, mix3(mul(deep, 0.86), mix3(deep, mid, 0.55), tone), 1.5 + 4.0 * turn);
            }
        });
        // Leaves lie like shingles, from the rim to the middle, each in one of a few papers
        st.sheet(mid, Cut { seed: seed + 1, gap: 8.0, ..cut }, |s| {
            let n = (if close { 8.5 } else { 11.0 } * (r / long).powi(2)).clamp(40.0, 340.0) as usize;
            let papers = [mix3(deep, mid, 0.2), mix3(deep, mid, 0.7), mix3(mid, lit, 0.12), mix3(mid, lit, 0.45), lit];
            for i in 0..n {
                let u = (i as f64 + 0.5) / n as f64;
                let a = i as f64 * GOLDEN + id + (roll() - 0.5) * 1.1;
                let q = r * (1.0 - u).sqrt() * (0.93 + 0.12 * (roll() - 0.5));
                let (turn, size, bend, tone, up) = (roll(), roll(), roll(), roll(), roll());
                let p = [at[0] + a.cos() * q - r * 0.1 * u, at[1] + a.sin() * q * 0.8 - r * 0.1 * u];
                // Brighter toward the lamp and toward the top of the mass
                let glow = ((p[0] - at[0]) * LAMP[0] + (p[1] - at[1]) * LAMP[1] * 1.5) / r;
                let bright = 0.42 + 0.46 * glow + 0.3 * (sunny - 0.4) + (tone - 0.5) * 0.62;
                let out = (p[1] - at[1] + r * 0.12).atan2(p[0] - at[0]) + (turn - 0.5) * 1.2;
                let l = long * (0.62 + size * 0.42);
                // Held by the middle, or the heart of the mass would stay bald
                let p = [p[0] - out.cos() * l * 0.55 * u.sqrt(), p[1] - out.sin() * l * 0.55 * u.sqrt()];
                leaf(s, p, out + lean * 0.4 + flap(i + 40), l, if close { 0.25 } else { 0.2 }, (bend - 0.5) * 0.6, close, mul(papers[(clamp01(bright) * 4.99) as usize], 0.975 + 0.05 * turn), 2.0 + 7.0 * u + 7.0 * up);
            }
        });
    }

    /// Birch leaves are small and hang. They keep the places they grew in.
    fn birch_mass(&self, st: &mut Stack, job: &Job, index: usize, q: f64) {
        let v = &self.view;
        let l = job.pose.lobes[index];
        let c = v.px(l.c);
        let (u, id) = (v.unit(c[2]), index as i64);
        let sunny = clamp01(0.5 - 0.5 * dot(sub(job.tree.lobes[index].c, job.tree.base), self.plan.r) / job.reach);
        let wind = job.pose.lobe_wind.get(index).copied().unwrap_or(0.0);
        let push = dot(self.stage.wind_dir(), self.plan.r) * wind;
        let mut mine: Vec<usize> = (0..job.tree.leaves.len().min(job.pose.leaves.len())).filter(|&i| job.tree.leaves[i].lobe as usize == index).collect();
        // Far off there is no room for all of them
        let long = (0.15 * u).max(13.0 * st.k).min(0.24 * u.max(1.0));
        let room = (3.2 * (l.r * u / long).powi(2) * 2.4).max(24.0) as usize;
        if mine.len() > room { mine.sort_by(|a, b| hash(*a as i64, 71).total_cmp(&hash(*b as i64, 71))); mine.truncate(room); }
        mine.sort_by(|&a, &b| job.tree.leaves[b].depth.total_cmp(&job.tree.leaves[a].depth).then(a.cmp(&b)));
        let k = &job.inks;
        let papers = [mix3(k[0], k[1], q), mix3(k[1], k[2], q), mix3(k[2], k[3], q), mix3(k[3], k[4], q * 0.8 + sunny * 0.2), mix3(k[4], k[5], sunny)];
        let cut = Cut { seed: job.seed + 200 + id * 3, gap: 11.0, warp: 0.7, boil: 0.4, jitter: 0.7, turn: 0.001, dark: 0.4, pin: Some([c[0], c[1]]), zoom: job.zoom, relief: 6.0, ..Cut::default() };
        let r = l.r * u;
        st.sheet(papers[1], cut, |s| for &i in &mine {
            let (leaf0, p) = (&job.tree.leaves[i], v.px(job.pose.leaves[i]));
            if !(p[2] > 0.6) { continue; }
            let n = i as i64;
            let glow = ((p[0] - c[0]) * LAMP[0] + (p[1] - c[1]) * LAMP[1] * 1.3) / r;
            let bright = 0.44 + 0.34 * glow + 0.2 * (sunny - 0.5) - 0.42 * (leaf0.depth - 0.3) + (hash(n, 72) - 0.5) * 0.4;
            let a = TAU / 4.0 - push * 0.9 + (hash(n, 73) - 0.5) * 1.5 + 0.16 * (self.state.t * 7.0 + n as f64).sin() * (0.3 + wind);
            leaf(s, [p[0], p[1]], a, long * (0.75 + 0.5 * hash(n, 74)), 0.3, (hash(n, 75) - 0.5) * 0.4, false, papers[(clamp01(bright) * 4.99) as usize], 1.0 + 8.0 * (1.0 - leaf0.depth) * hash(n, 76));
        });
    }

    /// A pine is a stack of fringed skirts, each made of a few drooping boughs
    fn boughs(&self, st: &mut Stack, job: &Job) {
        let (v, tree) = (&self.view, job.tree);
        let k = &job.inks;
        let t = self.state.t;
        // The crown's real outline, both sides, at every level
        let low = tree.leaves.iter().map(|l| l.p[1]).fold(f64::MAX, f64::min).min(tree.base[1] + tree.height * 0.9);
        let high = tree.base[1] + tree.height;
        let tall = high - low;
        if tree.leaves.is_empty() || tall < 0.1 { return; }
        let n = (tall / 0.62).clamp(6.0, 13.0) as usize;
        let mut out = vec![[0.0f64; 2]; n];
        for l in &tree.leaves {
            let level = ((l.p[1] - low) / tall * n as f64).clamp(0.0, n as f64 - 1.0) as usize;
            let x = dot(sub(l.p, tree.base), self.plan.r);
            let side = (x > 0.0) as usize;
            out[level][side] = out[level][side].max(x.abs());
        }
        // The stem leans; each skirt goes where the nearest masses went
        let moved = |y: f64| {
            let mut sum = ([0.0; 3], 1e-6);
            for (a, b) in tree.lobes.iter().zip(&job.pose.lobes) { let w = 1.0 / (0.05 + ((a.c[1] - y) / tall).powi(2) * 60.0); sum = (add(sum.0, mul(sub(b.c, a.c), w)), sum.1 + w); }
            mul(sum.0, 1.0 / sum.1)
        };
        let stem = |y: f64| {
            let i = (1..tree.pos.len()).filter(|&i| tree.radius[i] > 0.0).min_by(|&a, &b| {
                let far = |i: usize| (tree.pos[i][1] - y).abs() + 0.6 * (tree.pos[i][0] - tree.base[0]).hypot(tree.pos[i][2] - tree.base[2]);
                far(a).total_cmp(&far(b))
            }).unwrap_or(0);
            [tree.pos[i][0], y, tree.pos[i][2]]
        };
        let fine = tall / n as f64 * self.plan.open.unit(self.plan.open.px(tree.base)[2].max(1.0)) > 95.0 * st.k;
        for level in 0..n {
            let y = low + (level as f64 + 1.25) / n as f64 * tall;
            let up = level as f64 / n as f64;
            let seed = job.seed + 200 + level as i64;
            // Skirts never shrink to nothing, and shrink smoothly to the top
            let near = |i: usize, side: usize| out[i][side].max(0.12 * tall * (1.0 - i as f64 / n as f64));
            let most = |side: usize| out.iter().map(|o| o[side]).fold(0.3, f64::max);
            let width = [0, 1].map(|side| { let a = near(level, side); let b = near((level + 1).min(n - 1), side); let c = near(level.saturating_sub(1), side); ((a * 2.0 + b + c) / 4.0 * 1.08).min(most(side) * (1.03 - up).powf(1.12) * 1.1) * (0.9 + 0.2 * hash(seed, 3)) });
            let hub3 = add(stem(y.min(high)), moved(y));
            let hub = v.px(hub3);
            if !(hub[2] > 0.8) { continue; }
            let u = v.unit(hub[2]);
            let drop = tall / n as f64 * (1.75 - 0.4 * up);
            let boughs = 9 - 2 * (up * 2.4) as i64;
            let cut = Cut { seed, gap: 12.0, warp: 1.0, boil: 0.5, jitter: 0.6, turn: 0.0012, dark: 0.46, pin: Some([hub[0], hub[1]]), zoom: job.zoom, relief: 9.0, ..Cut::default() };
            st.sheet(k[1], cut, |s| {
                // The top ends in a shoot
                if level + 1 == n {
                    let (tall, thin) = (0.95 * drop, 0.075 * drop);
                    let to = |x: f64, y: f64| [hub[0] + x * u, hub[1] - y * u];
                    for (x, h, tone) in [(-0.8, 0.5, 0.35), (0.8, 0.55, 0.15), (0.0, 1.0, 0.6)] {
                        s.ink(along(k, tone)).up(2.0 + 2.0 * h);
                        s.blade([to((x - 1.0) * thin, -0.4 * tall), to((x + 1.0) * thin, -0.4 * tall)], [to((x * 1.7 - 0.8) * thin, h * tall * 0.45), to((x * 1.7 + 0.8) * thin, h * tall * 0.45)], to(x * 2.6 * thin, h * tall), 2.0);
                    }
                }
                // From the sides to the middle, the middle ones on top
                let mut turns: Vec<i64> = (0..boughs).collect();
                turns.sort_by_key(|i| -(2 * i - boughs + 1).abs());
                for i in turns {
                    let x = (2 * i - boughs + 1) as f64 / (boughs - 1).max(1) as f64 + (hash(seed * 16 + i, 4) - 0.5) * 0.12;
                    let reach = width[(x > 0.0) as usize] * x.signum() * x.abs().powf(0.8);
                    let sway = 0.03 * (t * 2.6 + i as f64 * 1.3 + level as f64).sin() * (0.2 + self.state.gust);
                    let fall = drop * (0.62 + 0.5 * (1.0 - x.abs()) + 0.16 * hash(seed * 16 + i, 5));
                    // Toward the lamp is lighter; so is whatever comes toward us
                    let tone = clamp01(0.42 - 0.34 * x + 0.12 * (1.0 - x.abs()) + (hash(seed * 16 + i, 6) - 0.5) * 0.24 + 0.1 * up);
                    let ink = along(k, tone * 0.86);
                    let at = |q: f64, off: f64| { // along the bough, and off to its side
                        let (dx, dy) = (reach * q, -fall * q.powf(1.7) + 0.16 * drop * (q * std::f64::consts::PI).sin());
                        let (tx, ty) = (reach, -fall * 1.7 * q.max(0.05).powf(0.7) + 0.5 * drop * (q * std::f64::consts::PI).cos());
                        let l = tx.hypot(ty).max(1e-6);
                        [hub[0] + (dx - ty / l * off + sway * q) * u, hub[1] - (dy + tx / l * off) * u]
                    };
                    let long = (reach * reach + fall * fall).sqrt();
                    let half = |q: f64| 0.3 * drop * (0.35 + 0.9 * (std::f64::consts::PI * (q * 0.86 + 0.14)).sin());
                    let high = 3.0 + 7.0 * (1.0 - x.abs());
                    let steps = ((long * u / (15.0 * s.k)) as i64).clamp(7, 26);
                    for (side, shade) in [(1.0, 0.86), (-1.0, 1.08)] {
                        // One long side of the bough faces the lamp
                        s.ink(mul(ink, if side * x.signum() > 0.0 { shade } else { 2.0 - shade - 0.06 }));
                        s.up(high);
                        for j in 0..steps { let (a, b) = (j as f64 / steps as f64, (j + 1) as f64 / steps as f64); s.quad(at(a, 0.0), at(a, half(a) * 0.62 * side), at(b, half(b) * 0.62 * side), at(b, 0.0)); }
                        for j in 0..=steps {
                            let q = (j as f64 + 0.3 * hash(seed * 512 + i * 32 + j, 7)) / steps as f64;
                            let w = 0.62 / steps as f64;
                            let h = half(q.min(1.0)) * (1.05 + 0.45 * hash(seed * 512 + i * 32 + j, 8));
                            let sweep = 0.9 / steps as f64;
                            s.blade([at(q - w, half(q) * 0.4 * side), at(q + w, half(q) * 0.4 * side)], [at(q - w * 0.6 + sweep * 0.5, h * 0.7 * side), at(q + w * 0.6 + sweep * 0.5, h * 0.7 * side)], at(q + sweep * 1.3, h * 1.18 * side), 3.5);
                        }
                    }
                    // From nearby one can see needles on the bough, not only around it
                    if fine { for (row, off) in [(0, 0.5), (1, 0.12)] { for side in [1.0, -1.0] { for j in 0..steps {
                        let id = seed * 1024 + i * 128 + j * 4 + row * 2 + (side > 0.0) as i64;
                        let (q, w) = ((j as f64 + 0.5 * row as f64 + 0.4 * hash(id, 9)) / steps as f64, 0.5 / steps as f64);
                        let (h, sweep) = (half(q.min(1.0)) * (0.5 + 0.2 * hash(id, 10)), 0.8 / steps as f64);
                        s.ink(mul(ink, 0.9 + 0.22 * hash(id, 11) + if side * x.signum() > 0.0 { -0.04 } else { 0.03 })).up(high + 1.5 + 1.5 * row as f64);
                        let o = half(q.min(1.0)) * off;
                        s.blade([at(q - w, o * side), at(q + w, o * side)], [at(q - w * 0.6 + sweep * 0.5, (o + h * 0.6) * side), at(q + w * 0.6 + sweep * 0.5, (o + h * 0.6) * side)], at(q + sweep * 1.3, (o + h) * side), 2.5);
                    } } } }
                    s.ink(mul(ink, 0.74)).up(high + if fine { 3.0 } else { 0.0 });
                    let rib: Vec<P> = (0..6).map(|j| at(j as f64 / 5.4, 0.0)).collect();
                    s.ribbon(&rib, &[2.6, 2.2, 1.8, 1.4, 1.0, 0.5].map(|w| (w * 0.006 * u).max(0.5 * s.k * w / 2.6)), false);
                }
            });
        }
    }

    /// Leaves the gust has taken: behind the characters, or in front of them
    pub fn loose(&self, st: &mut Stack, front: bool, mine: f64) {
        let v = &self.view;
        let species = self.stage.trees().first().map_or(Species::Oak, |t| t.species);
        let inks = self.paints.leaves(species);
        let papers = [inks[4], if species == Species::Pine { inks[3] } else { self.paints.rust }, inks[5]];
        // Nothing huge across the lens
        let list: Vec<(&LooseLeaf, V3)> = self.state.loose.iter().map(|l| (l, v.px(l.p))).filter(|(_, p)| p[2] > 0.6 && (p[2] < mine) == front && (!front || p[2] > mine * 0.66)).collect();
        let cut = Cut { seed: 300 + front as i64, gap: if front { 26.0 } else { 16.0 }, blur: Some(if front { 16.0 } else { 10.0 }), warp: 0.6, dark: 0.26, jitter: 1.0, relief: 4.0, ..Cut::default() };
        st.sheet(papers[0], cut, |s| for (l, p) in list {
            let long = l.size * 2.7 * l.fade * v.unit(p[2]);
            if long > 3.0 * s.k { leaf(s, [p[0], p[1]], l.spin, long, 0.07 + 0.2 * l.tilt.cos().abs(), 0.5 * l.tilt.sin(), species == Species::Oak && self.state.frame != Frame::Wide && long > 60.0 * s.k, papers[l.seed.rem_euclid(3) as usize], 1.0 + 3.0 * (l.seed.rem_euclid(5) as f64) / 4.0); }
        });
    }
}

struct Job<'a> { tree: &'a Tree, pose: &'a TreePose, seed: i64, zoom: f64, /** meters from trunk to the widest mass */ reach: f64, inks: [V3; 6], close: bool, /** pixels per meter at the trunk */ unit: f64 }
