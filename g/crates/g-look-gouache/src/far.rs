//! Everything behind the hill: sky, sun or moon, stars, water or valley, headlands. Planned once per shot.
use crate::{ground, stroke::*};
use arveni::model::{Moon, Time};
use g_core::*;
use g_render::{shade::{aim, Palette}, solid};

/// A sparkle on the water comes and goes
pub struct Wave { pub depth: f64, pub stroke: Stroke, pub glint: bool }
pub struct Star { pub stroke: Stroke, pub pace: f64 }

pub struct Far { pub still: Vec<Fixed>, pub waves: Vec<Wave>, pub stars: Vec<Star> }

/// What part of the sky the cameras of a shot can see, as angles, with some room around it
struct Window { az: [f64; 2], el: [f64; 2] }
impl Window {
    fn of(cams: &[Cam]) -> Window {
        let mid = cams.get(cams.len() / 2).map_or(0.0, |c| c.f[0].atan2(-c.f[2]));
        let (mut az, mut el) = ([mid, mid], [0.0f64, 0.2f64]);
        for c in cams { for (x, y) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0), (0.0, 1.0), (0.0, -1.0)] {
            let d = norm(sub(c.unproject(x, y, 1.0), c.eye));
            let a = mid + (d[0].atan2(-d[2]) - mid + 3.0 * TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
            (az[0], az[1]) = (az[0].min(a), az[1].max(a));
            (el[0], el[1]) = (el[0].min(d[1].asin()), el[1].max(d[1].asin()));
        } }
        Window { az: [az[0] - 0.09, az[1] + 0.09], el: [el[0] - 0.05, (el[1] + 0.08).min(1.4)] }
    }
    fn wide(&self) -> f64 { self.az[1] - self.az[0] }
}
/// Right and up around a direction in the sky
fn around(az: f64, p: V3) -> (V3, V3) { let r = [az.cos(), 0.0, az.sin()]; (r, cross(r, p)) }

