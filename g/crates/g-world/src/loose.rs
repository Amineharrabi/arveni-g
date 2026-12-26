//! Light things: what the wind can take and a head can wear. How they are put together, how they sit, and how they fly.
use crate::dye::Colors;
use crate::face::Mood;
use crate::flesh::{flat, Ground, Y};
use crate::machine::{Machine, Motion3};
use crate::solid::Frame;
use arveni::model::{Color, Film, Make, Matter, Part, Shape, Spot};
use g_core::*;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct PropPose { pub p: V3, pub up: V3, pub turn: f64, pub scale: f64, pub mode: PropMode, pub owner: Option<usize> }

#[derive(Clone, Copy, Debug)]
pub enum Start { Ground(V3), Worn(usize), Tree(usize) }

pub struct Loose {
    pub name: String, pub tint: u8, pub start: Start,
    /// How many times as big as it was built it is, when nobody wears it
    pub scale: f64,
    /// Hollow and open below, so that a head goes into it: the radius of the opening
    pub open: Option<f64>,
    /// How far it reaches to the sides, how high it is, and how wide it still is up there
    pub wide: f64, pub high: f64, top: f64,
    body: Machine, turned: Vec<f64>, glow: Vec<f64>,
    /// What it stands on, and the middle of its opening
    base: f64, mouth: V3,
    /// What some of its pieces are to a look that has to lay them in order
    roles: Vec<(u8, Piece)>, lining: Mat,
}

/// Something with an opening this wide fits a head of .3
const FIT: f64 = 0.232;
/// How deep the inside starts, compared to the opening
const INNER: f64 = 0.225 / FIT;
/// Everything that is done with light things is measured by one that reaches this far
const WIDE: f64 = 0.375;

/// A color or material of a part, or that of the part it was named after
fn taken<'a, T>(make: &'a Make, part: &'a Part, get: &dyn Fn(&'a Part) -> Option<T>, deep: usize) -> Option<T> {
    get(part).or_else(|| {
        let on = part.spot.first().and_then(|s| match s { Spot::Touch { of, .. } | Spot::Apart { of, .. } | Spot::In { of } => Some(of), Spot::Between { a, .. } | Spot::Span { a, .. } => Some(a), Spot::Around { of } | Spot::Across { of } => of.first() })?;
        if deep > 20 { return None; }
        taken(make, make.parts.iter().find(|p| p.name == on.part)?, get, deep + 1)
    })
}

