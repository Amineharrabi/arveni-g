//! Bodies. What is long is wound with satin from one edge to the other. What is round is filled with long and short stitches that run down from its crown.
//! Every stitch has its place on the surface for good, so it goes where the body goes.
use crate::{sew::*, thread::*, yarn::Trio};
use g_core::*;
use g_draw::{Chain, Kind, Ruler, P};
use rayon::prelude::*;

/// How much of the threads that lie `gap` pixels apart is there already. Coming closer, new ones appear between those that are there, thin at first.
fn dense(gap: f64) -> f64 { smooth(2.6, 3.4, gap) }
/// How a surface is sewn. It follows from its shape alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way { /** wound around */ Satin, /** down from the crown */ Fill, /** a cord laid along it and tied down */ Cord }

/// A patch is a tube if it is closed around and longer than it is thick
fn tube(p: &Patch) -> bool {
    if p.nu < 4 || p.nv < 3 || len(sub(p.p[p.nv / 2 * p.nu], p.p[(p.nv / 2 + 1) * p.nu - 1])) > 1e-6 { return false; }
    if p.spine.is_some() { return true; }
    let around = (0..p.nv).map(|j| (1..p.nu).map(|i| len(sub(p.p[j * p.nu + i], p.p[j * p.nu + i - 1]))).sum::<f64>()).fold(0.0, f64::max);
    let down = (1..p.nv).map(|j| len(sub(p.p[j * p.nu + p.nu / 4], p.p[(j - 1) * p.nu + p.nu / 4]))).sum::<f64>();
    down > 1.15 * around
}
/// How wide a part is on the picture, or endless if it is no tube. 0 for a cord.
pub fn thick(p: &Patch, hand: &Hand) -> f64 {
    match (&p.spine, way(p, hand)) { (_, Way::Cord) => 0.0, (Some((line, rad)), _) => { let m = line.len() / 2; 2.0 * rad[m] * hand.view.unit(hand.view.cam.depth(line[m])) } _ => f64::MAX }
}
pub fn way(p: &Patch, hand: &Hand) -> Way {
    if !tube(p) { return Way::Fill; }
    let Some((line, rad)) = &p.spine else { return Way::Satin };
    let hard = p.mat as u8 >= Mat::Plain as u8;
    let m = line.len() / 2;
    let thick = 2.0 * rad[m] * hand.view.unit(hand.view.cam.depth(line[m]));
    if hard && thick < 9.0 * hand.k { Way::Cord } else { Way::Satin }
}

/// One ring of a tube as it is seen: its middle, both edges, and the middle of the side that faces us, all in pixels
#[derive(Clone, Copy)]
struct Ring { c: P, l: P, r: P, front: P, z: f64, half: f64, side: V3, face: V3, y: f64 }

/// Fill one patch
pub fn fill(hand: &Hand, p: &Patch, ruler: &Ruler, who: u32, yarn: &Trio, make: Make) -> Vec<Stitch> {
    if p.nu < 3 || p.nv < 2 { return vec![]; }
    let seed = (who as i64).wrapping_mul(7919);
    match way(p, hand) { Way::Satin => wind(hand, p, ruler, who, yarn, make, seed), Way::Fill => crown(hand, p, ruler, who, yarn, make, seed), Way::Cord => cord(hand, p, who, yarn, seed) }
}

/// No thread is tilted over more than this part of a limb
const TILT: f64 = 0.2;

/// The point of a closed outline that lies furthest out, between its corners too, and how far that is. So it moves smoothly from one corner to the next.
fn extreme(ring: &[P], off: &dyn Fn(usize) -> f64) -> (P, f64) {
    let n = ring.len();
    let i = (0..n).max_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(0);
    let (p, q) = ((i + n - 1) % n, (i + 1) % n);
    let (a, b, c) = (off(p), off(i), off(q));
    // The top of a parabola through three of them
    let bend = a - 2.0 * b + c;
    let t = if bend.abs() < 1e-9 { 0.0 } else { clamp(0.5 * (a - c) / bend, -0.5, 0.5) };
    let on = |k: usize| 0.5 * t * (t - 1.0) * ring[p][k] + (1.0 - t * t) * ring[i][k] + 0.5 * t * (t + 1.0) * ring[q][k];
    ([on(0), on(1)], b - 0.25 * (a - c) * t)
}

