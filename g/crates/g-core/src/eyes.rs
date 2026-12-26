//! Eyes and mouths. All kinds are made in one way: a few areas on the skin, each between two curves, in the same nine slots.
//! The world builds patches from the slots and flat looks draw their outlines, so both always agree.
//! What makes one kind different from another is written here and nowhere else.
use crate::{math::*, surface::*};
use arveni::model::{EyeKind, MouthKind, Time};
use std::{f64::consts::PI, ops::Range};

/// What a mark is for, so that a look can choose its tool without knowing the kind
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role { Field, Dark, Line, Light, Glint, Lid }

/// One area of an eye or a mouth as it can be seen now. Draw them in order, each over the ones before.
#[derive(Clone, Debug)]
pub struct Mark {
    pub role: Role,
    /// Closed outline, and which way it faces: out of the head
    pub line: Vec<V3>, pub n: V3,
    /// sRGB in daylight, like the colors of a [`crate::state::Tint`]
    pub color: V3,
    /// Meters over the skin
    pub lift: f64,
    /// How brightly it shines by itself, 0 to 1
    pub glow: f64,
    /// Which of the nine areas of its eye, or of the four of its mouth, this is. The same one in every frame, seen or not.
    pub slot: usize,
}

// ---- the skin below ----

/// Points across the skin at which its height is known
pub const BED: usize = 11;
/// The points stand as they would on a ball seen from the front, as far around as this
const ROUND: f64 = 62.0 * PI / 180.0;
/// Its sine, which is needed for every single point of a face
const SIN_ROUND: f64 = 0.882_947_592_858_927;
/// How the skin falls away around a feature: heights over the plane through its middle, everything in radii of the feature.
/// It is measured on the body itself, so whatever is drawn there bends with it.
#[derive(Clone, Copy, Debug)]
pub struct Bed {
    lo: [f64; 2], hi: [f64; 2], z: [[f64; BED]; BED],
    /// Half its width, height and depth, if the skin is a ball for this feature alone
    ball: Option<V3>,
}
impl Bed {
    /// `height(x, y)` for the area from `lo` to `hi`
    pub fn new(lo: [f64; 2], hi: [f64; 2], mut height: impl FnMut(f64, f64) -> f64) -> Bed {
        let at = |k: usize, i: usize| mix(lo[k], hi[k], 0.5 + 0.5 * ((i as f64 / (BED - 1) as f64 * 2.0 - 1.0) * ROUND).sin() / SIN_ROUND);
        Bed { lo, hi, z: std::array::from_fn(|j| std::array::from_fn(|i| height(at(0, i), at(1, j)))), ball: None }
    }
    pub const FLAT: Bed = Bed { lo: [-1.0; 2], hi: [1.0; 2], z: [[0.0; BED]; BED], ball: None };
    pub fn ball(size: V3) -> Bed { Bed { ball: Some(size), ..Bed::FLAT } }
    /// The height at a point, and how fast it grows to the right and up
    pub fn at(&self, x: f64, y: f64) -> [f64; 3] {
        if let Some([w, h, deep]) = self.ball {
            let s = (1.0 - (x / w).powi(2) - (y / h).powi(2)).max(1e-12).sqrt();
            return [deep * (s - 1.0), -deep * x / (w * w * s), -deep * y / (h * h * s)];
        }
        // Which two points it lies between, how far along, and how many points there are to a radius
        let place = |v: f64, k: usize| {
            let size = (self.hi[k] - self.lo[k]).max(1e-6);
            let q = clamp((v - self.lo[k]) / size * 2.0 - 1.0, -1.0, 1.0) * SIN_ROUND;
            let t = (q.asin() / ROUND * 0.5 + 0.5) * (BED - 1) as f64;
            let i = (t as usize).min(BED - 2);
            (i, t - i as f64, (BED - 1) as f64 * SIN_ROUND / (ROUND * size * (1.0 - q * q).sqrt()))
        };
        let ((i, u, across), (j, v, along)) = (place(x, 0), place(y, 1));
        // A smooth curve through four neighbors, and how steep it is. Past the edge it goes straight on.
        let curve = |a: [f64; 4], t: f64| {
            let [b, c, d] = [a[2] - a[0], 2.0 * a[0] - 5.0 * a[1] + 4.0 * a[2] - a[3], 3.0 * (a[1] - a[2]) + a[3] - a[0]];
            [a[1] + 0.5 * t * (b + t * (c + t * d)), 0.5 * (b + t * (2.0 * c + 3.0 * t * d))]
        };
        let row = |j: usize| { let z = &self.z[j]; curve([if i > 0 { z[i - 1] } else { 2.0 * z[0] - z[1] }, z[i], z[i + 1], if i + 2 < BED { z[i + 2] } else { 2.0 * z[BED - 1] - z[BED - 2] }], u) };
        let (b, c) = (row(j), row(j + 1));
        let past = |near: [f64; 2], far: [f64; 2]| [0, 1].map(|k| 2.0 * near[k] - far[k]);
        let (a, d) = (if j > 0 { row(j - 1) } else { past(b, c) }, if j + 2 < BED { row(j + 2) } else { past(c, b) });
        let [[high, up], [right, _]] = [0, 1].map(|k| curve([a[k], b[k], c[k], d[k]], v));
        [high, right * across, up * along]
    }
}

// ---- openings ----

/// How far something is open: half its width, its upper and lower edge, and how far the whole of it bows up or, asleep, down.
/// `up` and `low` are the two powers of each edge: 2 and 2 make an ellipse, 2 and 1 a point at both ends, 6 and 6 a box.
#[derive(Clone, Copy, Debug)]
pub struct Row { pub w: f64, pub top: f64, pub bottom: f64, pub arc: f64, pub up: [f64; 2], pub low: [f64; 2] }
impl Row {
    fn swell(&self, x: f64, [p, q]: [f64; 2]) -> f64 { (1.0 - (x / self.w).abs().powf(p)).max(0.0).powf(1.0 / q) }
    fn bow(&self, x: f64) -> f64 { self.arc * (1.0 - (x / self.w).powi(2)).max(-1.0) }
    pub fn hi(&self, x: f64) -> f64 { self.top * self.swell(x, self.up) + self.bow(x) }
    pub fn lo(&self, x: f64) -> f64 { -self.bottom * self.swell(x, self.low) + self.bow(x) }
    fn edges(&self, x: f64) -> (f64, f64) { if x.abs() > self.w { (0.0, -1.0) } else { (self.lo(x), self.hi(x)) } }
    fn mix(&self, b: &Row, t: f64) -> Row {
        let two = |a: [f64; 2], b: [f64; 2]| [mix(a[0], b[0], t), mix(a[1], b[1], t)];
        Row { w: mix(self.w, b.w, t), top: mix(self.top, b.top, t), bottom: mix(self.bottom, b.bottom, t), arc: mix(self.arc, b.arc, t), up: two(self.up, b.up), low: two(self.low, b.low) }
    }
    const fn cut(self, up: [f64; 2], low: [f64; 2]) -> Row { Row { up, low, ..self } }
}
const fn oval(w: f64, top: f64, bottom: f64, arc: f64) -> Row { Row { w, top, bottom, arc, up: [2.0, 2.0], low: [2.0, 2.0] } }
const fn leaf(w: f64, top: f64, bottom: f64, arc: f64) -> Row { oval(w, top, bottom, arc).cut([2.0, 1.0], [2.0, 1.0]) }
/// Straight across the top
const fn flat(w: f64, top: f64, bottom: f64) -> Row { oval(w, top, bottom, 0.0).cut([6.0, 6.0], [2.0, 2.0]) }
/// Lids that meet in two corners
const fn ball(w: f64, top: f64, bottom: f64) -> Row { oval(w, top, bottom, 0.0).cut([2.0, 1.35], [2.0, 1.35]) }
/// Round above and flat below, like a door in a wall
const fn arch(w: f64, top: f64, bottom: f64) -> Row { oval(w, top, bottom, 0.0).cut([2.0, 2.0], [4.0, 3.0]) }
const fn pod(top: f64, bottom: f64, arc: f64) -> Row { oval(1.0, top, bottom, arc).cut([2.0, 1.4], [2.0, 1.4]) }

/// Order of the rows of an eye
pub const REST: usize = 0;
pub const BLINK: usize = 1;
pub const DOZE: usize = 2;
pub const STARTLED: usize = 3;
pub const SMILE: usize = 4;

