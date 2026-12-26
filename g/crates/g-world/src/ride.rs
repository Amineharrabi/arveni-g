//! Where a built thing goes, and what its joints and lights do on the way.
//! It is driven once through the whole film, a little at a time, so weight, turning circles and momentum come by themselves.
use crate::flesh::{axes, flat, heading, wrap, Ground, Y};
use crate::machine::{Machine, Motion3};
use crate::solid::Frame;
use arveni::model::{Act, Film, Hinge, Way};
use g_core::*;
use std::f64::consts::PI;

const RATE: f64 = 60.0;
const STEPS: usize = 2; // small steps between two rows

#[derive(Clone, Debug)]
struct Row { p: V3, yaw: f64, pitch: f64, bank: f64, speed: f64, air: f64, turned: Vec<f64>, glow: Vec<f64> }
#[derive(Clone, Debug)]
pub struct Ride { rows: Vec<Row>, still: bool }

/// Where it is right now
#[derive(Clone, Copy, Debug)]
pub struct Place { pub p: V3, pub yaw: f64, pub speed: f64, pub air: f64, /** where it is carried, and its three axes */ pub root: Frame }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal { Rest, Head(f64), To(V3, f64), Around(V3, f64) }
#[derive(Clone, Copy, Debug)]
struct Stroke { t0: f64, dur: f64, from: f64, to: f64 }
impl Stroke { fn at(&self, t: f64) -> f64 { mix(self.from, self.to, smooth(0.0, 1.0, (t - self.t0) / self.dur.max(1e-3))) } }

/// What it could bump into: a place, and how much room it needs
pub struct Course<'a> { pub film: &'a Film, pub ground: Ground<'a>, pub posts: Vec<(V3, f64)>, pub spot: &'a dyn Fn(&str) -> Option<(V3, f64)> }

