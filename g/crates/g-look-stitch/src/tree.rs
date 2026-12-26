//! Trees: wood in split stitch, which runs along it, and leaves that are two halves of satin each. A few hundred leaves stand for many thousands.
use crate::{body, sew::*, thread::*, yarn::Yarn};
use arveni::model::Species;
use g_core::*;
use g_draw::{Facts, Ruler, View, Who, P};

/// What was chosen for one tree when the shot began
pub struct Grown { rulers: Vec<Ruler>, leaves: Vec<u32> }
/// Branches that get threads, the heaviest first
pub const LIMBS: usize = 60;
pub const LEAVES: std::ops::RangeInclusive<usize> = 300..=700;

impl Grown {
    pub fn all(facts: &Facts, first: &State) -> Vec<Grown> {
        let stage = facts.stage;
        let view = View::new(first.cam, facts.view.w, facts.view.h);
        stage.trees().iter().enumerate().zip(&first.trees).map(|((i, tree), pose)| {
            let near = view.unit(view.cam.depth(tree.crown).max(1.0)) * tree.spread.max(1.0) / view.h;
            let most = mix(*LEAVES.start() as f64, *LEAVES.end() as f64, smooth(0.1, 0.9, near)) as usize;
            Grown { rulers: facts.limbs(first, i, LIMBS).iter().map(Ruler::of).collect(), leaves: spread(tree, pose, &view, most) }
        }).collect()
    }
}

/// Leaves that lie apart from each other on the picture, and those in front before those behind
fn spread(tree: &Tree, pose: &TreePose, view: &View, most: usize) -> Vec<u32> {
    let n = pose.leaves.len().min(tree.leaves.len());
    let at: Vec<V3> = pose.leaves[..n].iter().map(|p| view.px(*p)).collect();
    // Beyond the picture there may be as many as in it, but no more
    let on = |p: &V3| p[0].is_finite() && p[0] > -0.4 * view.w && p[0] < 1.4 * view.w && p[1] > -0.5 * view.h && p[1] < 1.4 * view.h;
    let mut order: Vec<u32> = (0..n as u32).filter(|i| on(&at[*i as usize])).collect();
    // A leaf counts for its place, not for its number
    let rank = |i: u32| hash((tree.leaves[i as usize].seed * 1e6) as i64, i as i64) + 0.8 * tree.leaves[i as usize].depth;
    order.sort_by(|a, b| rank(*a).total_cmp(&rank(*b)));
    if order.len() <= most { return order; }
    let area = { let mut cells = std::collections::HashSet::new(); let c = view.h / 60.0; for i in &order { let p = at[*i as usize]; cells.insert(((p[0] / c) as i64, (p[1] / c) as i64)); } cells.len() as f64 * c * c };
    let mut gap = (area / most as f64).sqrt() * 1.05;
    let mut out: Vec<u32> = Vec::new();
    // Closer and closer, until there are enough of them
    for _ in 0..7 {
        let mut grid: std::collections::HashMap<(i64, i64), Vec<u32>> = Default::default();
        let cell = |p: V3| ((p[0] / gap).floor() as i64, (p[1] / gap).floor() as i64);
        for i in &out { grid.entry(cell(at[*i as usize])).or_default().push(*i); }
        for i in &order {
            if out.len() >= most { return out; }
            let p = at[*i as usize];
            let (x, y) = cell(p);
            let free = (-1..=1).all(|dx| (-1..=1).all(|dy| grid.get(&(x + dx, y + dy)).is_none_or(|g| g.iter().all(|j| { let q = at[*j as usize]; (p[0] - q[0]).hypot(p[1] - q[1]) > gap }))));
            if free { out.push(*i); grid.entry((x, y)).or_default().push(*i); }
        }
        gap *= 0.8;
    }
    out
}

