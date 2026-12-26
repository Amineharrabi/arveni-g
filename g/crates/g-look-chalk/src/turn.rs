//! Whatever turns gets a bent arrow beside it, as a teacher would add it. It comes once in a shot, when the turning begins, and then it stays.
use crate::hand::*;
use g_core::*;

/// Something that turns around an axis, in lengths of the body's own frame
#[derive(Clone, Copy, Debug)]
pub struct Turning { pub actor: usize, /** a place on the axis, and the way it points */ at: V3, axis: V3, r: f64, /** seconds of the film */ from: f64 }

struct Seat { o: V3, x: V3, y: V3, z: V3, s: f64 }
impl Seat {
    fn of(a: &Actor) -> Seat { Seat { o: a.root, x: a.fwd, y: a.up, z: a.side, s: a.scale.max(1e-6) } }
    fn into(&self, p: V3) -> V3 { let d = sub(p, self.o); [dot(d, self.x) / self.s, dot(d, self.y) / self.s, dot(d, self.z) / self.s] }
    fn turn(&self, p: V3) -> V3 { add(add(mul(self.x, p[0]), mul(self.y, p[1])), mul(self.z, p[2])) }
    fn out(&self, p: V3) -> V3 { mad(self.o, self.turn(p), self.s) }
}

/// How a hard part moves between two moments, seen from its own body: how fast it turns around what, and a place on that axis
fn spin(a: &[V3], b: &[V3], dt: f64) -> Option<(V3, V3)> {
    let n = a.len().min(b.len());
    if n < 4 { return None; }
    let (mut c, mut v) = ([0.0; 3], [0.0; 3]);
    for i in 0..n { c = mad(c, a[i], 1.0 / n as f64); v = mad(v, sub(b[i], a[i]), 1.0 / (n as f64 * dt)); }
    // The turning that explains the speeds best: solve inertia * w = sum of r x v
    let (mut m, mut l) = ([[0.0; 3]; 3], [0.0; 3]);
    for i in 0..n {
        let (r, u) = (sub(a[i], c), sub(mul(sub(b[i], a[i]), 1.0 / dt), v));
        l = add(l, cross(r, u));
        for (j, row) in m.iter_mut().enumerate() { for (k, x) in row.iter_mut().enumerate() { *x += if j == k { dot(r, r) } else { 0.0 } - r[j] * r[k]; } }
    }
    let det = dot(m[0], cross(m[1], m[2]));
    let size = m[0][0] + m[1][1] + m[2][2];
    if det.abs() < 1e-9 * size.powi(3) || det == 0.0 { return None; }
    // Symmetric, so rows are columns
    let w = mul(add(add(mul(cross(m[1], m[2]), l[0]), mul(cross(m[2], m[0]), l[1])), mul(cross(m[0], m[1]), l[2])), 1.0 / det);
    let ww = dot(w, w);
    if ww < 0.25 { return None; }
    Some((w, mad(c, cross(w, v), 1.0 / ww)))
}

