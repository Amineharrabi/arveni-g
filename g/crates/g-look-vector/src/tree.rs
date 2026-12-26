//! Trees redrawn as designed shapes: leaf-edged masses on tapering limbs. An oak is a crowd of round masses,
//! a birch hangs, a pine is a stack of feathered skirts. The grown tree says where things are and how they bend.
use crate::{palette::*, shape::*};
use arveni::model::Species;
use g_core::*;
use rayon::prelude::*;

struct Glyph { a: f64, d: f64, tilt: f64, size: f64, tone: f64, ph: f64 }
struct Light { da: f64, d: f64, s: f64, edge: Vec<Tip> }
/// One leafy mass, drawn around the lobe with the same index
struct Mass { i: usize, r: f64, c: V3, off: V3, ph: f64, back: Vec<Tip>, body: Vec<Tip>, mid: Vec<Tip>, lights: Vec<Light>, glyphs: Vec<Glyph>, sparks: Vec<Glyph>, dusk: Vec<Glyph>, strands: Vec<[f64; 4]> }

/// A bough seen from the side: which way it points, how long and wide it is, and its own rhythm
struct Bough { az: f64, long: f64, wide: f64, sag: f64, teeth: usize, ph: f64 }
struct Tier { y: f64, r: f64, tall: f64, boughs: Vec<Bough> }

enum Crown { Masses(Vec<Mass>), Tiers(Vec<Tier>) }

/// A limb that matters: thick wood, smoothed into one long tapering ribbon
struct Chain { ids: Vec<usize>, trunk: bool, /** radius of the wood it grows from, and how many of its first joints still lie inside that */ from: f64, lead: usize, w: Vec<f64>, steps: usize, size: f64 }
#[derive(Clone, Copy)]
struct At { p: V3, w: f64, side: V3, along: V3, /** 0 inside the parent, 1 well outside */ free: f64 }

pub struct Art<'a> { pub tree: &'a Tree, limbs: Vec<Chain>, crown: Crown, /** size compared to the prototype's oak */ k: f64, /** nodes of the stem, from the ground up */ stem: Vec<usize> }
/// What is in front of what. Decided once per shot, so nothing swaps places while we watch.
pub struct Order { masses: Vec<usize>, behind: Vec<bool>, f: V3 }

/// The moment a tree is drawn in
#[derive(Clone, Copy)]
pub struct Now<'a> { pub view: View, pub key: V3, pub t: f64, pub wind: V3, pub pal: &'a Palette, /** set where no grass hides how trunks meet the ground */ pub bare: Option<&'a dyn Stage>, /** leaves out what this camera can't see */ pub cam: Option<&'a Cam> }

const OAK: f64 = 9.137; // height of the oak the proportions were drawn for

