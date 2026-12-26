//! Trees: black wood, and a crown of dyed hide with hundreds of leaves cut out of it.
use crate::{cut::*, place::Scene};
use arveni::model::Species;
use g_core::*;
use g_draw::{View, P};
use std::f64::consts::PI;

/// Which leaves are holes. Chosen where the shot begins, a clear step apart, so that hide is left between them.
pub struct Foliage { holes: Vec<u32>, /** pixels at 1080 lines, half as long as a leaf */ size: f64, /** branches from their fork to their tip */ limbs: Vec<Vec<usize>> }
impl Foliage {
    pub fn new(tree: &Tree, open: &View) -> Foliage {
        let k = open.k;
        let unit = open.unit(open.px(tree.base)[2].max(1.0));
        let size = clamp(crate::tree::long(tree) * unit / k, 6.5, 18.0);
        let gap = 2.1 * size * k;
        let mut order: Vec<u32> = (0..tree.leaves.len() as u32).filter(|i| tree.leaves[*i as usize].depth < 0.5).collect();
        order.sort_by(|a, b| tree.leaves[*a as usize].seed.total_cmp(&tree.leaves[*b as usize].seed));
        let mut taken: std::collections::HashMap<(i64, i64), Vec<P>> = Default::default();
        let mut holes = Vec::new();
        for i in order {
            let p = open.at(tree.leaves[i as usize].p);
            if !p[0].is_finite() || p[0].abs() > 1e5 || p[1].abs() > 1e5 { continue; }
            let c = ((p[0] / gap).floor() as i64, (p[1] / gap).floor() as i64);
            if (-1..=1).any(|x| (-1..=1).any(|y| taken.get(&(c.0 + x, c.1 + y)).is_some_and(|l| l.iter().any(|q| dist(*q, p) < gap)))) { continue; }
            taken.entry(c).or_default().push(p);
            holes.push(i);
            if holes.len() == 900 { break; }
        }
        Foliage { holes, size, limbs: limbs(tree) }
    }
}
/// Every branch as one piece: it goes on through the child that carries most. The first point lies in the wood it grows out of.
fn limbs(t: &Tree) -> Vec<Vec<usize>> {
    let n = t.pos.len();
    let parent = |i: usize| t.parent.get(i).map(|p| *p as usize).filter(|p| *p < n && *p != i);
    let mut heir = vec![None; n];
    for i in 0..n { if let Some(p) = parent(i) { if heir[p].is_none_or(|h: usize| t.load[i] > t.load[h]) { heir[p] = Some(i); } } }
    (0..n).filter(|i| parent(*i).is_none_or(|p| heir[p] != Some(*i))).map(|i| { let mut l: Vec<usize> = parent(i).into_iter().chain([i]).collect(); while let Some(h) = heir[l[l.len() - 1]].filter(|_| l.len() <= n) { l.push(h); } l }).filter(|l| l.len() > 1).collect()
}
/// Half the length of a leaf in meters. Those of real trees would be dust on a cloth.
fn long(t: &Tree) -> f64 { match t.species { Species::Oak => 0.13, Species::Birch => 0.09, Species::Pine => 0.17 } }