/// At most two things in a shot, the largest ones
pub fn turnings(stage: &dyn Stage, shot: usize) -> Vec<Turning> {
    const LOOKS: usize = 10;
    let Some(s) = stage.film().shots.get(shot) else { return vec![] };
    let hard = |p: &Patch| BUILT.contains(&p.mat) && !crate::body::is_face(p) && p.p.len() > 3;
    if !stage.at(s.start).actors.iter().any(|a| a.patches.iter().any(hard)) { return vec![]; }
    let dt = 1.0 / 240.0;
    let mut found: Vec<(Turning, f64)> = Vec::new();
    for i in 0..LOOKS {
        let t = s.start + (i as f64 + 0.5) / LOOKS as f64 * s.dur;
        let (a, b) = (stage.at(t), stage.at(t + dt));
        for (n, (x, y)) in a.actors.iter().zip(&b.actors).enumerate() {
            let (sx, sy) = (Seat::of(x), Seat::of(y));
            for (p, q) in x.patches.iter().zip(&y.patches).filter(|(p, _)| hard(p)) {
                let every = (p.p.len() / 40).max(1);
                let own = |s: &Seat, p: &Patch| p.p.iter().step_by(every).map(|v| s.into(*v)).collect::<Vec<V3>>();
                let (pa, pb) = (own(&sx, p), own(&sy, q));
                let Some((w, at)) = spin(&pa, &pb, dt) else { continue };
                let (speed, axis) = (len(w), norm(w));
                let away = |p: &V3| { let d = sub(*p, at); len(mad(d, axis, -dot(d, axis))) };
                let r = pa.iter().map(away).fold(0.0, f64::max);
                // The middle of the part, not some place far out on its axis
                let mid = pa.iter().fold([0.0; 3], |m, v| mad(m, *v, 1.0 / pa.len() as f64));
                let at = mad(at, axis, dot(sub(mid, at), axis));
                if !(r > 0.04 && r < 3.0) || len(at) > 4.0 { continue; }
                let turned = speed * s.dur / LOOKS as f64;
                match found.iter_mut().find(|(f, _)| f.actor == n && len(sub(f.at, at)) < 0.5 * f.r.max(r) && dot(f.axis, axis) > 0.8) {
                    Some((f, all)) => { if r > f.r { (f.r, f.at) = (r, at); } *all += turned / f.r.max(1.0); }
                    None => found.push((Turning { actor: n, at, axis, r, from: t - 0.5 * s.dur / LOOKS as f64 }, turned)),
                }
            }
        }
    }
    // What only swings goes back as far as it came
    let back = |f: &Turning| found.iter().filter(|(g, _)| g.actor == f.actor && len(sub(g.at, f.at)) < 0.5 * f.r.max(g.r) && dot(g.axis, f.axis) < -0.8).map(|g| g.1).fold(0.0, f64::max);
    let mut good: Vec<Turning> = found.iter().filter(|(f, all)| *all > 1.2 && back(f) < 0.3 * all).map(|f| f.0).collect();
    good.sort_by(|a, b| b.r.total_cmp(&a.r));
    good.truncate(2);
    good
}

pub fn arrow(h: &mut Hand, state: &State, turning: &Turning, i: i64, way: &Way) {
    let Some(a) = state.actors.get(turning.actor) else { return };
    let (v, k, there) = (h.view, h.view.k, smooth(0.0, 0.35, state.t - turning.from));
    let seat = Seat::of(a);
    let (c, axis) = (seat.out(turning.at), norm(mul(seat.turn(turning.axis), dot(cross(seat.x, seat.y), seat.z).signum())));
    let q = v.px(c);
    if !q[0].is_finite() || there <= 0.0 { return; }
    let r = turning.r * seat.s + 20.0 * k / v.unit(q[2]);
    // Edge on it would only be a line
    let look = norm(sub(v.cam.eye, c));
    if dot(look, axis).abs() < 0.3 || r * v.unit(q[2]) < 26.0 * k { return; }
    // It bends around the upper side that faces away from the rest of the body
    let flat = |d: V3| norm(mad(d, axis, -dot(d, axis)));
    let (body, right) = (v.px(a.middle), v.cam.r);
    let e = flat(add(mul(v.cam.u, 0.8), mul(right, if q[0] > body[0] { 0.75 } else { -0.75 })));
    let f = cross(axis, e);
    let at = |s: f64, r: f64| { let (sn, cs) = s.sin_cos(); let p = v.at(add(c, add(mul(e, r * cs), mul(f, r * sn)))); [p[0], p[1]] };
    let (from, to) = (-0.8, mix(-0.7, 0.8, there));
    let w = 5.0 * k;
    let line: Vec<Point> = (0..=24).map(|j| Point::new(at(mix(from, to, j as f64 / 24.0), r), 1.0, w, 0.8 * there)).collect();
    let way = Way { seed: way.seed + 950 + 2 * i, room: 0.0, least: 0.0, boil: 0.8, ..*way };
    h.draw(&line, false, &way);
    let (tip, unit) = (at(to, r), v.unit(q[2]));
    for side in [-1.0, 1.0] { let b = at(to - 17.0 * k / (r * unit), r + side * 9.0 * k / unit); h.draw(&[Point::new(b, 1.0, w, 0.8 * there), Point::new(tip, 1.0, w, 0.85 * there)], false, &Way { seed: way.seed + 3 + side as i64, boil: 0.3, ..way }); }
}
