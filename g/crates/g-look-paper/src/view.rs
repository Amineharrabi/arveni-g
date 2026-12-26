//! What paper decides once for a shot, on top of how the ground is cut into strips.
use crate::body::{Clue, Cue, UNDER, clue, cues, lift, overlook};
pub use g_draw::{strips::{Row, Strips}, view::View};
use crate::land::{join, slabs, wander, Slab};
use crate::stack::P;
use arveni::model::{Cover, LandForm};
use g_core::*;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

pub fn lowest(p: &[P]) -> f64 { p.iter().map(|q| q[1]).fold(f64::MIN, f64::max) }

/// One moment of a shot. For everybody in it: how far aside and away, how big, and a box around the face on the picture.
pub struct Seen { pub view: View, pub who: Vec<(f64, f64, f64, [f64; 4])> }
/// Poses in a second
const POSES: f64 = 8.0;

/// A sheet of tracing paper that stands upright in the air
#[derive(Clone, Debug, PartialEq)]
pub struct Mist { /** meters from the shot's first camera */ pub d: f64, /** how much it hides */ pub hide: f64, /** the strip right in front of it, if there is one */ pub row: Option<usize> }
/// Fog in a few steps: how much is hidden behind the first sheet, behind two, and so on. The sun must still show through all of them.
const FOG: [f64; 4] = [0.3, 0.49, 0.66, 0.8];
/// Where the air gets that thick. Every sheet stands where half of its step is reached. `clear`: up to where there is no fog.
fn mists(amount: f64, clear: f64) -> Vec<Mist> {
    if amount <= 0.0 { return Vec::new(); }
    (0..FOG.len()).map(|i| {
        let was = if i == 0 { 0.1 } else { FOG[i - 1] };
        // The inverse of [`g_core::fog`]
        let q = -(1.0 - (was + FOG[i]) / 2.0).ln() / (0.02 * (2.3 * amount).exp());
        Mist { d: (clear + (q + (q * q + 1.6 * clear * q).sqrt()) / 2.0).max(1.3 * clear), hide: 1.0 - (1.0 - FOG[i]) / (1.0 - if i == 0 { 0.0 } else { FOG[i - 1] }), row: None }
    }).collect()
}

/// Decisions that hold for a whole shot, so nothing re-cuts itself while it plays
pub struct Plan {
    pub strips: Strips,
    /// Choices for every character, one for each pose, and the shot's first second
    pub cast: Vec<Vec<Cue>>, pub start: f64,
    /// The shot from beginning to end: where the lens is, and who stands where
    pub seen: Vec<Seen>,
    /// Worn props seen from below
    pub under: HashSet<usize>,
    /// How high a prop sits on a head while it rests, by prop and wearer
    pub rest: HashMap<(usize, usize), f64>,
    /// One for each strip, where the ground is not a green hill
    pub slabs: Vec<Slab>,
    /// Fog, from far to near
    pub mist: Vec<Mist>,
}
impl std::ops::Deref for Plan { type Target = Strips; fn deref(&self) -> &Strips { &self.strips } }
/// A box around eyes and mouth, on the picture
pub fn face(a: &Actor, v: &View) -> [f64; 4] {
    let spots = a.eyes.iter().map(|e| (e.c, 1.2 * e.r)).chain(a.mouths.iter().map(|m| (m.c, 1.1 * m.r)));
    spots.map(|(q, r)| (v.px(q), r)).filter(|(q, _)| q[0].is_finite()).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (q, r)| { let r = r * v.unit(q[2]); [b[0].min(q[0] - r), b[1].min(q[1] - r), b[2].max(q[0] + r), b[3].max(q[1] + r)] })
}
impl Plan {
    /// What was decided for a character at this time
    pub fn cue(&self, who: usize, t: f64) -> Option<&Cue> { let c = self.cast.get(who)?; c.get((((t - self.start) * POSES).round().max(0.0) as usize).min(c.len().saturating_sub(1))) }