impl Loose {
    pub fn new(film: &Film, name: &str, make: &Make, colors: &mut Colors) -> Loose {
        let body = Machine::new(film, make, colors);
        let turned = body.joints(&|_| 0.0, &|_| 0.0);
        let s = make.size;
        let ends = |shape: &Shape| if let Shape::Spun { outline, .. } = shape { Some((outline[0], outline[outline.len() - 1], outline.iter().map(|p| p[0]).fold(0.0, f64::max), outline.iter().map(|p| p[1]).fold(f64::MAX, f64::min))) } else { None };
        // Closed above and open below: that is what a head goes into
        let cap = make.parts.iter().find_map(|p| { let (a, b, wide, low) = ends(&p.shape)?; (p.facing.is_none() && p.lean == 0.0 && a[0] < 0.05 * wide && b[0] > 0.3 * wide && b[1] <= low + 1e-6 && a[1] - b[1] > 0.2 * wide).then_some((p, b)) });
        let mut me = Loose { name: name.into(), tint: body.tint, start: Start::Ground([0.0; 3]), scale: 1.0, open: None, wide: 0.1, high: 0.1, top: 0.0, base: body.low(), mouth: [0.0; 3], roles: vec![], lining: Mat::Lining, turned, glow: vec![1.0; body.lights.len()], body };
        if let Some((cap, edge)) = cap {
            let (open, at) = (edge[0] * s, me.body.place(&cap.name));
            me.mouth = add(at, [0.0, edge[1] * s, 0.0]);
            (me.open, me.base) = (Some(open), me.mouth[1]);
            let mut wrap: Option<&Color> = None;
            for p in &make.parts {
                let Some(piece) = me.body.piece(&p.name) else { continue };
                let role = match &p.shape {
                    _ if p.name == cap.name => Piece::Cap,
                    Shape::Disc { size, .. } if size * s / 2.0 > open => Piece::Rim,
                    Shape::Ring { size, .. } if size * s / 2.0 > 0.8 * open => Piece::Wrap,
                    Shape::Band { .. } => Piece::Wrap,
                    Shape::Spun { outline, .. } if outline[0][0] > 0.0 && outline.iter().all(|q| q[0] * s > 0.5 * open) => if crate::solid::lies_flat(outline) { Piece::Rim } else { Piece::Wrap },
                    _ => continue,
                };
                if role == Piece::Wrap { wrap = wrap.or(taken(make, p, &|p| p.color.as_ref(), 0)); }
                me.roles.push((piece, role));
            }
            // One set of colors for all of it. The look has its own for the usual one.
            let own = |c: &Color, name: &str| c.name == name;
            let felt = taken(make, cap, &|p| p.of, 0) == Some(Matter::Felt);
            if !felt { me.lining = Mat::Plain; }
            if let Some(c) = taken(make, cap, &|p| p.color.as_ref(), 0) {
                me.tint = if felt && own(c, "ink") && wrap.is_none_or(|w| own(w, "cream")) { 0 } else { colors.set(Tint { felt: Some(c.rgb), band: Some(wrap.unwrap_or(c).rgb), paint: Some(c.rgb), skin: Some(c.rgb), ..Tint::default() }) };
            }
        }
        // Its outline, seen from the side
        let flesh = me.at_rest();
        let points = || flesh.iter().flat_map(|p| &p.p).map(|p| [p[0].hypot(p[2]), p[1] - me.base]);
        let (wide, high) = (points().map(|p| p[0]).fold(0.01, f64::max), points().map(|p| p[1]).fold(0.01, f64::max));
        let top = points().filter(|p| p[1] > 0.96 * high).map(|p| p[0]).fold(0.0, f64::max);
        (me.wide, me.high, me.top) = (wide, high, top);
        me
    }
    /// How high the middle of its underside is when it touches the ground, rolled this far
    fn clearance(&self, roll: f64) -> f64 { let (s, c) = roll.sin_cos(); 0.02 + self.scale * (self.wide * s.abs()).max(self.top * s.abs() - self.high * c) }
    /// Its scale on a head of this radius: one made for a head fits well enough, though never perfectly, and anything else stays as big as it is
    pub fn fit(&self, head: f64) -> f64 { self.open.map_or(self.scale, |open| head / 0.3 * 1.06 * FIT / open) }
    pub fn worn(&self, head: f64) -> f64 { clamp(self.fit(head), self.scale * 0.72, self.scale * 1.3) }
    /// It was made for its first owner, or for somebody of middle size
    pub fn made_for(&mut self, head: Option<f64>) { if self.open.is_some() { self.scale = self.fit(head.map_or(0.92, |r| clamp(r / 0.3, 0.4, 2.0)) * 0.3); } }
    /// How much higher than a perfect fit it sits: a small one stays on the very top, a big one slips down until the head
    /// is wide enough. What has no opening lies on top.
    pub fn higher(&self, scale: f64, r: f64, dome: f64, sunk: f64) -> f64 {
        let Some(open) = self.open else { return sunk };
        let fit = self.fit(r);
        let deep = |z: f64| dome - (dome * dome - (INNER * open * z).min(0.95 * dome).powi(2)).sqrt();
        sunk - (sunk * (deep(scale) / deep(fit))).min(0.15 * (open / FIT) * scale.max(fit))
    }
    /// How far it reaches compared to a usual one
    pub fn broad(&self) -> f64 { self.wide / WIDE }
    /// The same on somebody who is `s` big
    pub fn span(&self, s: f64) -> f64 { self.broad() * if self.open.is_some() { s } else { self.scale } }
    /// Where one looks when one looks at it, over the middle of its underside
    pub fn heart(&self) -> f64 { 0.06 / 0.27 * self.high }

