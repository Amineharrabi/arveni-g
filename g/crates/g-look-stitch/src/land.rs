//! The ground stays cloth. A line for every crest, grass in threes, a few flowers, and darning where a shadow falls.
use crate::{sew::*, thread::*, yarn::Yarn};
use arveni::model::{Amount, Cover, LandForm};
use g_core::*;
use g_draw::{trace, Facts, Kind, Ruler, View, Who, P};

/// Where something was put when the shot began. It stays there.
#[derive(Clone, Copy)]
struct Root { p: V3, r: [f64; 3], grows: f64 }
pub struct Bed { grass: Vec<Root>, flowers: Vec<Root>, seeds: Vec<Root>, /** a place on the ground from which the rows of darning are counted, and how far it was when the shot began */ knot: (V3, f64), /** where the camera began, and its pixels for a radian */ eye: V3, foc: f64 }

/// Stitches with how far away they are. Those from far away are sewn first.
pub type Pile = Vec<(f64, Stitch)>;

/// Those that keep their distance from each other as the shot begins, in pixels to the side and up. A low lens would push rows of them into one bar.
fn apart(all: Vec<Root>, view: &View, x: f64, y: f64) -> Vec<Root> {
    let (x, y) = (x * view.k, y * view.k);
    let mut taken: std::collections::HashMap<(i64, i64), Vec<P>> = Default::default();
    all.into_iter().filter(|q| {
        let p = view.at(q.p);
        if !p[0].is_finite() { return true; }
        let (i, j) = ((p[0] / x).floor() as i64, (p[1] / y).floor() as i64);
        let free = (-1..=1).all(|a| (-1..=1).all(|b| taken.get(&(i + a, j + b)).is_none_or(|t| t.iter().all(|o| ((o[0] - p[0]) / x).hypot((o[1] - p[1]) / y) > 1.0))));
        if free { taken.entry((i, j)).or_default().push(p); }
        free
    }).collect()
}

impl Bed {
    pub fn new(stage: &dyn Stage, first: &State, view: &View) -> Bed {
        let shot = first.shot;
        let spread = |n: usize, seed: i64, near: f64, far: f64| -> Vec<Root> {
            stage.scatter(shot, n, seed, near, far).into_iter().map(|[x, z, a, b, c]| Root { p: [x, stage.height(x, z), z], r: [a, b, c], grows: stage.grows(x, z) })
                .filter(|q| !stage.trees().iter().any(|t| (q.p[0] - t.base[0]).hypot(q.p[2] - t.base[2]) < 1.1 * t.trunk_r)).collect()
        };
        let place = &stage.film().place;
        let bare = stage.plain().is_some() || place.page.is_some();
        let grassy = stage.cover() == Cover::Grass && !bare;
        // A tuft is three stitches, so these are 500 to 900
        let tufts = if place.long_grass { 300 } else { 210 };
        let grass = if grassy { spread(tufts * 2, 61, 1.1, 34.0).into_iter().filter(|q| q.grows > 0.06 && q.r[0] < 0.35 + 0.65 * q.grows + 0.5 * noise(q.p[0] * 0.35, q.p[2] * 0.35, 2.0)).take(tufts).collect() } else { vec![] };
        let some = match place.flowers { Amount::None => 0, Amount::Few => 26, Amount::Some => 55, Amount::Many => 110 };
        let flowers = if grassy { spread(some * 3, 97, 2.2, 20.0).into_iter().filter(|q| q.grows > 0.1 && noise(q.p[0] * 0.5, q.p[2] * 0.5, 8.0) > -0.1).take(some).collect() } else { vec![] };
        let seeds = if bare || grassy { vec![] } else { apart(spread(if stage.cover() == Cover::Snow { 1500 } else { 900 }, 143, 1.0, 40.0), view, 26.0, 11.0) };
        let knot = first.actors.get(first.focus).map_or([0.0; 3], |a| a.root);
        Bed { grass, flowers, seeds, knot: (knot, first.cam.depth(knot).max(0.3)), eye: first.cam.eye, foc: view.foc }
    }
}

