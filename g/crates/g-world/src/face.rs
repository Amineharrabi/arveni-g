//! Eyes and mouths on a head. Where they sit and what they feel is decided here, what they look like in `g_core::eyes`.
use crate::{acting::Mouth, dye::Dyed, flesh::*};
use arveni::model::{EyeKind, MouthKind};
use g_core::{eyes::*, *};
use std::{cell::RefCell, f64::consts::PI};

const RAD: f64 = PI / 180.0;

/// What a face shows right now, and who is looking at it
#[derive(Clone, Copy, Debug)]
pub struct Mood {
    /// What it looks at, and what it looked at a moment ago: smaller eyes follow the main pair
    pub gaze: V3, pub late: V3,
    pub lid: f64, pub sleep: f64, pub smile: f64, pub startle: f64, pub mouth: Mouth,
    /// Whose blinks these are, if there may be any now
    pub blinks: Option<usize>,
    /// How far eyes have opened to see, for the dark or for something they want
    pub wide: f64,
    pub key: V3,
    /// Where the camera is, and how many pixels of the film a meter takes one meter in front of it
    pub view: V3, pub lens: f64,
    pub t: f64,
}
impl Mood {
    /// Nothing happens, and somebody is looking from there
    pub fn calm(view: V3, key: V3) -> Mood { Mood { gaze: view, late: view, lid: 0.0, sleep: 0.0, smile: 0.0, startle: 0.0, mouth: Mouth { open: 0.0, smile: 0.2 }, blinks: None, wide: 0.0, key, view, lens: 1000.0, t: 0.0 } }
}

/// How far the lids of somebody are down in a blink. One comes in every stretch of 3.4 seconds, never at the same point of it, and one in six is double.
pub fn blink(t: f64, who: usize, slow: f64) -> f64 {
    const EVERY: f64 = 3.4;
    // Frames of a blink at 24 a second
    const LID: [f64; 7] = [0.0, 0.55, 1.0, 1.0, 0.6, 0.2, 0.0];
    let shut = |since: f64| { let x = since * 24.0 / slow; if x <= 0.0 || x >= 6.0 { 0.0 } else { mix(LID[x as usize], LID[x as usize + 1], x.fract()) } };
    let k = (t / EVERY).floor() as i64;
    (k - 1..=k).map(|k| {
        let since = t - (k as f64 + 0.15 + 0.7 * hash(k, who as i64 * 7 + 11)) * EVERY;
        shut(since).max(if hash(k, who as i64 * 7 + 13) < 1.0 / 6.0 { shut(since - 0.28 * slow) } else { 0.0 })
    }).fold(0.0, f64::max)
}

/// The front of a head, in even steps to the side and up
pub struct Around;
pub const FRONT: Around = Around;
pub const CU: usize = 29;
pub const CV: usize = 25;
const FRONT_AZ: f64 = 1.4;
const FRONT_EL: [f64; 2] = [-1.0, 1.3];
impl Around {
    pub fn len(&self) -> usize { CU * CV }
    /// To the right and up from straight ahead
    pub fn angles(&self, k: usize) -> [f64; 2] { [mix(-FRONT_AZ, FRONT_AZ, (k % CU) as f64 / (CU - 1) as f64), mix(FRONT_EL[0], FRONT_EL[1], (k / CU) as f64 / (CV - 1) as f64)] }
    pub fn dir(&self, k: usize) -> V3 { let [(sa, ca), (se, ce)] = self.angles(k).map(f64::sin_cos); [sa * ce, se, ca * ce] }
    /// Point and normal at any angle between them, from those that are known
    pub fn blend(&self, az: f64, el: f64, known: impl Fn(usize) -> (V3, V3)) -> (V3, V3) {
        let (x, y) = (clamp((az + FRONT_AZ) / (2.0 * FRONT_AZ), 0.0, 1.0) * (CU - 1) as f64, clamp((el - FRONT_EL[0]) / (FRONT_EL[1] - FRONT_EL[0]), 0.0, 1.0) * (CV - 1) as f64);
        let (i, j) = ((x as usize).min(CU - 2), (y as usize).min(CV - 2));
        let (fx, fy, k) = (x - i as f64, y - j as f64, j * CU + i);
        let q = [k, k + 1, k + CU, k + CU + 1].map(known);
        let g = |f: fn(&(V3, V3)) -> V3| mix3(mix3(f(&q[0]), f(&q[1]), fx), mix3(f(&q[2]), f(&q[3]), fx), fy);
        (g(|q| q.0), norm(g(|q| q.1)))
    }
    /// The same for a face, which asks for the same few again and again: `find` is called once for each
    pub fn kept(&self, find: impl Fn(usize) -> (V3, V3)) -> impl Fn(f64, f64) -> (V3, V3) {
        let known = RefCell::new(vec![None; self.len()]);
        move |az, el| FRONT.blend(az, el, |k| *known.borrow_mut()[k].get_or_insert_with(|| find(k)))
    }
}

