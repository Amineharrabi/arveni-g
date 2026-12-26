//! Everything that hangs behind and in front of the puppets: the lamp, a disc cut out of the cloth, pinholes, water, far land, and the ground in upright strips.
use crate::{cut::*, light::Light};
use arveni::model::{Amount, Cover, LandForm, Moon, Time};
use g_core::*;
use g_draw::{Edge, Row, Strips, View, P};

pub struct Scene<'a> { pub stage: &'a dyn Stage, pub light: &'a Light, pub view: View, pub plan: &'a Plan, pub state: &'a State }

/// What a shot looks like is decided once, or its pieces would be cut anew while it plays
pub struct Plan {
    pub shot: usize, pub strips: Strips,
    /// Strips nearer than this hang in front of everybody and let no light through
    pub near: f64,
    /// Where bodies stand during the shot: to the right, away, and how large they are
    stands: Vec<V3>,
    /// Which trees stand nearer than whoever the shot is about
    pub before: Vec<bool>,
}
impl Plan {
    pub fn new(stage: &dyn Stage, state: &State, w: f64, h: f64) -> Plan {
        let strips = Strips::new(stage, state, w, h);
        let shot = stage.film().shots.get(state.shot);
        let moments: Vec<State> = shot.map_or(vec![state.clone()], |s| (0..5).map(|i| stage.at(s.start + s.dur * i as f64 * 0.2499)).collect());
        let seen = |s: &State, a: &Actor| { let q = View::new(s.cam, w, h).px(a.middle); q[0].is_finite() && q[0] > -0.2 * w && q[0] < 1.2 * w };
        let feet: Vec<f64> = moments.iter().flat_map(|s| s.actors.iter().filter(|a| seen(s, a)).map(|a| (a.root, a.scale)).collect::<Vec<_>>()).filter(|(p, r)| p[1] < stage.height(p[0], p[2]) + 0.6 * r).map(|(p, _)| strips.along(p)).filter(|d| *d > 0.8).collect();
        let near = feet.iter().copied().fold(f64::MAX, f64::min).min(if feet.is_empty() { strips.focus } else { f64::MAX });
        // The strip right under somebody's feet hangs in front of them
        let near = strips.rows.iter().map(|r| r.d).filter(|d| *d < near + 0.02).fold(0.0, f64::max).max(0.6 * near) + 1e-3;
        let middle = moments.iter().filter_map(|s| s.actors.get(s.focus)).map(|a| strips.along(a.root)).fold([0.0, 0.0], |s, d| [s[0] + d, s[1] + 1.0]);
        let before = stage.trees().iter().map(|t| middle[1] > 0.0 && strips.along(t.base) + 1.2 * t.trunk_r < middle[0] / middle[1]).collect();
        let stands = moments.iter().flat_map(|s| &s.actors).map(|a| [strips.beside(a.root), strips.along(a.root), a.scale]).collect();
        Plan { shot: state.shot, strips, near, stands, before }
    }
}

/// Everything below a line. `from` is where the thing itself begins on the picture, so what makes its hide uneven goes along with it.
fn under(cuts: &mut Cuts, gel: &Gel, line: &[P], low: f64, from: f64) {
    let c = |x: f64, y: f64, edge: f64| Corner { at: [x, y], edge, on: [0.4 * (x - from), 0.4 * y] };
    for w in line.windows(2) {
        let [a, b] = [w[0], w[1]];
        for (p, q) in [(0.0, 30.0), (30.0, 1e4)] {
            let y = |v: P, d: f64| (v[1] + d).min(low.max(v[1]));
            let r = [c(a[0], y(a, p), p), c(b[0], y(b, p), p), c(b[0], y(b, q), q.min(99.0)), c(a[0], y(a, q), q.min(99.0))];
            cuts.tri(Way::Instead, gel, [r[0], r[1], r[2]]); cuts.tri(Way::Instead, gel, [r[0], r[2], r[3]]);
        }
    }
}