    fn at_rest(&self) -> Vec<Patch> { self.body.pose(&Motion3 { root: Frame::HOME, turned: &self.turned, glow: &self.glow, t: 0.0, gust: 0.0 }, &Mood::calm([0.0, 0.0, 9.0], Y)).patches }
    pub fn build(&self, h: &PropPose, t: f64, gust: f64, key: V3) -> Prop {
        let (s, u) = (h.scale, norm(h.up));
        let x = norm(cross(u, if u[2].abs() > 0.95 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] }));
        let z = cross(x, u);
        let (sn, cs) = h.turn.sin_cos();
        let turned = Frame { p: h.p, x: add(mul(x, cs), mul(z, sn)), y: u, z: add(mul(z, cs), mul(x, -sn)) };
        let mut patches = self.body.pose(&Motion3 { root: Frame::HOME, turned: &self.turned, glow: &self.glow, t, gust }, &Mood::calm([0.0, 0.0, 9.0], turned.into_dir(key))).patches;
        if let Some(open) = self.open {
            // What one sees from below
            let r = INNER * open;
            let mut inside = Patch::build(self.lining, Piece::Inside, 33, 3, PatchSpec { outward: Some(add(self.mouth, Y)), wrap: true }, |a, v| { let (sa, ca) = (a * TAU).sin_cos(); let w = spline(&[[0.0], [0.12 / 0.225], [1.0]], v)[0].max(0.0) * r; add(self.mouth, [ca * w, -0.004, sa * w]) });
            inside.tint = self.tint;
            patches.insert(0, inside);
        }
        for p in &mut patches {
            if let Some((_, role)) = self.roles.iter().find(|r| Piece::Made(r.0) == p.piece) {
                p.piece = *role;
                if p.mat == Mat::Felt { p.tint = self.tint; if *role == Piece::Wrap { p.mat = Mat::Band; } }
            }
            for q in &mut p.p { *q = turned.at(mul([q[0], q[1] - self.base, q[2]], s)); }
            for n in &mut p.n { *n = turned.dir(*n); }
            if let Some((line, rad)) = &mut p.spine { for q in line { *q = turned.at(mul([q[0], q[1] - self.base, q[2]], s)); } for r in rad { *r *= s; } }
        }
        Prop { name: self.name.clone(), tint: self.tint, patches, p: h.p, up: norm(h.up), scale: self.broad() * h.scale, mode: h.mode, owner: h.owner }
    }
}

/// A flight from the moment the wind takes it until it lies still, rehearsed once
#[derive(Clone, Debug)]
pub struct Flight { pub t0: f64, /** position and how far it has rolled */ path: Vec<(V3, f64)>, pub down: f64, rest_up: V3, lean: V3 }
const RATE: f64 = 120.0;

pub struct Air<'a> { pub ground: Ground<'a>, pub dir: V3, pub gust: &'a dyn Fn(f64) -> f64 }

