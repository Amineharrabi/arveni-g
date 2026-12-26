//! Ground that is no green hill: plains, dunes, sand and snow. The sheets are cut where the light ends, so the dark side of a dune is a
//! darker sheet that lies below, and so is every shadow. Snow is thick white card.
use crate::place::Scene;
use crate::stack::*;
use crate::view::*;
use arveni::model::{Cover, LandForm};
use g_core::*;
use rayon::prelude::*;

/// A piece of the ground, in the world
pub type Tri = [V3; 3];
/// One strip of such ground
pub struct Slab {
    /// Which of two papers it is cut from
    pub odd: bool,
    /// All that any camera of the shot sees of it, from far to near, and if it lies in the light. Nearer ground covers what is behind it.
    pub land: Vec<(Tri, bool)>,
    /// None of it lies in the light
    pub dark: bool,
    pub waves: Vec<Wave>,
}

/// A line that wind pressed into the ground: where it runs, how wide it is there from 0 to 1, and if it lies in the dark
pub struct Wave { pub line: Vec<(V3, f64)>, pub dark: bool }

/// Open ground is a few large sheets. With a line across every other meter it would be a map. A strip stays where somebody stands
/// behind it, where fog hangs, and where enough ground has come together. `fog`: how far away it hangs.
pub fn join(stage: &dyn Stage, plan: &mut Strips, seen: &[Seen], fog: &[f64]) {
    let (v, h) = (plan.open, plan.open.h);
    let high = |plan: &Strips, r: &Row| [-0.6, 0.0, 0.6].map(|s: f64| v.at(plan.ground(stage, r.d, plan.beside(v.cam.eye) + (s * v.half).tan() * r.d))[1]).iter().map(|y| if y.is_finite() { y.min(1.2 * h) } else { 1.2 * h }).sum::<f64>() / 3.0;
    let hides = |plan: &Strips, r: &Row, v: &View, x: f64, d: f64, wide: f64| {
        let (ex, ez) = (plan.beside(v.cam.eye), plan.along(v.cam.eye));
        // A step that covers less than the soles does not count
        let foot = v.at(plan.ground(stage, d, x))[1] - 0.12 * wide * v.unit(d - ez);
        [-0.6, 0.0, 0.6].iter().any(|s| { let x = x + s * wide; let at = r.edge(x); at < d && at > ez + 0.5 && v.at(plan.ground(stage, at, ex + (x - ex) * (at - ez) / (d - ez)))[1] < foot })
    };
    let hung: Vec<usize> = fog.iter().filter_map(|d| plan.rows.iter().rposition(|r| r.d >= *d)).collect();
    let peak = plan.rows.iter().position(|r| !r.plain).unwrap_or(0);
    let mut last = f64::MIN;
    let stay: Vec<bool> = plan.rows.iter().enumerate().map(|(i, r)| {
        let y = high(plan, r);
        let stay = i <= peak || hung.contains(&i) || y - last > h * mix(0.13, 0.3, hash(r.seed, 31))
            || seen.iter().step_by(4).any(|s| s.who.iter().any(|w| hides(plan, r, &s.view, w.0, w.1, w.2)))
            || stage.trees().iter().any(|t| hides(plan, r, &v, plan.beside(t.base), plan.along(t.base), 2.0 * t.trunk_r));
        if stay { last = y; }
        stay
    }).collect();
    let mut rows: Vec<Row> = Vec::new();
    for (r, stay) in plan.rows.drain(..).zip(stay) { match rows.last_mut() { Some(last) if !stay => (last.next, last.over) = (r.next, r.over), _ => rows.push(r) } }
    plan.rows = rows;
}

/// Straight strips would be the stripes of a flag. So each one gives way to the next here and there, and they
/// become long lenses. Their edges stay on the ground, so nobody hangs in the air or loses a foot. The deeper a strip, the longer
/// it takes to give way: an edge that runs steeply toward us would fold back on the picture.
pub fn wander(rows: &mut [Row]) {
    for r in rows {
        let (d, next, half) = (r.d, r.next, r.ridge.len() as f64 / 2.0);
        let long = (0.4 * d).max(3.2 * (d - next));
        for (j, at) in r.ridge.iter_mut().enumerate() {
            let x = (j as f64 - half) * 0.5 / long;
            let give = smooth(-0.34, 0.5, noise(x, r.seed as f64 * 1.7, 0.0) + 0.3 * noise(x * 2.7, r.seed as f64 * 0.9, 4.0));
            *at = mix(d, next, 0.86 * give);
        }
    }
}