/// A head that a face can be put on
pub struct Head<'a> {
    /// Point and normal of its skin, by the angle to its right and up from straight ahead
    pub skin: &'a dyn Fn(f64, f64) -> (V3, V3),
    pub r: f64,
    /// Forward, to its right, and up
    pub f: V3, pub x: V3, pub up: V3,
    /// It hangs in its sleep, so closed eyes stay up on the face where they can be seen
    pub nods: bool,
}
impl Head<'_> {
    /// How the skin falls away around a point. For every place on the flat plane there, look for the bit of skin that lies over it.
    /// A narrow head may not reach that far. There a face bends around its side, as steep as it has to be.
    fn bed(&self, lo: [f64; 2], hi: [f64; 2], c: V3, r: f64, [x, y, n]: [V3; 3], [az, el]: [f64; 2], side: f64) -> Bed {
        Bed::new(lo, hi, |px, py| {
            let (mut a, mut e) = (az + side * clamp(px * r / self.r, -0.95, 0.95).asin(), el + clamp(py * r / self.r, -0.95, 0.95).asin());
            let (mut closest, mut height) = (f64::MAX, 0.0);
            let seen = |a: f64, e: f64| { let d = sub((self.skin)(a, e).0, c); [dot(d, x) / r, dot(d, y) / r, dot(d, n) / r] };
            const STEP: f64 = 0.02;
            for _ in 0..7 {
                let q = seen(a, e);
                let (right, up) = (px - q[0], py - q[1]);
                let miss = right.hypot(up);
                if miss < closest { (closest, height) = (miss, q[2] - miss); }
                if miss < 5e-3 { break; }
                // Follow the skin itself, but never far at once: where it turns away, a step sideways leads nowhere
                let [u, v] = [seen(a + STEP, e), seen(a, e + STEP)].map(|p| [(p[0] - q[0]) / STEP, (p[1] - q[1]) / STEP]);
                let little = 0.01 * (self.r / r).powi(2);
                let (uu, vv, uv) = (u[0] * u[0] + u[1] * u[1] + little, v[0] * v[0] + v[1] * v[1] + little, u[0] * v[0] + u[1] * v[1]);
                let (gu, gv, det) = (u[0] * right + u[1] * up, v[0] * right + v[1] * up, uu * vv - uv * uv);
                a += clamp((gu * vv - gv * uv) / det, -0.4, 0.4);
                e += clamp((gv * uu - gu * uv) / det, -0.4, 0.4);
            }
            height
        })
    }
    /// Right, up and out of the skin at a point
    fn plate(&self, n: V3) -> [V3; 3] { let x = norm(cross(self.up, n)); [x, cross(n, x), n] }
}

/// Where one eye sits: angles from straight ahead, radius in meters, and which side of the nose it is on
#[derive(Clone, Copy, Debug)]
pub struct Seat { pub az: f64, pub el: f64, pub r: f64, pub side: f64 }

/// All eyes of one part of a script
#[derive(Clone, Debug)]
pub struct Eyes {
    pub kind: EyeKind, pub seats: Vec<Seat>, tilt: f64, dyed: Dyed<EYE>,
    /// They stand on balls of skin of their own, over the outline of the head
    top: bool,
}
/// An angle from the nose, this many times as far as usual. However far that is, some of the eye can still be seen from the front.
fn beside(az: f64, by: f64) -> f64 { if by <= 1.0 { az * by } else { az + (AROUND - az).max(0.0) * (1.0 - (1.2 * (1.0 - by)).exp()) } }
/// Two eyes never grow into each other. How much of the way to the nose one may take: only upright ones have a border together.
fn share(kind: EyeKind) -> f64 { if kind == EyeKind::Tall { 1.02 } else { 0.94 } }
impl Eyes {
    /// `size` and `head` are radii in meters. Without a size they are as large as the head can carry.
    #[allow(clippy::too_many_arguments)]
    pub fn new(kind: EyeKind, count: u32, size: Option<f64>, apart: f64, tilt: Option<f64>, top: bool, head: f64, dyed: Dyed<EYE>) -> Eyes {
        let cut = cut(kind);
        let r = (size.unwrap_or(0.34 * head) * cut.fit).min(cut.cap * head);
        let wide = cut.rows[REST].w;
        let seat = |az: f64, el: f64, size: f64, side: f64| {
            let (az, el) = (clamp(beside(az, apart / 0.7) * RAD, 0.08, 1.25), if top { 45.0 + 0.5 * el } else { el } * RAD);
            let room = if side == 0.0 { 0.62 * head } else { share(kind) * head * az.sin() / wide };
            Seat { az: if side == 0.0 { 0.0 } else { az }, el, r: (r * size).min(room), side: if side == 0.0 { 1.0 } else { side } }
        };
        let pair = |az: f64, el: f64, size: f64| [-1.0, 1.0].map(|side| seat(az, el, size, side));
        // Those that share a border sit by their size and not by an angle
        let az = if kind == EyeKind::Tall { (0.6 * r / head).min(0.9).asin() / RAD } else { cut.az };
        let mut seats: Vec<Seat> = match count { 0 | 1 => vec![seat(0.0, 10.0, 1.45, 0.0)], 2 | 3 => pair(az, cut.el, 1.0).to_vec(), _ => [pair(az.min(17.0).max(0.62 * r / head / RAD), 6.0, 0.72), pair(34.0, 14.0, 0.46), pair(24.0, 30.0, 0.3)].concat() };
        match count { 3 => seats.push(seat(0.0, 32.0, 0.8, 0.0)), 4 | 5 => { seats.truncate(4); if count == 5 { seats.push(seat(0.0, 40.0, 0.3, 0.0)); } } _ => {} }
        Eyes { kind, seats, tilt: tilt.unwrap_or(cut.tilt) * RAD, dyed, top }
    }
    /// How much of a turn toward something the head has to do for them
    pub fn turns(&self) -> f64 { cut(self.kind).turns }
    /// The lowest point of the main pair, as an angle
    fn under(&self, head: f64) -> f64 { let (s, cut) = (&self.seats[0], cut(self.kind)); s.el - (s.r * cut.rows[REST].bottom.max(cut.fold) / head).min(0.9).asin() }

