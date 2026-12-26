//! The sky. By day thin black ridges run across it like water around stones, by night the whole block is left standing and only the lights are cut.
use crate::{inks::PAPER, marks::*};
use arveni::model::{Moon, Time};
use g_core::*;
use g_draw::*;

const A: [f64; 4] = [1.0, 0.0, 0.0, 1.0];
/// Half the width of sun and moon, in radians
pub fn disc(time: Time) -> f64 { match time { Time::Dawn => 0.06, Time::Day => 0.055, Time::Dusk => 0.068, Time::Night => 0.05 } }
/// So many ridges cross the part of the sky that the first camera of a shot sees
pub const RIDGES: usize = 18;
pub const STARS: usize = 40;

/// Something that the ridges bend around: where it is, and half its width and height
struct Stone { az: f64, el: f64, w: f64, h: f64 }
/// Where a ridge that is at height `el` passes, like water around a round stone, stretched to the size of this one. It keeps to the side of it where it `began`.
fn bent(az: f64, el: f64, began: f64, s: &Stone) -> f64 {
    let up = if began >= s.el { 1.0 } else { -1.0 };
    let (x, c) = ((az - s.az) / s.w, ((el - s.el) / s.h * up).max(0.0));
    s.el + s.h * up * (c * c + 1.05 * (-x * x).exp()).sqrt()
}

pub fn sky(pen: &mut Pen, stage: &dyn Stage, state: &State, view: &View) {
    let (sky, k) = (stage.sky(), view.k);
    let (sun, r) = ([sky.light[0].atan2(-sky.light[2]), clamp(sky.light[1], -1.0, 1.0).asin()], disc(sky.time));
    let night = sky.time == Time::Night;
    let first = View::new(stage.cams(state.shot).first().copied().unwrap_or(state.cam), view.w, view.h);
    let mut stones: Vec<Stone> = sky.clouds.iter().map(|c| Stone { az: c.az, el: c.el, w: 1.12 * c.w, h: 1.25 * c.h }).collect();
    let room = if night { 3.1 } else { 1.7 };
    stones.push(Stone { az: sun[0], el: sun[1], w: room * r, h: room * r });
    ridges(pen, stage, &first, view, &stones);
    if night { stars(pen, sky, &first, view); moon(pen, sky, view, sun, r); } else {
        if sky.time == Time::Day {
            let ring: Vec<Dot> = (0..60).map(|i| { let a = i as f64 / 60.0 * TAU; Dot::new(view.sky(sun[0] + r * a.cos() / sun[1].cos(), sun[1] + r * a.sin()), k * 3.4) }).collect();
            pen.line(&ring, true, &black(true, Mind::Free));
        }
    }
    for c in &sky.clouds { cloud(pen, c, view, night); }
}

