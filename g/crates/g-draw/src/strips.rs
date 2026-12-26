//! The ground of a shot, cut into strips that stand upright across the picture, one behind the other.
//! Bodies stand between them. A look fills each strip as it likes, cuts blades out of its upper edge, or draws only that edge.
use crate::view::*;
use arveni::model::Frame;
use g_core::*;

/// One strip of hill: a sheet that stands upright across the picture
#[derive(Clone, Debug)]
pub struct Row {
    /// Meters from the shot's first camera
    pub d: f64,
    pub seed: i64,
    /// 0 far and pale, 1 near and dark
    pub hue: f64,
    /// Height of its grass and width of a blade, in meters
    pub tall: f64, pub wide: f64,
    /// Behind the crest nothing else grows
    pub plain: bool,
    /// Where the strip in front of it begins, and how high the grass is there
    pub next: f64, pub over: f64,
    /// Where the ground is highest on the picture, every half meter from left to right
    pub ridge: Vec<f64>,
}
impl Row {
    /// How far away the upper edge of the strip is at this place
    pub fn edge(&self, side: f64) -> f64 {
        let x = clamp(side * 2.0 + RIDGE as f64, 0.0, 2.0 * RIDGE as f64);
        let (i, last) = (x as usize, self.ridge.len().saturating_sub(1));
        match (self.ridge.get(i.min(last)), self.ridge.get((i + 1).min(last))) { (Some(a), Some(b)) => mix(*a, *b, x.fract()), _ => self.d }
    }
}
/// Half as many meters to either side
const RIDGE: usize = 120;

/// Where the strips of a shot stand. Decided once for the whole shot, so nothing re-cuts itself while it plays.
#[derive(Clone, Debug)]
pub struct Strips {
    pub open: View,
    /// The ground as the shot sees it: origin, away and right, all level
    pub o: V3, pub f: V3, pub r: V3,
    /// From far to near. Empty where there is no ground to draw, on a page or in a plain place.
    pub rows: Vec<Row>,
    /// How far away the subject is
    pub focus: f64,
    pub close: bool,
}
/// The upper edge of a strip as one camera sees it
pub struct Edge {
    /// What the camera sees of it, in meters to the right of the shot's origin
    pub lo: f64, pub hi: f64,
    /// How far away the strip is
    pub away: f64,
    /// Its line on the picture from left to right, before any blade grows from it. For each point how far away it is, and its meters to the right like `lo`
    pub line: Vec<P>, pub far: Vec<f64>, pub side: Vec<f64>,
}
impl Strips {
    pub fn along(&self, p: V3) -> f64 { dot(sub(p, self.o), self.f) }
    pub fn beside(&self, p: V3) -> f64 { dot(sub(p, self.o), self.r) }
    pub fn ground(&self, stage: &dyn Stage, d: f64, s: f64) -> V3 {
        let p = add(self.o, add(mul(self.f, d), mul(self.r, s)));
        [p[0], stage.height(p[0], p[2]), p[2]]
    }

    /// How near and how far a body touches the ground
    pub fn feet(&self, stage: &dyn Stage, a: &Actor) -> [f64; 2] {
        let mut z = [f64::MAX, f64::MIN];
        for q in a.patches.iter().flat_map(|q| &q.p).filter(|q| q[1] < stage.height(q[0], q[2]) + 0.22 * a.scale) { let d = self.along(*q); z = [z[0].min(d), z[1].max(d)]; }
        if z[0] < z[1] { z } else { let d = self.along(a.root); [d - 0.5 * a.scale, d + 0.5 * a.scale] }
    }

