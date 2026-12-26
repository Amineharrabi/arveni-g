//! Where it plays: as little as it takes. One line for the ground, a few blades where somebody stands, a circle for the sun, and at night a wash that leaves out the moon.
use crate::hand::*;
use arveni::model::{Amount, LandForm, Time};
use g_core::*;
use g_draw::*;

/// Some blades that grow out of one spot, or a flower
struct Tuft { p: V3, r: [f64; 3], blades: usize }
/// What grows in a shot, and where. Decided once, from what the whole shot shows, so nothing comes or goes while it plays.
pub struct Growth { shot: usize, tufts: Vec<Tuft>, flowers: Vec<Tuft>, waves: Vec<Vec<V3>> }
impl Growth {
    pub fn fits(&self, shot: usize) -> bool { self.shot == shot }
    pub fn new(stage: &dyn Stage, shot: usize) -> Growth {
        let mut out = Growth { shot, tufts: vec![], flowers: vec![], waves: vec![] };
        let film = stage.film();
        let Some(s) = film.shots.get(shot).filter(|_| film.place.page.is_none() && stage.plain().is_none()) else { return out };
        let ground = |x: f64, z: f64| [x, stage.height(x, z), z];
        let moments: Vec<State> = [0.0, 0.25, 0.5, 0.75, 0.99].iter().map(|k| stage.at(s.start + s.dur * k)).collect();
        let feet: Vec<V3> = moments.iter().flat_map(|m| m.actors.iter().map(|a| a.root)).collect();
        // Whatever stands in the picture, and how close to it something may grow
        let spots: Vec<(V3, f64)> = moments.iter().flat_map(|m| m.actors.iter().map(|a| (a.root, 0.35 * a.scale))).chain(stage.trees().iter().map(|t| (t.base, 0.8 * t.trunk_r))).collect();
        let dist = |p: V3, q: V3| (p[0] - q[0]).hypot(p[2] - q[2]);
        let seed = film.seed as i64 * 17 + shot as i64 * 5;
        let mut r = Rng::new(seed + 3);
        let mut places: Vec<(V3, [f64; 3])> = Vec::new();
        for _ in 0..90 { for (c, near) in &spots {
            let (a, d) = (r.next() * TAU, near + 1.5 * r.next());
            let (more, p) = ([r.next(), r.next(), r.next()], ground(c[0] + a.cos() * d, c[2] + a.sin() * d));
            places.push((p, more));
        } }
        places.extend(stage.scatter(shot, 60, seed, 1.6, 9.0).into_iter().take(12).map(|q| (ground(q[0], q[1]), [q[2], q[3], q[4]])));
        let seen = |p: V3| moments.iter().any(|m| { let q = m.cam.project(p); q[2] > 0.4 && q[0].abs() < 1.05 && q[1].abs() < 1.1 });
        // Nobody wants a blade of grass in front of their face
        let covers = |p: V3| moments.iter().any(|m| { let q = m.cam.project(add(p, [0.0, 0.15, 0.0])); m.actors.iter().any(|a| {
            let (low, top) = (m.cam.project(a.root), m.cam.project(a.top));
            q[2] < low[2] + 0.1 * a.scale && q[1] < top[1] + 0.1 && q[1] > low[1] - 0.12 && (q[0] - low[0]).abs() < 0.75 * (top[1] - low[1]).abs() / m.cam.aspect
        }) });
        for (p, more) in places {
            if stage.grows(p[0], p[2]) < 0.25 || !seen(p) || covers(p) { continue; }
            let free = |list: &[Tuft], gap: f64| list.iter().all(|t| dist(t.p, p) > gap);
            if out.tufts.len() < 9 && free(&out.tufts, 0.7) && more[0] < 0.6 { out.tufts.push(Tuft { p, r: more, blades: 3 + (more[1] * 2.99) as usize }); }
            else if out.flowers.len() < match film.place.flowers { Amount::None => 0, Amount::Few => 3, Amount::Some => 6, Amount::Many => 12 } && free(&out.flowers, 0.35) && free(&out.tufts, 0.2) { out.flowers.push(Tuft { p, r: more, blades: 0 }); }
        }
        // Wind writes on sand and snow, but only two or three lines of it are worth repeating, always side by side
        if let Some(w) = stage.ripples() {
            for (i, c) in feet.iter().take(3).enumerate() {
                let r = |n: i64| hash(i as i64 * 11 + n, seed);
                let (side, near) = (if r(0) < 0.5 { -1.0 } else { 1.0 }, 0.5 + 1.2 * r(1));
                for j in 0..2 + (r(2) * 1.99) as usize {
                    let (from, long) = (side * (0.7 + 0.8 * r(3)) + 0.5 * r(4 + j as i64), 0.6 + 0.9 * r(8 + j as i64));
                    let off = near + j as f64 * (0.22 + 0.2 * r(6));
                    out.waves.push((0..=10).map(|n| { let v = n as f64 / 10.0; let (a, b) = (from + long * (v - 0.5), off + 0.05 * (v * 4.0 + r(7) * 6.0).sin()); ground(c[0] - w.across[2] * a + w.across[0] * b, c[2] + w.across[0] * a + w.across[2] * b) }).collect());
                }
            }
        }
        out
    }
}