    fn state(&self, i: usize, c: V3, r: f64, [x, y, out]: [V3; 3], bed: Bed, look: [f64; 2], m: &Mood) -> EyeState {
        let gaze = if i < 2 { m.gaze } else { m.late };
        // A blink starts in the main pair and travels outward. Heavy lids don't even manage it together.
        let after = (i / 2 + (self.kind == EyeKind::Heavy && i == 0) as usize) as f64 * 2.0 / 24.0;
        let blink = m.blinks.map_or(0.0, |who| blink(m.t - after, who, cut(self.kind).slow));
        // Slanting eyes look as if they were up to something when the mouth smiles, so they come to rest for it
        EyeState {
            c, r, out, gaze: norm(sub(gaze, c)), look, kind: self.kind, x, y, tilt: self.tilt * (1.0 - 0.8 * m.smile), bulge: cut(self.kind).bulge, bed, lid: m.lid.max(blink), sleep: m.sleep, smile: m.smile, startle: m.startle, wide: m.wide,
            colors: self.dyed.colors, index: i as u8, stalk: false, view: m.view, key: m.key, px: r * m.lens * 2.0 / len(sub(m.view, c)).max(0.1), t: m.t, patches: 0..0,
        }
    }
    fn put(&self, mut e: EyeState, body: &mut Flesh) {
        let first = body.patches.len();
        body.patches.extend(patches(&e).into_iter().zip(self.dyed.tints).map(|(p, t)| p.tinted(t)));
        e.patches = first..body.patches.len();
        body.eyes.push(e);
    }

    /// On the skin of a head
    pub fn wear(&self, h: &Head, m: &Mood, piece: Piece, tint: u8, body: &mut Flesh) {
        let rise = if h.nods { 0.3 * m.sleep } else { 0.0 };
        let at = |s: &Seat| (h.skin)(s.side * s.az, s.el + rise);
        let mid = { let (a, b) = (at(&self.seats[0]).0, at(&self.seats[self.seats.len().min(2) - 1]).0); mix3(a, b, 0.5) };
        for (i, s) in self.seats.iter().enumerate() {
            let (q, n) = at(s);
            // Not every head is as wide as a ball, or as high
            let rest = &cut(self.kind).rows[REST];
            let high = 0.9 * dot(sub((h.skin)(s.side * s.az, s.el + 60.0 * RAD).0, (h.skin)(s.side * s.az, s.el).0), h.up).max(0.2 * h.r) / rest.top.max(cut(self.kind).fold);
            let s = &Seat { r: if s.az == 0.0 { s.r } else { s.r.min(share(self.kind) * dot(sub(q, mid), h.x).abs() / rest.w) }.min(if self.top { f64::MAX } else { high }), ..*s };
            let gaze = if i < 2 { m.gaze } else { m.late };
            if self.top {
                let up = norm(add(mul(h.up, 0.8), n));
                self.on_ball(i, mad(q, up, 0.35 * s.r), 1.15 * s.r, norm(add(mul(h.f, 1.0), mul(n, 0.35))), h.up, s.side, gaze, m, piece, tint, body);
                continue;
            }
            let [x, y, n] = h.plate(n);
            let x = mul(x, s.side);
            let [near, far, high] = cut(self.kind).reach;
            let bed = h.bed([-near, -high], [far, high], q, s.r, [x, y, n], [s.side * s.az, s.el + rise], s.side);
            // Both eyes of a pair look the same way, as if they were one. But the more of a ball they are, the more each has to turn for itself.
            let ([right, up], own) = (look(norm(sub(gaze, mid)), h.x, h.up, h.f), look(norm(sub(gaze, q)), x, y, n));
            let ball = if self.kind == EyeKind::Hollow { 0.0 } else { (0.3 + 0.7 * cut(self.kind).bulge).min(1.0) };
            self.put(self.state(i, q, s.r, [x, y, n], bed, [mix(right * s.side, own[0], ball), mix(up, own[1], ball)], m), body);
        }
    }

