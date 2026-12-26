//! Puppets. Whatever stands, walks or flies becomes flat pieces of dyed hide and black card, laid over each other and joined with rivets.
//! Limbs are cut into stiff links. Nothing on a piece says how round the thing is that it stands for: there are only rows of holes.
use crate::{cut::*, face, flat::*, light::*};
use g_core::*;
use g_draw::{View, P};
use g_render::shade::Ramps;
use rayon::prelude::*;
use std::f64::consts::PI;

/// How a surface is cut. Decided once for a shot, or pieces would fall apart while they move.
#[derive(Clone, Copy, Debug)]
pub enum Make {
    /// Stiff links, one behind the other. How long all of it is, in radii
    Links(f64),
    /// One long strip along its middle line, closed or not
    Strip(bool),
    /// Round about its middle, with this many holes along its border
    Round(usize),
    /// Longer than wide, but without joints. This many rows of holes
    Long(usize),
    /// Lies on another piece
    Mark,
    /// Card or gel without holes
    Card,
}
/// Matter that lives
fn soft(m: Mat) -> bool { matches!(m, Mat::Skin | Mat::Spot | Mat::Blush | Mat::Sucker | Mat::Felt | Mat::Band | Mat::Lining | Mat::Cloth) }
/// The middle of a row of points around a surface, and how far they are from it
fn row(p: &Patch, j: usize) -> (V3, f64) {
    let ring = &p.p[j * p.nu..(j + 1) * p.nu - 1];
    let c = mul(ring.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / ring.len().max(1) as f64);
    (c, ring.iter().map(|q| len(sub(*q, c))).sum::<f64>() / ring.len().max(1) as f64)
}
fn long(line: impl Iterator<Item = V3>) -> f64 { let mut last = None; line.map(|p| { let d = last.map_or(0.0, |q| len(sub(p, q))); last = Some(p); d }).sum() }

impl Make {
    pub fn of(p: &Patch, view: &View) -> Make {
        if let Some((c, r)) = p.spine.as_ref().filter(|(c, r)| c.len() > 2 && r.len() == c.len()) {
            let (all, thick) = (long(c.iter().copied()), r.iter().sum::<f64>() / r.len() as f64);
            let closed = len(sub(c[0], c[c.len() - 1])) < 0.5 * thick;
            return if closed || !soft(p.mat) || p.mat == Mat::Band { Make::Strip(closed) } else { Make::Links(all / thick.max(1e-6)) };
        }
        if p.nu < 4 || p.nv < 2 { return Make::Card; }
        let wrap = len(sub(p.p[0], p.p[p.nu - 1])) + len(sub(p.p[(p.nv / 2) * p.nu], p.p[(p.nv / 2) * p.nu + p.nu - 1])) < 1e-6;
        if matches!(p.mat, Mat::Spot | Mat::Blush | Mat::Line | Mat::Sucker) && !wrap || p.piece == Piece::Spot { return Make::Mark; }
        if !soft(p.mat) || !wrap || !matches!(p.mat, Mat::Skin | Mat::Spot | Mat::Blush | Mat::Cloth) { return Make::Card; }
        let rows: Vec<(V3, f64)> = (0..p.nv).map(|j| row(p, j)).collect();
        let (all, wide) = (long(rows.iter().map(|r| r.0)), rows.iter().map(|r| r.1).fold(1e-6, f64::max));
        if all > 3.4 * wide { return Make::Long((all / wide * 1.5) as usize); }
        let size = wide * view.unit(view.cam.depth(rows[p.nv / 2].0)) / view.k;
        Make::Round((clamp(TAU * size / 25.0, 7.0, 34.0) / 2.0).round() as usize * 2)
    }
}