/// Lines of the land itself: where the hill turns away from us, and the horizon of a plain
pub fn crests(hand: &Hand, facts: &Facts, yarn: &Yarn, pile: &mut Pile) {
    let (stage, v, k) = (facts.stage, &hand.view, hand.k);
    // A plain has no crest, only its horizon
    if stage.film().place.land.form == LandForm::Flat { return; }
    let me = Who::Ground.code(0);
    let long = |c: &g_draw::Chain| c.long;
    for c in trace(stage.hill(), me, None, v, &Ruler::default(), None).iter().filter(|c| matches!(c.kind, Kind::Contour) && long(c) > 60.0) {
        for run in c.runs() {
            let path = Path::new(run.spots.iter().map(|s| s.at).collect());
            let far_ = |s: f64| { let (i, _) = path.place(s); run.spots[i].z };
            stem(&path, 11.0 * k, 0.9 * k, yarn.soil[0], 4001, |_| 4.6 * k, |s, id| {
                let z = far_(((id - 4001 * 1009) as f64 + 0.95) * 11.0 * k);
                // Right on the edge every second pixel is sky, so whatever stands behind it does not count
                if let Some(s) = hand.clip(s, |p, _| hand.seen.at(p).is_none_or(|s| s.who >> 28 == 0 || s.far > z - 0.4)) { pile.push((z + 0.1, hand.alive(s, id))); }
            });
        }
    }
}

