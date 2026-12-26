//! Everything that was there before the characters: torn sky, lamp, clouds, sea, and strips of hill with fringed grass.
use crate::land::Tri;
use crate::paints::{along, Paints};
use crate::stack::*;
use crate::view::*;
use arveni::model::{Amount, Cover, Moon, Time};
use g_core::*;

/// Big sheets lie still. Only their edges breathe a little.
const STILL: Cut = Cut { gap: 9.0, dark: 0.4, boil: 0.35, jitter: 0.3, turn: 0.0002, ..Cut::PLAIN };

/// One blade of grass: where it stands, its height and half its width, in meters. A flap is snipped out of the sheet it stands on.
pub struct Blade { pub x: f64, pub d: f64, pub h: f64, pub b: f64, pub lean: f64, pub i: i64, /** how far its tip stands up from the sheet */ pub rise: f64, pub flap: bool }

/// Far land comes out of the sea as a low cliff. Its ends would taper off for a long way, and a sliver of torn paper
/// is nothing but its pale edge: a line drawn across the picture, right through whoever stands there.
/// Each point says how near it is to such an end, 0 to 1. The pale edge fades out there. `level` is [`Stage::level`].
pub fn shore(land: &Headland, level: f64) -> Vec<(V3, f64)> {
    let (low, all) = (level + CLIFF * land.dist, &land.ridge);
    let (Some(from), Some(to)) = (all.iter().position(|p| p[1] > low), all.iter().rposition(|p| p[1] > low)) else { return Vec::new() };
    let end = |inside: usize, beyond: Option<&V3>| -> Vec<(V3, f64)> {
        let (a, Some(b)) = (all[inside], beyond) else { return Vec::new() };
        let top = mix3(a, *b, (a[1] - low) / (a[1] - b[1]).max(1e-9));
        let (az, out) = (top[0].atan2(-top[2]), if (b[0].atan2(-b[2])) < a[0].atan2(-a[2]) { -CLIFF } else { CLIFF });
        [(0.0, 0.0), (0.22, 0.3), (0.5, 0.95), (0.62, 1.5)].map(|(x, y)| { let az = az + out * x; ([az.sin() * land.dist, low - CLIFF * land.dist * y, -az.cos() * land.dist], 1.0) }).into()
    };
    let mut line = end(from, from.checked_sub(1).and_then(|i| all.get(i)));
    line.reverse();
    let az = |p: V3| p[0].atan2(-p[2]);
    let ends: Vec<f64> = [(from, from > 0), (to, to + 1 < all.len())].iter().filter(|e| e.1).map(|e| az(all[e.0])).collect();
    line.extend(all[from..=to].iter().map(|p| (*p, ends.iter().map(|e| 1.0 - smooth(0.0, 3.0 * CLIFF, (az(*p) - e).abs())).fold(0.0, f64::max))));
    line.extend(end(to, all.get(to + 1)));
    line
}
/// Height of that cliff, seen from the hill, in radians
const CLIFF: f64 = 0.02;

pub struct Scene<'a> { pub stage: &'a dyn Stage, pub paints: &'a Paints, pub view: View, pub plan: &'a Plan, pub state: &'a State, /** where shadows fall, on ground that shows them */ pub shadows: &'a [Tri] }