/// The ridges are planned with the camera that opens the shot, so they stay where they are when it moves. By night these lines are cuts, and only the sky low
/// over the horizon has them: it has the last light, and whoever stands before it can be seen.
fn ridges(pen: &mut Pen, stage: &dyn Stage, first: &View, view: &View, stones: &[Stone]) {
    const STEP: f64 = 0.012;
    let night = stage.sky().time == Time::Night;
    let tilt = first.cam.f[1].asin();
    let (top, low) = (tilt + (1.0 / first.cam.s).atan(), (tilt - (1.0 / first.cam.s).atan()).max(0.0));
    let step = ((top - low) / if night { 1.5 } else { 1.0 } / RIDGES as f64).max(0.004);
    let (fog, seed) = (stage.film().place.fog, stage.film().seed as f64);
    let half = view.half + 0.2;
    let (from, to) = (((view.yaw - half) / STEP).floor() as i64, ((view.yaw + half) / STEP).ceil() as i64);
    for i in 0..(1.35 / step).min(90.0) as usize {
        // Closer together toward the horizon
        let el = low + step * (i as f64 + 0.35) * (0.72 + 0.28 * (i as f64 / RIDGES as f64).min(1.0));
        let deep = if night { 1.0 - smooth(0.0, 0.62, (el - low) / (top - low)) } else { 1.0 };
        if el > top + 0.3 || deep <= 0.0 { break; }
        let dots: Vec<Dot> = (from..=to).filter_map(|j| {
            let az = j as f64 * STEP;
            let at = stones.iter().fold(el + 0.12 * step * noise(az * 7.0, i as f64 * 3.1, seed), |e, s| bent(az, e, el, s));
            let p = view.sky(az, at);
            // Where it swells and where it ends is written on the sky
            let live = noise(az * 4.2, i as f64 * 5.7, seed + 3.0) + 0.35 * noise(az * 13.0, i as f64 * 2.9, seed + 8.0);
            let wide = if night { (0.85 - 0.5 * fog) * step * view.foc / view.k * smooth(0.42 - 0.95 * deep, 0.95 - 0.95 * deep, live) } else { smooth(-0.32 + 0.9 * fog, 0.1 + 0.9 * fog, live) * mix(2.2, 4.4, smooth(-0.1, 0.6, live)) };
            p[0].is_finite().then(|| Dot::new(p, wide * view.k))
        }).collect();
        pen.line(&dots, false, &if night { nib(A, false, Mind::Free) } else { black(true, Mind::Free) });
    }
}

/// Paper with a straight lower edge. By night it is the color of the sky, cut in level strips.
fn cloud(pen: &mut Pen, c: &Cloud, view: &View, night: bool) {
    let n = 5 + (hash((c.seed * 991.0) as i64, 1) * 3.0) as usize;
    let puff = |x: f64| -> f64 {
        // Round heads side by side, the highest near the middle
        (0..n).map(|i| {
            let r = |j| hash((c.seed * 991.0) as i64 + i as i64, j);
            let at = -0.8 + 1.6 * (i as f64 + 0.3 + 0.4 * r(2)) / n as f64;
            let (w, h) = (1.45 / n as f64 * (0.8 + 0.5 * r(3)), (1.0 - at * at).sqrt() * (0.62 + 0.42 * r(4)));
            let u = (x - at) / w;
            if u.abs() < 1.0 { h * (1.0 - u * u).sqrt().max(0.0).powf(0.8) } else { 0.0 }
        }).fold(0.13 * (1.0 - x * x).max(0.0).sqrt(), f64::max)
    };
    let at = |x: f64, y: f64| view.sky(c.az + c.w * x, c.el - 0.6 * c.h + 1.7 * c.h * y);
    let k = view.k;
    if night {
        for row in 0..7 {
            let y = (row as f64 + 0.25) / 7.5;
            // One cut for every stretch where the cloud is this high
            let mut run: Option<f64> = None;
            for i in 0..=120 {
                let x = -1.0 + i as f64 / 60.0;
                let inside = puff(x) > y && i < 120;
                match (run, inside) {
                    (None, true) => run = Some(x),
                    (Some(from), false) => {
                        run = None;
                        if x - from > 0.06 { wedge(pen, at(from, y), at(x, y), 0.0, (1.7 * c.h / 7.5 * view.foc * 0.66).min(9.0 * k), 0.25 + 0.5 * hash(row, (c.seed * 991.0) as i64), 0.0, &nib(if row > 3 { PAPER } else { A }, false, Mind::Free)); }
                    }
                    _ => {}
                }
            }
        }
        return;
    }
    let top: Vec<P> = (0..=96).map(|i| -1.0 + i as f64 / 48.0).map(|x| at(x, puff(x))).collect();
    let mut shape = top.clone();
    shape.push(at(1.0, 0.0));
    shape.push(at(-1.0, 0.0));
    if shape.iter().flatten().any(|x| !x.is_finite()) { return; }
    pen.fill(&[shape], 0.0, &nib(PAPER, false, Mind::Free));
    let line: Vec<Dot> = top.iter().enumerate().map(|(i, p)| { let x = -1.0 + i as f64 / 48.0; Dot::new(*p, k * 4.6 * smooth(0.03, 0.3, puff(x)) * (0.75 + 0.25 * noise(x * 4.0, c.seed * 50.0, 1.0))) }).collect();
    pen.line(&line, false, &black(true, Mind::Free));
    wedge(pen, at(-1.04, 0.0), at(1.06, 0.0), 0.0, 6.5 * k, 0.4, 0.0, &black(true, Mind::Free));
    // Two or three black cuts below its heads, where it is in its own shadow
    for i in 0..3 {
        let r = |j| hash((c.seed * 991.0) as i64 + 40 + i, j);
        let (x, y) = (-0.5 + 0.42 * i as f64 + 0.2 * r(1), 0.1 + 0.11 * ((i as f64 * 1.7).sin() + 1.0));
        wedge(pen, at(x - 0.22, y), at(x + 0.12 + 0.2 * r(2), y), 0.0, 4.2 * k, 0.6, 0.0, &black(true, Mind::Free));
    }
}

