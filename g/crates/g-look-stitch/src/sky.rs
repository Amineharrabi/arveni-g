//! Sky and sea are cloth. What is in them is sewn on it: a spiral of gold for the sun, chain stitch around a cloud, a star of eight stitches, and rows of running stitch for water.
use crate::{sew::*, thread::*, yarn::Yarn};
use arveni::model::{Moon, Time};
use g_core::*;
use g_draw::{Facts, View, Who, P};

/// Azimuth and elevation of a direction, as the sky counts them
fn angles(d: V3) -> [f64; 2] { [d[0].atan2(-d[2]), clamp(d[1], -1.0, 1.0).asin()] }
/// Half as wide as the sun or the moon, in radians
const DISC: f64 = 0.046;
pub const TURNS: f64 = 9.0;
pub const STARS: usize = 35;
/// Rows of the sea on the picture: pixels between them far out and close by, and how long a stitch and its gap are
const ROWS: [f64; 2] = [9.0, 26.0];
const WAVE: [f64; 2] = [26.0, 14.0];

fn sky(p: P, hand: &Hand) -> bool { hand.seen.at(p).is_none_or(|s| s.who == 0) }
/// What hangs in the sky, and nothing that something stands in front of
fn hang(hand: &Hand, s: Stitch, seed: i64, out: &mut Vec<Stitch>) { if let Some(s) = hand.clip(s, |p, _| sky(p, hand)) { out.push(hand.alive(s, seed)); } }

/// Chain stitch: loops that each begin inside the one before
fn chain(hand: &Hand, path: &Path, step: f64, fat: f64, wide: f64, ink: V3, seed: i64, out: &mut Vec<Stitch>) {
    let n = (path.long() / step).round().max(1.0);
    for i in 0..n as i64 {
        let (a, b) = (path.at((i as f64 - 0.12).max(0.0) / n * path.long()), path.at((i as f64 + 1.0) / n * path.long()));
        for side in [-1.0, 1.0] { hang(hand, Stitch { bow: side * fat, ..Stitch::new(a, b, wide, ink) }, seed + i * 2 + (side > 0.0) as i64, out); }
    }
}

/// A cloud: bumps above and a flat foot, from left to right and back, in radians from its middle
fn cloud(c: &Cloud) -> Vec<P> {
    let n = 5;
    let seed = c.seed as i64 * 7;
    // Middle and half size of each bump
    let bumps: Vec<[f64; 4]> = (0..n).map(|b| {
        let x = mix(-0.70, 0.70, b as f64 / (n - 1) as f64);
        [x, 0.62 * (1.0 - (x * 1.1).powi(2)).max(0.0) + 0.3 * (hash(seed + b, 4) - 0.5) - 0.28, 0.28 + 0.08 * hash(seed + b, 3), 0.42 + 0.16 * hash(seed + b, 5)]
    }).collect();
    let mut out = Vec::new();
    for (i, b) in bumps.iter().enumerate() {
        for q in 0..=26 {
            // Only the outer two go on down to the foot
            let t = std::f64::consts::PI * mix(if i == 0 { 1.45 } else { 0.98 }, if i == bumps.len() - 1 { -0.45 } else { 0.02 }, q as f64 / 26.0);
            let p = [b[0] + b[2] * t.cos(), b[1] + b[3] * t.sin()];
            // Only what no other bump covers
            if p[1] > -0.62 && bumps.iter().enumerate().all(|(j, o)| j == i || ((p[0] - o[0]) / o[2]).hypot((p[1] - o[1]) / o[3]) > 1.0) { out.push([c.w * p[0], c.h * p[1]]); }
        }
    }
    let (a, b) = (out[0], out[out.len() - 1]);
    for q in 1..=8 { out.push([mix(b[0], a[0], q as f64 / 8.0), mix(b[1], a[1], q as f64 / 8.0) - 0.1 * c.h * (std::f64::consts::PI * q as f64 / 8.0).sin()]); }
    out
}