fn wind(hand: &Hand, p: &Patch, ruler: &Ruler, who: u32, yarn: &Trio, make: Make, seed: i64) -> Vec<Stitch> {
    let (nu, nv, v, k) = (p.nu, p.nv, &hand.view, hand.k);
    let mids: Vec<V3> = (0..nv).map(|j| mul((0..nu - 1).fold([0.0; 3], |s, i| add(s, p.p[j * nu + i])), 1.0 / (nu - 1) as f64)).collect();
    let on: Vec<V3> = mids.iter().map(|m| v.px(*m)).collect();
    let mut rings: Vec<Ring> = Vec::with_capacity(nv);
    let mut last = [1.0, 0.0];
    for j in 0..nv {
        let (a, b) = (on[j.saturating_sub(1)], on[(j + 1).min(nv - 1)]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]);
        // Pointing right at us it has no direction, so it keeps the one it had
        if l > 0.4 { last = [d[0] / l, d[1] / l]; }
        let side = [-last[1], last[0]];
        let (c, z) = ([on[j][0], on[j][1]], on[j][2]);
        let ring: Vec<P> = (0..nu - 1).map(|i| v.at(p.p[j * nu + i])).collect();
        if !(c[0].is_finite() && ring.iter().flatten().all(|x| x.is_finite())) { continue; }
        let off = |i: usize| (ring[i][0] - c[0]) * side[0] + (ring[i][1] - c[1]) * side[1];
        let (l, r) = (extreme(&ring, &|i| -off(i)), extreme(&ring, &off));
        let reach = (-l.1, r.1);
        let across = add(mul(v.cam.r, side[0]), mul(v.cam.u, -side[1]));
        let to = norm(sub(v.cam.eye, mids[j]));
        let run = norm(sub(mids[(j + 1).min(nv - 1)], mids[j.saturating_sub(1)]));
        let face = norm(mad(to, run, -0.8 * dot(to, run)));
        let half = 0.5 * (reach.1 - reach.0) / v.unit(z);
        // Where the ring comes closest to us: straight toward the eye, but square to the limb
        let front = v.at(mad(mids[j], norm(mad(to, run, -dot(to, run))), half));
        rings.push(Ring { c, l: l.0, r: r.0, front: if front[0].is_finite() { front } else { c }, z, half, side: across, face, y: ruler.at(0.0, j as f64 / (nv - 1) as f64)[1] });
    }
    if rings.len() < 2 { return vec![]; }
    let (first, all) = (rings[0].y, rings[rings.len() - 1].y - rings[0].y);
    if all < 1e-6 { return vec![]; }
    let at = |y: f64| -> (usize, f64) { let i = rings.partition_point(|r| r.y <= y).clamp(1, rings.len() - 1) - 1; (i, clamp01((y - rings[i].y) / (rings[i + 1].y - rings[i].y).max(1e-9))) };
    // Pixels for a meter of its length, softened over a few rows
    let speed: Vec<f64> = (0..rings.len()).map(|i| { let (a, b) = (i.saturating_sub(2), (i + 2).min(rings.len() - 1)); (a..b).map(|q| far(rings[q].c, rings[q + 1].c)).sum::<f64>() / (rings[b].y - rings[a].y).max(1e-9) }).collect();
    let mut threads: Vec<(f64, f64, i64)> = Vec::new(); // where, how wide, seed
    for level in 0..=11 {
        let n = 1i64 << level;
        let mut some = false;
        for q in (0..n).filter(|q| level == 0 || q % 2 == 1) {
            // Tilted threads that cover the ends of a limb begin and end beyond them
            let y = first + all * ((q as f64 + if level == 0 { 0.5 } else { 0.0 }) / n as f64 * (1.0 + 2.0 * TILT) - TILT);
            let (i, t) = at(y);
            let gap = mix(speed[i], speed[i + 1], t) * all * (1.0 + 2.0 * TILT) / n as f64;
            let there = |d: f64| if level < 2 { 1.0 } else { dense(d / k) };
            let (now, next) = (there(gap), dense(0.5 * gap / k));
            if now <= 0.0 { continue; }
            some = true;
            let wide = mix(clamp(1.18 * gap, THIN * k, THICK * k), clamp(0.59 * gap, THIN * k, THICK * k), next) * now;
            threads.push((y, wide, seed + ((q as f64 / n as f64) * 8192.0) as i64 * 13));
        }
        if !some && level > 1 { break; }
    }
    threads.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (a, b) = (rings[0].c, rings[rings.len() - 1].c);
    if (b[0] - a[0]) * FALL[0] + (b[1] - a[1]) * FALL[1] < 0.0 { threads.reverse(); }
    let mut out = Vec::new();
    // Into an open end one looks from outside: it is dark in there
    for (j, end) in [(0, &rings[0]), (nv - 1, &rings[rings.len() - 1])] {
        if end.half < 0.3 * rings.iter().map(|r| r.half).fold(0.0, f64::max) || rings.len() < nv { continue; }
        let ring = v.outline(&p.p[j * nu..(j + 1) * nu - 1]);
        let d = [end.r[0] - end.l[0], end.r[1] - end.l[1]];
        let l = d[0].hypot(d[1]).max(1e-6);
        crate::face::area(hand, &ring, [d[0] / l, d[1] / l], USUAL * k, &|_, _| yarn[0], make, seed + 5000 + j as i64, &|p| hand.seen.at(p).is_none_or(|s| s.who == who), &mut out);
    }
    for (y, wide, seed) in threads {
        let (i, t) = at(y);
        let (r, s) = (&rings[i], &rings[i + 1]);
        let half = mix(r.half, s.half, t);
        // Tilted by 20 degrees against the straight way across
        let tilt = (0.364 * half * v.unit(mix(r.z, s.z, t)) / mix(speed[i], speed[i + 1], t).max(1e-6)).min(1.2 * half).min(TILT * all);
        if y + tilt < first || y - tilt > first + all { continue; }
        let edge = |y: f64, f: fn(&Ring) -> P| { let (i, t) = at(clamp(y, first, first + all)); along(f(&rings[i]), f(&rings[i + 1]), t) };
        let (a, b) = (edge(y - tilt, |r| r.l), edge(y + tilt, |r| r.r));
        let l = far(a, b);
        if l < 1.2 * k { continue; }
        let (c, front) = (along(r.c, s.c, t), along(r.front, s.front, t));
        let bow = clamp(((front[0] - c[0]) * -(b[1] - a[1]) + (front[1] - c[1]) * (b[0] - a[0])) / l * 0.9, -0.5 * l, 0.5 * l);
        let (side, face, z) = (norm(mix3(r.side, s.side, t)), norm(mix3(r.face, s.face, t)), mix(r.z, s.z, t));
        let whole = Stitch { bow, make, arch: 0.42, ..Stitch::new(a, b, wide, yarn[1]) };
        shorten(whole, LONG * k, seed, |q, seed| {
            let m = q.at(0.5);
            let x = clamp(((m[0] - a[0]) * (b[0] - a[0]) + (m[1] - a[1]) * (b[1] - a[1])) / (l * l) * 2.0 - 1.0, -0.96, 0.96);
            let n = norm(add(mul(side, x), mul(face, (1.0 - x * x).sqrt())));
            let open = |p: P, _| hand.seen.at(p).is_none_or(|s| s.who == who && s.far > z - 1.5 * half - 0.01 * z && s.far < z + 0.6 * half + 0.03 * z);
            let Some(q) = hand.clip(q, open) else { return };
            let dark = hand.seen.at(m).is_some_and(|s| s.dark && s.who == who);
            out.push(hand.alive(Stitch { ink: yarn[hand.tone(n, dark, seed)], ..q }, seed));
        });
    }
    out
}

