//! What is cut into the ground of a shot: tufts and flowers, the glitter on water, the edge of the land and the leaves of trees.
//! All of it is planned once for the whole shot, so nothing grows or vanishes while it plays.
use crate::{block::Blade, inks::PAPER, marks::*};
use arveni::model::{Amount, Cover, Frame, LandForm, Species, Time};
use g_core::*;
use g_draw::*;

const A: [f64; 4] = [1.0, 0.0, 0.0, 1.0];
/// So many cuts there are in the grass of a shot, at most
pub const BLADES: usize = 1600;
const EACH: usize = 5;
/// So many leaves of a crown are cut. About half of them hide behind others.
const CUTS: f64 = 900.0;

struct Tuft { x: f64, z: f64, r: [f64; 3], seed: i64 }
struct Wave { p: V3, half: f64, seed: f64, /** 1 in the path of the light */ path: f64 }
pub struct Field { pub shot: usize, tufts: Vec<Tuft>, flowers: Vec<Tuft>, waves: Vec<Wave>, /** for every tree: the part of its leaves in the light that are cut, and how much larger than real leaves are */ crowns: Vec<[f64; 2]> }

impl Field {
    pub fn new(stage: &dyn Stage, state: &State, view: &View) -> Field {
        let seed = stage.film().seed as i64;
        let first = View::new(stage.cams(state.shot).first().copied().unwrap_or(state.cam), view.w, view.h);
        // Where the lower edge of the picture meets the ground
        let near = (1..60).map(|i| 0.4 * 1.1f64.powi(i)).find(|d| { let f = norm([first.cam.f[0], 0.0, first.cam.f[2]]); let p = mad(first.cam.eye, f, *d); first.at([p[0], stage.height(p[0], p[2]), p[2]])[1] < 1.08 * first.h }).unwrap_or(2.0).min(20.0);
        // They stand together, and between them whole patches stay black
        let tufts = |n: usize, seed: i64, far: f64, bare: f64| -> Vec<Tuft> {
            let all = scatter(stage, state, 3 * n, seed, near, far.max(1.5 * near));
            let mut t: Vec<Tuft> = all.iter().enumerate().filter(|(_, p)| stage.grows(p[0], p[1]) > 0.0 && fbm(p[0] * 0.55, p[1] * 0.55, seed as f64) > 0.42 * p[3] - bare).map(|(i, p)| Tuft { x: p[0], z: p[1], r: [p[2], p[3], p[4]], seed: i as i64 }).take(n).collect();
            t.sort_by(|a, b| (b.x - first.cam.eye[0]).hypot(b.z - first.cam.eye[2]).total_cmp(&(a.x - first.cam.eye[0]).hypot(a.z - first.cam.eye[2]))); // far ones first
            t
        };
        let calm = stage.at(stage.film().shots.get(state.shot).map_or(0.0, |s| s.start));
        let crowns = stage.trees().iter().zip(&calm.trees).map(|(tree, pose)| {
            // Small leaves on a far tree would only be crumbs, so fewer and larger ones take their place
            let some = tree.leaves.iter().map(|l| l.size).sum::<f64>() / tree.leaves.len().max(1) as f64;
            let light = crown(stage, tree, pose, &first);
            let lit: f64 = (0..tree.leaves.len()).map(|i| open(light(i)[0], i)).sum();
            [(CUTS / lit.max(1.0)).min(1.0), clamp(11.0 / (some * first.unit(first.cam.depth(tree.crown).max(0.5)) / first.k).max(0.1), 1.0, 5.0)]
        }).collect();
        if stage.cover() != Cover::Grass { return Field { shot: state.shot, tufts: vec![], flowers: vec![], waves: waves(stage, state, view), crowns }; }
        let flowers = match stage.film().place.flowers { Amount::None => 0, Amount::Few => 16, Amount::Some => 44, Amount::Many => 110 };
        Field { shot: state.shot, tufts: tufts(BLADES / EACH, seed + 5, 40.0, if stage.film().place.land.form == LandForm::Hill { 0.12 } else { 0.5 }), flowers: tufts(flowers, seed + 91, 22.0, 0.3), waves: waves(stage, state, view), crowns }
    }