/// The brightest ones that the shot can see
fn stars(pen: &mut Pen, sky: &SkyState, first: &View, view: &View) {
    let k = view.k;
    let seen = sky.stars.iter().filter(|s| { let p = first.sky(s.az, s.el); p[0].is_finite() && p[0] > -0.15 * first.w && p[0] < 1.15 * first.w && p[1] > -0.2 * first.h && p[1] < first.h });
    for (i, s) in seen.take(STARS).enumerate() {
        let p = view.sky(s.az, s.el);
        if !p[0].is_finite() || p[0] < -40.0 * k || p[0] > view.w + 40.0 * k { continue; }
        let r = k * mix(6.0, 19.0, (1.0 - i as f64 / STARS as f64).powi(3));
        let turn = 0.5 * (s.seed.fract() - 0.5);
        // Four points: long up and down, shorter to the sides
        let star: Vec<P> = (0..8).map(|j| {
            let a = j as f64 / 8.0 * TAU + turn;
            let r = r * match j { 2 | 6 => 1.0, 0 | 4 => 0.68, _ => 0.2 };
            [p[0] + r * a.cos(), p[1] + r * a.sin()]
        }).collect();
        pen.fill(&[star], 0.0, &nib(PAPER, false, Mind::Free));
    }
}

/// Three rings of short cuts stand around the moon and point away from it
fn moon(pen: &mut Pen, sky: &SkyState, view: &View, at: [f64; 2], r: f64) {
    let c = view.sky(at[0], at[1]);
    if !c[0].is_finite() { return; }
    let size = r * view.foc;
    if sky.moon == Moon::Crescent {
        let o = [c[0] + 0.42 * size, c[1] - 0.16 * size];
        pen.fill(&[(0..64).map(|i| { let a = i as f64 / 64.0 * TAU; [o[0] + 0.9 * size * a.cos(), o[1] + 0.9 * size * a.sin()] }).collect()], 0.0, &nib(A, true, Mind::Free));
    }
    for (ring, (from, to, n)) in [(1.3, 1.62, 30), (1.7, 2.12, 38), (2.2, 2.85, 46)].into_iter().enumerate() {
        for i in 0..n {
            let h = |j| hash(i + 100 * ring as i64, j);
            let a = (i as f64 + 0.3 * h(1)) / n as f64 * TAU;
            let (s, k) = a.sin_cos();
            let p = |r: f64| [c[0] + size * r * k, c[1] + size * r * s];
            wedge(pen, p(from), p(mix(from, to, 0.6 + 0.4 * h(2))), 0.0, size * [0.13, 0.12, 0.1][ring], 0.15, 0.0, &nib(if ring == 0 { PAPER } else { A }, false, Mind::Free));
        }
    }
}
