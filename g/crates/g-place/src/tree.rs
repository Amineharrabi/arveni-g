//! What all trees share: wood that carries leaves, and how the wind bends it.
use crate::{birch, land::ground, oak, pine, Wind};
use arveni::model::{Film, Kind, Species, Thing};
use g_core::*;
use rayon::prelude::*;

pub const ROOT: u32 = u32::MAX;

/// Wood as it grows, around a foot at the origin
#[derive(Default)]
pub struct Wood { pub pos: Vec<V3>, pub parent: Vec<u32>, pub reach: Vec<f64>, pub flex: Vec<f64> }
impl Wood {
    /// Grow a node at `p` out of `from`. It bends with the wind as much as `from` does, plus `give`.
    pub fn put(&mut self, p: V3, from: u32, give: f64) -> u32 {
        let (reach, flex) = if from == ROOT { (0.0, 0.0) } else { let f = from as usize; (self.reach[f] + len(sub(p, self.pos[f])), self.flex[f] + give) };
        self.pos.push(p); self.parent.push(from); self.reach.push(reach); self.flex.push(flex);
        self.pos.len() as u32 - 1
    }
    pub fn at(&self, i: u32) -> V3 { self.pos[i as usize] }
    /// Bark swells where a branch leaves thicker wood, and the looks measure that by `reach`. A twig too short to grow
    /// out of the swelling would end as an open pipe. Count its last node as `far` from the fork, and it closes to a point.
    pub fn part(&mut self, i: usize, far: f64) { self.reach[i] += far; }
    /// How many tips each node carries
    pub fn load(&self) -> Vec<f64> {
        let mut load = vec![0.0; self.pos.len()];
        for i in (1..load.len()).rev() {
            if load[i] == 0.0 { load[i] = 1.0; }
            load[self.parent[i] as usize] += load[i];
        }
        load
    }
}

/// The lobe a point belongs to: the one it is deepest in
pub fn lobe_of(lobes: &[Lobe], p: V3) -> &Lobe {
    let deep = |l: &Lobe| len(sub(p, l.c)) / l.r;
    let (mut best, mut least) = (&lobes[0], deep(&lobes[0]));
    for l in &lobes[1..] { let d = deep(l); if d < least { (best, least) = (l, d); } }
    best
}

/// Move leafy masses to where the leaves really are, and make them as big as what they hold
pub fn settle(lobes: &mut Vec<Lobe>, points: &[V3], least: f64) {
    for _ in 0..4 {
        let mut sum = vec![(0.0, [0.0; 3], 0.0); lobes.len()];
        for &p in points { let s = &mut sum[lobe_of(lobes, p).index]; s.0 += 1.0; s.1 = add(s.1, p); s.2 += dot(p, p); }
        for (l, (n, at, sq)) in lobes.iter_mut().zip(sum) {
            if n < 4.0 { l.r = 0.0; continue; }
            l.c = mul(at, 1.0 / n);
            l.r = ((sq / n - dot(l.c, l.c)).max(0.0).sqrt() * 1.25).max(least);
        }
        lobes.retain(|l| l.r > 0.0);
        for (i, l) in lobes.iter_mut().enumerate() { l.index = i; }
    }
}

/// The hill never falls away faster than this, in meters per meter
const STEEP: f64 = 0.5;