pub fn plan(stage: &dyn Stage, shot: usize, palette: &Palette) -> Far {
    let (sky, film, cams) = (stage.sky(), stage.film(), stage.cams(shot));
    let mut rng = Rng::new(shot as i64 * 977 + film.seed as i64);
    let mut r = move || rng.next();
    let win = Window::of(cams);
    let (sun_az, sun_el) = (sky.light[0].atan2(-sky.light[2]), sky.light[1].asin());
    let disc = palette.sky.disc_size;
    let mut still: Vec<Fixed> = Vec::new();

    // Three rounds, from broad to fine. Strokes run with the horizon, bend with the air, and circle the light.
    let share = win.wide() / 1.56 * (win.el[1] / 0.62).max(0.5);
    if ground::open(stage) { broad(&win, sky, disc, cams, shot, &mut r, &mut still); } else { for (n, long, wide, round, alpha) in [(2300.0, 0.2, 0.062, 0.0, 1.0), (5200.0, 0.1, 0.027, 1.0, 0.92), (5200.0, 0.052, 0.012, 2.0, 0.8)] { for _ in 0..(n * share) as usize {
        let (az, el) = (mix(win.az[0], win.az[1], r()), r().powf(1.15) * win.el[1] - 0.004);
        let p = aim(az, el);
        let turn = 0.55 * noise(az * 3.2, el * 6.0, shot as f64) + 0.25 * noise(az * 9.0, el * 14.0, 4.0);
        let to = [az - sun_az, el - sun_el];
        let far = to[0].hypot(to[1]);
        if far < disc * 1.16 { continue; } // the disc and its edge get their own strokes
        let (ring, pull) = (to[0].atan2(-to[1]), (-far * 3.4).exp());
        let (dx, dy) = (mix(turn.cos(), ring.cos(), pull), mix(turn.sin(), ring.sin(), pull));
        let (right, up) = around(az, p);
        let s = (0.75 + r() * 0.6) * if far < 0.16 { 0.5 } else { 1.0 };
        still.push((AT_SKY - round * 100.0, Stroke::new(p, AIR, add(mul(right, dx), mul(up, dy)), long * s, [0.0, 1.0, 0.0], wide * s, r()).alpha(alpha)));
    } } }
    // The sun or moon itself, laid in rings
    let crescent = sky.time == Time::Night && sky.moon == Moon::Crescent;
    for i in 0..1000 {
        // First the air close around it, then the disc, and its rim last with a finer brush
        let (q, a) = (disc * match i { 0..=259 => 1.16 + 0.34 * r(), 260..=779 => 0.93 * r().sqrt(), _ => 0.9 + 0.06 * r() }, r() * TAU);
        let fine = if i > 779 { 0.62 } else { 1.0 };
        let (az, el) = (sun_az + a.cos() * q / sun_el.cos(), sun_el + a.sin() * q);
        let p = aim(az, el);
        let (right, up) = around(az, p);
        let s = (0.7 + r() * 0.5) * disc / 0.068 * fine;
        let seed = r();
        if crescent && i > 259 { continue; }
        still.push((AT_SKY - 300.0, Stroke::new(p, AIR, add(mul(right, -a.sin()), mul(up, a.cos())), 0.034 * s, [0.0, 1.0, 0.0], 0.0095 * s, seed)));
    }
    if crescent { moon(sky.light, disc, &mut r, &mut still); }

    let mut stars = Vec::new();
    if sky.time == Time::Night { for s in &sky.stars { star(s, sky, disc, palette, &win, &mut stars); } }

    let mut waves = Vec::new();
    let eye = cams.get(cams.len() / 2).map_or([0.0, 5.0, 12.0], |c| c.eye);
    let low = (-win.el[0]).clamp(0.12, 1.2); // how far below the horizon anyone looks
    let wet = |p: V3| stage.shore(p[0]).is_some_and(|z| p[2] < z);
    if film.place.sea {
        // A light high above leaves no path, only scattered sparkles
        let path = smooth(1.1, 0.3, sky.light[1]);
        let n = (5200.0 * win.wide() / 1.56) as usize;
        for i in 0..n {
            let glint = i as f64 > n as f64 * 0.827;
            let az = if glint && r() < path { sun_az + (r() + r() - 1.0) * 0.2 } else { mix(win.az[0], win.az[1], r()) };
            let el = -0.0025 - r().powf(1.5) * low.min(0.4);
            let d = aim(az, el);
            let dist = (eye[1] - stage.level()) / -d[1];
            if !wet(mad(eye, d, dist)) { continue; }
            let s = if glint { 0.35 } else { 1.0 } * (0.6 + r() * 0.8);
            let k = clamp01(-el * 6.0);
            let mut stroke = Stroke::new(mad(eye, d, dist), Mesh::code(Mat::Sea, 0), [1.0, 0.0, 0.0], s * dist * mix(0.035, 0.12, k), [0.0, 1.0, 0.0], s * dist * mix(0.003, 0.017, k), r());
            if glint { stroke.tone = 1.0; }
            waves.push(Wave { depth: AT_SEA + (dist * 0.1).min(900.0) - if glint { 950.0 } else { 0.0 }, stroke, glint });
        }
    }
    if stage.shore(0.0) != Some(f64::INFINITY) {
        for _ in 0..(4200.0 * win.wide() / 1.56) as usize {
            let (az, el) = (mix(win.az[0], win.az[1], r()), -0.003 - r().powf(1.5) * low.min(0.5));
            let d = aim(az, el);
            let dist = (eye[1] - stage.level()) / -d[1];
            if wet(mad(eye, d, dist)) { continue; }
            let (s, k, slant) = (0.6 + r() * 0.8, clamp01(-el * 6.0), (r() - 0.5) * 0.5);
            still.push((AT_SEA + (dist * 0.1).min(900.0), Stroke::new(mad(eye, d, dist), VALLEY, [slant.cos(), 0.0, slant.sin()], s * dist * mix(0.045, 0.13, k), [0.0, 1.0, 0.0], s * dist * mix(0.005, 0.026, k), r())));
        }
    }

    for h in stage.headlands() { headland(h, stage.level(), &mut r, &mut still); }
    Far { still, waves, stars }
}