impl<'a> Art<'a> {
    pub fn new(tree: &'a Tree) -> Art<'a> {
        let k = tree.height / OAK;
        let kids = children(tree);
        let mut stem = vec![0];
        while let Some(&next) = kids[stem[stem.len() - 1]].iter().reduce(|a, b| if tree.radius[*b] > tree.radius[*a] { b } else { a }) {
            if tree.species != Species::Pine && tree.radius[next] < 0.3 * tree.trunk_r { break; }
            stem.push(next);
        }
        let thin = tree.trunk_r * match tree.species { Species::Oak => 0.135, Species::Birch => 0.17, Species::Pine => 0.55 };
        let crown = match tree.species { Species::Pine => Crown::Tiers(tiers(tree)), _ => Crown::Masses(masses(tree, k)) };
        Art { tree, limbs: chains(tree, &kids, thin), crown, k, stem }
    }

    /// Everything leafy as ellipses that face the viewer: middle, half width, half height
    pub fn bulk(&self) -> Vec<(V3, f64, f64)> {
        match &self.crown {
            Crown::Masses(m) => m.iter().map(|m| { let r = 1.06 * m.r + 0.22 * self.k; (m.c, r, if self.tree.species == Species::Birch { 1.1 } else { 0.9 } * r) }).collect(),
            Crown::Tiers(t) => t.iter().map(|t| (add(self.tree.base, [0.0, t.y, 0.0]), 1.15 * t.r, 1.2 * t.tall)).collect(),
        }
    }

    /// The whole crown as one ellipsoid: middle, half width, half height
    pub fn crown(&self) -> (V3, f64, f64) {
        let bulk = self.bulk();
        let reach = |f: &dyn Fn(&(V3, f64, f64)) -> [f64; 2]| bulk.iter().map(f).fold([f64::MAX, f64::MIN], |[a, b], [x, y]| [a.min(x), b.max(y)]);
        let ([x0, x1], [y0, y1], [z0, z1]) = (reach(&|(p, w, _)| [p[0] - w, p[0] + w]), reach(&|(p, _, h)| [p[1] - h, p[1] + h]), reach(&|(p, w, _)| [p[2] - w, p[2] + w]));
        if bulk.is_empty() { return (self.tree.crown, 0.01, 0.01); }
        ([(x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0], (x1 - x0).max(z1 - z0) / 2.0, (y1 - y0) / 2.0)
    }

    pub fn order(&self, cam: &Cam) -> Order {
        let Crown::Masses(m) = &self.crown else { return Order { masses: vec![], behind: vec![], f: cam.f } };
        let trunk = cam.depth(add(self.tree.base, [0.0, self.tree.height * 0.4, 0.0]));
        let mut masses: Vec<usize> = (0..m.len()).collect();
        masses.sort_by(|a, b| cam.depth(m[*b].c).total_cmp(&cam.depth(m[*a].c)).then(a.cmp(b)));
        Order { masses, behind: m.iter().map(|m| cam.depth(m.c) > trunk - 0.5 * self.k).collect(), f: cam.f }
    }

    pub fn draw(&self, pose: &TreePose, order: &Order, n: &Now) -> Flat {
        let mut out = Flat::default();
        let w = n.pal.bark(self.tree.species);
        match &self.crown {
            Crown::Masses(m) => {
                let some = |f: &(dyn Fn(usize) -> bool + Sync), layer: fn(&Self, &Mass, &TreePose, &Now, &mut Flat)| -> Vec<Flat> {
                    order.masses.par_iter().filter(|i| f(**i) && self.seen(&m[**i], pose, n)).map(|i| { let mut one = Flat::default(); layer(self, &m[*i], pose, n, &mut one); one }).collect()
                };
                for f in some(&|_| true, Self::back) { out.add(&f); }
                for f in some(&|i| order.behind[i], Self::mass) { out.add(&f); }
                self.wood(pose, n, &w, &mut out);
                for f in some(&|i| !order.behind[i], Self::mass) { out.add(&f); }
            }
            Crown::Tiers(tiers) => {
                self.wood(pose, n, &w, &mut out);
                let all: Vec<Flat> = tiers.par_iter().enumerate().map(|(i, t)| { let mut one = Flat::default(); self.tier(t, i as f64 / tiers.len() as f64, pose, order.f, n, false, &mut one); one }).collect();
                for f in all { out.add(&f); }
            }
        }
        out
    }

    /// Everything that throws a shadow, seen from the sun. Colors don't matter here.
    pub fn cast(&self, pose: &TreePose, n: &Now) -> Flat {
        let mut out = Flat::default();
        match &self.crown {
            Crown::Masses(m) => for f in m.par_iter().map(|m| { let mut one = Flat::default(); self.back(m, pose, n, &mut one); one }).collect::<Vec<_>>() { out.add(&f); },
            Crown::Tiers(t) => for f in t.par_iter().map(|t| { let mut one = Flat::default(); self.tier(t, 0.0, pose, n.view.f, n, true, &mut one); one }).collect::<Vec<_>>() { out.add(&f); },
        }
        for (trunk, line) in self.limbs.par_iter().map(|c| (c.trunk, self.line(c, pose, n))).collect::<Vec<_>>() {
            // What is under the ground throws no shadow on it
            let up = n.bare.filter(|_| trunk).and_then(|s| line.iter().position(|q| q.p[1] > s.height(q.p[0], q.p[2]))).unwrap_or(0);
            out.strip(&edge(&line[up..], 1.0), &edge(&line[up..], -1.0), [0.0; 4], [0.0; 4]);
            // A trunk is round where it stands
            if let (Some(stage), true) = (n.bare, trunk) {
                let (a, b) = (rises(stage, &edge(&line, -1.0)), rises(stage, &edge(&line, 1.0)));
                let (m, r) = (mix3(a, b, 0.5), 0.45 * len(sub(a, b)));
                let round: Vec<V3> = (0..24).map(|i| { let (s, c) = (i as f64 / 24.0 * TAU).sin_cos(); on(stage, m[0] + c * r, m[2] + s * r, 0.1) }).collect();
                out.fill(&round, on(stage, m[0], m[2], 0.1), [0.0; 4]);
            }
        }
        out
    }

    fn seen(&self, m: &Mass, pose: &TreePose, n: &Now) -> bool {
        let (Some(cam), Some(l)) = (n.cam, pose.lobes.get(m.i)) else { return n.cam.is_none() };
        let (q, r) = (cam.project(l.c), 1.8 * m.r * cam.s);
        q[2] > 0.3 && q[0].abs() * cam.aspect < cam.aspect + r / q[2] && q[1].abs() < 1.0 + r / q[2]
    }
    fn air(&self, m: &Mass, pose: &TreePose, n: &Now) -> Air {
        let w = pose.lobe_wind.get(m.i).copied().unwrap_or(0.0);
        let birch = self.tree.species == Species::Birch;
        Air { wind: w, t: n.t, ph: m.ph, push: [dot(n.wind, n.view.r) * w, 0.4 * w], squash: if birch { 0.92 } else { 0.84 }, hang: if birch { 0.75 } else { 0.0 } }
    }

    fn back(&self, m: &Mass, pose: &TreePose, n: &Now, out: &mut Flat) {
        let Some(l) = pose.lobes.get(m.i) else { return };
        let (v, o) = (&n.view, self.air(m, pose, n));
        out.fill(&ring(&m.back, mad(l.c, v.f, 0.6 * self.k), m.r * 1.1, v.r, v.u, &o), l.c, ink(n.pal.back));
    }

    fn mass(&self, m: &Mass, pose: &TreePose, n: &Now, out: &mut Flat) {
        let Some(l) = pose.lobes.get(m.i) else { return };
        let (v, c, t, pal, k, birch) = (&n.view, l.c, n.t, n.pal, self.k, self.tree.species == Species::Birch);
        let o = self.air(m, pose, n);
        let w = o.wind;
        let (lx, ly) = (dot(n.key, v.r), dot(n.key, v.u));
        let (la, ll) = (ly.atan2(lx), lx.hypot(ly).max(1e-6));
        // Masses on the sunny side of the crown are lighter all over
        let q = clamp01(0.5 + (dot(m.off, v.r) * lx + dot(m.off, v.u) * ly) / ll / (7.5 * k) - dot(m.off, v.f) * 0.05 / k);
        let tone = shade(&pal.leaves(self.tree.species), q);
        let at = |a: f64, d: f64| v.at(c, a.cos() * d * m.r, a.sin() * d * m.r * o.squash);
        let glyph = |out: &mut Flat, g: &Glyph, a: f64, d: f64, dark: V3, light: V3, big: f64| {
            let turn = a + g.tilt + o.push[0] * 0.5 * a.sin() + 0.16 * w * (t * 7.0 + g.ph).sin();
            let along = if birch { norm(add(v.dir(turn), mul(v.u, -0.9))) } else { v.dir(turn) };
            leaf(out, at(a, d), along, norm(cross(v.f, along)), g.size * big * k, dark, light, 0.36);
        };
        for g in &m.glyphs { glyph(out, g, g.a, g.d, tone.body, if g.tone > 0.35 { tone.mid } else { tone.body }, 1.0); }
        if birch { self.strands(m, c, &o, n, &tone, out); }
        let low = mix3(tone.body, pal.back, 0.55);
        out.fan(&ring(&m.body, c, m.r, v.r, v.u, &o), c, |p| ink(mix3(low, tone.body, smooth(-0.8, 0.35, dot(sub(p, c), v.u) / m.r))));
        let heart = at(la, 0.15);
        out.fill(&ring(&m.mid, heart, m.r * 0.8, v.r, v.u, &o), heart, ink(tone.mid));
        // Light stretches along the sunny edge instead of sitting there as discs
        for s in &m.lights {
            let (p, g) = (at(la + s.da, if pal.behind { 0.72 + 0.35 * s.d } else { s.d }), la + s.da * 0.8);
            if pal.behind && q < 0.45 { continue; }
            out.fill(&ring(&s.edge, p, m.r * s.s * if pal.behind { 0.62 } else { 1.0 } * if birch { 1.42 } else { 1.24 }, v.dir(g + TAU / 4.0), v.dir(g), &Air { push: [0.0; 2], squash: 0.6, hang: 0.0, ..o }), p, ink(tone.light));
        }
        let hush = mix3(tone.body, tone.mid, 0.5);
        for s in &m.dusk { let deep = s.d < 0.5; glyph(out, s, la + s.a, s.d, if deep { tone.body } else { hush }, if deep { hush } else { tone.mid }, 1.0); }
        for s in &m.sparks { glyph(out, s, la + s.a, s.d, tone.light, mix3(tone.light, pal.gold, 0.55 * q), 1.0); }
        for g in &m.glyphs {
            let off = ((g.a - la + TAU * 1.5).rem_euclid(TAU) - TAU / 2.0).abs();
            if off < 1.15 && g.tone > 0.25 { glyph(out, g, g.a + 0.12, g.d - 0.1, tone.light, mix3(tone.light, pal.gold, 0.35 + 0.5 * q), 0.9); }
        }
    }

    /// Birch twigs hang below their mass like beads on a string
    fn strands(&self, m: &Mass, c: V3, o: &Air, n: &Now, tone: &Tone, out: &mut Flat) {
        let v = &n.view;
        for (j, [x, long, ph, tint]) in m.strands.iter().enumerate() {
            let (top, l) = (v.at(c, x * m.r * 0.72, -m.r * (0.75 - 0.35 * x * x)), long * m.r);
            let sway = |u: f64| (o.push[0] * 0.55 + 0.05 * (n.t * 1.7 + ph).sin() + 0.1 * o.wind * (n.t * 5.0 + ph + u * 2.0).sin()) * l * u * u;
            let line = |u: f64| v.at(top, sway(u), -l * u * (1.0 - 0.2 * o.wind * u));
            let pts: Vec<V3> = (0..=8).map(|i| line(i as f64 / 8.0)).collect();
            let thin = |s: f64| -> Vec<V3> { pts.iter().map(|p| mad(*p, v.r, s * 0.012 * self.k)).collect() };
            out.strip(&thin(1.0), &thin(-1.0), ink(tone.body), ink(tone.body));
            let beads = 3 + (long * 4.0) as usize;
            for i in 0..beads {
                let u = (i as f64 + 1.0) / beads as f64;
                let hand = if (i + j) % 2 == 0 { 1.0 } else { -1.0 };
                let d = norm(add(mul(v.u, -1.0), mul(v.r, hand * (0.75 - 0.6 * (u > 0.99) as u8 as f64) + o.push[0] * 0.6 + 0.2 * o.wind * (n.t * 8.0 + ph + u * 9.0).sin())));
                let (dark, light) = if *tint > 0.55 { (tone.mid, tone.light) } else { (tone.body, tone.mid) };
                leaf(out, mad(line(u), d, 0.1 * self.k), d, norm(cross(v.f, d)), 0.15 * self.k * (1.1 - 0.35 * u), dark, light, 0.42);
            }
        }
    }

    /// The stem at a height above the ground, wherever the wind has it now
    fn stem_at(&self, pose: &TreePose, y: f64) -> V3 {
        let base = self.tree.base[1];
        let k = self.stem.partition_point(|&i| self.tree.pos[i][1] - base < y).clamp(1, self.stem.len().max(2) - 1);
        let (Some(&a), Some(&b)) = (self.stem.get(k - 1), self.stem.get(k)) else { return add(self.tree.base, [0.0, y, 0.0]) };
        let (ya, yb) = (self.tree.pos[a][1] - base, self.tree.pos[b][1] - base);
        mix3(pose.nodes[a], pose.nodes[b], clamp((y - ya) / (yb - ya).max(1e-6), 0.0, 2.0))
    }

    /// One skirt of a pine: boughs from the far side to the near side, each a serrated feather
    #[allow(clippy::too_many_arguments)]
    fn tier(&self, tier: &Tier, height: f64, pose: &TreePose, f: V3, n: &Now, flat: bool, out: &mut Flat) {
        let (v, pal) = (&n.view, n.pal);
        let root = self.stem_at(pose, tier.y);
        let w = pose.lobe_wind.iter().sum::<f64>() / pose.lobe_wind.len().max(1) as f64;
        let push = dot(n.wind, v.r) * w;
        let (lx, ly) = (dot(n.key, v.r), dot(n.key, v.u));
        let ll = lx.hypot(ly).max(1e-6);
        let flat_f = norm([f[0], 0.0, f[2]]);
        let mut order: Vec<(f64, &Bough)> = tier.boughs.iter().map(|b| (dot([b.az.cos(), 0.0, b.az.sin()], flat_f), b)).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        // First a dark skirt a little larger, which leaves a gap of shade between one tier and the next
        for pass in 0..2 { for (away, b) in &order {
            if pass == 1 && flat { continue; }
            if pass == 1 && *away > 0.45 { continue; }
            let d = [b.az.cos(), 0.0, b.az.sin()];
            let (x, long) = (dot(d, v.r), tier.r * b.long);
            let swing = push * 0.16 * long + 0.05 * w * long * (n.t * 3.6 + b.ph).sin() + 0.012 * long * (n.t * 1.3 + b.ph).sin();
            let grow = if pass == 0 { 1.07 } else { 1.0 };
            let tip = [x * long * grow + swing, -(b.sag * long + 0.36 * tier.r * (0.4 - away)) * grow + 0.03 * w * long * (n.t * 4.4 + b.ph).cos()];
            let top = [0.0, tier.tall * 0.75];
            // It leaves the stem outward and lifts again at its tip
            let bend = [tip[0] * 0.62, top[1] * 0.35 + tip[1] * 0.55 - 0.05 * long];
            let curve = |s: f64| -> [f64; 2] { let q = 1.0 - s; std::array::from_fn(|i| top[i] * q * q + 2.0 * bend[i] * q * s + tip[i] * s * s) };
            let wide = b.wide * (0.55 * tier.r + 0.45 * tier.tall) * grow;
            let side = |hand: f64, teeth: usize, share: f64| -> Vec<[f64; 2]> {
                let mut pts = vec![curve(0.0)];
                for k in 0..teeth { for x in [0.0, 0.34, 0.68, 0.9, 1.0] {
                    let s = (k as f64 + x * 0.98) / teeth as f64;
                    let (p, q) = (curve(s), curve((s + 0.03).min(1.0)));
                    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                    let m = dx.hypot(dy).max(1e-6);
                    // Full in the middle, and every tuft leans toward the tip
                    let body = (s.powf(0.6) * TAU / 2.0).sin().max(0.0).powf(0.7) * wide * share;
                    let out_ = body * (0.72 + 0.42 * x * x);
                    let on = 0.32 * wide * x * x * (1.0 - s) * share;
                    pts.push([p[0] - dy / m * hand * out_ + dx / m * on, p[1] + dx / m * hand * out_ + dy / m * on]);
                } }
                pts.push(tip);
                pts
            };
            let place = |p: &[[f64; 2]]| -> Vec<V3> { p.iter().map(|q| v.at(root, q[0], q[1])).collect() };
            let rib: Vec<[f64; 2]> = (0..b.teeth * 5 + 2).map(|i| curve(i as f64 / (b.teeth * 5 + 1) as f64)).collect();
            let up = if x >= 0.0 { 1.0 } else { -1.0 };
            let (over, under) = (side(up, b.teeth, 0.8), side(-up, b.teeth, 1.0));
            if pass == 0 { let c = ink(pal.back); out.strip(&place(&over), &place(&under), c, c); continue; }
            let q = clamp01(0.46 + 0.5 * (x * b.long * lx) / ll - 0.1 * away + 0.22 * (height - 0.4));
            let tone = shade(&pal.leaves(Species::Pine), q);
            let mid = place(&rib);
            out.strip(&mid, &place(&under), ink(mix3(tone.body, pal.back, 0.25)), ink(tone.body));
            out.strip(&place(&over), &mid, ink(tone.mid), ink(tone.mid));
            if q > 0.42 {
                // Light catches the upper edge, more of it toward the sun
                let lit = side(up, b.teeth, 0.8);
                let inner: Vec<[f64; 2]> = lit.iter().zip(&rib).enumerate().map(|(i, (a, r))| { let s = i as f64 / (rib.len() - 1) as f64; let k = 0.62 * smooth(0.4, 0.95, q) * smooth(0.12, 0.45, s) * (1.0 - 0.3 * s); [mix(a[0], r[0], k), mix(a[1], r[1], k)] }).collect();
                out.strip(&place(&lit), &place(&inner), ink(tone.light), ink(tone.light));
            }
        } }
    }

    /// Where a limb runs now, and how wide it is there
    fn line(&self, c: &Chain, pose: &TreePose, n: &Now) -> Vec<At> {
        let (face, key, bare) = (n.view.f, n.key, n.bare.is_some());
        let pts: Vec<V3> = c.ids.iter().map(|&i| pose.nodes[i]).collect();
        let n = pts.len();
        // Iron out the wobble of growing. Thin limbs would even curl up, and a curl has no clean outline.
        let calm = if c.trunk || c.size > 0.45 * self.tree.trunk_r { 4.0 } else { 14.0 };
        let mut even: Vec<V3> = (0..n).map(|k| {
            let (mut a, mut s) = ([0.0; 3], 0.0);
            for j in -6i64..=6 { let q = k as i64 + j; if q < 0 || q >= n as i64 { continue; } let g = (-(j * j) as f64 / calm).exp(); a = mad(a, pts[q as usize], g); s += g; }
            mul(a, 1.0 / s)
        }).collect();
        even[0] = pts[0];
        let widths: Vec<[f64; 1]> = c.w.iter().map(|w| [*w]).collect();
        let long: f64 = even.windows(2).map(|q| len(sub(q[1], q[0]))).sum();
        let (thick, foot) = (self.tree.trunk_r / 0.442, match self.tree.species { Species::Oak => 1.15, Species::Pine => 0.8, Species::Birch => 0.7 });
        let paths: Vec<V3> = (0..=c.steps).map(|i| spline(&even, i as f64 / c.steps as f64)).collect();
        // A limb that comes straight at the viewer has no direction on the picture. Its neighbors know better.
        let runs: Vec<V3> = (0..=c.steps).map(|i| { let d = sub(paths[(i + 2).min(c.steps)], paths[i.saturating_sub(2)]); mad(d, face, -dot(d, face)) }).collect();
        let shown: f64 = paths.windows(2).map(|q| { let d = sub(q[1], q[0]); len(mad(d, face, -dot(d, face))) }).sum();
        let stub = if c.trunk { 1.0 } else { smooth(2.0, 5.0, shown / c.size.max(1e-6)) };
        // A limb that leaves toward the light keeps its bright edge all the way into the fork. On the other side the trunk shades it.
        let sunny = {
            let at = |s: f64| paths[(((c.lead as f64 / (n - 1) as f64 + s * c.from / long.max(1e-6)) * c.steps as f64).max(0.0) as usize).min(c.steps)];
            let (stem, out) = (norm(sub(at(0.0), paths[0])), norm(sub(at(3.0), at(0.0))));
            smooth(0.0, 0.25, dot(mad(out, stem, -dot(out, stem)), key))
        };
        let around = (c.steps / 9).max(3);
        let bell: Vec<f64> = (0..=around).map(|d| (-5.0 * (d as f64 / around as f64).powi(2)).exp()).collect();
        let mut line: Vec<At> = (0..=c.steps).map(|i| {
            let u = i as f64 / c.steps as f64;
            let p = paths[i];
            let along = norm((i.saturating_sub(around)..=(i + around).min(c.steps)).fold([0.0; 3], |q, j| mad(q, runs[j], bell[j.abs_diff(i)])));
            let mut w = spline(&widths, u)[0] * 1.32 * (1.0 - 0.85 * smooth(0.55, 1.0, u));
            // A limb runs along inside its parent before it leaves, so the two part in a curve
            let mut free = 1.0;
            if !c.trunk {
                let s = (u - c.lead as f64 / (n - 1) as f64) * long / c.from.max(1e-3);
                w *= stub * mix(0.55, 1.0, smooth(-1.5, 0.5, s)) * (1.0 + 0.3 * (-(s - 0.5).max(0.0)).exp() * smooth(-1.0, 0.5, s));
                free = mix(smooth(0.5, 2.2, s), smooth(-1.0, 0.8, s), sunny);
            }
            if c.trunk {
                // Below the middle of its foot it goes on as wide as it got, or wider where one side hangs over a slope that anybody can see
                let up = (p[1] - self.tree.base[1] + 0.1) / (0.36 * thick.max(0.25));
                w *= 1.0 + foot * (-up.max(0.0)).exp() * if bare { 1.0 - up.min(0.0) } else { 1.0 };
            }
            At { p, w, side: norm(cross(face, along)), along, free }
        }).collect();
        if c.trunk && bare { let q = line[0]; line.insert(0, At { p: mad(q.p, q.along, -0.5 * q.w), w: 1.5 * q.w, ..q }); }
        line
    }

    fn wood(&self, pose: &TreePose, n: &Now, col: &Wood, out: &mut Flat) {
        let v = &n.view;
        let l = [dot(n.key, v.r), dot(n.key, v.u)];
        let lines: Vec<(&Chain, Vec<At>)> = self.limbs.par_iter().map(|c| (c, self.line(c, pose, n))).collect();
        let thick = self.tree.trunk_r / 0.442;
        for (_, line) in &lines { out.strip(&edge(line, 1.0), &edge(line, -1.0), ink(col.dark), ink(col.dark)); }
        // Where a trunk meets bare ground it ends in a curve: each of its strips goes on over the ground to us, as far as the trunk is round
        let foot = |out: &mut Flat, line: &[At], strip: [&[V3]; 2], color: V3| {
            let Some(stage) = n.bare else { return };
            let [l, r] = [-1.0, 1.0].map(|s| rises(stage, &edge(line, s)));
            let (wide, near) = (sub(r, l), norm([-v.f[0], 0.0, -v.f[2]]));
            let [from, to] = strip.map(|side| clamp(2.0 * dot(sub(rises(stage, side), l), wide) / dot(wide, wide).max(1e-6) - 1.0, -1.0, 1.0));
            let (a, b): (Vec<V3>, Vec<V3>) = (0..=16).map(|i| {
                let x = mix(from, to, i as f64 / 16.0);
                let (top, round) = (mix3(l, r, 0.5 + 0.5 * x), (1.0 - x * x).max(0.0).sqrt());
                let low = mad(top, near, 0.31 * len(wide) * round);
                (on(stage, top[0], top[2], 0.03 * round), on(stage, low[0], low[2], 0.03 * round))
            }).unzip();
            out.strip(&a, &b, ink(color), ink(color));
        };
        for (c, line) in &lines { if c.trunk { foot(out, line, [&edge(line, 1.0), &edge(line, -1.0)], col.dark); } }
        // Light wraps each limb as a solid strip, with a thin hot rim on the sun side
        for (c, line) in &lines { let sunny = &facing(line, |q| dot(q.side, v.r) * l[0] + dot(q.side, v.u) * l[1]); for (reach, color) in [(0.18, col.mid), (0.5, col.lit), (0.86, col.rim)] {
            if c.size <= thick * if reach > 0.8 { 0.1 } else { 0.05 } { continue; }
            let (mut a, mut b) = (Vec::with_capacity(line.len()), Vec::with_capacity(line.len()));
            for (q, k) in line.iter().zip(sunny) {
                let (s, k, toward) = (if *k < 0.0 { -1.0 } else { 1.0 }, k.abs(), 0.3);
                let full = k.hypot(toward);
                let x = if reach >= full { 1.0 } else { clamp(((reach / full).asin() - toward.atan2(k)).sin(), -1.0, 1.0) };
                // Strips begin and end in a point
                let x = mix(1.0, x, q.free * smooth(1.0, 1.13, full / reach));
                a.push(mad(q.p, q.side, s * q.w));
                b.push(mad(q.p, q.side, s * q.w * x));
            }
            if c.trunk { foot(out, line, [&a, &b], color); }
            out.strip(&a, &b, ink(color), ink(color));
        } }
        for (c, line) in &lines {
            if self.tree.species == Species::Birch { if c.size > 0.3 * self.tree.trunk_r { self.dashes(line, c, col, out); } continue; }
            if !c.trunk { continue; }
            // Knots
            for [u, x, h, w] in [[0.1, 0.25, 0.32, 0.05], [0.16, -0.3, 0.24, 0.045], [0.21, 0.42, 0.2, 0.04], [0.27, -0.05, 0.26, 0.045]] {
                if self.tree.species == Species::Pine && u > 0.12 { continue; }
                let q = line[(u * (line.len() - 1) as f64).round() as usize];
                lens(out, mad(q.p, q.side, -x * q.w), q.along, q.side, h * thick, w * thick, 0.0, col.dark);
            }
        }
    }

    /// Birch bark: short dark strokes that wrap around the stem, some from the left, some from the right
    fn dashes(&self, line: &[At], c: &Chain, col: &Wood, out: &mut Flat) {
        let long = len(sub(line[line.len() - 1].p, line[0].p));
        let mut r = Rng::new(c.ids[c.ids.len() - 1] as i64 + 41);
        let step = (0.2 + 0.6 * self.tree.trunk_r) / long.max(0.1);
        let mut u = if c.trunk { 0.03 } else { 0.06 };
        let mut hand = 1.0;
        while u < 0.8 {
            let q = line[((u * (line.len() - 1) as f64) as usize).min(line.len() - 1)];
            let (reach, tall, both) = (0.35 + 0.75 * r.next(), (0.018 + 0.03 * r.next()) * (0.6 + 3.2 * self.tree.trunk_r), r.next());
            let x = hand * (1.0 - reach * 0.5);
            // A stroke is widest at the edge of the stem and runs out toward the middle
            let (a, b): (Vec<V3>, Vec<V3>) = (0..=10).map(|i| {
                let s = i as f64 / 10.0;
                let at = clamp(x + (s - 0.5) * reach * hand, -1.0, 1.0);
                let bow = -0.35 * q.w * (1.0 - at * at).sqrt();
                let h = tall * (s * 0.9 + 0.1).sqrt() * (1.0 - (1.0 - s).powi(3)) + 0.002;
                let m = mad(mad(q.p, q.side, at * q.w), q.along, bow);
                (mad(m, q.along, h), mad(m, q.along, -h))
            }).unzip();
            out.strip(&a, &b, ink(col.dark), ink(col.dark));
            hand = if both > 0.3 { -hand } else { hand };
            u += step * (0.55 + 0.9 * r.next());
        }
    }
}

/// A slim almond
#[allow(clippy::too_many_arguments)]
fn lens(out: &mut Flat, c: V3, along: V3, across: V3, long: f64, wide: f64, bow: f64, color: V3) {
    let (a, b): (Vec<V3>, Vec<V3>) = (0..=16).map(|i| {
        let u = i as f64 / 16.0;
        let g = (u * TAU / 2.0).sin();
        let m = mad(mad(c, along, (u - 0.5) * 2.0 * long), across, bow * g);
        (mad(m, across, g * wide), mad(m, across, -g * wide))
    }).unzip();
    out.strip(&a, &b, ink(color), ink(color));
}

/// How far each part of a limb turns to the light, without the jitter of its bends: a strip of light should not break into islands
fn facing(line: &[At], k: impl Fn(&At) -> f64) -> Vec<f64> {
    let raw: Vec<f64> = line.iter().map(k).collect();
    let (n, reach) = (raw.len(), (raw.len() / 5).max(1));
    let bell: Vec<f64> = (0..=reach).map(|d| (-4.0 * (d as f64 / reach as f64).powi(2)).exp()).collect();
    (0..n).map(|i| {
        let (mut a, mut s) = (0.0, 0.0);
        for j in i.saturating_sub(reach)..(i + reach + 1).min(n) { let g = bell[j.abs_diff(i)]; a += raw[j] * g; s += g; }
        a / s
    }).collect()
}

/// A point so far above the ground
fn on(stage: &dyn Stage, x: f64, z: f64, up: f64) -> V3 { [x, stage.height(x, z) + up, z] }
/// Where one side of a trunk comes out of the ground
fn rises(stage: &dyn Stage, side: &[V3]) -> V3 {
    let high = |p: V3| p[1] - stage.height(p[0], p[2]);
    let k = side.iter().position(|p| high(*p) > 0.0).unwrap_or(0).max(1).min(side.len() - 1);
    let (a, b) = (high(side[k - 1]), high(side[k]));
    mix3(side[k - 1], side[k], clamp01(-a / (b - a).max(1e-6)))
}
fn edge(line: &[At], s: f64) -> Vec<V3> { line.iter().map(|q| mad(q.p, q.side, s * q.w)).collect() }

/// The tone of a mass between the shady side (0) and the sunny side (1) of a crown
fn shade(tones: &[Tone; 3], q: f64) -> Tone {
    let x = clamp01(q) * 1.999;
    let (i, f) = (x as usize, x.fract());
    let (a, b) = (tones[i], tones[i + 1]);
    Tone { body: mix3(a.body, b.body, f), mid: mix3(a.mid, b.mid, f), light: mix3(a.light, b.light, f) }
}

fn children(tree: &Tree) -> Vec<Vec<usize>> {
    let mut kids = vec![Vec::new(); tree.pos.len()];
    for (i, &p) in tree.parent.iter().enumerate() { if (p as usize) < kids.len() && p as usize != i { kids[p as usize].push(i); } }
    kids
}

fn chains(tree: &Tree, kids: &[Vec<usize>], thin: f64) -> Vec<Chain> {
    let (mut out, mut todo) = (Vec::new(), vec![(0usize, None)]);
    while let Some((start, from)) = todo.pop() {
        let mut ids: Vec<usize> = from.into_iter().chain([start]).collect();
        let mut i = start;
        while let Some(&next) = kids[i].iter().reduce(|a, b| if tree.load[*b] > tree.load[*a] { b } else { a }) {
            for &k in &kids[i] { if k != next && tree.radius[k] > thin { todo.push((k, Some(i))); } }
            if tree.radius[next] < thin * 0.8 { break; }
            ids.push(next);
            i = next;
        }
        if ids.len() <= 5 { continue; }
        let mut lead = 0;
        if from.is_some() {
            while lead < 4 { let p = tree.parent[ids[0]] as usize; if p >= tree.pos.len() || p == ids[0] { break; } ids.insert(0, p); lead += 1; }
        }
        // A side limb starts inside its parent but is no thicker there than itself
        let raw: Vec<f64> = ids.iter().enumerate().map(|(k, &i)| tree.radius[if k <= lead && from.is_some() { ids[lead + 1] } else { i }]).collect();
        let n = raw.len() as i64;
        let w: Vec<f64> = (0..n).map(|k| {
            let (mut a, mut s) = (0.0, 0.0);
            for j in -5..=5 { let g = (-(j * j) as f64 / 9.0).exp(); a += raw[(k + j).clamp(0, n - 1) as usize] * g; s += g; }
            a / s
        }).collect();
        let size = w.iter().copied().fold(0.0, f64::max);
        // Stubs and hooks would only clutter the crown
        let reach = len(sub(tree.pos[ids[ids.len() - 1]], tree.pos[ids[lead]]));
        let long: f64 = ids[lead..].windows(2).map(|q| len(sub(tree.pos[q[1]], tree.pos[q[0]]))).sum();
        if from.is_some() && (long < 8.0 * size || size < 0.5 * tree.trunk_r && reach < 0.7 * long) { continue; }
        out.push(Chain { from: from.map_or(0.0, |i| tree.radius[i] * 1.32), lead, steps: (n as usize * 4).clamp(24, 120), ids, trunk: from.is_none(), w, size });
    }
    out.sort_by(|a: &Chain, b| a.size.total_cmp(&b.size));
    out
}

fn masses(tree: &Tree, k: f64) -> Vec<Mass> {
    let birch = tree.species == Species::Birch;
    tree.lobes.iter().enumerate().map(|(i, l)| {
        let mut r = Rng::new(i as i64 * 13 + 77);
        let r = &mut r;
        let tips = 13 + (r.next() * 4.0).round() as usize;
        // Leaves are leaves, on a small tree too: small masses get fewer and larger tips
        let small = if birch { 0.62 } else { 1.0 };
        Mass {
            i, r: l.r * if birch { 1.02 } else { 1.1 }, c: l.c, off: sub(l.c, tree.crown), ph: r.next() * TAU,
            back: leafy(r, tips, 0.17), body: leafy(r, tips, 0.17), mid: leafy(r, 12, 0.2),
            lights: [[0.1, 0.56, 0.42], [0.62, 0.62, 0.25], [-0.5, 0.64, 0.24]].map(|[da, d, s]| Light { da: da + (r.next() - 0.5) * 0.3, d, s: s * (0.9 + r.next() * 0.2), edge: leafy(r, 9, 0.26) }).into(),
            glyphs: (0..if birch { 6 } else { 9 }).map(|j| Glyph { a: j as f64 / if birch { 6.0 } else { 9.0 } * TAU + r.next() * 0.5, d: 0.97 + r.next() * 0.16, tilt: (r.next() - 0.5) * 1.3, size: (0.24 + r.next() * 0.14) * small, tone: r.next(), ph: r.next() * TAU }).collect(),
            sparks: (0..if birch { 3 } else { 5 }).map(|_| { let a = (r.next() - 0.5) * 2.2; Glyph { a, d: 0.25 + r.next() * 0.45, tilt: (r.next() - 0.5) * 2.0, size: (0.16 + r.next() * 0.08) * small, tone: 0.0, ph: a * 9.0 } }).collect(),
            dusk: (0..if birch { 4 } else { 7 }).map(|_| { let a = TAU / 2.0 + (r.next() - 0.5) * 2.5; Glyph { a, d: 0.3 + r.next() * 0.5, tilt: (r.next() - 0.5) * 1.6, size: (0.17 + r.next() * 0.1) * small, tone: 0.0, ph: a * 9.0 } }).collect(),
            strands: if birch { (0..3).map(|j| [(j as f64 - 1.0) / 1.3 + (r.next() - 0.5) * 0.3, 0.55 + 0.75 * r.next(), r.next() * TAU, r.next()]).collect() } else { vec![] },
        }
    }).map(|m| Mass { r: m.r.max(0.05 * k), ..m }).collect()
}

fn tiers(tree: &Tree) -> Vec<Tier> {
    let n = ((tree.height - tree.trunk_h) / (0.085 * tree.height)).round().clamp(5.0, 12.0) as usize;
    let mut r = Rng::new((tree.height * 1000.0) as i64 + 5);
    let step = (tree.height - tree.trunk_h) / n as f64;
    (0..n).map(|k| {
        let u = k as f64 / n as f64;
        let wide = tree.spread * ((1.0 - u).powf(0.9) * mix(0.86, 1.0, smooth(0.0, 0.14, u)) + 0.05) * (0.94 + 0.12 * r.next());
        let spin = r.next() * TAU;
        let count = if u > 0.75 { 7 } else { 10 };
        Tier {
            y: tree.trunk_h + step * (k as f64 + 0.55), r: wide * 1.08, tall: step * 1.25,
            boughs: (0..count).map(|j| Bough {
                az: spin + (j as f64 + (r.next() - 0.5) * 0.45) / count as f64 * TAU, long: 0.82 + 0.3 * r.next(), wide: 0.3 + 0.08 * r.next(), sag: 0.2 + 0.12 * r.next() + 0.12 * (1.0 - u),
                teeth: if u > 0.75 { 4 } else { 5 + (r.next() * 2.0) as usize }, ph: r.next() * TAU,
            }).collect(),
        }
    }).collect()
}
