//! A soft round body that stands on arms. Takes a pose, returns patches that any look can use.
//! What it looks like comes from a make block: the outline, how many arms, how long and how thick.
use crate::{face::*, flesh::*, walk::*, acting::Pose};
use arveni::model::Amount;
use g_core::*;

/// One arm doing something other than standing
#[derive(Clone, Copy, Debug)]
pub struct Reach { pub arm: usize, pub amount: f64, pub to: V3, /** Which way the arm bows out on its way there */ pub bow: V3 }

#[derive(Clone, Copy)]
pub struct Foot { p: V3, phase: f64, lift: f64, tail: f64, curl: f64, snake: f64, pitch: f64, dir: V3 }

/// Where the arms are that wave and catch, seen from ahead
pub const SIDE: f64 = 2.5 / 8.0 * TAU;

/// How the head sits right now
#[derive(Clone, Copy, Debug)]
pub struct Skull { pub neck: V3, pub up: V3, pub yaw: f64, pub squash: f64, pub s: f64 }

/// Every outline is stretched to reach from here to here, in units of `s`, so that one way of moving fits all bodies
const LOW: f64 = -0.08;
const TOP: f64 = 1.03;
/// How high the eyes of a body are that is a head at the same time
const EYES: f64 = 0.47;
/// Spots by angle, height and size. The first ones are placed by hand, clear of the face, the others by chance.
const SPOTS: [[f64; 3]; 9] = [[2.2, 0.8, 0.11], [-1.35, 0.76, 0.09], [-0.95, 0.88, 0.06], [1.25, 0.86, 0.075], [1.55, 0.66, 0.055], [-1.75, 0.58, 0.07], [0.35, 0.86, 0.05], [3.0, 0.6, 0.12], [-2.5, 0.75, 0.1]];

/// What a body on arms is like. Lengths are in units of `s`, the meters in one.
#[derive(Clone, Debug)]
pub struct Armed {
    pub s: f64,
    /// Radius and height from top to bottom, and how deep it is compared to its width
    outline: Vec<[f64; 2]>, deep: f64,
    /// How many arms, and how long: 1 lets them lie as far around the body as it is wide
    pub n: usize, pub long: f64,
    /// Where they leave the body, how thick they are there, and every how many rows they have a sucker
    root: f64, thick: f64, suckers: usize, tint: u8,
    spots: Vec<[f64; 3]>, spot_tint: u8,
    pub eyes: Option<Eyes>, pub mouth: Option<Lips>,
    /// The widest radius, the one of the head where something sits on it, and how much higher long arms carry the body
    pub wide: f64, pub head: f64, pub high: f64,
}

fn level(outline: &[[f64; 2]], y: f64, steps: usize) -> f64 { let (mut a, mut b) = (0.0, 1.0); for _ in 0..steps { let m = (a + b) / 2.0; if spline(outline, m)[1] > y { a = m } else { b = m } } a }

impl Armed {
    /// `outline` in meters, `size` times as big
    pub fn new(mut outline: Vec<[f64; 2]>, deep: f64, size: f64) -> Armed {
        if outline[0][0] > 0.02 { let top = outline[0][1]; outline.insert(0, [0.0, top]); }
        let (top, low) = outline.iter().fold((f64::MIN, f64::MAX), |(a, b), p| (a.max(p[1]), b.min(p[1])));
        let k = (TOP - LOW) / (top - low).max(0.02);
        for p in &mut outline { *p = [p[0] * k, (p[1] - low) * k + LOW]; }
        let at = |y: f64| spline(&outline, level(&outline, y, 60))[0].max(0.05);
        let (root, head) = (0.45793988275123393 * at(0.1), (0.8653039808501896 * at(TOP - 0.075)).min(0.45));
        let wide = outline.iter().map(|p| p[0]).fold(0.05, f64::max);
        Armed { s: size / k, deep: 0.96 * deep, n: 0, long: 1.0, root, thick: 0.1, suckers: 0, tint: 0, spots: vec![], spot_tint: 0, eyes: None, mouth: None, wide, head, high: 0.0, outline }
    }
    /// Lengths in meters at size 1, as the script gives them
    pub fn arms(&mut self, count: u32, long: f64, thick: f64, suckers: Amount, size: f64, tint: u8) {
        self.n = count.clamp(3, 16) as usize;
        self.long = clamp(long * size / self.s / 1.3, 0.15, 4.0);
        self.thick = thick / 2.0 * size / self.s;
        self.suckers = match suckers { Amount::None => 0, Amount::Few => 3, Amount::Some => 2, Amount::Many => 1 };
        self.high = 0.12 * (self.long - 1.0).max(0.0);
        self.tint = tint;
    }
    pub fn spots(&mut self, count: u32, size: f64, tint: u8) {
        let by_chance = (0..400).map(|i| [(hash(i, 17) - 0.5) * TAU, mix(0.2, 0.95, hash(i, 31)), mix(0.045, 0.12, hash(i, 47))]).filter(|[az, y, _]| az.abs() > 1.15 || *y > 0.8);
        self.spots = SPOTS.into_iter().chain(by_chance).take(count as usize).map(|[az, y, r]| [az, y, r * size / 0.1]).collect();
        self.spot_tint = tint;
    }
    /// Radius of what counts as its head, in meters
    pub fn head_r(&self) -> f64 { self.wide_at(EYES) * self.s }
    fn wide_at(&self, y: f64) -> f64 { spline(&self.outline, level(&self.outline, y, 22))[0] }

