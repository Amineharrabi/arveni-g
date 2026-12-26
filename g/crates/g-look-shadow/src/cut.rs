//! Flat shapes, as a knife cuts them. Everything this look draws passes through here: hide, card and gel become triangles with a color of light
//! that passes through them, and each point knows how far it is from the nearest edge, so that dye can gather there.
use bytemuck::{Pod, Zeroable};
use g_core::*;
use g_draw::{Canvas, Facts, Shape, Step, Store, P};
use g_render::gpu::Gpu;
use std::f64::consts::PI;
use wgpu::*;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vert { at: [f32; 2], /** pixels to its edge, and over how many of them it fades in */ edge: [f32; 2], /** where this is on the piece itself, in pixels at 1080 lines */ on: [f32; 2], ink: [f32; 4], rim: [f32; 4] }
const LAYOUT: VertexBufferLayout<'static> = VertexBufferLayout { array_stride: std::mem::size_of::<Vert>() as u64, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Float32x4] };

/// How much light passes, 0 to 1 for each color, and what happens at the edge
#[derive(Clone, Copy, Debug)]
pub struct Gel {
    pub t: V3,
    /// 1 for a thing, 0 for an opening through which one sees whatever is behind
    pub there: f64,
    /// Light through the border, and how wide that is in pixels at 1080 lines
    pub rim: V3, pub wide: f64,
    /// Fades in over this many real pixels
    pub soft: f64,
}
impl Gel {
    pub const HOLE: Gel = Gel { t: [1.0; 3], there: 0.0, rim: [1.0; 3], wide: 0.0, soft: 0.0 };
    pub fn plain(t: V3) -> Gel { Gel { t, there: 1.0, rim: t, wide: 0.0, soft: 0.0 } }
    pub fn rimmed(t: V3, rim: V3, wide: f64) -> Gel { Gel { t, there: 1.0, rim, wide, soft: 0.0 } }
}

/// What a piece does to the light of the pieces behind it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way { /** hide over hide gets darker, but never black */ Over, /** takes the place of what was there */ Instead, /** takes its share of the light, whatever is there */ Times }

/// A point of a piece: where it is, how far from the edge, and where on the piece
#[derive(Clone, Copy, Debug)]
pub struct Corner { pub at: P, pub edge: f64, pub on: P }

#[derive(Default, Clone)]
pub struct Cuts { v: Vec<Vert>, runs: Vec<(Way, u32)> }
impl Cuts {
    pub fn clear(&mut self) { self.v.clear(); self.runs.clear(); }
    pub fn is_empty(&self) -> bool { self.v.is_empty() }
    pub fn add(&mut self, more: &Cuts) {
        let from = self.v.len() as u32;
        self.v.extend_from_slice(&more.v);
        for (way, end) in &more.runs { self.end(*way, from + end); }
    }
    fn end(&mut self, way: Way, end: u32) { match self.runs.last_mut() { Some(r) if r.0 == way => r.1 = end, _ => self.runs.push((way, end)) } }