/// The sky over open ground. It often is most of the picture there, so it gets the same broad brush: patches of strokes pulled side by side
/// that cross each other, short ones only where a cloud or the light needs them.
fn broad(win: &Window, sky: &SkyState, disc: f64, cams: &[Cam], shot: usize, r: &mut dyn FnMut() -> f64, out: &mut Vec<Fixed>) {
    let light = [sky.light[0].atan2(-sky.light[2]), sky.light[1].asin()];
    let px = 540.0 * cams.get(cams.len() / 2).map_or(3.7, |c| c.s); // to one radian
    let (bottom, top) = (-0.01, win.el[1]);
    for (round, (wide, slim, times, busy)) in [(92.0, 4.4, 4.5, -1.0), (50.0, 5.2, 1.6, -0.08), (21.0, 5.5, 0.7, 0.12)].into_iter().enumerate() {
        let (wide, long) = (wide / px, wide * slim / px);
        let n = (win.wide() * (top - bottom) / (wide * long * 3.0) * times) as usize;
        for k in 0..n.min(4000) {
            // The finest ones shape the clouds
            let cloud = if round == 2 && k % 3 > 0 && !sky.clouds.is_empty() { sky.clouds.get(k % sky.clouds.len()) } else { None };
            // Evenly spread, or here and there nothing would be painted
            let (a, b, chance) = ((k as f64 * 0.754877666).fract(), (k as f64 * 0.569840291).fract(), r());
            let (az, el) = match cloud { Some(c) => (c.az + c.w * 1.25 * (2.0 * a - 1.0), c.el + c.h * 1.5 * (2.0 * b - 1.0)), None => (mix(win.az[0], win.az[1], a), mix(bottom, top, b)) };
            if cloud.is_none() && fbm(az * 2.6, el * 4.5, 31.0 + shot as f64) + 0.4 * (chance - 0.5) < busy { continue; }
            let to = [az - light[0], el - light[1]];
            let far = to[0].hypot(to[1]);
            if far < disc { continue; }
            // Level near the horizon, every which way higher up, and around the light close to it
            let free = smooth(0.0, 0.3, el);
            let turn = (1.1 * noise(az * 2.1, el * 3.4, shot as f64 + 4.0) + 0.7 * (r() - 0.5)) * mix(0.18, 1.0, free) * if cloud.is_some() { 0.4 } else { 1.0 };
            let (ring, pull) = (to[0].atan2(-to[1]), smooth(2.3 * disc, 1.15 * disc, far));
            let turn = turn + pull * ((ring - turn + TAU / 4.0).rem_euclid(TAU / 2.0) - TAU / 4.0);
            let near = mix(1.0, 0.45, smooth(2.8 * disc, 1.2 * disc, far));
            let (wide, long) = (wide * near * (0.7 + 0.6 * r()), long * near.sqrt() * (0.7 + 0.7 * r()));
            let (paint, brush) = (r(), r());
            for k in 0..((2.0 + r() * 3.0) / near) as usize {
                let (step, late) = ((k as f64 - 1.0) * wide * 0.82, (r() - 0.5) * 0.5 * long);
                let (az, el) = (az + (turn.cos() * late - turn.sin() * step) / el.cos().max(0.2), el + turn.sin() * late + turn.cos() * step);
                if (az - light[0]).hypot(el - light[1]) < disc + 0.4 * wide { continue; }
                let p = aim(az, el);
                let (right, up) = around(az, p);
                let mut s = Stroke::new(p, AIR, add(mul(right, turn.cos()), mul(up, turn.sin())), long * (0.8 + 0.4 * r()), [0.0, 1.0, 0.0], wide, paint);
                s.brush = ((brush * 8.0).floor() + k as f64) as f32 % 8.0;
                out.push((AT_SKY - round as f64 * 90.0 - out.len() as f64 * 0.004, s));
            }
        }
    }
}