/// Everything about a kind of eyes that is a number. Lengths are in radii of the eye, angles in degrees.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub rows: [Row; 5],
    /// Its radius compared to the size a script gives, and the most it may be of its head
    pub fit: f64, pub cap: f64,
    /// Where a pair sits on a head, and how far the outer ends are turned up
    pub az: f64, pub el: f64, pub tilt: f64,
    /// How high it stands out in the middle, and the ball of skin it sits on at the end of a stalk: half its width and height
    pub bulge: f64, pub ball: [f64; 2],
    /// Radius of the skin that stands around it for good, if any does
    pub fold: f64,
    /// How far what it looks with can go: to the side, up and down
    pub travel: [f64; 3],
    /// How far it reaches at most: toward the nose, away from it, and up and down
    pub reach: [f64; 3],
    /// How long its blinks are, and how much of a turn toward something the head does for it, because nothing in the eye shows it
    pub slow: f64, pub turns: f64,
}
const CUTS: [Cut; 9] = [
    // bead: a small matte dot, hardly thicker than a drop of paint
    Cut { rows: [oval(1.0, 1.0, 1.0, 0.0), oval(1.25, 0.11, 0.11, -0.1), oval(1.35, 0.1, 0.1, -0.32), oval(1.2, 1.28, 1.2, 0.0), oval(1.35, 0.13, 0.13, 0.5)],
        fit: 0.3, cap: 0.17, az: 44.0, el: 0.0, tilt: 0.0, bulge: 0.3, ball: [1.0, 1.0], fold: 0.0, travel: [0.35, 0.35, 0.35], reach: [1.8, 1.8, 1.8], slow: 0.8, turns: 1.0 },
    // tall: two ovals that share a border
    Cut { rows: [oval(0.56, 1.2, 1.1, 0.0), oval(0.56, -0.5, 0.53, 0.0), oval(0.56, -0.76, 0.79, -0.1), oval(0.56, 1.7, 1.1, 0.0), oval(0.56, 1.2, -0.35, 0.0)],
        fit: 1.15, cap: 0.42, az: 0.0, el: 6.0, tilt: 0.0, bulge: 0.2, ball: [0.7, 1.72], fold: 0.0, travel: [0.24, 0.55, 0.5], reach: [0.8, 0.9, 1.8], slow: 1.0, turns: 0.6 },
    // wedge: cut straight across
    Cut { rows: [flat(1.0, 0.1, 0.85), flat(1.0, 0.1, -0.02), flat(1.0, 0.05, 0.05), oval(1.0, 0.8, 0.85, 0.0), flat(1.0, 0.1, 0.35)],
        fit: 0.9, cap: 0.42, az: 30.0, el: 10.0, tilt: 16.0, bulge: 0.3, ball: [1.05, 1.0], fold: 0.0, travel: [0.6, 0.1, 0.2], reach: [1.2, 1.2, 1.1], slow: 1.0, turns: 0.6 },
    // slit: an upright slit in a field of color
    Cut { rows: [pod(1.0, 0.9, 0.0), pod(-0.06, 0.12, 0.0), pod(-0.1, 0.16, -0.12), pod(1.12, 1.05, 0.0), pod(0.2, 0.15, 0.0)],
        fit: 0.8, cap: 0.42, az: 36.0, el: 10.0, tilt: 10.0, bulge: 0.55, ball: [1.08, 1.16], fold: 0.0, travel: [0.4, 0.25, 0.25], reach: [1.2, 1.2, 1.2], slow: 1.0, turns: 0.6 },
    // level: a dome on each side of the head, and in it a bar that lies like the horizon
    Cut { rows: [oval(1.1, 0.62, 0.56, 0.0), oval(1.12, 0.12, -0.06, 0.0), oval(1.12, 0.05, 0.02, 0.0), oval(1.1, 0.95, 0.95, 0.0), oval(1.12, 0.56, 0.02, 0.0)],
        fit: 0.85, cap: 0.3, az: 42.0, el: 22.0, tilt: 0.0, bulge: 0.7, ball: [1.22, 1.22], fold: 1.22, travel: [0.38, 0.2, 0.2], reach: [1.25, 1.25, 1.25], slow: 1.5, turns: 0.6 },
    // heavy: a ball under a thick fold of skin
    Cut { rows: [ball(0.88, 0.17, 0.6), ball(0.88, -0.42, 0.44), ball(0.88, -0.5, 0.52), ball(0.92, 0.95, 0.9), ball(0.88, 0.34, -0.04)],
        fit: 1.05, cap: 0.42, az: 30.0, el: 14.0, tilt: 0.0, bulge: 0.95, ball: [1.2, 1.2], fold: 1.16, travel: [0.45, 0.3, 0.3], reach: [1.3, 1.3, 1.5], slow: 1.8, turns: 0.6 },
    // line: ink on skin, an arc and a dot
    Cut { rows: [leaf(1.0, 0.1, 0.1, 0.28), leaf(1.0, 0.1, 0.1, 0.13), leaf(1.0, 0.06, 0.06, -0.32), leaf(1.0, 0.1, 0.1, 0.5), leaf(1.0, 0.13, 0.13, 0.62)],
        fit: 0.8, cap: 0.42, az: 28.0, el: 8.0, tilt: 0.0, bulge: 0.0, ball: [1.15, 1.15], fold: 0.0, travel: [0.5, 0.2, 0.2], reach: [1.3, 1.3, 1.3], slow: 1.0, turns: 0.9 },
    // almond: long and dark, its outline runs on past the corner
    Cut { rows: [leaf(1.65, 0.5, 0.36, 0.0), leaf(1.65, -0.1, 0.18, 0.0), leaf(1.65, -0.16, 0.22, -0.15), leaf(1.45, 0.95, 0.7, 0.0), leaf(1.6, 0.45, -0.1, 0.0)],
        fit: 0.7, cap: 0.42, az: 30.0, el: 8.0, tilt: 4.0, bulge: 0.15, ball: [1.42, 1.12], fold: 0.0, travel: [0.85, 0.12, 0.12], reach: [1.85, 2.45, 1.2], slow: 1.0, turns: 0.6 },
    // hollow: a hole with a light deep inside
    Cut { rows: [arch(0.8, 1.15, 0.62), arch(0.8, 1.15, 0.62), arch(0.8, 1.15, 0.62), arch(0.92, 1.32, 0.72), arch(0.86, 1.1, 0.3)],
        fit: 1.05, cap: 0.42, az: 28.0, el: 8.0, tilt: 0.0, bulge: 0.0, ball: [1.02, 1.32], fold: 0.0, travel: [0.5, 0.5, 0.5], reach: [1.2, 1.2, 1.3], slow: 1.0, turns: 0.6 },
];
pub fn cut(kind: EyeKind) -> &'static Cut { &CUTS[kind as usize] }
/// Rest, blink, asleep, startled, smiling
pub fn rows(kind: EyeKind) -> &'static [Row; 5] { &cut(kind).rows }

// ---- areas ----

/// Points along each area and across it
pub const ALONG: usize = 25;
pub const ACROSS: usize = 13;
/// Everything between a lower and an upper edge
#[derive(Clone, Copy, Debug)]
pub struct Area { pub x: [f64; ALONG], pub lo: [f64; ALONG], pub hi: [f64; ALONG] }
/// Closer together at both ends, where outlines turn
fn eased(i: usize, n: usize) -> f64 { 0.5 - 0.5 * (i as f64 / (n - 1) as f64 * PI).cos() }
impl Area {
    /// Nothing to see
    pub const NONE: Area = Area { x: [0.0; ALONG], lo: [0.0; ALONG], hi: [0.0; ALONG] };
    /// The stretch between `from` and `to` where the upper edge is over the lower one. `edges(x)` gives lower and upper.
    pub fn new(from: f64, to: f64, edges: impl Fn(f64) -> (f64, f64)) -> Area {
        const STEPS: usize = 48;
        let open = |x: f64| { let (lo, hi) = edges(x); hi - lo > 1e-4 };
        let at = |i: usize| mix(from, to, i as f64 / STEPS as f64);
        let Some(a) = (0..=STEPS).find(|i| open(at(*i))) else { return Area::NONE };
        let b = (a..=STEPS).rev().find(|i| open(at(*i))).unwrap_or(a);
        let end = |mut inside: f64, mut outside: f64| { for _ in 0..12 { let m = (inside + outside) / 2.0; if open(m) { inside = m; } else { outside = m; } } inside };
        let (a, b) = (if a > 0 { end(at(a), at(a - 1)) } else { from }, if b < STEPS { end(at(b), at(b + 1)) } else { to });
        let mut out = Area::NONE;
        for i in 0..ALONG {
            let x = mix(a, b, eased(i, ALONG));
            let (lo, hi) = edges(x);
            (out.x[i], out.lo[i], out.hi[i]) = (x, lo.min((lo + hi) / 2.0), hi.max((lo + hi) / 2.0));
        }
        out
    }
    pub fn size(&self) -> f64 { (1..ALONG).map(|i| 0.5 * (self.x[i] - self.x[i - 1]) * (self.hi[i] - self.lo[i] + self.hi[i - 1] - self.lo[i - 1])).sum() }
    /// How much of the upright line at `x` belongs to it
    pub fn over(&self, x: f64) -> Option<[f64; 2]> {
        let i = (1..ALONG).find(|i| x >= self.x[i - 1] && x <= self.x[*i] && self.x[*i] > self.x[i - 1])?;
        let t = (x - self.x[i - 1]) / (self.x[i] - self.x[i - 1]);
        Some([mix(self.lo[i - 1], self.lo[i], t), mix(self.hi[i - 1], self.hi[i], t)])
    }
}
/// What two edges have in common
fn both(a: (f64, f64), b: (f64, f64)) -> (f64, f64) { (a.0.max(b.0), a.1.min(b.1)) }
/// An outline that may be turned: half its width and height, its powers, its middle, and how far it is turned
fn turned(w: f64, h: f64, [p, q]: [f64; 2], c: [f64; 2], by: f64) -> impl Fn(f64) -> (f64, f64) {
    const N: usize = 48;
    let (s, k) = by.sin_cos();
    let line: [[f64; 2]; N] = std::array::from_fn(|i| {
        let x = -(i as f64 / N as f64 * TAU).cos();
        let y = (1.0 - x.abs().powf(p)).max(0.0).powf(1.0 / q) * if i < N / 2 { 1.0 } else { -1.0 };
        let (x, y) = (x * w, y * h);
        [c[0] + x * k - y * s, c[1] + x * s + y * k]
    });
    move |x| span(&line, x)
}
/// Where an upright line cuts a closed outline, lowest and highest
fn span(line: &[[f64; 2]], x: f64) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for (i, a) in line.iter().enumerate() {
        let b = line[(i + 1) % line.len()];
        if (a[0] - x) * (b[0] - x) > 0.0 || a[0] == b[0] { continue; }
        let y = mix(a[1], b[1], (x - a[0]) / (b[0] - a[0]));
        (lo, hi) = (lo.min(y), hi.max(y));
    }
    if hi < lo { (0.0, -1.0) } else { (lo, hi) }
}

