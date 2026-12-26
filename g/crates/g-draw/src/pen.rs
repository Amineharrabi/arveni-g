//! Strokes and filled shapes, in the order they are painted.
use crate::{facts::Who, tools::{Step, Store}, view::P};
use bytemuck::{Pod, Zeroable};
use g_core::*;
use g_render::{gpu::Gpu, text};
use wgpu::*;

/// One point of a stroke
#[derive(Clone, Copy, Debug)]
pub struct Dot {
    /// Pixels of the picture, and meters away
    pub at: P, pub z: f64,
    /// Width of the stroke in pixels, and how much is on the brush, 0 to 1
    pub wide: f64, pub load: f64,
    /// Meters on the surface below, for hairs and grain that travel with it. A stroke that lies on nothing, with a `z` of 0, counts its own pixels instead.
    pub place: [f64; 2],
}
impl Dot { pub fn new(at: P, wide: f64) -> Dot { Dot { at, z: 0.0, wide, load: 1.0, place: [0.0; 2] } } }

/// What a whole stroke or shape has in common
#[derive(Clone, Copy, Debug)]
pub struct Nib {
    pub ink: V3, pub alpha: f64,
    /// Whose it is: see `mine` in [`crate::wgsl::STROKE`]
    pub who: u32,
    /// Two numbers for the look's own shader. The hairs of a brush take the first as their seed.
    pub more: [f64; 2],
    /// Room beyond both ends, in half widths. 1 is enough for a round end, a dry one runs out over 2 or 3.
    pub room: f64,
}
impl Default for Nib { fn default() -> Self { Nib { ink: [0.0; 3], alpha: 1.0, who: Who::Nobody.code(0), more: [0.0; 2], room: 1.0 } } }

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vert { at: [f32; 3], off: [f32; 2], run: [f32; 2], place: [f32; 2], load: f32, ink: [u8; 4], more: [f32; 2], who: u32 }
pub(crate) const LAYOUT: VertexBufferLayout<'static> = VertexBufferLayout {
    array_stride: std::mem::size_of::<Vert>() as u64, step_mode: VertexStepMode::Vertex,
    attributes: &vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Float32x2, 4 => Float32, 5 => Unorm8x4, 6 => Float32x2, 7 => Uint32],
};

/// Everything that one step draws. Keep it from pose to pose, and clear it before each.
pub struct Pen { v: Vec<Vert>, i: Vec<u32>, store: (Store, Store), sent: usize }
impl Default for Pen { fn default() -> Self { Pen { v: Vec::new(), i: Vec::new(), store: (Store::new(BufferUsages::VERTEX), Store::new(BufferUsages::INDEX)), sent: 0 } } }

/// Steeper bends than this get a round outside
const BEND: f64 = 0.35;
/// So much wider than the stroke is what carries it, or its edge could not be soft
const EDGE: f64 = 1.0;

impl Pen {
    pub fn clear(&mut self) { self.v.clear(); self.i.clear(); self.sent = 0; }
    pub fn is_empty(&self) -> bool { self.i.is_empty() }
    /// Add what others drew, on top. So many hands can draw at once.
    pub fn add(&mut self, other: &Pen) {
        let first = self.v.len() as u32;
        self.v.extend_from_slice(&other.v);
        self.i.extend(other.i.iter().map(|k| k + first));
    }

