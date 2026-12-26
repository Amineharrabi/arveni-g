//! A stroke of the brush, and the order strokes go down in.
use bytemuck::{Pod, Zeroable};
use g_core::*;
use rayon::prelude::*;

/// One stroke, as the graphics card reads it. It belongs to a point in the world and lies along a direction there.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Stroke {
    pub p: [f32; 3],
    /// A material code as in [`Mesh::code`], or one of the kinds below
    pub code: f32,
    pub dir: [f32; 3], pub long: f32,
    pub n: [f32; 3], pub wide: f32,
    pub seed: f32,
    /// Added to the light that falls here
    pub tone: f32,
    pub alpha: f32,
    /// The brush, and 16 times whose body it paints: see [`Stroke::of`]
    pub brush: f32,
}
pub const FLOATS: usize = 16;

/// The air itself. `p` is a direction, and lengths are angles.
pub const AIR: f32 = -1.0;
/// The same, but `n` is the color
pub const DAB: f32 = -2.0;
/// The far valley, where there is no sea
pub const VALLEY: f32 = -3.0;

/// Flat bristle brush, 0 to 9. Then riggers for one flick of grass, and filberts for a petal or a leaf.
pub const RIGGER: f64 = 10.0;
pub const FILBERT: f64 = 13.0;

pub fn f3(v: V3) -> [f32; 3] { v.map(|x| x as f32) }

impl Stroke {
    /// A flat brush, chosen by the seed. Change fields for anything else.
    pub fn new(p: V3, code: f32, dir: V3, long: f64, n: V3, wide: f64, seed: f64) -> Stroke {
        Stroke { p: f3(p), code, dir: f3(dir), long: long as f32, n: f3(n), wide: wide as f32, seed: seed as f32, tone: 0.0, alpha: 1.0, brush: (seed * 10.0).floor().min(9.0) as f32 }
    }
    pub fn tone(mut self, tone: f64) -> Self { self.tone = tone as f32; self }
    pub fn alpha(mut self, alpha: f64) -> Self { self.alpha = alpha as f32; self }
    /// `pick` chooses one of the three brushes of a kind
    pub fn with(mut self, kind: f64, pick: f64) -> Self { self.brush = (kind + (pick * 3.0).floor().clamp(0.0, 2.0)) as f32; self }
    /// Keep the stroke on the piece it paints. `who` is what [`mark`] gives, or 1 for thick wood and 2 for what lies under its bark.
    /// Ground belongs to nobody, but its pieces have numbers too. Say this after the brush.
    pub fn of(mut self, who: u32) -> Self { self.brush += 16.0 * who as f32; self }
}

/// The number of one piece of one body, small enough to survive as a float. Pieces count from 1; 0 stands for features drawn on others.
pub fn mark(group: u32, piece: usize) -> u32 { group % 1024 + 1024 * if piece < 1000 { piece as u32 } else { 0 } }

/// A stroke that never moves, with its place in the order
pub type Fixed = (f64, Stroke);

/// Strokes that wait for their turn. What is far away goes down first.
#[derive(Default)]
pub struct Pile { keys: Vec<u64>, strokes: Vec<Stroke> }

// Beyond every real distance: the backdrop goes down before anything that stands in it
pub const AT_SKY: f64 = 90000.0;
pub const AT_SEA: f64 = 86000.0;
pub const AT_LAND: f64 = 83000.0;
pub const AT_TITLE: f64 = 79000.0;
pub const AT_GROUND: f64 = 50000.0;

fn rank(depth: f64) -> u64 { ((100000.0 - depth.clamp(-100.0, 99999.0)) * 256.0) as u64 }

