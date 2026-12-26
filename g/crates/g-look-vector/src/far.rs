//! Things in the air and on the horizon: stars, clouds, headlands, light on the water, wind and loose leaves.
use crate::{palette::Palette, shape::*};
use arveni::model::{Species, Time};
use g_core::*;

/// The air at one moment. Fog is a poster's fog: a few flat steps of one color, and each thing gets one step as a whole.
#[derive(Clone, Copy)]
pub struct Air { pub amount: f64, pub clear: f64, pub eye: V3, pub color: V3 }
impl Air {
    /// The four steps are 0, 25, 50 and 80 %. Whoever walks into the next one takes a moment for it. The ground has the same steps, see `shelves` in WGSL.
    fn step(f: f64) -> f64 { 0.25 * smooth(0.09, 0.17, f) + 0.25 * smooth(0.33, 0.42, f) + 0.3 * smooth(0.59, 0.69, f) }
    pub fn over(&self, p: V3) -> f64 { Air::step(fog(self.amount, self.clear, len(sub(p, self.eye)))) }
    /// In front of the sky: a layer 12 m deep that we look through at an angle
    fn sky(&self, el: f64) -> f64 { Air::step(fog(self.amount, self.clear, 12.0 / el.sin().max(0.001))) }
}

fn aim(az: f64, el: f64) -> V3 { [az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()] }
/// Far enough to be sky, near enough for the camera's far plane
const SKY: f64 = 1500.0;

/// Clouds that would only show as scraps on both sides of a trunk
pub fn behind_trunks(stage: &dyn Stage, cam: &Cam) -> Vec<bool> {
    stage.sky().clouds.iter().map(|c| {
        let q = cam.project(aim_from(cam, c));
        stage.trees().iter().any(|t| {
            let (foot, fork) = (cam.project(t.base), cam.project(add(t.base, [0.0, t.trunk_h * 2.1, 0.0])));
            let wide = 2.0 * (c.w * 0.62).max(0.062) * cam.s / cam.aspect;
            q[2] > 0.0 && foot[2] > 0.3 && q[1] > foot[1] && q[1] < fork[1] && (q[0] - mix(foot[0], fork[0], 0.6)).abs() < wide + t.trunk_r * cam.s / foot[2] / cam.aspect
        })
    }).collect()
}
fn aim_from(cam: &Cam, c: &Cloud) -> V3 { mad(cam.eye, aim(c.az, c.el), SKY) }