/// A leaf from `a` to its tip `b`: two halves of slanted satin with a rib between them. Where there is no room for that it is a single loop.
pub fn leaf(hand: &Hand, a: P, b: P, wide: f64, inks: [V3; 2], seed: i64, out: &mut Vec<Stitch>) {
    let (k, l) = (hand.k, far(a, b));
    let w = [(b[0] - a[0]) / l.max(1e-6), (b[1] - a[1]) / l.max(1e-6)];
    if l < 3.0 * k { return; }
    if l < 15.0 * k {
        for (s, ink) in [(-1.0, inks[0]), (1.0, inks[1])] { out.push(hand.alive(Stitch { bow: s * 0.16 * l, ..Stitch::new(a, b, clamp(0.26 * l, 1.8 * k, THIN * k), ink) }, seed * 2 + s as i64)); }
        return;
    }
    let n = (l / (3.5 * k)).round().max(3.0);
    for i in 0..n as i64 { for (side, ink) in [(-1.0, inks[0]), (1.0, inks[1])] {
        let t = (i as f64 + 0.55) / n;
        let half = 0.5 * wide * (std::f64::consts::PI * t.powf(0.8)).sin().max(0.12);
        // From the rib outward and toward the tip
        let (from, tip) = (along(a, b, (t - 0.16).max(0.0)), along(a, b, (t + 0.12).min(1.0)));
        let to = [tip[0] - w[1] * side * half, tip[1] + w[0] * side * half];
        out.push(hand.alive(Stitch { bow: side * 0.05 * half, arch: 0.5, ..Stitch::new(from, to, (1.32 * l / n).min(USUAL * k), ink) }, seed * 64 + i * 2 + (side > 0.0) as i64));
    } }
}

