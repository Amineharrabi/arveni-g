//! How somebody gets from one place to another during a shot.
use crate::{flesh::{axes, flat, Ground}, ride::Ride, walk::Gait};
use g_core::*;
use std::{f64::consts::PI, sync::Arc};

pub const AIR: f64 = 0.95; // seconds a leap lasts
const SPEED: f64 = 12.8 / 4.2;
const EDGE: f64 = 25.0; // the hill falls away beyond this

/// Where a body is right now, and how it is moving
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub p: V3, pub vel: V3,
    /// Weights: running, in the air
    pub run: f64, pub air: f64,
    /// Meters covered, which drives the feet
    pub gait: f64,
    /// Where it is heading, while it is heading somewhere
    pub dir: Option<V3>,
    /// 0 to 1: how fast it glides; and the height and squash of a hop
    pub glide: f64, pub hop: f64, pub squash: f64,
    /// The clock of eight walking arms
    pub turns: f64,
}

/// A path that swerves around whatever stands in the way
#[derive(Clone, Debug, Default)]
pub struct Bumps(Vec<(f64, f64, f64)>);
impl Bumps {
    /// Things in the way are given as position and the clearance they need
    pub fn around(from: V3, dir: V3, long: f64, things: &[(V3, f64)]) -> Bumps {
        let side = [-dir[2], 0.0, dir[0]];
        let side = if side[2] < 0.0 { mul(side, -1.0) } else { side }; // toward the viewer
        Bumps(things.iter().filter_map(|(p, clear)| {
            let d = flat(sub(*p, from));
            let (s, off) = (dot(d, dir), dot(d, side));
            if s < -clear || s > long + clear || off.abs() >= *clear { return None; }
            // pass in front unless it is clearly closer to the viewer
            let push = if off > clear * 0.35 { off - clear } else { off + clear };
            Some((s, clear * 0.75 + 0.4, push))
        }).collect())
    }
    /// Everybody sets off from where they stand, even right beside somebody they have to go around
    fn at(&self, s: f64) -> f64 { self.wide(s) - self.wide(0.0) * (1.0 - smooth(0.0, 1.2, s)) }
    fn wide(&self, s: f64) -> f64 {
        let (mut up, mut down) = (0.0f64, 0.0f64);
        for (c, w, push) in &self.0 { let v = push * (-((s - c) / w).powi(2)).exp(); up = up.max(v); down = down.min(v); }
        up + down
    }
}

#[derive(Clone, Debug)]
pub struct Run {
    pub t0: f64, pub t1: f64, pub from: V3,
    /// -1 runs to the left of the picture, 1 to the right
    pub dir: f64,
    pub dist: f64, pub lane: f64, pub bumps: Bumps,
    /// The shot opens in the middle of the run
    pub cut: bool,
}
impl Run {
    pub fn speed(s: f64) -> f64 { SPEED * (s / 0.92).sqrt() }
    pub fn covered(&self, t: f64) -> f64 {
        let (u, long) = (t - self.t0, self.t1 - self.t0);
        if self.cut {
            let q = u.min(long + 0.35) / long;
            return self.dist * (q * 0.92 + q * q.abs() * 0.08);
        }
        // from standing: lean back, then go
        let a = 0.45;
        let gone = |u: f64| if u <= 0.12 { 0.0 } else { let u = u - 0.12; u - a * (1.0 - (-u / a).exp()) };
        self.dist * gone(u.min(long + 0.35)) / gone(long).max(0.05)
    }
    /// Straight on, and around in long laps when the hill runs out
    pub fn place(&self, s: f64) -> (V3, V3) {
        const R: f64 = 1.5;
        let first = (EDGE - self.from[0] * self.dir).max(1.0);
        let back = 34.0;
        let (mut s2, mut a, mut off, mut turn) = (s, s, 0.0, 0.0);
        if s > first {
            s2 = (s2 - first) % (2.0 * (PI * R + back));
            (a, off, turn) = if s2 < PI * R { (first + R * (s2 / R).sin(), R * (1.0 - (s2 / R).cos()), s2 / R) }
                else if s2 < PI * R + back { (first - (s2 - PI * R), 2.0 * R, PI) }
                else if s2 < 2.0 * PI * R + back { let q = (s2 - PI * R - back) / R; (first - back - R * q.sin(), R * (1.0 + q.cos()), PI + q) }
                else { (first - back + (s2 - 2.0 * PI * R - back), 0.0, TAU) };
        }
        let lane = self.lane * if self.cut { 1.0 } else { smooth(0.0, 4.0, s) };
        ([self.from[0] + self.dir * a, 0.0, self.from[2] + lane + off + self.bumps.at(s)], [self.dir * turn.cos(), 0.0, turn.sin()])
    }
}

