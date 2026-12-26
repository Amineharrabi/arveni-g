//! Trees: bark strokes that run along the wood, and leaves as dabs. Paint sways with the tree because every stroke hangs on a joint or a leaf.
use crate::stroke::*;
use arveni::model::Species;
use g_core::*;
use g_render::{shade::tree_tint, solid::Wood};

/// A stroke on the bark: which piece of wood, how far along it and around it
struct Bark { node: u32, u: f64, angle: f64, r: f64, seed: f64, tone: f64, kind: Kind }
#[derive(Clone, Copy, PartialEq)]
enum Kind { /** lies under the others, so no sky shows through the wood */ Core, Skin, /** a dark dash across a birch */ Dash }
pub struct Painted<'a> { wood: Wood<'a>, bark: Vec<Bark>, tint: u8, /** by shot: how many leaves to paint, and how much bigger to make them */ detail: Vec<(f64, f64)>, /** by shot: the share of leaves with a square brush */ square: Vec<f64> }

/// Leaf strokes in one picture. Forests share them.
const LEAVES: f64 = 130000.0;

pub fn plan<'a>(stage: &'a dyn Stage) -> Vec<Painted<'a>> {
    let trees = stage.trees();
    let shots = stage.film().shots.len();
    // How large a leaf is in a picture 1080 pixels high, seen from the nearest camera of each shot
    let size = |t: &Tree, shot: usize| {
        let near = stage.cams(shot).iter().map(|c| len(sub(t.crown, c.eye)) / c.s).fold(f64::MAX, f64::min);
        t.leaves.iter().map(|l| l.size).sum::<f64>() / t.leaves.len().max(1) as f64 * 1.55 * 540.0 / near.max(0.5)
    };
    let mut keep: Vec<Vec<f64>> = trees.iter().map(|t| (0..shots).map(|s| (size(t, s) / 9.0).powi(2).min(1.0)).collect()).collect();
    for s in 0..shots {
        let all: f64 = trees.iter().zip(&keep).map(|(t, k)| t.leaves.len() as f64 * k[s] * 2.4).sum();
        if all > LEAVES { for k in &mut keep { k[s] *= LEAVES / all; } }
    }
    let square = |t: &Tree| (0..shots).map(|s| 0.28 * smooth(26.0, 12.0, size(t, s))).collect();
    trees.iter().zip(keep).enumerate().map(|(nth, (t, keep))| {
        let wood = Wood::new(t);
        let mut r = Rng::new(stage.film().seed as i64 + 500 + nth as i64 * 131);
        let mut bark = Vec::new();
        for i in 1..t.pos.len() {
            let Some(p) = t.pos.get(t.parent[i] as usize) else { continue };
            let (r0, long) = (wood.width[i], len(sub(t.pos[i], *p)));
            // Needles keep the light off the wood of a pine. Bright boughs would look like a ladder.
            let shade = if t.species == Species::Pine { 0.3 * smooth(0.6, 1.5, t.pos[i][1] - t.base[1]) } else { 0.0 };
            // Roots flare, and need more paint
            let wide = (0..8).map(|k| wood.swell(i, mix3(*p, t.pos[i], 0.5), k as f64 / 8.0 * TAU)).sum::<f64>() / 8.0;
            let n = if r0 > 0.05 { (r0 * 760.0 * long * wide.powi(3)).ceil() as usize } else if r0 > 0.02 { 3 } else { 1 };
            if r0 > 0.04 { bark.push(Bark { node: i as u32, angle: 0.0, u: 0.5, r: r0, seed: r.next(), tone: -0.05 - shade, kind: Kind::Core }); }
            for _ in 0..n { bark.push(Bark { node: i as u32, angle: r.next() * TAU, u: r.next(), r: r0, seed: r.next(), tone: (r.next() - 0.5) * 0.15 - shade, kind: Kind::Skin }); }
            if t.species == Species::Birch && r0 > 0.03 {
                let old = smooth(1.3, 0.2, t.pos[i][1] - t.base[1]);
                for _ in 0..(r0 * long * mix(190.0, 420.0, old) + r.next()) as usize { bark.push(Bark { node: i as u32, angle: r.next() * TAU, u: r.next(), r: r0, seed: r.next(), tone: -0.42 - 0.3 * r.next(), kind: Kind::Dash }); }
            }
        }
        Painted { wood, bark, square: square(t), tint: tree_tint(stage, t.species), detail: keep.into_iter().map(|k| (k, k.max(1e-4).sqrt().recip())).collect() }
    }).collect()
}

