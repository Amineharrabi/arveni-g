//! A prop in the air is what everybody looks at, so no crown may hide it from the camera. Where its way would lead behind or
//! through leaves, the wind takes it a little lower, higher or closer to the viewer, in time and no further than it has to.
use crate::{flesh::*, story::*};
use g_core::*;

/// The steps a prop may be taken aside, up and toward the viewer, in meters, and how often a second it is decided
const UP: f64 = 0.3;
const NEAR: f64 = 0.3;
const LOW: i32 = -6;
const ROWS: usize = 13;
const COLS: usize = 13;
const RATE: f64 = 10.0;
/// Decisions are softened over this many of them, or the prop would turn corners
const SOFT: f64 = 4.0;

/// How far a prop is taken aside during one stretch in the air
#[derive(Clone, Debug)]
pub struct Veer { pub from: f64, pub to: f64, way: Vec<[f64; 2]> }
impl Veer {
    /// Up and toward the viewer
    pub fn at(&self, t: f64) -> V3 {
        let x = (t - self.from) * RATE;
        let near = |i: i64| self.way[i.clamp(0, self.way.len() as i64 - 1) as usize];
        [0.0, soften(x, SOFT, |i| near(i)[0]), soften(x, SOFT, |i| near(i)[1])]
    }
}

/// What can hide a prop: masses of leaves, and wood
struct Screen { balls: Vec<(V3, f64)> }
impl Screen {
    /// Only what could come between the eye and a place this close to `p`
    fn new(c: &Cast, eye: V3, p: V3) -> Screen {
        let (way, long) = (norm(sub(p, eye)), len(sub(p, eye)));
        let reach = 0.5 + (UP * ROWS as f64).max(NEAR * COLS as f64);
        let near = |q: V3, r: f64| { let d = sub(q, eye); let k = dot(d, way); k > 0.0 && k - r < long + reach && len(sub(d, mul(way, k))) < r + reach };
        let balls = c.trees.iter().flat_map(|t| t.lobes.iter().map(|l| (l.c, 1.12 * l.r)).chain(t.pos.iter().copied().zip(t.radius.iter().copied()).filter(|b| b.1 > 0.05))).filter(|(q, r)| near(*q, *r)).collect();
        Screen { balls }
    }
    /// How much of a prop is behind something or in it, 0 to 1
    fn hides(&self, eye: V3, p: V3, r: f64) -> f64 {
        let way = norm(sub(p, eye));
        let side = norm(cross(way, Y));
        let marks = [p, mad(p, side, r), mad(p, side, -r), mad(p, Y, 0.6 * r), mad(p, Y, -0.4 * r)];
        let dark = marks.iter().filter(|m| {
            let to = sub(**m, eye);
            let long = len(to);
            self.balls.iter().any(|(q, r)| { let d = sub(*q, eye); let k = clamp(dot(d, to) / long, 0.0, long); len(sub(d, mul(to, k / long))) < *r })
        }).count();
        dark as f64 / marks.len() as f64
    }
}

/// Look at one stretch in the air from the real camera. `None` if the prop can be seen all the way.
pub fn veer(c: &Cast, story: &Story, h: usize, air: &Stretch, camera: &(dyn Fn(f64) -> (usize, Cam) + Sync)) -> Option<Veer> {
    if c.trees.is_empty() { return None; }
    let (n, r) = (((air.to - air.from) * RATE).ceil() as usize + 1, 0.36 * c.props[h].broad() * c.props[h].scale);
    let all = ROWS * COLS;
    let offset = |s: usize| [(s / COLS) as f64 * UP + LOW as f64 * UP, (s % COLS) as f64 * NEAR];
    let home = (-LOW) as usize * COLS;
    let wood = trunks(c);
    // What it costs to be there, for every moment and every place
    let mut cost: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut hidden = 0;
    for i in 0..n {
        let t = (air.from + i as f64 / RATE).min(air.to);
        let (shot, cam) = camera(t);
        let p = story.prop_spot(c, h, shot, t);
        let screen = Screen::new(c, cam.eye, p);
        let ground = (c.ground)(p[0], p[2]);
        let inside = |q: V3| { let s = cam.project(q); s[2] > 0.0 && s[0].abs() < 0.96 && s[1].abs() < 0.92 };
        let was = inside(p);
        let dark = if was { screen.hides(cam.eye, p, r) } else { 0.0 };
        if dark > 0.5 { hidden += 1; }
        cost.push((0..all).map(|s| {
            let [up, near] = offset(s);
            let q = [p[0], p[1] + up + (c.ground)(p[0], p[2] + near) - ground, p[2] + near];
            let mut cost = 0.02 * (up.abs() + near);
            if s != home {
                // It comes down on the ground, and where it is needed
                if air.lands && i + 1 + SOFT as usize > n && (up != 0.0 || air.home) { cost += 1e3; }
                // Not into the grass, a trunk or somebody, and not out of the picture
                if wood.iter().any(|(b, thick)| len(flat(sub(q, *b))) < thick + r + 0.1) { cost += 2.0; }
                if q[1] - (c.ground)(q[0], q[2]) < (p[1] - ground).min(0.9) - 1e-9 { cost += 5.0; }
                if was && !inside(q) { cost += 2.0; }
                for (b, me) in c.players.iter().enumerate() {
                    let at = story.scenes[shot].tracks[b].at(t, c.ground).p;
                    if len(flat(sub(q, at))) < me.front + r + 0.1 && q[1] < at[1] + me.tall + 0.3 { cost += 2.0; }
                }
            }
            cost + if !was { 0.0 } else if s == home { dark } else { screen.hides(cam.eye, q, r) }
        }).collect());
    }
    if hidden < 2 { return None; }
    // The cheapest way through all of them, a step at a time
    let mut best: Vec<f64> = (0..all).map(|s| if s == home || air.free { cost[0][s] } else { f64::MAX }).collect();
    let mut from: Vec<Vec<usize>> = Vec::with_capacity(n);
    for now in &cost[1..] {
        let (mut next, mut back) = (vec![f64::MAX; all], vec![home; all]);
        for s in 0..all {
            let (row, col) = (s / COLS, s % COLS);
            for a in row.saturating_sub(1)..=(row + 1).min(ROWS - 1) { for b in col.saturating_sub(1)..=(col + 1).min(COLS - 1) {
                let step = 0.05 * ((a != row) as i32 + (b != col) as i32) as f64;
                let sum = best[a * COLS + b] + step + now[s];
                if sum < next[s] { (next[s], back[s]) = (sum, a * COLS + b); }
            } }
        }
        best = next;
        from.push(back);
    }
    let mut s = (0..all).fold(home, |a, b| if best[b] < best[a] { b } else { a });
    let mut way = vec![offset(s)];
    for back in from.iter().rev() { s = back[s]; way.push(offset(s)); }
    way.reverse();
    Some(Veer { from: air.from, to: air.to, way })
}