#[derive(Clone, Debug)]
pub struct Glide { pub t0: f64, pub t1: f64, pub from: V3, pub to: V3, pub bumps: Bumps, /** meters to the side, to leave room for others on the way */ pub lane: f64, pub hops: u32, pub high: f64, /** length of one foot wave */ pub wave: f64, pub cut: bool, /** eight arms walk it, step by step */ pub feet: Option<Gait> }
impl Glide {
    /// Meters covered and speed relative to cruising
    pub fn covered(&self, t: f64) -> (f64, f64) {
        let long = self.t1 - self.t0;
        let (a, b) = (if self.cut { 0.25 } else { 0.7f64 }.min(long * 0.4), 1.0f64.min(long * 0.5));
        let q = clamp(t - self.t0, 0.0, long);
        let area = |x: f64, w: f64| { let u = clamp01(x / w); w * (u * u * u - u * u * u * u / 2.0) }; // under a smooth ramp
        let whole = long - (a + b) / 2.0;
        let d = area(q, a) + (q - a).clamp(0.0, (long - a - b).max(0.0)) + if q > long - b { b / 2.0 - area(long - q, b) } else { 0.0 };
        (d / whole.max(1e-6) * len(flat(sub(self.to, self.from))), smooth(0.0, a, q) * smooth(0.0, b, long - q))
    }
    pub fn place(&self, s: f64) -> (V3, V3) {
        let way = flat(sub(self.to, self.from));
        let dir = norm(way);
        let side = [-dir[2], 0.0, dir[0]];
        let side = if side[2] < 0.0 { mul(side, -1.0) } else { side };
        let at = |s: f64| {
            let ease = |w: f64| smooth(0.0, w, s) * smooth(0.0, w, len(way) - s);
            mad(mad(flat(self.from), dir, s), side, self.bumps.wide(s) * ease(0.8) + self.lane * ease((0.4 * len(way)).min(2.0)))
        };
        (at(s), norm(sub(at(s + 0.05), at(s - 0.05))))
    }
}

#[derive(Clone, Debug)]
pub enum Move {
    Run(Run),
    Leap { t0: f64, from: V3, to: V3, dir: V3, up: f64, running: bool, gait: f64 },
    Glide(Glide),
}
impl Move { pub fn start(&self) -> f64 { match self { Move::Run(r) => r.t0, Move::Leap { t0, .. } => *t0, Move::Glide(g) => g.t0 } } }