    /// Cuts that glitter on black water. They swell and shrink but never go out.
    pub fn water(&self, pen: &mut Pen, stage: &dyn Stage, state: &State, view: &View) {
        let (night, fog) = (stage.sky().time == Time::Night, stage.film().place.fog);
        for w in &self.waves {
            let z = view.cam.depth(w.p);
            let p = view.at(w.p);
            if z < 1.0 || !p[0].is_finite() || p[0].abs() > 3.0 * view.w { continue; }
            let swell = mix(0.4, 1.0, 0.5 + 0.5 * (TAU * (state.t / 7.0 + w.seed)).sin()) * (1.0 - fog * (1.0 - g_core::fog(fog, state.clear, z)));
            let half = w.half * view.unit(z) * mix(0.7, 1.0, swell);
            let wide = view.k * clamp(half / view.k * 0.2, 2.6, 13.0) * swell;
            let ink = if w.path > 0.5 && (night || stage.sky().behind || w.seed > 0.45) { PAPER } else { A };
            wedge(pen, [p[0] - half, p[1]], [p[0] + half, p[1]], 0.0, wide, 0.3 + 0.4 * (w.seed * 7.0).fract(), z, &nib(ink, false, Mind::Ground));
        }
    }

    /// Blades are cut out of the black one by one, and stand black where they rise above the hill
    pub fn grass(&self, pen: &mut Pen, stage: &dyn Stage, state: &State, view: &View) {
        let (k, long) = (view.k, stage.film().place.long_grass);
        let wind = stage.wind_dir();
        for t in &self.tufts {
            let foot = [t.x, stage.height(t.x, t.z), t.z];
            let z = view.cam.depth(foot);
            if z < 0.4 { continue; }
            let p = view.at(foot);
            if !p[0].is_finite() || p[0] < -0.2 * view.w || p[0] > 1.2 * view.w || p[1] > 1.4 * view.h { continue; }
            let mist = fog(stage.film().place.fog, state.clear, z);
            let size = mix(0.16, 0.34, t.r[0]) * if long { 1.35 } else { 0.85 } * stage.grows(t.x, t.z).max(0.35) * stage.trample(state, t.x, t.z);
            let tall = clamp(size * view.unit(z), 7.0 * k, 78.0 * k) * (1.0 - 0.8 * mist);
            let push = stage.wind_at(foot, state.t) * dot(wind, view.cam.r);
            // A slope that has turned away from the light has no shadows, or half a hill would be nothing but black
            let mind = if dot(stage.ground_normal(t.x, t.z), stage.sky().light) > 0.06 { Mind::Ground } else { Mind::Land };
            for i in 0..EACH as i64 {
                let h = |j| hash(t.seed * 8 + i, j);
                let fan = (i as f64 - 2.0) / 2.0 + 0.5 * (h(1) - 0.5);
                let tall = tall * mix(0.55, 1.0, h(2)) * (1.0 - 0.25 * fan * fan);
                let wide = clamp(0.13 * tall, 1.5 * k, 8.5 * k);
                let a = [p[0] + fan * (0.22 * tall + 2.0 * k), p[1]];
                let lean = 0.34 * fan + 0.55 * push + 0.12 * (h(3) - 0.5);
                let b = [a[0] + lean * tall, a[1] - tall];
                let bow = 0.12 * lean.signum() * lean.abs().min(1.0);
                // First what stays black around it, a little taller
                wedge(pen, [a[0], a[1] + 0.1 * tall], [mix(a[0], b[0], 1.12), mix(a[1], b[1], 1.12)], bow, 2.1 * wide + 2.0 * k, 0.2, z, &black(true, Mind::Land));
                if h(4) > 0.12 { wedge(pen, a, b, bow, wide, 0.3, z, &nib(A, false, mind)); }
            }
        }
        for f in &self.flowers { flower(pen, stage, state, view, f); }
    }