/// What an area lies on, over the skin
#[derive(Clone, Copy, Debug)]
enum Rise {
    Skin,
    /// A dome: half its width and height, and how high it is in the middle
    Dome([f64; 2], f64),
    /// A ball squashed to this opening, whose middle has moved, and its height for a half height of 1
    Pressed(Row, [f64; 2], f64),
    /// A fold of skin around a ball that ends at this opening. The edge is rolled in.
    Fold { ball: f64, over: f64, open: Row, upper: bool },
}
impl Rise {
    /// Where the opening it lies against begins and ends in this column
    fn edges(&self, x: f64) -> [f64; 2] {
        match self {
            Rise::Pressed(row, by, _) => [row.lo(x - by[0]) + by[1], row.hi(x - by[0]) + by[1]],
            Rise::Fold { open, .. } if x.abs() <= open.w => [open.lo(x), open.hi(x)],
            _ => [0.0; 2],
        }
    }
    fn at(&self, x: f64, y: f64, [lo, hi]: [f64; 2]) -> f64 {
        let dome = |w: f64, h: f64| (1.0 - (x / w).powi(2) - (y / h).powi(2)).max(0.0).sqrt();
        match self {
            Rise::Skin => 0.0,
            Rise::Dome([w, h], high) => high * dome(*w, *h),
            Rise::Pressed(_, _, high) => {
                let half = (hi - lo) / 2.0;
                if half < 1e-6 { 0.0 } else { high * half * (1.0 - ((y - lo) / half - 1.0).powi(2)).max(0.0).sqrt() }
            }
            Rise::Fold { ball, over, upper, .. } => {
                let t = clamp01(if *upper { y - hi } else { lo - y } / 0.16);
                let (low, high) = (ball * dome(1.0, 1.0), ball * over * dome(*over, *over) + 0.05);
                mix(low, high.max(low), (t * (2.0 - t)).sqrt())
            }
        }
    }
}

/// One of the areas of a face. There are always as many, in the same order and of the same materials. What can't be seen has no size.
#[derive(Clone, Copy, Debug)]
pub struct Slot { pub role: Role, pub mat: Mat, pub area: Area, pub color: V3, pub glow: f64, /** radii over the skin, or over the dome it lies on */ pub lift: f64, rise: Rise }

/// The frame an eye or a mouth is drawn in
struct Plate<'a> { c: V3, r: f64, out: V3, x: V3, y: V3, bed: &'a Bed, turn: (f64, f64), view: V3 }
impl Plate<'_> {
    /// A point of an area. `edges` are those of what it lies on, in the same column.
    fn at(&self, s: &Slot, x: f64, y: f64, edges: [f64; 2]) -> V3 {
        let (sin, cos) = self.turn;
        let high = s.rise.at(x, y, edges);
        let (x, y) = (x * cos - y * sin, x * sin + y * cos);
        let [skin, right, up] = self.bed.at(x, y);
        // Where the skin falls away it takes more to stay clear of it
        let steep = if let Rise::Skin | Rise::Pressed(..) = s.rise { (1.0 + right * right + up * up).sqrt().min(4.0) } else { 1.0 };
        mad(mad(mad(self.c, self.x, x * self.r), self.y, y * self.r), self.out, (skin + high + s.lift * steep) * self.r)
    }
    fn patch(&self, s: &Slot, piece: Piece) -> Patch {
        // What can't be seen still has all its points, but in one place
        if s.area.x[0] == s.area.x[ALONG - 1] {
            const N: usize = ALONG * ACROSS;
            return Patch { mat: s.mat, tint: 0, piece, nu: ALONG, nv: ACROSS, p: vec![self.at(s, s.area.x[0], s.area.lo[0], s.rise.edges(s.area.x[0])); N], n: vec![self.out; N], spine: None, glow: s.glow };
        }
        let (edges, across): ([_; ALONG], [_; ACROSS]) = (s.area.x.map(|x| s.rise.edges(x)), std::array::from_fn(|j| eased(j, ACROSS)));
        let mut p = Patch::build(s.mat, piece, ALONG, ACROSS, PatchSpec { outward: Some(mad(self.c, self.out, -99.0 * self.r)), wrap: false }, |u, v| {
            let i = (u * (ALONG - 1) as f64).round() as usize;
            self.at(s, s.area.x[i], mix(s.area.lo[i], s.area.hi[i], across[(v * (ACROSS - 1) as f64).round() as usize]), edges[i])
        });
        // Where both edges meet in one point there is no surface to tell which way it faces, so the points next to it do
        for (i, next) in [(0, 1), (ALONG - 1, ALONG - 2)] { if s.area.hi[i] - s.area.lo[i] < 1e-3 { for j in 0..ACROSS { p.n[j * ALONG + i] = p.n[j * ALONG + next]; } } }
        p.glow = s.glow;
        p
    }
    /// The outline of what can be seen of a slot from where the lens is
    fn mark(&self, s: &Slot, slot: usize) -> Option<Mark> {
        if s.area.size() < 1e-3 { return None; }
        // A rolled edge turns away from everybody, but a fold is one piece all the same
        let s = &if let Rise::Fold { ball, over, .. } = s.rise { Slot { rise: Rise::Dome([over; 2], ball * over), ..*s } } else { *s };
        let p = self.patch(s, Piece::Mouth);
        let from: Vec<f64> = p.n.iter().zip(&p.p).map(|(n, q)| dot(*n, sub(self.view, *q))).collect();
        // Once around its edge, so that the first point and the last are opposite each other, and all between them too
        const LEFT: usize = 0;
        const RIGHT: usize = ALONG - 1;
        const TOP: usize = ACROSS - 1;
        let around = [(LEFT, 8), (LEFT, 10)].into_iter().chain((0..ALONG).map(|i| (i, TOP))).chain([(RIGHT, 10), (RIGHT, 8), (RIGHT, 4), (RIGHT, 2)]).chain((0..ALONG).rev().map(|i| (i, 0))).chain([(LEFT, 2), (LEFT, 4)]);
        if from.iter().all(|f| *f > 0.0) { return Some(Mark { role: s.role, line: around.map(|(i, j)| p.p[j * ALONG + i]).collect(), n: self.out, color: s.color, lift: s.lift * self.r, glow: s.glow, slot }); }
        // The far side of a dome is behind the near one. From the middle of what can be seen, go toward each point of the edge until the surface turns away.
        let seen = from.iter().enumerate().filter(|f| *f.1 > 0.0).fold((0.0, [0.0; 2]), |(n, m), (k, _)| (n + 1.0, [m[0] + (k % ALONG) as f64, m[1] + (k / ALONG) as f64]));
        if seen.0 < 3.0 { return None; }
        // Any number at a place between four points
        let between = |[x, y]: [f64; 2]| { let (i, j) = ((x as usize).min(ALONG - 2), (y as usize).min(ACROSS - 2)); let (u, v, k) = (x - i as f64, y - j as f64, j * ALONG + i); [(k, (1.0 - u) * (1.0 - v)), (k + 1, u * (1.0 - v)), (k + ALONG, (1.0 - u) * v), (k + ALONG + 1, u * v)] };
        let facing = |at: [f64; 2]| between(at).iter().map(|(k, w)| from[*k] * w).sum::<f64>();
        let mut hub = seen.1.map(|v| v / seen.0);
        if facing(hub) <= 0.0 { let k = (0..from.len()).max_by(|a, b| from[*a].total_cmp(&from[*b]))?; hub = [(k % ALONG) as f64, (k / ALONG) as f64]; }
        let line = around.map(|(i, j)| {
            const STEPS: usize = 16;
            let on = |t: f64| [mix(hub[0], i as f64, t), mix(hub[1], j as f64, t)];
            let (mut t, mut before) = (0.0, facing(hub));
            for k in 1..=STEPS {
                let (next, now) = (k as f64 / STEPS as f64, facing(on(k as f64 / STEPS as f64)));
                if now <= 0.0 { t = mix(t, next, before / (before - now).max(1e-12)); break; }
                (t, before) = (next, now);
            }
            between(on(t)).iter().fold([0.0; 3], |q, (k, w)| mad(q, p.p[*k], *w))
        }).collect();
        Some(Mark { role: s.role, line, n: self.out, color: s.color, lift: s.lift * self.r, glow: s.glow, slot })
    }
}

// ---- eyes ----

/// How many areas an eye has, and what each of them is for
pub const EYE: usize = 9;
const BASE: usize = 0;
const FIELD: usize = 1;
const LOW: usize = 2;
const DARK: usize = 3;
const LIGHT: usize = 4;
const LINE: usize = 5;
const TAIL: usize = 6;
const UPPER: usize = 7;
const LOWER: usize = 8;
/// Everything stays this far over the skin, because nobody measures it at every point
const LOWEST: f64 = 0.032;
/// How high a line lies that is drawn over the lids
const ON_TOP: f64 = LOWEST + 0.016 * EYE as f64;

/// What each area is made of. It depends on the kind, never on the moment.
pub fn mats(kind: EyeKind) -> [(Role, Mat); EYE] {
    use Role::*;
    let line = (Line, Mat::Line);
    let base = match kind { EyeKind::Level => (Lid, Mat::Skin), EyeKind::Bead => (Field, Mat::Eye), _ => line };
    // The hole of a hollow eye takes the place of the field, because everything else lies over it
    let (field, low) = if kind == EyeKind::Hollow { ((Dark, Mat::Pupil), (Light, Mat::Light)) } else { ((Field, Mat::Eye), (Field, Mat::Eye)) };
    let light = match kind { EyeKind::Tall => (Field, Mat::Eye), EyeKind::Heavy => (Dark, Mat::Pupil), EyeKind::Hollow => (Light, Mat::Light), _ => (Glint, Mat::Glint) };
    [base, field, low, (Dark, Mat::Pupil), light, line, line, (Lid, Mat::Skin), (Lid, Mat::Skin)]
}