/// A thin hard thing: one thick cord laid along it, with a small stitch over it here and there that holds it down
fn cord(hand: &Hand, p: &Patch, who: u32, yarn: &Trio, seed: i64) -> Vec<Stitch> {
    let (Some((line, rad)), v, k) = (&p.spine, &hand.view, hand.k) else { return vec![] };
    let mut out = Vec::new();
    let mid = line.len() / 2;
    let z = v.cam.depth(line[mid]);
    if z < 0.1 { return out; }
    let thick = 2.0 * rad[mid] * v.unit(z);
    // Far away a cord is a single strand, and then less than that
    let wide = clamp(1.25 * thick, 1.3 * k, 7.0 * k) * smooth(0.12, 0.5, thick / k);
    if wide < 0.4 { return out; }
    let runs: Vec<Vec<V3>> = v.line(line).into_iter().map(|l| l.into_iter().map(|q| [q[0], q[1], 0.0]).collect()).collect();
    for r in runs {
        let path = Path::new(r.iter().map(|q| [q[0], q[1]]).collect());
        let all = path.long();
        if all < 2.0 { continue; }
        let open = |p: P, _: f64| hand.seen.at(p).is_none_or(|s| s.who == who || s.who >> 16 == who >> 16 && s.far > z - 0.1);
        let near = |p: P, t: f64| open(p, t) || [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].iter().any(|d| open([p[0] + d[0] * 2.0, p[1] + d[1] * 2.0], t));
        let n = (all / (14.0 * k)).ceil().max(1.0);
        let mut from = 0.0;
        running(&path, all / n, 0.0, wide, yarn[1], seed, |s, id| {
            let long = s.long();
            if let Some(q) = hand.clip(s, near) { out.push(Stitch { make: Make::Cord, twist: from / (7.0 * k), ..q }); }
            from += long;
            let _ = id;
        });
        if thick > 3.5 * k { for i in 1..n as i64 {
            let s = all * i as f64 / n;
            let (c, w) = (path.at(s), path.way(s));
            if !open(c, 0.0) { continue; }
            let h = 0.5 * wide + 0.8 * k;
            let tie = Stitch { arch: 0.9, ..Stitch::new([c[0] - w[1] * h - w[0] * k, c[1] + w[0] * h - w[1] * k], [c[0] + w[1] * h + w[0] * k, c[1] - w[0] * h + w[1] * k], 2.0 * k, yarn[0]) };
            out.push(hand.alive(tie, seed + 77 + i));
        } }
    }
    out
}

