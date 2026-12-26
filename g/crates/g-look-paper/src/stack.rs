//! Sheets of cut paper, stacked back to front. A sheet is a bunch of colored triangles in pixels.
//! Pieces glued onto the same sheet may stand up from it a little, and then shade each other.
use bytemuck::{Pod, Zeroable};
use g_core::*;

pub type P = [f64; 2];

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vert { pub at: [f32; 2], /** color, and how much of it is there */ pub ink: [u8; 4], /** pixels above its own sheet */ pub up: f32 }

/// How a sheet is cut and laid down. Lengths are pixels of a picture 1080 high.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub seed: i64,
    /// How far it floats above what is below, how soft its shadow is, and how dark
    pub gap: f64, pub blur: Option<f64>, pub dark: f64,
    /// Torn instead of cut, 0 to 1
    pub torn: f64,
    /// How shaky the scissors were, and how much of that changes with every pose
    pub warp: f64, pub boil: f64,
    /// Nobody puts a piece back exactly where it was
    pub jitter: f64, pub turn: f64,
    /// How bright the cut edge is
    pub edge: f64,
    /// Longest shadow between pieces on this sheet
    pub relief: f64,
    /// Where the paper's grain is pinned, its angle and its size. Without a pin it sits in the middle of the sheet.
    pub pin: Option<P>, pub spin: f64, pub zoom: f64,
    /// Light that shines through the sheet, 0 to 1, and around it
    pub through: f64, pub halo: f64,
    /// How far light from behind creeps in over the edge on its side, and how hot it gets there, 0 to 1
    pub rim: f64, pub hot: f64,
    /// Tracing paper: how much it hides of what lies under it, 0 to 1. Whatever still shows through is soft. 0 is any other paper.
    pub veil: f64,
    /// How flat it lies, 0 to 1. Any other sheet is a little wavy and has a tone of its own; a flat one has exactly its color.
    pub flat: f64,
}
impl Cut {
    pub const PLAIN: Cut = Cut { seed: 0, gap: 6.0, blur: None, dark: 0.42, torn: 0.0, warp: 2.0, boil: 0.7, jitter: 0.5, turn: 0.0008, edge: 1.0, relief: 0.0, pin: None, spin: 0.0, zoom: 1.0, through: 0.0, halo: 0.0, rim: 0.0, hot: 0.0, veil: 0.0, flat: 0.0 };
}
impl Default for Cut { fn default() -> Self { Cut::PLAIN } }

#[derive(Clone, Copy, Debug)]
pub struct Sheet { pub first: u32, pub count: u32, /** left, top, right, bottom */ pub bounds: [f64; 4], pub at: P, pub cut: Cut, pub ghost: bool }

pub struct Stack {
    pub w: f64, pub h: f64,
    /// Pixels here for one pixel of a 1080 line picture
    pub k: f64,
    pub v: Vec<Vert>, pub sheets: Vec<Sheet>,
    pub pose: i64,
    /// A puppet shifts as one: by how much, and around which point
    pub push: [f64; 3], pub about: P,
    ink: [u8; 4], up: f32,
}
const NONE: [f64; 4] = [1e9, 1e9, -1e9, -1e9];
fn join(a: [f64; 4], b: [f64; 4]) -> [f64; 4] { [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])] }

impl Stack {
    pub fn new(w: u32, h: u32) -> Stack {
        Stack { w: w as f64, h: h as f64, k: h as f64 / 1080.0, v: Vec::with_capacity(1 << 18), sheets: Vec::new(), pose: 0, push: [0.0; 3], about: [0.0; 2], ink: [255; 4], up: 0.0 }
    }
    pub fn clear(&mut self, pose: u32) { self.v.clear(); self.sheets.clear(); self.pose = pose as i64; self.steady(); }
    pub fn steady(&mut self) { self.push = [0.0; 3]; self.about = [0.0; 2]; }