    pub fn angle(&self, k: usize) -> f64 { (k as f64 + 0.5) / self.n as f64 * TAU }
    /// The arm that points most nearly this way, seen from ahead
    pub fn arm_at(&self, az: f64) -> usize { (0..self.n).min_by(|a, b| wrap(self.angle(*a) - az).abs().total_cmp(&wrap(self.angle(*b) - az).abs())).unwrap_or(0) }
    /// The arm that points most nearly along `dir` without crossing the face
    pub fn arm_toward(&self, yaw: f64, dir: V3) -> usize {
        let az = heading(dir) - yaw;
        (0..self.n).filter(|k| wrap(self.angle(*k)).abs() > 1.0).min_by(|a, b| wrap(self.angle(*a) - az).abs().total_cmp(&wrap(self.angle(*b) - az).abs())).unwrap_or_else(|| self.arm_at(SIDE))
    }
    /// Every how many arms the next one steps when it runs: neighbors never step together
    fn gallop(&self) -> usize {
        fn common(a: usize, b: usize) -> usize { if b == 0 { a } else { common(b, a % b) } }
        (1..self.n).filter(|m| common(*m, self.n) == 1).min_by(|a, b| (*a as f64 / self.n as f64 - 0.375).abs().total_cmp(&(*b as f64 / self.n as f64 - 0.375).abs())).unwrap_or(1)
    }
    /// How far from the middle a foot rests
    pub fn stance(&self) -> f64 { self.root + 0.39 * self.long }
    /// Standing at ease, on flat ground
    pub fn at_rest(&self) -> Skull { Skull { neck: [0.0, (0.2 + self.high) * self.s, 0.0], up: Y, yaw: 0.0, squash: 1.0, s: self.s } }
    /// Where something on its head sits, how high the top of the outline is over the neck
    pub fn crown(&self) -> f64 { TOP - 0.25 * self.head }
}