    /// The leaves of every tree: a black mass with a rough edge, and cuts where the light falls on it
    pub fn leaves(&self, stage: &dyn Stage, state: &State, view: &View) -> Vec<Blade> {
        let behind = if stage.sky().time == Time::Night { A } else { PAPER };
        let mut out = Vec::new();
        for ((tree, pose), [share, grow]) in stage.trees().iter().zip(&state.trees).zip(&self.crowns) {
            let every = 1.6 / (grow * grow);
            for l in &pose.lobes { for i in 0..5 {
                let a = i as f64 * 1.257 + l.index as f64;
                out.push(blade(l.c, 0.8 * l.r, [a.cos(), a.sin()], 0.62, 0.15 * l.r, behind, 1.0));
            } }
            let light = crown(stage, tree, pose, view);
            let (long, flat) = match tree.species { Species::Oak => (1.0, 0.62), Species::Birch => (1.5, 0.62), Species::Pine => (1.3, 0.3) };
            for (i, (l, p)) in tree.leaves.iter().zip(&pose.leaves).enumerate() {
                let h = |j| hash(i as i64, j);
                let (black, cut) = (h(1) < every, h(2) < *share);
                if !black && !cut { continue; }
                let turn = l.seed * 40.0 + 0.6 * pose.lobe_wind.get(l.lobe as usize).copied().unwrap_or(0.0);
                let way = match tree.species { Species::Oak => [turn.cos(), turn.sin()], Species::Birch => [turn.cos(), turn.sin() - 0.8], Species::Pine => [dot(l.n, view.cam.r), dot(l.n, view.cam.u) + 0.15] };
                let s = way[0].hypot(way[1]).max(0.05);
                let (way, size) = ([way[0] / s, way[1] / s], l.size * grow * long);
                if black { out.push(blade(*p, size, way, flat, 0.0, behind, 1.0)); }
                let [light, deep] = if cut { light(i) } else { [0.0; 2] };
                let open = open(light, i);
                // It lies before all black ones of its own mass, or they would hide it and show it again with every breath of wind
                if open > 0.02 { out.push(blade(*p, size * mix(0.6, 1.1, open), way, 0.62 * flat * open, -0.5 * size - deep, if h(4) < 0.25 { PAPER } else { A }, 0.0)); }
            }
        }
        out
    }
}
/// How much light falls on a leaf, and how far it lies behind the front of its mass. Every mass of the crown has a light side, and the upper ones have more of it.
fn crown<'t>(stage: &dyn Stage, tree: &'t Tree, pose: &'t TreePose, view: &View) -> impl Fn(usize) -> [f64; 2] + 't {
    let c = pose.lobes.iter().fold([0.0; 3], |c, l| add(c, mul(l.c, 1.0 / pose.lobes.len().max(1) as f64)));
    let r = pose.lobes.iter().map(|l| len(sub(l.c, c)) + l.r).fold(0.3, f64::max);
    let sky = stage.sky();
    let key = norm(add(if sky.behind { [0.0, 1.0, 0.0] } else { sky.key }, [0.0, 0.5, 0.0]));
    let (eye, most) = (view.cam.eye, if sky.behind { 0.7 } else { 1.0 });
    move |i| {
        let (Some(p), Some(lobe)) = (pose.leaves.get(i), tree.leaves.get(i).and_then(|l| pose.lobes.get(l.lobe as usize))) else { return [0.0; 2] };
        let (side, toward) = (norm(sub(*p, lobe.c)), norm(sub(eye, *p)));
        let light = smooth(-0.05, 0.3, dot(side, toward)) * most * (0.75 * dot(side, key) + 0.25 * (p[1] - c[1]) / r + 0.2 * dot(norm(sub(lobe.c, c)), key));
        [light, (1.1 * lobe.r - dot(sub(*p, lobe.c), toward)).max(0.0)]
    }
}
/// Each leaf has its own moment to open, and all of them together make the light
fn open(light: f64, i: usize) -> f64 { smooth(0.0, 0.2, light - 0.08 - 0.5 * hash(i as i64, 3)) }
fn blade(p: V3, half: f64, way: P, flat: f64, back: f64, ink: [f64; 4], black: f64) -> Blade {
    Blade { p: [p[0], p[1], p[2], half].map(|x| x as f32), way: [way[0], way[1], flat, back].map(|x| x as f32), ink: [ink[0], ink[1], ink[2], black].map(|x| x as f32) }
}