/// Grass, flowers and whatever else lies on the ground, far to near
pub fn growth(hand: &Hand, stage: &dyn Stage, state: &State, bed: &Bed, yarn: &Yarn, pile: &mut Pile) {
    let (v, k) = (&hand.view, hand.k);
    let wind = stage.wind_dir();
    let lean = dot(wind, v.cam.r);
    let place = &stage.film().place;
    let on = |p: &V3| p[0].is_finite() && p[0] > -30.0 * k && p[0] < v.w + 30.0 * k && p[1] > -30.0 * k && p[1] < v.h + 60.0 * k;
    // It grows on what can be seen, not behind the crest and not behind a body
    let open = |z: f64| move |p: P, _: f64| hand.seen.at(p).is_none_or(|s| s.who >> 28 <= 1 || s.who >> 28 == 3 && s.far > z - 0.1 || s.far > z + 0.05);
    let rooted = |p: V3| hand.seen.at([p[0], p[1] + 1.0]).is_none_or(|s| s.who >> 28 == 0 || s.far > p[2] - 0.12 - 0.05 * p[2]);
    for (n, q) in bed.grass.iter().enumerate() {
        let a = v.px(q.p);
        if !on(&a) || !rooted(a) { continue; }
        let seed = 700_000 + n as i64 * 3;
        let tall = if place.long_grass { 0.34 } else { 0.2 } * mix(0.7, 1.3, q.r[1]) * (0.4 + 0.6 * q.grows) * mix(0.35, 1.0, stage.trample(state, q.p[0], q.p[2]));
        let l = clamp(tall * v.unit(a[2]), 9.0 * k, LONG * k);
        let blow = stage.wind_at(q.p, state.t) * lean;
        let dark = hand.seen.at([a[0], a[1]]).is_some_and(|s| s.dark && s.who >> 28 == 1);
        let patch = noise(q.p[0] * 0.22 + 3.0, q.p[2] * 0.3, 4.0) + 0.7 * (q.r[2] - 0.5);
        let ink = yarn.soil[if dark || patch < 0.0 { 0 } else { 1 }];
        let wide = clamp(0.012 * v.unit(a[2]), THIN * k, 4.4 * k);
        // No tuft looks like the next one: some are wide open, some lean, and the tallest blade is not always in the middle
        let (open_, lead) = (mix(0.22, 0.50, hash(seed, 8)), (hash(seed, 9) * 3.0) as i64);
        for i in 0..3 {
            let way = (i as f64 - 1.0) * open_ + (hash(seed, 10) - 0.5) * 0.4 + (hash(seed + i, 2) - 0.5) * 0.2 + 0.5 * blow;
            let l = l * if i == lead { 1.0 } else { mix(0.55, 0.85, hash(seed + i, 3)) };
            let (from, tip) = ([a[0] + (i as f64 - 1.0) * 1.6 * k, a[1]], [a[0] + (i as f64 - 1.0) * 1.6 * k + way.sin() * l, a[1] - way.cos() * l]);
            if let Some(s) = hand.clip(Stitch { bow: 0.06 * l * way.signum(), ..Stitch::new(from, tip, wide, ink) }, open(a[2])) { pile.push((a[2], hand.alive(s, seed + i))); }
        }
    }
    let petals = [yarn.cream, yarn.metal, yarn.water];
    for (n, q) in bed.flowers.iter().enumerate() {
        let a = v.px(q.p);
        if !on(&a) || !rooted(a) { continue; }
        let seed = 900_000 + n as i64 * 16;
        let u = v.unit(a[2]);
        let (r, high) = (clamp(0.055 * mix(0.8, 1.25, q.r[1]) * u, 5.0 * k, 17.0 * k), clamp(0.30 * mix(0.7, 1.2, q.r[2]) * u, 9.0 * k, 1.4 * LONG * k) * mix(0.4, 1.0, stage.trample(state, q.p[0], q.p[2])));
        let sway = (0.35 * stage.wind_at(q.p, state.t) * lean + 0.2 * (q.r[0] - 0.5)) * high;
        let c = [a[0] + sway, a[1] - high];
        if !open(a[2])(c, 0.0) { continue; }
        let front = a[2] - 0.02;
        let mut put = |s: Stitch| pile.push((front, s));
        shorten(Stitch { bow: 0.12 * sway, ..Stitch::new([a[0], a[1]], c, THIN * k, yarn.leaf[0]) }, LONG * k, seed, |s, id| if let Some(s) = hand.clip(s, open(a[2])) { put(hand.alive(s, id)); });
        let ink = petals[(noise(q.p[0] * 0.4, q.p[2] * 0.4, 21.0) * 2.4 + 1.5 + 0.6 * (q.r[0] - 0.5)).clamp(0.0, 2.0) as usize];
        // Five loops, or five short stitches where a loop would clot
        for i in 0..5 {
            let t = (i as f64 + q.r[0]) / 5.0 * TAU;
            let tip = [c[0] + t.cos() * r, c[1] + t.sin() * r * 0.86];
            let from = along(c, tip, 0.18);
            if r > 9.0 * k { for s in [-1.0, 1.0] { put(hand.alive(Stitch { bow: s * 0.24 * r, ..Stitch::new(from, tip, THIN * k, ink) }, seed + i * 2 + (s > 0.0) as i64)); } }
            else { put(hand.alive(Stitch::new(from, tip, clamp(0.55 * r, THIN * k, THICK * k), ink), seed + i * 2)); }
        }
        put(Stitch::knot(c, clamp(0.62 * r, 4.0 * k, 9.0 * k), if ink == yarn.metal { yarn.wood } else { yarn.metal }));
    }
    let ripples = stage.ripples();
    let hill = place.land.form != LandForm::Flat;
    for (n, q) in bed.seeds.iter().enumerate() {
        let a = v.px(q.p);
        if !on(&a) || !rooted(a) { continue; }
        let seed = 1_100_000 + n as i64 * 4;
        let normal = stage.ground_normal(q.p[0], q.p[2]);
        let deep = stage.dark(q.p[0], q.p[2]).max(if hill { smooth(0.55, 0.15, dot(normal, hand.key)) } else { 0.0 });
        let u = v.unit(a[2]);
        // Ground that turns from the light is sewn down its slope with the dark thread, the rest stays open
        let steep = norm([normal[0], 0.0, normal[2]]);
        let mut push = |from: V3, d: V3, meters: f64, wide: f64, ink: V3, id: i64| {
            let at = |s: f64| { let (x, z) = (from[0] + d[0] * s, from[2] + d[2] * s); v.px([x, stage.height(x, z), z]) };
            let (p, m, r) = (at(-0.5 * meters), at(0.0), at(0.5 * meters));
            if [p, m, r].iter().any(|p| !p[0].is_finite()) { return; }
            let l = far([p[0], p[1]], [r[0], r[1]]);
            if l < 3.0 * k { return; }
            // Never shorter than a needle can sew it, never longer than one stitch
            let to = clamp(l, 7.0 * k, LONG * k) / l;
            let c = [m[0], m[1]];
            let s = Stitch::new(along(c, [p[0], p[1]], to), along(c, [r[0], r[1]], to), wide, ink);
            if let Some(s) = hand.clip(s, |p, _| rooted([p[0], p[1], a[2]]) && open(a[2])(p, 0.0)) { pile.push((a[2] + 0.05, hand.alive(s, id))); }
        };
        if deep > 0.3 && q.r[0] < deep && len(steep) > 0.5 { push(q.p, steep, 34.0 * k / u, THIN * k * 1.1, yarn.soil[0], seed); }
        else if let Some(r) = ripples {
            let strong = r.strength(a[2]);
            // Snow is mostly white, and white is what lies between its waves
            if q.r[0] < strong * if stage.cover() == Cover::Snow { 0.45 } else { 1.0 } {
                // Move it onto the crest next to it, and sew along that
                let (mut x, z) = (q.p[0], q.p[2]);
                let phase = r.phase(x, z).round();
                for _ in 0..4 { x += (phase - r.phase(x, z)) * r.long / r.across[0]; }
                let e = 0.05;
                let (dx, dz) = (r.phase(x + e, z) - r.phase(x - e, z), r.phase(x, z + e) - r.phase(x, z - e));
                push([x, 0.0, z], norm([-dz, 0.0, dx]), 30.0 * k / u, THIN * k * 1.1, yarn.soil[if stage.cover() == Cover::Snow { 0 } else { (q.r[1] < 0.35) as usize }], seed);
            } else if stage.cover() == Cover::Snow { if q.r[2] < 0.8 { pile.push((a[2] + 0.05, Stitch::knot([a[0], a[1]], clamp(0.035 * u, 4.2 * k, 8.0 * k), yarn.soil[1]))); } }
            else if q.r[2] < 0.35 { let s = Stitch::new([a[0] - 3.0 * k, a[1]], [a[0] + 3.0 * k, a[1] - 1.5 * k], THIN * k, yarn.soil[(q.r[1] < 0.35) as usize]); pile.push((a[2] + 0.05, hand.alive(s, seed))); }
        }
    }
}