/// The feet for each way of moving, blended by weight. `yaw_of(k)` lets every foot turn in its own time.
/// `steps` are the places a walk has chosen for them.
pub fn plant(b: &Armed, p: &Pose, neck: V3, t: f64, ground: Ground, yaw_of: impl Fn(usize) -> f64, steps: Option<&Steps>) -> Vec<Foot> {
    let (f, x) = axes(p.yaw);
    let (s, far, arch) = (b.s, b.long, 1.0 + 0.6 * (b.long - 1.0).max(-0.5));
    let (near, by) = (b.root + 0.25 * far, b.gallop() as f64 / b.n as f64);
    (0..b.n).map(|k| {
        let kf = k as f64;
        let az = b.angle(k);
        let o = add(mul(x, az.sin()), mul(f, az.cos()));
        let (wob, wob2) = (noise(t * 0.55 + kf * 7.1, kf, 0.0), noise(t * 0.8 + kf * 3.3, kf + 50.0, 0.0));
        let late = yaw_of(k);
        let turning = clamp01(wrap(p.yaw - late).abs() * 2.6) * p.sit; // a foot lifts to follow a turn
        let rest = home(b, k, p.root, late).0;
        let Placed { p: rest, out, up, kept } = steps.and_then(|w| w.foot(k, t, s, (rest, o))).unwrap_or(Placed { p: rest, out: o, up: 0.0, kept: 0.0 });
        let going = p.step.glide;
        let phase = (p.gait / p.stride + kf * by).rem_euclid(1.0);
        let swing = phase > 0.55;
        let slide = if swing { mix(-0.5, 0.5, smooth(0.55, 1.0, phase)) } else { mix(0.5, -0.5, phase / 0.55) };
        let step = add(mad(p.root, o, near * s), mul(f, slide * p.stride * 0.55)); // planted feet stay where they land
        let hop = if swing { ((phase - 0.55) / 0.45 * std::f64::consts::PI).sin() } else { 0.0 };
        let float = add(mad(neck, o, near * s), add(mul(p.vel, -0.075), [0.0, ((-0.38 + 0.08 * wob) * arch - b.high) * s, 0.0]));
        let mut q = add(add(mul(rest, p.sit), mul(step, p.run)), mul(float, p.air));
        let g = ground(q[0], q[2]) + 0.03 * s;
        q[1] = mix(g + hop * p.run * 0.24 * s + (turning * 0.13 * (1.0 - kept) + up * 0.2 * p.sit) * s, float[1], p.air);
        Foot {
            p: q, phase: kf * 1.9 + t * (0.9 + 5.0 * p.run),
            lift: ((0.16 + 0.2 * up) * p.sit + (0.24 + 0.2 * hop) * p.run + 0.05 * p.air) * arch,
            tail: ((0.74 - 0.12 * going - 0.1 * up) * p.sit + 0.42 * p.run + 0.55 * p.air) * far,
            curl: (0.46 + 0.16 * wob2 + 0.7 * up) * p.sit + 0.2 * p.run + (0.34 + 0.1 * wob) * p.air,
            snake: (0.34 + 0.16 * wob) * (1.0 - 0.4 * going) * p.sit + 0.25 * p.run + 0.4 * p.air,
            pitch: 0.5 * up * p.sit + (0.25 + 0.6 * hop) * p.run - 0.7 * p.air,
            dir: if p.air + p.run > 0.5 { norm(mad(o, f, -0.7 * (p.run + p.air))) } else { out },
        }
    }).collect()
}

/// Points on the body as it sits right now
struct Bearing<'a> { b: &'a Armed, h: Skull, x: V3, f: V3, wide: f64 }
impl<'a> Bearing<'a> {
    fn new(b: &'a Armed, h: &Skull) -> Self {
        let x = norm(cross(h.up, axes(h.yaw).0));
        Bearing { b, h: *h, x, f: cross(x, h.up), wide: 1.0 / h.squash.sqrt() }
    }
    fn local(&self, a: f64, b: f64, c: f64) -> V3 { let s = self.h.s; add(self.h.neck, add(add(mul(self.x, a * s * self.wide), mul(self.h.up, b * s * self.h.squash)), mul(self.f, c * s * self.wide))) }
    fn head(&self, az: f64, v: f64) -> V3 {
        let [w, y] = spline(&self.b.outline, v);
        let w = w.max(0.0);
        self.local(az.sin() * w, y, az.cos() * w * self.b.deep - 0.15 * smooth(0.45, 1.05, y))
    }
    fn core(&self) -> V3 { self.local(0.0, 0.45, 0.0) }
    fn skin_at(&self, az: f64, y: f64) -> (V3, V3) {
        let (v, e) = (level(&self.b.outline, y, 22), 0.02);
        let p = self.head(az, v);
        let n = norm(cross(sub(self.head(az + e, v), self.head(az - e, v)), sub(self.head(az, v - e), self.head(az, v + e))));
        (p, if dot(n, sub(p, self.core())) < 0.0 { mul(n, -1.0) } else { n })
    }
}
impl Armed {
    /// The body by itself. Other parts may grow on it before it gets its face and arms.
    pub fn body(&self, h: &Skull, tint: u8) -> Patch {
        let q = Bearing::new(self, h);
        Patch::build(Mat::Skin, Piece::Head, 41, 26, PatchSpec { outward: Some(q.core()), wrap: true }, |a, v| q.head(a * TAU, v)).tinted(tint)
    }