/// One eye at one moment
#[derive(Clone, Debug)]
pub struct EyeState {
    /// Its middle on the skin, its radius, and which way it faces
    pub c: V3, pub r: f64, pub out: V3,
    /// Toward what it looks at. `look` is what that means in the eye: away from the nose and up, both from -1 to 1.
    pub gaze: V3, pub look: [f64; 2],
    pub kind: EyeKind,
    /// Its own axes on the skin: away from the nose, and up
    pub x: V3, pub y: V3,
    /// How far the outer end is turned up at rest, in radians
    pub tilt: f64,
    pub bulge: f64, pub bed: Bed,
    /// 0 open, 1 closed. How much of that is sleep. Then the feelings.
    pub lid: f64, pub sleep: f64, pub smile: f64, pub startle: f64,
    /// How wide what it looks with has opened, for the dark or for something it wants, 0 to 1
    pub wide: f64,
    /// Color of each area, from [`dyes`]
    pub colors: [V3; EYE],
    /// 0 and 1 are the main pair, the others are smaller
    pub index: u8,
    /// On a stalk there is no room for what goes past the eye
    pub stalk: bool,
    /// The lens, the direction light is drawn from, its width in pixels of the film, and film time: small eyes are simpler
    pub view: V3, pub key: V3, pub px: f64, pub t: f64,
    /// Which patches of its actor belong to it
    pub patches: Range<usize>,
}
impl EyeState {
    /// Awake and calm, looking straight ahead from a flat wall
    pub fn new(kind: EyeKind, c: V3, r: f64, out: V3, up: V3, colors: [V3; EYE]) -> EyeState {
        let x = norm(cross(up, out));
        let cut = cut(kind);
        EyeState {
            c, r, out, gaze: out, look: [0.0; 2], kind, x, y: cross(out, x), tilt: cut.tilt.to_radians(), bulge: cut.bulge, bed: Bed::FLAT,
            lid: 0.0, sleep: 0.0, smile: 0.0, startle: 0.0, wide: 0.0, colors, index: 0, stalk: false, view: mad(c, out, 40.0 * r), key: norm(add(out, add(x, mul(up, 1.5)))), px: 300.0, t: 0.0, patches: 0..0,
        }
    }
    fn tilt(&self) -> f64 { self.tilt * (1.0 - clamp01(self.startle)) * (1.0 - 0.8 * self.sleep) + 4f64.to_radians() * smooth(0.8, 1.6, self.smile) }
    fn plate(&self) -> Plate<'_> { Plate { c: self.c, r: self.r, out: self.out, x: self.x, y: self.y, bed: &self.bed, turn: self.tilt().sin_cos(), view: self.view } }
    /// A direction as the eye itself sees it: away from the nose, up, and out
    fn own(&self, d: V3) -> V3 { let (s, c) = self.tilt().sin_cos(); let (x, y) = (dot(d, self.x), dot(d, self.y)); [x * c + y * s, y * c - x * s, dot(d, self.out)] }
}

/// What a direction means for eyes in a head that faces `f`, with `x` to its right and `y` up: how far to the right and up, both -1 to 1
pub fn look(d: V3, x: V3, y: V3, f: V3) -> [f64; 2] {
    const FAR: f64 = 38.0 * PI / 180.0;
    // What passes behind the head is in the middle for a moment, or eyes would jump from one corner to the other
    let side = dot(d, x).atan2(dot(d, f));
    let v = [side / FAR * smooth(0.0, 0.5, PI - side.abs()), clamp(dot(d, y), -1.0, 1.0).asin() / FAR];
    let l = v[0].hypot(v[1]);
    if l > 1.0 { [v[0] / l, v[1] / l] } else { v }
}