/// `clear` says whether a cloud may be there: its number, place, and half its size. Lettering needs a calm sky behind it.
pub fn sky(out: &mut Flat, stage: &dyn Stage, pal: &Palette, cam: &Cam, t: f64, air: &Air, clear: impl Fn(usize, V3, f64, f64) -> bool) {
    let sky = stage.sky();
    stars(out, stage, pal, cam, t, air);
    let sun = sky.light[0].atan2(-sky.light[2]);
    for (i, c) in sky.clouds.iter().enumerate() {
        let mut r = Rng::new((c.seed * 10.0) as i64 + 3);
        let drift = t * 0.0016;
        let (az, p) = (c.az + drift, mad(cam.eye, aim(c.az + drift, c.el), SKY));
        // Midday clouds come tall and round. Here every cloud is a stack of bars.
        let day = stage.sky().time == Time::Day;
        let w = (c.w * 0.62).max(if day { 0.04 } else { 0.062 }) * SKY;
        let h = (c.h.min(0.034) * SKY * 0.5).min(w * if day { 0.3 } else { 0.115 });
        let (first, hidden) = (out.count(), air.sky(c.el));
        if hidden > 0.79 || !clear(i, p, w, 2.5 * h) { continue; }
        let (near, high) = ((-(az - sun).abs() * 1.6).exp(), smooth(0.1, 0.4, c.el));
        let [low_top, high_top, low, high_low, hot] = pal.cloud;
        let (top, low) = (mix3(low_top, high_top, high), mix3(low, high_low, high * 0.8));
        let hot = mix3(low, hot, near * 0.75);
        let side = if r.next() < 0.5 { -1.0 } else { 1.0 };
        // Low over the horizon they are only streaks
        let rows: &[[f64; 3]] = if c.el < 0.15 && !day { &[[0.28, 1.0, 0.62], [0.0, 0.0, 1.0]] } else { match (c.seed / 17.3).rem_euclid(3.0) as usize {
            0 => &[[0.14, 1.2, 0.6], [0.34, 2.3, 0.3], [0.0, 0.0, 1.0]],
            1 => &[[-0.24, 1.15, 0.5], [0.0, 0.0, 1.0]],
            _ => &[[0.3, 1.25, 0.42], [-0.34, 1.05, 0.34], [0.0, 0.0, 1.0], [0.1, 2.35, 0.24]],
        } };
        let at = |x: f64, y: f64| add(p, add(mul(cam.r, x * side * w), mul(cam.u, y * h)));
        for [x, y, k] in rows { pill(out, at(*x, *y), cam.r, cam.u, w * k, h * 0.92, ink(mix3(low, top, 0.25 + y * 0.25)), ink(top)); }
        let (a, b, d, e) = (r.next(), r.next(), r.next(), r.next());
        pill(out, at(-0.12 - a * 0.1, -0.4), cam.r, cam.u, w * (0.58 + 0.25 * b), h * 0.45, ink(hot), ink(hot));
        let under = ink(mix3(low, top, 0.3));
        pill(out, at(0.35 + 0.3 * d, -1.75), cam.r, cam.u, w * (0.22 + 0.2 * e), h * 0.36, under, under);
        out.veil(first, air.color, hidden);
    }
    ranges(out, stage, pal, air);
    if stage.film().place.sea { glitter(out, stage, pal, cam, t, sun, air); }
}

fn stars(out: &mut Flat, stage: &dyn Stage, pal: &Palette, cam: &Cam, t: f64, air: &Air) {
    let sky = stage.sky();
    let spark = |out: &mut Flat, az: f64, el: f64, arm: f64, waist: f64, a: f64| {
        let a = a * (1.0 - air.sky(el) / 0.8);
        if a < 0.01 { return; }
        let c = mad(cam.eye, aim(az, el), SKY);
        let (r, u) = ([az.cos(), 0.0, az.sin()], [0.0, 1.0, 0.0]);
        let pts: [V3; 8] = std::array::from_fn(|k| { let (s, q) = (k as f64 / 8.0 * TAU).sin_cos(); let d = SKY * if k % 2 == 1 { waist } else { arm }; add(c, add(mul(r, q * d), mul(u, s * d))) });
        out.fill(&pts, c, faded(pal.star, a));
    };
    match sky.time {
        Time::Night => for (i, s) in sky.stars.iter().enumerate() {
            let blink = 0.75 + 0.25 * (t * (1.0 + s.seed * 1.4) + s.seed * 40.0).sin();
            // The brightest are four-pointed, the crowd is dots
            if s.size > 0.5 { let a = (0.0022 + 0.0046 * (s.size - 0.5)) * (0.7 + 0.3 * blink); spark(out, s.az, s.el, a * if i % 3 == 0 { 1.7 } else { 1.2 }, a * 0.26, 0.96); }
            else { let a = 0.00055 + 0.0014 * s.size; spark(out, s.az, s.el, a, a * 0.92, (0.35 + 0.9 * s.size) * blink); }
        },
        Time::Dusk => for i in 0..46 {
            let mut r = Rng::new(i + 900);
            let (az, el) = (-1.6 + r.next() * 2.6, 0.27 + r.next() * 0.35);
            let s = 0.0007 + r.next() * 0.0011;
            let s = s * (0.75 + 0.25 * (t * (1.0 + r.next()) + i as f64).sin());
            spark(out, az, el, s * 1.7, s * 0.42, 0.75 * smooth(0.26, 0.42, el));
        },
        _ => {}
    }
}