impl Scene<'_> {
    pub fn tree(&self, cuts: &mut Cuts, which: usize, crown: &Foliage) {
        let (tree, Some(pose)) = (&self.stage.trees()[which], self.state.trees.get(which)) else { return };
        let (v, l, k) = (&self.view, self.light, self.view.k);
        let foot = v.px(tree.base);
        if foot[2] < 0.8 || !foot[0].is_finite() || pose.nodes.len() != tree.pos.len() || pose.leaves.len() != tree.leaves.len() { return; }
        let pale = 0.85 * fog(self.stage.film().place.fog, self.state.clear, foot[2]);
        let up = |c: V3| mix3(c, [1.0; 3], pale);
        let (hide, green) = (Gel::plain(up(l.hide)), Gel::plain(up(mix3(l.hide, mul(l.gel(l.dyes[1], 0.85), 0.5), 0.6))));
        let (fat, bend): (f64, f64) = match tree.species { Species::Oak => (0.34, 0.1), Species::Birch => (0.44, 0.05), Species::Pine => (0.1, 0.0) };
        let size = |z: f64| long(tree) * v.unit(z);
        for (j, b) in pose.lobes.iter().enumerate() {
            let q = v.px(b.c);
            if q[2] < 0.8 || !q[0].is_finite() { continue; }
            let (r, leaf, id) = (0.5 * b.r * v.unit(q[2]), 1.5 * size(q[2]).max(2.0 * k), j as i64 * 64);
            cuts.oval(Way::Instead, &green, [q[0], q[1]], r, 0.95 * r, 0.0);
            // Its border is cut in leaves, or it would be a disc
            let n = clamp(TAU * r / (0.55 * leaf), 7.0, 40.0) as i64;
            for i in 0..n {
                let a = (i as f64 + 0.7 * hash(id + i, 61)) / n as f64 * TAU;
                cuts.leaf(Way::Instead, &green, [q[0] + 0.82 * r * a.cos(), q[1] + 0.78 * r * a.sin()], a + 1.1 * (hash(id + i, 62) - 0.5), 0.2 * r + leaf * mix(0.7, 1.5, hash(id + i, 63)), fat.max(0.16) * leaf, bend, false);
            }
        }
        // Which way a leaf points: out of its mass, and a little anyhow
        let lies = |i: usize| -> Option<(P, f64, f64)> {
            let (leaf, p) = (&tree.leaves[i], pose.leaves[i]);
            let q = v.px(p);
            if !(q[2] > 0.8 && q[0] > -90.0 * k && q[1] > -90.0 * k && q[0] < v.w + 90.0 * k && q[1] < v.h + 90.0 * k) { return None; }
            let c = pose.lobes.get(leaf.lobe as usize).map_or(p, |b| b.c);
            let d = minus([q[0], q[1]], v.at(c));
            let out = if tree.species == Species::Pine { d[1].atan2(d[0]) * 0.5 + 0.35 } else { d[1].atan2(d[0]) };
            Some(([q[0], q[1]], q[2], if d[0].is_finite() { out + (leaf.seed - 0.5) * 2.2 } else { leaf.seed * TAU }))
        };
        for i in 0..tree.leaves.len() {
            if tree.leaves[i].depth > 0.45 { continue; }
            let Some((p, z, a)) = lies(i) else { continue };
            let s = size(z).max(2.0 * k);
            let (sn, cs) = a.sin_cos();
            cuts.leaf(Way::Instead, &green, [p[0] - cs * s, p[1] - sn * s], a, 2.0 * s, fat * s * 1.15, bend, false);
        }
        self.wood(cuts, tree, pose, crown, &hide);
        let unit = v.unit(foot[2]) / self.plan.strips.open.unit(self.plan.strips.open.px(tree.base)[2].max(1.0));
        for i in &crown.holes {
            let i = *i as usize;
            let Some((p, z, a)) = lies(i) else { continue };
            let q = pose.leaves[i];
            let s = crown.size * k * unit * smooth(0.15, 0.4, dot(tree.leaves[i].n, norm(sub(v.cam.eye, q))).abs()) * mix(0.75, 1.15, hash(i as i64, 5));
            let (sn, cs) = a.sin_cos();
            if s < 1.4 * k || z < 0.8 { continue; }
            let h = hash(i as i64, 17);
            let gel = Gel::plain(if h < 0.62 { l.gel(l.dyes[1], 0.42) } else if h < 0.86 { l.gel(l.dyes[2], 0.5) } else { [1.0; 3] });
            let from = [p[0] - cs * s, p[1] - sn * s];
            cuts.leaf(Way::Instead, &gel, from, a, 2.0 * s, fat * s, bend, false);
            if s > 6.0 * k && fat > 0.2 {
                let on = |u: f64| { let w = bend * 2.0 * s * u * u; [from[0] + 2.0 * s * u * cs - w * sn, from[1] + 2.0 * s * u * sn + w * cs] };
                cuts.band(Way::Instead, &hide, &[on(0.0), on(0.35), on(0.7), on(0.97)], &[0.8 * k, 0.75 * k, 0.6 * k, 0.3 * k], false);
            }
        }
    }

    fn wood(&self, cuts: &mut Cuts, tree: &Tree, pose: &TreePose, crown: &Foliage, hide: &Gel) {
        let (v, k) = (&self.view, self.view.k);
        let ground = tree.base[1] - 0.02;
        for (which, limb) in crown.limbs.iter().enumerate() {
            let mut line: Vec<(P, f64)> = Vec::new();
            for (i, n) in limb.iter().enumerate() {
                let mut p = pose.nodes[*n];
                // The trunk stands on the ground and not in it
                if p[1] < ground { let Some(next) = limb.get(i + 1).map(|m| pose.nodes[*m]).filter(|q| q[1] > ground) else { continue }; p = mix3(p, next, (ground - p[1]) / (next[1] - p[1])); }
                let up = p[1] - tree.base[1];
                let mut r = tree.radius[*n];
                if i == 0 && which > 0 { r = r.min(1.3 * tree.radius[limb[1]]); }
                if tree.reach[*n] < tree.trunk_h { r *= 1.0 + 0.75 * (-up.max(0.0) / (0.9 * tree.trunk_r)).exp(); }
                let q = v.px(p);
                if q[0].is_finite() { line.push(([q[0], q[1]], (r * v.unit(q[2])).max(0.5 * k))); }
            }
            if line.len() > 1 { let (l, w): (Vec<P>, Vec<f64>) = line.into_iter().unzip(); cuts.strap(Way::Instead, hide, &l, &w, false, [which > 0, true]); }
        }
        // Its roots run into the ground like the fingers of a glove, and hide where it was cut off
        let q = v.px(tree.base);
        let (at, r) = ([q[0], q[1]], tree.trunk_r * v.unit(q[2]));
        for i in 0..7 {
            let o = (i as f64 + 0.6 * hash(i, 71) + 0.2) / 7.0 * 2.0 - 1.0;
            let (x, long) = (at[0] + 0.95 * o * r, r * (0.6 + 0.9 * o.abs() + 0.5 * hash(i, 72)));
            cuts.leaf(Way::Instead, hide, [x - 0.4 * o * long, at[1] - 0.35 * long], mix(PI / 2.0, if o < 0.0 { PI - 0.15 } else { 0.15 }, 0.86 * o.abs().sqrt()), 1.25 * long, 0.3 * r, if o < 0.0 { -0.12 } else { 0.12 }, false);
        }
        // Slits in the bark of the trunk
        let u = v.unit(v.px(tree.base)[2]);
        if tree.trunk_r * u < 9.0 * k { return; }
        let trunk: Vec<usize> = crown.limbs.first().map_or(Vec::new(), |l| l.iter().copied().filter(|n| tree.reach[*n] < 1.6 * tree.trunk_h).collect());
        let slit = Gel::plain(mix3(self.light.gel(self.light.dyes[2], 0.5), [1.0; 3], 0.2));
        for (j, w) in trunk.windows(2).enumerate() {
            let (a, b) = (v.px(pose.nodes[w[0]]), v.px(pose.nodes[w[1]]));
            if !a[0].is_finite() || !b[0].is_finite() || pose.nodes[w[1]][1] < tree.base[1] + 0.1 { continue; }
            let (p, q) = ([a[0], a[1]], [b[0], b[1]]);
            let (d, l, r) = (unit(minus(q, p)), dist(p, q), tree.radius[w[1]] * v.unit(b[2]));
            let turn = d[1].atan2(d[0]);
            let n = (l / (0.9 * r)).ceil().clamp(1.0, 5.0) as i64;
            for i in 0..n {
                let id = j as i64 * 8 + i;
                let o = (hash(id, 41) - 0.5) * 1.15 * r;
                let c = along(p, q, (i as f64 + 0.5) / n as f64);
                let c = [c[0] - d[1] * o, c[1] + d[0] * o];
                if tree.species == Species::Birch { cuts.leaf(Way::Instead, &slit, [c[0] + d[1] * 0.3 * r, c[1] - d[0] * 0.3 * r], turn + PI / 2.0, 0.6 * r, 0.07 * r, 0.0, false); }
                else { cuts.leaf(Way::Instead, &slit, [c[0] - d[0] * 0.5 * r, c[1] - d[1] * 0.5 * r], turn + 0.12 * (hash(id, 42) - 0.5), 1.1 * r, (0.055 * r).max(0.8 * k), 0.12 * (hash(id, 43) - 0.5), false); }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn a_crown_has_at_most_900_holes_and_all_of_them_a_step_apart() {
    use g_core::Stage;
    for (kind, camera) in [("oak", "close"), ("birch", "wide"), ("pine", "medium")] {
        let film = arveni::read(&format!("film \"T\" {{ seed: 5 }}\nplace p {{\n t: tree(kind: {kind}, age: 200) on crest\n}}\nshot a for 2s {{\n camera: {camera} on t\n}}\n")).expect("a film");
        let world = g_world::build(film, crate::LOOK.motion);
        let view = View::new(world.at(0.0).cam, 1920.0, 1080.0);
        let (tree, crown) = (&world.trees()[0], Foliage::new(&world.trees()[0], &view));
        assert!((40..=900).contains(&crown.holes.len()), "{kind}: {} holes", crown.holes.len());
        let at: Vec<P> = crown.holes.iter().map(|i| view.at(tree.leaves[*i as usize].p)).collect();
        for (i, a) in at.iter().enumerate() { for b in &at[i + 1..] { assert!(dist(*a, *b) > 2.0 * crown.size, "{kind}: hide between two holes would tear"); } }
    }
}