/// `limbs` is what [`Facts::limbs`] says about this tree now
pub fn sew(hand: &Hand, stage: &dyn Stage, state: &State, i: usize, grown: &Grown, limbs: Vec<Patch>, yarn: &Yarn) -> Vec<Stitch> {
    let (Some(tree), Some(pose)) = (stage.trees().get(i), state.trees.get(i)) else { return vec![] };
    let k = hand.k;
    let who = Who::Tree(i).code(0);
    let tint = g_render::shade::tree_tint(stage, tree.species);
    let (bark, green) = (yarn.of(Mat::Bark, tint), yarn.of(Mat::Leaf, tint));
    let mut out = Vec::new();
    let mut limbs: Vec<(usize, Patch)> = limbs.into_iter().enumerate().collect();
    // Thin wood first: thicker wood lies over where it begins
    limbs.reverse();
    for (n, p) in &limbs {
        let Some((line, rad)) = &p.spine else { continue };
        let mid = line.len() / 3;
        let thick = 2.0 * rad[mid] * hand.view.unit(hand.view.cam.depth(line[mid]));
        if thick > 11.0 * k {
            let Some(ruler) = grown.rulers.get(*n) else { continue };
            out.extend(body::crown(hand, p, ruler, who, bark, Make::Floss, who as i64 + *n as i64 * 104729));
            continue;
        }
        if thick < 1.2 * k { continue; }
        for run in hand.view.line(line) {
            let path = Path::new(run);
            let ink = bark[if tree.species == Species::Birch { 1 } else { 0 }];
            stem(&path, 9.0 * k, 0.12 * thick, ink, who as i64 + *n as i64 * 131, |s| clamp(thick * mix(1.0, 0.45, s / path.long().max(1.0)), 1.6 * k, THICK * k), |s, id| {
                let open = |p: P, _: f64| hand.seen.at(p).is_none_or(|s| s.who == who || s.who >> 28 < 5);
                if let Some(s) = hand.clip(s, open) { out.push(hand.alive(s, id)); }
            });
        }
    }
    let mut leaves: Vec<(f64, u32)> = grown.leaves.iter().map(|l| (hand.view.cam.depth(pose.leaves[*l as usize]), *l)).filter(|l| l.0 > 0.4).collect();
    leaves.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let needles = tree.species == Species::Pine;
    // Enough of them to cover about two thirds of the crown
    let area: f64 = 0.55 * pose.lobes.iter().map(|l| TAU / 2.0 * l.r * l.r).sum::<f64>();
    let long = clamp((area / grown.leaves.len().max(1) as f64).sqrt() * if needles { 2.0 } else { 1.28 }, 0.05, 0.6);
    for (z, l) in leaves {
        let (leaf_, c) = (&tree.leaves[l as usize], pose.leaves[l as usize]);
        let seed = who as i64 ^ (l as i64) << 5;
        let lobe = pose.lobes.get(leaf_.lobe as usize);
        let away = lobe.map_or([0.0, 1.0, 0.0], |b| norm(sub(c, b.c)));
        let a = hand.view.at(c);
        let size = long * hand.view.unit(z) * mix(0.8, 1.2, leaf_.seed);
        if !a[0].is_finite() || a[0] < -size || a[1] < -size || a[0] > hand.view.w + size || a[1] > hand.view.h + size { continue; }
        // They point away from the middle of their branch, and hang a little
        let flat = [dot(away, hand.view.cam.r), -dot(away, hand.view.cam.u) + 0.25];
        let way = flat[1].atan2(flat[0]) + (hash(seed, 1) - 0.5) * 1.5;
        let size = size.min(LONG * k * 0.95);
        let (half, w) = (0.5 * size, [way.cos(), way.sin()]);
        let (from, to) = ([a[0] - w[0] * half, a[1] - w[1] * half], [a[0] + w[0] * half, a[1] + w[1] * half]);
        let open = |p: P| hand.seen.at(p).is_none_or(|s| s.far > z - 0.4 || s.who >> 28 == 3);
        if !open(a) || !open(from) || !open(to) { continue; }
        let light = hand.tone(norm(mad(away, hand.view.cam.f, -0.35)), false, seed);
        if needles {
            // A fan of straight stitches from one hole
            for q in 0..7 { let t = way + (q as f64 - 3.0) * 0.24; let l = size * mix(0.75, 1.0, hash(seed, 60 + q)); out.push(hand.alive(Stitch::new(from, [from[0] + t.cos() * l, from[1] + t.sin() * l], THIN * k, green[if q % 2 == 0 { light.min(1) } else { 0 }]), seed * 8 + q)); }
        } else {
            let inks = match light { 0 => [green[0], green[0]], 1 => [green[1], green[0]], _ => [green[2], green[1]] };
            // The brighter half is the one that faces the lamp
            let inks = if w[0] * 0.8 + w[1] * -0.6 > 0.0 { inks } else { [inks[1], inks[0]] };
            leaf(hand, from, to, 0.5 * size, inks, seed, &mut out);
        }
    }
    out
}

/// Leaves in the air
pub fn loose(hand: &Hand, state: &State, yarn: &Yarn, pile: &mut crate::land::Pile) {
    for l in &state.loose {
        let a = hand.view.px(l.p);
        let size = clamp(2.2 * l.size * hand.view.unit(a[2]), 8.0 * hand.k, 26.0 * hand.k) * smooth(0.0, 0.5, l.fade);
        if !a[0].is_finite() || size < 4.0 * hand.k || hand.seen.at([a[0], a[1]]).is_some_and(|s| s.far < a[2] - 0.05) { continue; }
        let mut one = Vec::new();
        let w = [0.5 * size * l.spin.cos(), 0.5 * size * l.spin.sin()];
        leaf(hand, [a[0] - w[0], a[1] - w[1]], [a[0] + w[0], a[1] + w[1]], 0.5 * size * (0.35 + 0.65 * l.tilt.cos().abs()), [yarn.leaf[1], yarn.leaf[0]], 8_000_000 + l.seed * 64, &mut one);
        pile.extend(one.into_iter().map(|s| (a[2], s)));
    }
}