/// Everywhere somebody goes during one shot
#[derive(Clone, Debug)]
pub struct Track { pub from: V3, pub moves: Vec<Move>, /** built things are driven, not walked */ pub ride: Option<Arc<Ride>> }
impl Track {
    pub fn at(&self, t: f64, ground: Ground) -> Step {
        if let Some(r) = &self.ride {
            let q = r.at(t);
            let f = axes(q.yaw).0;
            return Step { p: q.p, vel: mul(f, q.speed), run: 0.0, air: q.air, gait: 0.0, dir: (q.speed > 0.05).then_some(f), glide: 0.0, hop: 0.0, squash: 0.0, turns: 0.0 };
        }
        let opens_running = matches!(self.moves.first(), Some(Move::Run(r)) if r.cut);
        self.during(self.moves.iter().rposition(|m| m.start() <= t).or(if opens_running { Some(0) } else { None }), t, ground)
    }
    /// The same, for one of the moves, or before all of them
    fn during(&self, i: Option<usize>, t: f64, ground: Ground) -> Step {
        let on = |p: V3| [p[0], ground(p[0], p[2]), p[2]];
        let still = Step { p: on(self.from), vel: [0.0; 3], run: 0.0, air: 0.0, gait: 0.0, dir: None, glide: 0.0, hop: 0.0, squash: 0.0, turns: 0.0 };
        let Some(i) = i else { return still };
        match &self.moves[i] {
            Move::Run(r) => {
                let s = r.covered(t);
                let (p, dir) = r.place(s);
                let going = if r.cut { 1.0 } else { smooth(0.05, 0.4, t - r.t0) } * (1.0 - smooth(r.t1, r.t1 + 0.35, t));
                Step { p: on(p), vel: mul(dir, 3.1 * going), run: going, gait: s, dir: Some(dir), ..still }
            }
            Move::Leap { t0, from, to, dir, up, running, gait } => {
                let (j, landed) = ((t - t0) / AIR, t - t0 - AIR);
                if j < 1.0 {
                    let (a, b) = (on(*from), on(*to));
                    let air = smooth(0.0, 0.16, j) * (1.0 - smooth(0.88, 1.0, j));
                    let mut p = mix3(a, b, j);
                    p[1] += up * 4.0 * j * (1.0 - j);
                    let along = len(flat(sub(*to, *from))) / 2.4;
                    let vel = add(mul(*dir, 2.6 * along.min(1.4)), [0.0, up * 4.0 * (1.0 - 2.0 * j) * 1.04, 0.0]);
                    return Step { p, vel, run: if *running { 1.0 - air } else { 0.0 }, air, gait: *gait, dir: Some(*dir), ..still };
                }
                Step { p: on(*to), run: if *running { 1.0 - smooth(0.15, 1.1, landed) } else { 0.0 }, gait: *gait, dir: running.then_some(*dir), ..still }
            }
            Move::Glide(g) => {
                let (mut s, fast) = g.covered(t);
                let long = len(flat(sub(g.to, g.from)));
                let (mut hop, mut squash) = (0.0, 0.0);
                let turns = g.feet.as_ref().map_or(0.0, |f| f.at(t));
                if g.feet.is_some() {
                    s += 0.03 * g.wave * (turns * 2.0 * TAU).sin() * fast; // each team of arms gives a push
                } else if g.hops > 0 {
                    // all the travel happens in the air; the ground is for gathering and landing
                    let n = clamp01((t - g.t0) / (g.t1 - g.t0)) * g.hops as f64;
                    let q = (n.min(g.hops as f64 - 1e-9)).fract();
                    s = (n.min(g.hops as f64 - 1e-9).floor() + smooth(0.3, 0.92, q)) / g.hops as f64 * long;
                    if t >= g.t1 { s = long; }
                    let j = clamp01((q - 0.3) / 0.62);
                    if t < g.t1 {
                        hop = g.high * 4.0 * j * (1.0 - j);
                        squash = -0.24 * smooth(0.0, 0.2, q) * (1.0 - smooth(0.22, 0.34, q)) + 0.2 * (j * PI).sin() * (1.0 - j * 0.6) - 0.2 * smooth(0.9, 0.96, q);
                    }
                } else {
                    let calm = smooth(0.0, g.wave, s) * smooth(0.0, g.wave, long - s);
                    s += 0.05 * g.wave * (s / g.wave * TAU).sin() * calm; // it inches along
                }
                let (p, dir) = g.place(s);
                let mut p = on(p);
                p[1] += hop;
                let moving = if t < g.t1 { fast } else { 0.0 };
                // What is left of a run or a landing fades out under the first steps
                let was = if i > 0 && g.feet.is_some() { self.during(Some(i - 1), t, ground) } else { still };
                let (run, s) = if matches!(self.moves.get(i.wrapping_sub(1)), Some(Move::Glide(_))) { (0.0, s) } else { (was.run, s + was.gait) };
                Step { p, vel: mul(dir, long / (g.t1 - g.t0) * moving), gait: s, dir: Some(dir), glide: moving, run, hop, squash, turns, ..still }
            }
        }
    }
    pub fn end(&self, t: f64, ground: Ground) -> V3 { flat(self.at(t, ground).p) }
    pub fn moving(&self) -> bool { !self.moves.is_empty() || self.ride.as_ref().is_some_and(|r| r.moves()) }
}