impl Ride {
    pub fn new(m: &Machine, name: &str, home: V3, c: &Course) -> Ride {
        let (film, ground) = (c.film, c.ground);
        let events: Vec<(f64, bool, &Act)> = film.shots.iter().flat_map(|s| s.events.iter().filter(|e| e.who == name).map(move |e| (s.start + e.t, e.t < 0.05, &e.act))).collect();
        let [wide, tall, long] = m.size();
        let big = clamp((long.max(wide).max(tall) / 1.8).sqrt(), 0.35, 3.0);
        let side = |w: &Way, from: V3| -> Goal { match w {
            Way::Left => Goal::Head(-PI / 2.0), Way::Right => Goal::Head(PI / 2.0), Way::Away => Goal::Head(PI), Way::Closer => Goal::Head(0.0), Way::On => Goal::Rest,
            Way::To { target } => (c.spot)(target).map_or(Goal::Rest, |(p, r)| Goal::To(p, r + 0.6 * long.max(wide) + 0.2)),
            Way::Around { target } => (c.spot)(target).map_or(Goal::Rest, |(p, r)| Goal::Around(p, r + 0.8 * long.max(wide) + 1.2)),
            // The sea is far out, past the edge of the hill, on the side it is on already
            Way::Over { target } if target == "sea" => Goal::To([if from[0] > 0.0 { 45.0 } else { -45.0 }, 0.0, -90.0], 0.0),
            Way::Over { target } => (c.spot)(target).map_or(Goal::Rest, |(p, _)| { let d = norm(flat(sub(p, from))); Goal::To(mad(p, d, 60.0), 0.0) }),
        } };
        let toward = |g: Goal, p: V3, yaw: f64| match g { Goal::Rest => yaw, Goal::Head(h) => h, Goal::To(q, _) => heading(sub(q, p)), Goal::Around(q, r) => {
            // Along the circle, and back to it when it strays
            let out = flat(sub(p, q));
            let turn = if wrap(heading(out) + PI / 2.0 - yaw).abs() < PI / 2.0 { 1.0 } else { -1.0 };
            heading(out) + turn * (PI / 2.0 + clamp((len(out) - r) / r, -0.8, 1.2))
        } };
        // It rests the way it is going to leave. What is longer than wide shows its side.
        let first = events.iter().find_map(|(_, _, a)| match a { Act::Roll { way } | Act::Fly { way } | Act::Face { way } if *way != Way::On => Some(toward(side(way, home), home, 0.0)), _ => None });
        // On a page it stands like in a catalogue: turned enough to show its side, and its front too
        let across = if film.place.page.is_some() { 1.05 } else { PI / 2.0 };
        let mut yaw = first.unwrap_or(if long > 1.25 * wide { if home[0] > 1.5 { -across } else { across } } else { if home[0] > 1.5 { -0.3 } else { 0.3 } });
        let mut p = flat(home);
        let (mut goal, mut flying, mut landing, mut v, mut spin, mut vy, mut pitch, mut bank, mut nose, mut air) = (Goal::Rest, false, false, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let (mut going, mut until, mut floor) = (false, film.dur, 0.0f64);
        let leads = m.dofs.len();
        let (mut angle, mut rate, mut want) = (vec![0.0; leads], vec![0.0; leads], vec![0.0; leads]);
        let mut strokes: Vec<(usize, Stroke)> = Vec::new();
        let mut open: Vec<Stroke> = vec![Stroke { t0: -9.0, dur: 1.0, from: 0.0, to: 0.0 }; leads];
        // A light that nobody ever switches is simply on
        let mut glow: Vec<Stroke> = m.lights.iter().map(|l| { let v = if events.iter().any(|(_, _, a)| matches!(a, Act::Light { part, .. } | Act::Dim { part, .. } if part == l)) { 0.0 } else { 1.0 }; Stroke { t0: -9.0, dur: 1.0, from: v, to: v } }).collect();
        let (hy, _) = m.stand(p, yaw, ground);
        let mut y = hy;
        let mut rows = Vec::new();
        let mut next = 0;
        let dt = 1.0 / (RATE * STEPS as f64);
        let (cruise, fast, climb) = (3.4 * big, 5.2 * big, clamp(tall / 1.2, 0.5, 3.0));
        for i in 0..=(film.dur * RATE) as usize * STEPS + STEPS {
            let t = i as f64 * dt;
            while let Some((te, cut, act)) = events.get(next).filter(|e| e.0 <= t + 1e-9) {
                next += 1;
                match act {
                    Act::Roll { way } | Act::Fly { way } => {
                        let resting = v < 0.15 && !flying;
                        let g = side(way, p);
                        goal = if g == Goal::Rest { Goal::Head(yaw) } else { g };
                        if resting && *cut { yaw = toward(goal, p, yaw); }
                        going = true;
                        landing = false;
                        if matches!(act, Act::Fly { .. }) { if !flying { floor = y; } flying = true; } else if flying { landing = true; }
                        until = film.shots.iter().map(|s| s.start + s.dur).find(|e| *e > *te).unwrap_or(film.dur);
                    }
                    Act::Face { way } => { let g = side(way, p); let h = toward(g, p, yaw); if *cut && v < 0.15 { yaw = h; } else { goal = Goal::Head(h); going = v > 0.15; } }
                    Act::Land => { landing = flying; if ground(p[0], p[2]) < -3.0 { goal = Goal::To(home, 3.0); } }
                    Act::Stop => { going = false; for w in &mut want { *w = 0.0; } }
                    Act::Turn { part, times, dur } => if let Some(d) = m.dof(part) {
                        let (lead, k) = (m.dofs[d].lead, m.dofs[d].ratio);
                        match times { Some(n) => strokes.push((lead, Stroke { t0: t, dur: dur.unwrap_or(0.6 + 1.3 * n.abs()), from: 0.0, to: n / k })), None => { want[lead] = 0.55 / k; if let Some(d) = dur { strokes.push((lead, Stroke { t0: t + d, dur: -1.0, from: 0.0, to: 0.0 })); } } }
                    },
                    Act::Open { part, dur } | Act::Close { part, dur } => if let Some(d) = m.dof(part) {
                        let to = if matches!(act, Act::Open { .. }) { 1.0 } else { 0.0 };
                        open[d] = Stroke { t0: t, dur: dur.unwrap_or(1.4), from: open[d].at(t), to };
                    },
                    Act::Light { part, dur } | Act::Dim { part, dur } => if let Some(k) = m.lights.iter().position(|l| l == part) {
                        glow[k] = Stroke { t0: t, dur: dur.unwrap_or(0.7), from: glow[k].at(t), to: if matches!(act, Act::Light { .. }) { 1.0 } else { 0.0 } };
                    },
                    _ => {}
                }
            }

            // Where to, and how fast
            let (stand, tip) = m.stand(p, yaw, ground);
            let grounded = !flying || y <= stand + 0.01 && vy <= 0.0;
            let mut to = toward(goal, p, yaw);
            if grounded { for (q, r) in &c.posts {
                // Around what stands in the way
                let (d, f) = (flat(sub(*q, p)), axes(yaw).0);
                let (ahead, room) = (dot(d, f), r + 0.35 * wide.min(long) + 0.25);
                let off = d[0] * f[2] - d[2] * f[0]; // to its left
                if ahead > 0.0 && ahead < 4.0 * big + room && off.abs() < room { to = yaw - if off > 0.0 { 1.0 } else { -1.0 } * 0.9 * (1.0 - ahead / (4.0 * big + room)); }
            } }
            let left = if let Goal::To(q, r) = goal { (len(flat(sub(q, p))) - r).max(0.0) } else { 1e9 };
            let mut most = if flying && !landing { fast } else { cruise };
            if left < 1e8 && !flying { most = most.min(clamp(1.5 * left / (until - t).max(0.6), 0.5 * big, 1.5 * cruise)); }
            let brake = 1.6 * big;
            let target = if !going || landing && grounded { 0.0 } else { most.min((2.0 * brake * left).sqrt()) };
            if !flying && left < 0.02 { going = false; }
            // On the ground it gathers speed slowly, downhill faster
            let push = if flying { 2.4 * big } else { (0.75 * big - 3.0 * tip.sin()).max(0.3) };
            v += clamp(target - v, -if landing { 1.3 * brake } else { 2.0 * brake } * dt, push * dt);
            let err = wrap(to - yaw);
            let most_spin = if !grounded { 0.75 } else if v < 0.2 && matches!(goal, Goal::Head(_)) { 1.8 } else { (v / (1.1 * long.max(wide).max(0.3))).min(1.6) };
            spin += (clamp(1.7 * err, -most_spin, most_spin) - spin) * (dt / 0.38).min(1.0);
            yaw += spin * dt;
            p = mad(p, axes(yaw).0, v * dt);

            // Up and down
            if flying && !landing {
                // First the nose, then the rest
                if v > 0.55 * fast || !grounded { nose = (nose + dt / 0.9).min(1.0); }
                let goal_y = (ground(p[0], p[2]) - m.low() + 1.7 * climb).max(floor + 2.6 * climb);
                let rise = clamp(0.75 * (goal_y - y), -1.2 * big, 1.5 * big) * smooth(0.55, 1.0, nose);
                vy += (rise - vy) * (dt / 0.55).min(1.0);
            } else if flying {
                let above = y - stand;
                vy += (-clamp(0.9 * above, 0.18 * big, 1.5 * big) - vy) * (dt / 0.4).min(1.0);
                nose = (nose - dt / 1.2).max(0.0);
                if above < 0.01 { (flying, landing, going, vy) = (false, false, false, 0.0); }
            } else { nose = (nose - dt / 0.8).max(0.0); vy = 0.0; }
            y = if flying { (y + vy * dt).max(stand) } else { stand };
            let up = if y > stand + 1e-6 { smooth(0.0, 0.5 * climb, y - stand) } else { 0.0 };
            air += (up - air) * (dt / 0.1).min(1.0);
            let aim = mix(tip, 0.0, smooth(0.0, 0.8, y - stand)) + if v > 0.1 { 0.8 * (vy / v.max(0.5)).atan() } else { 0.0 } + 0.2 * nose * (1.0 - smooth(0.9, 2.2, (y - stand) / climb)) * if flying && !landing { 1.0 } else { 0.4 };
            pitch += (aim - pitch) * (dt / 0.16).min(1.0);
            let lean = clamp((v * spin / 9.8).atan() * if grounded { 0.9 } else { 1.7 }, -0.5, 0.5);
            bank += (lean - bank) * (dt / 0.3).min(1.0);

            // Wheels, and whatever else goes around
            for (d, dof) in m.dofs.iter().enumerate() {
                if dof.how != Hinge::Turns { continue; }
                if let (Some(k), true) = (dof.rolls, m.dofs.iter().position(|q| q.lead == dof.lead && q.rolls.is_some()) == Some(d)) { angle[dof.lead] += v * dt * k / dof.ratio; }
            }
            for k in 0..leads {
                // What rolls needs no other push
                let rolled = m.dofs.iter().any(|d| d.lead == k && d.rolls.is_some());
                let to = if rolled { want[k] * (1.0 - smooth(0.1, 0.8, v)) } else { want[k] };
                rate[k] += (to - rate[k]) * (dt / 0.6).min(1.0);
                angle[k] += rate[k] * dt;
            }
            strokes.retain(|(k, s)| {
                if s.dur < 0.0 { if t >= s.t0 { want[*k] = 0.0; } return t < s.t0; }
                angle[*k] += s.at(t + dt) - s.at(t);
                t < s.t0 + s.dur
            });

            if i % STEPS == 0 {
                // Tipped back, it stands on its back end
                let extra = pitch - tip;
                let lift = if !flying || y < stand + 0.5 { (-0.7 * m.ends()[0] * extra.sin()).max(0.7 * -m.ends()[1] * extra.sin()).max(0.0) } else { 0.0 };
                rows.push(Row { p: [p[0], y + lift, p[2]], yaw, pitch, bank, speed: v, air, turned: m.joints(&|k| angle[k], &|k| open[k].at(t)), glow: glow.iter().map(|g| g.at(t)).collect() });
            }
        }
        let still = rows.iter().all(|r| r.speed < 0.01);
        Ride { rows, still }
    }

    fn between<R>(&self, t: f64, f: impl FnOnce(&Row, &Row, f64) -> R) -> R {
        let x = clamp(t * RATE, 0.0, (self.rows.len() - 1) as f64);
        let i = (x as usize).min(self.rows.len().max(2) - 2);
        f(&self.rows[i], &self.rows[(i + 1).min(self.rows.len() - 1)], x - i as f64)
    }
    pub fn moves(&self) -> bool { !self.still }
    pub fn at(&self, t: f64) -> Place {
        self.between(t, |a, b, k| {
            let yaw = a.yaw + wrap(b.yaw - a.yaw) * k;
            let (f, x) = axes(yaw);
            let p = mix3(a.p, b.p, k);
            let root = Frame { p, x, y: Y, z: f }.turned(p, x, -mix(a.pitch, b.pitch, k));
            Place { p, yaw, speed: mix(a.speed, b.speed, k), air: mix(a.air, b.air, k), root: root.turned(p, root.z, -mix(a.bank, b.bank, k)) }
        })
    }
    /// Everything a machine needs to know to stand there as it does then
    pub fn motion<R>(&self, t: f64, more: impl FnOnce(Motion3) -> R) -> R {
        let root = self.at(t).root;
        self.between(t, |a, b, k| {
            let both = |a: &[f64], b: &[f64]| -> Vec<f64> { a.iter().zip(b).map(|(x, y)| mix(*x, *y, k)).collect() };
            more(Motion3 { root, turned: &both(&a.turned, &b.turned), glow: &both(&a.glow, &b.glow), t, gust: 0.0 })
        })
    }
}