/// A thin moon: first the sky where it is dark, then strokes along its curve
fn moon(light: V3, disc: f64, r: &mut dyn FnMut() -> f64, out: &mut Vec<Fixed>) {
    // The same two circles as `skyColor`: the disc, less one of radius 0.93 pushed to the upper right
    let right = norm(cross(light, [0.0, 1.0, 0.0]));
    let up = cross(right, light);
    let place = |x: f64, y: f64| norm(add(light, add(mul(right, x * disc), mul(up, y * disc))));
    let lit = |x: f64, y: f64| x.hypot(y) < 1.0 && (x - 0.46).hypot(y - 0.2) > 0.93;
    for _ in 0..700 {
        let (q, a, size, seed) = (1.2 * r().sqrt(), r() * TAU, 0.7 + 0.5 * r(), r());
        let (x, y) = (q * a.cos(), q * a.sin());
        // The color comes from the middle of the stroke, so that has to be well off the lit part
        if q < 1.06 && (x - 0.46).hypot(y - 0.2) > 0.88 { continue; }
        out.push((AT_SKY - 300.0, Stroke::new(place(x, y), AIR, add(mul(right, -a.sin()), mul(up, a.cos())), 0.42 * size * disc, [0.0, 1.0, 0.0], 0.13 * size * disc, seed)));
    }
    let mut n = 0;
    for _ in 0..60000 {
        if n >= 420 { break; }
        let (x, y) = (r() * 2.0 - 1.0, r() * 2.0 - 1.0);
        let (a, size, seed) = (y.atan2(x), 0.7 + 0.5 * r(), r());
        // Both ends of a stroke have to lie on the lit part, or the horns would fray
        let (dx, dy) = (-a.sin(), a.cos());
        let long = [0.62, 0.4, 0.24, 0.13].into_iter().map(|l| l * size).find(|l| [-0.42, 0.0, 0.42].iter().all(|k| lit(x + dx * l * k, y + dy * l * k)));
        let Some(long) = long else { continue };
        out.push((AT_SKY - 300.0, Stroke::new(place(x, y), AIR, add(mul(right, dx), mul(up, dy)), long * disc, [0.0, 1.0, 0.0], (0.1 * size).min(long * 0.5) * disc, seed)));
        n += 1;
    }
}

/// A star is a small thick dab. Bright ones get a second dab across, and short strokes of light around them.
fn star(s: &g_core::Star, sky: &SkyState, disc: f64, palette: &Palette, win: &Window, out: &mut Vec<Star>) {
    if s.az < win.az[0] || s.az > win.az[1] || s.el > win.el[1] { return; }
    // Clouds and the moon cover what is behind them
    if sky.clouds.iter().any(|c| ((s.az - c.az) / c.w).hypot((s.el - c.el) / (c.h * 1.4)) < 1.1) { return; }
    let p = aim(s.az, s.el);
    if dot(p, sky.light) > (disc * 1.6).cos() { return; }
    let low = smooth(0.0, 0.12, s.el);
    if low < 0.05 { return; }
    let (right, up) = around(s.az, p);
    let bit = |k: i64| hash((s.seed * 1e6) as i64, k);
    let warm = mix3(palette.sky.star, [1.0, 0.86, 0.55], 0.25 + 0.6 * bit(1));
    let mut dab = |p: V3, a: f64, long: f64, wide: f64, color: V3, alpha: f64, k: i64| {
        let d = add(mul(right, a.cos()), mul(up, a.sin()));
        out.push(Star { stroke: Stroke::new(p, DAB, d, long, color, wide, bit(k)).alpha(alpha * low).with(FILBERT, bit(k + 20)), pace: 0.7 + 1.6 * bit(k + 40) });
    };
    let size = 0.0022 + 0.0052 * s.size;
    let turn = (bit(2) - 0.5) * 1.1;
    if s.size > 0.55 {
        let glow = mix3(warm, palette.sky.glow, 0.55);
        // Rings of soft strokes that overlap, so they read as light turning around it
        for (ring, n, wide, alpha) in [(3.0, 15, 1.7, 0.09), (2.1, 12, 1.5, 0.14), (1.2, 9, 1.2, 0.26)] { for i in 0..n {
            let k = 100 + n * 20 + i;
            let a = (i as f64 + bit(k) * 0.8) / n as f64 * TAU;
            let far = size * ring * (0.8 + 0.4 * bit(k + 200));
            let q = norm(add(p, add(mul(right, a.cos() * far), mul(up, a.sin() * far))));
            dab(q, a + TAU / 4.0, size * ring * 1.05, size * wide, glow, alpha, k);
        } }
        dab(norm(add(p, mul(up, -size * 0.3))), turn + 0.9, size * 1.9, size * 1.5, mix3(warm, glow, 0.5), 1.0, 4);
    }
    dab(p, turn, size * 2.0, size * 1.15, warm, mix(0.72, 1.0, smooth(0.1, 0.4, s.size)), 3);
}

