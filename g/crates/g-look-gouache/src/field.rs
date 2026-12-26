//! The hill: broad strokes for the ground, then every blade of grass as one flick of a thin brush, and flowers.
use crate::{body::Group, ground, stroke::*};
use arveni::model::Amount;
use g_core::*;

/// A point on the hill, its own random numbers, and how lush it is there
struct Spot { p: V3, n: V3, r: [f64; 3], lush: f64, /** how high grass stands there */ high: f64 }
pub struct Field { /** on open ground */ sweeps: Vec<Fixed>, ground: Vec<Spot>, grass: Vec<Spot>, flowers: Vec<Spot> }

pub fn plan(stage: &dyn Stage, shot: usize) -> Field {
    let i = shot as i64;
    let place = &stage.film().place;
    let spread = |n, seed, near, far| -> Vec<Spot> {
        stage.scatter(shot, n, seed + i, near, far).into_iter().map(|[x, z, a, b, c]| Spot { p: [x, stage.height(x, z), z], n: stage.ground_normal(x, z), r: [a, b, c], lush: 0.5 + 0.5 * fbm(x * 0.55, z * 0.55, 2.0), high: stage.grows(x, z) }).collect()
    };
    let grown = |mut all: Vec<Spot>| { all.retain(|s| s.high > 0.0); all };
    let some = match place.flowers { Amount::None => 0, Amount::Few => 210, Amount::Some => 420, Amount::Many => 1050 };
    Field {
        sweeps: ground::plan(stage, shot), ground: if ground::open(stage) { vec![] } else { spread(15000, 31, 1.4, 46.0) }, grass: grown(spread(74000, 61, 1.7, 44.0)),
        flowers: grown(spread(some, 97, 2.6, 30.0)).into_iter().filter(|f| noise(f.p[0] * 0.5, f.p[2] * 0.5, 8.0) > -0.05 && !stage.trees().iter().any(|t| (f.p[0] - t.base[0]).hypot(f.p[2] - t.base[2]) < t.trunk_r * 3.2)).collect(),
    }
}

/// Bodies press the grass down, and it is kept short in front of them so they can be seen
fn room(stage: &dyn Stage, state: &State, p: V3) -> f64 {
    let toward = |a: &Actor| { let d = sub(state.cam.eye, a.root); let l = d[0].hypot(d[2]).max(1e-6); [a.root[0] + d[0] / l * 0.5 * a.scale, a.root[2] + d[2] / l * 0.5 * a.scale] };
    state.actors.iter().fold(stage.trample(state, p[0], p[2]), |k, a| { let c = toward(a); k * (1.0 - 0.55 * (-((p[0] - c[0]).powi(2) + (p[2] - c[1]).powi(2)) / (1.7 * a.scale.powi(2)).max(0.05)).exp()) })
}