pub fn slabs(stage: &dyn Stage, plan: &Strips, views: &[View]) -> Vec<Slab> {
    // Along the edge of a dune the light ends in many small steps. Somebody with scissors cuts one calm line.
    let run = if stage.film().place.land.form == LandForm::Dunes { stage.ripples().map_or([0.0; 3], |r| [r.across[2], 0.0, -r.across[0]]) } else { [0.0; 3] };
    let dark = |p: V3| (-3..=3).map(|k| k as f64 * 0.55).map(|k| stage.dark(p[0] + run[0] * k, p[2] + run[2] * k)).sum::<f64>() > 3.5;
    let combed = waves(stage, plan, views);
    plan.rows.par_iter().enumerate().map(|(i, row)| {
        let front = plan.rows.get(i + 1);
        // Everything that any camera of the shot sees of it, and how near it comes
        let (mut lo, mut hi, mut away) = (f64::MAX, f64::MIN, f64::MAX);
        for v in views {
            let z = row.d - plan.along(v.cam.eye);
            if z < 0.5 { continue; }
            let yaw = (v.yaw - plan.open.yaw + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
            let side = |a: f64| clamp(a, -1.35, 1.35).tan() * z + plan.beside(v.cam.eye);
            (lo, hi, away) = (lo.min(side(yaw - v.half)), hi.max(side(yaw + v.half)), away.min(z));
        }
        let mut slab = Slab { odd: i % 2 == 1, land: Vec::new(), dark: false, waves: Vec::new() };
        if lo > hi { return slab; }
        (lo, hi) = (lo.max(-90.0), hi.min(90.0));
        let step = clamp(away * 0.04, 0.12, 0.9);
        let (n, eye) = (((hi - lo) / step).ceil() as usize + 2, views.iter().map(|v| plan.along(v.cam.eye)).fold(f64::MAX, f64::min));
        let top = plan.open.cam.eye[1];
        let deep = clamp((row.d - row.next) / step, 6.0, 26.0) as usize;
        // The strip in front hides its lower end
        let place = |a: usize, b: f64| {
            let x = lo + (a as f64 - 1.0) * step;
            let (far, near) = (row.edge(x), front.map_or(eye + 0.4, |f| f.edge(x) - 0.2 - 0.06 * (f.d - eye).max(0.0)));
            plan.ground(stage, mix(far, near.min(far - 0.1), b / deep as f64), x)
        };
        // How high up on the picture ground is. The crest of a dune must be one of the points, or its edge would be a saw.
        let up = |p: V3| (p[1] - top) / (plan.along(p) - eye).max(0.1);
        let grid: Vec<(V3, bool)> = (0..=n).flat_map(|a| {
            let mut line: Vec<V3> = (0..=deep).map(|b| place(a, b as f64)).collect();
            for b in 0..=deep {
                let y = up(line[b]);
                if (b > 0 && up(line[b - 1]) > y) || (b < deep && up(line[b + 1]) >= y) { continue; }
                let (mut lo, mut hi) = ((b as f64 - 1.0).max(0.0), (b as f64 + 1.0).min(deep as f64));
                for _ in 0..12 { let (p, q) = (mix(lo, hi, 0.38), mix(lo, hi, 0.62)); if up(place(a, p)) > up(place(a, q)) { hi = q; } else { lo = p; } }
                line[b] = place(a, (lo + hi) / 2.0);
            }
            line
        }).map(|p| (p, dark(p))).collect();
        slab.dark = grid.iter().all(|g| g.1);
        // The exact place where the light ends. The edge of a dune is a line, not a slope.
        let end = |mut a: V3, mut b: V3| { for _ in 0..10 { let m = mix3(a, b, 0.5); let m = [m[0], stage.height(m[0], m[2]), m[2]]; if dark(m) { b = m; } else { a = m; } } mix3(a, b, 0.5) };
        for b in 0..deep { for a in 0..n {
            let c = [(a, b), (a + 1, b), (a + 1, b + 1), (a, b + 1)].map(|(a, b)| grid[a * (deep + 1) + b]);
            let shaded = c.iter().filter(|c| c.1).count();
            if shaded == 0 || shaded == 4 { slab.land.extend([[c[0].0, c[1].0, c[2].0], [c[0].0, c[2].0, c[3].0]].map(|t| (t, shaded == 0))); continue; }
            for side in [false, true] {
                let mut p: Vec<V3> = Vec::with_capacity(6);
                for k in 0..4 {
                    let ((x, s), (y, t)) = (c[k], c[(k + 1) % 4]);
                    if s == side { p.push(x); }
                    if s != t { p.push(if s { end(y, x) } else { end(x, y) }); }
                }
                for k in 1..p.len().saturating_sub(1) { slab.land.push(([p[0], p[k], p[k + 1]], !side)); }
            }
        } }
        // A line goes on in the next strip, one step lower
        for w in &combed {
            let within = |p: V3| { let (d, x) = (plan.along(p), plan.beside(p)); d < row.edge(x) - 0.02 && front.is_none_or(|f| d > f.edge(x) - 0.15) };
            for part in w.line.split(|q| !within(q.0)).filter(|q| q.len() > 2) { slab.waves.push(Wave { line: part.to_vec(), dark: w.dark }); }
        }
        slab
    }).collect()
}

/// The wind combs a patch here and there. All of the waves would be corduroy, and single ones are scratches.
fn waves(stage: &dyn Stage, plan: &Strips, views: &[View]) -> Vec<Wave> {
    let Some(r) = stage.ripples() else { return Vec::new() };
    let big = (r.long / 0.16).sqrt();
    let along = [r.across[2], 0.0, -r.across[0]];
    let settle = |mut p: V3, crest: f64| { for _ in 0..6 { p = mad(p, r.across, (crest - r.phase(p[0], p[2])) * r.long * 0.7); } [p[0], stage.height(p[0], p[2]), p[2]] };
    let reach = |f: &dyn Fn(&View) -> f64| views.iter().map(f).fold([f64::MAX, f64::MIN], |b, x| [b[0].min(x), b[1].max(x)]);
    let (d, x) = (reach(&|v| plan.along(v.cam.eye)), reach(&|v| plan.beside(v.cam.eye)));
    let (every, step) = (2.1 * big, 0.16 * big);
    let mut out = Vec::new();
    for a in ((x[0] - 12.0) / every).floor() as i64..=((x[1] + 12.0) / every).ceil() as i64 { for b in (d[0] / every).floor() as i64..=((d[1] + 11.0) / every).ceil() as i64 {
        let id = a * 131 + b;
        if hash(id, 613) > 0.42 { continue; }
        let mid = plan.ground(stage, (b as f64 + hash(id, 612)) * every, (a as f64 + hash(id, 611)) * every);
        let (crest, half, long) = (r.phase(mid[0], mid[2]).round(), 2 + (hash(id, 614) * 3.0) as i64, (0.5 + 0.5 * hash(id, 615)) * big);
        let dark = stage.dark(mid[0], mid[2]) > 0.5;
        for k in -half..=half {
            let q = k as f64 / (half as f64 + 0.6);
            let far = long * (1.0 - q * q).sqrt() * (0.75 + 0.5 * hash(id * 9 + k, 616));
            let n = (far / step).ceil() as i64;
            let from = mad(mad(mid, r.across, k as f64 * r.long), along, (hash(id * 9 + k, 617) - 0.5) * 0.5 * long);
            out.push(Wave { line: (-n..=n).map(|i| (settle(mad(from, along, i as f64 * step), crest + k as f64), (1.0 - (i as f64 / (n as f64 + 0.5)).powi(2)).max(0.0))).collect(), dark });
        }
    } }
    out
}

/// Where everybody's shadow falls on the ground, as flat pieces. On bare color only what is close to the ground throws one.
pub fn thrown(stage: &dyn Stage, state: &State) -> Vec<Tri> {
    let bare = stage.plain().is_some();
    let mut l = stage.shadows();
    // Where there is no ground a shadow only says who stands and who jumps: the light comes from high up, and it stays under them
    if bare { l = norm([0.4 * l[0], 0.9, 0.4 * l[2]]); }
    if l[1] < 0.02 { return Vec::new(); }
    let ground = |p: V3| stage.height(p[0], p[2]);
    let fall = |p: V3| {
        let mut q = p;
        for _ in 0..3 { let s = ((p[1] - ground(q)) / l[1]).max(0.0); q = [p[0] - l[0] * s, 0.0, p[2] - l[2] * s]; }
        [q[0], ground(q), q[2]]
    };
    let mut out = Vec::new();
    let bodies = state.actors.iter().flat_map(|a| a.patches.iter().map(move |p| (p, a.scale))).chain(state.props.iter().flat_map(|h| h.patches.iter().map(move |p| (p, h.scale))));
    for (p, size) in bodies {
        if matches!(p.piece, Piece::Eye(_) | Piece::Mouth | Piece::Spot | Piece::Inside | Piece::Wrap) || p.nu < 2 || p.nv < 2 { continue; }
        // A coarse copy is enough: a shadow has no features
        let pick = |n: usize, most: usize| { let k = (n - 1).min(most); (0..=k).map(move |i| i * (n - 1) / k).collect::<Vec<_>>() };
        let (us, vs) = (pick(p.nu, 12), pick(p.nv, 16));
        let most = if bare { 0.5 * size } else { f64::MAX };
        let spot: Vec<Option<V3>> = vs.iter().flat_map(|v| us.iter().map(move |u| v * p.nu + u)).map(|k| { let q = p.p[k]; (q[1] - ground(q) < most).then(|| fall(q)) }).collect();
        for j in 0..vs.len() - 1 { for i in 0..us.len() - 1 {
            let k = j * us.len() + i;
            if let [Some(a), Some(b), Some(c), Some(d)] = [k, k + 1, k + us.len() + 1, k + us.len()].map(|k| spot[k]) { out.extend([[a, b, c], [a, c, d]]); }
        } }
    }
    if bare { return out; }
    let side = norm([l[2], 0.0, -l[0]]);
    for (tree, pose) in stage.trees().iter().zip(&state.trees) {
        for i in 1..tree.pos.len() {
            let (j, r) = (tree.parent[i] as usize, tree.radius[i]);
            if r < 0.05 || j >= tree.pos.len() { continue; }
            let (a, b) = (fall(pose.nodes[j]), fall(pose.nodes[i]));
            let (x, y) = (mul(side, tree.radius[j]), mul(side, r));
            let c = [add(a, x), sub(a, x), sub(b, y), add(b, y)];
            out.extend([[c[0], c[1], c[2]], [c[0], c[2], c[3]]]);
        }
        for (n, lobe) in pose.lobes.iter().enumerate() {
            let rim = |i: usize| { let a = i as f64 / 26.0 * TAU; let r = lobe.r * (0.9 + 0.1 * noise(3.0 * a.cos() + 9.0, 3.0 * a.sin() + n as f64 * 3.7, 0.0)); let (s, c) = a.sin_cos(); fall(add(lobe.c, add(mul(side, c * r), [0.0, s * r, 0.0]))) };
            let mid = fall(lobe.c);
            for i in 0..26 { out.push([mid, rim(i), rim(i + 1)]); }
        }
    }
    out
}

impl Scene<'_> {
    /// The parts of a shadow that lie on ground nearer than the far edge of a strip and not hidden by the one in front of it
    pub fn shadow_on(&self, s: &mut Stack, row: Option<&Row>) {
        let (plan, v) = (self.plan, &self.view);
        let lens = plan.along(v.cam.eye) + 0.35;
        for t in self.shadows {
            let c = t.map(|p| (p, plan.along(p)));
            let far = c.iter().map(|c| c.1).fold(f64::MIN, f64::max);
            if far < lens || row.is_some_and(|r| far < r.next - 0.86 * (r.next - lens).max(0.0)) { continue; }
            // How far inside a corner is: before the edge of the strip, and before the lens
            let inside = c.map(|(p, d)| (row.map_or(f64::MAX, |r| r.edge(plan.beside(p)) - d)).min(d - lens));
            if inside.iter().all(|x| *x < 0.0) { continue; }
            if inside.iter().all(|x| *x >= 0.0) { s.tri(v.at(t[0]), v.at(t[1]), v.at(t[2])); continue; }
            let mut p: Vec<P> = Vec::with_capacity(4);
            for k in 0..3 {
                let n = (k + 1) % 3;
                if inside[k] >= 0.0 { p.push(v.at(t[k])); }
                if (inside[k] >= 0.0) != (inside[n] >= 0.0) { p.push(v.at(mix3(t[k], t[n], clamp01(inside[k] / (inside[k] - inside[n]))))); }
            }
            for k in 1..p.len().saturating_sub(1) { s.tri(p[0], p[k], p[k + 1]); }
        }
    }

    /// Everything of a strip that lies flat: its light and its dark, shadows, and the lines the wind left
    pub fn floor(&self, s: &mut Stack, i: usize, line: &[P], side: &[f64]) {
        let (v, plan, k) = (&self.view, self.plan, s.k);
        let (row, slab, Some(e)) = (&plan.rows[i], &plan.slabs[i], &self.paints.soil) else { return };
        let away = (row.d - plan.along(v.cam.eye)).max(0.7);
        // Two papers take turns. Far off all ground is the same.
        let far = smooth(12.0, 60.0, away) * 0.7;
        // Far off one sheet lies closer on the other, or its shadow would be thicker than what throws it
        let high = HIGH * clamp(9.0 / away, 0.2, 1.0);
        let [lit, dark, shadow] = [e.lit[slab.odd as usize], e.dark[slab.odd as usize], e.shadow].map(|c| mix3(c, e.far, far));
        // Thick card shows its core where it is cut
        let thick = e.core.map_or(0.0, |_| clamp(0.055 * v.unit(away) / k, 1.5, 9.0));
        if let Some(core) = e.core {
            s.ink(mix3(core, if slab.dark { dark } else { lit }, 0.25)).up(high + 2.0);
            // We see more of it here and less there, because nobody holds the knife quite upright
            let top: Vec<P> = line.iter().zip(side).map(|(p, x)| [p[0], p[1] - thick * k * clamp(0.7 + 1.3 * noise(x / (0.22 * row.d.max(1.0)), row.seed as f64, 0.0), 0.15, 1.6)]).collect();
            for (a, b) in top.windows(2).zip(line.windows(2)) { s.quad(a[0], a[1], [b[1][0], b[1][1] + 1.0], [b[0][0], b[0][1] + 1.0]); }
        }
        for (t, bright) in &slab.land {
            let [a, b, c] = t.map(|p| v.at(p));
            // What turns away from us is the far side of a crest, and hidden
            if (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0 { s.ink(if *bright { lit } else { dark }).up(if *bright { high } else { 0.0 }).tri(a, b, c); }
        }
        self.combed(s, slab, [lit, dark, shadow], high);
        s.ink(shadow).up(0.0);
        self.shadow_on(s, Some(row));
    }
    /// What the wind left. In sand a line is a crease: one side of it catches the light, the other is dark. In card it is pressed from
    /// below and has no color of its own.
    fn combed(&self, s: &mut Stack, slab: &Slab, [lit, dark, shadow]: [V3; 3], high: f64) {
        let (v, Some(e), Some(r)) = (&self.view, &self.paints.soil, self.stage.ripples()) else { return };
        for w in &slab.waves {
            let near = r.strength(v.px(w.line[w.line.len() / 2].0)[2]);
            if near < 0.05 || w.line.iter().any(|q| !(v.px(q.0)[2] > 0.5)) { continue; }
            let c = if w.dark { dark } else { lit };
            let wide = 0.075 * r.long.sqrt() * near;
            let side = |i: usize, k: f64| v.at(mad(w.line[i].0, r.across, k * wide * w.line[i].1));
            let pressed = [(c, 2.6, -1.1, 1.1)];
            let crease = [(if w.dark { mul(dark, 0.88) } else { mix3(c, shadow, 0.42) }, 0.0, 0.0, 1.0), (mix3(c, [1.0, 0.95, 0.82], 0.34), 1.5, -0.8, 0.0)];
            for &(tone, up, from, to) in if e.core.is_some() { &pressed[..] } else { &crease[..] } {
                s.ink(tone).up(if w.dark { 0.0 } else { high } + up);
                for i in 0..w.line.len() - 1 { s.quad(side(i, from), side(i + 1, from), side(i + 1, to), side(i, to)); }
            }
        }
    }

    /// Bare ground heaps up against a trunk. It is a low piece of its own that covers the cut end of the wood.
    pub fn heap(&self, st: &mut Stack, base: V3, r: f64, seed: i64) {
        let (v, plan, Some(e)) = (&self.view, self.plan, &self.paints.soil) else { return };
        let (d, x) = (plan.along(base) - 1.05 * r, plan.beside(base));
        let (high, half) = (0.07 + 0.42 * r, 0.24 + 2.6 * r);
        let Some(i) = plan.rows.iter().rposition(|r| r.d >= d) else { return };
        let at = |q: f64, y: f64| v.at(add(plan.ground(self.stage, d, x + q * half), [0.0, y, 0.0]));
        let c = (if self.stage.dark(base[0], base[2]) > 0.5 { e.dark } else { e.lit })[1 - plan.slabs[i].odd as usize];
        let line: Vec<P> = (0..=28).map(|i| { let q = i as f64 / 14.0 - 1.0; at(q, high * (1.0 - q * q).powf(1.6) * (1.0 + 0.24 * noise(q * 2.2, seed as f64, 0.0)) - 0.02) }).collect();
        let foot = at(0.0, -0.12 - 0.2 * r)[1];
        st.sheet(c, Cut { seed, gap: 6.0, warp: 0.9, dark: 0.3, pin: Some(at(0.0, 0.0)), ..Cut::default() }, |s| {
            for (i, w) in line.windows(2).enumerate() {
                // Its lower side bows out toward us
                let low = |i: usize| { let q = i as f64 / 14.0 - 1.0; mix(at(q, -0.02)[1], foot, (1.0 - q * q).max(0.0).sqrt()) };
                s.quad(w[0], w[1], [w[1][0], low(i + 1)], [w[0][0], low(i)]);
            }
        });
    }

    /// What is seen of a plain beyond the last strip: one sheet, cut along a ruler
    pub fn horizon(&self, st: &mut Stack, cut: Cut) -> bool {
        let (v, Some(e)) = (&self.view, &self.paints.soil) else { return false };
        if self.stage.film().place.land.form != LandForm::Flat || self.stage.film().place.sea { return false; }
        let line = v.sweep(0.05, |_| 0.0);
        st.sheet(e.far, Cut { seed: 50, gap: 8.0, blur: Some(8.0), warp: 0.5, dark: 0.3, ..cut }, |s| s.under(&line, v.h + 60.0 * s.k));
        // One thin band far out, or the last part of the way would be one flat color
        let eye = v.cam.eye[1] - self.stage.level();
        let band = |x: f64, d: f64| -(eye / d).atan() * (1.0 + 0.3 * noise(x * 4.0, d, 3.0));
        let [top, low] = [150.0, 66.0].map(|d| v.sweep(0.012, |az| band(az, d)));
        if eye / 66.0 * v.foc > 5.0 * st.k { st.sheet(mix3(e.far, e.dark[0], 0.3), Cut { seed: 51, gap: 3.0, warp: 0.6, dark: 0.2, ..cut }, |s| for (a, b) in top.windows(2).zip(low.windows(2)) { s.quad(a[0], a[1], b[1], b[0]); }); }
        true
    }

    /// Where there is nothing, everybody stands on one large sheet. The shadow under them is cut out of it, and a darker one shows.
    pub fn nowhere(&self, st: &mut Stack, color: V3) {
        let (w, h) = (st.w, st.h);
        let flat = Cut { gap: 0.0, dark: 0.0, warp: 0.0, boil: 0.0, jitter: 0.0, turn: 0.0, edge: 0.0, flat: 1.0, ..Cut::PLAIN };
        st.sheet(color, Cut { seed: 9, pin: Some(self.view.at(self.plan.ground(self.stage, self.plan.focus, 0.0))), ..flat }, |s| s.quad([-140.0, -140.0], [w + 140.0, -140.0], [w + 140.0, h + 140.0], [-140.0, h + 140.0]));
        if self.shadows.is_empty() { return; }
        let gray = dot(color, [0.3, 0.59, 0.11]);
        let deep = if gray > 0.25 { mix3(mul(color, 0.66), [0.24, 0.16, 0.3], 0.16) } else { mul(color, 0.45) };
        st.sheet(deep, Cut { seed: 8, relief: 7.0, warp: 1.0, boil: 0.3, jitter: 0.3, ..flat }, |s| { s.up(-5.0); self.shadow_on(s, None); });
    }

    pub fn bare(&self) -> bool { self.stage.cover() != Cover::Grass }
}
/// How far the lit sheet lies above the dark one, in pixels
const HIGH: f64 = 6.0;