    /// A stroke through these points. A single one gives a round spot. A closed one has no ends.
    pub fn line(&mut self, dots: &[Dot], closed: bool, nib: &Nib) {
        let mut d: Vec<Dot> = Vec::with_capacity(dots.len() + 1);
        for q in dots {
            if !(q.at[0].is_finite() && q.at[1].is_finite() && q.at[0].abs() < 1e5 && q.at[1].abs() < 1e5) { continue; }
            if d.last().is_none_or(|l| far(l.at, q.at) > 0.02) { d.push(*q); }
        }
        if closed { while d.len() > 2 && far(d[0].at, d[d.len() - 1].at) < 0.02 { d.pop(); } }
        let closed = closed && d.len() > 2;
        let Some(first) = d.first().copied() else { return };
        if closed { d.push(first); } else if d.len() == 1 { d.push(Dot { at: [first.at[0] + 0.01, first.at[1]], ..first }); }
        let n = d.len();
        let way: Vec<P> = d.windows(2).map(|w| { let l = far(w[0].at, w[1].at); [(w[1].at[0] - w[0].at[0]) / l, (w[1].at[1] - w[0].at[1]) / l] }).collect();
        let mut long = vec![0.0; n];
        for i in 1..n { long[i] = long[i - 1] + far(d[i - 1].at, d[i].at); }
        let all = long[n - 1];
        // Two points on both sides of the middle line. `right` is where the right side lies, `run` how far along we are.
        let start = self.v.len() as u32;
        let ink = [nib.ink[0], nib.ink[1], nib.ink[2], nib.alpha].map(|x| (clamp01(x) * 255.0 + 0.5) as u8);
        let mut pairs = 0u32;
        let mut pair = |pen: &mut Pen, q: &Dot, at: P, right: P, stretch: f64, run: f64| {
            let half = 0.5 * q.wide.max(0.0);
            for side in [-1.0, 1.0] {
                let o = side * (half + EDGE);
                pen.v.push(Vert {
                    at: [(at[0] + right[0] * o * stretch) as f32, (at[1] + right[1] * o * stretch) as f32, q.z as f32], off: [o as f32, half as f32],
                    // A ring has no end, so nothing in it is near one
                    run: if closed { [1e6; 2] } else { [run as f32, (all - run) as f32] }, place: if q.z > 0.0 { q.place } else { [q.place[0], q.place[1] + run] }.map(|x| x as f32), load: q.load as f32, ink, more: nib.more.map(|x| x as f32), who: nib.who,
                });
            }
            pairs += 1;
        };
        let right = |w: P| [-w[1], w[0]];
        for i in 0..n {
            let (a, b) = (if i > 0 { way[i - 1] } else if closed { way[n - 2] } else { way[0] }, if i < n - 1 { way[i] } else if closed { way[0] } else { way[n - 2] });
            let turn = (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]);
            let beyond = nib.room * 0.5 * d[i].wide + EDGE;
            if !closed && i == 0 { pair(self, &d[0], [d[0].at[0] - b[0] * beyond, d[0].at[1] - b[1] * beyond], right(b), 1.0, -beyond); }
            // Gentle bends share one pair of points. In sharp ones the outer side goes around in steps, so no wedge stays open.
            let steps = if turn.abs() <= BEND { 0 } else { (turn.abs() / BEND).ceil() as usize };
            for k in 0..=steps {
                let part = if steps == 0 { 0.5 } else { k as f64 / steps as f64 };
                let (s, c) = (turn * part).sin_cos();
                pair(self, &d[i], d[i].at, right([a[0] * c - a[1] * s, a[1] * c + a[0] * s]), if steps == 0 { 1.0 / (turn / 2.0).cos() } else { 1.0 }, long[i]);
            }
            if !closed && i == n - 1 { pair(self, &d[i], [d[i].at[0] + a[0] * beyond, d[i].at[1] + a[1] * beyond], right(a), 1.0, all + beyond); }
        }
        for k in 0..pairs.saturating_sub(1) { let o = start + 2 * k; self.i.extend([o, o + 1, o + 3, o, o + 3, o + 2]); }
    }

    /// Fill outlines with a soft edge of one pixel. An outline that runs the other way around inside of another one is a hole, and outlines that cross themselves are fine.
    /// What is thinner than a pixel gets paler, not thinner. Its `place` is the pixel, counted from the shape's middle.
    pub fn fill(&mut self, outlines: &[Vec<P>], z: f64, nib: &Nib) {
        let good: Vec<Vec<P>> = outlines.iter().filter(|o| o.len() > 2 && o.iter().flatten().all(|x| x.is_finite() && x.abs() < 1e5)).cloned().collect();
        let n = good.iter().map(|o| o.len()).sum::<usize>().max(1) as f64;
        let mid = good.iter().flatten().fold([0.0; 2], |m, p| [m[0] + p[0] / n, m[1] + p[1] / n]);
        let ink = [nib.ink[0], nib.ink[1], nib.ink[2], nib.alpha].map(|x| (clamp01(x) * 255.0 + 0.5) as u8);
        const DEEP: f64 = 1e4; // as if it were a very wide stroke
        let mut put = |p: P, off: f64| {
            self.v.push(Vert { at: [p[0] as f32, p[1] as f32, z as f32], off: [off as f32, DEEP as f32], run: [1e6; 2], place: [(p[0] - mid[0]) as f32, (p[1] - mid[1]) as f32], load: 1.0, ink, more: nib.more.map(|x| x as f32), who: nib.who });
            self.i.push(self.v.len() as u32 - 1);
        };
        // Which way is out, at every edge. Nothing if the shape lies on both sides of it.
        let edge = |o: &[P], i: usize| -> P {
            let (a, b) = (o[i], o[(i + 1) % o.len()]);
            let l = far(a, b);
            if l < 1e-6 { return [0.0; 2]; }
            let side = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let at = |s: f64| inside(&good, [(a[0] + b[0]) / 2.0 + side[0] * s, (a[1] + b[1]) / 2.0 + side[1] * s]) as u8 as f64;
            let s = at(-1e-3) - at(1e-3);
            [side[0] * s, side[1] * s]
        };
        // How thick the shape is behind an edge, up to one pixel
        let thick = |o: &[P], i: usize, out: P| -> f64 {
            let m = [0, 1].map(|k| (o[i][k] + o[(i + 1) % o.len()][k]) / 2.0);
            let across = |a: P, b: P| {
                let [[u, x], [v, y]] = [a, b].map(|p| [(p[0] - m[0]) * out[1] - (p[1] - m[1]) * out[0], -(p[0] - m[0]) * out[0] - (p[1] - m[1]) * out[1]]);
                if (u <= 0.0) == (v <= 0.0) { 1.0 } else { let d = x + (y - x) * u / (u - v); if d > 1e-6 { d.min(1.0) } else { 1.0 } }
            };
            good.iter().flat_map(|c| (0..c.len()).map(|k| across(c[k], c[(k + 1) % c.len()]))).fold(1.0, f64::min)
        };
        // The color thins out over the pixel that has the outline in its middle, so the full part begins half a pixel further in.
        // Where the shape is thinner than that, both sides meet in its middle with as much color as there is shape.
        let mut full = good.clone();
        let mut rim = Vec::new();
        for (k, o) in good.iter().enumerate() {
            let n = o.len();
            let out: Vec<P> = (0..n).map(|i| edge(o, i)).collect();
            let way: Vec<P> = (0..n).map(|i| { let (p, q) = (out[(i + n - 1) % n], out[i]); let k = 0.5 / (1.0 + p[0] * q[0] + p[1] * q[1]).max(0.4); [(p[0] + q[0]) * k, (p[1] + q[1]) * k] }).collect();
            let deep: Vec<f64> = (0..n).map(|i| if out[i] == [0.0; 2] { 1.0 } else { thick(o, i, out[i]) }).collect();
            let deep: Vec<f64> = (0..n).map(|i| deep[i].min(deep[(i + n - 1) % n])).collect();
            // A dot is small both ways
            let size = [0, 1].map(|k| o.iter().map(|p| p[k]).fold(f64::MIN, f64::max) - o.iter().map(|p| p[k]).fold(f64::MAX, f64::min));
            let size = size[0].max(size[1]).min(1.0);
            let by = |i: usize, s: f64| [o[i][0] + way[i][0] * s, o[i][1] + way[i][1] * s];
            let (inner, outer) = (|i: usize| (by(i, -deep[i]), 0.5 - deep[i] * size), |i: usize| (by(i, 2.0 - deep[i]), 0.5));
            full[k] = (0..n).map(|i| inner(i).0).collect();
            for i in (0..n).filter(|i| out[*i] != [0.0; 2]) { let j = (i + 1) % n; rim.push([inner(i), inner(j), outer(j), inner(i), outer(j), outer(i)]); }
        }
        for p in text::triangles(&full).into_iter().flatten() { put(p, 0.0); }
        for (p, off) in rim.into_iter().flatten() { put(p, DEEP + off); }
    }

    /// Send everything to the card. Say this after the last stroke, before the pass begins.
    pub fn send(&mut self, gpu: &Gpu) { self.store.0.set(gpu, &self.v); self.store.1.set(gpu, &self.i); self.sent = self.i.len(); }
    pub fn draw(&self, pass: &mut RenderPass, step: &Step) {
        let (Some(v), Some(i), true) = (self.store.0.get(), self.store.1.get(), self.sent > 0) else { return };
        step.on(pass);
        pass.set_vertex_buffer(0, v.slice(..));
        pass.set_index_buffer(i.slice(..), IndexFormat::Uint32);
        pass.draw_indexed(0..self.sent as u32, 0, 0..1);
    }
}