impl Scene<'_> {
    fn light(&self) -> [f64; 2] { let l = self.stage.sky().light; [l[0].atan2(-l[2]), clamp(l[1], -1.0, 1.0).asin()] }

    pub fn sky(&self, st: &mut Stack) {
        let (v, c, k) = (&self.view, self.paints, st.k);
        let [az0, el0] = self.light();
        // Grain is pinned to a point of the sky, so it stays put when the camera moves
        let pin = Some(v.sky(self.plan.open.yaw, 0.12));
        let still = Cut { pin, ..STILL };
        st.sheet(mul(c.sky[0], 0.88), Cut { seed: 1, gap: 0.0, warp: 0.0, ..still }, |s| { let (w, h) = (s.w, s.h); s.quad([-140.0, -140.0], [w + 140.0, -140.0], [w + 140.0, h * 0.8], [-140.0, h * 0.8]); });
        // Strips of torn paper. They rise toward the light; at night they arch over the moon like rings.
        let (arch, wide) = if c.lightbox { (0.42, 0.16) } else { (0.26, 0.4) };
        let ends = [0.68, 0.5, 0.39, 0.295, 0.215, 0.145, 0.078];
        let lines: Vec<Vec<P>> = ends.iter().enumerate().map(|(i, e)| {
            let n = i as f64 - 1.0;
            v.sweep(0.012, |az| e * (0.84 + arch * (-(az - az0).powi(2) / wide).exp()) + 0.02 * fbm(az * 5.0 + n * 13.0, n, 0.0) + 0.005 * noise(az * 30.0, n * 5.0, 0.0))
        }).collect();
        for (i, line) in lines.iter().enumerate() {
            let low = lines.get(i + 1).map_or(v.h, |l| lowest(l) + 46.0 * k).min(v.h * 1.05);
            let through = if c.behind && !c.lightbox { 0.1 + 0.08 * i as f64 } else { 0.0 };
            st.sheet(c.sky[i], Cut { seed: 1 + i as i64, gap: 13.0, blur: Some(13.0), torn: 1.0, warp: 3.0, through, ..still }, |s| s.under(line, low));
        }
        self.stars(st);
        self.lamp(st, [az0, el0]);
        for (i, cloud) in self.stage.sky().clouds.iter().enumerate() { self.cloud(st, cloud, i as i64); }
    }

    fn lamp(&self, st: &mut Stack, [az, el]: [f64; 2]) {
        let (v, c) = (&self.view, self.paints);
        let at = v.sky(az, el);
        if !(at[0].abs() < 4.0 * v.w && at[1].abs() < 4.0 * v.h) { return; }
        let pose = st.pose;
        let ring = move |s: &mut Stack, r: f64, i: i64| {
            // A disc that fills the picture is cut with as many snips as a large one needs
            let n = if r < 0.3 * v.h { 30 } else { 90 };
            let p: Vec<P> = (0..n).map(|j| { let u = j as f64 * 30.0 / n as f64; let a = u / 30.0 * TAU + (hash(pose, 60 + i) - 0.5) * 0.02; let q = r * (1.0 + 0.022 * noise(u * 0.9, i as f64 * 7.0, 0.0) * (30.0 / n as f64)); [at[0] + a.cos() * q, at[1] + a.sin() * q] }).collect();
            s.fan(&p);
        };
        let still = Cut { warp: 2.6, dark: 0.36, ..STILL };
        if !c.lightbox {
            // With the lamp behind the stack the sun is an opening too
            if c.behind { st.glow(48.0, 0.3, 19, |s| s.disc(at, 0.13 * v.foc, 0.13 * v.foc, 0.0, 40)); }
            for (i, (r, ink)) in [(0.118, c.halo), (0.092, c.sun), (0.066, c.core)].into_iter().enumerate() {
                let through = if c.behind { [0.3, 0.55, 0.9][i] } else { 0.0 };
                st.sheet(ink, Cut { seed: 20 + i as i64, through, ..still }, |s| ring(s, r * v.foc, i as i64));
            }
            return;
        }
        // The moon is an opening. Its light spills over the paper around it.
        st.glow(42.0, 0.34, 19, |s| s.disc(at, 0.1 * v.foc, 0.1 * v.foc, 0.0, 30));
        for (i, (r, ink)) in [(0.098, c.halo), (0.076, c.sun)].into_iter().enumerate() { st.sheet(ink, Cut { seed: 20 + i as i64, through: 0.45, dark: 0.3, ..still }, |s| ring(s, r * v.foc, i as i64)); }
        let r = 0.057 * v.foc;
        let full = self.stage.sky().moon == Moon::Full;
        st.sheet(c.core, Cut { seed: 22, through: 0.72, halo: 0.3, gap: 7.0, relief: 3.0, ..still }, |s| {
            if full {
                ring(s, r, 2);
                // Seas of the moon, pressed into the sheet
                for (x, y, q, squeeze) in [(-0.3, -0.28, 0.27, 0.8), (0.28, -0.08, 0.2, 1.1), (-0.08, 0.36, 0.23, 0.7), (0.4, 0.42, 0.11, 1.0), (-0.52, 0.2, 0.1, 1.0), (0.12, -0.55, 0.1, 0.9)] {
                    s.ink(mix3(c.core, c.sun, 0.62)).up(1.0).disc([at[0] + x * r, at[1] + y * r], q * r, q * r * squeeze, x * 3.0, 13);
                }
            } else {
                // Two arcs from horn to horn
                let arc = |k: f64, bulge: f64| { let a = mix(-1.35, 1.35, k); [at[0] - r * (a.cos() * bulge - 0.12 * a.sin()), at[1] + r * (a.sin() + 0.12 * a.cos() * bulge)] };
                for i in 0..20 { let (a, b) = (i as f64 / 20.0, (i + 1) as f64 / 20.0); s.quad(arc(a, 1.05), arc(b, 1.05), arc(b, 0.42), arc(a, 0.42)); }
            }
        });
    }

    /// Holes pricked and cut into the night, with the lamp behind them
    fn stars(&self, st: &mut Stack) {
        let (v, c, k) = (&self.view, self.paints, st.k);
        let stars = &self.stage.sky().stars;
        if stars.is_empty() { return; }
        let beat = st.pose / 3;
        let one = |s: &mut Stack, i: usize, big: bool| {
            let q = &stars[i];
            let p = v.sky(q.az, q.el);
            if !(p[0] > -20.0 && p[0] < v.w + 20.0 && p[1] > -20.0 && p[1] < v.h) { return; }
            let blink = 0.82 + 0.3 * hash(beat, i as i64 + 900);
            if big {
                let (r, turn) = ((5.0 + 6.5 * q.size) * k * blink, (q.seed - 0.5) * 0.7);
                let n = if q.seed > 0.45 { 4 } else { 5 };
                let thin = if n == 4 { 0.3 } else { 0.44 };
                let p: Vec<P> = (0..2 * n).map(|j| { let a = turn + j as f64 / (2 * n) as f64 * TAU - TAU / 4.0; let r = if j % 2 == 0 { r } else { r * thin }; [p[0] + a.cos() * r, p[1] + a.sin() * r] }).collect();
                s.ink(if q.seed > 0.7 { c.edge() } else { c.core }).fan(&p);
            } else {
                let r = (1.0 + 2.6 * q.size) * k * mix(1.0, blink, 0.6);
                s.ink(mix3(c.sky[4], if q.seed > 0.5 { c.edge() } else { c.core }, clamp01(0.5 + 1.1 * q.size))).disc(p, r, r, q.seed * 6.0, 6);
            }
        };
        let big = stars.partition_point(|s| s.size > 0.6);
        let open = Cut { gap: 0.0, dark: 0.0, warp: 0.2, boil: 0.0, jitter: 0.0, turn: 0.0, edge: 0.0, through: 1.0, ..STILL };
        st.sheet(c.core, Cut { seed: 12, blur: Some(3.0), halo: 0.35, ..open }, |s| for i in big..stars.len() { one(s, i, false); });
        st.sheet(c.core, Cut { seed: 13, blur: Some(7.0), halo: 0.9, ..open }, |s| for i in 0..big { one(s, i, true); });
    }

    fn cloud(&self, st: &mut Stack, cloud: &Cloud, i: i64) {
        let (v, c) = (&self.view, self.paints);
        let q = v.sky(cloud.az - self.state.t * 0.0016, cloud.el);
        let w = cloud.w * v.foc * 0.72;
        let h = (cloud.h * v.foc * 2.3).min(w * 0.42);
        if !(q[0].abs() < 4.0 * v.w) || w < 6.0 * st.k { return; }
        let through = if c.lightbox { 0.3 } else { 0.0 };
        let mut puff = |x: f64, y: f64, k: f64, ink: V3, seed: i64, gap: f64| st.sheet(ink, Cut { seed, gap, dark: 0.34, through, ..STILL }, |s| for j in 0..6 {
            let u = (j as f64 + 0.5) / 3.0 - 1.0;
            let r = (w / 6.4).max(h * (0.5 + 0.95 * hash(j, i + 90)) * (1.0 - 0.5 * u * u)) * k;
            let wide = clamp(w * 0.25 / r, 1.0, 1.7);
            let (cx, cy) = (q[0] + x + u * w * k * 0.8, q[1] + y + h * 0.5);
            // Round on top, nearly flat below, with soft corners
            let p: Vec<P> = (0..40).map(|a| { let (sn, cs) = (a as f64 / 40.0 * TAU).sin_cos(); let low = sn < 0.0; [cx + cs.signum() * cs.abs().powf(if low { 0.7 } else { 1.0 }) * r * wide, cy - if low { sn.signum() * sn.abs().powf(0.6) * h * 0.22 } else { sn * r * 1.05 }] }).collect();
            s.fan(&p);
        });
        puff(h * 0.7, -h * 0.34, 0.86, c.cloud_back, 30 + i * 2, 10.0);
        puff(0.0, 0.0, 1.0, c.cloud, 31 + i * 2, 7.0);
    }

    /// Fog is tracing paper. Each sheet is as high as the air is thick, so far ones end low in the sky, and what stands behind is pale and soft.
    pub fn mist(&self, st: &mut Stack, m: &Mist) {
        let (v, plan, c) = (&self.view, self.plan, self.paints);
        let i = plan.mist.iter().position(|o| o.d == m.d).unwrap_or(0) as i64;
        let away = m.d - plan.along(v.cam.eye);
        if away < 0.5 { return; }
        // It is drawn past the lens very slowly
        let drift = 0.09 * self.state.t * if i % 2 == 0 { 1.0 } else { -1.0 };
        let line = v.sweep(0.02, |az| {
            let x = az * away.min(90.0) + drift + i as f64 * 37.0;
            (12.0 / away * (1.0 + 0.16 * noise(x * 0.09, i as f64 * 5.0, 0.0) + 0.05 * noise(x * 0.31, i as f64 * 9.0, 2.0))).min(1.0).asin()
        });
        if line.len() < 2 { return; }
        let pin = Some(v.sky(plan.open.yaw, 0.1));
        st.sheet(c.milk, Cut { seed: 90 + i, gap: 9.0, blur: Some(10.0), dark: 0.16, edge: 0.8, warp: 1.2, veil: m.hide, pin, ..STILL }, |s| s.under(&line, v.h + 60.0 * s.k));
    }

    /// Sea or valley, with the headlands standing between the strips they belong to
    pub fn distance(&self, st: &mut Stack) {
        let (v, c, k, t) = (&self.view, self.paints, st.k, self.state.t);
        let film = &self.stage.film().place;
        let lands = self.stage.headlands();
        let [az0, _] = self.light();
        let pin = Some(v.sky(self.plan.open.yaw, 0.0));
        let drop = |dist: f64| ((v.cam.eye[1] - self.stage.level()) / dist * 0.94).atan();
        let mut deps = vec![0.0];
        deps.extend(lands.iter().map(|l| drop(l.dist)));
        let last = deps[deps.len() - 1];
        deps.extend([0.105, 0.16, 0.235, 0.33].iter().filter(|d| **d > last * 1.25));
        let sea = film.sea;
        // Behind the last strip fog hangs wherever it is that far away
        let mut mist = self.plan.mist.iter().filter(|m| m.row.is_none()).peekable();
        if self.horizon(st, Cut { pin, ..STILL }) { for m in mist { self.mist(st, m); } return; }
        let lines: Vec<Vec<P>> = deps.iter().enumerate().map(|(i, &dep)| {
            let size = 0.012 + dep * 0.34;
            if sea {
                let (amp, drift) = (if i > 0 { 0.0012 + dep * 0.045 } else { 0.0004 }, if i % 2 == 1 { 1.0 } else { -1.0 } * t * size * 0.22);
                return v.sweep((size / 7.0).min(0.012), |az| { let a = (az + drift) / size + i as f64 * 0.37; -dep + amp * ((a * TAU / 2.0).sin().abs() - 0.5) * (0.8 + 0.4 * noise(a.floor(), i as f64, 0.0)) });
            }
            // Without a sea there are hills behind the hills
            v.sweep(0.012, |az| -dep + (0.016 + dep * 0.16) * (0.35 + fbm(az * (5.5 - 7.0 * dep) + i as f64 * 5.3, i as f64 * 3.1, 1.0)))
        }).collect();
        for (i, line) in lines.iter().enumerate() {
            let (dep, seed) = (deps[i], i as i64);
            let far = (v.cam.eye[1] - self.stage.level()) / dep.max(1e-3);
            while let Some(m) = mist.next_if(|m| i > 0 && m.d > far) { self.mist(st, m); }
            let low = lines.get(i + 1).map_or(v.h + 60.0 * k, |l| lowest(l) + 34.0 * k);
            if sea { st.sheet(c.sea[i.min(6)], Cut { seed: 50 + seed, blur: Some(8.0), warp: 1.6, dark: 0.42, pin, ..STILL }, |s| s.under(line, low)); }
            else {
                let haze = mix3(c.sky[5], c.soil.map_or(c.hill[2], |e| e.lit[0]), clamp01(0.25 + 0.75 * i as f64 / (lines.len() - 1).max(1) as f64));
                st.sheet(haze, Cut { seed: 50 + seed, gap: 11.0, blur: Some(11.0), warp: 2.0, dark: 0.36, pin, ..STILL }, |s| s.under(line, low));
            }
            if sea && i > 0 { self.sparkles(st, i, dep, deps.get(i + 1).copied().unwrap_or(dep * 1.4), az0); }
            if let Some(land) = lands.get(i) {
                let ridge: Vec<(P, f32)> = shore(land, self.stage.level()).into_iter().map(|(p, end)| (v.px(p), end)).filter(|(q, _)| q[2] > 30.0).map(|(q, end)| { let p = [q[0], q[1]]; (p, end.max(self.near_a_head(p)) as f32) }).collect();
                let foot = lines.get(i + 1).map_or(v.h, |l| lowest(l) + 34.0 * k);
                if ridge.len() > 1 { st.sheet(c.far[i.min(2)], Cut { seed: 80 + seed, torn: 0.75, warp: 3.0, dark: 0.36, pin, ..STILL }, |s| for w in ridge.windows(2) {
                    let [(a, x), (b, y)] = [w[0], w[1]];
                    let (c, d) = ([a[0], foot.max(a[1])], [b[0], foot.max(b[1])]);
                    s.flap([(a, x), (b, y), (d, y)]);
                    s.flap([(a, x), (d, y), (c, x)]);
                }); }
            }
        }
        for m in mist { self.mist(st, m); }
    }

    /// 1 right behind somebody's head, 0 farther off. A pale line that ends there would look like a string tied to it.
    fn near_a_head(&self, p: P) -> f64 {
        self.state.actors.iter().map(|a| {
            let (m, t) = (self.view.px(a.middle), self.view.px(a.top));
            let (d, q) = ([t[0] - m[0], t[1] - m[1]], [p[0] - m[0], p[1] - m[1]]);
            let k = clamp01((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-6));
            let far = (q[0] - k * d[0]).hypot(q[1] - k * d[1]) / (a.scale * self.view.unit(m[2]));
            if far.is_finite() { 1.0 - smooth(0.6, 1.25, far) } else { 0.0 }
        }).fold(0.0, f64::max)
    }

    fn sparkles(&self, st: &mut Stack, i: usize, dep: f64, next: f64, az0: f64) {
        let (v, c, beat, n) = (&self.view, self.paints, st.pose / if self.paints.lightbox { 4 } else { 2 }, i as i64);
        // With the sun high up they are everywhere, not only on its path
        let high = self.stage.sky().time == Time::Day;
        let (mid, wide) = if high { (self.plan.open.yaw, 0.7) } else { (az0, 0.05 + dep * 0.45) };
        // Right behind a head they would look like whiskers
        let heads: Vec<[f64; 4]> = self.state.actors.iter().map(|a| { let b = face(a, v); let r = 0.45 * a.scale * v.unit(v.cam.depth(a.middle)); [b[0] - r, b[1] - r, b[2] + r, b[3] + r] }).collect();
        let lit = if c.lightbox { Cut { through: 0.8, halo: 0.4, blur: Some(4.0), ..STILL } } else { STILL };
        st.sheet(c.glint, Cut { seed: 65 + n, gap: 2.5, warp: 1.0, jitter: 0.8, ..lit }, |s| for j in 0..8 + n {
            let on = hash(j + beat * 3, n + 11);
            if on < 0.35 { continue; }
            let u = hash(j, n * 3 + 1) * 2.0 - 1.0;
            let d = dep + (0.25 + 0.6 * hash(j, n + 5)) * (next - dep);
            let q = v.sky(mid + u * if high { 1.0 } else { u.abs() } * wide, -d);
            if heads.iter().any(|b| q[0] > b[0] && q[0] < b[2] && q[1] > b[1] && q[1] < b[3]) { continue; }
            s.disc(q, (0.012 + dep * 0.09) * v.foc * (0.5 + on * 0.6), (0.0012 + dep * 0.011) * v.foc, 0.0, 12);
        });
    }

    /// The sheet a strip of hill is cut from. Anything else cut with it has the same grain in the same place.
    pub fn paper_of(&self, row: &Row) -> (V3, Cut) {
        let (plan, g) = (self.plan, self.plan.ground(self.stage, row.edge(0.0), 0.0));
        let pin = self.view.px(g);
        let i = plan.rows.iter().position(|r| r.d == row.d).unwrap_or(0);
        let ink = match (&self.paints.soil, plan.slabs.get(i)) { (Some(e), Some(s)) => (if s.dark { e.dark } else { e.lit })[s.odd as usize], _ => along(&self.paints.hill, row.hue) };
        // Thick card floats higher and throws a wide shadow
        let gap = if self.paints.soil.is_some_and(|e| e.core.is_some()) { 19.0 } else { 13.0 };
        let hot = if self.paints.behind { 0.75 } else { 0.0 };
        (ink, Cut { rim: 2.0, hot, seed: row.seed, pin: Some([pin[0], pin[1]]), zoom: clamp(plan.open.px(g)[2] / pin[2], 0.5, 2.0), gap, blur: Some(12.0), warp: 1.4, jitter: 0.4, turn: 0.0004, boil: 0.5, dark: 0.46, relief: 9.0, ..Cut::default() })
    }

    pub fn blade(&self, s: &mut Stack, q: Blade) {
        let (v, plan, stage, t) = (&self.view, self.plan, self.stage, self.state.t);
        let foot = plan.ground(stage, q.d, q.x);
        let h = q.h * stage.trample(self.state, foot[0], foot[2]).max(if q.flap { 0.7 } else { 0.0 });
        if h < 0.03 { return; }
        let w = stage.wind_at(foot, t);
        // How much the wind pushes sideways on the picture
        let bend = (dot(stage.wind_dir(), plan.r) * w * 0.95 + q.lean + 0.06 * (t * 6.0 + q.i as f64).sin()) * h;
        let at = |x: f64, y: f64| { let p = add(mad(foot, plan.r, x), [0.0, y, 0.0]); v.at(p) };
        let (low, thin, b) = if q.flap { (0.0, 0.22, q.b) } else { (-0.05, 1.0, q.b) };
        s.blade([at(-b * thin, low), at(b * thin, low)], [at(-b * 0.62 + bend * 0.32, h * 0.55), at(b * 0.62 + bend * 0.32, h * 0.55)], at(bend, h * (1.0 - (w * w * 0.18).min(0.35))), q.rise);
    }

    pub fn strip(&self, st: &mut Stack, i: usize) {
        let row = &self.plan.rows[i];
        let (v, plan, stage, c) = (&self.view, self.plan, self.stage, self.paints);
        let (e, k) = (v.cam.eye, st.k);
        let Some(g_draw::strips::Edge { lo, hi, line, side, .. }) = plan.edge(stage, v, row) else { return };
        let seed = row.seed;
        let (ink, base) = self.paper_of(row);
        // Grass on a plain has the color of the ground it stands on
        let own = |p: V3| if c.soil.is_none() { row.hue } else if stage.dark(p[0], p[2]) > 0.5 { 0.62 } else { 0.32 };
        st.sheet(ink, base, |s| {
            if c.soil.is_some() { self.floor(s, i, &line, &side); s.up(0.0); } else { s.under(&line, v.h + 60.0 * k); if c.behind { s.ink(mul(ink, 0.62)); self.shadow_on(s, Some(row)); s.ink(ink); } }
            // Tufts snipped out of the strip itself and bent up, so it is never just a flat color
            let (deep, grass) = (row.d - row.next, stage.cover() == Cover::Grass);
            s.up(if c.soil.is_some() { 6.0 } else { 0.0 });
            if deep > 0.25 && !row.plain && grass {
                let every = (row.wide * 7.0).max(0.4);
                let (tall, wide) = (row.tall.max(0.17), row.wide.max(0.1));
                let lanes = (deep / 0.7).ceil().clamp(1.0, 5.0) as i64;
                for i in (lo / every).floor() as i64..=(hi / every).ceil() as i64 { for lane in 0..lanes {
                    let j = i * 8 + lane;
                    if hash(j, seed + 20) > 0.55 { continue; }
                    let (x, u) = ((i as f64 + hash(j, seed + 21)) * every, (lane as f64 + hash(j, seed + 22)) / lanes as f64);
                    let d = row.d - deep * mix(0.1, 0.95, u);
                    if d < plan.along(e) + 0.6 || stage.trees().iter().any(|q| (x - plan.beside(q.base)).abs() < 0.35 + 3.2 * q.trunk_r && (d - plan.along(q.base)).abs() < 0.3 + 2.5 * q.trunk_r) { continue; }
                    let g = plan.ground(stage, d, x);
                    let high = stage.grows(g[0], g[2]);
                    if high <= 0.0 { continue; }
                    let (n, big) = (3 + (hash(j, seed + 26) * 3.0) as i64, 0.7 + 0.5 * hash(j, seed + 27));
                    let hue = own(g);
                    let ink = if c.soil.is_none() { ink } else { along(&c.hill, hue) };
                    let tone = if hash(j, seed + 23) < 0.6 { mix3(ink, along(&c.hill, hue - 0.17), 0.7) } else { mix3(ink, along(&c.hill, hue + 0.2), 0.6) };
                    for b in 0..n {
                        let q = (b as f64 + 0.5) / n as f64 * 2.0 - 1.0; // from one side of the tuft to the other
                        s.ink(mul(tone, 0.96 + 0.08 * hash(j * 8 + b, seed + 28)));
                        self.blade(s, Blade { x: x + q * wide * 0.9, d, h: high * tall * big * (1.0 - 0.42 * q * q) * (0.8 + 0.3 * hash(j * 8 + b, seed + 24)), b: wide * 0.42, lean: q * 0.62 + (hash(j * 8 + b, seed + 25) - 0.5) * 0.3, i: j, rise: 9.0, flap: true });
                    }
                } }
            }
            s.ink(ink);
            // Blades stand in clumps, high in the middle and leaning out at the sides, and no two are alike
            let (every, clump) = (row.wide * 0.52, row.wide * 4.2);
            for i in (lo / every).floor() as i64 - 1..=(hi / every).ceil() as i64 + 1 {
                let x = (i as f64 + 0.9 * hash(i, seed)) * every;
                let g = plan.ground(stage, row.edge(x), x);
                let high = stage.grows(g[0], g[2]);
                if high <= 0.0 { continue; }
                let n = (x / clump).floor();
                let q = clamp((x / clump - n - 0.5 - 0.45 * (hash(n as i64, seed + 11) - 0.5)) * 2.0, -1.0, 1.0);
                let patchy = clamp(0.66 + 0.75 * noise(x * 0.55, seed as f64, 0.0), 0.36, 1.0) * mix(0.7, 1.15, hash(n as i64, seed + 12));
                let h = high * row.tall * patchy * (1.0 - 0.62 * q * q) * (0.42 + 0.85 * hash(i, seed + 1).powf(1.3));
                let tone = hash(i, seed + 3);
                let hue = own(g);
                let ink = if c.soil.is_none() { ink } else { along(&c.hill, hue) };
                s.ink(if tone < 0.26 { mix3(ink, along(&c.hill, hue - 0.17), 0.4) } else if tone > 0.86 { mul(ink, 0.94) } else { ink });
                self.blade(s, Blade { x, d: row.edge(x), h, b: row.wide * mix(0.26, 0.6, hash(i, seed + 13)), lean: q * 0.5 + (hash(i, seed + 2) - 0.5) * 0.55, i, rise: 3.0 + 7.0 * hash(i, seed + 4), flap: false });
            }
        });
        if !row.plain { self.flowers(st, row, lo, hi); }
    }

    /// A flower stays for the whole shot, so its place must be good at every moment: not under anybody's feet, not across a face,
    /// not stabbed by the grass in front of it, and not so near that it fills the picture
    fn room(&self, row: &Row, x: f64, d: f64, h: f64, r: f64) -> bool {
        let top = add(self.plan.ground(self.stage, d, x), [0.0, h, 0.0]);
        self.plan.seen.iter().step_by(2).all(|s| {
            let (v, ex, ez) = (&s.view, self.plan.beside(s.view.cam.eye), self.plan.along(s.view.cam.eye));
            if s.who.iter().any(|w| (x - w.0).abs() < 0.3 + 0.55 * w.2 && (d - w.1).abs() < 0.3 + 0.7 * w.2) { return false; }
            let (q, near) = (v.at(top), v.unit(d - ez) * r);
            if d - ez < 0.7 || !(q[0] > -near && q[0] < v.w + near && q[1] < v.h + near) { return true; }
            let clear = row.over == 0.0 || row.next - ez < 0.7 || {
                let g = self.plan.ground(self.stage, row.next, ex + (x - ex) * (row.next - ez) / (d - ez));
                q[1] + 0.6 * near < v.at(add(g, [0.0, 0.8 * row.over, 0.0]))[1]
            };
            clear && near < 0.036 * v.h && s.who.iter().all(|w| d > w.1 || q[0] < w.3[0] - near || q[0] > w.3[2] + near || q[1] < w.3[1] - near || q[1] > w.3[3] + near)
        })
    }

    fn flowers(&self, st: &mut Stack, row: &Row, lo: f64, hi: f64) {
        let many = match self.stage.film().place.flowers { Amount::None => return, Amount::Few => 0.5, Amount::Some => 1.0, Amount::Many => 1.9 };
        let (v, plan, stage, c, t, seed) = (&self.view, self.plan, self.stage, self.paints, self.state.t, row.seed);
        let every = 1.25 / many;
        // Each row starts elsewhere, or flowers of many rows would line up
        let shift = (plan.rows.iter().position(|r| r.seed == seed).unwrap_or(0) as f64 * 0.618).fract();
        // As many to a square meter on narrow strips as on wide ones
        let deep = row.d - row.next;
        let likely = clamp(deep / 2.4, 0.12, 0.7);
        let wind = stage.wind_dir();
        let trunk = |x: f64, d: f64| stage.trees().iter().any(|q| (x - plan.beside(q.base)).abs() < 0.25 + 2.0 * q.trunk_r && (d - plan.along(q.base)).abs() < 1.2);
        let size = (row.tall / 0.27).clamp(0.6, 1.0);
        let room = |x: f64, d: f64, h: f64| !trunk(x, d) && self.room(row, x, d, h, 0.09 * size);
        st.sheet(c.petals[0], Cut { seed: seed + 41, gap: 5.0, warp: 0.8, relief: 5.0, ..Cut::default() }, |s| for i in (lo / every).floor() as i64..=(hi / every).ceil() as i64 {
            if hash(i, seed + 9) > likely { continue; }
            let x = (i as f64 + shift + 0.6 * hash(i, seed + 5)) * every;
            // Some along the edge, the others lower and further inside
            let inside = (hash(i, seed + 10) * 1.7 - 0.7).max(0.0);
            let d = row.d - deep * 0.85 * inside;
            let away = d - plan.along(v.cam.eye);
            let h = (0.24 + 0.2 * hash(i, seed + 6)) * size * if inside > 0.0 { 0.8 } else { 1.0 };
            let g = plan.ground(stage, d, x);
            if away < 0.8 || stage.grows(g[0], g[2]) <= 0.0 || !room(x, d, h) { continue; }
            let unit = v.unit(away);
            let w = stage.wind_at(g, t);
            let (a, b) = (v.at(add(g, [0.0, -0.05, 0.0])), v.at(add(mad(g, wind, w * h * 0.6), [0.0, h, 0.0])));
            let u = unit * size;
            s.ink(mix3(along(&c.hill, row.hue + 0.25), c.leaf[2], 0.35)).up(0.5).ribbon(&[a, [a[0] * 0.6 + b[0] * 0.4, (a[1] + b[1]) / 2.0], b], &[0.014 * u, 0.012 * u, 0.01 * u], false);
            let petal = c.petals[(hash(i, seed + 7) >= 0.6) as usize];
            for j in 0..5 {
                let (a, r) = (j as f64 / 5.0 * TAU + i as f64 + 0.12 * (t * 4.0 + i as f64).sin(), 0.055 * u);
                s.ink(if j % 2 == 0 { petal } else { mul(petal, 0.95) }).up(2.0 + 0.9 * j as f64).disc([b[0] + a.cos() * r, b[1] + a.sin() * r * 0.92], 0.05 * u, 0.034 * u, a, 10);
            }
            s.ink(c.pistil).up(8.0).disc(b, 0.032 * u, 0.032 * u, 0.0, 10);
        });
    }
}
