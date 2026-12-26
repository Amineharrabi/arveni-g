//! Ground where nothing grows: sand, snow, level land, and the flat color of a place that is nothing.
//! There is no blade to hide behind here, so the strokes are the picture. A painter doesn't fill such ground evenly:
//! a brush is loaded once and pulled a few times side by side, large patches first, and the small touches stay together
//! in a few places while the rest is left alone. All of it is planned once per shot and stays where it was put.
use crate::stroke::*;
use g_core::*;

/// Is there open ground here? Only a green hill has none.
pub fn open(stage: &dyn Stage) -> bool {
    let land = &stage.film().place.land;
    (land.form, land.of) != (arveni::model::LandForm::Hill, arveni::model::Cover::Grass)
}

/// The paints on the palette besides the plain one. They are as light as it is, only their hue is another. The shader mixes them.
#[derive(Clone, Copy)]
enum Paint { Plain, Warm, Cool, Rose, Green, /** goes down first and shows between the others */ Under, /** the shadow close to whoever touches the ground */ Shade }

/// Which side of a dune this is. Strokes stop where one side ends.
pub const BROAD: usize = 1;
pub const STEEP: usize = 2;
fn side(n: V3, stage: &dyn Stage) -> usize { if stage.film().place.land.form == arveni::model::LandForm::Dunes && n[1] < 0.91 { STEEP } else { BROAD } }

/// The ground as triangles that say which part of it they are, for the picture that tells strokes where to stop
pub fn parts(stage: &dyn Stage) -> Vec<[f32; 4]> {
    if !open(stage) || stage.plain().is_some() || stage.film().place.page.is_some() { return Vec::new(); }
    let hill = stage.hill();
    let mut out = Vec::with_capacity((hill.nu - 1) * (hill.nv - 1) * 6);
    for j in 0..hill.nv - 1 { for i in 0..hill.nu - 1 {
        let c = [0, 1, hill.nu + 1, hill.nu].map(|k| j * hill.nu + i + k);
        for t in [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] {
            let n = cross(sub(hill.p[t[1]], hill.p[t[0]]), sub(hill.p[t[2]], hill.p[t[0]]));
            let who = mark(0, side(norm(if n[1] < 0.0 { mul(n, -1.0) } else { n }), stage)) as f32;
            out.extend(t.map(|k| { let p = f3(hill.p[k]); [p[0], p[1], p[2], who] }));
        }
    } }
    out
}

/// One size of brush: its width in pixels of a picture 1080 high, how much longer the stroke is, and how many are pulled side by side
struct Round { wide: f64, long: f64, together: [usize; 2], count: usize, /** how much of the ground is left out, -1 none to 1 all */ rest: f64 }