    pub fn tri(&mut self, way: Way, gel: &Gel, c: [Corner; 3]) {
        if !c.iter().all(|c| c.at[0].abs() < 1e6 && c.at[1].abs() < 1e6) { return; }
        let f = |c: V3, w: f64| [c[0] as f32, c[1] as f32, c[2] as f32, w as f32];
        for c in c { self.v.push(Vert { at: c.at.map(|x| x as f32), edge: [c.edge as f32, gel.soft as f32], on: c.on.map(|x| x as f32), ink: f(gel.t, gel.there), rim: f(gel.rim, gel.wide) }); }
        self.end(way, self.v.len() as u32);
    }
    pub fn fan(&mut self, way: Way, gel: &Gel, hub: Corner, ring: &[Corner]) { for i in 0..ring.len() { self.tri(way, gel, [hub, ring[i], ring[(i + 1) % ring.len()]]); } }
    /// A shape that is a stick with its two sides
    pub fn ladder(&mut self, way: Way, gel: &Gel, rungs: &[[Corner; 3]]) {
        for w in rungs.windows(2) { let ([a, m, b], [c, n, d]) = (w[0], w[1]); for t in [[a, m, n], [a, n, c], [m, b, d], [m, d, n]] { self.tri(way, gel, t); } }
    }
    /// A closed outline whose first half runs opposite its second, as those of [`g_core::eyes::Mark`] do. Nothing in it knows its edge.
    pub fn pairs(&mut self, way: Way, gel: &Gel, line: &[P]) {
        let n = line.len();
        let c = |p: P| Corner { at: p, edge: 99.0, on: p };
        for i in 0..(n / 2).saturating_sub(1) { let [a, b, d, e] = [line[i], line[i + 1], line[n - 2 - i], line[n - 1 - i]].map(c); self.tri(way, gel, [a, b, d]); self.tri(way, gel, [a, d, e]); }
    }
    /// A band along a line, `half` as wide at every point. Round at its ends, unless it is closed.
    pub fn band(&mut self, way: Way, gel: &Gel, line: &[P], half: &[f64], closed: bool) { self.strap(way, gel, line, half, closed, [!closed; 2]); }
    /// The same, with a round end only where `round` says so
    pub fn strap(&mut self, way: Way, gel: &Gel, line: &[P], half: &[f64], closed: bool, round: [bool; 2]) {
        let n = line.len();
        if n < 2 || half.len() < n { return; }
        let at = |i: usize| line[i.min(n - 1)];
        let mut run = 0.0;
        let rungs: Vec<[Corner; 3]> = (0..n).map(|i| {
            let (a, b) = if closed { (line[if i == 0 { n - 2 } else { i - 1 }], line[if i == n - 1 { 1 } else { i + 1 }]) } else { (at(i.saturating_sub(1)), at(i + 1)) };
            let d = unit(minus(b, a));
            if i > 0 { run += dist(line[i], line[i - 1]); }
            let (p, h) = (line[i], half[i]);
            [Corner { at: [p[0] + d[1] * h, p[1] - d[0] * h], edge: 0.0, on: [run, h] }, Corner { at: p, edge: h, on: [run, 0.0] }, Corner { at: [p[0] - d[1] * h, p[1] + d[0] * h], edge: 0.0, on: [run, -h] }]
        }).collect();
        self.ladder(way, gel, &rungs);
        for (i, next, r, _) in [(0, 1, rungs[0], round[0]), (n - 1, n - 2, rungs[n - 1], round[1])].into_iter().filter(|e| e.3) {
            let d = unit(minus(line[i], line[next]));
            let (h, c) = (half[i], line[i]);
            if h < 0.6 { continue; }
            let round: Vec<Corner> = (0..=6).map(|k| { let (s, o) = (k as f64 / 6.0 * PI - PI / 2.0).sin_cos(); Corner { at: [c[0] + h * (o * d[0] - s * d[1]), c[1] + h * (o * d[1] + s * d[0])], edge: 0.0, on: r[1].on } }).collect();
            for w in round.windows(2) { self.tri(way, gel, [r[1], w[0], w[1]]); }
        }
    }
    pub fn dot(&mut self, way: Way, gel: &Gel, c: P, r: f64) { self.oval(way, gel, c, r, r, 0.0); }
    pub fn oval(&mut self, way: Way, gel: &Gel, c: P, rx: f64, ry: f64, turn: f64) {
        let (n, (s, o)) = (clamp(5.0 + 3.4 * rx.max(ry).sqrt(), 7.0, 150.0) as usize, turn.sin_cos());
        let ring: Vec<Corner> = (0..n).map(|i| { let (y, x) = (i as f64 / n as f64 * TAU).sin_cos(); let (x, y) = (x * rx, y * ry); let q = [x * o - y * s, x * s + y * o]; Corner { at: [c[0] + q[0], c[1] + q[1]], edge: 0.0, on: q } }).collect();
        self.fan(way, gel, Corner { at: c, edge: rx.min(ry), on: [0.0; 2] }, &ring);
    }
    /// A leaf: pointed at both ends, or round at the far one. `way_to` is its direction, `bend` how far it curls to one side.
    pub fn leaf(&mut self, way: Way, gel: &Gel, from: P, to: f64, long: f64, half: f64, bend: f64, round: bool) {
        let (s, c) = to.sin_cos();
        let on = |u: f64, v: f64| { let v = v + bend * long * u * u; [from[0] + (u * long * c - v * s), from[1] + (u * long * s + v * c)] };
        const N: usize = 6;
        let rungs: Vec<[Corner; 3]> = (0..=N).map(|i| {
            let u = i as f64 / N as f64;
            let h = half * if round { (PI * u.powf(1.7)).sin().max(0.0).powf(0.7) } else { (PI * u.powf(0.8)).sin().max(0.0) };
            [Corner { at: on(u, h), edge: 0.0, on: [u * long, h] }, Corner { at: on(u, 0.0), edge: h, on: [u * long, 0.0] }, Corner { at: on(u, -h), edge: 0.0, on: [u * long, -h] }]
        }).collect();
        self.ladder(way, gel, &rungs);
    }
    /// A new moon that opens in direction `to`
    pub fn crescent(&mut self, way: Way, gel: &Gel, c: P, to: f64, r: f64, thick: f64) {
        const N: usize = 8;
        let at = |i: usize, k: f64| { let a = to + PI + (i as f64 / N as f64 - 0.5) * 2.6; let q = r * k; [c[0] + a.cos() * q, c[1] + a.sin() * q] };
        let rungs: Vec<[Corner; 3]> = (0..=N).map(|i| { let h = 0.5 * thick * (i as f64 / N as f64 * PI).sin(); [(1.0 + h, 0.0), (1.0, h * r), (1.0 - h, 0.0)].map(|(k, edge)| Corner { at: at(i, k), edge, on: at(i, k) }) }).collect();
        self.ladder(way, gel, &rungs);
    }
}