/// Long and short stitches that run down the rows of a patch
#[allow(clippy::too_many_arguments)]
pub fn crown(hand: &Hand, p: &Patch, ruler: &Ruler, who: u32, yarn: &Trio, make: Make, seed: i64) -> Vec<Stitch> {
    let (nu, nv, v, k) = (p.nu, p.nv, &hand.view, hand.k);
    let px: Vec<V3> = p.p.iter().map(|q| v.px(*q)).collect();
    if px.iter().all(|q| !q[0].is_finite() || q[0] < -60.0 || q[1] < -60.0 || q[0] > v.w + 60.0 || q[1] > v.h + 60.0) { return vec![]; }
    // What has an open end can also be seen from inside
    let around = |j: usize| (1..nu).map(|i| len(sub(p.p[j * nu + i], p.p[j * nu + i - 1]))).sum::<f64>();
    let widest = (0..nv).map(around).fold(0.0, f64::max);
    let hollow = around(0).max(around(nv - 1)) > 0.12 * widest;
    let mut facing: Vec<f64> = p.p.iter().zip(&p.n).map(|(q, n)| { let f = dot(*n, norm(sub(v.cam.eye, *q))); if hollow { f.abs() } else { f } }).collect();
    // A flat thing that is seen at a sharp angle has no edge to turn away at, so everything is measured by the part of it that faces us most
    let most = facing.iter().copied().fold(0.04, f64::max);
    for f in &mut facing { *f /= most; }
    let wrap = len(sub(p.p[nv / 2 * nu], p.p[(nv / 2 + 1) * nu - 1])) < 1e-6;
    let cell = |u: f64, y: f64| { let (x, y) = (if wrap { u.rem_euclid(1.0) } else { clamp01(u) } * (nu - 1) as f64, clamp01(y) * (nv - 1) as f64); let (i, j) = ((x as usize).min(nu - 2), (y as usize).min(nv - 2)); (j * nu + i, x - i as f64, y - j as f64) };
    let read = |a: &[f64], u: f64, y: f64| { let (c, s, t) = cell(u, y); mix(mix(a[c], a[c + 1], s), mix(a[c + nu], a[c + nu + 1], s), t) };
    let read3 = |a: &[V3], u: f64, y: f64| { let (c, s, t) = cell(u, y); mix3(mix3(a[c], a[c + 1], s), mix3(a[c + nu], a[c + nu + 1], s), t) };
    // From meters down the rows to where in the patch that is
    let rows: Vec<f64> = (0..nv).map(|j| ruler.at(0.0, j as f64 / (nv - 1) as f64)[1]).collect();
    let all = rows[nv - 1];
    if all.is_nan() || all < 1e-6 { return vec![]; }
    let row = |y: f64| { let i = rows.partition_point(|r| *r <= y).clamp(1, nv - 1) - 1; (i as f64 + clamp01((y - rows[i]) / (rows[i + 1] - rows[i]).max(1e-9))) / (nv - 1) as f64 };
    const FIRST: u32 = 3;
    const LAST: u32 = 11;
    let columns: Vec<(u32, i64)> = (FIRST..=LAST).flat_map(|l| (0..(1i64 << l) + !wrap as i64).filter(move |q| l == FIRST || q % 2 == 1).map(move |q| (l, q))).collect();
    let mut found: Vec<(f64, f64, Stitch)> = columns.par_iter().flat_map_iter(|&(level, q)| {
        let n = 1i64 << level;
        let u = q as f64 / n as f64;
        let seed = seed + (q << (LAST - level)) * 101;
        let mut out: Vec<(f64, f64, Stitch)> = Vec::new();
        // Cells of a column are halves of halves. Each column begins somewhere else, so that no two neighbors end at the same height.
        let start = -hash(seed, 1) * all / 2.0;
        let mut todo: Vec<(f64, f64)> = (0..3).rev().map(|i| (start + i as f64 * all / 2.0, start + (i + 1) as f64 * all / 2.0)).collect();
        while let Some((lo, hi)) = todo.pop() {
            let (a, b) = (lo.max(0.0), hi.min(all));
            if b - a < 1e-6 { continue; }
            let half = |todo: &mut Vec<(f64, f64)>| { let m = 0.5 * (lo + hi); todo.push((m, hi)); todo.push((lo, m)); };
            if hi - lo > all * 0.26 { half(&mut todo); continue; }
            let m = 0.5 * (a + b);
            let (ta, tb, tm) = (row(a), row(b), row(m));
            let [pa, pb, pm] = [ta, tb, tm].map(|t| read3(&px, u, t));
            if !(pa[0].is_finite() && pb[0].is_finite() && pm[0].is_finite()) { continue; }
            let long = far([pa[0], pa[1]], [pm[0], pm[1]]) + far([pm[0], pm[1]], [pb[0], pb[1]]);
            let [fa, fb, fm] = [ta, tb, tm].map(|t| read(&facing, u, t));
            if fa.max(fb).max(fm) < 0.02 { continue; }
            if long > LONG * k * (0.95 + 0.35 * hash(seed, (lo / all * 512.0) as i64)) && hi - lo > all / 400.0 { half(&mut todo); continue; }
            // How far the next column of this level is, seen square to the thread
            let e = 0.6 / (nu - 1) as f64;
            let (l, r) = (read3(&px, u - e, tm), read3(&px, u + e, tm));
            let d = [pb[0] - pa[0], pb[1] - pa[1]];
            let dl = d[0].hypot(d[1]).max(1e-6);
            let gap = ((r[0] - l[0]) * d[1] - (r[1] - l[1]) * d[0]).abs() / dl / (2.0 * e) / n as f64;
            let now = if level == FIRST { 1.0 } else { dense(gap / k) };
            if now <= 0.0 { continue; }
            let next = dense(0.5 * gap / k);
            let wide = mix(clamp(1.2 * gap, THIN * k, THICK * k), clamp(0.6 * gap, THIN * k, THICK * k), next) * now;
            // Toward the edge it gets shorter, and it is gone before the surface turns away
            let there = smooth(0.05, 0.25, fm);
            let id = seed + (m / all * 4096.0) as i64 * 17;
            let over = 0.10 * (b - a) + 0.16 * (b - a) * hash(id, 2);
            let grow = |y: f64, way: f64| { let y = clamp(m + (y + way * over - m) * there, 0.0, all); (y, read(&facing, u, row(y))) };
            let ((mut ya, qa), (mut yb, qb)) = (grow(a, -1.0), grow(b, 1.0));
            for (y, f) in [(&mut ya, qa), (&mut yb, qb)] { if f < 0.02 && fm > 0.02 { *y = mix(m, *y, (fm - 0.02) / (fm - f)); } }
            let [pa, pb, pm] = [ya, yb, 0.5 * (ya + yb)].map(|y| read3(&px, u, row(y)));
            let (a2, b2) = ([pa[0], pa[1]], [pb[0], pb[1]]);
            let l = far(a2, b2);
            if l < 2.0 * k { continue; }
            let bow = ((pm[0] - 0.5 * (a2[0] + b2[0])) * -(b2[1] - a2[1]) + (pm[1] - 0.5 * (a2[1] + b2[1])) * (b2[0] - a2[0])) / l;
            // A hand is not a machine: neighbors are not quite parallel, so each of them shines a little differently
            let turn = (hash(id, 3) - 0.5) * 0.16;
            let spin = |p: P| { let (c, d) = ([pm[0], pm[1]], [p[0] - pm[0], p[1] - pm[1]]); let (s, co) = turn.sin_cos(); [c[0] + d[0] * co - d[1] * s, c[1] + d[0] * s + d[1] * co] };
            let s = Stitch { bow, make, arch: 0.34, ..Stitch::new(spin(a2), spin(b2), wide * mix(0.5, 1.0, there), yarn[1]) };
            let z = [pa[2], pm[2], pb[2]];
            let slack = 0.03 + 0.006 * pm[2];
            let open = |p: P, t: f64| { let deep = if t < 0.5 { mix(z[0], z[1], 2.0 * t) } else { mix(z[1], z[2], 2.0 * t - 1.0) }; hand.seen.at(p).is_none_or(|s| s.who == who && s.far > deep - slack) };
            let Some(s) = hand.clip(s, open) else { continue };
            let dark = hand.seen.at([pm[0], pm[1]]).is_some_and(|s| s.dark && s.who == who);
            let s = Stitch { ink: yarn[hand.tone(norm(read3(&p.n, u, tm)), dark, id)], ..s };
            // Rows go over the ends of those above them, but not one row after the other, or it would look like scales
            if s.sound() { out.push((m + 0.9 * (b - a) * (hash(id, 6) - 0.5), u, hand.alive(s, id))); }
        }
        out
    }).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    found.into_iter().map(|f| f.2).collect()
}