    /// On a ball of skin at the end of something, `b` is its radius. Here every eye looks for itself.
    #[allow(clippy::too_many_arguments)]
    pub fn on_ball(&self, i: usize, c: V3, b: f64, out: V3, up: V3, side: f64, gaze: V3, m: &Mood, piece: Piece, tint: u8, body: &mut Flesh) {
        let cut = cut(self.kind);
        // As round as the eye on it, so an upright one stands on a paddle
        let [w, h] = cut.ball;
        let r = b / (w * h).sqrt() / 1.08 * if self.kind == EyeKind::Bead { 0.6 } else { 1.0 };
        let [w, h, deep] = [w, h, w.min(h)].map(|v| 1.08 * v);
        let right = norm(cross(up, out));
        let (x, y) = (mul(right, side), cross(out, right));
        body.patches.push(Patch::build(Mat::Skin, piece, 45, 15, PatchSpec { outward: Some(c), wrap: true }, |u, v| {
            let ((sa, ca), (se, ce)) = ((u * TAU).sin_cos(), (v * PI).sin_cos());
            mad(mad(mad(c, x, r * w * ca * se), y, r * h * sa * se), out, r * deep * ce)
        }).tinted(tint));
        let d = norm(sub(gaze, c));
        let front = mad(c, out, r * deep);
        let mut e = self.state(i, front, r, [x, y, out], Bed::ball([w, h, deep]), look(d, x, y, out), m);
        // The ball does most of the standing out
        (e.stalk, e.bulge, e.tilt) = (true, 0.4 * e.bulge, if self.kind == EyeKind::Slit && !self.top { 0.0 } else { e.tilt });
        self.put(e, body);
    }
}

/// How far around a head anything of a face may be, in degrees from the nose
const AROUND: f64 = 62.0;

/// The mouth of a script
#[derive(Clone, Debug)]
pub struct Lips { kind: MouthKind, r: f64, el: f64, dyed: Dyed<MOUTH> }
impl Lips {
    /// `wide` in meters. It sits close below the eyes on the same head, if there are any.
    pub fn new(kind: MouthKind, wide: f64, head: f64, eyes: Option<&Eyes>, dyed: Dyed<MOUTH>) -> Lips {
        let gap = if kind == MouthKind::Small { 0.12 } else { 0.22 };
        let el = eyes.filter(|e| !e.top).map_or(-0.15, |e| clamp(e.under(head) - gap, -0.8, -0.12));
        // One runs around the head, however wide the script wants it
        let r = if kind == MouthKind::Long { head * (AROUND * RAD).sin() * el.cos() } else { (0.5 * wide).min(0.62 * head) };
        Lips { kind, r: r.max(1e-3), el, dyed }
    }
    pub fn wear(&self, h: &Head, m: &Mood, body: &mut Flesh) {
        let (c, n) = (h.skin)(0.0, self.el);
        let [x, y, n] = h.plate(n);
        let [w, high] = MouthState::reach(self.kind);
        // On a narrow head there is less room to run around
        let r = self.r.min(dot(sub((h.skin)(AROUND * RAD, self.el).0, c), x).abs().max(0.2 * h.r));
        let bed = h.bed([-w, -high], [w, high], c, r, [x, y, n], [0.0, self.el], 1.0);
        let state = MouthState {
            c, r, out: n, kind: self.kind, x, y, bed, head: h.r / r, smile: smooth(0.3, 1.35, m.mouth.smile) * (1.0 - m.sleep), open: smooth(0.32, 1.0, m.mouth.open), sleep: m.sleep,
            colors: self.dyed.colors, view: m.view, px: r * m.lens * 2.0 / len(sub(m.view, c)).max(0.1), t: m.t, patches: body.patches.len()..body.patches.len() + MOUTH,
        };
        body.patches.extend(mouth_patches(&state).into_iter().zip(self.dyed.tints).map(|(p, t)| p.tinted(t)));
        body.mouths.push(state);
    }
}
