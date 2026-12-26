//! How a body walks on its arms. Every foot is put down in one place and stays there while the body passes over it.
use crate::{flesh::*, moves::*, arms::Armed};
use g_core::*;
use std::sync::Arc;

const RATE: f64 = 60.0;
/// The part of a step a foot spends in the air
const SWING: f64 = 0.36;

/// The clock of a walk: how many times all arms have stepped by now
#[derive(Clone, Debug)]
pub struct Gait { t0: f64, t1: f64, turns: Arc<[f64]>, /** how many arms */ n: usize }

/// One step of one arm: when it lifts and lands, and when the body is right over the place it goes to
#[derive(Clone, Copy, Debug)]
pub struct Pace { pub arm: usize, pub lift: f64, pub land: f64, over: f64 }

/// Two teams, every other arm in each, and in each team the wave runs from the back to the front
fn turn_of(arm: usize, n: usize) -> f64 { (arm % 2) as f64 * 0.5 + 0.28 / (n / 2) as f64 * if arm < n / 2 { n / 2 - 1 - arm } else { arm - n / 2 } as f64 }

impl Gait {
    /// `covered` is the way walked at a time. Slow walkers take short steps, so a walk starts and ends with small ones.
    pub fn new(t0: f64, t1: f64, b: &Armed, covered: impl Fn(f64) -> f64) -> Gait {
        let k = b.s * b.long / 0.92;
        let (mut turns, mut last) = (0.0, covered(t0));
        let table = (0..=((t1 - t0) * RATE).ceil() as usize).map(|i| {
            let now = covered(t0 + i as f64 / RATE);
            let by = (now - last).max(0.0);
            turns += by / (k * (0.42 + 0.3 * by * RATE / k.sqrt()).min(1.15));
            last = now;
            turns
        }).collect();
        Gait { t0, t1, turns: table, n: b.n }
    }
    pub fn at(&self, t: f64) -> f64 {
        let x = clamp((t - self.t0) * RATE, 0.0, (self.turns.len() - 1) as f64);
        let i = (x as usize).min(self.turns.len().saturating_sub(2));
        mix(self.turns[i], self.turns[(i + 1).min(self.turns.len() - 1)], x - i as f64)
    }
    /// When the clock shows this
    fn when(&self, turns: f64) -> Option<f64> {
        let i = self.turns.partition_point(|x| *x < turns);
        if i >= self.turns.len() { return None; }
        if i == 0 { return Some(self.t0); }
        let (a, b) = (self.turns[i - 1], self.turns[i]);
        Some((self.t0 + (i as f64 - 1.0 + (turns - a) / (b - a).max(1e-9)) / RATE).min(self.t1))
    }
    /// All steps that begin before `until`, arm by arm
    fn paces(&self, until: f64) -> Vec<Pace> {
        (0..self.n).flat_map(|arm| (0..).map_while(move |n| {
            let c = n as f64 + turn_of(arm, self.n);
            let lift = self.when(c).filter(|t| *t < until.min(self.t1 - 0.12))?;
            // No foot hangs in the air because the body slows down
            let land = clamp(self.when(c + SWING).unwrap_or(self.t1), lift + 0.16, lift + 0.36);
            Some(Pace { arm, lift, land, over: self.when(c + SWING + 0.5 * (1.0 - SWING)).unwrap_or(self.t1) })
        })).collect()
    }
}

/// Every walk on this track with its steps, and when something else took over
pub fn walks(track: &Track) -> Vec<(f64, f64, Option<&Move>, Vec<Pace>)> {
    track.moves.iter().enumerate().filter_map(|(i, m)| {
        let Move::Glide(Glide { feet: Some(g), .. }) = m else { return None };
        let next = track.moves.get(i + 1);
        Some((g.t0, g.t1, next, g.paces(next.map_or(f64::MAX, |n| n.start()))))
    }).collect()
}

/// Where a foot goes next. Without a place of its own it rests under the body, wherever that is.
#[derive(Clone, Copy, Debug)]
struct Hold { lift: f64, land: f64, from: (V3, V3), to: Option<(V3, V3)> }

/// All the places the feet of one actor stand on during one shot
pub struct Steps { feet: Vec<Vec<Hold>> }

/// A foot on its way: where it is, which way its tip lies, how high it is lifted, and 1 while it keeps its place
pub struct Placed { pub p: V3, pub out: V3, pub up: f64, pub kept: f64 }

