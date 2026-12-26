//! The hand: how a line gets onto the board. It trembles, presses unevenly, stops short of whatever stands in front, and never closes a ring exactly.
use crate::board::*;
use arveni::model::Time;
use g_core::*;
use g_draw::*;

/// A board, a white stick and three others
#[derive(Clone, Copy, Debug)]
pub struct Sticks { pub slate: V3, pub white: V3, pub sticks: [V3; 3] }
impl Sticks {
    pub fn of(time: Time) -> Sticks {
        let b = |[slate, white, a, b, c]: [&str; 5]| Sticks { slate: hex(slate), white: hex(white), sticks: [hex(a), hex(b), hex(c)] };
        match time {
            Time::Day => b(["#2f4a40", "#edebdf", "#f2d466", "#ee8e86", "#8cc3e0"]),
            Time::Dawn => b(["#4a5560", "#f3ece6", "#f5cfa0", "#f0a0a8", "#a9c6e8"]),
            Time::Dusk => b(["#3a2f33", "#f0e4d6", "#f0a85a", "#e8767a", "#b99ad8"]),
            Time::Night => b(["#15191d", "#dde3e6", "#efe08a", "#8fa8d8", "#7fc4b8"]),
        }
    }
    /// The same box for a surface of any color. On a pale one the white stick turns to charcoal and the others are darker.
    pub fn on(self, slate: V3) -> Sticks {
        let pale = eyes::lightness(slate) > 55.0;
        let clear = |c: V3| if apart(c, slate) < 0.07 { mix3(c, if pale { [0.1; 3] } else { [1.0; 3] }, 0.45) } else { c };
        if pale { Sticks { slate, white: hex("#2a2a2c"), sticks: self.sticks.map(|c| clear(mul(c, 0.7))) } } else { Sticks { slate, sticks: self.sticks.map(clear), ..self } }
    }
}

/// A point of a line before the hand gets to it
#[derive(Clone, Copy, Debug)]
pub struct Point {
    /// Pixels of the picture, and meters away
    pub at: P, pub z: f64,
    /// Width in pixels, and how hard the stick is pressed, 0 to 1
    pub wide: f64, pub press: f64,
    /// 0 behind something, 1 in plain sight
    pub seen: f64,
}
impl Point { pub fn new(at: P, z: f64, wide: f64, press: f64) -> Point { Point { at, z, wide, press, seen: 1.0 } } }

/// What a whole line has in common
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub ink: V3, pub alpha: f64, pub who: u32, pub seed: i64,
    /// How far it trembles, and how far it stays away from whatever is in front of it. In pixels at 1080 lines.
    pub boil: f64, pub room: f64,
    /// So many meters nearer something must be to stand in front
    pub slack: f64,
    pub how: f64,
    /// Shorter pieces than this are not worth a line, and at three times as much they are pressed as hard as any
    pub least: f64,
}
impl Default for Way { fn default() -> Self { Way { ink: [1.0; 3], alpha: 1.0, who: 0, seed: 0, boil: 1.2, room: 0.0, slack: 0.05, how: LINE, least: 10.0 } } }

/// Between two points of a line that the hand draws, in pixels at 1080 lines
const STEP: f64 = 5.0;