/// The edges of somebody, in stem stitch. `hot` is the thread for sides that catch the light from behind, `thick` says how many pixels wide a part is:
/// no line may be so heavy that it is all there is of a thin limb, and a cord needs none.
pub fn edges(hand: &Hand, chains: &[&Chain], ink: V3, hot: Option<V3>, small: f64, thick: &dyn Fn(u32) -> f64) -> Vec<Stitch> {
    let k = hand.k;
    let mut out = Vec::new();
    for c in chains {
        let (wide, ends) = match c.kind { Kind::Contour | Kind::Border => (4.0, (14.0, 40.0)), Kind::Seam => (3.0, (14.0, 40.0)), Kind::Crease => (2.4, (20.0, 60.0)), Kind::Spine => continue };
        let small = small.min(0.075 * thick(c.who) / k);
        if small < 0.3 { continue; }
        for run in c.runs() {
            let mut p: Vec<P> = run.spots.iter().map(|s| s.at).collect();
            if run.closed { p.push(p[0]); }
            let path = Path::new(p);
            let near = |s: f64| { let (i, t) = path.place(s); (run.spots[(if t < 0.5 { i } else { i + 1 }) % run.spots.len()], 0.0) };
            let there = |s: f64| near(s).0.there(ends.0, ends.1) * wide * small * k;
            stem(&path, 8.0 * k * small.max(0.6), 0.8 * k * small, ink, (c.who as i64) << 4 | c.kind as i64, there, |s, id| {
                let m = near((id - ((c.who as i64) << 4 | c.kind as i64).wrapping_mul(1009)) as f64 * 8.0 * k * small.max(0.6)).0;
                let lit = hot.filter(|_| dot(m.n, hand.key) > 0.25 && c.kind != Kind::Crease);
                let s = Stitch { ink: lit.unwrap_or(s.ink), make: if lit.is_some() { Make::Metal } else { s.make }, ..s };
                if s.sound() { out.push(hand.alive(s, id)); }
            });
        }
    }
    out
}