pub fn lay(trees: &[Painted], stage: &dyn Stage, state: &State, sight: &Sight, pile: &mut Pile) {
    for (tree, pose) in trees.iter().zip(&state.trees) {
        bark(tree, stage, state, pose, sight, pile);
        let (keep, grow) = tree.detail.get(state.shot).copied().unwrap_or((1.0, 1.0));
        match tree.wood.tree.species {
            Species::Oak => oak(tree, stage, state, pose, sight, keep, grow, pile),
            Species::Birch => birch(tree, stage, state, pose, sight, keep, grow, pile),
            Species::Pine => pine(tree, stage, state, pose, sight, keep, grow, pile),
        }
    }
    loose(stage, state, sight, pile);
}

fn bark(tree: &Painted, stage: &dyn Stage, state: &State, pose: &TreePose, sight: &Sight, pile: &mut Pile) {
    let (w, code) = (&tree.wood, Mesh::code(Mat::Bark, tree.tint));
    let (t, frames) = (w.tree, w.frames(&pose.nodes));
    pile.lay(&tree.bark, |_, b| {
        let (i, p) = (b.node as usize, t.parent[b.node as usize] as usize);
        let (p0, p1) = (pose.nodes[p], pose.nodes[i]);
        let c = mix3(p0, p1, b.u);
        if sight.sees(c, 1.0 + b.r * 4.0).is_none() { return [None] }
        let (f0, f1) = (&frames[p], &frames[i]);
        let seg = len(sub(p1, p0));
        if b.kind == Kind::Core {
            let (axis, Some(z)) = (norm(sub(p1, p0)), sight.sees(c, seg)) else { return [None] };
            let side = norm(cross(axis, sub(state.cam.eye, c)));
            // A trunk gets more paint than it can hold, because its strokes stop at the edge anyway. Or the sky would show where it flares.
            let (n, big) = (cross(side, axis), b.r > 0.05);
            let wide = if big && axis[1] > 0.5 { 2.5 * w.swell(i, c, 0.0).max(w.swell(i, p0, 0.0)).max(w.swell(i, c, 2.5)) } else { 1.75 };
            return [Some((z + b.r, Stroke::new(c, code, axis, seg * 1.35, n, b.r * wide, b.seed).tone(b.tone).of(2 * u32::from(big))))];
        }
        let (s, k) = b.angle.sin_cos();
        let n = norm(add(mul(norm(mix3(f0.a, f1.a, b.u)), k), mul(norm(mix3(f0.b, f1.b, b.u)), s)));
        let thick = |u: f64| if w.heir[p] == b.node { mix(w.width[p], w.width[i], u) } else { w.width[i] } * w.swell(i, mix3(p0, p1, u), b.angle);
        let (axis, r) = (if w.heir[p] == b.node { norm(mix3(f0.axis, f1.axis, b.u)) } else { norm(sub(p1, p0)) }, thick(b.u));
        let at = mad(c, n, r * 0.94);
        if at[1] < stage.height(at[0], at[2]) - 0.02 { return [None]; } // roots stay underground
        let Some(z) = sight.sees(at, 0.4 + b.r) else { return [None] };
        // Along the skin of the wood, which swells and flares at the roots
        let slope = if b.r > 0.05 { (thick(b.u + 0.08) - thick(b.u - 0.08)) / (0.16 * seg.max(1e-6)) } else { 0.0 };
        let (axis, n, thick) = (norm(mad(axis, n, slope)), norm(mad(n, axis, -slope)), r);
        if b.kind == Kind::Dash {
            let long = thick * (0.5 + 0.9 * b.seed);
            return [Some((z - 0.03, Stroke::new(mad(at, n, thick * 0.04), code, norm(cross(axis, n)), long, n, 0.014 + long * 0.13, b.seed).tone(b.tone).alpha(0.92).of(1)))];
        }
        let (long, wide) = (if b.r > 0.02 { 0.3 + b.r * 1.1 } else { 0.4 }, if b.r > 0.05 { 0.03 + b.r * 0.17 } else { b.r * 2.1 });
        [Some((z, Stroke::new(at, code, axis, (long * mix(1.0, 0.55, clamp01(slope.abs()))).min(seg * 2.4 + 0.05) * (0.7 + 0.6 * b.seed), n, wide, b.seed).tone(b.tone).of(u32::from(b.r > 0.05))))]
    });
}