pub struct Hand<'a> { pub view: View, pub map: Option<&'a Map>, pub pen: &'a mut Pen }
impl Hand<'_> {

    /// Thin wood that no line shows. It hides nothing, or there would be holes that nobody can explain.
    fn twig(&self, map: &Map, at: P, who: u32) -> bool {
        matches!(Who::read(who), (Who::Tree(_), 0)) && [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].iter().any(|d| map.at([at[0] + 5.0 * self.view.k * d[0], at[1] + 5.0 * self.view.k * d[1]]).is_some_and(|m| m.0 != who))
    }

    /// How free a place is from anything in front of it, `room` pixels around, 0 to 1. What belongs to the same body is never in front.
    pub fn open(&self, at: P, z: f64, who: u32, room: f64, slack: f64) -> f64 {
        let Some(map) = self.map else { return 1.0 };
        let taps = if room > 0.0 { 9 } else { 1 };
        let hid = (0..taps).filter(|i| {
            let (s, c) = (*i as f64 * TAU / 8.0).sin_cos();
            let r = if *i == 8 || taps == 1 { 0.0 } else { room * self.view.k };
            let q = [at[0] + c * r, at[1] + s * r];
            map.at(q).is_some_and(|(there, far)| there >> 16 != who >> 16 && far < z - slack && !self.twig(map, q, there))
        }).count();
        1.0 - smooth(0.05, 0.4, hid as f64 / taps as f64)
    }

    /// Points in even steps, so that it trembles the same however the line was given
    pub fn even(&self, points: &[Point], closed: bool) -> Vec<Point> {
        let mut p = points.to_vec();
        p.retain(|q| q.at[0].is_finite() && q.at[1].is_finite() && q.at[0].abs() < 2e4 && q.at[1].abs() < 2e4);
        if closed { if let Some(f) = p.first().copied() { p.push(f); } }
        if p.len() < 2 { return vec![]; }
        let mut long = vec![0.0; p.len()];
        for i in 1..p.len() { long[i] = long[i - 1] + far(p[i - 1].at, p[i].at); }
        let all = long[p.len() - 1];
        if all < 0.5 { return vec![]; }
        let n = ((all / (STEP * self.view.k)).round() as usize).clamp(2, 6000);
        let mut i = 0;
        (0..if closed { n } else { n + 1 }).map(|j| {
            let want = all * j as f64 / n as f64;
            while i + 2 < p.len() && long[i + 1] < want { i += 1; }
            let (a, b, d) = (p[i], p[i + 1], long[i + 1] - long[i]);
            let t = if d > 0.0 { clamp01((want - long[i]) / d) } else { 0.0 };
            Point { at: [mix(a.at[0], b.at[0], t), mix(a.at[1], b.at[1], t)], z: mix(a.z, b.z, t), wide: mix(a.wide, b.wide, t), press: mix(a.press, b.press, t), seen: mix(a.seen, b.seen, t) }
        }).collect()
    }
    /// Draw a line through points that lie anywhere
    pub fn draw(&mut self, points: &[Point], closed: bool, way: &Way) { let p = self.even(points, closed); self.line(p, closed, way); }

    /// Draw a line through points that lie [`STEP`] apart
    pub fn line(&mut self, mut p: Vec<Point>, closed: bool, way: &Way) {
        let (n, k) = (p.len(), self.view.k);
        if n < 2 { return; }
        if way.room > 0.0 { for q in &mut p { if q.seen > 0.0 { q.seen *= self.open(q.at, q.z, way.who, way.room, way.slack); } } }
        let at = |i: isize| if closed { i.rem_euclid(n as isize) as usize } else { i.clamp(0, n as isize - 1) as usize };
        let seen: Vec<f64> = (0..n as isize).map(|i| (p[at(i - 1)].seen + 2.0 * p[at(i)].seen + p[at(i + 1)].seen) / 4.0).collect();
        let step = far(p[0].at, p[1].at).max(far(p[n / 2].at, p[at(n as isize / 2 + 1)].at)).max(0.1) / k;
        // How much of the line there is around each point: crumbs stay away, and nothing appears all at once
        let reach = (1.5 * way.least / step).ceil() as isize;
        let near: Vec<f64> = if way.least <= 0.0 { vec![1.0; n] } else {
            let mut sum = vec![0.0; n + 1];
            for i in 0..n { sum[i + 1] = sum[i] + seen[i]; }
            (0..n as isize).map(|i| {
                let (a, b) = (i - reach, i + reach + 1);
                let part = |a: isize, b: isize| sum[b.clamp(0, n as isize) as usize] - sum[a.clamp(0, n as isize) as usize];
                let there = if closed && b - a >= n as isize { sum[n] } else if closed { part(a, b) + part(a + n as isize, n as isize) + part(0, b - n as isize) } else { part(a, b) };
                smooth(0.8 * way.least, 2.6 * way.least, there * step)
            }).collect()
        };
        // It wanders slowly and trembles a little
        let moved: Vec<P> = (0..n).map(|i| {
            let (a, b) = (p[at(i as isize - 1)].at, p[at(i as isize + 1)].at);
            let l = far(a, b).max(1e-6);
            let run = i as f64 * step;
            let turn = |every: f64, s: f64| if closed { let (s1, c1) = (i as f64 / n as f64 * TAU).sin_cos(); let r = n as f64 * step / every / TAU; noise(r * c1 + s, r * s1, way.seed as f64 * 0.37 + s) } else { noise(run / every, way.seed as f64 * 0.37 + s, s) };
            let by = way.boil * k * (0.75 * turn(50.0, 3.0) + 0.9 * turn(190.0, 11.0));
            [p[i].at[0] - (b[1] - a[1]) / l * by, p[i].at[1] + (b[0] - a[0]) / l * by]
        }).collect();
        let on = |i: usize| seen[i] * near[i] > 0.12;
        let first = if closed { (0..n).find(|i| !on(*i)) } else { Some(0) };
        let mut runs: Vec<Vec<usize>> = vec![];
        match first {
            // Once around, a little further than where it began, and not quite on the same way
            None => runs.push((0..n + ((0.06 * n as f64) as usize).clamp(2, (60.0 / step) as usize + 2).min(n / 2)).collect()),
            Some(f) => for i in f..f + n {
                if !on(i % n) { continue; }
                if i == f || !on((i - 1) % n) { runs.push(vec![]); }
                if let Some(r) = runs.last_mut() { r.push(i); }
            },
        }
        let mut dots = Vec::new();
        for r in runs {
            let m = r.len();
            if m < 2 { continue; }
            dots.clear();
            dots.extend(r.iter().enumerate().map(|(j, i)| {
                let (i, over) = (i % n, i / n * (first.is_none()) as usize);
                let mut q = moved[i];
                if over > 0 { let t = (j + 1 - n) as f64 / (m - n) as f64; let (a, b) = (p[at(i as isize - 1)].at, p[at(i as isize + 1)].at); let l = far(a, b).max(1e-6); let by = (1.0 + 2.6 * t) * k * way.boil; q = [q[0] - (b[1] - a[1]) / l * by, q[1] + (b[0] - a[0]) / l * by]; }
                let end = j.min(m - 1 - j) as f64 * step;
                let uneven = 1.0 + 0.28 * noise(i as f64 * step / 70.0, way.seed as f64 * 1.7, 5.0);
                let load = p[i].press * uneven * mix(0.62, 1.0, smooth(0.0, 9.0, end)) * smooth(0.0, 0.6, seen[i] * near[i]);
                Dot { at: q, z: p[i].z.max(0.1), wide: p[i].wide * (1.0 + 0.12 * noise(i as f64 * step / 45.0, way.seed as f64 * 2.3, 9.0)), load, place: [i as f64 * step, 0.0] }
            }));
            self.pen.line(&dots, false, &Nib { ink: way.ink, alpha: way.alpha, who: way.who, more: [(way.seed.rem_euclid(97)) as f64 / 97.0, way.how], room: 1.0 });
        }
    }
    /// A short stroke without a trembling, such as a blade or a ray: it only lifts off toward its end
    pub fn flick(&mut self, at: &[P], wide: f64, press: [f64; 2], way: &Way) {
        let (n, k) = (at.len().max(2), self.view.k);
        let mut run = 0.0;
        let dots: Vec<Dot> = at.iter().enumerate().map(|(i, p)| { if i > 0 { run += far(at[i - 1], *p) / k; } let t = i as f64 / (n - 1) as f64; Dot { at: *p, z: 1.0, wide, load: mix(press[0], press[1], t), place: [run, 0.0] } }).collect();
        self.pen.line(&dots, false, &Nib { ink: way.ink, alpha: way.alpha, who: way.who, more: [(way.seed.rem_euclid(97)) as f64 / 97.0, way.how], room: 1.0 });
    }
    /// Fill a closed outline, pressed hard
    pub fn fill(&mut self, outline: Vec<P>, way: &Way) {
        self.pen.fill(&[outline], 1.0, &Nib { ink: way.ink, alpha: way.alpha, who: way.who, more: [(way.seed.rem_euclid(97)) as f64 / 97.0, SOLID], ..Nib::default() });
    }
    /// Take away what has been drawn inside of an outline
    pub fn wipe(&mut self, outline: Vec<P>) { self.pen.fill(&[outline], 1.0, &Nib { more: [0.0, WIPE], ..Nib::default() }); }
}
pub fn far(a: P, b: P) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }
/// The outline, `by` pixels larger all around
pub fn grown(line: &[P], by: f64) -> Vec<P> {
    let n = line.len();
    let turn: f64 = (0..n).map(|i| { let (a, b) = (line[i], line[(i + 1) % n]); a[0] * b[1] - b[0] * a[1] }).sum();
    (0..n).map(|i| {
        let (a, b) = (line[(i + n - 1) % n], line[(i + 1) % n]);
        let l = far(a, b).max(1e-6);
        [line[i][0] + (b[1] - a[1]) / l * by * turn.signum(), line[i][1] - (b[0] - a[0]) / l * by * turn.signum()]
    }).collect()
}