/// Each range of land is two flat ridges, one in front of the other
fn ranges(out: &mut Flat, stage: &dyn Stage, pal: &Palette, air: &Air) {
    let level = stage.level();
    for h in stage.headlands() {
        let hidden = Air::step(fog(air.amount, air.clear, h.dist));
        let [a, b] = pal.ranges[h.index.min(2)].map(|c| mix3(c, air.color, hidden));
        let n = h.ridge.len();
        let foot: Vec<V3> = h.ridge.iter().map(|p| [p[0], level, p[2]]).collect();
        let fold: Vec<V3> = h.ridge.iter().enumerate().map(|(i, p)| {
            let (i, end) = (i as f64, n as f64 - 1.0 - i as f64);
            [p[0], level + (p[1] - level) * (0.56 + 0.16 * (i * 0.19 + h.index as f64 * 2.0).sin()) * smooth(0.0, 9.0, i) * smooth(0.0, 9.0, end), p[2]]
        }).collect();
        out.strip(&h.ridge, &foot, ink(a), ink(mix3(a, mix3(pal.warm, air.color, hidden), 0.22)));
        out.strip(&fold, &foot, ink(b), ink(b));
    }
}

/// Dashes of light that breathe on the water, gathered under the sun or moon
#[allow(clippy::too_many_arguments)]
fn glitter(out: &mut Flat, stage: &dyn Stage, pal: &Palette, cam: &Cam, t: f64, sun: f64, air: &Air) {
    // On a plain the water begins far away, and the dashes stay on it
    let high = cam.eye[1] - stage.level();
    let wet = |az: f64, down: f64| { let q = mad(cam.eye, aim(az, 0.0), high / down.tan()); stage.shore(q[0]).is_some_and(|z| q[2] < z - 2.0) };
    let from = out.count();
    for i in 0..74 {
        let mut r = Rng::new(i + 300);
        let k = i as f64;
        let v = k / 74.0;
        let (down, spread) = (0.0075 + 0.2 * v.powf(1.7), 0.045 + 0.13 * v);
        let side = if r.next() < 0.62 { (r.next() - 0.5) * spread } else { (r.next() - 0.5) * 2.4 };
        let path = side.abs() < spread;
        let az = sun + side + 0.002 * (t * 0.8 + k).sin();
        let (pace, phase) = (1.0 + r.next() * 1.1, r.next() * TAU);
        let pulse = ((t * pace + phase).sin() * 0.6 + 0.5).max(0.0);
        if !wet(az, down) { continue; }
        const D: f64 = 420.0;
        let p = mad(cam.eye, aim(az, -down), D);
        let h = D * (0.0007 + 0.0034 * v);
        let w = D * (0.012 + 0.03 * v) * if path { 1.15 } else { 0.9 } * (0.55 + 0.9 * r.next()) * pulse;
        let [far, near, off_far, off_near] = pal.glitter;
        let c = if path { ink(if v < 0.35 { far } else { near }) } else { faded(if v < 0.3 { off_far } else { off_near }, 0.85) };
        if w > h * 1.2 { pill(out, p, cam.r, cam.u, w, h * clamp01(pulse * 2.0), c, c); }
    }
    out.veil(from, air.color, 0.75 * Air::step(fog(air.amount, air.clear, 420.0)));
}

/// The camera at any moment of a shot, as it was planned
fn cam_at(cams: &[Cam], u: f64) -> Cam {
    let x = clamp01(u) * (cams.len() - 1) as f64;
    let i = (x as usize).min(cams.len().saturating_sub(2));
    let (a, b, f) = (&cams[i], &cams[(i + 1).min(cams.len() - 1)], x - i as f64);
    Cam::new(mix3(a.eye, b.eye, f), mix3(a.target, b.target, f), mix(a.fov, b.fov, f), a.aspect)
}