/// A sheet of cloth is held by blanket stitch: a short stitch inward every few pixels, all along where it ends. `ink` knows who is such a sheet.
pub fn blanket(hand: &Hand, chains: &[&Chain], ink: &dyn Fn(u32) -> Option<V3>) -> Vec<Stitch> {
    let k = hand.k;
    let mut out = Vec::new();
    for c in chains.iter().filter(|c| matches!(c.kind, Kind::Contour | Kind::Border)) {
        let Some(ink) = ink(c.who) else { continue };
        for run in c.runs() {
            let path = Path::new(run.spots.iter().map(|s| s.at).collect());
            let n = (path.long() / (11.0 * k)).floor() as i64;
            for i in 0..n {
                let s = (i as f64 + 0.5) / n as f64 * path.long();
                let (p, w, there) = (path.at(s), path.way(s), run.spots[path.place(s).0].there(14.0, 40.0));
                if there < 0.5 { continue; }
                // The body lies to the left of the line
                let to = [p[0] + w[1] * 10.0 * k, p[1] - w[0] * 10.0 * k];
                let s = Stitch::new(p, to, THIN * k * there, ink);
                if let Some(s) = hand.clip(s, |q, _| far(p, q) < 2.5 * k || hand.seen.at(q).is_none_or(|s| s.who == c.who)).filter(|s| s.long() > 5.0 * k) { out.push(hand.alive(s, (c.who as i64) << 8 | i)); }
            }
        }
    }
    out
}