pub fn plan(stage: &dyn Stage, shot: usize) -> Vec<Fixed> {
    if !open(stage) || stage.film().place.page.is_some() { return Vec::new(); }
    if stage.plain().is_some() { return sheet(stage, shot); }
    let (film, seed) = (stage.film(), stage.film().seed as i64 * 31 + shot as i64);
    let shift = film.seed as f64 * 13.7;
    let cams: Vec<&Cam> = stage.cams(shot).iter().step_by(6).collect();
    let mut out = Vec::new();
    let rounds = [
        Round { wide: 78.0, long: 4.6, together: [2, 4], count: 1500, rest: -1.0 },
        Round { wide: 44.0, long: 5.8, together: [3, 6], count: 1100, rest: -0.05 },
        Round { wide: 19.0, long: 7.0, together: [3, 6], count: 1500, rest: 0.2 },
    ];
    for (nth, round) in rounds.iter().enumerate() {
        let mut r = Rng::new(seed * 7 + nth as i64);
        for [x, z, a, b, c] in stage.scatter(shot, round.count, 1231 + seed * 3 + nth as i64, 0.7, 46.0) {
            // Busy and quiet places are the same for all rounds
            if fbm(x * 0.16 + shift, z * 0.16, 3.0) + 0.35 * (a - 0.5) < round.rest { continue; }
            let p = [x, stage.height(x, z), z];
            let n = stage.ground_normal(x, z);
            let dir = way(stage, p, n, shift, a);
            let Some((px, room, seen)) = near(&cams, p, n, dir) else { continue };
            let wide = (round.wide * (0.7 + 0.6 * b)).min(room).max(3.0) / px;
            let long = wide * round.long * (0.75 + 0.6 * c) * smooth(90.0, 8.0, wide * px).mul_add(1.1, 1.0) / seen.max(0.45);
            let across = norm(cross(n, dir));
            let paint = match nth { 0 if c < 0.45 => Paint::Under, _ => mixed(x, z, shift, r.next()) };
            let (tone, of) = ((r.next() - 0.5) * 0.12, side(n, stage));
            let together = round.together[0] + (r.next() * (round.together[1] - round.together[0] + 1) as f64) as usize;
            let paint_seed = r.next();
            for k in 0..together {
                // Side by side, each a little behind the last, and always the same brush with less and less on it
                let (step, late) = (k as f64 - (together - 1) as f64 * 0.5, (r.next() - 0.5) * 0.5);
                let q = mad(mad(p, across, step * wide * 0.8), dir, late * long);
                let q = [q[0], stage.height(q[0], q[2]), q[2]];
                let m = stage.ground_normal(q[0], q[2]);
                if side(m, stage) != of { continue; }
                let d = norm(mad(mad(dir, across, (r.next() - 0.5) * 0.16), m, -dot(dir, m)));
                let mut s = Stroke::new(q, Mesh::code(Mat::Grass, paint as u8), d, long * (0.8 + 0.4 * r.next()), m, wide, paint_seed).tone(tone - 0.012 * k as f64);
                s.brush = (r.next() * 8.0).floor() as f32;
                out.push((AT_GROUND - 1000.0 * nth as f64, s.of(mark(0, of))));
            }
        }
    }
    ripples(stage, shot, seed, shift, &cams, &mut out);
    // Farther ones first within a round, seen from the middle of the shot. Fixed, or strokes would change places while the camera moves.
    let eye = cams.get(cams.len() / 2).map_or([0.0; 3], |c| c.eye);
    for (depth, s) in &mut out { *depth += len(sub(s.p.map(f64::from), eye)); }
    out
}