/// The nine areas of an eye, from the skin up
pub fn slots(e: &EyeState) -> [Slot; EYE] {
    let cut = cut(e.kind);
    let [rest, blink, doze, wild, glad] = &cut.rows;
    let (smile, wake) = (smooth(0.8, 1.6, e.smile) * (1.0 - e.sleep), clamp01(e.startle));
    let shut = clamp01(e.lid);
    // Heavy lids can't be bothered for long
    let wake = if e.kind == EyeKind::Heavy { wake * wake } else { wake };
    let awake = rest.mix(glad, smile).mix(wild, wake);
    let mut open = awake.mix(&blink.mix(doze, e.sleep), shut);
    let [lx, ly] = e.look.map(|v| v * (1.0 - e.sleep));
    let (dx, dy) = (lx * cut.travel[0], ly * if ly > 0.0 { cut.travel[1] } else { cut.travel[2] });
    // One pixel of the film, and how thick a line has to be to be seen
    let pixel = 2.0 / e.px.max(1.0);
    let line = |t: f64| t.max(2.0 * pixel).min(0.24);
    let since = |a: f64, b: f64| smooth(a, b, e.px);
    let key = { let k = e.own(e.key); let l = k[0].hypot(k[1]).max(1e-6); [k[0] / l, k[1] / l] };
    // What the lids can cover. An eye bulges in there and meets the skin all around it, or from the side one could look under it.
    let plate = rest.mix(wild, wake);
    let bulge = |open: Row, by: f64| Rise::Pressed(open, [by, 0.0], 2.0 * e.bulge / (rest.top + rest.bottom));
    let rise = if cut.fold > 0.0 { Rise::Dome([cut.fold; 2], e.bulge) } else if e.bulge > 0.0 { bulge(plate, 0.0) } else { Rise::Skin };
    let mats = mats(e.kind);
    let mut out: [Slot; EYE] = std::array::from_fn(|i| Slot { role: mats[i].0, mat: mats[i].1, area: Area::NONE, color: e.colors[i], glow: 0.0, lift: LOWEST + 0.016 * i as f64, rise });
    let disc = |c: [f64; 2], w: f64, h: f64| move |x: f64| { let k = 1.0 - ((x - c[0]) / w).powi(2); if k <= 0.0 { (0.0, -1.0) } else { (c[1] - h * k.sqrt(), c[1] + h * k.sqrt()) } };
    // What it looks with stays inside the opening, except when the lids come down over it
    let within = |y: f64, x: f64, h: f64| { let x = clamp(x, -0.9 * awake.w, 0.9 * awake.w); let (lo, hi) = (awake.lo(x) + 0.5 * h, awake.hi(x) - 0.5 * h); if lo > hi { (lo + hi) / 2.0 } else { clamp(y, lo, hi) } };
    // Where closed lids meet
    let seam = |open: Row, t: f64| {
        // It grows into the last bit that is open, or whoever falls asleep slowly would drop the rest of it
        let k = smooth(3.0, 1.0, (open.top + open.bottom) / t) * smooth(0.6, 0.95, shut);
        if k * t < 0.01 { return Area::NONE; }
        Area::new(-open.w, open.w, move |x| { let (lo, hi) = open.edges(x); let (m, h) = ((lo + hi) / 2.0, k * ((hi - lo) / 2.0).max(t * (1.0 - (x / open.w).powi(4)))); if hi < lo - 1.0 { (0.0, -1.0) } else { (m - h, m + h) } })
    };
    // Between lids that are drawn as one line nothing is left to see
    let left = 1.0 - smooth(0.7, 0.95, shut);
    let last = |(lo, hi): (f64, f64)| if left <= 0.0 { (0.0, -1.0) } else { let (m, h) = ((lo + hi) / 2.0, (hi - lo) / 2.0 * left); (m - h, m + h) };
    let lids = |out: &mut [Slot; EYE], open: Row| {
        out[UPPER].area = Area::new(-plate.w, plate.w, |x| (open.hi(x), plate.hi(x)));
        out[LOWER].area = Area::new(-plate.w, plate.w, |x| (plate.lo(x), open.lo(x)));
    };
    match e.kind {
        EyeKind::Bead => {
            // At the end of a stalk there is nothing around it to lie on
            if e.stalk { open.w = open.w.min(1.0); }
            (open.top, open.bottom) = (open.top.max(0.8 * pixel), open.bottom.max(0.8 * pixel));
            for s in &mut out { s.rise = Rise::Pressed(open, [dx, dy], e.bulge); }
            (out[BASE].rise, out[BASE].lift) = (Rise::Skin, 0.052);
            let ring = 1.45 * smooth(0.4, 0.9, wake);
            if ring > 0.0 && !e.stalk { out[BASE].area = Area::new(-2.0, 2.0, disc([dx, dy], ring, ring)); }
            out[DARK].area = Area::new(dx - open.w, dx + open.w, |x| { let (lo, hi) = open.edges(x - dx); (lo + dy, hi + dy) });
            // Nothing shines in it: a dark ball with a white spark is the face of every toy there is
        }
        EyeKind::Tall => {
            // The line around the opening is what is left of it when it closes
            let t = line(0.045) * since(20.0, 28.0).max(shut);
            let by = 0.1 * wake;
            for s in &mut out[FIELD..] { s.rise = bulge(open, by); }
            out[BASE].rise = Rise::Skin;
            let wide = Row { w: open.w + t, ..open };
            if t > 0.0 { out[BASE].area = Area::new(by - wide.w, by + wide.w, |x| { let (lo, hi) = wide.edges(x - by); let t = t * wide.swell(x - by, [4.0, 2.0]); (lo - t, hi + t) }); }
            let field = |x: f64| last(open.edges(x - by));
            out[FIELD].area = Area::new(by - open.w, by + open.w, field);
            let (w, h) = (mix(0.26, 0.14, wake), mix(0.5, 0.14, wake));
            let c = [by - 0.12 * (1.0 - wake) + dx, within(-0.3 * (1.0 - wake) + dy, dx, h)];
            let dark = disc(c, w, h);
            out[DARK].area = Area::new(-1.0, 1.0, |x| both(dark(x), field(x)));
            // Light falls into it from one side: a piece is cut out, down to the middle
            let k = since(20.0, 28.0) * (1.0 - wake);
            if k > 0.0 {
                let a = key[1].atan2(key[0]);
                let to = |a: f64| [c[0] + 1.6 * h * a.cos(), c[1] + 1.6 * h * a.sin()];
                let notch = [[c[0] + 0.05 * key[0], c[1] + 0.05 * key[1]], to(a - 0.44 * k), to(a + 0.44 * k)];
                let past = disc(c, w + 0.03, h + 0.03);
                out[LIGHT].area = Area::new(-1.0, 1.0, |x| both(span(&notch, x), both(past(x), field(x))));
            }
        }
        EyeKind::Wedge => {
            // The edge turns to look up and down, and only the lower lid moves
            let bend = 0.17 * ly * (1.0 - wake);
            open.bottom = (open.bottom + 0.2 * ly.max(0.0) * (1.0 - shut)).max(-0.02);
            let tip = |x: f64| x * bend;
            let field = |x: f64| { let (lo, hi) = open.edges(x); let (lo, hi) = last((lo, hi)); (lo + tip(x).min(0.0), hi + tip(x)) };
            out[FIELD].area = Area::new(-open.w, open.w, field);
            let r = mix(0.24, 0.16, wake).max(0.3 * (1.0 - since(20.0, 60.0)));
            let dark = disc([dx, -0.05 + dy.min(0.0)], r, r);
            out[DARK].area = Area::new(-1.0, 1.0, |x| both(dark(x), field(x)));
            let (t, far) = (line(0.1), open.w + if e.stalk { 0.02 } else { 0.15 });
            out[LINE].area = Area::new(-far, far, |x| { let y = open.top + tip(x) - 0.03; (y, y + t * (1.0 - (x / far).powi(8))) });
            out[LOWER].area = Area::new(-1.0, 1.0, |x| (plate.lo(x), open.lo(x).min(open.hi(x))));
        }
        EyeKind::Slit => {
            let field = |x: f64| open.edges(x);
            out[FIELD].area = Area::new(-open.w, open.w, field);
            if since(24.0, 40.0) > 0.0 { out[LOW].area = Area::new(-open.w, open.w, |x| { let (lo, hi) = field(x); (lo, hi.min(0.0)) }); }
            let round = smooth(0.35, 0.9, wake);
            let (w, h) = (mix(mix(0.13, 0.42, e.wide).max(0.24 * (1.0 - since(20.0, 60.0))), 0.5, round), mix(0.82, 0.5, round));
            let (c, q) = ([dx, dy], mix(1.0, 2.0, round));
            // Upright, however the eye is tilted
            let dark = turned(w, h, [2.0, q], c, -e.tilt());
            out[DARK].area = Area::new(-1.1, 1.1, |x| both(dark(x), field(x)));
            let r = 0.12 * since(56.0, 70.0) * (1.0 - round);
            if r > 0.0 { let g = disc([c[0] + (w + 0.06) * key[0].signum(), c[1] + 0.34], r, r); out[LIGHT].area = Area::new(-1.1, 1.1, |x| both(g(x), field(x))); }
            lids(&mut out, open);
            (out[LINE].area, out[LINE].lift) = (seam(open, line(0.06)), ON_TOP);
        }
        EyeKind::Level => {
            out[BASE].area = Area::new(-cut.fold, cut.fold, disc([0.0; 2], cut.fold, cut.fold));
            out[FIELD].area = Area::new(-open.w, open.w, |x| open.edges(x));
            // The horizon as it lies on this eye for whoever looks at it. If the eye faces straight up there is none.
            let (sky, to) = ([0.0, 1.0, 0.0], norm(sub(e.view, e.c)));
            let up = e.own(mad(sky, to, -dot(sky, to)));
            let level = clamp((-up[0]).atan2(up[1].abs().max(1e-6)), -0.87, 0.87) * smooth(0.05, 0.3, up[0].hypot(up[1]));
            let (w, h) = (mix(0.62, 0.55, wake), mix(0.17, 0.5, wake).max(0.26 * (1.0 - since(20.0, 60.0))));
            let c = [dx, within(dy + 0.1 * smile, dx, h)];
            let dark = turned(w, h, [4.0, 4.0], c, level);
            out[DARK].area = Area::new(-1.05, 1.05, |x| both(dark(x), open.edges(x)));
            lids(&mut out, open);
            (out[LINE].area, out[LINE].lift) = (seam(open, line(0.07)), ON_TOP);
        }
        EyeKind::Heavy => {
            let fold = cut.fold;
            open.top += 0.3 * ly.max(0.0) * (1.0 - shut) * (1.0 - wake);
            let ball = |x: f64, r: f64| { let h = (r * r - x * x).max(0.0).sqrt(); (-h, h) };
            let edge = |x: f64, y: f64| if x.abs() > open.w { 0.0 } else { y };
            out[FIELD].area = Area::new(-1.0, 1.0, |x| ball(x, 1.0));
            let c = [dx, dy - 0.05];
            for (slot, r) in [(DARK, 0.36), (LIGHT, 0.18)] { let d = disc(c, r, r); out[slot].area = Area::new(-1.0, 1.0, |x| both(d(x), open.edges(x))); }
            if since(20.0, 28.0) == 0.0 { out[LIGHT].area = Area::NONE; }
            out[UPPER].area = Area::new(-fold, fold, |x| both((edge(x, open.hi(x)), 9.0), ball(x, fold)));
            out[LOWER].area = Area::new(-fold, fold, |x| both((-9.0, edge(x, open.lo(x))), ball(x, fold)));
            for s in &mut out { s.rise = Rise::Dome([1.0; 2], e.bulge); }
            for (slot, upper) in [(UPPER, true), (LOWER, false)] { out[slot].rise = Rise::Fold { ball: e.bulge, over: fold, open, upper }; }
            // Its shadow on the ball. When it is shut that is all there is, so it comes out from between the folds.
            let (t, over) = (line(0.07), smooth(0.8, 1.0, shut));
            out[LINE].area = Area::new(-open.w, open.w, |x| { let (y, t) = (open.hi(x), t * open.swell(x, [2.0, 2.0])); (y - t, y + 0.7 * t * over) });
            let out_to = mix(1.0, fold, over);
            (out[LINE].rise, out[LINE].lift) = (Rise::Dome([out_to; 2], e.bulge * out_to), mix(out[LINE].lift, ON_TOP, over));
            let k = since(24.0, 40.0);
            if k > 0.0 { out[TAIL].area = Area::new(-0.62, 0.62, |x| { let (y, t) = ((-0.9 + 0.1 * smile).min(open.lo(0.0) - 0.14) + 0.34 * x * x, k * line(0.045) * (1.0 - (x / 0.62).powi(2)).max(0.0)); (y - t, y + t) }); }
            out[TAIL].rise = Rise::Dome([fold; 2], e.bulge * fold + 0.05);
            // The brow goes up with it
            let k = if e.stalk { 0.0 } else { k * smooth(0.2, 0.8, wake) };
            if k > 0.0 { out[BASE].area = Area::new(-0.7, 0.7, |x| { let (y, t) = (1.42 - 0.4 * x * x, k * line(0.045) * (1.0 - (x / 0.7).powi(2)).max(0.0)); (y - t, y + t) }); }
            out[BASE].rise = Rise::Skin;
        }
        EyeKind::Line => {
            for s in &mut out { (s.rise, s.lift) = (Rise::Skin, 0.055); }
            // On a stalk there is no brow it could jump up to
            let up = 0.1 + if e.stalk { 0.25 } else { 0.6 } * wake - 0.05 * shut;
            let by = 0.5 * dx;
            let t = line(open.top) - open.top;
            out[LINE].area = Area::new(by - open.w, by + open.w, |x| { let (lo, hi) = open.edges(x - by); let t = t * open.swell(x - by, open.up); (lo + up - t, hi + up + t) });
            // A blink takes the dot up into the arc. While it beams there is none, and then a small one.
            let r = mix(mix(0.2, 0.34, wake), 0.0, (shut * 1.1).max(1.3 * smile).min(1.0));
            let r = if r > 0.09 { r.max(3.0 * pixel).min(0.4) } else { 0.0 };
            if r > 0.0 { let c = [dx, mix(-0.3, up + 0.1, shut) + dy]; out[DARK].area = Area::new(c[0] - r, c[0] + r, disc(c, r, r)); }
        }
        EyeKind::Almond => {
            let narrow = if e.stalk { 0.65 } else { 1.0 };
            open.w *= narrow;
            for s in &mut out[FIELD..] { s.rise = bulge(open, 0.0); }
            out[BASE].rise = Rise::Skin;
            // The outline is a larger shape below. It is heavier above, and thicker on a small eye.
            let (over, under, past) = (line(0.1), line(0.05).min(0.1), 0.16);
            let far = open.w + past;
            out[BASE].area = Area::new(-far, far, |x| { let (q, k) = (x * open.w / far, 1.0 - (x / far).powi(4)); (open.lo(q) - under * k, open.hi(q) + over * k) });
            out[FIELD].area = Area::new(-open.w, open.w, |x| last(open.edges(x)));
            let r = mix(0.36, 0.3, wake);
            let dark = disc([dx * narrow * mix(1.0, 0.75, narrow - 0.65), dy], r, r);
            out[DARK].area = Area::new(-1.6, 1.6, |x| both(dark(x), last(open.edges(x))));
            if !e.stalk {
                // The outline runs on past the corner as one level bar with a blunt end. A thin or a curled one would be a lash.
                let (from, to, t) = (0.6 * open.w, open.w + 0.7, line(0.15));
                let edge = |x: f64| if x < open.w { open.hi(x).max(open.lo(x)) } else { 0.0 };
                out[TAIL].area = Area::new(from, to, |x| {
                    let up = 0.18 * wake * ((x - from) / (to - from)).powi(2);
                    // Shut lids come up to it from below
                    let (a, b) = (edge(x) + over, 0.5 * t + up - 0.6 * (open.w - x).max(0.0));
                    (edge(x) + if x < open.w { 0.0 } else { up - 0.5 * t * smooth(0.0, 0.3, x - open.w) }, 0.5 * (a + b + ((a - b).powi(2) + 0.002).sqrt()))
                });
            }
        }
        EyeKind::Hollow => {
            out[FIELD].area = Area::new(-open.w, open.w, |x| open.edges(x));
            // The rim catches light on one side only
            let t = 0.1 * since(24.0, 40.0);
            if t > 0.0 { let [kx, ky] = key.map(|k| k * t); out[BASE].area = Area::new(-1.3, 1.3, |x| { let (lo, hi) = open.edges(x - kx); (lo + ky, hi + ky) }); }
            // It lies deep in there, so it moves behind the opening when the lens does. And it is never quite still.
            let v = norm(e.own(sub(e.view, e.c)));
            let deep = 0.45 / v[2].max(0.35);
            let phase = e.t * TAU * 0.7 + e.index as f64 * 1.9;
            let shake = 0.05 * smooth(0.6, 1.0, wake);
            let mut c = [dx + v[0] * deep + 0.03 * phase.sin() + shake * (e.t * TAU * 12.0).sin(), dy + v[1] * deep + 0.04 * (phase * 0.83).cos()];
            c[1] = mix(c[1], -0.5, e.sleep);
            let r = mix(mix(0.26, 0.42, wake), 0.1 * (1.0 + 0.3 * (e.t * 1.9).sin()), e.sleep).max(0.3 * (1.0 - since(20.0, 60.0)) * (1.0 - e.sleep));
            let (w, h) = (open.w - mix(r, 0.46, smile) - 0.04, (open.top + open.bottom) / 2.0 - r - 0.04);
            let mid = (open.top - open.bottom) / 2.0;
            let q = (c[0] / w).hypot((c[1] - mid) / h);
            if q > 1.0 { c = [c[0] / q, mid + (c[1] - mid) / q]; }
            // It goes out in a blink, from above and below, but not in sleep
            let (on, lit) = (mix(1.0, 0.25 + 0.08 * (e.t * 1.9).sin(), e.sleep), 1.0 - smooth(0.6, 0.95, shut) * (1.0 - smooth(0.2, 0.6, e.sleep)));
            if lit > 0.0 {
                let happy = oval(0.5, 0.14, 0.14, 0.34);
                let shape = oval(r, r, r, 0.0).mix(&happy, smile);
                let shape = Row { top: shape.top * lit, bottom: shape.bottom * lit, ..shape };
                let inside = |x: f64| open.edges(x);
                let halo = Row { w: shape.w + 0.2, top: shape.top + 0.2 * lit, bottom: shape.bottom + 0.2 * lit, ..shape };
                if since(24.0, 40.0) > 0.0 { out[LOW].area = Area::new(-1.1, 1.1, |x| { let (lo, hi) = halo.edges(x - c[0]); both((lo + c[1], hi + c[1]), inside(x)) }); }
                out[LIGHT].area = Area::new(-1.1, 1.1, |x| { let (lo, hi) = shape.edges(x - c[0]); both((lo + c[1], hi + c[1]), inside(x)) });
            }
            (out[LIGHT].glow, out[LOW].glow) = (on, 0.35 * on);
        }
    }
    out
}