/// Strokes that show where the air goes. Each keeps the course it was born with. `strength` is the wind at any moment.
pub fn wind(out: &mut Flat, stage: &dyn Stage, pal: &Palette, s: &State, strength: impl Fn(f64) -> f64) {
    let (cams, start) = (stage.cams(s.shot), s.t - s.tau);
    let dur = stage.film().shots.get(s.shot).map_or(1.0, |x| x.dur);
    if cams.is_empty() { return; }
    for i in 0..9 {
        let k = i as f64;
        let (life, off) = (1.35 + 0.35 * (k * 0.37).fract(), k * 0.61);
        let round = ((s.t + off) / life).floor();
        let born = round * life - off;
        let q = (s.t - born) / life;
        let power = smooth(0.5, 0.72, strength(born + 0.3));
        if power <= 0.0 || born + life * 0.5 < start { continue; }
        let mut r = Rng::new(i * 31 + round as i64 * 7 + 9);
        let at = cam_at(cams, (born - start) / dur);
        let d = len(sub(at.target, at.eye)) * (1.06 + r.next() * 0.5);
        let half = d / at.s;
        let go = if dot(stage.wind_dir(), at.r) < 0.0 { -1.0 } else { 1.0 };
        let long = half * (2.4 + r.next() * 1.1);
        let (x0, y0) = (-go * half * (0.1 + 1.5 * r.next()), half * (-0.25 + 1.05 * r.next()));
        let curl = if r.next() < 0.5 { half * (0.15 + 0.07 * r.next()) } else { 0.0 };
        let (turn, ph, amp) = (0.42 + 0.3 * r.next(), r.next() * TAU, half * (0.04 + 0.05 * r.next()));
        let c = mad(at.eye, at.f, d);
        let path = |u: f64| {
            let k = smooth(turn, turn + 0.26, u) * TAU;
            add(c, add(mul(at.r, x0 + go * (long * u + curl * k.sin())), mul(at.u, y0 + amp * (u * 5.0 + ph).sin() + curl * (1.0 - k.cos()))))
        };
        let head = (1.0 - (1.0 - q).powf(1.6)) * 1.5;
        let (a, b) = (clamp01(head - 0.5), clamp01(head));
        if b - a < 0.02 { continue; }
        let wide = half * 0.0075 * (0.7 + 0.6 * r.next());
        const N: usize = 90;
        let (l, m): (Vec<V3>, Vec<V3>) = (0..=N).map(|k| {
            let v = k as f64 / N as f64;
            let u = mix(a, b, v);
            let p = path(u);
            let side = norm(cross(s.cam.f, norm(sub(path(u + 0.004), path(u - 0.004)))));
            let w = wide * (TAU / 2.0 * v.powf(1.4)).sin().max(0.0).powf(0.7);
            (mad(p, side, w), mad(p, side, -w))
        }).unzip();
        let c = faded(pal.air, 0.72 * power * smooth(0.0, 0.12, q) * smooth(0.0, 0.2, 1.0 - q));
        out.strip(&l, &m, c, c);
    }
}

pub fn leaves(out: &mut Flat, stage: &dyn Stage, pal: &Palette, s: &State, air: &Air) {
    // A pine gives off thin sprigs, a birch small round leaves
    let (big, fat) = match stage.trees().first().map(|t| t.species) { Some(Species::Pine) => (1.0, 0.16), Some(Species::Birch) => (0.85, 0.46), _ => (1.15, 0.42) };
    for f in &s.loose {
        if f.fade < 1e-3 { continue; }
        let a = norm([f.spin.cos(), f.spin.sin(), 0.35 * f.tilt.sin()]);
        let fold = 0.35 + 0.65 * (f.tilt + f.spin * 0.7).cos().abs();
        let [dark, light] = pal.fall[f.seed.rem_euclid(4) as usize];
        let from = out.count();
        leaf(out, f.p, a, mul(norm(cross(s.cam.f, a)), fold), f.size * big * f.fade, dark, light, fat);
        out.veil(from, air.color, air.over(f.p));
    }
}
