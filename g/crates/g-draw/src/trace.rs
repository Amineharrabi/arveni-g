//! The lines of a surface as the eye sees them: where it turns away, where it ends, where two sides of a hard part meet, and the middle of whatever is long and thin.
//!
//! Lines are found on the grid of a patch, not on the picture, so each point knows where on the surface it lies, and the line moves as calmly as the surface does.
//! All of them run so that the body lies to the left and the open to the right.
use crate::{facts::{up_to, Crown, Facts, Map, Ruler, Show, Who}, pen::Dot, view::{View, P}};
use g_core::*;
use g_render::gpu::Res;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind { /** where the surface turns away from the eye */ Contour, /** where a sheet or a cup ends */ Border, /** the middle of a limb, a bar or a ring */ Spine, /** the edge between two sides of a hard part, while both can be seen */ Crease, /** where something worn meets the body in it, and a tree the ground */ Seam }

#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// In the world, and on the patch as `Patch::sample` takes it
    pub p: V3, pub uv: [f64; 2],
    /// Pixels of the picture, and meters away
    pub at: P, pub z: f64,
    /// Where the surface faces. On a contour that is straight out of the body.
    pub n: V3,
    /// Meters on the surface, from the [`Ruler`]
    pub place: [f64; 2],
    /// For the middle of something: half of how thick it is, in meters. Otherwise 0.
    pub r: f64,
    /// 0 if something stands in front, 1 if nothing does, and in between where that changes
    pub seen: f64,
    /// How much of this line can be seen around here, in pixels at 1080 lines, 80 at the most. Lines shorter than that have their own length.
    /// Fade by this and not by the length of the chain: it changes slowly even at the moment when a line falls into two.
    pub near: f64,
}
impl Spot {
    /// 0 for a crumb of up to `from` pixels, 1 for a line of `to` or more, times how well it can be seen
    pub fn there(&self, from: f64, to: f64) -> f64 { self.seen * smooth(from, to, self.near) }
    pub fn dot(&self, wide: f64, load: f64) -> Dot { Dot { at: self.at, z: self.z, wide, load, place: self.place } }
}

#[derive(Clone, Debug)]
pub struct Chain {
    pub kind: Kind,
    /// [`Who::code`] of its patch
    pub who: u32,
    /// The same line has the same number in every frame, and no other line has it. But when a line falls into two or two become one, half of it gets another number.
    /// So nothing that can be seen should hang on this alone: `who` and the `place` of its spots never change.
    pub id: u64,
    pub closed: bool,
    pub spots: Vec<Spot>,
    /// Pixels at 1080 lines from one end to the other
    pub long: f64,
}
/// A part of a chain that can be seen
pub struct Run<'c> { pub spots: Vec<&'c Spot>, pub closed: bool }

impl Chain {
    /// The parts of it that can be seen. Give their ends no width, and nobody sees where they were cut.
    pub fn runs(&self) -> Vec<Run<'_>> {
        let n = self.spots.len();
        let on = |i: usize| self.spots[i % n].seen > 0.01;
        if n == 0 || (0..n).all(on) { return if n == 0 { vec![] } else { vec![Run { spots: self.spots.iter().collect(), closed: self.closed }] }; }
        // A ring is cut where it can't be seen, not where its points happen to start
        let first = if self.closed { (0..n).find(|i| !on(*i)).unwrap_or(0) } else { 0 };
        let mut out: Vec<Run> = Vec::new();
        for i in first..first + n {
            if !on(i) { continue; }
            if i == first || !on(i + n - 1) { out.push(Run { spots: Vec::new(), closed: false }); }
            if let Some(r) = out.last_mut() { r.spots.push(&self.spots[i % n]); }
        }
        out
    }
}

/// Between two points of a line, in pixels at 1080 lines
const STEP: f64 = 5.0;
/// So many pixels to both sides count for [`Spot::near`]
const AROUND: f64 = 40.0;