/// The patches of an eye, one for each slot. They all wear color set 0.
pub fn patches(e: &EyeState) -> Vec<Patch> { let p = e.plate(); slots(e).iter().map(|s| p.patch(s, Piece::Eye(e.index))).collect() }
/// What there is to draw of an eye, from the skin up
pub fn marks(e: &EyeState) -> Vec<Mark> {
    let p = e.plate();
    let mut marks: Vec<Mark> = slots(e).iter().enumerate().filter_map(|(i, s)| p.mark(s, i)).collect();
    marks.sort_by(|a, b| a.lift.total_cmp(&b.lift));
    marks
}

// ---- mouths ----

/// How many areas a mouth has: the stroke or the lips, the dark inside, the tongue and the teeth
pub const MOUTH: usize = 4;
const LIPS: usize = 0;
const INSIDE: usize = 1;
const TONGUE: usize = 2;
const TEETH: usize = 3;
pub const MOUTH_MATS: [(Role, Mat); MOUTH] = [(Role::Line, Mat::Line), (Role::Dark, Mat::Pupil), (Role::Field, Mat::Eye), (Role::Field, Mat::Eye)];
/// Rest, smiling, open, asleep
const LIPS_OF: [[Row; 4]; 4] = [
    [oval(1.0, 0.045, 0.045, -0.06), oval(1.25, 0.06, 0.06, -0.5), oval(0.3, 0.3, 0.36, 0.0), oval(0.5, 0.04, 0.04, 0.0)],
    [oval(0.2, 0.16, 0.16, 0.0), oval(0.45, 0.07, 0.07, -0.3), oval(0.32, 0.5, 0.6, 0.0), oval(0.12, 0.1, 0.1, 0.0)],
    [oval(1.0, 0.03, 0.03, 0.0), oval(1.0, 0.03, 0.03, 0.0), oval(1.0, 0.03, 0.45, 0.0), oval(1.0, 0.03, 0.03, 0.0)],
    [oval(1.0, 0.05, 0.05, 0.0), oval(1.1, 0.06, 0.75, 0.0).cut([4.0, 2.0], [4.0, 2.0]), oval(0.5, 0.35, 0.6, 0.0), oval(0.5, 0.04, 0.04, 0.0)],
];

/// One mouth at one moment
#[derive(Clone, Debug)]
pub struct MouthState {
    /// Its middle on the skin, half its width, and which way it faces
    pub c: V3, pub r: f64, pub out: V3,
    pub kind: MouthKind,
    /// To the right of whoever has it, and up
    pub x: V3, pub y: V3,
    pub bed: Bed,
    /// Radius of the head compared to `r`
    pub head: f64,
    /// 0 calm, 1 beaming. 0 shut, 1 wide open. 1 asleep.
    pub smile: f64, pub open: f64, pub sleep: f64,
    /// Color of each area, from [`mouth_dyes`]
    pub colors: [V3; MOUTH],
    pub view: V3, pub px: f64, pub t: f64,
    pub patches: Range<usize>,
}
impl MouthState {
    fn plate(&self) -> Plate<'_> {
        // Nobody's mouth is quite straight
        let tip = match self.kind { MouthKind::Line => 4f64, MouthKind::Grin => 6.0, _ => 0.0 }.to_radians() * (1.0 - self.open) * (1.0 - 0.6 * self.smile);
        Plate { c: self.c, r: self.r, out: self.out, x: self.x, y: self.y, bed: &self.bed, turn: tip.sin_cos(), view: self.view }
    }
    /// How far a mouth of this kind reaches at most, in half widths: to the side and up and down
    pub fn reach(kind: MouthKind) -> [f64; 2] { match kind { MouthKind::Line => [1.4, 0.7], MouthKind::Small => [0.6, 0.7], MouthKind::Long => [1.0, 0.6], MouthKind::Grin => [1.25, 0.9] } }
}
pub fn mouth_slots(m: &MouthState) -> [Slot; MOUTH] {
    let [rest, glad, wide, asleep] = &LIPS_OF[m.kind as usize];
    let pixel = 2.0 / m.px.max(1.0);
    let (smile, open) = (clamp01(m.smile), clamp01(m.open));
    let mut row = rest.mix(glad, smile).mix(asleep, m.sleep).mix(wide, open);
    let mut out: [Slot; MOUTH] = std::array::from_fn(|i| Slot { role: MOUTH_MATS[i].0, mat: MOUTH_MATS[i].1, area: Area::NONE, color: m.colors[i], glow: 0.0, lift: 0.0, rise: Rise::Skin });
    // The skin of a head is as smooth as the head is large, so that decides how far a mouth has to stay over it
    for (i, s) in out.iter_mut().enumerate() { s.lift = (0.018 + 0.006 * i as f64) * m.head; }
    let (side, breath) = (if m.kind == MouthKind::Line { 0.12 * (1.0 - open) } else { 0.0 }, 1.0 + 0.3 * m.sleep * (m.t * 2.3).sin());
    if m.kind == MouthKind::Small { row.top *= breath; row.bottom *= breath; }
    // Only the ends of the long one bend
    let (bend, thick) = if m.kind == MouthKind::Long { (mix(-0.05, 0.14, smile) * m.head, 0.015 * m.head) } else { (0.0, 0.0) };
    if m.kind == MouthKind::Long {
        // It gapes in the middle, with its ends down. Only whoever laughs opens it from end to end.
        let gape = open * (1.0 - smile);
        (row.w, row.top, row.bottom, row.arc) = (1.0 - 0.38 * gape, thick, mix(thick, 0.45 * m.head, open), 0.12 * m.head * gape);
    }
    // A stroke no thinner than two pixels
    let least = pixel.min(0.2);
    let (up, down) = ((least - row.top).max(0.0), (least - row.bottom).max(0.0));
    let ends = |x: f64| bend * (x / row.w).abs().powi(6);
    let lips = |x: f64| { let q = x - side; let (lo, hi) = row.edges(q); let k = row.swell(q, [4.0, 2.0]); if hi < lo { (0.0, -1.0) } else { (lo - down * k + ends(q), hi + up * k + ends(q)) } };
    out[LIPS].area = Area::new(side - row.w, side + row.w, lips);
    // Once it is wider open than a stroke, there is something inside
    let apart = smooth(0.08, 0.4, if m.kind == MouthKind::Grin { open.max(smile) } else { open });
    let t = mix(0.5 * (row.top + row.bottom), (0.035f64.max(1.2 * pixel)).max(thick).min(0.2), apart);
    if row.top + row.bottom > 2.2 * t {
        let inside = |x: f64| { let q = side + (x - side) * row.w / (row.w - t).max(0.1); let (lo, hi) = lips(q); (lo + t, hi - t) };
        let w = row.w - t;
        out[INSIDE].area = Area::new(side - w, side + w, inside);
        let deep = row.bottom - t;
        if matches!(m.kind, MouthKind::Grin | MouthKind::Long) && m.px > 24.0 {
            let half = if m.kind == MouthKind::Grin { 0.4 } else { 0.5 };
            let tongue = |x: f64| { let k = 1.0 - (x / half).powi(2); if k <= 0.0 { (0.0, -1.0) } else { (-9.0, mix(-deep, -0.42 * deep, k.sqrt())) } };
            out[TONGUE].area = Area::new(-half, half, |x| both(tongue(x), inside(x)));
        }
        if m.kind == MouthKind::Grin && m.px > 16.0 { out[TEETH].area = Area::new(side - w, side + w, |x| both((-0.2 * smooth(0.2, 0.7, deep), 9.0), inside(x))); }
    }
    out
}
pub fn mouth_patches(m: &MouthState) -> Vec<Patch> { let p = m.plate(); mouth_slots(m).iter().map(|s| p.patch(s, Piece::Mouth)).collect() }
pub fn mouth_marks(m: &MouthState) -> Vec<Mark> { let p = m.plate(); mouth_slots(m).iter().enumerate().filter_map(|(i, s)| p.mark(s, i)).collect() }

