//! Sky, land and whatever grows: few lines, each drawn once, in white. They are fixed for a shot and only tremble between two drawings of the same.
use crate::{board::*, hand::*, turn::*};
use arveni::model::{Amount, Cover, Frame, LandForm, Moon, Species};
use g_core::*;
use g_draw::*;

/// What a shot decides once: where grass and flowers stand, and where the ground line has its gaps
pub struct Plan { pub shot: usize, tufts: Vec<[f64; 5]>, flowers: Vec<[f64; 5]>, gaps: [f64; 2], /** pixels per meter one meter away, when the shot begins */ foc: f64, pub turnings: Vec<Turning> }
impl Plan {
    pub fn new(stage: &dyn Stage, state: &State, view: &View) -> Plan {
        let film = stage.film();
        let first = View::new(stage.cams(state.shot).first().copied().unwrap_or(state.cam), view.w, view.h);
        let r = |j: i64| hash(state.shot as i64 * 13 + 5, j);
        let mut plan = Plan { shot: state.shot, tufts: vec![], flowers: vec![], gaps: [first.yaw - first.half * (0.25 + 0.4 * r(0)), first.yaw + first.half * (0.15 + 0.5 * r(1))], foc: first.foc, turnings: turnings(stage, state.shot) };
        if state.page.is_some() || stage.plain().is_some() { return plan; }
        let start = stage.at(film.shots.get(state.shot).map_or(state.t, |s| s.start));
        let feet: Vec<(V3, f64)> = start.actors.iter().map(|a| (a.root, 0.6 * a.scale)).chain(stage.trees().iter().map(|t| (t.base, 2.5 * t.trunk_r + 0.2))).collect();
        // Spread over the picture, not over the ground, and nothing where somebody stands
        let spread = |n: usize, seed: i64, apart: f64, taken: &[[f64; 5]]| -> Vec<[f64; 5]> {
            let at = |q: &[f64; 5]| first.px([q[0], stage.height(q[0], q[1]), q[1]]);
            let mut out: Vec<[f64; 5]> = Vec::new();
            for q in stage.scatter(state.shot, 260, seed, 2.0, 24.0) {
                if out.len() == n { break; }
                let p = at(&q);
                let inside = p[0] > 0.02 * first.w && p[0] < 0.98 * first.w && p[1] < 1.02 * first.h && p[1] > 0.0;
                let clear = |o: &[f64; 5]| { let o = at(o); ((o[0] - p[0]) / 1.5).hypot(o[1] - p[1]) > apart * first.k };
                if inside && feet.iter().all(|(f, r)| (f[0] - q[0]).hypot(f[2] - q[1]) > *r) && out.iter().all(clear) && taken.iter().all(|o| { let o = at(o); (o[0] - p[0]).hypot(o[1] - p[1]) > 40.0 * first.k }) { out.push(q); }
            }
            out
        };
        plan.tufts = spread(20, 41, 92.0, &[]);
        let many = if stage.cover() != Cover::Grass { 0 } else { match film.place.flowers { Amount::None => 0, Amount::Few => 5, Amount::Some => 9, Amount::Many => 15 } };
        plan.flowers = spread(many, 77, 80.0, &plan.tufts);
        plan
    }
}

pub struct Scene<'a> { pub stage: &'a dyn Stage, pub state: &'a State, pub plan: &'a Plan, pub sticks: &'a Sticks, /** one of two drawings of the same scenery */ pub turn: i64 }

/// An arc that bulges to the left of the way from `a` to `b`, by this share of its length
fn bump(a: P, b: P, by: f64, out: &mut Vec<P>) {
    for i in 0..14 { let (s, c) = (i as f64 / 28.0 * TAU).sin_cos(); let (t, s) = (0.5 - 0.5 * c, by * s); out.push([mix(a[0], b[0], t) + (b[1] - a[1]) * s, mix(a[1], b[1], t) - (b[0] - a[0]) * s]); }
}