impl Steps {
    /// `rest` is where a foot would stand if nobody walked: arm, time, and whether it still trails behind a turn
    pub fn new(track: &Track, b: &Armed, rest: &dyn Fn(usize, f64, bool) -> (V3, V3)) -> Option<Steps> {
        let walks = walks(track);
        if walks.is_empty() { return None; }
        let s = b.s;
        let mut all = Steps { feet: vec![Vec::new(); b.n] };
        for (t0, t1, next, paces) in &walks {
            for arm in 0..b.n {
                let mut free = *t0;
                // From now on it stays where it stands, unless it is in the air: then it lands first
                match all.feet[arm].last() {
                    Some(h) if h.to.is_some() || h.land > *t0 => free = free.max(h.land + 0.02),
                    _ => { let here = rest(arm, *t0, true); all.feet[arm].push(Hold { lift: *t0, land: *t0, from: here, to: Some(here) }); }
                }
                let mut step = |lift: f64, land: f64, to: Option<(V3, V3)>| {
                    let here = rest(arm, lift, true);
                    let from = all.foot(arm, lift, s, here).map_or(here, |f| (f.p, f.out));
                    all.feet[arm].push(Hold { lift, land, from, to });
                };
                for p in paces.iter().filter(|p| p.arm == arm) {
                    if p.land < free + 0.1 { continue; }
                    let (lift, land) = (p.lift.max(free), p.land.max(free + 0.14));
                    step(lift, land, Some(rest(arm, p.over, false)));
                    free = land + 0.02;
                }
                // At the end everybody gathers their feet, one after the other, to where they belong after the last turn
                let until = next.map_or(f64::MAX, |n| n.start());
                if until > t1 + 0.7 {
                    let (t, free) = (free.max(t1 - 0.08 + 0.55 * turn_of(arm, b.n)), (t1 + 1.4).min(until));
                    step(t, t + 0.3, Some(rest(arm, free, true)));
                    step(free.max(t + 0.3), free.max(t + 0.3), None);
                } else if !matches!(next, Some(Move::Glide(_))) {
                    let t = free.max(until + 0.2);
                    step(t, t + 0.15, None);
                }
            }
        }
        Some(all)
    }

    /// `rest` is where it would stand by itself right now
    pub fn foot(&self, arm: usize, t: f64, s: f64, rest: (V3, V3)) -> Option<Placed> {
        let holds = &self.feet[arm];
        let i = holds.iter().rposition(|h| h.lift <= t)?;
        let h = &holds[i];
        let (p, out) = h.to.unwrap_or(rest);
        let was = i > 0 && holds[i - 1].to.is_some();
        let kept = mix(was as u8 as f64, h.to.is_some() as u8 as f64, smooth(0.0, 0.12, t - h.lift));
        if t >= h.land { return Some(Placed { p, out, up: 0.0, kept }); }
        let u = (t - h.lift) / (h.land - h.lift);
        // Up first, then forward, then down: a step is never a slide, however short it is
        let far = len(flat(sub(p, h.from.0)));
        let up = (u * std::f64::consts::PI).sin().max(0.0).powf(0.6) * (0.4 * smooth(0.0, 0.04 * s, far) + 0.6 * smooth(0.0, 0.4 * s, far));
        // It swings a little outward, around the feet that stand
        let on = smooth(0.1, 0.9, u);
        let way = mad(mix3(h.from.0, p, on), out, 0.32 * s * up * on * (1.0 - on));
        Some(Placed { p: way, out: norm(mix3(h.from.1, out, u)), up, kept })
    }
}

/// Where a foot rests around a body that faces `yaw`, and which way it points
pub fn home(b: &Armed, arm: usize, root: V3, yaw: f64) -> (V3, V3) {
    let (f, x) = axes(yaw);
    let az = b.angle(arm);
    let out = add(mul(x, az.sin()), mul(f, az.cos()));
    (mad(root, out, (b.stance() + 0.09 * b.long * (arm as f64 * 5.2).sin()) * b.s), out)
}
/// A foot follows a turn a moment later, each in its own time: this is the moment it still sees at `t`
pub fn late(arm: usize, t: f64) -> f64 { t - 0.05 - 0.035 * ((arm * 3) % 8) as f64 }