/// The lines of one patch. Without a map everything in front of the lens counts as seen.
/// `part` counts patches that share one `who` because they have grown together, such as the branches of a tree. Where one passes into the other there is no line.
pub fn trace(patch: &Patch, who: u32, part: Option<usize>, view: &View, ruler: &Ruler, map: Option<&Map>) -> Vec<Chain> {
    let Some(g) = Grid::new(patch, view.cam.eye) else { return vec![] };
    let mut raw = g.contours();
    raw.extend(g.borders());
    // Skin folds, but it has no edges
    if patch.mat != Mat::Skin { raw.extend(g.creases()); }
    if let Some((line, rad)) = &patch.spine {
        let m = line.len().saturating_sub(1).max(1) as f64;
        let spots = line.iter().zip(rad).enumerate().map(|(i, (p, r))| Point { p: *p, uv: [0.5, i as f64 / m], n: norm(sub(view.cam.eye, *p)), r: *r, cell: *r, round: *r, joint: 0.0, turn: false, face: 1.0 }).collect();
        raw.push(Raw { kind: Kind::Spine, sides: [1, 2], closed: line.len() > 3 && len(sub(line[0], line[line.len() - 1])) < 1e-6, spots });
    }
    finish(raw, who, part, view, ruler, map)
}
/// Where a patch passes through something else. `out` says for each of its points how far outside of that it is, below zero inside.
pub fn seams(patch: &Patch, out: Vec<f64>, who: u32, part: Option<usize>, view: &View, ruler: &Ruler, map: Option<&Map>) -> Vec<Chain> {
    let Some(g) = Grid::new(patch, view.cam.eye).filter(|g| out.len() >= g.nu * g.nv && out.iter().all(|x| x.is_finite())) else { return vec![] };
    let mut raw = Grid { f: out, lid: [None; 2], ..g }.contours();
    for r in &mut raw { r.kind = Kind::Seam; for q in &mut r.spots { q.turn = false; } }
    finish(raw, who, part, view, ruler, map)
}
/// How far a point is outside of a surface, close to it: the distance from the planes that touch it there, the nearest ones counting most
fn outside(q: V3, planes: &[(V3, V3)]) -> f64 {
    let (sum, all) = planes.iter().fold((0.0, 0.0), |(s, a), (p, n)| { let d = sub(q, *p); let w = (dot(d, d) + 1e-6).powi(-4); (s + w * dot(d, *n), a + w) });
    sum / all
}
/// What of a worn thing is outside of its wearer. `None` if they don't touch.
fn worn(p: &Patch, by: &Actor) -> Option<Vec<f64>> {
    let ball = |p: &Patch| { let c = mul(p.p.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / p.p.len().max(1) as f64); (c, p.p.iter().map(|q| len(sub(*q, c))).fold(0.0, f64::max)) };
    let (c, r) = ball(p);
    // Spots and the like lie on something larger, which counts instead
    let body: Vec<Vec<_>> = by.patches.iter().filter(|b| ball(b).1 > 0.5 * r).map(|b| b.p.iter().copied().zip(b.n.iter().copied()).filter(|b| len(sub(b.0, c)) < 1.5 * r).collect()).filter(|b: &Vec<_>| !b.is_empty()).collect();
    let out: Vec<f64> = p.p.iter().map(|q| body.iter().map(|b| outside(*q, b)).fold(f64::MAX, f64::min)).collect();
    (out.iter().any(|x| *x < 0.0) && out.iter().any(|x| *x > 0.0)).then_some(out)
}

/// From points on a surface to chains on the picture
fn finish(raw: Vec<Raw>, who: u32, part: Option<usize>, view: &View, ruler: &Ruler, map: Option<&Map>) -> Vec<Chain> {
    let mut out: Vec<(Kind, [u8; 2], Chain)> = Vec::new();
    for r in raw { for c in place(r.closed, r.spots, view, ruler) {
        let mut spots = c.1;
        look(&mut spots, c.0, r.kind, who, part.is_some(), view, map);
        let long = spots.windows(2).map(|w| gap(w[0].0.at, w[1].0.at)).sum::<f64>() / view.k;
        out.push((r.kind, r.sides, Chain { kind: r.kind, who, id: 0, closed: c.0, spots: spots.into_iter().map(|s| s.0).collect(), long }));
    } }
    // A line is known by what it is and where it ends. Among lines that share this the length decides, and among those about as long as each other the place where they begin.
    let of = |a: &(Kind, [u8; 2], Chain)| (a.0 as u8, a.1);
    out.sort_by(|a, b| of(a).cmp(&of(b)).then(b.2.long.total_cmp(&a.2.long)));
    let mut from = 0;
    while from < out.len() {
        let to = (from..out.len()).find(|i| of(&out[*i]) != of(&out[from]) || out[*i].2.long < 0.8 * out[from].2.long).unwrap_or(out.len());
        out[from..to].sort_by(|a, b| { let [p, q] = [a, b].map(|c| c.2.spots[0].uv); p[1].total_cmp(&q[1]).then(p[0].total_cmp(&q[0])) });
        from = to;
    }
    let mut rank = (None, 0u64);
    for (kind, sides, c) in &mut out {
        let key = Some((*kind, *sides));
        rank = if rank.0 == key { (key, rank.1 + 1) } else { (key, 0) };
        c.id = [part.map_or(0, |p| p as u64 + 1), *kind as u64, sides[0] as u64, sides[1] as u64, rank.1].iter().fold(who as u64 ^ 0x9E37_79B9_7F4A_7C15, |h, x| (h ^ x).wrapping_mul(0x100_0000_01B3).rotate_left(23));
    }
    out.into_iter().map(|c| c.2).collect()
}