impl Scene<'_> {
    fn way(&self, seed: i64) -> Way { Way { ink: self.sticks.white, seed: seed * 2 + self.turn, room: 7.0, who: Who::Nobody.code(0), ..Way::default() } }
    /// How much of a line `dist` meters away the fog leaves
    fn clear(&self, dist: f64) -> f64 { 1.0 - 0.85 * fog(self.stage.film().place.fog, self.state.clear, dist) }

    // ---- sky ----

    pub fn sky(&self, h: &mut Hand) {
        let (v, k, sky) = (h.view, h.view.k, self.stage.sky());
        for (i, s) in self.stars().into_iter().enumerate() {
            let p = v.sky(s.az, s.el);
            if !p[0].is_finite() { continue; }
            let (r, turn, i) = ((9.0 + 15.0 * s.size) * k, 0.5 * (s.seed - 0.5), i as i64);
            // Five lines without lifting the stick
            let q: Vec<Point> = (0..=5).map(|j| { let (s, c) = (turn + j as f64 * 2.0 * TAU / 5.0 - TAU / 4.0).sin_cos(); let r = r * (0.86 + 0.3 * hash(i * 9 + j, 3)); Point::new([p[0] + r * c, p[1] + r * s], FAR, 3.6 * k, 0.78) }).collect();
            h.draw(&q, false, &Way { alpha: self.clear(12.0 / s.el.sin().max(0.01)), boil: 0.4, least: 0.0, ..self.way(300 + i) });
        }
        self.light(h);
        for (i, c) in sky.clouds.iter().enumerate() { self.cloud(h, c, i as i64); }
    }
    /// The brightest ones, as many as a hand would draw, and none on top of another
    fn stars(&self) -> Vec<Star> {
        let n = match self.stage.film().place.sky.stars { Amount::None => 0, Amount::Few => 7, Amount::Some => 14, Amount::Many => 22 };
        let mut out: Vec<Star> = Vec::new();
        for s in &self.stage.sky().stars { if out.len() < n && out.iter().all(|o| (o.az - s.az).hypot(o.el - s.el) > 0.1) { out.push(s.clone()); } }
        out
    }

    fn light(&self, h: &mut Hand) {
        let (v, k, sky, night) = (h.view, h.view.k, self.stage.sky(), self.stage.sky().time == arveni::model::Time::Night);
        let l = sky.light;
        let (right, r) = (norm(cross(l, [0.0, 1.0, 0.0])), if night { 0.05f64 } else { 0.068 });
        let up = cross(right, l);
        // A place around it, in radii and radians
        let way_to = |r: f64, a: f64| { let (s, c) = a.sin_cos(); norm(add(l, add(mul(right, r * c), mul(up, r * s)))) };
        let at = |r: f64, a: f64| v.at(add(v.cam.eye, mul(way_to(r, a), 1500.0)));
        // Nothing of it is below the horizon
        let place = |r: f64, a: f64, wide: f64, press: f64| Point { seen: (way_to(r, a)[1] > 0.004) as u8 as f64, ..Point::new(at(r, a), FAR, wide, press) };
        let (c, rim) = (at(0.0, 0.0), at(r, 0.0));
        if !(c[0].is_finite() && rim[0].is_finite()) { return; }
        let px = far(c, rim);
        if c[0] < -3.0 * px || c[0] > v.w + 3.0 * px || c[1] < -3.0 * px || c[1] > v.h + 3.0 * px { return; }
        let way = Way { alpha: 1.0 - 0.8 * fog(self.stage.film().place.fog, self.state.clear, 12.0 / l[1].max(0.001)).min(0.8), ink: if night { self.sticks.white } else { mix3(self.sticks.sticks[0], self.sticks.white, 0.25) }, ..self.way(500) };
        let huge = self.state.frame == Frame::Long || px > 0.2 * v.h;
        let wide = if huge { 10.0 } else { 7.4 } * k;
        if night && sky.moon == Moon::Crescent {
            let horn = |t: f64, bulge: f64| { let a = mix(-1.35, 1.35, t); let (s, c0) = a.sin_cos(); let q = [-c0 * bulge + 0.12 * s, s + 0.12 * c0 * bulge]; [c[0] + px * q[0], c[1] - px * q[1]] };
            let ring: Vec<P> = (0..=20).map(|i| horn(i as f64 / 20.0, 1.05)).chain((0..=20).rev().map(|i| horn(i as f64 / 20.0, 0.42))).collect();
            self.broad(h, &ring, 0.2 * px, 0.7, &way);
            h.draw(&ring.iter().map(|p| Point::new(*p, FAR, 0.8 * wide, 0.8)).collect::<Vec<_>>(), true, &way);
            return;
        }
        let ring: Vec<P> = (0..64).map(|i| at(r, i as f64 / 64.0 * TAU + 1.0)).collect();
        if night || huge || sky.behind { self.broad(h, &ring, clamp(0.2 * px, 9.0 * k, 46.0 * k), if night { 0.7 } else { 0.55 }, &way); }
        // A large circle takes two rounds until it is right
        let round = |by: f64, wide: f64, press: f64| (0..64).map(|i| place(r * by, i as f64 / 64.0 * TAU + 1.0, wide, press)).collect::<Vec<_>>();
        h.draw(&round(1.0, wide, 0.82), true, &way);
        if huge { h.draw(&round(1.018, 0.7 * wide, 0.55), true, &Way { seed: way.seed + 40, boil: 2.4, ..way }); }
        if night { return; }
        for j in 0..11 {
            let (a, long) = ((j as f64 + 0.35 * (hash(j, 61) - 0.5)) / 11.0 * TAU + 0.2, 0.42 + 0.5 * hash(j, 62));
            let ray: Vec<Point> = [1.24, 1.24 + 0.5 * long, 1.24 + long].map(|q| place(r * q, a, 0.85 * wide, 0.75)).to_vec();
            h.draw(&ray, false, &Way { boil: 0.8, least: 4.0, seed: way.seed + 10 + 2 * j, ..way });
        }
    }
    /// Fill an outline with the side of the stick: broad strokes from the upper right to the lower left
    fn broad(&self, h: &mut Hand, ring: &[P], gap: f64, press: f64, way: &Way) {
        const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
        let on = |p: &P| (D * (p[0] + p[1]), D * (p[1] - p[0]));
        let (lo, hi) = ring.iter().map(|p| on(p).0).fold((f64::MAX, f64::MIN), |b, x| (b.0.min(x), b.1.max(x)));
        let n = ((hi - lo) / gap).ceil().clamp(1.0, 60.0) as i64;
        for j in 0..n {
            let u = mix(lo, hi, (j as f64 + 0.5 + 0.2 * (hash(j, 71) - 0.5)) / n as f64);
            // Where this stroke enters the outline and leaves it
            let cut = |u: f64| (0..ring.len()).filter_map(|i| { let (a, b) = (on(&ring[i]), on(&ring[(i + 1) % ring.len()])); ((a.0 > u) != (b.0 > u)).then(|| mix(a.1, b.1, (u - a.0) / (b.0 - a.0))) }).fold((f64::MAX, f64::MIN), |r, x| (r.0.min(x), r.1.max(x)));
            // The stick is wide, and none of its corners may reach out
            let (a, b) = [-0.5, 0.0, 0.5].map(|s| cut(u + s * gap)).into_iter().fold((f64::MIN, f64::MAX), |r, c| (r.0.max(c.0), r.1.min(c.1)));
            if b - a < 0.5 * gap { continue; }
            let points: Vec<P> = (0..=12).map(|i| { let w = mix(a + 0.1 * gap, b - gap * (0.1 + 0.2 * hash(j, 72)), i as f64 / 12.0); [D * (u - w), D * (u + w)] }).collect();
            let dots: Vec<Dot> = points.iter().enumerate().map(|(i, p)| Dot { at: *p, z: FAR, wide: 1.12 * gap, load: press * (1.0 - 0.18 * i as f64 / 12.0), place: [far(points[0], *p) / h.view.k, 0.0] }).collect();
            h.pen.line(&dots, false, &Nib { ink: way.ink, alpha: way.alpha, who: way.who, more: [(way.seed + j).rem_euclid(97) as f64 / 97.0, SIDE], room: 0.2 });
        }
    }

    /// One line that goes over the top in bumps and comes back flat, but not all the way
    fn cloud(&self, h: &mut Hand, c: &Cloud, i: i64) {
        let (v, k) = (h.view, h.view.k);
        let q = v.sky(c.az - self.state.t * 0.0016, c.el);
        let (w, tall) = (c.w * v.foc * 0.85, (c.h * v.foc * 1.9).min(c.w * v.foc * 0.5));
        if !(q[0].is_finite() && q[0] > -2.0 * w && q[0] < v.w + 2.0 * w && w > 14.0 * k) { return; }
        let n = 5 + (hash(i, 81) * 3.0) as i64;
        let on = |j: i64| { let t = j as f64 / n as f64; let u = 2.0 * t - 1.0; [q[0] + w * (u + 0.1 * (hash(j + 10 * i, 82) - 0.5)), q[1] - tall * (1.0 - u * u).max(0.0).powf(0.6) * (0.75 + 0.45 * hash(j + 10 * i, 83))] };
        let mut line = Vec::new();
        for j in 0..n { bump(on(j), on(j + 1), 0.34, &mut line); }
        line.push(on(n));
        let end = on(n);
        line.extend([[end[0] + 0.07 * w, end[1] + 0.12 * tall], [end[0] - 0.05 * w, end[1] + 0.25 * tall], [q[0] + 0.35 * w, q[1] + 0.27 * tall]]);
        h.wipe(grown(&line, 6.0 * k));
        let points: Vec<Point> = line.into_iter().map(|p| Point::new(p, FAR, 6.0 * k, 0.76)).collect();
        h.draw(&points, false, &Way { alpha: 0.9 * self.clear(12.0 / c.el.sin().max(0.01)), ..self.way(520 + i) });
    }

    // ---- far away ----

    pub fn distance(&self, h: &mut Hand) {
        let (stage, v, k, t) = (self.stage, h.view, h.view.k, self.state.t);
        let (place, form) = (&stage.film().place, stage.film().place.land.form);
        let drop = v.cam.eye[1] - stage.level();
        for l in stage.headlands() {
            let low = stage.level() + 0.012 * l.dist;
            let line: Vec<Point> = l.ridge.iter().map(|p| { let q = v.px(*p); Point { seen: (p[1] > low) as u8 as f64, ..Point::new([q[0], q[1]], q[2], 4.2 * k, 0.6) } }).collect();
            h.draw(&line, false, &Way { alpha: 0.55 * self.clear(l.dist), who: Who::Land(l.index).code(0), slack: 1.0, ..self.way(540 + l.index as i64) });
        }
        // Where the sky ends. On level ground it is a ruler line, and the only one.
        let level = matches!(form, LandForm::Flat);
        if place.sea || level {
            let line: Vec<Point> = v.sweep(0.02, |_| 0.0).into_iter().map(|p| Point::new(p, FAR * 0.9, if level { 5.0 } else { 3.6 } * k, if level { 0.8 } else { 0.55 })).collect();
            h.draw(&line, false, &Way { alpha: self.clear(300.0) * if level { 0.9 } else { 0.6 }, boil: 0.35, ..self.way(560) });
        }
        if place.sea && drop > 0.5 {
            // Three lines of waves. Each covers only a part of the water.
            for i in 0..3 {
                let deep = [0.022, 0.052, 0.1][i];
                let z = drop / deep;
                if form != LandForm::Hill && z < 45.0 { continue; }
                let (size, drift) = (0.018 + 0.2 * deep, t * 0.004 * [1.0, -0.8, 0.9][i]);
                let (mid, half) = (v.yaw + (hash(i as i64, 91) - 0.5) * v.half, v.half * (0.3 + 0.25 * hash(i as i64, 92)));
                let line: Vec<Point> = (-90..=90).map(|j| {
                    let az = ((mid / 0.004).round() + j as f64 * half / 90.0 / 0.004) * 0.004;
                    let a = (az + drift) / size;
                    Point::new(v.sky(az, -deep + 0.16 * size * ((a * TAU / 2.0).sin().abs() - 0.5)), z, 3.6 * k, 0.6)
                }).collect();
                h.draw(&line, false, &Way { alpha: 0.7 * self.clear(z), boil: 0.6, ..self.way(570 + i as i64) });
            }
        }
    }

    // ---- ground ----

    pub fn ground(&self, h: &mut Hand) {
        let (stage, v, k) = (self.stage, h.view, h.view.k);
        let (who, none) = (Who::Ground.code(0), Ruler::default());
        let edge = |h: &mut Hand, c: &Chain, wide: f64, press: f64, alpha: f64, seed: i64| {
            let points: Vec<Point> = c.spots.iter().map(|s| {
                let az = v.yaw + ((s.at[0] / v.w * 2.0 - 1.0) * v.cam.aspect / v.cam.s).atan();
                let gap = self.plan.gaps.iter().map(|g| smooth(0.012, 0.03, (az - g).abs() / v.half)).fold(1.0, f64::min);
                Point { seen: s.seen * gap, ..Point::new(s.at, s.z, wide * k, press) }
            }).collect();
            let near = points.iter().map(|p| p.z).fold(f64::MAX, f64::min);
            h.line(points, c.closed, &Way { alpha: alpha * self.clear(near), who, least: 24.0, slack: 0.3, ..self.way(seed) });
        };
        // Level ground ends at the horizon, and that has its line already
        if stage.film().place.land.form == LandForm::Flat { return; }
        for (i, c) in trace(stage.hill(), who, None, &v, &none, h.map).iter().filter(|c| c.kind == Kind::Contour).enumerate() { edge(h, c, 7.6, 0.88, 1.0, 600 + i as i64); }
    }
    /// Everything that grows on the ground: how far away it is, and which one
    pub fn plants(&self, cam: &Cam) -> Vec<(f64, usize)> { self.plan.tufts.iter().chain(&self.plan.flowers).enumerate().map(|(i, q)| (cam.depth([q[0], self.stage.height(q[0], q[1]), q[1]]), i)).collect() }
    pub fn plant(&self, h: &mut Hand, i: usize) {
        let n = self.plan.tufts.len();
        if let Some(q) = self.plan.tufts.get(i) { self.tuft(h, q, i as i64); } else if let Some(q) = self.plan.flowers.get(i - n) { self.flower(h, q, (i - n) as i64); }
    }
    /// A bunch of blades, or on sand and snow what the wind left there
    fn tuft(&self, h: &mut Hand, q: &[f64; 5], i: i64) {
        let (stage, v, k, t) = (self.stage, h.view, h.view.k, self.state.t);
        let foot = [q[0], stage.height(q[0], q[1]), q[1]];
        let p = v.px(foot);
        if !p[0].is_finite() || p[0] < -80.0 * k || p[0] > v.w + 80.0 * k || p[1] > v.h + 60.0 * k { return; }
        let unit = v.unit(p[2]);
        let way = Way { alpha: 0.85 * self.clear(p[2]), who: Who::Ground.code(0), slack: 0.02, boil: 0.7, least: 0.0, ..self.way(620 + i) };
        if h.open([p[0], p[1] - 4.0 * k], p[2], way.who, 9.0, 0.02) < 0.5 { return; }
        let grows = stage.grows(foot[0], foot[2]);
        if stage.cover() == Cover::Grass {
            if grows <= 0.05 { return; }
            let tall = clamp((if stage.film().place.long_grass { 0.34 } else { 0.2 }) * unit * (0.5 + 0.5 * grows), 13.0 * k, 74.0 * k) * stage.trample(self.state, foot[0], foot[2]).max(0.35);
            let (wind, n) = (stage.wind_at(foot, t) * dot(stage.wind_dir(), v.cam.r), 3 + (3.4 * q[2]) as i64);
            for b in 0..n {
                let r = |j: i64| hash(i * 8 + b, 100 + j);
                let u = if n > 1 { 2.0 * b as f64 / (n - 1) as f64 - 1.0 } else { 0.0 };
                let (x, high) = (p[0] + u * 0.2 * tall, tall * (1.0 - 0.4 * u * u) * (0.72 + 0.5 * r(0)));
                let lean = 0.42 * u + 0.3 * (r(1) - 0.5) + 0.9 * wind + 0.05 * (t * 5.0 + (i + b) as f64).sin();
                let line: Vec<P> = [0.0, 0.35, 0.7, 1.0].map(|s: f64| [x + lean * high * s * s, p[1] + 2.0 * k - high * s * (1.0 - 0.12 * lean.abs() * s)]).to_vec();
                h.flick(&line, clamp(0.11 * tall, 3.2 * k, 6.4 * k), [0.86, 0.34], &Way { seed: way.seed + 100 * b, ..way });
            }
        } else if let Some(r) = stage.ripples() {
            // A few ripples side by side
            let along = [-r.across[2], 0.0, r.across[0]];
            let every = (26.0 * k / (unit * r.long * 0.35)).ceil().clamp(1.0, 12.0);
            for b in 0..3 {
                let half = clamp((0.35 + 0.5 * hash(i * 8 + b, 110)) * unit, 26.0 * k, 130.0 * k) / unit;
                let line: Vec<Point> = (-5..=5).map(|j| {
                    let mut at = mad(mad(foot, r.across, b as f64 * r.long * every), along, half * j as f64 / 5.0 + 0.3 * half * (hash(i * 8 + b, 111) - 0.5));
                    let want = r.phase(foot[0], foot[2]).round() + b as f64 * every;
                    for _ in 0..4 { at = mad(at, r.across, 0.6 * (want - r.phase(at[0], at[2])) * r.long); }
                    let q = v.px([at[0], stage.height(at[0], at[2]), at[2]]);
                    Point::new([q[0], q[1]], q[2], 3.8 * k, 0.6 * (1.0 - 0.4 * (j as f64 / 5.0).powi(2)))
                }).collect();
                h.draw(&line, false, &Way { alpha: 0.7 * way.alpha, seed: way.seed + 100 * b, room: 6.0, ..way });
            }
        }
    }
    fn flower(&self, h: &mut Hand, q: &[f64; 5], i: i64) {
        let (stage, v, k, t) = (self.stage, h.view, h.view.k, self.state.t);
        let foot = [q[0], stage.height(q[0], q[1]), q[1]];
        if stage.grows(foot[0], foot[2]) <= 0.05 { return; }
        let high = (0.22 + 0.16 * q[2]) * stage.trample(self.state, foot[0], foot[2]).max(0.3);
        let top = add(mad(foot, stage.wind_dir(), 0.5 * high * stage.wind_at(foot, t)), [0.0, high, 0.0]);
        let (a, b) = (v.px(foot), v.px(top));
        if !(a[0].is_finite() && b[0].is_finite()) { return; }
        let way = Way { alpha: 0.9 * self.clear(a[2]), who: Who::Ground.code(0), slack: 0.02, boil: 0.5, least: 0.0, ..self.way(700 + i) };
        let r = clamp(0.05 * v.unit(b[2]), 6.0 * k, 22.0 * k);
        if h.open([b[0], b[1]], b[2], way.who, 1.6 * r / k, 0.02) < 0.5 || h.open([a[0], a[1] - 3.0 * k], a[2], way.who, 5.0, 0.02) < 0.5 { return; }
        let w = clamp(0.32 * r, 3.0 * k, 5.4 * k);
        h.flick(&[[a[0], a[1]], [(a[0] + b[0]) / 2.0 + 0.1 * (b[1] - a[1]), (a[1] + b[1]) / 2.0], [b[0], b[1] + 0.9 * r]], w, [0.7, 0.6], &way);
        // Petals in one go, around and around
        let petals: Vec<Point> = (0..=40).map(|j| { let a = j as f64 / 40.0 * TAU; let q = r * (0.72 + 0.42 * (2.5 * a).sin().abs()); let (s, c) = (a + i as f64).sin_cos(); Point::new([b[0] + q * c, b[1] + q * s], b[2], w, 0.8) }).collect();
        h.wipe(grown(&petals.iter().map(|p| p.at).collect::<Vec<_>>(), 5.0 * k));
        h.draw(&petals, false, &Way { ink: self.sticks.white, ..way });
        h.flick(&[[b[0], b[1]]], 0.62 * r, [1.0; 2], &Way { how: SOLID, ink: self.sticks.sticks[0], ..way });
    }

    // ---- trees ----

    pub fn trees(&self, h: &mut Hand, lines: &[Chain]) {
        for (i, tree) in self.stage.trees().iter().enumerate() {
            let Some(pose) = self.state.trees.get(i) else { continue };
            let alpha = self.clear(len(sub(tree.base, h.view.cam.eye)));
            self.crown(h, tree, pose, i, alpha);
            let k = h.view.k;
            for (n, c) in lines.iter().filter(|c| Who::read(c.who) == (Who::Tree(i), 0)).enumerate() {
                let share = match c.kind { Kind::Contour => 1.0, Kind::Spine => 1.0, _ => continue };
                let map = h.map;
                let points: Vec<Point> = c.spots.iter().map(|s| {
                    // Roots reach beyond the round trunk that the line is traced on, and would hide it. What counts is that nothing but the outside lies beyond it.
                    let (up, out) = (s.p[1] - tree.base[1], [s.p[0] - tree.base[0], s.p[2] - tree.base[2]]);
                    let seen = if c.kind != Kind::Contour || up > 0.6 * tree.trunk_h || out[0].hypot(out[1]) > 5.0 * tree.trunk_r { s.seen } else {
                        let q = h.view.px([tree.base[0], s.p[1], tree.base[2]]);
                        let side = (s.at[0] - q[0]).signum() * (14.0 * k + tree.trunk_r * h.view.unit(s.z));
                        let other = |at: P| map.and_then(|m| m.at(at));
                        let hid = other(s.at).is_some_and(|(w, z)| w >> 16 != c.who >> 16 && z < s.z - 0.3) || other([s.at[0] + side, s.at[1]]).is_some_and(|(w, _)| w == c.who) || s.p[1] < self.stage.height(s.p[0], s.p[2]);
                        !hid as u8 as f64
                    };
                    // Thin wood is one line
                    let unit = h.view.unit(s.z) / k;
                    let thick = if c.kind == Kind::Spine { 2.0 * s.r * unit } else { 99.0 };
                    let there = if c.kind == Kind::Spine { 1.0 - smooth(9.0, 15.0, thick) } else { 1.0 };
                    Point { seen: seen * there, ..Point::new(s.at, s.z, clamp(if c.kind == Kind::Spine { thick } else { 7.2 }, 2.8, 7.2) * share * k, 0.8) }
                }).collect();
                h.line(points, c.closed, &Way { alpha, who: c.who, least: 14.0, slack: 0.1, ..self.way(800 + 40 * i as i64 + n as i64) });
            }
            if tree.species == Species::Birch { self.bark(h, tree, i, alpha); }
        }
    }
    /// Short dark dashes across a pale trunk. On a board they are the pale ones.
    fn bark(&self, h: &mut Hand, tree: &Tree, i: usize, alpha: f64) {
        let (v, k) = (h.view, h.view.k);
        let who = Who::Tree(i).code(0);
        for j in 0..9 {
            let r = |n: i64| hash(j * 5 + i as i64, 120 + n);
            let at = add(tree.base, [0.0, tree.trunk_h * (0.08 + 0.9 * (j as f64 + 0.6 * r(0)) / 9.0), 0.0]);
            let q = v.px(at);
            if !q[0].is_finite() || h.open([q[0], q[1]], q[2], who, 6.0, 0.6) < 0.6 { continue; }
            // The trunk leans and bends, so look for its two sides at this height
            let reach = 3.0 * tree.trunk_r * v.unit(q[2]);
            let on: Vec<f64> = (-24..=24).map(|i| q[0] + reach * i as f64 / 24.0).filter(|x| h.map.and_then(|m| m.at([*x, q[1]])).is_some_and(|m| m.0 == who)).collect();
            let (Some(a), Some(b)) = (on.first(), on.last()) else { continue };
            let w = 0.42 * (b - a);
            if w < 5.0 * k || w > 0.5 * reach { continue; }
            let q = [(a + b) / 2.0, q[1]];
            let (side, long) = (if j % 2 == 0 { -1.0 } else { 1.0 }, w * (0.45 + 0.4 * r(1)));
            h.flick(&[[q[0] + side * w, q[1]], [q[0] + side * (w - long), q[1] + 0.08 * w]], clamp(0.16 * w, 2.4 * k, 6.0 * k), [0.8, 0.5], &Way { alpha: 0.8 * alpha, who, ..self.way(840 + j) });
        }
    }
    fn crown(&self, h: &mut Hand, tree: &Tree, pose: &TreePose, i: usize, alpha: f64) {
        let (v, k) = (h.view, h.view.k);
        for (n, l) in pose.lobes.iter().enumerate() {
            let who = Who::Tree(i).code(n + 1);
            let q = v.px(l.c);
            if !q[0].is_finite() || q[2] < 0.5 { continue; }
            let (c, r, seed) = ([q[0], q[1]], l.r * v.unit(q[2]), 860 + 40 * i as i64 + n as i64);
            if c[0] < -1.3 * r || c[0] > v.w + 1.3 * r || c[1] < -1.3 * r || c[1] > v.h + 1.3 * r || r < 4.0 * k { continue; }
            // Another lobe in front hides this one, and one that only stands behind it makes the line lighter
            let map = h.map;
            let of = |p: P| map.and_then(|m| m.at(p));
            let point = |p: P, wide: f64, press: f64, z: f64| {
                let hid = of(p).is_some_and(|(w, d)| w >> 16 == who >> 16 && w != who && w & 65535 != 0 && d < z - 0.12 * l.r);
                Point { seen: !hid as u8 as f64, ..Point::new(p, z, wide, press) }
            };
            let way = Way { alpha, who, least: 16.0, slack: 0.1, ..self.way(seed) };
            let jag = |j: i64, s: i64| hash(j + 64 * n as i64, 130 + s);
            // As many bumps as the hand would make when the shot begins
            let first = l.r * self.plan.foc / tree_far(&self.state.cam, tree) / k;
            let many = clamp((first * 0.075).round(), 6.0, 13.0) as i64;
            let ring = |j: i64, s: f64| { let a = (j as f64 + 0.5 * (jag(j.rem_euclid(many), 0) - 0.5)) / many as f64 * TAU + seed as f64; [c[0] + s * r * a.cos(), c[1] + s * r * a.sin()] };
            let mut line = Vec::new();
            // The bumps reach a little beyond the lobe, and the notches between them as far into it
            let base = 1.04 / (1.0 + 0.3 * 2.0 * (TAU / 2.0 / many as f64).sin());
            for j in 0..many { bump(ring(j, base), ring(j + 1, base), 0.25 + 0.1 * jag(j, 1), &mut line); }
            let inner = |p: &P| { let d = far(*p, c).max(1e-6); let out = [p[0] + (p[0] - c[0]) / d * 9.0 * k, p[1] + (p[1] - c[1]) / d * 9.0 * k]; of(out).is_some_and(|(w, _)| w >> 16 == who >> 16 && w & 65535 != 0 && w != who) };
            let points: Vec<Point> = line.iter().map(|p| if inner(p) { point(*p, 4.2 * k, 0.5, q[2]) } else { point(*p, 7.0 * k, 0.85, q[2]) }).collect();
            h.draw(&points, true, &way);
            // A few hooks for the leaves inside
            for j in 0..6 {
                let (a, d) = (TAU * jag(j, 2), 0.72 * jag(j, 3).sqrt());
                let at = [c[0] + r * d * a.cos(), c[1] + r * d * a.sin()];
                let z = q[2] - l.r * (1.0 - d * d).sqrt();
                let size = clamp(0.16 * r, 8.0 * k, 26.0 * k) * (0.7 + 0.6 * jag(j, 4));
                let turn = 0.5 * (jag(j, 5) - 0.5);
                let hook: Vec<Point> = (0..=6).map(|s| { let (sn, cs) = (mix(0.15, 0.85, s as f64 / 6.0) * TAU / 2.0 + turn).sin_cos(); point([at[0] + size * cs, at[1] + 0.8 * size * sn], 4.2 * k, 0.62, z) }).collect();
                if hook.iter().all(|p| p.seen > 0.5) { h.draw(&hook, false, &Way { alpha: 0.75 * alpha, boil: 0.5, least: 0.0, ..way }); }
            }
        }
    }
}
fn tree_far(cam: &Cam, t: &Tree) -> f64 { cam.depth(t.base).max(1.0) }