/// Give a tree a foot that holds on a slope. Every look widens the lowest wood into roots, up to `wide` from the middle.
/// Where the ground falls away, the roots on that side must still go into it, and their open end must stay out of sight.
fn root(tree: &mut Tree, film: &Film) {
    let flare = match tree.species { Species::Oak => 2.2, Species::Pine => 1.8, Species::Birch => 1.6 };
    let (end, foot, base, wide) = (tree.pos[0], tree.pos[1], tree.base, tree.radius[0] * flare);
    // The world grows its trees before it knows their places, so they get ready for the steepest one. Standing on the hill, we can look.
    let below = |x: f64, z: f64| base[1] - ground(film, base[0] + x, base[2] + z);
    let fall = if below(0.0, 0.0).abs() > 1e-6 { STEEP * wide } else { (0..16).map(|k| { let (s, c) = (k as f64 / 16.0 * TAU).sin_cos(); below(c * wide, s * wide) }).fold(0.0, f64::max) };
    // The end faces halfway between straight down and the way the stem comes in, which lifts one side of it
    let lean = ((1.0 + norm(sub(end, foot))[1]) / 2.0).max(0.0).sqrt();
    if fall + wide * lean + 0.12 <= -end[1] { return; }

    // A stem that leans from its first joint on would lift the roots on one side into the air. Stand straight in the ground, lean later.
    let stem = (2..tree.pos.len()).take_while(|&i| tree.parent[i] as usize == i - 1 && tree.pos[i][1] < 1.3).count();
    for p in &mut tree.pos[2..2 + stem] { let k = smooth(0.0, 1.3, p[1]); *p = [mix(foot[0], p[0], k), p[1], mix(foot[2], p[2], k)]; }
    // The looks stop widening at the ground. Slimmer wood just below it lets the roots go on spreading until `last`.
    let (top, last) = (tree.pos[2], -0.22 * wide);
    let deep = (fall + 0.12).max(0.2 - last);
    let joints = ((top[1] + deep) / 0.43).ceil().max(2.0) as usize;
    let more = joints - 2;
    let height = |j: usize| mix(-deep, top[1], j as f64 / joints as f64);
    let slim = |y: f64| mix((1.0 + 0.6 * (flare - 1.0)) / flare, 1.0, clamp01((top[1] - y) / (top[1] - last)));
    for p in &mut tree.parent[2..] { *p += more as u32; }
    for l in &mut tree.leaves { l.node += more as u32; }
    tree.parent.splice(..2, (0..joints as u32).map(|j| j.checked_sub(1).unwrap_or(ROOT)));
    tree.pos.splice(..2, (0..joints).map(|j| [foot[0], height(j), foot[2]]));
    let (girth, load, reach) = (tree.radius[0], tree.load[0], tree.reach[2] - top[1]);
    tree.radius.splice(..2, (0..joints).map(|j| girth * slim(height(j))));
    tree.reach.splice(..2, (0..joints).map(|j| reach + height(j)));
    tree.load.splice(..2, vec![load; joints]);
    tree.flex.splice(..2, vec![0.0; joints]);
}

/// Plant a tree that grew around the origin
pub fn plant(mut tree: Tree) -> Tree {
    let base = tree.base;
    for p in &mut tree.pos { *p = add(*p, base); }
    for l in &mut tree.leaves { l.p = add(l.p, base); }
    for l in &mut tree.lobes {
        l.c = add(l.c, base);
        let mut near = 1e9;
        for (i, p) in tree.pos.iter().enumerate().step_by(3) { let d = len(sub(*p, l.c)); if d < near { near = d; l.node = i as u32; } }
    }
    tree.crown = add(tree.crown, base);
    tree
}

/// Grow a tree with its foot at `base`
pub fn grow(film: &Film, thing: &Thing, base: V3) -> Tree {
    let (species, age) = match thing.kind { Kind::Tree { species, age } => (species, age), _ => (Species::Oak, 60.0) };
    // Every tree in the film is its own tree, even two of the same kind
    let nth = film.place.things.iter().filter(|t| matches!(t.kind, Kind::Tree { .. })).position(|t| t.name == thing.name).unwrap_or(0);
    let r = Rng::new(film.seed as i64 * 31 + 5 + nth as i64 * 7919);
    let age = clamp(age, 10.0, 200.0);
    let mut tree = match species { Species::Oak => oak::grow(age, r, base), Species::Pine => pine::grow(age, r, base), Species::Birch => birch::grow(age, r, base) };
    root(&mut tree, film);
    if nth > 0 { // seen from another side, too
        let (s, c) = (nth as f64 * 2.4).sin_cos();
        let turn = |v: V3| [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s];
        for p in &mut tree.pos { *p = turn(*p); }
        for l in &mut tree.leaves { l.p = turn(l.p); l.n = turn(l.n); }
        for l in &mut tree.lobes { l.c = turn(l.c); }
        tree.crown = turn(tree.crown);
    }
    plant(tree)
}