    pub fn new(stage: &dyn Stage, state: &State, w: f64, h: f64) -> Strips {
        let first = stage.cams(state.shot).first().copied().unwrap_or(state.cam);
        let open = View::new(first, w, h);
        let f = norm([first.f[0], 0.0, first.f[2]]);
        let mut p = Strips { open, o: [first.eye[0], 0.0, first.eye[2]], f, r: norm(cross(f, [0.0, 1.0, 0.0])), rows: Vec::new(), focus: 10.0, close: state.frame != Frame::Wide };
        // Whoever stays in one place gets a clear patch of ground. Runners are sorted by their feet instead.
        let shot = stage.film().shots.get(state.shot);
        let moments: Vec<State> = shot.map_or(vec![state.clone()], |s| (0..5).map(|i| stage.at(s.start + s.dur * i as f64 * 0.2499)).collect());
        let mut zones: Vec<([f64; 2], bool, bool)> = Vec::new();
        for i in 0..moments[0].actors.len() {
            let feet: Vec<[f64; 2]> = moments.iter().filter_map(|s| s.actors.get(i)).map(|a| p.feet(stage, a)).collect();
            let all = feet.iter().fold([f64::MAX, f64::MIN], |z, f| [z[0].min(f[0]), z[1].max(f[1])]);
            let one = feet.iter().map(|f| f[1] - f[0]).fold(0.1, f64::max);
            if all[1] - all[0] < 1.5 * one + 0.3 { 
                // With only the strip in front the ground would end below the feet, and the body would hang in the air
                let at = |d: f64| open.at(p.ground(stage, d, p.beside(moments[0].actors[i].root)))[1];
                let z = [all[0] - 0.06, all[1] + 0.06];
                zones.push((z, i == moments[0].focus, p.close && i == moments[0].focus || at(z[0]) - at(z[1]) > 0.008 * h));
            }
        }
        // How far away the subject is, over the whole shot
        let far: Vec<f64> = moments.iter().filter_map(|s| s.actors.get(s.focus)).map(|a| p.along(a.root)).collect();
        p.focus = if far.is_empty() { stage.trees().first().map_or(12.0, |t| p.along(t.base)) } else { far.iter().sum::<f64>() / far.len() as f64 }.max(1.0);
        let state = &moments[0]; // a plan must not depend on which moment was drawn first
        // Grass must not bury a small creature
        let small = state.actors.iter().filter(|a| p.along(a.root) > 0.5 && p.along(a.root) < 1.6 * p.focus).map(|a| a.top[1] - a.root[1]).fold(1.3, f64::min);
        let short = clamp(small / 1.0, 0.34, 1.0) * if stage.film().place.long_grass { 1.0 } else { 0.5 };

        if state.page.is_some() || stage.plain().is_some() { return p; }

        // The same strips must work for the whole shot, so a few cameras vote on where they stand
        let cams = stage.cams(state.shot);
        let views: Vec<View> = if cams.is_empty() { vec![open] } else { [0, cams.len() / 3, cams.len() * 2 / 3, cams.len() - 1].map(|i| View::new(cams[i], w, h)).to_vec() };
        let screens = |d: f64| -> Vec<f64> { views.iter().flat_map(|v| {
            let (away, mid, turn) = (d - p.along(v.cam.eye), p.beside(v.cam.eye), v.yaw - open.yaw);
            [-0.8, -0.35, 0.1, 0.45, 0.85].map(|s| {
                let y = if away < 0.4 { f64::NAN } else { v.at(p.ground(stage, d, mid + ((s * v.half).tan() + turn) * away))[1] };
                if y.is_finite() { y.min(9.0 * h) } else { 9.0 * h } // under the lens
            })
        }).collect() };
        // The crest is where the hill reaches highest on the picture
        let (mut crest, mut top) = (4.0f64, vec![f64::MAX; views.len() * 5]);
        for i in 0..160 { let d = 2.0 + i as f64 * 0.25; for (t, y) in top.iter_mut().zip(screens(d)) { if y < *t - 0.5 * open.k { *t = y; crest = crest.max(d); } } }
        let tall = |d: f64| { let x = (p.focus / d).ln(); let hue = clamp01(0.3 + x * if x < 0.0 { 0.42 } else { 1.0 }); (hue, mix(0.2, 0.4, hue) * short) };
        let mut at: Vec<(f64, bool)> = Vec::new();
        let mut d = 1.2;
        while d < crest && screens(d).iter().all(|y| *y > 1.03 * h) { d += 0.05; }
        while d < crest {
            at.push((d, false));
            let step = clamp(1.55 * tall(d).1 / short.sqrt() * open.unit(d), 0.085 * h, 0.15 * h);
            let (from, y) = (d, screens(d));
            // Next one as soon as any camera sees enough of this one
            while d < crest && (d < from + 0.2 || screens(d).iter().zip(&y).all(|(now, was)| *was > 1.03 * h + step || *now > was - step)) { d += 0.05; }
        }
        // What any camera sees between two strips. Below the frame there is nothing to see, but a strip that has just come in counts.
        let gap = |near: f64, far: f64| screens(near).iter().zip(screens(far)).map(|(x, y)| (x.min(1.1 * h) - y.min(1.1 * h)).abs()).fold(0.0, f64::max);
        for t in stage.trees() { let d = p.along(t.base); if d > 1.5 { zones.push(([d - 2.2 * t.trunk_r - 0.1, d + 0.3], true, p.close)); } }
        // Strips step out of the way, and somebody important gets one right in front and one right behind
        for (z, ..) in &zones { for q in &mut at { if q.0 > z[0] && q.0 < z[1] { q.0 = if q.0 - z[0] < z[1] - q.0 { z[0] } else { z[1] }; } } }
        for (z, front, back) in &zones { for (d, need) in [(z[0], *front), (z[1], *back)] { if need && d > 1.0 && d < crest + 1.0 && zones.iter().all(|(o, ..)| d <= o[0] || d >= o[1]) { at.push((d, true)); } } }
        at.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut keep: Vec<(f64, bool)> = Vec::new();
        for q in at {
            let Some(last) = keep.last().copied() else { keep.push(q); continue };
            if gap(last.0, q.0) > 0.056 * h { keep.push(q); } else if q.1 && !last.1 { keep.pop(); keep.push(q); } else if q.1 { keep.push(q); }
        }
        // The hill always goes up to its crest, or whoever stands there would hang in the air
        if let Some(last) = keep.last().copied() { if crest > last.0 && gap(last.0, crest) > 0.006 * h { if !last.1 { keep.pop(); } keep.push((crest, true)); } }
        let far = keep.last().map_or(crest, |q| q.0.max(crest));
        let peak = keep.len();
        for more in [2.2, 5.0] { keep.push((far + more, false)); }
        // The strips in front go dark by the bottom of the frame, even when that is only a step away
        let near = keep.first().map_or(1.0, |q| q.0);
        // No blade towers over the picture, however near the lens comes
        let most = |d: f64| views.iter().filter(|v| { let z = d - p.along(v.cam.eye); z > 0.7 && v.at(p.ground(stage, d, p.beside(v.cam.eye)))[1] < 1.1 * h }).map(|v| (if stage.film().place.long_grass { 0.17 } else { 0.115 }) * h / v.unit(d - p.along(v.cam.eye))).fold(9.0, f64::min);
        let blades: Vec<(f64, f64)> = keep.iter().map(|&(d, _)| { let (hue, high) = tall(d); (hue, high.min(most(d).max(0.5 * high)).max(0.09)) }).collect();
        p.rows = keep.iter().enumerate().map(|(i, &(d, _))| {
            let (hue, tall) = blades[i];
            let hue = hue.max(0.3 + 0.55 * smooth(0.0, 1.0, (p.focus - d) / (p.focus - near).max(0.3)));
            // Two neighbours are never cut from the same paper
            let hue = clamp01(hue + if i % 2 == 0 { 0.075 } else { -0.075 });
            Row { d, seed: 100 + (d * 7.0).round() as i64, hue, tall, wide: (mix(0.105, 0.17, smooth(6.0, 11.0, d)) * mix(0.62, 1.0, smooth(2.5, 7.0, d)) * short.max(0.6)).min(0.55 * tall), plain: i >= peak, next: if i == 0 { 0.9 } else { keep[i - 1].0 }, ridge: Vec::new(), over: if i == 0 { 0.0 } else { blades[i - 1].1 } }
        }).collect();
        // A hill does not peak everywhere at the same distance, so each strip is cut along the highest line of its ground
        let eyes: Vec<(f64, f64)> = views.iter().map(|v| (p.along(v.cam.eye), v.cam.eye[1])).collect();
        for i in 0..p.rows.len() {
            let (far, near) = (p.rows[i].d, p.rows[i].next);
            let high = |d: f64, s: f64| { let y = p.ground(stage, d, s)[1]; eyes.iter().map(|e| (y - e.1) / (d - e.0).max(0.5)).sum::<f64>() / eyes.len() as f64 };
            let mut line: Vec<f64> = (0..=2 * RIDGE).map(|j| {
                let s = (j as f64 - RIDGE as f64) * 0.5;
                (0..9).map(|k| mix(far, near, k as f64 / 9.0)).map(|d| (d, high(d, s) + 0.0015 * (d - near) / (far - near).max(0.1))).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(far, |q| q.0)
            }).collect();
            for _ in 0..3 { let old = line.clone(); for j in 0..line.len() { let (a, b) = (j.saturating_sub(3), (j + 4).min(old.len())); line[j] = old[a..b].iter().sum::<f64>() / (b - a) as f64; } }
            p.rows[i].ridge = line;
        }
        p.rows.reverse();
        p
    }

    /// Where this camera sees the upper edge of a strip. `None` if the strip is beside or behind the lens.
    pub fn edge(&self, stage: &dyn Stage, v: &View, row: &Row) -> Option<Edge> {
        let e = v.cam.eye;
        let away = row.d - self.along(e);
        if away < 0.7 { return None; }
        let yaw = (v.yaw - self.open.yaw + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
        let side = |a: f64| clamp(a, -1.35, 1.35).tan() * away + self.beside(e);
        let (lo, hi) = (side(yaw - v.half), side(yaw + v.half));
        let ground = |s: f64| self.ground(stage, row.edge(s), s);
        let step = clamp(away * 0.045, 0.1, 0.8);
        let line: Vec<(V3, f64)> = ((lo / step).floor() as i64 - 1..=(hi / step).ceil() as i64 + 1).map(|i| i as f64 * step).map(|x| (v.px(ground(x)), x)).filter(|(p, _)| p[0].is_finite()).collect();
        Some(Edge { lo, hi, away, line: line.iter().map(|(p, _)| [p[0], p[1]]).collect(), far: line.iter().map(|(p, _)| p[2]).collect(), side: line.iter().map(|(_, x)| *x).collect() })
    }
}