/// A small disc on a limb: a ring of two bent stitches, or a knot where there is no room for one
pub fn sucker(hand: &Hand, d: &Disc, yarn: &Trio, out: &mut Vec<Stitch>) {
    let (v, k) = (&hand.view, hand.k);
    let q = v.px(d.p);
    let r = d.r * v.unit(q[2]);
    let facing = dot(d.n, norm(sub(v.cam.eye, d.p)));
    if !q[0].is_finite() || r < 1.1 * k || facing < 0.12 { return; }
    let c = [q[0], q[1]];
    if hand.seen.at(c).is_some_and(|s| s.far < q[2] - 1.2 * d.r - 0.01) { return; }
    let seed = (d.r * 1e7) as i64;
    if r < 5.0 * k { out.push(Stitch { twist: hash(seed, 3), ..Stitch::knot(c, clamp(1.7 * r, 2.6 * k, 9.0 * k), yarn[1]) }); return; }
    // Seen from the side the ring is narrow
    let away = [dot(d.n, v.cam.r), -dot(d.n, v.cam.u)];
    let l = away[0].hypot(away[1]).max(1e-6);
    let w = if l < 0.05 { [1.0, 0.0] } else { [away[0] / l, away[1] / l] };
    let r = 0.82 * r;
    let ring = Path::new((0..=24).map(|i| { let (s, x) = (i as f64 / 24.0 * TAU).sin_cos(); [c[0] + w[0] * r * x * facing - w[1] * r * s, c[1] + w[1] * r * x * facing + w[0] * r * s] }).collect());
    running(&ring, clamp(ring.long() / 6.0, 5.0 * k, 16.0 * k), 0.0, clamp(0.45 * r, THIN * k, USUAL * k), yarn[1], seed, |s, id| if let Some(s) = hand.clip(s, |p, _| hand.seen.at(p).is_none_or(|s| s.far > q[2] - 1.6 * d.r - 0.01)) { out.push(Stitch { twist: hash(id, 91), ..s }); });
}