// ---- colors ----

const INK: V3 = [0.09, 0.075, 0.11];
const BONE: V3 = [0.914, 0.863, 0.753];
const WHITE: V3 = [1.0, 0.973, 0.918];

/// Lightness from 0 to 100, then how far toward red and yellow, as eyes tell colors apart
fn lab(c: V3) -> V3 {
    let l = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (x, y, z) = (f((0.4124 * l[0] + 0.3576 * l[1] + 0.1805 * l[2]) / 0.9505), f(0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]), f((0.0193 * l[0] + 0.1192 * l[1] + 0.9505 * l[2]) / 1.089));
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}
pub fn lightness(c: V3) -> f64 { lab(c)[0] }
/// Clearly another color, and not only a shade of the same
pub fn differs(a: V3, b: V3) -> bool { len(sub(lab(a), lab(b))) > 34.0 }
/// The color across the wheel, as strong as paint
fn opposite(c: V3) -> V3 {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let d = (hi - lo).max(1e-6);
    let hue = if hi == c[0] { ((c[1] - c[2]) / d).rem_euclid(6.0) } else if hi == c[1] { (c[2] - c[0]) / d + 2.0 } else { (c[0] - c[1]) / d + 4.0 };
    // On pale skin it is a deep color, on any other a bright one, so that both the skin and the slit in it stand out
    let (value, strong) = if lightness(c) > 76.0 { (0.62, 0.68) } else { (0.9, 0.6) };
    std::array::from_fn(|i| { let k = ([5.0, 3.0, 1.0][i] + hue + 3.0).rem_euclid(6.0); value * (1.0 - strong * clamp01(k.min(4.0 - k))) })
}
/// A daylight color as it looks at another hour
fn seen(c: V3, time: Time) -> V3 {
    let veil = match time { Time::Night => [0.74, 0.77, 1.0], Time::Dusk => [1.0, 0.88, 0.8], _ => [1.0; 3] };
    std::array::from_fn(|i| c[i] * veil[i])
}

/// The colors of all areas of an eye. Decided once for a film, in the light it plays in.
/// `own` is what the script says, `accent` another color of the same make.
pub fn dyes(kind: EyeKind, skin: V3, own: Option<V3>, accent: Option<V3>, time: Time) -> [V3; EYE] {
    let apart = |a: V3, b: V3| (lightness(seen(a, time)) - lightness(seen(b, time))).abs();
    let deep = |k: f64| mix3(mul(skin, k), INK, 0.25);
    // What can't be told from what it lies on turns to ink or bone, whichever is farther from it
    let clear = |c: V3, on: V3, least: f64| if apart(c, on) >= least { c } else if apart(BONE, on) > apart(INK, on) { BONE } else { INK };
    // What it looks with has to stand out from the field around it, and an eye without a field from the skin
    let on = |c: V3, field: V3| clear(c, field, 45.0);
    let plain = |c: V3| clear(c, skin, if own.is_some() { 14.0 } else { 35.0 });
    let mut out = [skin; EYE];
    out[LIGHT] = WHITE;
    out[LINE] = deep(0.3);
    out[TAIL] = deep(0.3);
    match kind {
        EyeKind::Bead => { out[DARK] = plain(own.unwrap_or(mix3(INK, skin, 0.15))); out[BASE] = mix3(skin, [1.0; 3], 0.35); }
        EyeKind::Tall => {
            out[FIELD] = own.unwrap_or([0.965, 0.93, 0.847]);
            // On pale skin the line has to do what the field can't
            out[BASE] = if apart(out[FIELD], skin) < 42.0 { deep(0.34) } else { deep(0.6) };
            (out[DARK], out[LIGHT]) = (on(INK, out[FIELD]), out[FIELD]);
        }
        EyeKind::Wedge => {
            let sand = [0.91, 0.788, 0.541];
            let strong = |c: V3| apart(c, skin) > 18.0 && lightness(c) > 52.0;
            out[FIELD] = own.or(accent.filter(|c| strong(*c))).unwrap_or(if strong(sand) { sand } else { opposite(skin) });
            out[DARK] = on(INK, out[FIELD]);
        }
        EyeKind::Slit => { out[FIELD] = own.unwrap_or(opposite(skin)); out[LOW] = mix3(out[FIELD], [1.0; 3], 0.24); out[DARK] = on(INK, out[FIELD]); }
        EyeKind::Level => { out[FIELD] = own.unwrap_or(mix3(skin, [0.941, 0.863, 0.706], 0.6)); out[DARK] = on(INK, out[FIELD]); }
        EyeKind::Heavy => {
            let ball = mix3([0.941, 0.863, 0.706], skin, 0.3);
            // On cream skin it would vanish
            out[FIELD] = if apart(ball, skin) < 8.0 { mix3(ball, WHITE, 0.8) } else { ball };
            (out[DARK], out[LIGHT]) = (own.unwrap_or(deep(0.45)), INK);
            (out[TAIL], out[BASE]) = (mix3(skin, deep(0.3), 0.45), mix3(skin, deep(0.3), 0.6));
        }
        EyeKind::Line => { out[LINE] = plain(own.unwrap_or(deep(0.22))); out[DARK] = out[LINE]; }
        EyeKind::Almond => {
            let night = [0.141, 0.122, 0.2];
            out[FIELD] = mix3([0.953, 0.906, 0.804], skin, 0.15);
            let edge = clear(night, skin, 16.0);
            (out[BASE], out[TAIL]) = (edge, edge);
            out[DARK] = on(own.unwrap_or(night), out[FIELD]);
        }
        EyeKind::Hollow => {
            out[LIGHT] = own.unwrap_or([1.0, 0.784, 0.38]);
            out[FIELD] = mix3([0.07, 0.06, 0.11], skin, 0.08);
            out[LOW] = mix3(out[FIELD], out[LIGHT], 0.35);
            // A light in a dark hole shows on any skin, but the edge of the hole may not
            out[BASE] = if apart(out[FIELD], skin) < 30.0 { mix3(skin, BONE, 0.45) } else { deep(0.5) };
        }
    }
    out
}
pub fn mouth_dyes(skin: V3, own: Option<V3>, time: Time) -> [V3; MOUTH] {
    let line = own.unwrap_or(mix3(mul(skin, 0.25), INK, 0.25));
    let line = if (lightness(seen(line, time)) - lightness(seen(skin, time))).abs() >= 24.0 { line } else { mix3(skin, BONE, 0.8) };
    [line, mix3(INK, [0.3, 0.06, 0.1], 0.5), mix3(skin, [0.784, 0.314, 0.353], 0.6), [0.965, 0.93, 0.847]]
}

