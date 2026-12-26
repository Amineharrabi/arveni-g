//! Whoever moves: open outlines in a stick of their own, eyes and mouths, and what is built from hard parts, which a teacher draws as a diagram.
use crate::hand::*;
use g_core::{eyes::{Mark, Role}, *};
use g_draw::*;

/// One line of a body, ready for the hand. What can't be seen is known already, so it can be drawn again when the body has moved on.
#[derive(Clone, Debug)]
pub struct Trace { pub who: u32, pub part: i64, pub closed: bool, pub main: bool, pub points: Vec<Point> }

pub fn is_face(p: &Patch) -> bool { matches!(p.piece, Piece::Eye(_) | Piece::Mouth) }
/// Pixels at 1080 lines from one end of somebody to the other
pub fn size(a: &[Patch], view: &View) -> f64 {
    let b = a.iter().filter(|p| !is_face(p)).flat_map(|p| p.p.iter().step_by(7)).map(|p| view.px(*p)).filter(|p| p[2] > 0.2).fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
    if b[0] > b[1] { 0.0 } else { (b[1] - b[0]).max(b[3] - b[2]) / view.k }
}
/// How thick the outline of somebody that large is
pub fn thick(size: f64) -> f64 { clamp(3.0 + size * 0.0125, 3.4, 9.0) }

/// All lines of actors and props. Thin limbs and bars are one line, thick ones have two sides, and in between one goes over into the other.
pub fn traces(h: &Hand, state: &State, lines: &[Chain]) -> Vec<Trace> {
    let sizes = [state.actors.iter().map(|a| size(&a.patches, &h.view)).collect::<Vec<_>>(), state.props.iter().map(|a| size(&a.patches, &h.view)).collect()];
    let mut out = Vec::new();
    for (n, c) in lines.iter().enumerate() {
        let (who, patch) = Who::read(c.who);
        let (patches, size) = match who { Who::Actor(i) => (&state.actors[i].patches, sizes[0][i]), Who::Prop(i) => (&state.props[i].patches, sizes[1][i]), _ => continue };
        let (Some(p), wide) = (patches.get(patch), thick(size)) else { continue };
        // Whatever is worn goes behind a head, and that is enough of a line
        if c.kind == Kind::Seam && matches!(who, Who::Prop(_)) { continue; }
        let hard = BUILT.contains(&p.mat);
        // Two lines of chalk need so much room between them
        let (from, to) = if hard { (11.0, 19.0) } else { (1.3 * wide, 2.3 * wide) };
        let across = |s: &Spot| -> Option<f64> { p.spine.as_ref().filter(|q| !q.1.is_empty()).map(|(_, r)| 2.0 * r[((s.uv[1] * (r.len() - 1) as f64).round() as usize).min(r.len() - 1)] * h.view.unit(s.z) / h.view.k) };
        let (main, share) = match c.kind { Kind::Contour => (true, 1.0), Kind::Spine => (true, 1.0), Kind::Border => (false, 0.72), Kind::Seam => (false, 0.7), Kind::Crease => (false, 0.55) };
        // Somebody small has no room for what is inside
        if !main && size < 90.0 { continue; }
        let points: Vec<Point> = c.spots.iter().map(|s| {
            let wire = across(s).map_or(0.0, |w| 1.0 - smooth(from, to, w));
            let (w, there) = if c.kind == Kind::Spine { (clamp(0.9 * across(s).unwrap_or(0.0), 2.5, wide * 1.05), wire) } else { (wide * share, 1.0 - wire) };
            let seen = s.seen * there;
            Point { at: s.at, z: s.z, wide: w * h.view.k, press: if main { 0.8 } else { 0.62 }, seen: if seen > 0.05 { seen * h.open(s.at, s.z, c.who, 5.0, 0.12 * size * h.view.k / h.view.unit(s.z)) } else { 0.0 } }
        }).collect();
        if points.iter().all(|q| q.seen < 0.1) { continue; }
        let part = (c.who as i64) * 8 + c.kind as i64 + n as i64 * 1009;
        // A thin ring is drawn twice, side by side
        if hard && c.kind == Kind::Spine && c.closed {
            let mid = points.iter().fold([0.0; 2], |m, q| [m[0] + q.at[0] / points.len() as f64, m[1] + q.at[1] / points.len() as f64]);
            for (j, side) in [1.0, -1.0].into_iter().enumerate() {
                let moved = points.iter().map(|q| { let l = far(q.at, mid).max(1e-6); let by = side * (0.5 * q.wide + 1.4 * h.view.k).max(2.6 * h.view.k); Point { at: [q.at[0] + (q.at[0] - mid[0]) / l * by, q.at[1] + (q.at[1] - mid[1]) / l * by], wide: 2.8 * h.view.k, ..*q } }).collect();
                out.push(Trace { who: c.who, part: part + j as i64, closed: true, main, points: moved });
            }
            continue;
        }
        out.push(Trace { who: c.who, part, closed: c.closed, main, points });
    }
    out
}