impl Flight {
    /// `far` is 1 for a long tumble. `going` is the speed it already has, if it is in the air.
    pub fn new(t0: f64, from: V3, going: Option<V3>, far: f64, what: &Loose, trunks: &[(V3, f64)], air: &Air) -> Flight {
        let dir = if air.dir[0] < 0.0 { -1.0 } else { 1.0 };
        let force = mix(0.5, 1.0, (air.gust)(t0 + 0.1)) * mix(0.72, 1.0, far);
        // Off a head it goes the way the prototype's prop goes; later drag, weight and luck take over
        let rise = |q: f64| {
            let h = [dir * (0.55 * q + 0.75 * q * q) * force + 0.12 * (q * 5.0).sin() * -dir, 1.25 * q - 0.3 * q * q + 0.1 * (q * 6.0).sin(), -0.3 * q];
            add(from, h)
        };
        let roll = |q: f64| 0.35 + 3.9 * q + 0.5 * (q * 4.0).sin();
        let free = if going.is_some() { 0.0 } else { 1.5 };
        let mut path: Vec<(V3, f64)> = (0..=(free * RATE) as usize).map(|i| { let q = i as f64 / RATE; (rise(q), roll(q)) }).collect();
        let (mut p, mut ang) = path[path.len() - 1];
        let mut v = going.unwrap_or_else(|| mul(sub(rise(free), rise(free - 0.01)), 100.0));
        let mut spin = if going.is_some() { 4.1 } else { mul(sub([roll(free), 0.0, 0.0], [roll(free - 0.01), 0.0, 0.0]), 100.0)[0] };
        let mut bounces = 0;
        let settle = loop {
            let q = path.len() as f64 / RATE;
            let gust = (air.gust)(t0 + q);
            let push = (0.5 + 2.6 * gust) * mix(0.55, 1.0, far);
            let want = [dir * push, -1.35 * (1.0 - 0.75 * smooth(0.3, 0.9, gust)) + 0.7 * (q * 3.1).sin(), air.dir[2].signum() * 0.12 + 0.3 * (q * 1.9).sin()];
            for k in 0..3 { v[k] += (want[k] - v[k]) * [0.9, 1.3, 1.2][k] / RATE; }
            for (trunk, r) in trunks { // it slips around trees
                let d = flat(sub(p, *trunk));
                if len(d) < r + 0.7 { v = add(v, mul(norm(d), 9.0 / RATE)); }
            }
            if p[0] * dir > 22.0 { v[0] *= 1.0 - 2.0 / RATE; }
            p = mad(p, v, 1.0 / RATE);
            spin += (3.6 - spin) * 0.6 / RATE;
            ang += spin / RATE;
            let floor = (air.ground)(p[0], p[2]) + what.clearance(ang);
            if p[1] < floor {
                p[1] = floor;
                bounces += 1;
                if bounces >= if far > 0.5 { 3 } else { 2 } || v[1].abs() < 0.4 { break path.len(); }
                v = [v[0] * 0.72, v[1].abs() * 0.55 + 0.5, v[2] * 0.6];
            }
            path.push((p, ang));
            if path.len() > 12 * RATE as usize { break path.len(); }
        };
        // Rolls out and falls flat, right side up. What is tall and thin stays on its side.
        let side = if what.high > 3.0 * what.wide { 0.25 * TAU } else { 0.0 };
        let aim = ((ang + 1.4 - side) / TAU).ceil() * TAU + side;
        let long = clamp(2.0 * (aim - ang) / spin.max(2.0), 0.7, 1.9);
        let slide = flat(mul(v, 0.3));
        let start = p;
        for i in 1..=(long * RATE) as usize {
            let u = i as f64 / (long * RATE);
            let e = 1.0 - (1.0 - u) * (1.0 - u);
            let a = mix(ang, aim, e);
            let x = mad(start, slide, e * long * 0.5);
            let y = (air.ground)(x[0], x[2]) + what.clearance(a);
            path.push(([x[0], y, x[2]], a));
        }
        let end = path[path.len() - 1].0;
        let e = 0.2;
        let g = air.ground;
        let slope = norm([g(end[0] - e, end[2]) - g(end[0] + e, end[2]), 2.0 * e, g(end[0], end[2] - e) - g(end[0], end[2] + e)]);
        Flight { t0, down: t0 + settle as f64 / RATE, path, rest_up: slope, lean: norm([0.35, 0.15, 1.0]) }
    }
    pub fn at(&self, t: f64) -> (V3, V3, f64) {
        let q = ((t - self.t0) * RATE).max(0.0);
        let i = (q as usize).min(self.path.len() - 1);
        let (a, b) = (self.path[i], self.path[(i + 1).min(self.path.len() - 1)]);
        let f = (q - i as f64).min(1.0);
        let (p, ang) = (mix3(a.0, b.0, f), mix(a.1, b.1, f));
        let flying = rotate([0.12, 1.0, 0.1], self.lean, ang);
        let still = smooth(self.down - 0.1, self.down + 1.0, t);
        // the last wobble of a coin
        let w = 0.16 * (-(t - self.down - 0.7).max(0.0) * 2.6).exp() * still;
        let ring = (t - self.down) * 11.0;
        let up = norm(add(mix3(flying, rotate(self.rest_up, self.lean, ang), still), [w * ring.cos(), 0.0, w * ring.sin()]));
        (p, up, 2.0 * (t - self.t0).clamp(0.0, self.down - self.t0))
    }
}

/// How it flutters while somebody runs after it
pub fn flutter(q: f64) -> V3 { rotate([0.1, 1.0, 0.15], norm([0.25, 0.2, 1.0]), 4.1 * q + 0.6 * (q * 3.0).sin()) }
pub fn arc(w: f64, high: f64) -> V3 { mul(Y, high * (clamp01(w) * PI).sin()) }