/// Pixels per meter where a point looks largest, how wide a stroke may be there, and how much we see of the length of one that runs along `dir`.
/// Strokes that lie down toward the horizon have to get thinner with it. None if no camera of the shot sees it.
fn near(cams: &[&Cam], p: V3, n: V3, dir: V3) -> Option<(f64, f64, f64)> {
    cams.iter().filter_map(|c| {
        let (z, d) = (c.depth(p), len(sub(p, c.eye)));
        let px = c.s * 540.0 / z.max(0.4);
        (z > 0.2).then(|| (px, 0.3 * c.s * 540.0 * dot(n, norm(sub(c.eye, p))).abs().max(0.02) * (d / z).min(1.5), dot(dir, c.r).hypot(dot(dir, c.u))))
    }).max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Which way the brush goes: down where sand slides, along the slope where it lies, and on level land across the picture,
/// but in some places toward us, the way the wind drew its waves. That is what gives flat land its depth.
fn way(stage: &dyn Stage, p: V3, n: V3, shift: f64, chance: f64) -> V3 {
    let down = [n[0], 0.0, n[2]];
    let steep = len(down);
    let turn = 0.7 * noise(p[0] * 0.13 + shift, p[2] * 0.13, 5.0) + 0.5 * (chance - 0.5);
    let flat = if side(n, stage) == STEEP && chance < 0.25 { [-n[2], 0.0, n[0]] } else if side(n, stage) == STEEP { rotate(norm(down), [0.0, 1.0, 0.0], 0.8 * turn) } else {
        let along = stage.ripples().map_or([0.0, 0.0, 1.0], |r| norm([-r.across[2], 0.0, r.across[0]]));
        let level = if noise(p[0] * 0.21 + shift, p[2] * 0.21, 9.0) > 0.22 { along } else { [turn.cos(), 0.0, turn.sin()] };
        if steep < 0.03 { level } else {
            let mut side = norm([-down[2], 0.0, down[0]]);
            if dot(side, level) < 0.0 { side = mul(side, -1.0); }
            rotate(norm(mix3(level, side, smooth(0.03, 0.12, steep))), [0.0, 1.0, 0.0], 0.5 * turn)
        }
    };
    norm(mad(flat, n, -dot(flat, n)))
}

/// Which paint lies on the brush. Neighbors take from the same corner of the palette.
fn mixed(x: f64, z: f64, shift: f64, chance: f64) -> Paint {
    let warm = noise(x * 0.12 + shift, z * 0.2, 21.0) + 0.6 * (chance - 0.5);
    if warm > 0.4 { Paint::Warm } else if warm > 0.24 { Paint::Rose } else if warm < -0.46 { Paint::Green } else if warm < -0.2 { Paint::Cool } else { Paint::Plain }
}

/// Waves in sand and snow: single pulls of a thin brush along their crests, light on one side and dark on the other. Only in some places.
fn ripples(stage: &dyn Stage, shot: usize, seed: i64, shift: f64, cams: &[&Cam], out: &mut Vec<Fixed>) {
    let Some(waves) = stage.ripples() else { return };
    for [x, z, a, b, c] in stage.scatter(shot, 2600, 977 + seed, 0.8, 13.0) {
        if fbm(x * 0.3 + shift, z * 0.3, 14.0) < 0.14 + 0.2 * (a - 0.5) { continue; }
        // Onto the nearest crest
        let (mut x, mut z) = (x, z);
        let crest = waves.phase(x, z).round();
        let steep = |x: f64, z: f64| { let e = 0.01; [(waves.phase(x + e, z) - waves.phase(x - e, z)) / (2.0 * e), (waves.phase(x, z + e) - waves.phase(x, z - e)) / (2.0 * e)] };
        for _ in 0..4 { let g = steep(x, z); let k = (waves.phase(x, z) - crest) / (g[0] * g[0] + g[1] * g[1]).max(1e-6); (x, z) = (x - g[0] * k, z - g[1] * k); }
        let (p, n) = ([x, stage.height(x, z), z], stage.ground_normal(x, z));
        if side(n, stage) == STEEP { continue; }
        let g = steep(x, z);
        let dir = norm([-g[1], 0.0, g[0]]);
        let Some((px, room, _)) = near(cams, p, n, dir) else { continue };
        let show = waves.strength(cams.iter().map(|c| len(sub(p, c.eye))).fold(f64::MAX, f64::min));
        if show < 0.05 { continue; }
        let up = norm([g[0], 0.0, g[1]]);
        let wide = (11.0 * (0.5 + b)).min(room).min(0.32 * waves.long * px) / px;
        let long = (0.5 + 0.9 * c) * waves.long.max(0.25) * 2.6;
        for (tone, off) in [(-0.13, 0.2), (0.1, -0.08)] {
            let q = mad(p, up, off * waves.long);
            let q = [q[0], stage.height(q[0], q[2]), q[2]];
            let s = Stroke::new(q, Mesh::code(Mat::Grass, if tone < 0.0 { Paint::Cool } else { Paint::Warm } as u8), norm(mad(dir, n, -dot(dir, n))), long, n, wide, hash((a * 1e6) as i64, 3)).tone(tone * show).alpha(0.4 + 0.6 * show);
            out.push((AT_GROUND - 3000.0, s.with(RIGGER, c).of(mark(0, BROAD))));
        }
    }
}

/// A place that is nothing is a sheet of paint: one color, laid with the broadest brush there is. It hangs in the world behind and
/// under everybody like a paper roll behind a stage, so that feet don't slide over it when the camera moves.
fn sheet(stage: &dyn Stage, shot: usize) -> Vec<Fixed> {
    let cams: Vec<&Cam> = stage.cams(shot).iter().step_by(6).collect();
    if cams.is_empty() { return Vec::new(); }
    let seed = stage.film().seed as i64 * 31 + shot as i64;
    let mut r = Rng::new(seed);
    let mut out = Vec::new();
    for (nth, round) in [
        Round { wide: 190.0, long: 4.2, together: [2, 4], count: 260, rest: -1.0 },
        Round { wide: 110.0, long: 5.0, together: [2, 5], count: 150, rest: -0.1 },
        Round { wide: 46.0, long: 6.0, together: [2, 4], count: 110, rest: 0.1 },
    ].iter().enumerate() {
        for _ in 0..round.count {
            let cam = cams[((r.next() * cams.len() as f64) as usize).min(cams.len() - 1)];
            let (x, y) = (r.next() * 2.4 - 1.2, r.next() * 2.4 - 1.2);
            // Where this line of sight meets the floor, or the wall some way behind whoever we look at
            let wall = len(sub(cam.target, cam.eye)).max(1.0) * 1.7;
            let d = norm(sub(cam.unproject(x, y, 1.0), cam.eye));
            let far = if d[1] < -1e-3 { (cam.eye[1] / -d[1]).min(wall) } else { wall };
            let p = mad(cam.eye, d, far.max(0.6));
            let px = cam.s * 540.0 / cam.depth(p).max(0.4);
            let sweep = fbm(x * 1.1 + seed as f64 * 0.37, y * 1.1, 3.0);
            if sweep + 0.3 * (r.next() - 0.5) < round.rest { continue; }
            // Mostly slanting the way an arm swings, in some corners the other way
            let turn = 0.45 + 1.1 * noise(x * 0.8, y * 0.8, seed as f64 * 0.71) + 0.3 * (r.next() - 0.5);
            let (dir, across) = (add(mul(cam.r, turn.cos()), mul(cam.u, turn.sin())), add(mul(cam.r, -turn.sin()), mul(cam.u, turn.cos())));
            let (wide, long) = (round.wide * (0.7 + 0.6 * r.next()) / px, round.wide * round.long * (0.75 + 0.6 * r.next()) / px);
            let paint = [Paint::Plain, Paint::Warm, Paint::Cool, Paint::Plain, Paint::Rose][(r.next() * 5.0) as usize % 5];
            let (tone, paint_seed) = ((r.next() - 0.5) * 2.0, r.next());
            for k in 0..round.together[0] + (r.next() * (round.together[1] - round.together[0] + 1) as f64) as usize {
                let q = mad(mad(p, across, (k as f64 - 1.0) * wide * 0.82), dir, (r.next() - 0.5) * 0.4 * long);
                let mut s = Stroke::new(q, Mesh::code(Mat::Grass, paint as u8), dir, long * (0.8 + 0.4 * r.next()), mul(cam.f, -1.0), wide, paint_seed).tone(tone);
                s.brush = (r.next() * 8.0).floor() as f32;
                out.push((AT_GROUND - 1000.0 * nth as f64 - out.len() as f64 * 0.01, s.of(mark(0, BROAD))));
            }
        }
    }
    out
}

/// The dark close to whoever touches the ground, in short pulls to and fro: without it feet would float over strokes this broad.
/// These strokes lie all around, always at the same places, and come out where something is near. In a place that is nothing the shader knows
/// the shadow and shows those it falls on.
pub fn shade(stage: &dyn Stage, state: &State, pile: &mut Pile) {
    if !open(stage) { return; }
    let plain = stage.plain().is_some();
    let things = state.actors.iter().map(|a| (&a.patches, a.scale)).chain(state.props.iter().map(|h| (&h.patches, h.scale)));
    for (nth, (patches, scale)) in things.enumerate() {
        let (cell, reach) = (0.11 * clamp(scale, 0.3, 2.0), if plain { 0.45 } else { 0.1 });
        let mut near = std::collections::BTreeMap::<(i64, i64), f64>::new();
        for p in patches.iter().flat_map(|p| p.p.iter().step_by(3)) {
            let high = (p[1] - stage.height(p[0], p[2])).max(0.0);
            if high > reach { continue; }
            let (i, j) = ((p[0] / cell).round() as i64, (p[2] / cell).round() as i64);
            for di in -2..=2 { for dj in -2..=2 {
                let far = ((i + di) as f64 * cell - p[0]).hypot((j + dj) as f64 * cell - p[2]) / cell;
                let close = if plain { 1.0 } else { smooth(1.9, 0.4, far) * smooth(reach, 0.3 * reach, high) };
                if close > 0.02 { let c = near.entry((j + dj, i + di)).or_default(); *c = c.max(close); }
            } }
        }
        for ((j, i), close) in near {
            let [a, b, c, d] = [1, 2, 3, 4].map(|k| hash(i * 7919 + k + nth as i64 * 104729, j));
            let (x, z) = ((i as f64 + a - 0.5) * cell, (j as f64 + b - 0.5) * cell);
            let (n, turn) = (stage.ground_normal(x, z), 0.12 + 0.3 * (c - 0.5));
            let dir = [turn.cos(), 0.0, -turn.sin()];
            let (long, wide) = if plain { (2.7 + 2.7 * d, 0.45 + 0.45 * b) } else { (2.2 + 1.8 * d, 0.4 + 0.3 * b) };
            let mut s = Stroke::new([x, stage.height(x, z), z], Mesh::code(Mat::Grass, Paint::Shade as u8), norm(mad(dir, n, -dot(dir, n))), long * cell, n, wide * cell, c);
            s.brush = (a * 8.0).floor() as f32;
            let s = if plain { s.tone(d * 2.0 - 1.0) } else { s.tone(-0.2 + 0.08 * d).alpha(0.9 * close) };
            pile.put(AT_GROUND - 5000.0, s.of(mark(0, side(n, stage))));
        }
    }
}