fn far(a: P, b: P) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }
/// Is a point inside, by the same rule that fills the shape
fn inside(outlines: &[Vec<P>], p: P) -> bool {
    let mut wind = 0;
    for c in outlines { for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        if (a[1] <= p[1]) != (b[1] <= p[1]) && a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) < p[0] { wind += if b[1] > a[1] { 1 } else { -1 }; }
    } }
    wind != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    /// How much each pixel gets, worked out here the way the card does it
    fn paint(pen: &Pen, w: usize, h: usize) -> Vec<f64> {
        let mut out = vec![0.0f64; w * h];
        for t in pen.i.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| pen.v[t[k] as usize]);
            let p = v.map(|v| [v.at[0] as f64, v.at[1] as f64]);
            let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
            if area.abs() < 1e-9 { continue; }
            let range = |k: usize, top: usize| (p.iter().map(|q| q[k]).fold(f64::MAX, f64::min).max(0.0) as usize, (p.iter().map(|q| q[k]).fold(0.0, f64::max).ceil() as usize).min(top));
            for y in range(1, h).0..range(1, h).1 { for x in range(0, w).0..range(0, w).1 {
                let q = [x as f64 + 0.5, y as f64 + 0.5];
                let e = |a: P, b: P| ((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])) / area;
                let b = [e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1])];
                if b.iter().any(|b| *b < -1e-9) { continue; }
                let of = |f: fn(&Vert) -> f32| (0..3).map(|k| f(&v[k]) as f64 * b[k]).sum::<f64>();
                let (off, half, run) = (of(|v| v.off[0]), of(|v| v.off[1]), (-of(|v| v.run[0])).max(-of(|v| v.run[1])).max(0.0));
                let c = (half - off.hypot(run) + 0.5).clamp(0.0, 1.0);
                out[y * w + x] = out[y * w + x].max(c);
            } }
        }
        out
    }

    #[test]
    fn a_sharp_bend_has_no_gap() {
        // Every hairpin and corner, wide and narrow: all points within half a width of the path must be covered
        for turn in [0.2f64, 0.9, 1.6, 2.4, 3.0, 3.14] { for wide in [3.0, 12.0, 30.0] {
            let mut pen = Pen::default();
            let path = [[20.0, 60.0], [70.0, 60.0], [70.0 + 45.0 * turn.cos(), 60.0 + 45.0 * turn.sin()]];
            pen.line(&path.map(|p| Dot::new(p, wide)), false, &Nib::default());
            let a = paint(&pen, 140, 130);
            for y in 0..130 { for x in 0..140 {
                let q = [x as f64 + 0.5, y as f64 + 0.5];
                let near = path.windows(2).map(|w| { let (d, e) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [q[0] - w[0][0], q[1] - w[0][1]]); let k = clamp01((e[0] * d[0] + e[1] * d[1]) / (d[0] * d[0] + d[1] * d[1])); (e[0] - k * d[0]).hypot(e[1] - k * d[1]) }).fold(f64::MAX, f64::min);
                if near < 0.5 * wide - 1.0 { assert!(a[y * 140 + x] > 0.55, "a hole at {x},{y}: turn {turn}, width {wide}, {}", a[y * 140 + x]); }
                if near > 0.56 * wide + 1.5 { assert!(a[y * 140 + x] < 0.45, "a lump at {x},{y}: turn {turn}, width {wide}, {}", a[y * 140 + x]); }
            } }
        } }
    }
    #[test]
    fn a_shape_keeps_its_hole() {
        let ring = |r: f64, back: bool| (0..40).map(|i| { let a = i as f64 / 40.0 * TAU * if back { -1.0 } else { 1.0 }; [50.0 + r * a.cos(), 50.0 + r * a.sin()] }).collect::<Vec<P>>();
        let mut pen = Pen::default();
        pen.fill(&[ring(40.0, false), ring(20.0, true)], 1.0, &Nib::default());
        let a = paint(&pen, 100, 100);
        assert_eq!((a[50 * 100 + 50], a[50 * 100 + 20], a[50 * 100 + 5]), (0.0, 1.0, 0.0));
        let area: f64 = a.iter().sum();
        assert!((area - TAU / 2.0 * (1600.0 - 400.0) * 0.996).abs() < 25.0, "{area}");
    }
    #[test]
    fn a_shape_that_gets_thin_gets_paler_and_never_pops() {
        // As much color as there is shape, wherever it lies between the pixels and whichever way it runs
        let mut last = 0.0;
        for step in 1..40 {
            let wide = step as f64 * 0.07;
            let mut mean = 0.0;
            for k in 0..12 {
                let ((s, c), x) = ((k as f64 * 0.55).sin_cos(), 50.0 + k as f64 * 0.13);
                let at = |u: f64, v: f64| [x + u * c - v * s, 50.0 + u * s + v * c];
                let mut pen = Pen::default();
                pen.fill(&[(0..=20).map(|i| at(i as f64 * 3.0 - 30.0, -0.5 * wide)).chain((0..=20).rev().map(|i| at(i as f64 * 3.0 - 30.0, 0.5 * wide))).collect()], 1.0, &Nib::default());
                mean += paint(&pen, 100, 100).iter().sum::<f64>() / 60.0 / 12.0;
            }
            assert!((mean - wide).abs() < 0.05 + 0.08 * wide, "{wide:.2} pixels wide, painted as {mean:.2}");
            assert!(mean > last - 0.01, "{wide:.2} pixels: {last:.2} and then {mean:.2}");
            last = mean;
        }
    }
    #[test]
    fn nothing_breaks_a_pen() {
        let mut pen = Pen::default();
        for bad in [vec![], vec![[f64::NAN, 1.0]], vec![[5.0, 5.0]; 4], vec![[1.0, 1.0], [f64::INFINITY, 0.0], [2.0, 2.0]]] {
            pen.line(&bad.iter().map(|p| Dot::new(*p, 4.0)).collect::<Vec<_>>(), true, &Nib::default());
            pen.fill(&[bad.clone(), bad], 1.0, &Nib::default());
        }
        assert!(pen.v.iter().all(|v| v.at.iter().all(|x| x.is_finite())));
    }
}