/// Where one dune ends in front of another the edge would jump, or even run back. Nobody cuts a cliff into sand, so it comes down in a slope there.
fn slope(e: &mut Edge) {
    let mut order: Vec<usize> = (0..e.line.len()).collect();
    order.sort_by(|a, b| e.line[*a][0].total_cmp(&e.line[*b][0]));
    let mut line: Vec<P> = order.iter().map(|i| e.line[*i]).collect();
    (e.far, e.side) = order.iter().map(|i| (e.far[*i], e.side[*i])).unzip();
    let down = |line: &mut [P], i: usize, j: usize| line[i][1] = line[i][1].min(line[j][1] + 0.7 * (line[i][0] - line[j][0]).abs());
    for i in 1..line.len() { down(&mut line, i, i - 1); }
    for i in (1..line.len()).rev() { down(&mut line, i - 1, i); }
    e.line = (0..line.len()).map(|i| { let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]); [line[i][0], 0.5 * line[i][1] + 0.25 * (a[1] + b[1])] }).collect();
}
/// Three more points between any two, so a hill is cut in one curve and not with a ruler
fn smooth_out(e: &mut Edge) {
    let (n, last) = (e.line.len(), e.line.len().max(1) - 1);
    let old = std::mem::replace(e, Edge { line: Vec::new(), far: Vec::new(), side: Vec::new(), ..*e });
    for i in 0..n * 4 {
        let (j, u) = (i / 4, (i % 4) as f64 / 4.0);
        let [a, b, c, d] = [j.saturating_sub(1), j, (j + 1).min(last), (j + 2).min(last)].map(|q| old.line[q][1]);
        let to = (j + 1).min(last);
        if j == last && i % 4 > 0 { break; }
        e.line.push([mix(old.line[j][0], old.line[to][0], u), b + 0.5 * u * (c - a + u * (2.0 * a - 5.0 * b + 4.0 * c - d + u * (3.0 * (b - c) + d - a)))]);
        e.far.push(mix(old.far[j], old.far[to], u)); e.side.push(mix(old.side[j], old.side[to], u));
    }
}
/// Whether a point lies on a strip, and not behind its edge
fn on(e: &Edge, p: P) -> bool {
    let i = e.line.partition_point(|q| q[0] < p[0]).clamp(1, e.line.len().max(2) - 1);
    let (Some(a), Some(b)) = (e.line.get(i - 1), e.line.get(i)) else { return false };
    p[1] > mix(a[1], b[1], clamp01((p[0] - a[0]) / (b[0] - a[0]).max(1e-6)))
}