/// Places on the ground that the shot can see, spread evenly over the picture. None is right before the lens, where a single blade would hide everybody.
fn scatter(stage: &dyn Stage, state: &State, n: usize, seed: i64, near: f64, far: f64) -> Vec<[f64; 5]> {
    let mut r = Rng::new(seed);
    let cams = stage.cams(state.shot);
    let free = match state.frame { Frame::Low => 1.3, Frame::Over => 1.0, Frame::Long => (0.4 * len(sub(state.cam.target, state.cam.eye))).max(1.3), _ => 0.0 };
    (0..if cams.is_empty() { 0 } else { n }).filter_map(|_| {
        let c = &cams[((r.next() * cams.len() as f64) as usize).min(cams.len() - 1)];
        let d = 1.0 / mix(1.0 / near, 1.0 / far, r.next());
        let side = (r.next() * 2.0 - 1.0) * 1.15 * c.aspect / c.s * d;
        let f = norm([c.f[0], 0.0, c.f[2]]);
        let (x, z) = (c.eye[0] + f[0] * d + c.r[0] * side, c.eye[2] + f[2] * d + c.r[2] * side);
        let place = [x, z, r.next(), r.next(), r.next()];
        cams.iter().all(|c| (x - c.eye[0]).hypot(z - c.eye[2]) >= free).then_some(place)
    }).collect()
}

fn flower(pen: &mut Pen, stage: &dyn Stage, state: &State, view: &View, f: &Tuft) {
    let foot = [f.x, stage.height(f.x, f.z), f.z];
    let z = view.cam.depth(foot);
    if z < 0.8 { return; }
    let (p, k) = (view.at(foot), view.k);
    let tall = clamp(mix(0.16, 0.3, f.r[0]) * stage.trample(state, f.x, f.z) * view.unit(z), 0.0, 60.0 * k);
    let r = clamp(mix(0.028, 0.045, f.r[1]) * view.unit(z), 0.0, 15.0 * k);
    if !p[0].is_finite() || r < 1.6 * k { return; }
    let push = stage.wind_at(foot, state.t) * dot(stage.wind_dir(), view.cam.r);
    let top = [p[0] + (0.25 * (f.r[2] - 0.5) + 0.5 * push) * tall, p[1] - tall];
    wedge(pen, p, top, 0.08, 7.0 * k, 0.2, z, &black(true, Mind::Land));
    pen.line(&[Dot { z, ..Dot::new(top, 2.0 * r + 7.0 * k) }], false, &black(true, Mind::Land));
    for i in 0..5 {
        let a = (i as f64 / 5.0 + f.r[2]) * TAU;
        let to = [top[0] + r * a.cos(), top[1] + 0.8 * r * a.sin()];
        wedge(pen, top, to, 0.0, 0.95 * r, 0.65, z, &nib(PAPER, false, Mind::Land));
    }
}