impl Facts<'_> {
    /// The lines of everybody and everything that `show` lets into the facts, in the order of State: actors, props, round crowns, branches.
    /// Draw the facts first, because what is hidden is read from them. This waits for the card.
    pub fn chains(&mut self, state: &State, show: &Show) -> Res<Vec<Chain>> {
        self.map()?;
        let crowns: Vec<(u32, Patch, Ruler)> = crate::facts::crowns(state, show).into_iter().map(|(w, p)| { let r = Ruler::ball(&p); (w, p, r) }).collect();
        let (Some(map), view) = (&self.map, &self.view) else { return Err("the facts have to be drawn first".into()) };
        let (none, wood) = (Ruler::default(), if state.page.is_none() { state.trees.len() } else { 0 });
        let limbs: Vec<(u32, Option<usize>, Patch, Ruler)> = (0..wood).flat_map(|k| self.limbs(state, k, show.limbs).into_iter().enumerate().map(move |(n, p)| { let p = if show.crown == Crown::Lobes { up_to(p, n == 0, &state.trees[k].lobes) } else { p }; let r = Ruler::of(&p); (Who::Tree(k).code(0), Some(n), p, r) })).collect();
        let all: Vec<(u32, Option<usize>, &Patch, &Ruler)> = self.patches(state, show).map(|(w, p, r)| (w, None, p, r.unwrap_or(&none)))
            .chain(crowns.iter().map(|(w, p, r)| (*w, None, p, r))).chain(limbs.iter().map(|(w, n, p, r)| (*w, *n, p, r))).collect();
        // A trunk passes through the ground, and a head through what sits on it
        let through = |who: u32, part: Option<usize>, p: &Patch| match Who::read(who).0 {
            Who::Tree(_) if part == Some(0) => Some(p.p.iter().map(|q| q[1] - self.stage.height(q[0], q[2])).collect()),
            Who::Prop(i) => state.props.get(i).filter(|h| h.mode == PropMode::Worn).and_then(|h| state.actors.get(h.owner?)).and_then(|a| worn(p, a)),
            _ => None,
        };
        Ok(all.par_iter().flat_map_iter(|(who, part, p, r)| {
            let mut lines = trace(p, *who, *part, view, r, Some(map));
            if let Some(out) = through(*who, *part, p) { lines.extend(seams(p, out, *who, *part, view, r, Some(map))); }
            lines
        }).collect())
    }
}

fn gap(a: P, b: P) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }

/// A point of a line before the camera gets to it. `cell` is how far apart the points of the surface are here, and `round` how much of that is a bend:
/// nothing on a flat side however large it is, all of it on a ball.
/// Where another part of the same body lies less than `joint` behind the line, the two are one, and there is no edge to draw.
/// `turn` says that the line runs square to `n`, as a contour does. `face` is 1, or less where the surface itself is about to turn away with the line.
#[derive(Clone, Copy)]
struct Point { p: V3, uv: [f64; 2], n: V3, r: f64, cell: f64, round: f64, joint: f64, turn: bool, face: f64 }
/// `sides` says at which border of the patch the line starts and ends: 0 nowhere, 1 and 2 first and last row, 3 and 4 first and last column. For a crease it says which one this is.
struct Raw { kind: Kind, sides: [u8; 2], closed: bool, spots: Vec<Point> }