#[cfg(test)]
mod tests {
    use super::*;
    pub const KINDS: [EyeKind; 9] = [EyeKind::Bead, EyeKind::Tall, EyeKind::Wedge, EyeKind::Slit, EyeKind::Level, EyeKind::Heavy, EyeKind::Line, EyeKind::Almond, EyeKind::Hollow];
    const SKIN: V3 = [0.93, 0.42, 0.3];
    fn an(kind: EyeKind) -> EyeState { EyeState::new(kind, [0.0; 3], 1.0, [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], dyes(kind, SKIN, None, None, Time::Day)) }
    fn acts(kind: EyeKind) -> [(&'static str, EyeState); 5] {
        let e = an(kind);
        [("rest", e.clone()), ("blink", EyeState { lid: 1.0, ..e.clone() }), ("doze", EyeState { lid: 0.98, sleep: 1.0, ..e.clone() }), ("startled", EyeState { startle: 1.0, ..e.clone() }), ("smile", EyeState { smile: 1.7, ..e })]
    }

    /// An eye as `n` by `n` pixels of color, seen from straight ahead, 5 radii wide. `None` is skin.
    fn picture(e: &EyeState, n: usize) -> Vec<Option<V3>> {
        let (slots, (sin, cos)) = (slots(e), e.tilt().sin_cos());
        let mut out = vec![None; n * n];
        for j in 0..n { for i in 0..n {
            let at = |k: usize| (k as f64 + 0.5) / n as f64 * 5.0 - 2.5;
            let (x, y) = (at(i), at(j));
            let (x, y) = (x * cos + y * sin, y * cos - x * sin);
            for s in &slots { if s.area.over(x).is_some_and(|[lo, hi]| y >= lo && y <= hi) { out[j * n + i] = if s.role == Role::Lid { None } else { Some(s.color) }; } }
        } }
        out
    }

    #[test]
    fn no_two_kinds_have_the_same_outline() {
        // Whatever differs from skin, for the same size in the script
        let all: Vec<(EyeKind, Vec<bool>)> = KINDS.iter().map(|k| {
            let (p, fit) = (picture(&an(*k), 400), cut(*k).fit);
            (*k, (0..200 * 200).map(|q| { let at = |v: usize| (((v as f64 - 99.5) / 100.0 / fit * 2.5 + 2.5) / 5.0 * 400.0).clamp(0.0, 399.0) as usize; p[at(q / 200) * 400 + at(q % 200)].is_some() }).collect())
        }).collect();
        for (i, (a, p)) in all.iter().enumerate() { for (b, q) in &all[..i] {
            let (both, any) = p.iter().zip(q).fold((0, 0), |(x, y), (a, b)| (x + (*a && *b) as usize, y + (*a || *b) as usize));
            let share = both as f64 / any as f64;
            println!("{a:?} {b:?} {share:.2}");
            assert!(share < 0.7, "{a:?} and {b:?} share {share:.2} of their outline");
        } }
    }

    #[test]
    fn nobody_has_big_black_eyes() {
        for k in KINDS.into_iter().filter(|k| !matches!(k, EyeKind::Hollow | EyeKind::Bead | EyeKind::Line)) {
            let p = picture(&an(k), 200);
            let (all, dark) = p.iter().flatten().fold((0, 0), |(a, d), c| (a + 1, d + (lightness(*c) < 30.0) as usize));
            println!("{k:?} {:.2}", dark as f64 / all as f64);
            assert!((dark as f64) < 0.45 * all as f64, "{k:?} is {:.2} dark", dark as f64 / all as f64);
        }
        for k in [EyeKind::Bead] { assert!(cut(k).fit * 0.34 < 0.2, "those that are all dark are small"); }
    }

    #[test]
    fn nobody_can_look_under_an_eye() {
        // Folds end in the skin by themselves
        for k in KINDS.into_iter().filter(|k| cut(*k).fold == 0.0) { for (name, e) in [("rest", an(k)), ("startled", EyeState { startle: 1.0, ..an(k) })] {
            // Some have no field, only a dark part
            let field = &patches(&e)[if slots(&e)[FIELD].area.size() > 1e-3 { FIELD } else { DARK }];
            let gap = (0..ALONG).flat_map(|i| [i, (ACROSS - 1) * ALONG + i]).map(|i| field.p[i][2]).fold(0.0, f64::max);
            println!("{k:?} {name} {gap:.3}");
            assert!(gap < 0.12, "the edge of {k:?} is {gap:.2} radii over the skin when {name}");
        } }
    }

    #[test]
    fn an_outline_is_round_from_every_side() {
        for k in KINDS { for turn in 0..12 {
            let (sin, cos) = (turn as f64 * 0.15).sin_cos();
            let e = EyeState { view: [12.0 * sin, 0.0, 12.0 * cos], ..an(k) };
            for m in marks(&e).iter().filter(|m| matches!(m.role, Role::Field | Role::Lid)) {
                // As it is seen from there: how far each corner turns, except where both edges meet in a point anyway
                let q: Vec<[f64; 2]> = m.line.iter().map(|p| [p[0] * cos - p[2] * sin, p[1]]).collect();
                let (lo, hi) = q.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
                let size = (hi[0] - lo[0]).hypot(hi[1] - lo[1]);
                let longest = (0..q.len()).map(|i| { let (a, b) = (q[i], q[(i + 1) % q.len()]); (a[0] - b[0]).hypot(a[1] - b[1]) }).fold(0.0, f64::max);
                assert!(longest < 0.34 * size, "{k:?} has a straight cut of {:.2} of its size, turned by {turn}", longest / size);
            }
        } }
    }

    #[test]
    fn a_small_change_of_mood_moves_an_eye_a_little() {
        const STEP: f64 = 0.02;
        for k in KINDS {
            let mut worst = (0.0, "", 0.0);
            let moods: [(&str, fn(&mut EyeState, f64)); 5] = [("blink", |e, v| e.lid = v), ("doze", |e, v| (e.lid, e.sleep) = (v, v)), ("startled", |e, v| e.startle = v), ("smile", |e, v| e.smile = 1.7 * v), ("startled into a smile", |e, v| (e.startle, e.smile) = (1.0 - v, 1.7 * v))];
            for (name, set) in moods {
                // What has no size can't be seen, so it may go wherever it wants. But it has to grow from there, too.
                let at = |v: f64| { let mut e = an(k); set(&mut e, v); patches(&e).into_iter().zip(slots(&e).map(|s| s.area.size())).collect::<Vec<_>>() };
                let mut last = at(0.0);
                for i in 1..=50 {
                    let next = at(i as f64 * STEP);
                    let far = last.iter().zip(&next).map(|((a, m), (b, n))| if m.min(*n) < 1e-3 { m.max(*n) } else { a.p.iter().zip(&b.p).map(|(a, b)| len(sub(*a, *b))).fold(0.0, f64::max) }).fold(0.0, f64::max);
                    if far > worst.0 { worst = (far, name, i as f64 * STEP); }
                    last = next;
                }
            }
            println!("{k:?} {worst:?}");
            assert!(worst.0 < 0.2, "{k:?} jumps {:.2} radii at {:.2} of its {}", worst.0, worst.2, worst.1);
        }
    }

    #[test]
    fn every_act_shows_in_a_small_eye() {
        for k in KINDS {
            let all = acts(k).map(|(name, mut e)| { e.px = 60.0; (name, picture(&e, 150)) });
            let (rest, own) = (&all[0].1, all[0].1.iter().flatten().count());
            for (name, p) in &all[1..] {
                let changed = rest.iter().zip(p).filter(|(a, b)| match (a, b) { (Some(a), Some(b)) => len(sub(*a, *b)) > 0.2, (a, b) => a.is_some() != b.is_some() }).count();
                // A hollow eye hardly closes. Its light goes out instead.
                println!("{k:?} {name} {:.2}", changed as f64 / own as f64);
                assert!(changed as f64 >= 0.12 * own as f64, "{k:?} {name} changes only {:.2} of the eye", changed as f64 / own as f64);
            }
        }
    }

    #[test]
    fn what_can_be_seen_never_loses_a_slot_or_a_normal() {
        for k in KINDS { for (name, e) in acts(k) { for px in [4.0, 15.0, 60.0, 500.0] {
            let e = EyeState { px, ..e.clone() };
            let p = patches(&e);
            assert_eq!(p.len(), EYE);
            for (q, (_, mat)) in p.iter().zip(mats(k)) {
                assert_eq!((q.mat, q.p.len()), (mat, ALONG * ACROSS));
                assert!(q.n.iter().all(|n| (len(*n) - 1.0).abs() < 1e-6), "{k:?} {name} at {px}: broken normals on {:?}", q.mat);
                assert!(q.p.iter().flatten().all(|v| v.is_finite()));
            }
            assert!(!marks(&e).is_empty(), "{k:?} {name} at {px}: nothing to draw");
        } } }
    }

    #[test]
    fn nothing_floats_over_an_open_eye() {
        for k in KINDS.into_iter().filter(|k| *k != EyeKind::Heavy) {
            let s = slots(&an(k));
            for lid in [UPPER, LOWER] { assert!(s[lid].area.size() < 1e-6, "{k:?} has a lid of {:.3} at rest", s[lid].area.size()); }
        }
    }

    #[test]
    fn marks_lie_over_each_other_in_order() {
        for k in KINDS { for (_, e) in acts(k) {
            let m = marks(&e);
            for w in m.windows(2) { assert!(w[1].lift - w[0].lift >= 0.0139 || k == EyeKind::Line && w[0].slot < w[1].slot, "{k:?}"); }
            for q in &m { assert!(q.line.len() >= 6 && dot(q.n, e.out) > 0.99); }
        } }
    }

    #[test]
    fn a_dark_eye_on_dark_skin_turns_to_bone() {
        let night = [0.17, 0.21, 0.38];
        for k in [EyeKind::Bead, EyeKind::Line] {
            assert!(lightness(dyes(k, night, None, None, Time::Night)[DARK]) > 80.0);
            assert!(lightness(dyes(k, SKIN, None, None, Time::Night)[DARK]) < 30.0);
        }
        // and nothing is lost on any skin at any hour
        for skin in ["#ee6a4d", "#8a4a86", "#2e8f8a", "#dca12f", "#2c3660", "#5b6b35", "#7d2740", "#f0dcb4", "#c8372d", "#6fa8d6", "#e58fa0", "#d9b483", "#8fcfae", "#f4f1ea"].map(hex) {
            for time in [Time::Dawn, Time::Day, Time::Dusk, Time::Night] { for k in KINDS {
                let c = dyes(k, skin, None, None, time);
                let far = |a: V3, b: V3| (lightness(seen(a, time)) - lightness(seen(b, time))).abs();
                let main = match k { EyeKind::Tall => far(c[FIELD], skin).max(far(c[BASE], skin)), EyeKind::Almond => far(c[BASE], skin).max(far(c[FIELD], skin)), EyeKind::Hollow => far(c[LIGHT], c[FIELD]), EyeKind::Bead | EyeKind::Line => far(c[DARK], skin), _ => far(c[DARK], c[FIELD]) };
                assert!(main >= 32.0, "{k:?} on {skin:?} at {time:?}: {main:.0}");
            } }
        }
    }

    #[test]
    fn a_bed_follows_a_ball_all_the_way_around() {
        let b = Bed::new([-0.88, -0.6], [0.88, 0.6], |x, y| (1.0 - x * x - y * y).max(0.0).sqrt() - 1.0);
        for i in -8..=8 { for j in -5..=5 {
            let (x, y) = (i as f64 / 8.0 * 0.87, j as f64 / 5.0 * 0.3);
            let s = (1.0 - x * x - y * y).max(0.0).sqrt();
            let [high, right, up] = b.at(x, y);
            assert!((high - (s - 1.0)).abs() < 0.02, "at {x:.2} {y:.2}: {high:.3} instead of {:.3}", s - 1.0);
            assert!((right + x / s).abs() < 0.25 && (up + y / s).abs() < 0.25, "at {x:.2} {y:.2}: {right:.2} {up:.2} instead of {:.2} {:.2}", -x / s, -y / s);
        } }
    }

    #[test]
    fn mouths_open_smile_and_sleep() {
        let m = |kind, smile, open, sleep| MouthState { c: [0.0; 3], r: 1.0, out: [0.0, 0.0, 1.0], kind, x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], bed: Bed::FLAT, head: 1.3, smile, open, sleep, colors: mouth_dyes(SKIN, None, Time::Day), view: [0.0, 0.0, 40.0], px: 200.0, t: 0.0, patches: 0..0 };
        for k in [MouthKind::Line, MouthKind::Small, MouthKind::Long, MouthKind::Grin] {
            let size = |m: &MouthState| mouth_slots(m).map(|s| s.area.size());
            let (calm, wide) = (size(&m(k, 0.0, 0.0, 0.0)), size(&m(k, 0.0, 1.0, 0.0)));
            assert!(calm[INSIDE] == 0.0 && wide[INSIDE] > 0.02 && wide[LIPS] > 2.0 * calm[LIPS], "{k:?} opens");
            assert_eq!(mouth_patches(&m(k, 1.0, 0.0, 0.0)).len(), MOUTH);
            assert!(!mouth_marks(&m(k, 0.0, 0.0, 1.0)).is_empty());
        }
        assert!(mouth_marks(&m(MouthKind::Grin, 1.0, 0.0, 0.0)).iter().any(|q| q.slot == TEETH));
    }
}