pub fn sew(hand: &Hand, facts: &Facts, first: &View, yarn: &Yarn) -> Vec<Stitch> {
    let (stage, v, k) = (facts.stage, &hand.view, hand.k);
    let s = stage.sky();
    let mut out = Vec::new();
    let night = s.time == Time::Night;
    // Stars that lie apart, the bright ones first
    let mut stars: Vec<&Star> = Vec::new();
    for q in &s.stars { if stars.len() < STARS && stars.iter().all(|o| (o.az - q.az).hypot(o.el - q.el) > 0.05) { stars.push(q); } }
    for (n, q) in stars.iter().enumerate() {
        let c = v.sky(q.az, q.el);
        if !c[0].is_finite() || c[0] < -40.0 || c[0] > v.w + 40.0 || c[1] < -40.0 || c[1] > v.h { continue; }
        let r = mix(5.0, 15.0, clamp01(q.size)) * k;
        for i in 0..8 {
            let t = i as f64 / 8.0 * TAU + 0.4 * (q.seed - 0.5);
            let l = r * if i % 2 == 0 { 1.0 } else { 0.55 };
            hang(hand, Stitch::new([c[0] + t.cos() * 1.6 * k, c[1] + t.sin() * 1.6 * k], [c[0] + t.cos() * l, c[1] + t.sin() * l], if q.size > 0.5 { THIN * k } else { 2.2 * k }, yarn.metal), 2_000_000 + n as i64 * 8 + i, &mut out);
        }
    }
    light(hand, stage, yarn, night, &mut out);
    for (n, c) in s.clouds.iter().enumerate() {
        let seed = 2_200_000 + n as i64 * 5000;
        let path = |p: Vec<P>| Path::new(p.into_iter().map(|q| v.sky(c.az + q[0] / c.el.cos(), c.el + q[1])).filter(|p| p[0].is_finite()).collect());
        let line = path(cloud(c));
        if line.p.len() < 5 { continue; }
        chain(hand, &line, 15.0 * k, 3.4 * k, THIN * k, yarn.cloud, seed, &mut out);
        // Three rows inside, the lowest one the longest
        for r in 0..3 {
            let (y, half) = (mix(-0.38, 0.18, r as f64 / 2.0) * c.h, mix(0.78, 0.4, r as f64 / 2.0) * c.w);
            let row = path((0..=12).map(|i| [mix(-half, half, i as f64 / 12.0) + 0.06 * c.w * (hash(seed, r) - 0.5), y]).collect());
            if row.p.len() > 1 { running(&row, 17.0 * k, 9.0 * k, THIN * k, yarn.cloud, seed + 3000 + r * 400, |s, id| hang(hand, s, id, &mut out)); }
        }
    }
    for (n, h) in stage.headlands().iter().enumerate().rev() {
        let me = Who::Land(n).code(0);
        for line in v.line(&h.ridge) {
            let path = Path::new(line);
            // A thread this thin line lies right on the edge, so the land is looked for just below it
            stem(&path, 10.0 * k, 0.8 * k, yarn.land, 2_600_000 + n as i64 * 4001, |_| 3.6 * k, |s, id| if let Some(s) = hand.clip(s, |p, _| hand.seen.at([p[0], p[1] + 4.0]).is_none_or(|s| s.who == me)) { out.push(hand.alive(s, id)); });
        }
    }
    horizon(hand, stage, yarn, &mut out);
    if let Some(shore) = stage.shore(0.0) { sea(hand, stage, first, shore.is_finite(), yarn, &mut out); }
    out
}

/// The sun is laid in gold from the middle outward. The moon is satin.
fn light(hand: &Hand, stage: &dyn Stage, yarn: &Yarn, night: bool, out: &mut Vec<Stitch>) {
    let (v, k, s) = (&hand.view, hand.k, stage.sky());
    let [az, el] = angles(s.light);
    let c = v.sky(az, el);
    let big = if s.behind { 1.75 } else { 1.0 };
    let r = DISC * big * v.foc;
    if !c[0].is_finite() || c[0] < -3.0 * r || c[0] > v.w + 3.0 * r || c[1] < -3.0 * r || c[1] > v.h + 3.0 * r { return; }
    if night {
        let round = |r: f64, d: P| (0..48).map(|i| { let t = i as f64 / 48.0 * TAU; [c[0] + d[0] + r * t.cos(), c[1] + d[1] + r * t.sin()] }).collect::<Vec<P>>();
        let shape = if s.moon == Moon::Full { round(r, [0.0; 2]) } else {
            // The outer rim, and back along the edge of the shadow
            let tilt = -0.5;
            let rim = |r: f64, d: f64, i: usize| { let t = tilt + mix(1.2, -1.2, i as f64 / 24.0) + TAU / 2.0; [c[0] + d * tilt.cos() + r * t.cos(), c[1] + d * tilt.sin() + r * t.sin()] };
            let horn = 1.2f64;
            // The second circle passes through the same two horns
            let (r2, d) = (0.92 * r, r * horn.cos().abs());
            let half = (r * horn.sin() / r2).min(1.0).asin();
            let mid = -d + (r2 * half.cos());
            (0..=24).map(|i| rim(r, 0.0, i)).chain((0..=24).map(|i| { let t = tilt + mix(-half, half, i as f64 / 24.0) + TAU / 2.0; [c[0] + mid * tilt.cos() + r2 * t.cos(), c[1] + mid * tilt.sin() + r2 * t.sin()] })).collect()
        };
        satin(&[shape], [0.94, 0.34], c, 3.0 * k, |a, b, row| {
            shorten(Stitch { arch: 0.5, ..Stitch::new(a, b, USUAL * k, yarn.cream) }, LONG * k, 2_300_000 + row * 64, |s, id| hang(hand, s, id, out));
        });
        return;
    }
    // A long lens makes it larger. The thread stays as thick as it is, so there are more turns.
    let turns = (r / (8.0 * k)).max(TURNS);
    let at = |t: f64| { let q = t * turns * TAU + 0.8; let r = r * (t * 0.97 + 0.03); [c[0] + r * q.cos(), c[1] + r * q.sin()] };
    let path = Path::new((0..=(turns * 40.0) as i32).map(|i| at(i as f64 / (turns * 40.0))).collect());
    let wide = clamp(0.9 * r / turns, 2.6 * k, 7.0 * k);
    let n = (path.long() / (16.0 * k)).round().max(8.0);
    let mut from = 0.0;
    running(&path, path.long() / n, 0.0, wide, yarn.metal, 2_300_000, |s, _| {
        let long = s.long();
        if let Some(s) = hand.clip(s, |p, _| sky(p, hand)) { out.push(Stitch { make: Make::Metal, arch: 0.0, twist: from / (3.4 * k), ..s }); }
        from += long;
    });
    // Rays, long and short, with some air between them and the disc
    for i in 0..32 {
        let t = (i as f64 + 0.5) / 32.0 * TAU;
        let (a, b) = (1.22 * r, if i % 2 == 0 { 1.72 } else { 1.48 } * r);
        let s = Stitch::new([c[0] + t.cos() * a, c[1] + t.sin() * a], [c[0] + t.cos() * b, c[1] + t.sin() * b], 3.0 * k, yarn.metal);
        shorten(s, LONG * k, 2_310_000 + i * 8, |s, id| hang(hand, s, id, out));
    }
}