impl Pile {
    pub fn clear(&mut self) { self.keys.clear(); self.strokes.clear(); }
    pub fn put(&mut self, depth: f64, s: Stroke) { self.keys.push(rank(depth) << 32 | self.strokes.len() as u64); self.strokes.push(s); }
    /// Work out many strokes on all cores. Each thing gives up to `N`.
    pub fn lay<T: Sync, const N: usize>(&mut self, things: &[T], f: impl Fn(usize, &T) -> [Option<(f64, Stroke)>; N] + Sync) {
        const PIECE: usize = 2048;
        let done: Vec<Vec<(f64, Stroke)>> = things.par_chunks(PIECE).enumerate().map(|(k, part)| {
            let mut out = Vec::with_capacity(part.len());
            for (i, t) in part.iter().enumerate() { out.extend(f(k * PIECE + i, t).into_iter().flatten()); }
            out
        }).collect();
        for part in done { for (depth, s) in part { self.put(depth, s); } }
    }
    /// Copy everything to `out` in painting order. Returns where each of `splits` falls: strokes before it are farther away.
    pub fn sort(&mut self, splits: &[f64], out: &mut Vec<Stroke>) -> Vec<u32> {
        self.keys.par_sort_unstable();
        let (first, strokes) = (out.len(), &self.strokes);
        out.par_extend(self.keys.par_iter().map(|k| strokes[*k as u32 as usize]));
        splits.iter().map(|s| (first + self.keys.partition_point(|k| k >> 32 < rank(*s))) as u32).collect()
    }
}

/// Which points are worth a stroke from this camera
pub struct Sight(Cam);
impl Sight {
    pub fn new(cam: &Cam) -> Sight { Sight(*cam) }
    /// Where a point is on the screen, from -1 on the left to 1 on the right
    pub fn x(&self, p: V3) -> f64 { self.0.project(p)[0] }
    /// Depth of a point if a stroke of this length could reach into the picture
    pub fn sees(&self, p: V3, long: f64) -> Option<f64> {
        let q = self.0.project(p);
        let r = 0.6 * long * self.0.s / q[2].max(0.1) + 0.02;
        (q[2] > 0.25 && q[1].abs() < 1.0 + r && q[0].abs() < 1.0 + r / self.0.aspect).then_some(q[2])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn far_strokes_go_first_and_ties_keep_their_order() {
        let at = |x: f64| Stroke::new([x, 0.0, 0.0], 0.0, [1.0, 0.0, 0.0], 1.0, [0.0, 1.0, 0.0], 1.0, 0.5);
        let mut p = Pile::default();
        for (d, x) in [(3.0, 0.0), (AT_SKY, 1.0), (7.0, 2.0), (3.0, 3.0), (5.0, 4.0)] { p.put(d, at(x)); }
        let mut out = Vec::new();
        let cuts = p.sort(&[6.0, 1.0], &mut out);
        assert_eq!(out.iter().map(|s| s.p[0] as i32).collect::<Vec<_>>(), [1, 2, 4, 0, 3]);
        assert_eq!(cuts, [2, 5]);
    }
    #[test]
    fn strokes_know_whose_body_they_paint() {
        for (group, piece, brush) in [(1, 1, 0.99), (1023, 999, 0.0), (7, 1000, 0.5), (3, 0, 0.3)] {
            let s = Stroke::new([0.0; 3], 0.0, [1.0, 0.0, 0.0], 1.0, [0.0, 1.0, 0.0], 1.0, brush).of(mark(group, piece));
            let (who, b) = (s.brush as u32 / 16, s.brush as u32 % 16);
            assert_eq!((who % 1024, who / 1024, b), (group, if piece < 1000 { piece as u32 } else { 0 }, (brush * 10.0) as u32));
        }
    }
    #[test]
    fn a_pile_is_the_same_on_any_number_of_threads() {
        let things: Vec<usize> = (0..9000).collect();
        let lay = |threads: usize| rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| {
            let mut p = Pile::default();
            p.lay(&things, |i, t| [(t % 3 > 0).then(|| (hash(i as i64, 1) * 9.0, Stroke::new([*t as f64, 0.0, 0.0], 0.0, [1.0, 0.0, 0.0], 1.0, [0.0, 1.0, 0.0], 1.0, 0.5)))]);
            let mut out = Vec::new();
            p.sort(&[], &mut out);
            out.iter().map(|s| s.p[0]).collect::<Vec<_>>()
        });
        assert_eq!(lay(1), lay(7));
    }
}