pub fn lay(f: &Field, stage: &dyn Stage, state: &State, sight: &Sight, groups: &[Group], pile: &mut Pile) {
    let (cam, t, wind, grass, open) = (&state.cam, state.t, stage.wind_dir(), Mesh::code(Mat::Grass, 0), ground::open(stage));
    let tall = if stage.film().place.long_grass { 1.0 } else { 0.46 };
    for (depth, s) in &f.sweeps { pile.put(*depth, *s); }
    ground::shade(stage, state, pile);
    pile.lay(&f.ground, |_, g| {
        let Some(z) = sight.sees(g.p, 1.2) else { return [None] };
        let face = dot(g.n, norm(sub(cam.eye, g.p)));
        if z < 0.6 || face < 0.1 { return [None]; } // edge-on ground is the grass's job
        let a = g.r[0] * 0.9 - 0.45 + 0.5 * noise(g.p[0] * 0.3, g.p[2] * 0.3, 0.0);
        let s = 0.1 * z.powf(0.72) * (0.7 + g.r[1] * 0.7);
        [Some((AT_GROUND + z, Stroke::new(g.p, grass, norm([a.cos(), 0.0, a.sin()]), s * 3.4, g.n, s * clamp(face * 2.2, 0.2, 1.0), g.r[2]).tone((g.r[1] - 0.5) * 0.16 - 0.24)))]
    });
    pile.lay(&f.grass, |k, g| {
        // Where most of the ground is broad strokes, a tuft is a few flicks of a larger brush, and stubble is not worth a touch
        if open && k % 3 > 0 { return [None]; }
        let (more, show) = if open { ([2.2, 1.7], smooth(0.25, 0.5, g.high)) } else { ([1.0; 2], 1.0) };
        let Some(z) = sight.sees(g.p, 0.7) else { return [None] };
        if z < 1.1 || show < 0.02 { return [None]; }
        let w = stage.wind_at(g.p, t);
        let (up, close) = (room(stage, state, g.p), smooth(0.6, 5.2, z)); // blades right in front of the camera would hide everything
        // Pressed grass lies down every which way. It does not get shorter, or the ground would look like scales.
        let (lie, bend) = (1.0 - up, 0.22 + w * 0.95);
        let h = g.high * tall * (0.12 + 0.27 * g.r[0] * (0.45 + g.lush)) * (1.0 + z * 0.018) * (0.5 + 0.5 * up) * close * more[0];
        let d = norm([(g.r[1] - 0.5) * (0.75 + 2.6 * lie) + wind[0] * bend, 1.0 - 0.8 * lie, (g.r[2] - 0.5) * (0.6 + 2.6 * lie) + wind[2] * bend]);
        let mid = add(g.p, [d[0] * h * 0.5, d[1] * h * 0.45, d[2] * h * 0.5]);
        let tone = (g.lush - 0.5) * 0.62 + (g.r[1] - 0.5) * 0.24 + w * 0.08 - 0.23;
        [Some((beside(groups, sight, g.p, z), Stroke::new(mid, grass, d, h * 1.15, g.n, (0.02 + 0.016 * g.r[1]) * (1.0 + z * 0.075) * (1.0 - 0.45 * lie) * (0.35 + 0.65 * tall) * (0.3 + 0.7 * close) * more[1], g.r[2]).tone(tone).alpha(show * if open { smooth(1.8, 3.6, z) } else { 1.0 }).with(RIGGER, g.r[0])))]
    });
    pile.lay(&f.flowers, |_, f| {
        let h = (0.5 + 0.5 * tall) * (0.2 + 0.16 * f.r[0]) * room(stage, state, f.p);
        let w = stage.wind_at(f.p, t);
        let p = add(f.p, [wind[0] * w * h * 0.7, h, wind[2] * w * h * 0.7]);
        let Some(z) = sight.sees(p, 0.2).filter(|z| *z > 2.0) else { return [None; 6] };
        let depth = beside(groups, sight, f.p, z) - 0.3; // a flower cut up by the blades right before it looks like litter
        let big = 1.0 + z * 0.03;
        // Each flower looks its own way, so we see it more or less from the side
        let (turn, open, light) = (f.r[1] * TAU, 0.45 + 0.5 * f.r[2], [-0.5, 0.8, 0.4]);
        let (e1, e2) = (add(mul(cam.r, turn.cos()), mul(cam.u, turn.sin())), mul(add(mul(cam.r, -turn.sin()), mul(cam.u, turn.cos())), open));
        std::array::from_fn(|k| Some((depth, if k < 5 {
            let a = (k as f64 + 0.35 * hash(k as i64, (f.r[0] * 1e6) as i64)) / 5.0 * TAU;
            let d = add(mul(e1, a.cos()), mul(e2, a.sin()));
            let long = len(d);
            Stroke::new(mad(p, d, 0.026 * big), Mesh::code(Mat::Flower, 0), norm(d), (0.02 + 0.036 * long) * big, light, (0.03 + 0.014 * open) * big, clamp01(f.r[2] + k as f64 * 0.01)).tone(0.42 - 0.09 * k as f64 * f.r[2]).with(FILBERT, (k % 3) as f64 / 3.0)
        } else {
            Stroke::new(p, Mesh::code(Mat::Iris, 0), norm(e1), 0.026 * big, mul(cam.f, -1.0), 0.022 * big, f.r[2]).tone(0.15).with(FILBERT, f.r[0])
        })))
    });
}

/// Grass around a body is either in front of it or behind it. The body goes down in one go, so blades have to choose a side.
fn beside(groups: &[Group], sight: &Sight, p: V3, z: f64) -> f64 {
    let mut depth = z;
    for g in groups { if let Some(front) = g.front(sight, p, z) { depth = if z < front { depth.min(g.depth - 0.02) } else { depth.max(g.depth + 0.1) }; } }
    depth
}