/// A patch, closed up where it belongs together
struct Grid<'p> {
    p: &'p [V3], nu: usize, nv: usize,
    /// The patch's own normals if they fit its points. Those of limbs know nothing of how they narrow, so these are worked out from the points.
    n: Vec<V3>, f: Vec<f64>, exact: bool,
    /// The first and last column are the same place, or the first and last row are
    wrap: [bool; 2],
    /// How a flat lid over the open ends of a limb faces the eye. The line then runs around the end and is one ring.
    lid: [Option<f64>; 2],
    /// Do u and v turn counterclockwise, seen from outside?
    left: bool,
}
impl<'p> Grid<'p> {
    fn new(patch: &'p Patch, eye: V3) -> Option<Grid<'p>> {
        let (nu, nv, p) = (patch.nu, patch.nv, &patch.p[..]);
        if nu < 3 || nv < 2 || p.len() < nu * nv || patch.n.len() < nu * nv || p.iter().flatten().any(|x| !x.is_finite()) { return None; }
        let same = |a: usize, b: usize| len(sub(p[a], p[b])) < 1e-6;
        let wrap = [(0..nv).all(|j| same(j * nu, j * nu + nu - 1)), nv > 3 && (0..nu).all(|i| same(i, (nv - 1) * nu + i))];
        let point = |j: usize| (1..nu).all(|i| same(j * nu, j * nu + i));
        let mid = |j: usize| mul((0..nu - 1).fold([0.0; 3], |s, i| add(s, p[j * nu + i])), 1.0 / (nu - 1) as f64);
        // Before and after this point, along the row and across the rows
        let next = |k: usize| {
            let step = |i: usize, n: usize, wrap: bool| (if i > 0 { i - 1 } else if wrap { n - 2 } else { 0 }, if i + 1 < n { i + 1 } else if wrap { 1 } else { i });
            let (i, j) = (k % nu, k / nu);
            let ((l, r), (d, u)) = (step(i, nu, wrap[0]), step(j, nv, wrap[1]));
            [[j * nu + l, j * nu + r], [d * nu + i, u * nu + i]]
        };
        // A normal fits if the surface falls away from it on both sides, or rises on both. On an edge of a hard part that leaves a choice, which only the part itself can make.
        let odd = |k: &usize| next(*k).iter().any(|[a, b]| { let (q, r) = (norm(sub(p[*k], p[*a])), norm(sub(p[*b], p[*k]))); dot(patch.n[*k], q) * dot(patch.n[*k], r) > 1e-4 });
        let exact = (0..nu * nv).filter(odd).count() * 50 < nu * nv;
        let mut n: Vec<V3> = (0..nu * nv).map(|k| { let [[l, r], [d, u]] = next(k); cross(sub(p[r], p[l]), sub(p[u], p[d])) }).collect();
        let left = n.iter().zip(&patch.n).map(|(a, b)| dot(*a, *b)).sum::<f64>() >= 0.0;
        if exact { n.copy_from_slice(&patch.n[..nu * nv]); }
        else { for (a, b) in n.iter_mut().zip(&patch.n) {
            let m = mul(norm(*a), if left { 1.0 } else { -1.0 });
            // On the inside of a sharp bend a limb folds into itself and turns inside out. Its own normal knows better.
            *a = if len(*a) < 1e-12 || patch.spine.is_some() && dot(m, *b) < 0.25 { *b } else { m };
        } }
        // A row that is a single point faces away from the row next to it
        for (j, next) in [(0, 1), (nv - 1, nv - 2)] { if point(j) { let out = sub(p[j * nu], mid(next)); if len(out) > 1e-9 { n[j * nu..(j + 1) * nu].fill(norm(out)); } } }
        let f = p.iter().zip(&n).map(|(p, n)| dot(*n, norm(sub(eye, *p)))).collect();
        let lid = [(0, 1), (nv - 1, nv - 2)].map(|(j, next)| {
            if patch.spine.is_none() || !wrap[0] || wrap[1] || point(j) { return None; }
            let c = mid(j);
            Some(dot(norm(sub(c, mid(next))), norm(sub(eye, c))))
        });
        Some(Grid { p, nu, nv, n, f, exact, wrap, lid, left })
    }
    /// How far apart the points are around here, and how much of that is a bend
    fn cell(&self, i: usize, j: usize) -> [f64; 2] {
        let k = j * self.nu + i;
        let next = [if i + 1 < self.nu { k + 1 } else { k - 1 }, if j + 1 < self.nv { k + self.nu } else { k - self.nu }];
        let [a, b] = next.map(|o| { let l = len(sub(self.p[o], self.p[k])); [l, l * (4.0 * len(sub(self.n[o], self.n[k]))).min(1.0)] });
        [a[0].max(b[0]), a[1].max(b[1])]
    }
    /// Between two neighbors on the grid. The surface is round between them, unless they belong to a sharp edge.
    fn between(&self, a: [usize; 2], b: [usize; 2], t: f64) -> Point {
        let (ka, kb) = (a[1] * self.nu + a[0], b[1] * self.nu + b[0]);
        let (p, q, m, n) = (self.p[ka], self.p[kb], self.n[ka], self.n[kb]);
        let mut at = mix3(p, q, t);
        if dot(m, n) > 0.75 {
            let (d, s) = (sub(q, p), 1.0 - t);
            at = sub(at, add(mul(m, dot(d, m) * t * s * s), mul(n, -dot(d, n) * t * t * s)));
        }
        let uv = |k: usize, n: usize| mix(a[k] as f64, b[k] as f64, t) / (n - 1) as f64;
        let (one, two) = (self.cell(a[0], a[1]), self.cell(b[0], b[1]));
        let [cell, round] = [0, 1].map(|k| mix(one[k], two[k], t));
        Point { p: at, uv: [uv(0, self.nu), uv(1, self.nv)], n: norm(mix3(m, n, t)), r: 0.0, cell, round, joint: 0.6 * round, turn: false, face: 1.0 }
    }

    /// Where the surface turns away: the sign of f changes. Marching squares, with every piece of line running so that the near side is on its left.
    fn contours(&self) -> Vec<Raw> {
        let (nu, nv) = (self.nu, self.nv);
        // Rows of cells, with the lids as one more row before and after
        let lids = [self.lid[0].is_some() as usize, self.lid[1].is_some() as usize];
        let rows = nv + lids[0] + lids[1];
        let f = |i: usize, j: usize| -> f64 {
            if j < lids[0] { return self.lid[0].unwrap_or(0.0); }
            if j - lids[0] >= nv { return self.lid[1].unwrap_or(0.0); }
            self.f[(j - lids[0]) * nu + i]
        };
        let col = |i: usize| if self.wrap[0] { i % (nu - 1) } else { i };
        let row = |j: usize| if self.wrap[1] { j % (rows - 1) } else { j };
        // An edge of the grid is 2 * its first point, + 1 if it goes to the next row
        let flat = |i: usize, j: usize| 2 * (row(j) * nu + col(i));
        let up = |i: usize, j: usize| flat(i, j) + 1;
        let mut next = vec![usize::MAX; 2 * nu * rows];
        let mut fed = vec![false; 2 * nu * rows];
        for j in 0..rows - 1 { for i in 0..nu - 1 {
            let v = [f(i, j), f(i + 1, j), f(i + 1, j + 1), f(i, j + 1)];
            let on = v.map(|x| x >= 0.0);
            if on.iter().all(|o| *o == on[0]) { continue; }
            // Around the cell counterclockwise. A line enters where the sign goes from + to -, and leaves where it comes back, because then + is on its left.
            let edge = [flat(i, j), up(i + 1, j), flat(i, j + 1), up(i, j)];
            let ins: Vec<usize> = (0..4).filter(|k| on[*k] && !on[(k + 1) % 4]).collect();
            let outs: Vec<usize> = (0..4).filter(|k| !on[*k] && on[(k + 1) % 4]).collect();
            for a in &ins {
                // With two lines in one cell the middle says which corners belong together
                let b = if outs.len() == 1 { outs[0] } else { let far = v.iter().sum::<f64>() >= 0.0; (a + if far { 1 } else { 3 }) % 4 };
                next[edge[*a]] = edge[b];
                fed[edge[b]] = true;
            }
        } }
        let point = |e: usize| -> Point {
            let (i, j) = (e / 2 % nu, e / 2 / nu);
            let (a, b) = if e % 2 == 0 { ([i, j], [i + 1, j]) } else { ([i, j], [i, j + 1]) };
            // The edge between a lid and the last row is the rim itself. If the body goes on behind the lid, in a foot or a hand, there is no rim to see.
            let rim = |j: usize| { let q = self.between([i, j], [i, j], 0.0); Point { joint: 0.75 * len(sub(q.p, self.p[j * nu + (i + (nu - 1) / 2) % (nu - 1)])), ..q } };
            if a[1] < lids[0] { return rim(0); }
            if b[1] - lids[0] >= nv { return rim(nv - 1); }
            let (fa, fb) = (f(a[0], a[1]), f(b[0], b[1]));
            Point { turn: true, ..self.between([a[0], a[1] - lids[0]], [b[0], b[1] - lids[0]], if fa == fb { 0.5 } else { clamp01(fa / (fa - fb)) }) }
        };
        let side = |e: usize| -> u8 { let (i, j) = (e / 2 % nu, e / 2 / nu); if e % 2 == 0 { if j == 0 { 1 } else { 2 } } else if i == 0 { 3 } else { 4 } };
        let mut out = Vec::new();
        let mut done = vec![false; next.len()];
        // First the lines that start at a border, then the rings
        let starts = (0..next.len()).filter(|e| !fed[*e]).chain((0..next.len()).filter(|e| fed[*e])).filter(|e| next[*e] != usize::MAX).collect::<Vec<_>>();
        for s in starts {
            if done[s] { continue; }
            let (mut e, mut line) = (s, Vec::new());
            while e != usize::MAX && !done[e] { done[e] = true; line.push(e); e = next[e]; }
            let closed = e == s;
            let sides = if closed { [0, 0] } else { [side(s), side(line[line.len() - 1])] };
            // A ring starts at its lowest v, which stays put while the ring moves
            if closed { let low = (0..line.len()).min_by_key(|k| (line[*k] / 2 / nu, line[*k] / 2 % nu)).unwrap_or(0); line.rotate_left(low); }
            let mut spots: Vec<Point> = line.into_iter().map(point).collect();
            let sides = if self.left { sides } else { spots.reverse(); [sides[1], sides[0]] };
            out.push(Raw { kind: Kind::Contour, sides, closed, spots });
        }
        out
    }
    /// Where the patch ends in the open: not where it has grown together, shrunk to a point, or has a lid
    fn borders(&self) -> Vec<Raw> {
        let (nu, nv) = (self.nu, self.nv);
        let at = |i: usize, j: usize| self.between([i, j], [i, j], 0.0);
        let wide = |j: usize| (1..nu).any(|i| len(sub(self.p[j * nu], self.p[j * nu + i])) > 1e-6);
        let mut out = Vec::new();
        let mut add = |sides: [u8; 2], closed: bool, mut spots: Vec<Point>| { if !self.left { spots.reverse(); } out.push(Raw { kind: Kind::Border, sides, closed, spots }) };
        if self.wrap[0] {
            for (j, side) in [(0, 1), (nv - 1, 2)] {
                if self.wrap[1] || self.lid[side as usize - 1].is_some() || !wide(j) { continue; }
                let mut ring: Vec<Point> = (0..nu - 1).map(|i| at(i, j)).collect();
                if j > 0 { ring.reverse(); }
                add([side, side], true, ring);
            }
        } else if self.wrap[1] {
            for (i, side) in [(0, 3), (nu - 1, 4)] {
                let mut ring: Vec<Point> = (0..nv - 1).map(|j| at(i, j)).collect();
                if i == 0 { ring.reverse(); }
                add([side, side], true, ring);
            }
        } else {
            // One ring around the whole sheet, counterclockwise
            let ring = (0..nu - 1).map(|i| at(i, 0)).chain((0..nv - 1).map(|j| at(nu - 1, j))).chain((1..nu).rev().map(|i| at(i, nv - 1))).chain((1..nv).rev().map(|j| at(0, j))).collect();
            add([1, 1], true, ring);
        }
        out
    }
    /// Hard parts are rounded a little at their edges. Where that takes no room compared to the whole part, it is a line, in the middle of the rounding.
    /// On both sides of it the surface has to be much flatter. The pointed end of something soft is as round, but it gets there slowly.
    fn creases(&self) -> Vec<Raw> {
        if !self.exact { return vec![]; }
        // How large it is, however it is turned
        let mid = mul(self.p.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / self.p.len() as f64);
        let small = 0.12 * self.p.iter().map(|p| len(sub(*p, mid))).fold(0.0, f64::max);
        let mut out = Vec::new();
        // Roundings between columns, with lines that run down, and roundings between rows, with lines that run along
        for (way, steps, along) in [(0, self.nu, self.nv), (1, self.nv, self.nu)] {
            let at = |s: usize, l: usize| if way == 0 { [s, l] } else { [l, s] };
            let k = |s: usize, l: usize| { let [i, j] = at(s, l); j * self.nu + i };
            let round = |s: usize, l: usize, by: f64| { let turn = len(sub(self.n[k(s, l)], self.n[k(s + 1, l)])); turn > 0.1 && len(sub(self.p[k(s, l)], self.p[k(s + 1, l)])) < by * turn };
            let sharp = |s: usize| (0..along).any(|l| round(s, l, small));
            let mut from = 0;
            while from + 1 < steps {
                if !sharp(from) { from += 1; continue; }
                let to = (from + 1..steps - 1).find(|s| !sharp(*s)).unwrap_or(steps - 1);
                let sides = [way as u8, from as u8];
                // What is round all the way is a rod
                if !(self.wrap[way] && from == 0 && to == steps - 1) {
                    let beside = [if from > 0 { Some(from - 1) } else { self.wrap[way].then_some(steps - 2) }, if to < steps - 1 { Some(to) } else { self.wrap[way].then_some(0) }];
                    let edge = |l: usize| dot(self.n[k(from, l)], self.n[k(to, l)]) < 0.77 && beside.iter().all(|s| s.is_some_and(|s| !round(s, l, 3.0 * small)));
                    let point = |l: usize| {
                        let (a, b) = ((from + to) / 2, (from + to).div_ceil(2));
                        let n = norm(add(self.n[k(from, l)], self.n[k(to, l)]));
                        Point { n, face: smooth(0.0, 0.08, self.f[k(from, l)].min(self.f[k(to, l)])), ..self.between(at(a, l), at(b, l), 0.5) }
                    };
                    if self.wrap[1 - way] && (0..along).all(edge) { out.push(Raw { kind: Kind::Crease, sides, closed: true, spots: (0..along - 1).map(point).collect() }); }
                    else { for l in (0..along).collect::<Vec<_>>().split(|l| !edge(*l)).filter(|l| l.len() > 1) { out.push(Raw { kind: Kind::Crease, sides, closed: false, spots: l.iter().map(|l| point(*l)).collect() }); } }
                }
                from = to;
            }
        }
        out
    }
}

/// Onto the picture, cut where it passes the lens, with points in even steps. Each comes with the `cell`, `round` and `joint` of its [`Point`].
fn place(closed: bool, raw: Vec<Point>, view: &View, ruler: &Ruler) -> Vec<(bool, Vec<(Spot, [f64; 3])>)> {
    let mut pts: Vec<(Point, V3)> = raw.into_iter().map(|q| (q, view.px(q.p))).collect();
    let good = |q: &(Point, V3)| q.1[2] > NEAR && q.1[0].is_finite() && q.1[0].abs() < 2e4 && q.1[1].abs() < 2e4;
    let mut lines: Vec<(bool, Vec<(Point, V3)>)> = Vec::new();
    if pts.iter().all(good) { if closed { if let Some(f) = pts.first().copied() { pts.push(f); } } lines.push((closed, pts)); }
    else {
        if closed { let cut = pts.iter().position(|q| !good(q)).unwrap_or(0); pts.rotate_left(cut); }
        for part in pts.split(|q| !good(q)) { lines.push((false, part.to_vec())); }
    }
    let mut out = Vec::new();
    for (closed, l) in lines {
        let mut long = vec![0.0; l.len()];
        for i in 1..l.len() { long[i] = long[i - 1] + gap([l[i - 1].1[0], l[i - 1].1[1]], [l[i].1[0], l[i].1[1]]); }
        let all = long.last().copied().unwrap_or(0.0);
        if l.len() < 2 || all < 1.0 * view.k { continue; }
        let n = ((all / (STEP * view.k)).round() as usize).clamp(if closed { 4 } else { 2 }, 4000);
        // The way the line runs through each point, as a curve. A real corner stays one.
        let m = l.len();
        let xy = |i: usize| [l[i].1[0], l[i].1[1]];
        let slope = |a: usize, b: usize| { let d = (long[b] - long[a]).max(1e-9); [(xy(b)[0] - xy(a)[0]) / d, (xy(b)[1] - xy(a)[1]) / d] };
        let way: Vec<[P; 2]> = (0..m).map(|i| {
            let (before, after) = (if i > 0 { slope(i - 1, i) } else if closed { slope(m - 2, m - 1) } else { slope(0, 1) }, if i + 1 < m { slope(i, i + 1) } else if closed { slope(0, 1) } else { slope(m - 2, m - 1) });
            let bend = (before[0] * after[1] - before[1] * after[0]).atan2(before[0] * after[0] + before[1] * after[1]).abs();
            // The nearer neighbor knows more about the way through this point
            let (d0, d1) = (if i > 0 { long[i] - long[i - 1] } else { long[m - 1] - long[m - 2] }, if i + 1 < m { long[i + 1] - long[i] } else { long[1] - long[0] });
            // A long side that meets a short one is straight up to there: that is how hard parts are rounded at their corners
            let (part, uneven) = (d0 / (d0 + d1).max(1e-9), d0.max(d1) / d0.min(d1).max(1e-9));
            let sharp = smooth(0.6, 1.0, bend).max(smooth(2.0, 4.0, uneven));
            let mean = [mix(before[0], after[0], part), mix(before[1], after[1], part)];
            // The picture of a normal is square to its contour. That is exact even where a long side meets a short one, and the neighbors would bend both.
            let unit = |v: P| { let l = v[0].hypot(v[1]).max(1e-9); [v[0] / l, v[1] / l] };
            let (flat, along) = (unit([dot(l[i].0.n, view.cam.u), dot(l[i].0.n, view.cam.r)]), unit(mean));
            let same = flat[0] * along[0] + flat[1] * along[1];
            let sure = if l[i].0.turn { smooth(0.6, 0.85, same.abs()) } else { 0.0 };
            [before, after].map(|w| [0, 1].map(|k| mix(mix(mean[k], w[k], sharp), flat[k] * same.signum(), sure)))
        }).collect();
        let mut i = 0;
        let spots = (0..if closed { n } else { n + 1 }).map(|k| {
            let want = all * k as f64 / n as f64;
            while i + 2 < m && long[i + 1] < want { i += 1; }
            let d = long[i + 1] - long[i];
            let t = if d > 0.0 { clamp01((want - long[i]) / d) } else { 0.0 };
            let ((a, pa), (b, pb), s) = (&l[i], &l[i + 1], 1.0 - t);
            let at = [0, 1].map(|c| pa[c] * s * s * (1.0 + 2.0 * t) + pb[c] * t * t * (1.0 + 2.0 * s) + d * t * s * (way[i][1][c] * s - way[i + 1][0][c] * t));
            // Where the grid is sewn together, 1 and 0 are the same place
            let uv = [0, 1].map(|k| { let mut to = b.uv[k]; if (to - a.uv[k]).abs() > 0.5 { to += if to < a.uv[k] { 1.0 } else { -1.0 }; } mix(a.uv[k], to, t).rem_euclid(1.0 + 1e-9) });
            (Spot { p: mix3(a.p, b.p, t), uv, at, z: mix(pa[2], pb[2], t), n: norm(mix3(a.n, b.n, t)), place: ruler.at(uv[0], uv[1]), r: mix(a.r, b.r, t), seen: mix(a.face, b.face, t), near: 0.0 }, [mix(a.cell, b.cell, t), mix(a.round, b.round, t), a.joint.min(b.joint)])
        }).collect();
        out.push((closed, spots));
    }
    out
}

/// Work out what can be seen of a line, and how much of it there is around each point
fn look(s: &mut [(Spot, [f64; 3])], closed: bool, kind: Kind, who: u32, grown: bool, view: &View, map: Option<&Map>) {
    let n = s.len();
    if n == 0 { return; }
    let k = view.k;
    let at = |i: isize| if closed { i.rem_euclid(n as isize) as usize } else { i.clamp(0, n as isize - 1) as usize };
    if let Some(map) = map {
        let seen: Vec<f64> = (0..n).map(|i| {
            let (q, [cell, round, joint]) = &s[i];
            let (a, b) = (s[at(i as isize - 1)].0.at, s[at(i as isize + 1)].0.at);
            let l = gap(a, b).max(1e-9);
            let (w, r) = ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]);
            // A contour is judged by what is just outside of it, since inside there is always its own body. Everything else by what is right there.
            let taps: [[f64; 2]; 5] = if kind == Kind::Contour { [[0.0, 1.5], [0.0, 2.5], [0.0, 3.5], [-2.5, 2.5], [2.5, 2.5]] } else { [[0.0, 0.0], [0.0, -1.5], [0.0, 1.5], [-2.5, 0.0], [2.5, 0.0]] };
            let taps = if grown && kind == Kind::Contour { taps.map(|t| [t[0], t[1] + 1.5]) } else { taps };
            // How much nearer something may be without hiding the line: the patch itself, another part of the same body, the ground, anything else
            let few = 0.25 * round + 0.002 * q.z;
            let (own, body, other) = match kind { Kind::Spine => (1.4 * q.r + 0.01, 1.1 * q.r, 1.1 * q.r), Kind::Border | Kind::Crease => (cell.max(0.004 * q.z), few + 0.4 * round, few), Kind::Seam => (cell.max(0.004 * q.z), few + joint, few + joint), _ => (if grown { -cell.max(*joint) } else { cell.max(0.004 * q.z) }, -joint, few) };
            // Seen from low down, the ground just below a line is much nearer than the line that rests on it
            let steep = (view.cam.eye[1] - q.p[1]).abs() / len(sub(view.cam.eye, q.p)).max(1e-9);
            let ground = other + (5.0 * k * q.z / view.foc / steep.max(0.03)).min(0.6);
            let open = |t: &[f64; 2]| -> f64 {
                let p = [q.at[0] + (w[0] * t[0] + r[0] * t[1]) * k, q.at[1] + (w[1] * t[0] + r[1] * t[1]) * k];
                // Beyond the picture nobody knows, and nobody sees it either
                map.at(p).map_or(1.0, |(there, far)| (far > q.z - if there == who { own } else if there >> 16 == who >> 16 { body } else if there >> 28 == 1 { ground } else { other }) as u8 as f64)
            };
            taps.iter().map(open).sum::<f64>() / 5.0
        }).collect();
        for (i, q) in s.iter_mut().enumerate() {
            let sum: f64 = [(-2, 1.0), (-1, 2.0), (0, 3.0), (1, 2.0), (2, 1.0)].iter().map(|(d, w)| w * seen[at(i as isize + d)]).sum();
            // Two wrong taps out of five are noise, and a line that is hidden stays hidden right next to an open spot
            q.0.seen *= smooth(0.35, 0.85, sum / 9.0);
        }
    }
    let step = if n > 1 { gap(s[0].0.at, s[1].0.at).max(gap(s[n / 2].0.at, s[at(n as isize / 2 + 1)].0.at)) / k } else { 0.0 };
    let reach = if step > 0.0 { (AROUND / step).round() as isize } else { 0 };
    // The sum over a window that slides along the line
    let whole = closed && 2 * reach + 1 >= n as isize;
    let value = |i: isize| if closed || (0..n as isize).contains(&i) { s[at(i)].0.seen * step } else { 0.0 };
    let total: f64 = s.iter().map(|q| q.0.seen * step).sum();
    let mut near = Vec::with_capacity(n);
    let mut sum: f64 = if whole { total } else { (-reach..=reach).map(value).sum() };
    for i in 0..n as isize { near.push(sum.min(2.0 * AROUND)); if !whole { sum += value(i + reach + 1) - value(i - reach); } }
    for (q, x) in s.iter_mut().zip(near) { q.0.near = x.max(0.0); }
}