/// A small circle at each end of every bar that is drawn as one line, but not where a thinner one ends, such as a spoke
pub fn joints(h: &mut Hand, state: &State, i: usize, way: &Way) {
    let a = &state.actors[i];
    let bars: Vec<(&Vec<V3>, &Vec<f64>)> = a.patches.iter().filter(|p| BUILT.contains(&p.mat)).filter_map(|p| p.spine.as_ref()).map(|s| (&s.0, &s.1)).filter(|(l, _)| l.len() > 1 && len(sub(l[0], l[l.len() - 1])) > 1e-6).collect();
    let middle = |r: &Vec<f64>| r[r.len() / 2];
    let most = bars.iter().map(|b| middle(b.1)).fold(0.0, f64::max);
    let mut done: Vec<P> = Vec::new();
    let k = h.view.k;
    for (line, r) in bars { for end in [0, line.len() - 1] {
        let q = h.view.px(line[end]);
        let w = 2.0 * middle(r) * h.view.unit(q[2]) / k;
        let (at, there) = ([q[0], q[1]], 1.0 - smooth(11.0, 19.0, w));
        if !at[0].is_finite() || middle(r) < 0.45 * most || there < 0.2 || done.iter().any(|d| far(*d, at) < 13.0 * k) || h.open(at, q[2], way.who, 0.0, 0.1) < 0.5 { continue; }
        done.push(at);
        let ring: Vec<Point> = (0..14).map(|j| { let (s, c) = (j as f64 / 14.0 * TAU).sin_cos(); Point::new([at[0] + 5.2 * k * c, at[1] + 5.2 * k * s], q[2], 2.6 * k, 0.8 * there) }).collect();
        h.wipe(ring.iter().map(|q| q.at).collect());
        h.draw(&ring, true, &Way { boil: 0.5, least: 0.0, room: 0.0, ..*way });
    } }
}

/// Everybody on the board has a few quick strokes below them, so that they stand somewhere
pub fn ground(h: &mut Hand, stage: &dyn Stage, root: V3, patches: &[Patch], scale: f64, way: &Way) {
    let (k, right) = (h.view.k, h.view.cam.r);
    let low: Vec<V3> = patches.iter().flat_map(|p| &p.p).copied().filter(|q| q[1] < stage.height(q[0], q[2]) + 0.12 * scale).collect();
    let above = patches.iter().flat_map(|p| &p.p).map(|q| q[1] - stage.height(q[0], q[2])).fold(f64::MAX, f64::min);
    let there = 1.0 - smooth(0.4, 2.2, above / scale.max(0.1));
    if there <= 0.02 || patches.is_empty() { return; }
    let side = |p: V3| dot(sub(p, root), right);
    let (lo, hi) = if low.is_empty() { (-0.35 * scale, 0.35 * scale) } else { low.iter().fold((f64::MAX, f64::MIN), |b, p| (b.0.min(side(*p)), b.1.max(side(*p)))) };
    let deep = if low.is_empty() { 0.0 } else { low.iter().map(|p| dot(sub(*p, root), [h.view.cam.f[0], 0.0, h.view.cam.f[2]])).sum::<f64>() / low.len() as f64 };
    zigzag(h, stage, mad(root, norm([h.view.cam.f[0], 0.0, h.view.cam.f[2]]), deep - 0.06 * scale), [lo - 0.12 * scale, hi + 0.16 * scale], there, k, way);
}
/// Back and forth on the ground, from `lo` to `hi` meters to the right of a place
pub fn zigzag(h: &mut Hand, stage: &dyn Stage, at: V3, [lo, hi]: [f64; 2], there: f64, k: f64, way: &Way) {
    let (right, unit) = (h.view.cam.r, h.view.unit(h.view.cam.depth(at)));
    let n = (((hi - lo) * unit / (17.0 * k)) as usize).clamp(4, 40);
    let on = |x: f64| { let p = mad(at, right, x); h.view.px([p[0], stage.height(p[0], p[2]), p[2]]) };
    let high = clamp(0.055 * (hi - lo) * unit, 4.0 * k, 15.0 * k);
    let r = |j: usize, s: i64| hash(j as i64 + 40 * s, way.seed) - 0.5;
    let points: Vec<Point> = (0..=2 * n).map(|j| {
        let t = j as f64 / (2 * n) as f64;
        let q = on(mix(lo, hi, clamp01(t + if j % 2 == 0 { 0.03 } else { -0.03 })));
        // Thin at both ends
        let tall = high * (0.35 + 0.65 * (t * (1.0 - t) * 4.0).sqrt()) * (1.0 + 0.5 * r(j, 1));
        Point::new([q[0] + 4.0 * k * r(j, 2), q[1] + if j % 2 == 0 { -0.6 } else { 1.0 } * tall], q[2], 4.6 * k, 0.55 * there)
    }).collect();
    h.draw(&points, false, &Way { alpha: 0.42 * there, boil: 0.8, room: 4.0, slack: 0.02, least: 0.0, ..*way });
}