    /// Spots, face and arms. Returns the top of the head and the middle of the body.
    #[allow(clippy::too_many_arguments)]
    pub fn dress(&self, out: &mut Flesh, tint: u8, h: &Skull, feet: &[Foot], reaches: &[Reach], mood: &Mood, ground: Ground) -> (V3, V3) {
        let (q, s, u) = (Bearing::new(self, h), h.s, h.up);
        let (x, f, core) = (q.x, q.f, q.core());
        let spec = |wrap| PatchSpec { outward: Some(core), wrap };
        let slim = 0.565 / self.wide; // on a wide body the same angle is a longer way
        let mut decal = |mat, piece, tint, az: f64, y: f64, wa: f64, wy: f64, lift: f64| out.patches.push(Patch::build(mat, piece, 15, 4, spec(false), |a, v| {
            let (sa, ca) = (a * TAU).sin_cos();
            let (p, n) = q.skin_at(az + ca * v * wa, y + sa * v * wy);
            mad(p, n, lift * s)
        }).tinted(tint));
        for [az, y, r] in &self.spots { decal(Mat::Spot, Piece::Spot, self.spot_tint, *az, *y, r / 0.52 * slim, r * 0.85, 0.006); }
        // Up from the middle of the eyes it is a ball, whatever the outline does there
        let round = self.wide_at(EYES);
        let skin = FRONT.kept(|k| { let [az, el] = FRONT.angles(k); q.skin_at(az, clamp(EYES - 0.1 * round + round * el.sin(), LOW + 0.02, TOP - 0.02)) });
        let head = Head { skin: &skin, r: round * s * q.wide, f, x, up: u, nods: true };
        if let Some(e) = &self.eyes { e.wear(&head, mood, Piece::Made(u8::MAX), tint, out); }
        if let Some(m) = &self.mouth { m.wear(&head, mood, out); }

        // Arms: a bezier from body to foot, then a tail that lies down and curls
        const L: usize = 26;
        let far = self.long;
        let rad = |v: f64| s * self.thick / 0.142 * (0.128 * (1.0 - v).max(0.0).powf(0.8) + 0.014);
        for (k, foot) in feet.iter().enumerate() {
            let (sa, ca) = self.angle(k).sin_cos();
            let dir = norm(add(mul(x, sa), mul(f, ca)));
            let from = q.local(sa * self.root, 0.1, ca * self.root * 0.16 / 0.17 * self.deep / 0.96);
            let o = norm(flat(dir));
            let mut pts = Vec::with_capacity(L + 1);
            let (b1, b2) = (add(mad(from, dir, 0.3 * far * s), mul(u, -0.03 * s)), add(mad(foot.p, o, -0.24 * far * s), [0.0, (0.1 + foot.lift) * s, 0.0]));
            for i in 0..=12 { pts.push(bezier(from, b1, b2, foot.p, i as f64 / 12.0)); }
            let d = norm(mix3(o, foot.dir, 0.6));
            let axis = norm(cross(d, Y));
            let (mut p, mut ang) = (foot.p, foot.pitch);
            for i in 1..=L - 12 {
                let v = i as f64 / (L - 12) as f64;
                ang += foot.curl * v * v * 0.55;
                let h = rotate(rotate(d, Y, foot.snake * (v * 4.0 + foot.phase).sin()), axis, ang);
                p = mad(p, h, foot.tail * s / (L - 12) as f64);
                pts.push(p);
            }
            for r in reaches.iter().filter(|r| r.arm == k && r.amount > 0.0) {
                let (b1, b2) = (add(mad(from, dir, 1.15 * s), mul(u, -0.05 * s)), add(add(r.to, r.bow), mul(add(mul(u, -0.62), mul(dir, 0.62)), s))); // around the head, not through it
                for (i, q) in pts.iter_mut().enumerate() { *q = mix3(*q, bezier(from, b1, b2, r.to, i as f64 / L as f64), r.amount); }
            }
            for (i, q) in pts.iter_mut().enumerate().skip(3) { q[1] = q[1].max(ground(q[0], q[2]) + rad(i as f64 / L as f64) * 0.75); }
            let widths = (0..=L).map(|i| rad(i as f64 / L as f64)).collect();
            let start = norm(cross(norm(sub(pts[1], pts[0])), u));
            let (mut skin, frames) = tube(Mat::Skin, Piece::Arm(k as u8), 13, pts, widths, start, 0.92);
            for j in 0..7 { for i in 0..13 { let q = j * 13 + i; skin.n[q] = norm(mix3(norm(sub(skin.p[q], core)), skin.n[q], j as f64 / 7.0)); } } // melts into the head
            let (pts, widths) = skin.spine.as_ref().expect("a tube has a spine");
            for (i, j) in (6..L).step_by(self.suckers.max(1)).enumerate() {
                if self.suckers == 0 { break; }
                let (side, up) = frames[j];
                let n = norm(add(mul(up, -1.0), mul(side, if i % 2 == 1 { 0.45 } else { -0.45 })));
                out.discs.push(Disc { p: mad(pts[j], n, widths[j] * 0.99), n, r: widths[j] * 0.44, mat: Mat::Sucker, tint: self.tint, piece: Piece::Arm(k as u8) });
            }
            out.tips.push(pts[L]);
            out.patches.push(skin.tinted(self.tint));
        }
        (q.head(0.0, 0.0), core)
    }
}