/// Bend a grown tree in the wind. Called for every frame, so it runs on all cores.
pub fn pose(tree: &Tree, wind: &Wind, t: f64) -> TreePose {
    let air = wind.now(t);
    let d = wind.dir;
    let nodes: Vec<V3> = tree.pos.par_iter().zip(&tree.flex).with_min_len(512).map(|(&p, &f)| {
        if f < 1e-4 { return p; }
        let w = air.at(p);
        let hum = (t * 2.1 + p[0] * 0.5 + p[2] * 0.4).sin() * 0.16 * (0.3 + w);
        let push = f * (w * 1.15 + hum);
        [p[0] + d[0] * push, p[1] - push * push * 0.16 + f * 0.1 * (t * 3.1 + p[2]).sin() * w, p[2] + d[2] * push + f * 0.1 * (t * 2.4 + p[0]).sin() * w]
    }).collect();
    // Birch leaves hang on thin stalks and tremble. Pine needles hardly do.
    let (shake, pace) = match tree.species { Species::Oak => (0.03, 1.0), Species::Birch => (0.036, 1.25), Species::Pine => (0.012, 1.0) };
    let moved = |i: u32| sub(nodes[i as usize], tree.pos[i as usize]);
    let leaves = tree.leaves.par_iter().with_min_len(512).map(|l| {
        let (s, f) = (moved(l.node), shake * (0.4 + 1.6 * air.at(l.p)));
        [l.p[0] + s[0] + f * (t * 7.0 * pace + l.seed * 90.0).sin(), l.p[1] + s[1] + f * (t * 8.3 * pace + l.seed * 50.0).sin(), l.p[2] + s[2]]
    }).collect();
    let lobes = tree.lobes.iter().map(|l| Lobe { c: add(l.c, moved(l.node)), ..*l }).collect();
    TreePose { leaves, lobes, lobe_wind: tree.lobes.iter().map(|l| air.at(l.c)).collect(), nodes }
}

/// Leaves torn off and flying at time `t`, around `from`
pub fn loose_leaves(film: &Film, wind: &Wind, from: V3, t: f64) -> Vec<LooseLeaf> {
    let mut trees = film.place.things.iter().filter_map(|t| if let Kind::Tree { species, .. } = t.kind { Some(species) } else { None }).peekable();
    if trees.peek().is_none() { return vec![]; } // no tree, no leaves
    let n = if trees.all(|s| s == Species::Pine) { 22 } else { 70 }; // a pine loses only a few sprigs
    (0..n).filter_map(|i| {
        let mut r = Rng::new(i * 7 + 3 + film.seed as i64);
        let k = i as f64;
        let life = 2.2 + r.next() * 1.4;
        let phase = (t + k * 0.37).rem_euclid(life);
        if wind.strength(t - phase + 0.1) < 0.5 { return None; } // only a gust shakes one loose
        let v = 4.5 + r.next() * 4.0;
        let mut p = [from[0] + (r.next() - 0.3) * 9.0, from[1] + (r.next() - 0.35) * 5.0, from[2] + (r.next() - 0.3) * 8.0];
        p[0] += wind.dir[0] * v * phase + 0.6 * (phase * 3.0 + k).sin();
        p[1] += 0.7 * (phase * 2.3 + k * 2.0).sin() - 0.45 * phase * phase * 0.5;
        p[2] += wind.dir[2] * v * phase + 0.5 * (phase * 2.7 + k).cos();
        Some(LooseLeaf { p, spin: phase * (4.0 + r.next() * 5.0) + k, tilt: k * 1.7 + phase * 2.0, size: 0.1 + r.next() * 0.09, fade: clamp01((phase * 4.0).min((life - phase) * 3.0)), seed: i })
    }).collect()
}