/// Where water or a plain meets the sky
fn horizon(hand: &Hand, stage: &dyn Stage, yarn: &Yarn, out: &mut Vec<Stitch>) {
    let (v, k) = (&hand.view, hand.k);
    let ink = if stage.shore(0.0).is_some() { yarn.water } else { yarn.soil[0] };
    let step = 24.0 * k / v.foc;
    let line = v.sweep(step, |_| 0.0);
    for (i, w) in line.windows(2).enumerate() {
        let id = ((v.yaw - v.half) / step).floor() as i64 + i as i64;
        hang(hand, Stitch { arch: 0.25, ..Stitch::new(along(w[0], w[1], 0.02), along(w[0], w[1], 0.98), 3.0 * k, ink) }, 2_700_000 + id, out);
    }
}

/// Rows of running stitch, each at the same depth of water for the whole shot. They move on by a third of a stitch every second pose.
fn sea(hand: &Hand, stage: &dyn Stage, first: &View, beach: bool, yarn: &Yarn, out: &mut Vec<Stitch>) {
    let (v, k, level) = (&hand.view, hand.k, stage.level());
    let eye = first.cam.eye;
    let high = eye[1] - level;
    if high < 0.05 { return; }
    let [sun, _] = angles(stage.sky().light);
    let (on, all) = (WAVE[0] * k / first.foc, (WAVE[0] + WAVE[1]) * k / first.foc);
    let mut down = ROWS[0] * k / first.foc;
    let tick = (hand.pose / 2) as f64 / 3.0 * WAVE[0] / (WAVE[0] + WAVE[1]);
    for row in 0..90i64 {
        if down > 0.9 { break; }
        // A circle on the water around where the camera began, so it stays where it is when the camera moves
        let far_ = high / down.tan();
        let way = if row & 1 == 0 { 1.0 } else { -1.0 };
        let shift = (hash(row, 31) + way * tick).rem_euclid(1.0);
        let turn = (hash(row, 31) + way * tick).floor() as i64;
        let (a, b) = (((v.yaw - v.half - 0.3) / all).floor() as i64, ((v.yaw + v.half + 0.3) / all).ceil() as i64);
        for i in a..=b {
            let id = (i - turn).wrapping_mul(131) + row * 7919;
            // Water is not a grid: some stitches are missing, and none is as long as the next
            if hash(id, 1) < 0.16 + 0.2 * noise((i - turn) as f64 * 0.13, row as f64 * 0.4, 6.0) { continue; }
            let az = (i as f64 + shift) * all;
            let at = |az: f64| { let bob = 0.05 * far_.min(60.0) / 60.0 * (az * 40.0 + row as f64 * 1.7).sin(); let p = add(eye, [az.sin() * far_, bob - high, -az.cos() * far_]); (v.at(p), p) };
            let l = on * mix(0.7, 1.12, hash(id, 2));
            let ((p, w), (q, _)) = (at(az), at(az + l));
            if beach && w[2] > stage.shore(w[0]).unwrap_or(f64::MIN) - 0.5 { continue; }
            if !(p[0].is_finite() && q[0].is_finite()) { continue; }
            // Below the light the water is gold
            let near = ((az - sun) / (0.05 + 0.35 * down)).abs();
            let gold = near < 1.0 && hash(id, 3) > near * 0.8 && stage.sky().light[1] < 0.6;
            let s = Stitch { bow: 1.4 * k * way, make: if gold { Make::Metal } else { Make::Floss }, ..Stitch::new(p, q, mix(THIN, USUAL, smooth(0.0, 0.25, down)) * k, if gold { yarn.metal } else { yarn.water }) };
            hang(hand, s, 3_000_000 + id, out);
        }
        down += mix(ROWS[0], ROWS[1], smooth(0.0, 0.32, down)) * k / first.foc;
    }
}