    pub fn new(stage: &dyn Stage, state: &State, w: f64, h: f64) -> Plan {
        let mut p = Plan { strips: Strips::new(stage, state, w, h), cast: Vec::new(), start: 0.0, seen: Vec::new(), under: HashSet::new(), rest: HashMap::new(), slabs: Vec::new(), mist: Vec::new() };
        if let Some(s) = stage.film().shots.get(state.shot) {
            p.start = s.start;
            let seen: Vec<(Seen, Vec<Clue>, Vec<Option<f64>>, Vec<Option<(usize, f64)>>, f64)> = (0..=(s.dur * POSES).ceil().max(1.0) as usize).into_par_iter().map(|i| {
                let s = stage.at(s.start + (i as f64 / POSES).min(s.dur * 0.999));
                let v = View::new(s.cam, w, h);
                (Seen { view: v, who: s.actors.iter().map(|a| (p.beside(a.root), p.along(a.root), a.scale, face(a, &v))).collect() },
                 s.actors.iter().map(|a| clue(a, &v.cam, p.feet(stage, a)[0])).collect(),
                 s.props.iter().map(|h| (h.mode != PropMode::Air).then(|| overlook(h, &v))).collect(),
                 s.props.iter().map(|h| h.owner.filter(|&o| h.mode == PropMode::Worn && o < s.actors.len()).map(|o| (o, lift(h, &s.actors[o])))).collect(),
                 s.clear)
            }).collect();
            for i in 0..state.props.len() {
                let on: Vec<f64> = seen.iter().filter_map(|s| s.2.get(i).copied().flatten()).collect();
                if !on.is_empty() && on.iter().sum::<f64>() / (on.len() as f64) < UNDER { p.under.insert(i); }
                for who in 0..state.actors.len() {
                    let mut high: Vec<f64> = seen.iter().filter_map(|s| s.3.get(i).copied().flatten()).filter(|q| q.0 == who).map(|q| q.1).collect();
                    high.sort_by(f64::total_cmp);
                    if let Some(&r) = high.get(high.len() / 5) { p.rest.insert((i, who), r); }
                }
            }
            let clear = seen.iter().map(|s| s.4).fold(0.0, f64::max);
            let (mut all, mut clues): (Vec<Seen>, Vec<Vec<Clue>>) = (Vec::new(), state.actors.iter().map(|_| Vec::new()).collect());
            for (s, c, ..) in seen { all.push(s); for (list, c) in clues.iter_mut().zip(c) { list.push(c); } }
            (p.seen, p.cast) = (all, clues.iter().map(|c| cues(c)).collect());
            let fog = mists(stage.film().place.fog, clear);
            if stage.cover() != Cover::Grass { join(stage, &mut p.strips, &p.seen, &fog.iter().map(|m| m.d).collect::<Vec<_>>()); }
            p.hang(fog);
        }
        let land = &stage.film().place.land;
        if (land.form, land.of) != (LandForm::Hill, Cover::Grass) {
            wander(&mut p.strips.rows);
            let views: Vec<View> = if p.seen.is_empty() { vec![p.open] } else { p.seen.iter().step_by(4).chain(p.seen.last()).map(|s| s.view).collect() };
            p.slabs = slabs(stage, &p.strips, &views);
        }
        p
    }
    /// Sheets of fog stand between the strips. Whoever the shot is about is in front of all of them, wherever they go.
    fn hang(&mut self, mut all: Vec<Mist>) {
        for m in &mut all {
            m.row = self.rows.iter().rposition(|r| r.d >= m.d);
            if let Some(i) = m.row { m.d = self.rows[i].d; }
        }
        // Two that would stand in one place become one that hides as much
        let mut out: Vec<Mist> = Vec::new();
        for m in all { match out.last_mut() { Some(l) if (l.d - m.d).abs() < 1e-6 => l.hide = 1.0 - (1.0 - l.hide) * (1.0 - m.hide), _ => out.push(m) } }
        out.reverse();
        self.mist = out;
    }
}