/// The form of a hole
#[derive(Clone, Copy, Debug)]
enum Punch { Dot, Moon, Drop }
/// A hole. What shines through it depends on what is behind.
struct Hole { at: P, r: f64, to: f64, punch: Punch }
/// The space a piece takes up on the picture
enum Solid { Nothing, Flat(Flat), Links(Vec<(P, P, f64, f64)>) }
impl Solid {
    fn deep(&self, p: P) -> f64 {
        match self {
            Solid::Nothing => -1e9, Solid::Flat(f) => f.deep(p),
            Solid::Links(l) => l.iter().map(|(a, b, r, q)| { let (d, t) = near(p, *a, *b); mix(*r, *q, t) - d }).fold(-1e9, f64::max),
        }
    }
}
/// A piece, ready to be laid on the others
struct Part { /** meters away */ key: f64, cuts: Cuts, solid: Solid, t: V3, holes: Vec<Hole> }

/// What all puppets of a moment have in common
pub struct Bench<'a> { pub view: &'a View, pub light: &'a Light, pub ramps: &'a Ramps, /** hide is cream and stands on something dark */ pub pale: bool }
/// How one body is cut in this shot
#[derive(Clone, Debug, Default)]
pub struct Pattern { pub kinds: Vec<Make>, /** the place in the palette for its main color, and that color */ pub cast: usize, pub own: V3, /** pixels at 1080 lines per meter when the shot began */ pub zoom: f64 }