/// Strokes scattered over the folds of far land, so they follow its slopes and take its light
fn headland(h: &Headland, level: f64, r: &mut dyn FnMut() -> f64, out: &mut Vec<Fixed>) {
    let mut mesh = Mesh::default();
    solid::headlands(std::slice::from_ref(h), level, &mut mesh);
    let corner = |k: usize| { let v = &mesh.a[k * STRIDE..]; ([v[0] as f64, v[1] as f64, v[2] as f64], [v[3] as f64, v[4] as f64, v[5] as f64]) };
    // Choose triangles by the area they show us, not by their real one
    let mut sum = 0.0;
    let areas: Vec<f64> = (0..mesh.count() as usize / 3).map(|t| {
        let [a, b, c] = [0, 1, 2].map(|k| corner(t * 3 + k).0);
        let see = |p: V3| [p[0].atan2(-p[2]), p[1] / p[0].hypot(p[2])];
        let (a, b, c) = (see(a), see(b), see(c));
        sum += ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs();
        sum
    }).collect();
    if sum <= 0.0 { return; }
    for _ in 0..2600 {
        let want = r() * sum;
        let t = areas.partition_point(|a| *a < want).min(areas.len() - 1);
        let [a, b, c] = [0, 1, 2].map(|k| corner(t * 3 + k));
        let (mut u, mut v) = (r(), r());
        if u + v > 1.0 { (u, v) = (1.0 - u, 1.0 - v); }
        let on = |a: V3, b: V3, c: V3| add(mad(mul(a, 1.0 - u - v), b, u), mul(c, v));
        let (p, n) = (on(a.0, b.0, c.0), norm(on(a.1, b.1, c.1)));
        if p[1] < level + h.dist * 0.003 { continue; } // the waterline stays level
        let along = norm([-p[2], 0.0, p[0]]);
        let down = cross(along, n);
        let slant = (r() - 0.4) * 0.75;
        let d = norm(add(mul(along, slant.cos()), mul(down, slant.sin())));
        let long = h.dist * (0.024 + r() * 0.034);
        out.push((AT_LAND - h.index as f64 * 100.0, Stroke::new(p, Mesh::code(Mat::Headland, 0), d, long, n, h.dist * (0.0036 + r() * 0.0052), r()).tone((r() - 0.5) * 0.07).alpha(0.95)));
    }
}

pub fn lay(far: &Far, state: &State, pile: &mut Pile) {
    let (t, cam) = (state.t, &state.cam);
    for (depth, s) in &far.still { pile.put(*depth, *s); }
    for (i, s) in far.stars.iter().enumerate() {
        let mut stroke = s.stroke;
        stroke.alpha *= (0.86 + 0.14 * (t * s.pace * 1.6 + s.stroke.seed as f64 * 40.0).sin()) as f32;
        pile.put(AT_SKY - 350.0 - i as f64 * 0.01, stroke);
    }
    for w in &far.waves {
        let (mut s, seed) = (w.stroke, w.stroke.seed as f64);
        let show = if w.glint { smooth(0.35, 0.7, 0.5 + 0.5 * noise(seed * 90.0, t * 1.7, 0.0)) } else { 1.0 };
        if show <= 0.02 { continue; }
        s.p[0] += (t * 0.5 + seed * 9.0).sin() as f32 * s.long * 0.05;
        s.dir = f3(cam.r);
        s.alpha = 0.95 * show as f32;
        pile.put(w.depth, s);
    }
}