impl Scene<'_> {
    fn fog(&self, away: f64) -> f64 { fog(self.stage.film().place.fog, self.state.clear, away) }
    /// Where the lamp hangs, and whether its disc can be seen there. It never leaves the picture, unless somebody stands right in front of it.
    pub fn lamp(&self) -> (P, bool) {
        let (v, l) = (&self.view, self.stage.sky().light);
        if self.stage.plain().is_some() { return ([0.5 * v.w, 0.42 * v.h], false); }
        let q = v.at(mad(v.cam.eye, l, 1500.0));
        let free = self.stage.sky().behind || self.state.frame == arveni::model::Frame::Long;
        let true_place = if q[0].is_finite() { q } else { [if dot(l, v.cam.r) > 0.0 { 9.0 * v.w } else { -9.0 * v.w }, 0.3 * v.h] };
        let r = 0.1 * v.foc;
        let seen = q[0].is_finite() && q[0] > -r && q[0] < v.w + r && q[1] > -r && q[1] < v.h + r;
        (if free && seen { true_place } else { [clamp(true_place[0], 0.12 * v.w, 0.88 * v.w), clamp(true_place[1], 0.08 * v.h, 0.45 * v.h)] }, seen)
    }

    pub fn sky(&self, cuts: &mut Cuts) {
        let (v, l, k, t) = (&self.view, self.light, self.view.k, self.state.t);
        let (w, h) = (v.w, v.h);
        let c = |x: f64, y: f64| Corner { at: [x, y], edge: 99.0, on: [x, y] };
        let sheet = Gel::plain([l.sheet; 3]);
        cuts.tri(Way::Instead, &sheet, [c(0.0, 0.0), c(w, 0.0), c(w, h)]); cuts.tri(Way::Instead, &sheet, [c(0.0, 0.0), c(w, h), c(0.0, h)]);
        let sky = self.stage.sky();
        for (i, s) in sky.stars.iter().take(90).enumerate() {
            let p = v.sky(s.az, s.el);
            if !p[0].is_finite() { continue; }
            let r = mix(0.8, 2.1, s.size) * k * (1.0 + 0.12 * (t * (1.1 + s.seed) + i as f64).sin());
            cuts.dot(Way::Instead, &Gel::plain(mul([1.0, 0.98, 0.9], 2.4)), p, r);
        }
        let (at, seen) = self.lamp();
        if seen {
            let r = 0.057 * v.foc;
            let hole = Gel::plain([1.14, 1.13, 1.1]);
            if sky.time == Time::Night && sky.moon == Moon::Crescent { cuts.crescent(Way::Instead, &hole, [at[0] + 0.35 * r, at[1]], 0.35, 0.85 * r, 0.7); } else { cuts.dot(Way::Instead, &hole, at, r); }
        }
        for (i, c) in sky.clouds.iter().enumerate() { self.cloud(cuts, c, i as i64); }
    }

    fn cloud(&self, cuts: &mut Cuts, c: &Cloud, i: i64) {
        let (v, k) = (&self.view, self.view.k);
        let q = v.sky(c.az - self.state.t * 0.0016, c.el);
        let (w, h) = (c.w * v.foc * 0.8, (c.h * v.foc * 2.0).min(0.34 * c.w * v.foc));
        if !(q[0].abs() < 4.0 * v.w) || w < 6.0 * k { return; }
        // Heaps with a common foot, the ones at the ends behind those in the middle. In every heap a second line is cut out, as in the scales of the water.
        let ink = mix3([0.8, 0.79, 0.78], [1.0; 3], 0.6 * self.fog(900.0));
        let (gel, slit) = (Gel::rimmed(ink, mul(ink, 0.8), 2.2), Gel::plain(mix3(ink, [1.0; 3], 0.75)));
        for (j, u) in [(0, -0.8), (1, 0.8), (2, -0.42), (3, 0.45), (4, 0.02f64)] {
            let r = h * (0.62 + 0.5 * hash(j, i + 90)) * (1.15 - 0.62 * u.abs());
            let (c, a) = ([q[0] + (u + 0.1 * (hash(j, i) - 0.5)) * w * 0.78, q[1] + 0.3 * h], r * 1.32);
            let arc = |f: f64, from: f64, to: f64| -> Vec<P> { (0..=24).map(|s| { let (y, x) = (mix(from, to, s as f64 / 24.0) * std::f64::consts::PI).sin_cos(); [c[0] - x * a * f, c[1] - y.max(0.0).powf(0.85) * r * f] }).collect() };
            let ring: Vec<Corner> = arc(1.0, 0.0, 1.0).into_iter().map(|p| Corner { at: p, edge: 0.0, on: p }).collect();
            cuts.fan(Way::Instead, &gel, Corner { at: [c[0], c[1] - 0.4 * r], edge: 0.4 * r, on: c }, &ring);
            for f in [0.76, 0.5] {
                let line = arc(f, 0.16 + 0.2 * hash(j, i + 7), 0.72 + 0.16 * hash(j, i + 8));
                let half: Vec<f64> = (0..line.len()).map(|s| (0.016 * r).clamp(0.6 * k, 1.7 * k) * (s as f64 / 24.0 * std::f64::consts::PI).sin().max(0.05)).collect();
                if r * f > 14.0 * k { cuts.band(Way::Instead, &slit, &line, &half, false); }
            }
        }
    }

    /// Water in scales, each band before the next and sliding against it, and the land that stands between them
    pub fn distance(&self, cuts: &mut Cuts) {
        let (v, k, t) = (&self.view, self.view.k, self.state.t);
        let (sea, lands, level) = (self.stage.film().place.sea, self.stage.headlands(), self.stage.level());
        let drop = |dist: f64| ((v.cam.eye[1] - level) / dist * 0.94).atan();
        let turned = 0.5 * v.w - v.yaw * v.foc;
        let mut deps = vec![0.0];
        deps.extend(lands.iter().map(|l| drop(l.dist)));
        let last = deps[deps.len() - 1];
        deps.extend([0.06, 0.11, 0.18, 0.27].iter().filter(|d| **d > last * 1.25));
        let n = deps.len();
        let air = |i: usize| self.fog([900.0, 400.0, 180.0, 90.0, 60.0, 40.0, 30.0][i.min(6)]);
        for (i, &dep) in deps.iter().enumerate() {
            let near = i as f64 / (n - 1).max(1) as f64;
            let tone = mix(0.86, 0.6, near);
            let ink = mix3([tone; 3], [1.0; 3], 0.8 * air(i));
            let gel = Gel::rimmed(ink, mul(ink, 0.7), 2.4);
            if sea {
                // Scales as wide as a hand, or a bit less far away
                let size = 0.02 + dep * 0.3;
                let high = if i == 0 { 0.0 } else { 0.2 * size };
                let drift = if i % 2 == 1 { 1.0 } else { -1.0 } * t * (4.0 + 6.0 * near) * k / v.foc;
                let scale = |a: f64| { let u = (a.fract() + 1.0).fract() * 2.0 - 1.0; (1.0 - u * u).sqrt() };
                let line = v.sweep(size / 12.0, |az| -dep + high * (scale((az + drift) / size + 0.37 * i as f64) - 1.0));
                under(cuts, &gel, &line, v.h, turned);
                if i > 0 && size * v.foc > 14.0 * k {
                    // A second line in every scale, cut out
                    let from = ((v.yaw - v.half + drift) / size) as i64 - 2;
                    for j in from..=from + (2.0 * v.half / size) as i64 + 4 {
                        let mid = (j as f64 - 0.37 * i as f64 + 0.5) * size - drift;
                        let p: Vec<P> = (0..=8).map(|q| { let u = q as f64 / 4.0 - 1.0; v.sky(mid + 0.3 * u * size, -dep - 0.45 * high - high * 1.0 + high * 0.75 * (1.0 - u * u).sqrt()) }).collect();
                        if p.iter().any(|q| !q[0].is_finite()) { continue; }
                        let half: Vec<f64> = (0..=8).map(|q| (0.011 * size * v.foc).clamp(0.7 * k, 1.8 * k) * (q as f64 / 8.0 * std::f64::consts::PI).sin().max(0.05)).collect();
                        cuts.band(Way::Instead, &Gel::plain([1.0; 3]), &p, &half, false);
                    }
                }
            } else {
                let line = v.sweep(0.012, |az| -dep + (0.016 + dep * 0.16) * (0.35 + fbm(az * (5.5 - 7.0 * dep) + i as f64 * 5.3, i as f64 * 3.1, 1.0)));
                under(cuts, &gel, &line, v.h, turned);
            }
            if let Some(land) = lands.get(i) {
                let low = level + 0.02 * land.dist;
                let mut ridge: Vec<P> = Vec::new();
                for w in land.ridge.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if (a[1] > low) != (b[1] > low) { let c = v.px(mix3(a, b, (low - a[1]) / (b[1] - a[1]))); if c[0].is_finite() { let foot = [c[0], c[1] + 0.03 * v.foc]; if b[1] > low { ridge.extend([foot, [c[0], c[1]]]); } else { ridge.extend([[c[0], c[1]], foot]); } } }
                    if b[1] > low { let c = v.px(b); if c[0].is_finite() && c[2] > 1.0 { ridge.push([c[0], c[1]]); } }
                }
                let ink = mix3([0.7, 0.68, 0.66], [1.0; 3], 0.8 * air(i + 1));
                if ridge.len() > 1 { under(cuts, &Gel::rimmed(ink, mul(ink, 0.78), 2.5), &ridge, v.sky(v.yaw, -deps.get(i + 1).copied().unwrap_or(dep * 1.5) - 0.03)[1].max(ridge.iter().map(|p| p[1]).fold(f64::MIN, f64::max)), turned); }
            }
        }
    }

    /// Light through a strip of ground. Behind the puppets `q` goes from 0 at the horizon to 1, before them from 0 at the lens up.
    fn soil(&self, q: f64, away: f64, front: bool) -> V3 {
        let l = self.light;
        let (dye, strong) = match self.stage.cover() { Cover::Grass => (l.dyes[1], 0.62), Cover::Sand => (l.dyes[2], 0.5), Cover::Snow => (l.bare, 0.3) };
        // Snow is blue where the lamp has to pass much of it
        if self.stage.cover() == Cover::Snow {
            let t = if front { mix3([0.2, 0.24, 0.33], [0.64, 0.7, 0.8], smooth(0.0, 0.9, q)) } else { mix3([0.93, 0.95, 1.0], [0.74, 0.8, 0.9], q) };
            return mix3(t, [1.0; 3], 0.85 * self.fog(away));
        }
        let gel = l.gel(dye, strong);
        let t = if front { mix3(l.hide, mul(gel, 0.6), 0.05 + 0.27 * q.min(1.2)) } else { mul(gel, mix(0.72, 0.55, q)) };
        mix3(t, [1.0; 3], 0.85 * self.fog(away))
    }

    /// The strips behind everybody, or those in front
    pub fn ground(&self, cuts: &mut Cuts, front: bool) {
        let (v, plan) = (&self.view, &self.plan.strips);
        let rows: Vec<&Row> = plan.rows.iter().filter(|r| (r.d < self.plan.near) == front).collect();
        for (i, row) in rows.iter().enumerate() {
            // Behind the puppets from the far end, before them from the near one
            let q = if front { (rows.len() - 1 - i) as f64 / 4.0 } else { i as f64 / (rows.len() - 1).max(1) as f64 };
            let Some(mut edge) = plan.edge(self.stage, v, row) else { continue };
            if self.stage.film().place.land.form == LandForm::Dunes { slope(&mut edge); }
            if edge.line.len() < 2 { continue; }
            smooth_out(&mut edge);
            let ink = self.soil(q, edge.away, front);
            self.strip(cuts, row, &edge, ink, front);
        }
    }

    fn strip(&self, cuts: &mut Cuts, row: &Row, e: &Edge, ink: V3, front: bool) {
        let (v, plan, stage, k, seed) = (&self.view, &self.plan.strips, self.stage, self.view.k, row.seed);
        let cover = stage.cover();
        let rim = if front { ink } else { mul(ink, 0.72) };
        let snow = cover == Cover::Snow;
        let gel = Gel::rimmed(ink, rim, 2.4);
        let from = e.line[0][0] - e.side[0] * v.unit(e.far[0]);
        if snow {
            under(cuts, &Gel::rimmed([1.0; 3], mix3(ink, [1.0; 3], 0.35), 1.6), &e.line, v.h, from);
            // Snow lies on the ground like a cloth: its lower edge hangs in long bows
            let line: Vec<P> = e.line.iter().zip(&e.side).zip(&e.far).map(|((p, s), z)| [p[0], p[1] + v.unit(*z).min(260.0 * k) * (0.3 + 0.32 * noise(s * 0.3, seed as f64, 0.0) + 0.1 * noise(s * 0.9, seed as f64, 7.0)).max(0.05)]).collect();
            under(cuts, &gel, &line, v.h + 60.0 * k, from);
        } else { under(cuts, &gel, &e.line, v.h + 60.0 * k, from); }
        // Lines that wind drew in sand, and what glitters in snow, cut out of the strip
        if cover != Cover::Grass && !row.plain {
            let deep = row.d - row.next;
            let every = if snow { 0.8 } else { 1.5 };
            let slit = Gel::plain(mix3(ink, [1.0; 3], 0.5));
            for i in (e.lo / every).floor() as i64..=(e.hi / every).ceil() as i64 { for lane in 0..(deep / 0.5).ceil().clamp(1.0, 7.0) as i64 {
                let id = i * 16 + lane;
                if hash(id, seed + 31) > 0.62 { continue; }
                let (s, d) = ((i as f64 + hash(id, seed + 32)) * every, row.d - deep * (0.12 + 0.86 * (lane as f64 + hash(id, seed + 33)) / (deep / 0.5).ceil().clamp(1.0, 7.0)));
                if snow {
                    let q = v.px(plan.ground(stage, d, s));
                    if q[0].is_finite() && q[2] > 0.8 && on(e, [q[0], q[1]]) { cuts.dot(Way::Instead, &Gel::plain(mix3(ink, [1.0; 3], 0.75)), [q[0], q[1] + 0.3 * v.unit(q[2])], clamp(0.012 * v.unit(q[2]) * mix(0.6, 1.6, hash(id, seed + 34)), 0.9 * k, 4.5 * k)); }
                    continue;
                }
                let long = every * mix(0.25, 0.6, hash(id, seed + 34));
                let at: Vec<V3> = (0..=6).map(|j| { let u = j as f64 / 6.0 - 0.5; v.px(plan.ground(stage, d + 0.12 * (u * 5.0 + id as f64).sin(), s + u * long)) }).collect();
                if at.iter().any(|q| !q[0].is_finite() || q[2] < 0.8 || !on(e, [q[0], q[1] - 3.0 * k])) { continue; }
                let half: Vec<f64> = at.iter().enumerate().map(|(j, q)| clamp(0.011 * v.unit(q[2]), 0.6 * k, 2.6 * k) * (j as f64 / 6.0 * std::f64::consts::PI).sin().max(0.02)).collect();
                cuts.band(Way::Instead, &slit, &at.iter().map(|q| [q[0], q[1]]).collect::<Vec<_>>(), &half, false);
            } }
        }
        if cover != Cover::Grass || stage.film().place.land.form == LandForm::Dunes { return; }
        if !row.plain && !front { self.tufts(cuts, row, e, ink); }
        self.fringe(cuts, row, e, &gel, front);
        if !row.plain { self.flowers(cuts, row, e, front); }
    }

    /// On a plain grass is so low in places that no knife could cut it. There a fringe has short blades instead of none.
    fn grows(&self, p: V3) -> f64 { let g = self.stage.grows(p[0], p[2]); if self.stage.film().place.land.form == LandForm::Flat { g.max(0.4) } else { g } }

    /// Blades along the upper edge. They belong to the strip, so nothing separates them from it.
    fn fringe(&self, cuts: &mut Cuts, row: &Row, e: &Edge, gel: &Gel, front: bool) {
        let (v, plan, stage, k, t, seed) = (&self.view, &self.plan.strips, self.stage, self.view.k, self.state.t, row.seed);
        // As far apart as a hand can cut them when the shot begins
        let begin = (row.d - plan.along(plan.open.cam.eye)).max(0.7);
        let every = 10.5 * k / plan.open.unit(begin);
        let tall = clamp(row.tall * plan.open.unit(begin), 14.0 * k, 60.0 * k) / plan.open.unit(begin);
        let sway = dot(stage.wind_dir(), plan.r);
        let gel = Gel { rim: gel.t, ..*gel };
        for i in (e.lo / every).floor() as i64 - 1..=(e.hi / every).ceil() as i64 + 1 {
            let s = (i as f64 + 0.8 * hash(i, seed)) * every;
            let g = plan.ground(stage, row.edge(s), s);
            let grows = self.grows(g) * stage.trample(self.state, g[0], g[2]).max(0.25);
            if grows <= 0.02 { continue; }
            let clump = 0.62 + 0.5 * noise(s / every * 0.13, seed as f64, 0.0);
            let h = tall * grows * clump * (0.45 + 0.75 * hash(i, seed + 1));
            let w = stage.wind_at(g, t);
            let bend = (sway * w * 0.9 + (hash(i, seed + 2) - 0.5) * 0.7 + 0.05 * (t * 5.0 + i as f64).sin()) * h;
            let q = v.px(g);
            if !q[0].is_finite() || q[2] < 0.6 { continue; }
            let u = v.unit(q[2]);
            // Here and there one that has gone to seed
            let ear = front && hash(i, seed + 5) > 0.93;
            let h = if ear { h.max(0.6 * tall) * 1.6 } else { h };
            let half = (0.55 * every * u).clamp(1.6 * k, 9.0 * k) * if ear { 0.35 } else { mix(0.7, 1.1, hash(i, seed + 3)) };
            let at = |f: f64| [q[0] + bend * u * f * f, q[1] - (h * u) * f * (1.0 - 0.12 * (bend / h).abs() * f) + if f == 0.0 { 5.0 * k } else { 0.0 }];
            let line: Vec<P> = [0.0, 0.35, 0.7, 1.0].map(at).into();
            cuts.band(Way::Instead, &gel, &line, &[half, 0.8 * half, 0.45 * half, if ear { 0.3 * half } else { 0.05 * k }], false);
            if ear {
                let d = unit(minus(line[3], line[2]));
                for j in 0..5 { let f = 1.0 - 0.09 * j as f64; let a = d[1].atan2(d[0]) + if j == 0 { 0.0 } else if j % 2 == 0 { 0.55 } else { -0.55 }; cuts.leaf(Way::Instead, &gel, at(f), a, 0.16 * h * u, 2.0f64.max(0.032 * h * u / k) * k, 0.0, false); }
            }
        }
    }

    /// Grass on the face of a strip is cut out of it, a few blades at a time
    fn tufts(&self, cuts: &mut Cuts, row: &Row, e: &Edge, ink: V3) {
        let (v, plan, stage, k, seed) = (&self.view, &self.plan.strips, self.stage, self.view.k, row.seed);
        let (deep, every) = (row.d - row.next, 0.8);
        let slit = Gel::plain(mix3(ink, [1.0; 3], 0.42));
        let lanes = (deep / 0.6).ceil().clamp(1.0, 6.0) as i64;
        for i in (e.lo / every).floor() as i64..=(e.hi / every).ceil() as i64 { for lane in 0..lanes {
            let id = i * 8 + lane;
            if hash(id, seed + 20) > 0.42 { continue; }
            let (s, d) = ((i as f64 + hash(id, seed + 21)) * every, row.d - deep * mix(0.12, 0.95, (lane as f64 + hash(id, seed + 22)) / lanes as f64));
            let g = plan.ground(stage, d, s);
            let (q, high) = (v.px(g), self.grows(g));
            if !q[0].is_finite() || q[2] < 0.9 || high <= 0.05 || !on(e, [q[0], q[1]]) { continue; }
            let (u, n) = (v.unit(q[2]), 3 + (hash(id, seed + 23) * 3.0) as i64);
            let lean = 0.35 * dot(stage.wind_dir(), plan.r) * stage.wind_at(g, self.state.t);
            for b in 0..n {
                let o = (b as f64 + 0.5) / n as f64 * 2.0 - 1.0;
                let long = u * row.tall.max(0.16) * high * (1.0 - 0.4 * o * o) * (0.75 + 0.4 * hash(id * 8 + b, seed + 24));
                if long < 5.0 * k { continue; }
                let a = -std::f64::consts::FRAC_PI_2 + 0.55 * o + lean;
                cuts.leaf(Way::Instead, &slit, [q[0] + 0.32 * o * long, q[1]], a, long, (0.055 * long).clamp(0.8 * k, 3.4 * k), 0.25 * o + 0.4 * lean, false);
            }
        } }
    }

    /// Flowers are holes in the dark ground, with dyed hide behind them
    fn flowers(&self, cuts: &mut Cuts, row: &Row, e: &Edge, front: bool) {
        let many = match self.stage.film().place.flowers { Amount::None => return, Amount::Few => 0.5, Amount::Some => 1.0, Amount::Many => 1.9 };
        let (v, plan, stage, l, k, seed) = (&self.view, &self.plan.strips, self.stage, self.light, self.view.k, row.seed);
        let deep = row.d - row.next;
        let every = 1.0 / many;
        for i in (e.lo / every).floor() as i64..=(e.hi / every).ceil() as i64 {
            if hash(i, seed + 9) > clamp(deep / 2.0, 0.15, 0.8) { continue; }
            let (s, d) = ((i as f64 + 0.8 * hash(i, seed + 5)) * every, row.d - deep * mix(0.12, 0.9, hash(i, seed + 10)));
            let g = plan.ground(stage, d, s);
            let q = v.px(g);
            if !q[0].is_finite() || q[2] < 0.9 || !on(e, [q[0], q[1]]) || stage.grows(g[0], g[2]) <= 0.1 || self.plan.stands.iter().any(|a| (s - a[0]).abs() < 0.8 * a[2] && (d - a[1]).abs() < 0.9 * a[2]) { continue; }
            if stage.trees().iter().any(|t| (s - plan.beside(t.base)).abs() < 0.3 + 2.0 * t.trunk_r && (d - plan.along(t.base)).abs() < 1.0) { continue; }
            let r = clamp(0.075 * v.unit(q[2]) * mix(0.75, 1.2, hash(i, seed + 6)), 3.4 * k, 17.0 * k);
            let dye = if hash(i, seed + 7) < 0.55 { l.dyes[0] } else { l.dyes[2] };
            let gel = Gel::plain(mul(l.gel(dye, 0.75), if front { 1.4 } else { 1.0 }));
            let turn = hash(i, seed + 8) * TAU;
            for j in 0..5 { let a = turn + j as f64 / 5.0 * TAU; cuts.leaf(Way::Instead, &gel, [q[0] + 0.24 * r * a.cos(), q[1] + 0.24 * r * a.sin()], a, 0.8 * r, 0.26 * r, 0.0, true); }
            if r > 5.0 * k { cuts.dot(Way::Instead, &Gel::plain([1.0; 3]), [q[0], q[1]], 0.13 * r); }
        }
    }
}