pub fn minus(a: P, b: P) -> P { [a[0] - b[0], a[1] - b[1]] }
pub fn along(a: P, b: P, t: f64) -> P { [mix(a[0], b[0], t), mix(a[1], b[1], t)] }
pub fn dist(a: P, b: P) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }
pub fn unit(a: P) -> P { let l = a[0].hypot(a[1]).max(1e-9); [a[0] / l, a[1] / l] }
/// How far a point is from a stretch between two others, and how far along that is
pub fn near(p: P, a: P, b: P) -> (f64, f64) {
    let (d, q) = (minus(b, a), minus(p, a));
    let t = clamp01((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12));
    ((q[0] - t * d[0]).hypot(q[1] - t * d[1]), t)
}

/// Hide is never even: it has thin and thick places, and dye runs to its edges
const HIDE: &str = "
struct Cut { @builtin(position) pos: vec4f, @location(0) edge: vec2f, @location(1) on: vec2f, @location(2) ink: vec4f, @location(3) rim: vec4f };
@vertex fn vs(@location(0) at: vec2f, @location(1) edge: vec2f, @location(2) on: vec2f, @location(3) ink: vec4f, @location(4) rim: vec4f) -> Cut { return Cut(clipAt(at), edge, on, ink, rim); }
fn light(i: Cut) -> vec4f {
  let k = F.px.x; let own = i.ink.rgb * (1.0 + 0.12 * (fbm2(i.on * 0.022 + 3.0) - 0.5) + 0.07 * (vnoise(i.on * 0.16) - 0.5));
  let wide = i.rim.w * k * (0.78 + 0.44 * vnoise(i.on * 0.05 + 9.0));
  let t = mix(i.rim.rgb, own, smoothstep(wide - 1.1 * k, wide + 1.1 * k, i.edge.x + 1e-3) * step(0.01, wide) + step(wide, 0.01));
  let here = select(1.0, smoothstep(0.0, i.edge.y, i.edge.x), i.edge.y > 0.0);
  return vec4f(mix(vec3f(1.0), t, here), i.ink.a * here);
}
";

/// One layer of flat shapes: everything that hangs about as far from the cloth. Where nothing is all light passes, and alpha is 0.
pub struct Layer { pub cuts: Cuts, pub canvas: Canvas, steps: [Step; 3], store: Store }
impl Layer {
    pub fn new(facts: &Facts) -> Layer {
        let gpu = facts.gpu;
        let canvas = Canvas::new(gpu, gpu.width, gpu.height, TextureFormat::Rgba16Float, 4);
        let part = |src_factor, dst_factor| BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
        let there = part(BlendFactor::One, BlendFactor::OneMinusSrcAlpha);
        let step = |out: &str, color| facts.step(Shape::Own(&[LAYOUT]), &[HIDE, "@fragment fn fs(i: Cut) -> @location(0) vec4f { let c = light(i); return ", out, "; }"].concat(), &canvas, color, &[]);
        let steps = [
            // Light * half of (1 + what was there): the lower piece shows through, but two dark ones don't make a hole in the picture
            step("vec4f(c.rgb * 0.5, c.a)", Some(BlendState { color: part(BlendFactor::One, BlendFactor::Src), alpha: there })),
            step("c", None),
            step("c", Some(BlendState { color: part(BlendFactor::Dst, BlendFactor::Zero), alpha: there })),
        ];
        Layer { steps, cuts: Cuts::default(), store: Store::new(BufferUsages::VERTEX), canvas }
    }
    pub fn draw(&mut self, gpu: &Gpu, enc: &mut CommandEncoder) {
        let buffer = self.store.set(gpu, &self.cuts.v).cloned();
        let mut pass = self.canvas.begin(enc, Some([1.0, 1.0, 1.0, 0.0]));
        let Some(buffer) = buffer.filter(|_| !self.cuts.is_empty()) else { return };
        let mut from = 0;
        for (way, end) in &self.cuts.runs {
            self.steps[*way as usize].on(&mut pass);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(from..*end, 0..1);
            from = *end;
        }
    }
}