impl Bench<'_> {
    /// Light through a patch, before anything takes some of it away
    fn dye(&self, p: &Patch, pattern: &Pattern) -> V3 {
        let c = self.ramps.of(p.mat, p.tint)[2];
        let same = g_draw::apart(c, pattern.own) < 0.05;
        let t = self.light.through(c, same.then_some(pattern.cast));
        // On something dark black card could not be seen
        if self.pale && !soft(p.mat) && !matches!(p.mat, Mat::Glass | Mat::Light) && (p.mat == Mat::Wood || gray(t) < 0.4) { return mix3([0.92; 3], self.light.gel(c, 0.6), 0.45); }
        match p.mat {
            Mat::Wood => mix3(self.light.hide, mul(c, 0.5), 0.3), Mat::Cloth => mul(self.light.gel(t, 0.7), 0.62), Mat::Glass => mul(self.light.gel(c, 0.45), 0.92),
            Mat::Stone => mix3(self.light.hide, t, 0.35), Mat::Light => mul(self.light.gel(c, 0.4 + 0.45 * p.glow), 0.8 + 0.6 * p.glow), _ => t,
        }
    }
    /// Hide with a dark border, or black card with a window of gel where it is large enough. `room` is the widest place inside, in pixels.
    fn stuff(&self, p: &Patch, t: V3, room: f64, lift: f64) -> Gel {
        let (k, hide) = (self.view.k, self.light.hide);
        let r = room / k;
        let up = |c: V3| mix3(c, [1.0; 3], lift);
        match p.mat {
            Mat::Light => Gel::rimmed(t, up(hide), 2.2f64.min(0.25 * r)),
            Mat::Glass => Gel::rimmed(up(t), up(hide), 2.5f64.min(0.4 * r)),
            m if soft(m) => Gel::rimmed(up(t), up(mix3(mul(t, 0.4), hide, 0.72)), 5.0f64.min(0.34 * r)),
            _ if self.pale => Gel::rimmed(up(t), up(mul(t, 0.7)), clamp(0.12 * r, 0.8, 3.0)),
            _ => Gel::rimmed(up(mix3(hide, t, smooth(5.0, 11.0, r))), up(hide), clamp(0.2 * r, 2.5, 8.0)),
        }
    }

    /// All pieces of a body and of what it wears, from the far ones to the near ones. `lift` is how pale all of it is, 0 to 1.
    pub fn puppet(&self, out: &mut Cuts, who: Option<(&Actor, &Pattern)>, worn: &[(&Prop, &Pattern)], lift: f64) {
        let v = self.view;
        let pin = |at: V3, up: V3, zoom: f64| -> Pin {
            let (p, q) = (v.px(at), v.at(mad(at, up, 0.1)));
            let d = minus(q, [p[0], p[1]]);
            Pin { at: [p[0], p[1]], roll: if d[0].is_finite() && d[0].hypot(d[1]) > 1e-3 { d[0].atan2(-d[1]) } else { 0.0 }, zoom: zoom / (v.unit(p[2]) / v.k).max(1e-3) / v.k }
        };
        let mut pieces: Vec<Part> = Vec::new();
        if let Some((a, pattern)) = who {
            let at = pin(a.middle, a.up, pattern.zoom);
            // Holes keep away from eyes and mouths
            let round = |c: V3, r: f64, out: V3| { let q = v.px(c); (dot(out, norm(sub(v.cam.eye, c))) > 0.0 && q[0].is_finite()).then(|| ([q[0], q[1]], r * v.unit(q[2]))) };
            let mut clear: Vec<(P, f64)> = a.eyes.iter().filter_map(|e| round(e.c, 1.35 * e.r, e.out)).collect();
            clear.extend(a.mouths.iter().flat_map(|m| [-0.7, 0.0, 0.7].map(|o| round(mad(m.c, m.x, o * m.r), 0.55 * m.r, m.out))).flatten());
            let face = |i: usize| a.eyes.iter().map(|e| &e.patches).chain(a.mouths.iter().map(|m| &m.patches)).any(|r| r.contains(&i));
            let list: Vec<usize> = (0..a.patches.len()).filter(|i| !face(*i)).collect();
            pieces = list.par_iter().filter_map(|&i| { let p = &a.patches[i]; self.piece(p, *pattern.kinds.get(i)?, pattern, &at, &clear, &a.discs, lift) }).collect();
            let skin = |c: V3| {
                let on = a.patches.iter().enumerate().filter(|(i, p)| !face(*i) && soft(p.mat)).min_by(|x, y| { let d = |p: &Patch| p.p.iter().map(|q| len(sub(*q, c))).fold(f64::MAX, f64::min); d(x.1).total_cmp(&d(y.1)) });
                on.map_or(self.light.hide, |(_, p)| self.dye(p, pattern))
            };
            for e in &a.eyes {
                let toward = dot(e.out, norm(sub(v.cam.eye, e.c)));
                let mut cuts = Cuts::default();
                face::eye(&mut cuts, e, v, self.light, skin(e.c), lift);
                pieces.push(Part { key: v.cam.depth(e.c) - 0.12 * a.scale * toward, cuts, solid: Solid::Nothing, t: [1.0; 3], holes: Vec::new() });
            }
            for m in &a.mouths {
                let mut cuts = Cuts::default();
                face::mouth(&mut cuts, m, v, self.light, skin(m.c), lift);
                pieces.push(Part { key: v.cam.depth(m.c) - 0.1 * a.scale, cuts, solid: Solid::Nothing, t: [1.0; 3], holes: Vec::new() });
            }
        }
        pieces.sort_by(|a, b| b.key.total_cmp(&a.key));
        for (h, pattern) in worn {
            let at = pin(h.p, h.up, pattern.zoom);
            let mut own: Vec<Part> = h.patches.par_iter().enumerate().filter_map(|(i, p)| self.piece(p, *pattern.kinds.get(i)?, pattern, &at, &[], &[], lift)).collect();
            own.sort_by(|a, b| b.key.total_cmp(&a.key));
            pieces.extend(own);
        }
        for i in 0..pieces.len() {
            let (behind, here) = (&pieces[..i], &pieces[i]);
            out.add(&here.cuts);
            for h in &here.holes {
                let t = behind.iter().fold([1.0; 3], |t, p| { let in_it = smooth(-h.r, h.r, p.solid.deep(h.at)); std::array::from_fn(|c| t[c] * mix(1.0, p.t[c], in_it)) });
                let gel = Gel { t: mul(mix3(t, [1.0; 3], 0.15), 1.12), there: if self.pale { 0.0 } else { 1.0 }, ..Gel::HOLE };
                match h.punch {
                    Punch::Dot => out.dot(Way::Instead, &gel, h.at, h.r),
                    Punch::Moon => out.crescent(Way::Instead, &gel, h.at, h.to, h.r, 0.62),
                    Punch::Drop => { let (s, c) = h.to.sin_cos(); out.leaf(Way::Instead, &gel, [h.at[0] - c * h.r, h.at[1] - s * h.r], h.to, 2.4 * h.r, 0.55 * h.r, 0.0, true); }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn piece(&self, p: &Patch, kind: Make, pattern: &Pattern, pin: &Pin, clear: &[(P, f64)], discs: &[Disc], lift: f64) -> Option<Part> {
        let (v, k) = (self.view, self.view.k);
        let mid = mul(p.p.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / p.p.len().max(1) as f64);
        let key = v.cam.depth(mid);
        let t = self.dye(p, pattern);
        let up = |c: V3| mix3(c, [1.0; 3], lift);
        let mut cuts = Cuts::default();
        // No hole next to an eye, none smaller than a pin
        let punch = |holes: &mut Vec<Hole>, at: P, r: f64, to: f64, punch: Punch, room: f64| {
            let r = r * clear.iter().map(|(c, q)| smooth(q + 0.6 * r, q + 2.6 * r, dist(*c, at))).fold(smooth(1.2 * r, 2.4 * r, room), f64::min);
            if r > 0.45 * k { holes.push(Hole { at, r, to, punch }); }
        };
        if let (Make::Links(_) | Make::Strip(_), Some((c, r))) = (kind, &p.spine) {
            let px: Vec<V3> = c.iter().map(|q| v.px(*q)).collect();
            if px.iter().any(|q| !q[0].is_finite()) { return None; }
            let half: Vec<f64> = px.iter().zip(r).map(|(q, r)| r * v.unit(q[2])).collect();
            if let Make::Strip(closed) = kind {
                let least = 0.5 * k * match p.mat { m if soft(m) => 2.0, _ if closed => 3.0, _ if p.nu <= 9 => 2.0, _ => 2.5 };
                let half: Vec<f64> = half.iter().map(|h| h.max(least)).collect();
                let line: Vec<P> = px.iter().map(|q| [q[0], q[1]]).collect();
                let room = half.iter().fold(0.0, |a: f64, b| a.max(*b));
                cuts.band(Way::Over, &self.stuff(p, t, room, lift), &line, &half, closed);
                let solid = Solid::Links((1..line.len()).map(|i| (line[i - 1], line[i], half[i - 1], half[i])).collect());
                return Some(Part { key, cuts, solid, t: up(if soft(p.mat) { t } else { self.light.hide }), holes: Vec::new() });
            }
            let Make::Links(all) = kind else { return None };
            // Joints always sit at the same places along the limb
            let mut run = vec![0.0];
            for w in c.windows(2) { run.push(run[run.len() - 1] + len(sub(w[1], w[0]))); }
            let total = run[run.len() - 1].max(1e-9);
            let at = |f: f64| { let s = f * total; let i = run.partition_point(|x| *x < s).clamp(1, c.len() - 1); let u = clamp01((s - run[i - 1]) / (run[i] - run[i - 1]).max(1e-9)); (along([px[i - 1][0], px[i - 1][1]], [px[i][0], px[i][1]], u), mix(half[i - 1], half[i], u).max(1.1 * k)) };
            let n = clamp((all / 5.2).round(), 1.0, 8.0) as usize;
            // A round end has its joint in the middle of the rounding, not at its tip
            let radius = |s: f64| { let i = run.partition_point(|x| *x < s).clamp(1, c.len() - 1); mix(r[i - 1], r[i], clamp01((s - run[i - 1]) / (run[i] - run[i - 1]).max(1e-9))) };
            let end = |back: bool| (1..40).map(|i| i as f64 / 80.0 * total).find(|d| radius(if back { total - d } else { *d }) <= *d).unwrap_or(0.0) / total;
            let (from, to) = (end(false), 1.0 - end(true));
            let joints: Vec<(P, f64)> = (0..=n).map(|i| at(mix(from, to, i as f64 / n as f64))).collect();
            let room = joints.iter().map(|j| j.1).fold(0.0, f64::max);
            let gel = self.stuff(p, t, room, lift);
            let (mut holes, mut links) = (Vec::new(), Vec::new());
            // Which way the cups on an arm look, from -1 to 1 across it
            let cups: Vec<&Disc> = discs.iter().filter(|d| d.piece == p.piece && matches!(p.piece, Piece::Arm(_))).collect();
            for i in 0..n {
                let ((a, ra), (b, rb)) = (joints[i], joints[i + 1]);
                let (l, d) = (dist(a, b), unit(minus(b, a)));
                let turn = d[1].atan2(d[0]);
                self.link(&mut cuts, &gel, a, b, ra, rb, pin.zoom);
                links.push((a, b, ra, rb));
                let across = [-d[1], d[0]];
                let side = if cups.is_empty() { 0.0 } else {
                    let s: f64 = cups.iter().map(|q| { let (o, n) = (v.at(q.p), v.at(mad(q.p, q.n, q.r))); let w = (-(dist(o, along(a, b, 0.5)) / l.max(1.0)).powi(2)).exp(); let e = unit(minus(n, o)); w * (e[0] * across[0] + e[1] * across[1]) }).sum();
                    s / (0.3 + cups.iter().map(|q| (-(dist(v.at(q.p), along(a, b, 0.5)) / l.max(1.0)).powi(2)).exp()).sum::<f64>())
                };
                let m = if cups.is_empty() { clamp((all / n as f64 - 1.4) / 1.6, 0.0, 4.0).round() as usize } else { clamp((all / n as f64 - 0.8) / 1.1, 1.0, 5.0).round() as usize };
                for j in 0..m {
                    let f = mix(0.24, 0.82, if m == 1 { 0.5 } else { j as f64 / (m - 1) as f64 });
                    let (c, r) = (along(a, b, f), mix(ra, rb, f));
                    if cups.is_empty() { punch(&mut holes, c, 0.3 * r, turn, Punch::Moon, r); }
                    else { let o = 0.42 * r * clamp(1.6 * side, -1.0, 1.0); punch(&mut holes, [c[0] + across[0] * o, c[1] + across[1] * o], 0.24 * r, 0.0, Punch::Dot, r); }
                }
                // The rivet that holds this link to the one before
                let r = 0.25 * ra;
                if r > 0.8 * k { holes.push(Hole { at: a, r: 0.62 * r, to: 0.0, punch: Punch::Dot }); }
            }
            return Some(Part { key, cuts, solid: Solid::Links(links), t: up(t), holes });
        }
        let lies = matches!(kind, Make::Mark);
        let mut f = Flat::of(p, v, pin, lies)?;
        let room = f.tris.iter().flatten().map(|c| c.edge).fold(0.0, f64::max);
        if lies {
            let gel = Gel::plain(up(match p.mat { Mat::Line => self.light.hide, _ => self.light.gel(mix3(t, self.ramps.of(p.mat, p.tint)[2], 0.5), 0.55) }));
            for t in &f.tris { cuts.tri(Way::Instead, &gel, *t); }
            return Some(Part { key: key - 0.02, cuts, solid: Solid::Nothing, t: [1.0; 3], holes: Vec::new() });
        }
        let gel = self.stuff(p, t, room, lift);
        // Where a long piece gets thin its border does too, or the end of a coil would be nothing but border
        if let Make::Long(_) = kind {
            let thin: Vec<(P, f64)> = (0..p.nv).map(|j| row(p, j)).map(|(c, r)| { let q = v.px(c); ([q[0], q[1]], r * v.unit(q[2])) }).filter(|q| q.0[0].is_finite()).collect();
            for c in f.tris.iter_mut().flatten() { if let Some((_, r)) = thin.iter().min_by(|a, b| (dist(a.0, c.at) / a.1.max(1e-3)).total_cmp(&(dist(b.0, c.at) / b.1.max(1e-3)))) { c.edge *= clamp(gel.wide * k / (0.3 * r).max(1e-3), 1.0, 4.0); } }
        }
        for t in &f.tris { cuts.tri(Way::Over, &gel, *t); }
        // Card that is seen from its side would be thinner than anything a knife can cut
        let least = 0.5 * k * if soft(p.mat) { 1.0 } else { 2.5 };
        if room < least { for [a, b] in &f.rim { cuts.band(Way::Instead, &Gel::plain(gel.rim), &[*a, *b], &[least - room; 2], false); } }
        let mut holes = Vec::new();
        let q = v.px(mid);
        let c = [q[0], q[1]];
        match kind {
            Make::Round(n) if c[0].is_finite() && room > 9.0 * k => for i in 0..n {
                let a = pin.roll - PI / 2.0 + (i as f64 + 0.5) / n as f64 * TAU;
                let d = [a.cos(), a.sin()];
                let far = f.reach(c, d);
                if far > 1e6 { continue; }
                let r = clamp(0.045 * far, 1.5 * k, 4.6 * k);
                let inset = (6.5 * k).min(0.12 * far) + 0.07 * far + r;
                let at = [c[0] + d[0] * (far - inset), c[1] + d[1] * (far - inset)];
                punch(&mut holes, at, if i % 2 == 0 { 1.35 * r } else { 0.8 * r }, a + PI, if i % 2 == 0 { Punch::Drop } else { Punch::Dot }, f64::MAX);
            },
            Make::Long(n) => {
                let rows: Vec<(V3, f64)> = (0..p.nv).map(|j| row(p, j)).collect();
                let mut run = vec![0.0];
                for w in rows.windows(2) { run.push(run[run.len() - 1] + len(sub(w[1].0, w[0].0))); }
                let total = run[run.len() - 1].max(1e-9);
                for i in 1..n {
                    let s = i as f64 / n as f64 * total;
                    let j = run.partition_point(|x| *x < s).clamp(1, rows.len() - 1);
                    let u = (s - run[j - 1]) / (run[j] - run[j - 1]).max(1e-9);
                    let (a, b) = (v.at(rows[j - 1].0), v.at(rows[j].0));
                    let (c, d) = (v.px(mix3(rows[j - 1].0, rows[j].0, u)), unit(minus(b, a)));
                    if !c[0].is_finite() { continue; }
                    let half = mix(rows[j - 1].1, rows[j].1, u) * v.unit(c[2]);
                    let r = clamp(0.17 * half, 1.2 * k, 7.0 * k);
                    for o in if i % 2 == 0 { &[-0.46, 0.0, 0.46][..] } else { &[-0.23, 0.23][..] } {
                        let at = [c[0] - d[1] * o * half, c[1] + d[0] * o * half];
                        punch(&mut holes, at, r, d[1].atan2(d[0]), Punch::Moon, f.deep(at));
                    }
                }
            }
            _ => {}
        }
        Some(Part { key, cuts, solid: Solid::Flat(f), t: up(t), holes })
    }

    /// A stiff link: a flat bone with round ends, a little wider in its middle
    fn link(&self, cuts: &mut Cuts, gel: &Gel, a: P, b: P, ra: f64, rb: f64, zoom: f64) {
        let (d, l) = (unit(minus(b, a)), dist(a, b));
        const N: usize = 7;
        let mut rungs: Vec<[Corner; 3]> = Vec::new();
        let mut put = |x: f64, h: f64, mid: f64| {
            let (c, o) = ([a[0] + d[0] * x, a[1] + d[1] * x], |y: f64| [x * zoom, y * zoom]);
            rungs.push([Corner { at: [c[0] + d[1] * h, c[1] - d[0] * h], edge: 0.0, on: o(h) }, Corner { at: c, edge: mid, on: o(0.0) }, Corner { at: [c[0] - d[1] * h, c[1] + d[0] * h], edge: 0.0, on: o(-h) }]);
        };
        for i in 0..5 { let q = i as f64 / 5.0 * PI / 2.0; put(-ra * q.cos(), ra * q.sin(), ra * (1.0 - q.cos())); }
        for i in 0..=N { let u = i as f64 / N as f64; let h = mix(ra, rb, u) * (1.0 + 0.16 * (PI * u).sin()); put(l * u, h, h); }
        for i in (0..5).rev() { let q = i as f64 / 5.0 * PI / 2.0; put(l + rb * q.cos(), rb * q.sin(), rb * (1.0 - q.cos())); }
        cuts.ladder(Way::Over, gel, &rungs);
    }
}