/// Strokes of 45 degrees across somebody, from edge to edge and around the eyes. They hang on the root, so they go where the body goes.
pub fn shading(h: &mut Hand, state: &State, i: usize, size: f64, way: &Way) {
    let Some(map) = h.map else { return };
    let (a, v, k) = (&state.actors[i], h.view, h.view.k);
    let root = v.px(a.middle);
    if !(root[0].is_finite() && size > 40.0) { return; }
    let gap = clamp(size * 0.03, 8.0, 17.0) * k;
    let me = Who::Actor(i).code(0) >> 16;
    let half = 0.75 * size * k;
    // Around an eye and a mouth the board stays clean
    let faces: Vec<[f64; 4]> = features(h, a, &Way { who: Who::Actor(i).code(0), ..*way }).into_iter().filter_map(|f| {
        let b = f.1.iter().flat_map(|m| v.outline(&m.line)).fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, q| [b[0].min(q[0]), b[1].max(q[0]), b[2].min(q[1]), b[3].max(q[1])]);
        (b[0] < b[1]).then(|| [(b[0] + b[1]) / 2.0, (b[2] + b[3]) / 2.0, 0.62 * (b[1] - b[0]) + 7.0 * k, 0.62 * (b[3] - b[2]) + 7.0 * k])
    }).collect();
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let step = 3.0 * k;
    let n = (half / gap) as i64 + 1;
    for j in -n..=n {
        let off = j as f64 * gap + 0.22 * gap * (hash(j, way.seed) - 0.5);
        // Down to the left, as a right hand does
        let at = |t: f64| [root[0] + D * off - D * t, root[1] + D * off + D * t];
        let inside = |t: f64| { let p = at(t); map.at(p).is_some_and(|(w, _)| w >> 16 == me) && faces.iter().all(|f| ((f[0] - p[0]) / f[2]).hypot((f[1] - p[1]) / f[3]) > 1.0) };
        let m = (1.5 * half / step) as i64;
        let mut from: Option<i64> = None;
        for s in -m..=m + 1 {
            let on = s <= m && inside(s as f64 * step);
            match (on, from) {
                (true, None) => from = Some(s),
                (false, Some(f)) => {
                    let (r, long) = (hash(j * 77 + f / 9, way.seed), (s - f) as f64 * step);
                    from = None;
                    if long < 9.0 * k { continue; }
                    // It starts at the edge, but not every stroke gets across
                    let (t0, t1) = (f as f64 * step + 3.0 * k + 5.0 * k * r, s as f64 * step - 3.0 * k - long * 0.16 * hash(j * 31 + f / 9, way.seed + 5));
                    let bow = 0.02 * (t1 - t0);
                    let points: Vec<P> = (0..=6).map(|q| { let u = q as f64 / 6.0; let p = at(mix(t0, t1, u)); let b = bow * (1.0 - (2.0 * u - 1.0).powi(2)); [p[0] + D * b, p[1] + D * b] }).collect();
                    h.flick(&points, 0.62 * gap, [0.62 + 0.16 * r, 0.4], &Way { seed: way.seed + j * 7, ..*way });
                }
                _ => {}
            }
        }
    }
}