pub struct Place<'a> { pub stage: &'a dyn Stage, pub state: &'a State, pub growth: &'a Growth }
impl Place<'_> {
    /// Everything in the sky and beyond the ground. It has no depth, so whatever stands in the picture hides it.
    pub fn far(&self, hand: &mut Hand) {
        let (sky, k) = (self.stage.sky(), hand.k);
        let night = sky.time == Time::Night;
        let [az, el] = [sky.light[0].atan2(-sky.light[2]), clamp(sky.light[1], -1.0, 1.0).asin()];
        if !night {
            // The sun is one round stroke that doesn't close
            let r: f64 = 0.068;
            let line: Vec<Dot> = (0..=110).map(|i| {
                let v = i as f64 / 110.0;
                let a = 2.2 + v * TAU * 330.0 / 360.0;
                let out = r * (1.0 + 0.025 * (a * 2.0 + 1.0).sin() + 0.03 * v);
                let at = hand.view.sky(az + a.sin() * out / el.cos(), el + a.cos() * out);
                let long = v * TAU * r * hand.view.foc;
                Dot { load: mix(0.92, 0.22, v), place: [0.0, long], ..Dot::new(at, 1.0) }
            }).filter(|d| d.at[0].is_finite()).collect();
            let wide = (0.17 * r * hand.view.foc).max(3.0 * k);
            let n = line.len().max(1) as f64;
            let line = line.into_iter().enumerate().map(|(i, d)| { let v = i as f64 / n; Dot { wide: wide * mix(0.55, 1.0, smooth(0.0, 0.1, v)) * mix(1.0, 0.45, smooth(0.35, 1.0, v)), ..d } }).collect();
            hand.line(2e3, line, false, Way { tool: Tool::Dry, ink: 0.42 * (1.0 - 0.6 * hand.fog), seed: 3.0, ..Way::default() });
        } else {
            for (i, s) in sky.stars.iter().take(12).enumerate() {
                let at = hand.view.sky(s.az, s.el);
                if at[0].is_finite() { hand.line(2e3, vec![Dot::new(at, mix(3.0, 6.5, s.size) * k)], false, Way { tool: Tool::Blank, ink: 1.0, seed: i as f64, gap: 3.0, ..Way::default() }); }
            }
        }
        for (i, c) in sky.clouds.iter().filter(|c| c.w > 0.07).take(2).enumerate() {
            // One line over its humps, open below
            let n = 40;
            let line: Vec<Dot> = (0..=n).map(|j| {
                let v = j as f64 / n as f64;
                let hump = (v * 3.0 * std::f64::consts::PI + c.seed).sin().abs().powf(0.6);
                let up = (v * std::f64::consts::PI).sin().powf(0.7);
                let at = hand.view.sky(c.az + c.w * (2.0 * v - 1.0) * 1.1, c.el + c.h * (1.5 * up * (0.55 + 0.45 * hump) - 0.4));
                Dot { load: mix(0.75, 0.4, v), place: [0.0, 0.0], ..Dot::new(at, mix(2.0, 5.0, hump * up) * k * smooth(0.0, 0.1, v.min(1.0 - v))) }
            }).filter(|d| d.at[0].is_finite()).collect();
            hand.line(1.9e3, line, false, Way { ink: if night { 0.6 } else { 0.32 } * (1.0 - 0.8 * hand.fog), seed: 11.0 + i as f64, ..Way::default() });
        }
        if self.stage.film().place.sea { self.sea(hand, az, night); }
    }
    /// A few sweeps of a dry brush where the light lies on the water
    fn sea(&self, hand: &mut Hand, az: f64, night: bool) {
        let k = hand.k;
        let eye = hand.view.cam.eye;
        let deep = (eye[1] - self.stage.level()).max(0.5);
        for i in 0..7 {
            let r = |n: i64| hash(i, 40 + n);
            // From just below the horizon toward us, wider and longer the nearer they are
            let near = (i as f64 + 0.3 * r(0)) / 7.0;
            let dist = deep / (0.006 + 0.075 * near * near);
            if self.stage.shore(eye[0] + az.sin() * dist).is_none_or(|z| eye[2] - az.cos() * dist > z) { continue; }
            let breath = 0.85 + 0.15 * (self.state.t * 0.9 + r(1) * TAU).sin();
            let (mid, half) = (az + (r(2) - 0.5) * 0.09, (0.035 + 0.05 * near * r(3) + 0.02 * r(4)) * breath);
            let line: Vec<Dot> = (0..=16).filter_map(|j| {
                let v = j as f64 / 16.0;
                let a = mid + half * (2.0 * v - 1.0);
                let q = hand.view.px([eye[0] + a.sin() * dist, self.stage.level(), eye[2] - a.cos() * dist]);
                q[0].is_finite().then(|| Dot { z: q[2], load: mix(0.62, 0.3, v), place: [0.0, a * dist], ..Dot::new([q[0], q[1] + 1.2 * k * (v * 5.0 + r(5) * 9.0).sin()], mix(1.6, 6.0, near) * k * (v * std::f64::consts::PI).sin().max(0.0).powf(0.4)) })
            }).collect();
            hand.line(1e3, line, false, Way { tool: if night { Tool::Blank } else { Tool::Dry }, ink: if night { 1.0 } else { 0.4 } * (1.0 - hand.fog), seed: i as f64, ..Way::default() });
        }
    }

    /// The one line that the ground is. `edges` are the lines where it turns away from us.
    pub fn ground(&self, hand: &mut Hand, edges: &[Chain]) {
        let (stage, state, k, w) = (self.stage, self.state, hand.k, hand.view.w);
        // It is only drawn around whoever stands on it
        let mut marks: Vec<f64> = stage.trees().iter().map(|t| t.base).chain(state.actors.get(state.focus).map(|a| a.root)).map(|p| hand.view.at(p)[0]).filter(|x| x.is_finite() && *x > -0.2 * w && *x < 1.2 * w).collect();
        if marks.is_empty() { marks.push(0.62 * w); }
        let near = |x: f64| marks.iter().map(|m| smooth(0.27 * w, 0.1 * w, (x - m).abs())).fold(0.0, f64::max);
        for (i, c) in edges.iter().enumerate() {
            for run in c.runs() {
                let dots: Vec<Dot> = run.spots.iter().map(|q| {
                    let press = 0.75 + 0.6 * noise(q.p[0] * 0.5, q.p[2] * 0.5, 7.0) + 0.25 * noise(q.p[0] * 2.3, q.p[2] * 2.3, 1.0);
                    let on = near(q.at[0]) * q.there(30.0, 80.0);
                    q.dot(5.0 * k * press.max(0.1) * on, 0.35 + 0.35 * on + 0.15 * noise(q.p[0] * 0.4, q.p[2] * 0.4, 20.0))
                }).collect();
                let z = run.spots.iter().map(|q| q.z).fold(0.0, f64::max);
                hand.line(z, dots, false, Way { ink: 0.72 * hand.thin(z), who: c.who, seed: i as f64 * 0.37 % 1.0, ..Way::default() });
            }
        }
        if matches!(stage.film().place.land.form, LandForm::Flat | LandForm::Dunes) {
            let flat = stage.film().place.land.form == LandForm::Flat;
            let from = hash(stage.film().seed as i64, 5);
            let line = hand.view.sweep(0.01, |_| 0.0);
            let n = line.len().max(2);
            // Always between the same two points of the world, and never from one side of the picture to the other
            let dots: Vec<Dot> = line.iter().enumerate().map(|(i, p)| { let on = near(p[0]) * if flat { 1.0 } else { 0.5 }; Dot { load: 0.35 + 0.3 * on, place: [from, i as f64 / n as f64], ..Dot::new(*p, 3.0 * k * on) } }).collect();
            hand.line(1.5e3, dots, false, Way { ink: 0.34 * (1.0 - hand.fog), seed: from, ..Way::default() });
        }
        for (i, line) in self.growth.waves.iter().enumerate() {
            let dots: Vec<Dot> = hand.along(line, &vec![0.01; line.len()]).into_iter().map(|(d, v)| Dot { wide: 4.0 * k * (v * std::f64::consts::PI).sin().powf(0.7) * (1.0 - 0.4 * v), load: mix(0.75, 0.3, v), ..d }).collect();
            let z = dots.iter().map(|d| d.z).sum::<f64>() / dots.len().max(1) as f64;
            hand.line(z, dots, false, Way { ink: 0.26 * hand.thin(z), seed: i as f64 * 0.13, ..Way::default() });
        }
    }
    /// One pale sweep below everybody, so that nobody hangs in the air. The only shadow there is.
    pub fn rest(&self, hand: &mut Hand) {
        let state = self.state;
        let bodies = state.actors.iter().map(|a| (a.root, a.scale, &a.patches)).chain(state.props.iter().filter(|h| h.mode != PropMode::Worn && h.owner.is_none()).map(|h| (h.p, h.scale, &h.patches)));
        for (i, (root, scale, patches)) in bodies.enumerate() {
            let view = hand.view;
            let floor = |p: V3| [p[0], self.stage.height(p[0], p[2]), p[2]];
            let low = patches.iter().flat_map(|p| &p.p).map(|p| p[1] - self.stage.height(p[0], p[2])).fold(f64::MAX, f64::min);
            let on = smooth(0.5 * scale, 0.02 * scale, low);
            if on <= 0.0 { continue; }
            // As wide as what of it is close to the ground, all of it together, so that one foot more or less makes no difference
            let (mut sum, mut mid, mut square) = (1e-9, 0.0, 0.0);
            for p in patches.iter().flat_map(|p| &p.p) {
                let (w, x) = (smooth(low + 0.7 * scale, low, p[1] - self.stage.height(p[0], p[2])), dot(sub(*p, root), view.cam.r));
                (sum, mid, square) = (sum + w, mid + w * x, square + w * x * x);
            }
            mid /= sum;
            let half = 2.1 * (square / sum - mid * mid).max(0.0).sqrt() + 0.03 * scale;
            // A little further away from the light
            mid -= 0.12 * half * dot(self.stage.sky().key, view.cam.r).signum();
            let line: Vec<V3> = (0..=12).map(|j| floor(mad(root, view.cam.r, mid + half * (j as f64 / 6.0 - 1.0)))).collect();
            let wide = 0.1 * half.min(scale);
            let dots: Vec<Dot> = hand.along(&line, &vec![wide; line.len()]).into_iter().map(|(d, v)| Dot { at: [d.at[0], d.at[1] + 0.3 * d.wide], wide: 2.0 * d.wide * (v * std::f64::consts::PI).sin().max(0.0).powf(0.35), load: mix(0.62, 0.36, v), place: [i as f64, half * (2.0 * v - 1.0)], ..d }).collect();
            let z = view.cam.depth(root);
            hand.line(z + scale, dots, false, Way { tool: Tool::Dry, ink: 0.22 * on * hand.thin(z), seed: i as f64 * 0.31, gap: 3.0, ..Way::default() });
        }
    }
    /// Blades and flowers
    pub fn growth(&self, hand: &mut Hand) {
        let (stage, state, k) = (self.stage, self.state, hand.k);
        let tall = if stage.film().place.long_grass { 0.46 } else { 0.24 } * if stage.film().place.land.form == LandForm::Flat { 0.7 } else { 1.0 };
        for (i, t) in self.growth.tufts.iter().enumerate() {
            let z = hand.view.cam.depth(t.p);
            if z < 0.5 { continue; }
            let unit = hand.view.unit(z);
            let up = stage.trample(state, t.p[0], t.p[2]);
            // Nothing towers over the picture, however near it is to the lens
            let high = (tall * (0.7 + 0.6 * t.r[2])).min(0.2 * hand.view.h / unit);
            let blow = mul(stage.wind_dir(), 0.9 * stage.wind_at(t.p, state.t));
            for b in 0..t.blades {
                let r = |n: i64| hash(b as i64 * 7 + n, i as i64 + 90);
                // All of them lean over to one side, and one is much longer than the rest
                let fan = (b as f64 + 0.5) / t.blades as f64 * 1.7 - 0.85 + 0.6 * (r(0) - 0.5) + 0.7 * (t.r[0] / 0.6 - 0.5);
                let (h, root) = (high * if b == (t.r[2] * t.blades as f64) as usize { 1.35 } else { 0.45 + 0.45 * r(1) } * (1.0 - 0.2 * fan.abs()) * mix(0.35, 1.0, up), mad(t.p, hand.view.cam.r, 0.05 * fan * high));
                let lean = add(mul(hand.view.cam.r, 0.75 * fan + mix(0.5 * fan.signum(), 0.0, up)), blow);
                let line: Vec<V3> = (0..=5).map(|j| { let v = j as f64 / 5.0; add(add(root, [0.0, h * v * (1.0 - 0.28 * v * v * lean[0].abs().min(1.2)), 0.0]), mul(lean, h * (0.25 * v + 0.6 * v * v * v))) }).collect();
                let wide = clamp(0.012 * unit, 1.4 * k, 7.0 * k) * (0.7 + 0.6 * r(2));
                let dots: Vec<Dot> = hand.along(&line, &vec![0.01; line.len()]).into_iter().map(|(d, v)| Dot { wide: wide * (0.45 + 1.5 * v * (1.0 - v) + 0.2 * (1.0 - v)) * (1.0 - v.powi(4)), load: mix(1.0, 0.45, v), ..d }).collect();
                hand.line(z, dots, false, Way { tool: Tool::Flick, ink: mix(0.45, 0.85, r(3)) * hand.thin(z), seed: r(4), gap: 3.0, ..Way::default() });
            }
        }
        for (i, t) in self.growth.flowers.iter().enumerate() {
            let p = add(t.p, [0.0, tall * (0.3 + 0.5 * t.r[1]) * mix(0.3, 1.0, stage.trample(state, t.p[0], t.p[2])), 0.0]);
            let q = hand.view.px(p);
            if !(q[0].is_finite() && q[2] > 0.6) { continue; }
            // A stem in one flick, and on it a few wet dabs that open toward one side. Petals in a ring would be a sign for a flower, not one that somebody saw.
            let r = clamp(0.036 * hand.view.unit(q[2]), 3.0 * k, 14.0 * k);
            let h = |n: i64| hash(n, i as i64 + 7);
            let low = hand.view.px(t.p);
            let (lean, ink) = (1.2 * (h(0) - 0.5), hand.thin(q[2]));
            if low[0].is_finite() {
                let line = (0..=6).map(|j| { let v = j as f64 / 6.0; Dot { z: q[2], load: mix(0.5, 0.9, v), ..Dot::new([mix(low[0], q[0], v * v * (1.5 - 0.5 * v)), mix(low[1], q[1], v)], (0.2 * r).clamp(1.0 * k, 2.6 * k) * mix(0.5, 1.0, v)) } }).collect();
                hand.line(q[2], line, false, Way { tool: Tool::Flick, ink: 0.6 * ink, seed: h(1), gap: 2.0, ..Way::default() });
            }
            let petals = 3 + (t.r[2] * 2.99) as i64;
            for j in 0..petals {
                let p = |n: i64| hash(j * 5 + n, i as i64 + 71);
                let a = lean + (j as f64 / (petals - 1) as f64 - 0.5) * 2.3 + 0.4 * (p(0) - 0.5);
                let long = r * mix(0.8, 1.35, p(1));
                let dots = (0..=3).map(|n| { let v = n as f64 / 3.0; Dot { z: q[2], load: mix(0.9, 1.1, v), ..Dot::new([q[0] + a.sin() * long * v, q[1] - a.cos() * long * v], long * mix(0.12, 0.62, v)) } }).collect();
                hand.line(q[2] - 0.001 * (1 + j) as f64, dots, false, Way { tool: Tool::Dab, ink: mix(0.14, 0.5, p(2) * p(2)) * ink, seed: p(3), gap: 2.0, ..Way::default() });
            }
            hand.line(q[2] - 0.01, vec![Dot { z: q[2], ..Dot::new([q[0], q[1]], 0.42 * r) }], false, Way { tool: Tool::Flat, ink: 0.85 * ink, gap: 2.0, ..Way::default() });
        }
        // Leaves in the air
        for l in &state.loose {
            let q = hand.view.px(l.p);
            if !(q[0].is_finite() && q[2] > 0.4) { continue; }
            let r = (0.5 * l.size * hand.view.unit(q[2])).clamp(1.5 * k, 12.0 * k);
            let (s, c) = l.spin.sin_cos();
            let dots = [-1.0, 0.0, 1.0].map(|v: f64| Dot { z: q[2], ..Dot::new([q[0] + c * r * v, q[1] + s * r * v], r * mix(0.35, 0.8, 1.0 - v.abs()) * (0.4 + 0.6 * l.tilt.cos().abs())) });
            hand.line(q[2], dots.to_vec(), false, Way { tool: Tool::Dab, ink: 0.7 * l.fade * hand.thin(q[2]), seed: hash(l.seed, 3), gap: 2.0, ..Way::default() });
        }
    }
}