type Crown<'a> = (&'a Painted<'a>, &'a TreePose, &'a State, &'a Sight);
/// Leaves that are painted from this far away, with their place, depth and wind
fn leaf(c: &Crown, stage: &dyn Stage, i: usize, keep: f64) -> Option<(V3, f64, f64)> {
    if keep < 1.0 && hash(i as i64, 77) >= keep { return None; }
    let p = *c.1.leaves.get(i)?;
    let z = c.3.sees(p, 1.0)?;
    Some((p, z, stage.wind_at(p, c.2.t)))
}

#[allow(clippy::too_many_arguments)]
fn oak(tree: &Painted, stage: &dyn Stage, state: &State, pose: &TreePose, sight: &Sight, keep: f64, grow: f64, pile: &mut Pile) {
    let (code, wind, t, crown) = (Mesh::code(Mat::Leaf, tree.tint), stage.wind_dir(), state.t, (tree, pose, state, sight));
    let square = tree.square.get(state.shot).copied().unwrap_or(0.25);
    pile.lay(&tree.wood.tree.leaves, |i, l| {
        let Some((p, z, w)) = leaf(&crown, stage, i, keep) else { return [None; 3] };
        let (i, size) = (i as i64, l.size * grow);
        let a = l.seed * TAU + 0.35 * (t * 5.0 + l.seed * 40.0).sin() * w;
        let d = norm([a.cos() + wind[0] * w * 1.1, a.sin() * 0.8 - 0.25, (a * 2.3).sin() * 0.5 + wind[2] * w]);
        let inner = l.depth * 0.2;
        let (tone, flat) = ((hash(i, 3) - 0.5) * 0.26 - inner + 0.07, hash(i, 4) < square);
        let e = hash(i, 6) * TAU;
        let q = [p[0] + e.cos() * size * 1.1, p[1] + e.sin() * size * 1.1, p[2] + (hash(i, 8) - 0.5) * 0.2];
        let one = Stroke::new(p, code, d, size * if flat { 1.9 } else { 1.55 }, l.n, size * if flat { 0.5 } else { 0.74 }, l.seed).tone(tone);
        let two = Stroke::new(q, code, [d[1], d[0], d[2]], size * 1.4, l.n, size * 0.6, hash(i, 7)).tone(tone + (hash(i, 9) - 0.5) * 0.2);
        [
            (i % 4 == 0).then(|| (z + 0.9, Stroke::new(mad(p, l.n, -0.28), code, d, size * 4.4, l.n, size * 2.5, l.seed).tone(-0.07 - inner))),
            Some((z, if flat { one } else { one.with(FILBERT, hash(i, 5)) })),
            Some((z + 0.02, if hash(i, 10) < square * 1.6 { two } else { two.with(FILBERT, hash(i, 11)) })),
        ]
    });
}

/// Small leaves on thin stalks: they hang, tremble, and let the sky through
#[allow(clippy::too_many_arguments)]
fn birch(tree: &Painted, stage: &dyn Stage, state: &State, pose: &TreePose, sight: &Sight, keep: f64, grow: f64, pile: &mut Pile) {
    let (code, wind, t, crown) = (Mesh::code(Mat::Leaf, tree.tint), stage.wind_dir(), state.t, (tree, pose, state, sight));
    pile.lay(&tree.wood.tree.leaves, |i, l| {
        let Some((p, z, w)) = leaf(&crown, stage, i, keep) else { return [None; 3] };
        let (i, size) = (i as i64, l.size * grow);
        let a = (l.seed - 0.5) * 2.2 + 0.4 * (t * 6.0 + l.seed * 40.0).sin() * (0.15 + w);
        let d = norm([a.sin() + wind[0] * w * 1.5, -a.cos(), (l.seed * 17.0).sin() * 0.5 + wind[2] * w * 1.2]);
        let inner = l.depth * 0.22;
        let tone = (hash(i, 3) - 0.5) * 0.3 - inner + 0.08;
        let e = hash(i, 6) * TAU;
        let q = [p[0] + e.cos() * size * 1.3, p[1] + e.sin() * size * 1.3, p[2] + (hash(i, 8) - 0.5) * 0.15];
        [
            (i % 5 == 0).then(|| (z + 0.7, Stroke::new(mad(p, l.n, -0.2), code, d, size * 4.6, l.n, size * 1.9, l.seed).tone(-0.05 - inner).alpha(0.9))),
            Some((z, Stroke::new(p, code, d, size * 2.0, l.n, size * 1.0, l.seed).tone(tone).with(FILBERT, hash(i, 5)))),
            Some((z + 0.02, Stroke::new(q, code, norm(add(d, [0.5 * (hash(i, 12) - 0.5), 0.0, 0.0])), size * 1.7, l.n, size * 0.8, hash(i, 7)).tone(tone + (hash(i, 9) - 0.5) * 0.24).with(FILBERT, hash(i, 11)))),
        ]
    });
}