/// Rows of short cuts from here to the horizon, closer together the farther away they are
fn waves(stage: &dyn Stage, state: &State, view: &View) -> Vec<Wave> {
    let mut out = Vec::new();
    if !stage.film().place.sea { return out; }
    let first = View::new(stage.cams(state.shot).first().copied().unwrap_or(state.cam), view.w, view.h);
    let (y, eye) = (stage.level(), first.cam.eye);
    let sun = stage.sky().light;
    let light = sun[0].atan2(-sun[2]);
    let drop = eye[1] - y;
    let last = stage.cams(state.shot).last().copied().unwrap_or(first.cam);
    let half = first.half + 0.5 * (last.f[0].atan2(-last.f[2]) - first.yaw).abs() + 0.15;
    // Pixels below the horizon
    let (mut deep, mut row) = (5.0 * view.k, 0);
    while deep < view.h && row < 80 {
        let dist = drop * first.foc / deep;
        let tall = clamp(0.1 * deep, 7.0 * view.k, 24.0 * view.k);
        let long = 5.0 * tall / first.foc; // radians
        let n = (half / long).ceil() as i64;
        for i in -n..=n {
            let h = |j| hash(row * 4001 + i, j + stage.film().seed as i64);
            let az = first.yaw + (i as f64 + 0.6 * (h(1) - 0.5) + if row % 2 == 0 { 0.5 } else { 0.0 }) * long * 1.25;
            let off = (az - light + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
            // The path is widest at our feet
            let path = f64::from(off.abs() < (0.035 + 0.00022 * deep / view.k) * (0.7 + 0.6 * h(2)));
            if h(3) > if path > 0.5 { 0.98 } else { 0.42 } { continue; }
            let d = dist * (1.0 + 0.3 * tall / deep * (h(4) - 0.5));
            let p = [eye[0] + az.sin() * d / (az - first.yaw).cos().max(0.2), y, eye[2] - az.cos() * d / (az - first.yaw).cos().max(0.2)];
            if stage.shore(p[0]).is_none_or(|s| p[2] > s - 1.0) { continue; }
            out.push(Wave { p, half: 0.5 * long * d * mix(0.55, 1.15, h(5)), seed: h(6), path });
        }
        deep += tall;
        row += 1;
    }
    out
}

/// The edges of the land against whatever is behind it: every place where the ground hides more ground
pub fn crest(pen: &mut Pen, stage: &dyn Stage, view: &View) {
    let form = stage.film().place.land.form;
    if form == LandForm::Nothing { return; }
    let (step, eye) = (0.008, view.cam.eye);
    let from = ((view.yaw - view.half) / step).floor() as i64;
    let to = ((view.yaw + view.half) / step).ceil() as i64;
    let mut open: Vec<Vec<(f64, V3)>> = Vec::new();
    let mut done: Vec<Vec<(f64, V3)>> = Vec::new();
    for i in from..=to {
        let (s, c) = (i as f64 * step).sin_cos();
        let (mut d, mut top, mut found) = (0.5, (f64::MIN, 0.0), Vec::new());
        let at = |d: f64| { let (x, z) = (eye[0] + s * d, eye[2] - c * d); [x, stage.height(x, z), z] };
        let slope = |d: f64| (at(d)[1] - eye[1]) / d;
        while d < 75.0 {
            let e = slope(d);
            // As soon as it falls behind the highest point so far, that point was an edge
            if e > top.0 { top = (e, d); } else if d > 1.12 * top.1 + 0.25 && top.1 > 0.0 && found.last().is_none_or(|l: &f64| top.1 > *l) { found.push(top.1); }
            d *= 1.012;
        }
        let ends: Vec<f64> = found.iter().map(|f| { let (mut a, mut b) = (f / 1.012, f * 1.012); for _ in 0..12 { let (x, y) = (mix(a, b, 0.4), mix(a, b, 0.6)); if slope(x) > slope(y) { b = y; } else { a = x; } } 0.5 * (a + b) }).collect();
        let mut next: Vec<Vec<(f64, V3)>> = Vec::new();
        for d in ends {
            let k = open.iter().position(|l| l.last().is_some_and(|l| (l.0 / d).ln().abs() < 0.16));
            let mut line = k.map(|k| open.swap_remove(k)).unwrap_or_default();
            line.push((d, at(d)));
            next.push(line);
        }
        done.append(&mut open);
        open = next;
    }
    done.append(&mut open);
    for h in stage.headlands() {
        let line: Vec<Dot> = h.ridge.iter().map(|p| { let q = view.px(*p); Dot { z: q[2], ..Dot::new([q[0], q[1]], 4.0 * view.k) } }).filter(|d| d.at[0].is_finite()).collect();
        pen.line(&line, false, &black(true, Mind::Parts));
    }
    for line in done.iter().filter(|l| l.len() > 5) {
        let n = line.len();
        let dots: Vec<Dot> = line.iter().enumerate().map(|(i, (_, p))| {
            let q = view.px(*p);
            let end = smooth(0.0, 6.0, i.min(n - 1 - i) as f64 + 0.5);
            Dot { z: q[2], ..Dot::new([q[0], q[1]], view.k * 4.6 * end) }
        }).collect();
        pen.line(&dots, false, &black(true, Mind::Parts));
    }
}