/// A circle and an axis, as somebody draws them before the body, and leaves them there
pub fn construction(h: &mut Hand, a: &Actor, size: f64, way: &Way) {
    let (v, k) = (h.view, h.view.k);
    // What is built has its own lines
    let Some(p) = a.patches.iter().filter(|p| !is_face(p) && p.spine.is_none() && !BUILT.contains(&p.mat)).max_by(|a, b| wide(a).total_cmp(&wide(b))) else { return };
    let n = p.p.len().max(1) as f64;
    let c = p.p.iter().fold([0.0; 3], |m, q| mad(m, *q, 1.0 / n));
    let q = v.px(c);
    if !q[0].is_finite() || size < 70.0 { return; }
    let r = p.p.iter().map(|q| v.at(*q)).filter(|q| q[0].is_finite()).map(|p| far(p, [q[0], q[1]])).fold(0.0, f64::max) * 0.93;
    let w = 0.55 * thick(size) * k;
    let ring: Vec<Point> = (0..40).map(|j| { let (s, c) = (j as f64 / 40.0 * TAU - 2.2).sin_cos(); Point::new([q[0] + 1.02 * r * c, q[1] + 0.97 * r * s], q[2], w, 0.6) }).collect();
    h.draw(&ring, true, &Way { boil: 2.4, seed: way.seed + 900, ..*way });
    let (foot, top) = (v.at(a.root), v.at(a.top));
    let up = [top[0] - foot[0], top[1] - foot[1]];
    if up[0].is_finite() { h.draw(&[-0.1, 0.4, 1.13].map(|t| Point::new([foot[0] + up[0] * t, foot[1] + up[1] * t], q[2], w, 0.6)), false, &Way { boil: 1.6, seed: way.seed + 901, ..*way }); }
}
fn wide(p: &Patch) -> f64 { let b = p.p.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |b, q| ([0, 1, 2].map(|k| b.0[k].min(q[k])), [0, 1, 2].map(|k| b.1[k].max(q[k])))); len(sub(b.1, b.0)) }

/// The marks of every eye and mouth that can be seen, and how many pixels at 1080 lines each is across
fn features(h: &Hand, a: &Actor, way: &Way) -> Vec<(f64, Vec<Mark>, i64)> {
    let v = h.view;
    // An arm may hide it, or its own head
    let sees = |c: V3, r: f64| { let q = v.px(c); q[0].is_finite() && h.map.and_then(|m| m.at([q[0], q[1]])).is_none_or(|(w, z)| z > q[2] - if w >> 16 == way.who >> 16 { 1.6 * r + 0.02 } else { 0.0 }) };
    let px = |c: V3, r: f64| 2.0 * r * v.unit(v.cam.depth(c)) / v.k;
    let eyes = a.eyes.iter().enumerate().filter(|(_, e)| sees(e.c, e.r)).map(|(i, e)| (px(e.c, e.r), eyes::marks(e).into_iter().filter(|m| m.slot != 2 || m.role != Role::Field).collect(), 50 * i as i64));
    eyes.chain(a.mouths.iter().filter(|m| sees(m.c, m.r)).map(|m| (px(m.c, m.r), eyes::mouth_marks(m), 700))).filter(|f: &(f64, Vec<Mark>, i64)| !f.1.is_empty()).collect()
}
/// Eyes and mouths. Light and dark change places on a board: what looks is solid chalk, and the field around it stays empty inside its outline.
pub fn face(h: &mut Hand, a: &Actor, sticks: &Sticks, own: V3, way: &Way) {
    for (px, m, seed) in features(h, a, way) { marks(h, m, px, sticks, own, &Way { seed: way.seed + seed, ..*way }); }
}
/// The shaded lower half of an eye is left out above, and a pale spot on something dark is only wiped
fn marks(h: &mut Hand, marks: Vec<Mark>, px: f64, sticks: &Sticks, own: V3, way: &Way) {
    let k = h.view.k;
    let line = clamp(0.075 * px, 1.9, 6.5) * k;
    for m in marks {
        let o = h.view.outline(&m.line);
        if o.len() < 6 { continue; }
        let way = Way { ink: sticks.white, seed: way.seed + m.slot as i64, boil: 0.5, room: 0.0, least: 0.0, ..*way };
        match m.role {
            Role::Field if m.slot > 1 => h.wipe(o),
            Role::Field | Role::Lid => {
                h.wipe(grown(&o, 0.3 * line));
                let ring: Vec<Point> = o.iter().map(|p| Point::new(*p, 1.0, if m.role == Role::Lid { 0.8 } else { 1.0 } * line, 0.86)).collect();
                h.draw(&ring, true, &Way { ink: if m.role == Role::Lid { own } else { sticks.white }, ..way });
            }
            Role::Dark => h.fill(o, &way),
            Role::Light => h.fill(o, &Way { ink: if m.glow > 0.5 { m.color } else { mix3(sticks.slate, m.color, 0.4) }, ..way }),
            Role::Glint => h.wipe(o),
            Role::Line => {
                // One stroke through its middle, if the stick is as wide as the mark
                let n = o.len();
                if (0..n / 2).any(|i| far(o[i], o[n - 1 - i]) > 1.7 * line) { h.fill(o, &way); continue; }
                let mid: Vec<Point> = (0..n / 2).map(|i| { let (a, b) = (o[i], o[n - 1 - i]); Point::new([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], 1.0, far(a, b).max(0.75 * line), 0.9) }).collect();
                h.draw(&mid, false, &way);
            }
        }
    }
}
