//! Trees: a stroke or two for the trunk, the heaviest branches, and for each mass of leaves a handful of dabs that are always the same ones.
use crate::hand::*;
use arveni::model::Species;
use g_core::*;
use g_draw::*;

/// Dabs for each mass of leaves
const DABS: usize = 14;
/// Which leaves are painted, for each tree: mass, rank in it, and number of the leaf. Dark ones have a low rank.
pub struct Leaves(Vec<Vec<(usize, usize, usize)>>);
impl Leaves {
    pub fn new(stage: &dyn Stage) -> Leaves {
        Leaves(stage.trees().iter().map(|t| {
            let mut out = Vec::new();
            for (n, l) in t.lobes.iter().enumerate() {
                let mut own: Vec<usize> = (0..t.leaves.len()).filter(|i| t.leaves[*i].lobe as usize == n).collect();
                own.sort_by(|a, b| (t.leaves[*a].seed, *a).partial_cmp(&(t.leaves[*b].seed, *b)).unwrap_or(std::cmp::Ordering::Equal));
                // Spread out, so that a few of them show the whole mass
                let mut got: Vec<usize> = Vec::new();
                for gap in [0.55, 0.3, 0.0] { for i in &own {
                    if got.len() == DABS { break; }
                    if !got.contains(i) && got.iter().all(|g| len(sub(t.leaves[*g].p, t.leaves[*i].p)) > gap * l.r) { got.push(*i); }
                } }
                out.extend(got.into_iter().enumerate().map(|(rank, i)| (n, rank, i)));
            }
            out
        }).collect())
    }
}