    // ------------------------------------------------------- drawing on a sheet
    pub fn ink(&mut self, c: V3) -> &mut Self { let b = c.map(|x| (clamp01(x) * 255.0 + 0.5) as u8); self.ink = [b[0], b[1], b[2], 255]; self }
    /// Height above the sheet for everything drawn from now on
    pub fn up(&mut self, px: f64) -> &mut Self { self.up = (px * self.k) as f32; self }
    pub fn tri(&mut self, a: P, b: P, c: P) { let u = self.up; self.flap([(a, u), (b, u), (c, u)]); }
    /// A triangle that bends up from the sheet. Heights are in real pixels here.
    /// On a torn sheet without relief they say how quiet its edge is, 0 to 1: a quiet one shows no pale core.
    pub fn flap(&mut self, t: [(P, f32); 3]) {
        // Points beside or behind the lens have no place on the table
        if t.iter().any(|(p, _)| p[0].is_nan() || p[1].is_nan() || p[0].abs() > 1e5 || p[1].abs() > 1e5) { return; }
        for (p, up) in t { self.v.push(Vert { at: [p[0] as f32, p[1] as f32], ink: self.ink, up }); }
    }
    /// A triangle that thins out to nothing. Each corner says how much of the paper is there.
    pub fn veil(&mut self, t: [(P, f64); 3]) {
        let first = self.v.len();
        self.tri(t[0].0, t[1].0, t[2].0);
        for (v, (_, a)) in self.v[first..].iter_mut().zip(t) { v.ink[3] = (clamp01(a) * 255.0 + 0.5) as u8; }
    }
    pub fn quad(&mut self, a: P, b: P, c: P, d: P) { self.tri(a, b, c); self.tri(a, c, d); }
    /// A blade that grows out of the sheet: flat at its foot, `rise` pixels up at the tip
    pub fn blade(&mut self, feet: [P; 2], mid: [P; 2], tip: P, rise: f64) {
        let (o, m, t) = (self.up, self.up + (rise * 0.45 * self.k) as f32, self.up + (rise * self.k) as f32);
        self.flap([(feet[0], o), (feet[1], o), (mid[1], m)]);
        self.flap([(feet[0], o), (mid[1], m), (mid[0], m)]);
        self.flap([(mid[0], m), (mid[1], m), (tip, t)]);
    }
    /// A closed shape that can be seen whole from its middle
    pub fn fan(&mut self, p: &[P]) {
        let n = p.len().max(1) as f64;
        let c = p.iter().fold([0.0; 2], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n]);
        for i in 0..p.len() { self.tri(c, p[i], p[(i + 1) % p.len()]); }
    }
    /// Everything between a line and `low`, a height on the picture
    pub fn under(&mut self, p: &[P], low: f64) {
        for q in p.windows(2) { let (a, b) = (q[0], q[1]); self.quad(a, b, [b[0], low.max(b[1])], [a[0], low.max(a[1])]); }
    }
    pub fn disc(&mut self, c: P, rx: f64, ry: f64, turn: f64, n: usize) {
        let (s, k) = turn.sin_cos();
        let at = |i: usize| { let (y, x) = ((i % n) as f64 / n as f64 * TAU).sin_cos(); let (x, y) = (x * rx, y * ry); [c[0] + x * k - y * s, c[1] + x * s + y * k] };
        for i in 0..n { self.tri(c, at(i), at(i + 1)); }
    }
    /// A strip that follows points, with a half width at each
    pub fn ribbon(&mut self, p: &[P], w: &[f64], round: bool) {
        let n = p.len().min(w.len());
        if n < 2 { return; }
        let side = |i: usize| {
            let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(n - 1)]);
            let (x, y) = (b[0] - a[0], b[1] - a[1]);
            let l = x.hypot(y).max(1e-9);
            let o = [-y / l * w[i], x / l * w[i]];
            ([p[i][0] + o[0], p[i][1] + o[1]], [p[i][0] - o[0], p[i][1] - o[1]])
        };
        for i in 0..n {
            if i + 1 < n { let ((l0, r0), (l1, r1)) = (side(i), side(i + 1)); self.quad(l0, r0, r1, l1); }
            // One that is cut large is cut with more snips
            if round && w[i] > 0.4 { self.disc(p[i], w[i], w[i], 0.0, if w[i] > 26.0 * self.k { 30 } else { 12 }); }
        }
    }

    // ---------------------------------------------------------------- the pile
    /// Cut a sheet and lay it on top
    pub fn sheet(&mut self, ink: V3, cut: Cut, draw: impl FnOnce(&mut Stack)) {
        let first = self.v.len();
        self.ink(ink).up(0.0);
        draw(self);
        let mut b = self.v[first..].iter().fold(NONE, |b, v| { let (x, y) = (v.at[0] as f64, v.at[1] as f64); join(b, [x, y, x, y]) });
        if self.v.len() == first { return; }
        let mut c = cut.pin.unwrap_or([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
        let (k, pose) = (self.k, self.pose * 31);
        let r = |i: i64| hash(pose + i, cut.seed * 7 + 3) * 2.0 - 1.0;
        let ((s, co), (gs, gc)) = ((r(1) * cut.turn).sin_cos(), self.push[2].sin_cos());
        let (dx, dy, about) = (r(2) * cut.jitter * k, r(3) * cut.jitter * k, self.about);
        let push = [self.push[0] * k, self.push[1] * k];
        let shift = |x: f64, y: f64| {
            let (x, y) = (x - c[0], y - c[1]);
            let (x, y) = (c[0] + x * co - y * s + dx - about[0], c[1] + x * s + y * co + dy - about[1]);
            [about[0] + x * gc - y * gs + push[0], about[1] + x * gs + y * gc + push[1]]
        };
        for v in &mut self.v[first..] { let p = shift(v.at[0] as f64, v.at[1] as f64); v.at = p.map(|x| x as f32); }
        c = shift(c[0], c[1]);
        let reach = 60.0 * k;
        b = [b[0] - 4.0, b[1] - 4.0, b[2] + 4.0, b[3] + 4.0];
        if b[2] < -reach || b[3] < -reach || b[0] > self.w + reach || b[1] > self.h + reach { self.v.truncate(first); return; }
        self.sheets.push(Sheet { first: first as u32, count: (self.v.len() - first) as u32, bounds: b, at: c, cut, ghost: false });
    }
    /// Light in the shape of a drawing, laid over everything so far
    pub fn glow(&mut self, blur: f64, strength: f64, seed: i64, draw: impl FnOnce(&mut Stack)) {
        let n = self.sheets.len();
        self.sheet([1.0; 3], Cut { seed, gap: 0.0, blur: Some(blur), dark: 0.0, halo: strength, warp: 0.0, boil: 0.0, jitter: 0.0, turn: 0.0, ..Cut::default() }, draw);
        for s in &mut self.sheets[n..] { s.ghost = true; }
    }
    /// Only the shadow of a drawing
    pub fn shade(&mut self, cut: Cut, draw: impl FnOnce(&mut Stack)) {
        let n = self.sheets.len();
        self.sheet([0.0; 3], cut, draw);
        for s in &mut self.sheets[n..] { s.ghost = true; }
    }
    /// One shadow for everything from sheet `from` on, as a group that lifts off the background together
    pub fn lift(&mut self, from: usize, gap: f64, blur: f64, dark: f64) {
        let Some(group) = self.sheets.get(from..).filter(|g| !g.is_empty()) else { return };
        let (a, z) = (group[0], group[group.len() - 1]);
        let bounds = group.iter().fold(NONE, |b, s| join(b, s.bounds));
        self.sheets.insert(from, Sheet { count: z.first + z.count - a.first, bounds, cut: Cut { gap, blur: Some(blur), dark, torn: 0.0, halo: 0.0, ..a.cut }, ghost: true, ..a });
    }
}