/// Rows of running stitch over a green hill, all along at one distance from where the camera began. They rise and fall with it, and that is all that shows its form.
pub fn folds(hand: &Hand, stage: &dyn Stage, bed: &Bed, yarn: &Yarn, pile: &mut Pile) {
    if stage.cover() != Cover::Grass { return; }
    let (v, k) = (&hand.view, hand.k);
    let all = 27.0 * k / bed.foc;
    // How far below the horizon a row was as the shot began
    let down = |d: f64| { let (s, c) = v.yaw.sin_cos(); let (x, z) = (bed.eye[0] + s * d, bed.eye[2] - c * d); (bed.eye[1] - stage.height(x, z)) / d * bed.foc };
    let mut last = f64::MAX;
    for row in 0..9i64 {
        let from = 3.2 * 1.42f64.powi(row as i32);
        let here = down(from);
        if (last - here).abs() < 26.0 * k { continue; }
        last = here;
        for i in ((v.yaw - v.half - 0.25) / all).floor() as i64..=((v.yaw + v.half + 0.25) / all).ceil() as i64 {
            let az = i as f64 * all;
            // They come and go
            if noise(az * 5.0, row as f64 * 3.1, 14.0) < 0.05 { continue; }
            let at = |az: f64| { let d = from * (1.0 + 0.14 * noise(az * 2.2, row as f64 * 7.3, 5.0)); let (x, z) = (bed.eye[0] + az.sin() * d, bed.eye[2] - az.cos() * d); v.px([x, stage.height(x, z), z]) };
            let (a, b) = (at(az), at(az + 0.60 * all));
            if !(a[0].is_finite() && b[0].is_finite()) { continue; }
            let id = 1_300_000 + row * 8192 + i;
            let s = Stitch { arch: 0.25, ..Stitch::new([a[0], a[1]], [b[0], b[1]], THIN * k, yarn.soil[1]) };
            if s.long() > LONG * k { continue; }
            if let Some(s) = hand.clip(s, |p, _| hand.seen.at(p).is_none_or(|s| s.who >> 28 == 1 && !s.dark && s.far > a[2] - 0.15 - 0.04 * a[2])) { pile.push((a[2] + 0.2, hand.alive(s, id))); }
        }
    }
}

/// Rows of darning where the ground lies in shadow. They are counted from one place on the ground, so they stay on it while the camera moves.
pub fn darning(hand: &Hand, bed: &Bed, yarn: &Yarn, pile: &mut Pile) {
    let (v, k) = (&hand.view, hand.k);
    let o = v.px(bed.knot.0);
    let grow = if o[0].is_finite() { clamp(bed.knot.1 / o[2], 0.65, 1.6) } else { 1.0 };
    let o = if o[0].is_finite() { [o[0], o[1]] } else { [0.5 * v.w, 0.5 * v.h] };
    let (gap, on, off) = (7.0 * k * grow, 15.0 * k * grow, 5.0 * k * grow);
    let (from, to) = (((-o[1]) / gap).floor() as i64, ((v.h - o[1]) / gap).ceil() as i64);
    let open = |p: P, _: f64| hand.seen.at(p).is_some_and(|s| s.dark && s.who >> 28 == 1);
    for row in from..=to {
        let y = o[1] + row as f64 * gap;
        let shift = if row & 1 == 0 { 0.0 } else { 0.5 * (on + off) } + (hash(row, 7) - 0.5) * 0.3 * on;
        let (a, b) = (((-o[0] - shift) / (on + off)).floor() as i64, ((v.w - o[0] - shift) / (on + off)).ceil() as i64);
        for i in a..=b {
            let x = o[0] + shift + i as f64 * (on + off);
            let id = 1_500_000 + row * 4096 + i;
            // The mask is asked first at three places, which is much quicker than following every stitch
            if ![0.1, 0.5, 0.9].iter().any(|t| open([x + t * on, y], 0.0)) { continue; }
            let s = Stitch { arch: 0.2, ..Stitch::new([x, y + (hash(id, 1) - 0.5) * k], [x + on, y + (hash(id, 2) - 0.5) * k], THIN * k, yarn.shade) };
            if let Some(s) = hand.clip(s, open).filter(|s| s.long() > 4.0 * k) { pile.push((hand.seen.at(s.at(0.5)).map_or(0.0, |s| s.far) + 0.3, hand.alive(s, id))); }
        }
    }
}