pub struct Trees<'a> { pub stage: &'a dyn Stage, pub state: &'a State, pub leaves: &'a Leaves }
impl Trees<'_> {
    pub fn paint(&self, hand: &mut Hand, facts: &Facts) {
        for (i, (t, pose)) in self.stage.trees().iter().zip(&self.state.trees).enumerate() {
            self.wood(hand, i, t, &facts.limbs(self.state, i, 25));
            self.crown(hand, i, t, pose);
        }
    }
    /// Twigs first and the trunk last, so that the thicker wood hides where the thinner one begins
    fn wood(&self, hand: &mut Hand, i: usize, t: &Tree, limbs: &[Patch]) {
        let (k, who) = (hand.k, Who::Tree(i).code(0));
        let depth = hand.view.cam.depth(t.base).max(NEAR);
        for (n, p) in limbs.iter().enumerate() {
            let Some((line, rad)) = &p.spine else { continue };
            // Only what is above the ground
            let from = line.iter().position(|q| q[1] > self.stage.height(q[0], q[2]) - 0.05).unwrap_or(0).saturating_sub(1);
            let thick = rad[from..].iter().copied().fold(1e-3, f64::max);
            let dots: Vec<(Dot, f64)> = hand.along(&line[from..], &rad[from..]).into_iter().map(|(d, v)| (Dot { place: [0.0, d.place[1] / thick], ..d }, v)).collect();
            if dots.len() < 2 { continue; }
            let z = depth + 0.02 + 0.03 * n as f64;
            let ink = hand.thin(depth);
            let way = Way { who, seed: hash(n as i64, i as i64 + 60), gap: 5.0, ..Way::default() };
            let trunk = n == 0;
            // Beside the middle line, by so many half widths. `j` counts dots.
            let edge = |side: f64, j: f64| -> P {
                let at = |j: usize| dots[j.min(dots.len() - 1)].0;
                let (a, b, f) = (at(j as usize), at(j as usize + 1), j.fract());
                let (l, r) = (at((j as usize).saturating_sub(2)).at, at(j as usize + 2).at);
                let (x, y) = (r[0] - l[0], r[1] - l[1]);
                let (long, wide) = (x.hypot(y).max(1e-6), mix(a.wide, b.wide, f) * side);
                [mix(a.at[0], b.at[0], f) - y / long * wide, mix(a.at[1], b.at[1], f) + x / long * wide]
            };
            let whole: Vec<P> = (0..dots.len()).map(|j| edge(1.0, j as f64)).chain((0..dots.len()).rev().map(|j| edge(-1.0, j as f64))).collect();
            let half = dots[dots.len() / 5].0.wide / k;
            if half > 3.0 {
                // A little air around it, so that it stands in front of what was painted before
                let air = dots.iter().map(|(d, _)| Dot { wide: 2.0 * d.wide + (0.5 * half).min(5.0) * 2.0 * k, ..*d }).collect();
                hand.line(z + 0.012, air, false, Way { tool: Tool::Wipe, ..way });
            }
            if t.species == Species::Birch && thick > 0.4 * t.trunk_r {
                self.paper_bark(hand, (n, i), way, z, ink, &dots, &edge, whole);
                continue;
            }
            let stroke = |side: f64, wide: f64, load: [f64; 2]| -> Vec<Dot> { dots.iter().enumerate().map(|(j, (d, v))| {
                let knot = 1.0 + 0.16 * noise(d.place[1] * 0.4 + n as f64 * 5.0, side, 4.0);
                Dot { at: edge(side, j as f64), wide: (2.0 * d.wide * wide * knot).max(1.4 * k), load: mix(load[0], load[1], *v), ..*d }
            }).collect() };
            let tone = match t.species { Species::Oak => 0.62, Species::Pine => 0.72, Species::Birch => 0.8 };
            if !trunk { hand.line(z, stroke(0.0, 0.97, [0.72, 0.42]), false, Way { tool: Tool::Limb, ink: tone * ink, side: 0.5, ..way }); continue; }
            // Water first, then a wide dry brush down the dark side, and at last lines for the bark. At the root it all runs out into the paper.
            let dark = -dot(self.stage.sky().key, hand.view.cam.r).signum() * if edge(1.0, 1.0)[0] > edge(-1.0, 1.0)[0] { 1.0 } else { -1.0 };
            let root = |line: Vec<Dot>, long: f64| -> Vec<Dot> { let low = line.first().map_or(0.0, |d| d.place[1]); line.into_iter().map(|d| Dot { load: d.load * smooth(0.0, long / thick, d.place[1] - low), ..d }).collect() };
            hand.line(z + 0.01, root(stroke(0.0, 0.94, [0.95, 0.8]), 0.6), false, Way { tool: Tool::Limb, ink: 0.3 * tone * ink, seed: way.seed + 0.3, ..way });
            hand.line(z + 0.005, root(stroke(0.38 * dark, 0.62, [0.6, 0.52]), 0.45), false, Way { tool: Tool::Bark, ink: tone * ink, side: dark, ..way });
            // Long cracks for wood that grows in strands, short bows one above the other for wood that grows in scales
            let clear = smooth(5.0, 14.0, half);
            let all = dots[dots.len() - 1].0.place[1].max(1e-6);
            let (gap, long, bow) = if t.species == Species::Pine { (0.16, 0.55, 0.3) } else { (0.5, 2.4, 0.1) };
            let count = ((all / gap) as i64).min(160);
            let last = (dots.len() - 1) as f64;
            for b in 0..count {
                let r = |n: i64| hash(b * 7 + n, i as i64 + 31);
                let at = (b as f64 + r(0)) / count as f64;
                let (mid, reach) = (dark * mix(-0.95, 0.95, r(1).powf(0.7)), long * (0.5 + r(2)) / all);
                let l: Vec<Dot> = (0..=8).map(|q| {
                    let v = q as f64 / 8.0;
                    let (j, side) = if t.species == Species::Pine { (at + 0.4 * reach * (1.0 - 4.0 * (v - 0.5) * (v - 0.5)), mid + bow * 2.0 * (v - 0.5)) } else { (at + reach * v, mid + bow * noise(v * 2.0, r(3) * 40.0, 2.0)) };
                    let d = dots[(clamp01(j) * last) as usize].0;
                    Dot { at: edge(side.clamp(-0.96, 0.96), clamp01(j) * last), load: mix(0.95, 0.35, v), wide: (0.15 * d.wide * (0.5 + r(4))).clamp(1.2 * k, 7.0 * k) * (v * std::f64::consts::PI).sin().max(0.0).powf(0.6) * clear * smooth(0.0, 0.05, j), place: [v, at * 9.0], ..d }
                }).collect();
                hand.line(z, l, false, Way { ink: mix(0.55, 0.95, r(5)) * ink, seed: r(6), ..way });
            }
        }
    }
    /// White bark is paper between two lines, with a few dark marks on it
    #[allow(clippy::too_many_arguments)]
    fn paper_bark(&self, hand: &mut Hand, (n, i): (usize, usize), way: Way, z: f64, ink: f64, dots: &[(Dot, f64)], edge: &dyn Fn(f64, f64) -> P, whole: Vec<P>) {
        let k = hand.k;
        hand.area(z + 0.01, vec![whole], dots[0].0.z, Way { tool: Tool::Blank, ..way });
        let low = |v: f64| if n == 0 { smooth(0.0, 0.05, v) } else { 1.0 };
        for side in [-1.0, 1.0] {
            let l: Vec<Dot> = dots.iter().enumerate().map(|(j, (d, v))| Dot { at: edge(side, j as f64), wide: (0.16 * d.wide).clamp(1.3 * k, 6.0 * k) * (0.7 + 0.9 * noise(d.place[1] * 0.3, side * 3.0, i as f64)) * if side > 0.0 { 1.3 } else { 0.8 } * (1.0 - 0.5 * v) * low(*v), load: 0.7, ..*d }).collect();
            hand.line(z, l, false, Way { ink: 0.85 * ink, ..way });
        }
        for b in 0..if n == 0 { 15 } else { 7 } {
            let r = |m: i64| hash(b * 5 + m, i as i64 + 11 + n as i64 * 3);
            let j = (b as f64 + r(0)) / 15.0 * (dots.len() - 1) as f64;
            let d = dots[j as usize].0;
            let (from, long) = (if r(1) < 0.5 { 1.0 } else { -1.0 }, 0.5 + 0.9 * r(2));
            let l: Vec<Dot> = (0..=6).map(|q| { let v = q as f64 / 6.0; let p = edge(from * (1.0 - v * long), j); Dot { load: mix(0.95, 0.4, v), place: [v, b as f64], ..Dot { at: [p[0], p[1] - 0.1 * d.wide * (v * std::f64::consts::PI).sin()], wide: (0.3 * d.wide * (0.5 + r(3))).clamp(1.2 * k, 9.0 * k) * (1.0 - 0.8 * v), ..d } } }).collect();
            hand.line(z - 0.005, l, false, Way { ink: 0.9 * ink, seed: r(4), ..way });
        }
    }
    fn crown(&self, hand: &mut Hand, i: usize, t: &Tree, pose: &TreePose) {
        let k = hand.k;
        for (lobe, rank, leaf) in self.leaves.0.get(i).into_iter().flatten() {
            let (Some(l), Some(p), Some(own)) = (pose.lobes.get(*lobe), pose.leaves.get(*leaf), t.leaves.get(*leaf)) else { continue };
            let q = hand.view.px(*p);
            if !(q[0].is_finite() && q[2] > 0.4) { continue; }
            let unit = hand.view.unit(q[2]);
            let r = |n: i64| hash(*leaf as i64 * 3 + n, i as i64 + 200);
            // A few pale ones wet and large, for the whole mass, and on them smaller ones that are dark below and toward us
            let water = *rank < 4 && t.species != Species::Pine;
            let deep = clamp01(0.5 - 0.42 * (p[1] - l.c[1]) / l.r + 0.45 * (r(0) - 0.5));
            let ink = if water { mix(0.1, 0.2, r(0)) } else { mix(0.2, 0.92, deep * deep) } * hand.thin(q[2]);
            // In front of all branches, and either in front of the trunk or behind it
            let base = hand.view.cam.depth(t.base).max(NEAR);
            let z = if water { 900.0 } else if q[2] < base - t.trunk_r { q[2] } else { base + 0.036 };
            let way = Way { tool: Tool::Dab, ink, seed: r(1), who: Who::Tree(i).code(0), gap: 4.0, side: water as u8 as f64, ..Way::default() };
            match t.species {
                Species::Pine => {
                    // Nine needles from one point, the ones in the middle longer, no two of them as far apart as the next two
                    let size = clamp(0.5 * l.r * unit, 6.0 * k, 70.0 * k) * (0.75 + 0.5 * r(40));
                    let up = 1.1 * (r(2) - 0.5);
                    for n in 0..9 {
                        let fan = (n as f64 - 4.0) * 0.3 + 0.3 * (r(3 + n) - 0.5);
                        let (a, long) = (up + fan, size * (1.0 - 0.1 * fan * fan) * (0.62 + 0.5 * r(20 + n)));
                        let dots = (0..=4).map(|j| { let v = j as f64 / 4.0; let a = a + 0.22 * fan * v; Dot { z: q[2], load: mix(1.0, 0.5, v), ..Dot::new([q[0] + a.sin() * long * v, q[1] - a.cos() * long * v * 0.8], (0.06 * size).clamp(1.1 * k, 3.6 * k) * (0.7 + 0.5 * r(30 + n)) * (1.0 - 0.85 * v)) } }).collect();
                        hand.line(z, dots, false, Way { tool: Tool::Flick, ..way });
                    }
                }
                _ => {
                    let size = if t.species == Species::Oak { 0.17 } else { 0.12 } * if water { 2.6 } else { 0.55 + 1.0 * r(2) * r(5) };
                    let long = clamp(size * l.r * unit, 2.0 * k, 90.0 * k);
                    let a = 1.3 * (r(3) - 0.5) + if own.n[0] > 0.0 { 0.9 } else { -0.9 };
                    let dots = (0..=3).map(|j| { let v = j as f64 / 3.0; Dot { z: q[2], load: mix(0.8, 1.15, v), ..Dot::new([q[0] + a.sin() * long * (v - 0.4), q[1] + a.cos() * long * (v - 0.4)], long * mix(0.55, 1.0, v) * if water { 1.3 } else { 0.8 }) } }).collect();
                    hand.line(z, dots, false, way);
                }
            }
        }
    }
}