/// Needles: dark broad strokes along each bough, then flicks that point outward and hang a little
#[allow(clippy::too_many_arguments)]
fn pine(tree: &Painted, stage: &dyn Stage, state: &State, pose: &TreePose, sight: &Sight, keep: f64, grow: f64, pile: &mut Pile) {
    let (code, wind, t, crown) = (Mesh::code(Mat::Leaf, tree.tint), stage.wind_dir(), state.t, (tree, pose, state, sight));
    let wood = tree.wood.tree;
    pile.lay(&wood.leaves, |i, l| {
        let Some((p, z, w)) = leaf(&crown, stage, i, keep) else { return [None; 3] };
        let (i, size, node) = (i as i64, l.size * grow, l.node as usize);
        // Which way the twig grows
        let from = wood.parent[node] as usize;
        let twig = if from < pose.nodes.len() { norm(sub(pose.nodes[node], pose.nodes[from])) } else { [0.0, 1.0, 0.0] };
        let tremble = 0.12 * (t * 5.0 + l.seed * 40.0).sin() * w;
        let fan = |k: i64, wide: f64| norm(add(add(mul(twig, 0.9), [(hash(i, k) - 0.5) * wide + wind[0] * w * 0.5, -0.24 + tremble + (hash(i, k + 1) - 0.5) * wide * 0.6, (hash(i, k + 2) - 0.5) * wide + wind[2] * w * 0.5]), mul(l.n, 0.12)));
        let inner = l.depth * 0.2;
        let tone = (hash(i, 3) - 0.5) * 0.24 - inner + 0.06;
        let (d, e) = (fan(20, 0.9), fan(30, 1.3));
        [
            (i % 3 == 0).then(|| (z + 0.4, Stroke::new(mad(p, l.n, -0.1), code, fan(40, 0.3), size * 3.6, l.n, size * 1.35, l.seed).tone(-0.1 - inner))),
            Some((z, Stroke::new(mad(p, d, size * 0.5), code, d, size * 2.5, l.n, size * 0.5, l.seed).tone(tone).with(RIGGER, hash(i, 5)))),
            Some((z + 0.02, Stroke::new(mad(p, e, size * 0.4), code, e, size * 2.0, l.n, size * 0.42, hash(i, 7)).tone(tone + (hash(i, 9) - 0.5) * 0.2).with(RIGGER, hash(i, 11)))),
        ]
    });
}

/// Leaves in the air, turning
fn loose(stage: &dyn Stage, state: &State, sight: &Sight, pile: &mut Pile) {
    let code = Mesh::code(Mat::Leaf, stage.trees().first().map_or(0, |t| tree_tint(stage, t.species)));
    for f in &state.loose {
        let Some(z) = sight.sees(f.p, f.size * 2.0).filter(|z| *z > 1.2) else { continue };
        let (s, c) = f.tilt.sin_cos();
        let stroke = Stroke::new(f.p, code, norm([f.spin.cos(), f.spin.sin(), 0.3]), f.size * 1.7 * f.fade, norm([s, 0.6, c]), f.size * (0.2 + 0.75 * s.abs()) * f.fade, hash(f.seed, 9));
        pile.put(z, stroke.tone((hash(f.seed, 4) - 0.3) * 0.4).with(FILBERT, hash(f.seed, 12)));
    }
}
