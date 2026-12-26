//! One stitch: a thread that comes out of the cloth at one place and goes back in at another. Everything in the picture is made of these.
use bytemuck::{Pod, Zeroable};
use g_core::*;
use g_draw::P;
use wgpu::*;

/// What a thread is spun of. The numbers are shared with the shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Make { /** cotton with a silky shine */ Floss, /** foil wound around a core */ Metal, /** wound around the needle and pulled down: a dot */ Knot, /** thick, and lying on the cloth instead of going through it */ Cord }

/// Lengths are pixels of the picture
#[derive(Clone, Copy, Debug)]
pub struct Stitch {
    pub a: P, pub b: P,
    /// How far its middle lies to the right of the straight way from `a` to `b`
    pub bow: f64,
    pub wide: f64,
    pub ink: V3, pub make: Make,
    /// How high it stands over the cloth in the middle, compared to its length. It decides where along the thread the light sits.
    pub arch: f64,
    /// Where in its twist it begins, in turns
    pub twist: f64,
}
impl Stitch {
    pub fn new(a: P, b: P, wide: f64, ink: V3) -> Stitch { Stitch { a, b, bow: 0.0, wide, ink, make: Make::Floss, arch: 0.35, twist: 0.0 } }
    pub fn knot(at: P, wide: f64, ink: V3) -> Stitch { Stitch { make: Make::Knot, ..Stitch::new(at, [at[0] + 0.01, at[1]], wide, ink) } }
    pub fn long(&self) -> f64 { far(self.a, self.b) }
    /// A point on it, 0 at its start and 1 at its end
    pub fn at(&self, t: f64) -> P {
        let (d, l) = ([self.b[0] - self.a[0], self.b[1] - self.a[1]], self.long().max(1e-9));
        let k = 4.0 * t * (1.0 - t) * self.bow / l;
        [self.a[0] + d[0] * t - d[1] * k, self.a[1] + d[1] * t + d[0] * k]
    }
    /// Only the part of it between two places, on the same curve
    pub fn part(&self, from: f64, to: f64) -> Stitch { Stitch { a: self.at(from), b: self.at(to), bow: self.bow * (to - from).powi(2), ..*self } }
    pub fn sound(&self) -> bool { [self.a[0], self.a[1], self.b[0], self.b[1], self.bow, self.wide].iter().all(|x| x.is_finite() && x.abs() < 2e4) && self.wide > 0.3 }
}
pub fn far(a: P, b: P) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }
pub fn along(a: P, b: P, t: f64) -> P { [mix(a[0], b[0], t), mix(a[1], b[1], t)] }

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Strand { ends: [f32; 4], shape: [f32; 4], ink: [u8; 4], make: u32 }
impl Strand {
    pub fn of(s: &Stitch) -> Strand {
        let f = |x: f64| x as f32;
        let ink = [s.ink[0], s.ink[1], s.ink[2], 1.0].map(|x| (clamp01(x) * 255.0 + 0.5) as u8);
        Strand { ends: [f(s.a[0]), f(s.a[1]), f(s.b[0]), f(s.b[1])], shape: [f(s.bow), f(s.wide), f(s.arch), f(s.twist)], ink, make: s.make as u32 }
    }
}
pub const LAYOUT: VertexBufferLayout<'static> = VertexBufferLayout { array_stride: std::mem::size_of::<Strand>() as u64, step_mode: VertexStepMode::Instance, attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4, 3 => Uint32] };
/// Where the shadow of a thread falls, as in the shader. Rows are sewn this way, or each would throw its shadow on the one before and make it dark.
pub const FALL: P = [1.5, 1.8];
/// Points of one strand
pub const POINTS: u32 = 36;

/// A lamp stands over the upper left. What it does to a thread depends on where the thread goes, not on what it lies on: threads that run across the light
/// shine from end to end, threads that run toward it stay dull. That is what makes satin look like satin.
pub fn code() -> String { format!("const FALL = vec2f({:?}, {:?});{THREAD}", FALL[0], FALL[1]) }
const THREAD: &str = "
struct T {
  @builtin(position) pos: vec4f,
  @location(0) at: vec2f,                       // along it and across it
  @location(1) way: vec2f,                      // where it runs on the picture
  @location(2) @interpolate(flat) shape: vec4f, // its length, half its width, arch, twist
  @location(3) @interpolate(flat) ink: vec4f,
  @location(4) @interpolate(flat) make: u32,
};
const PIECES = 6u;
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) ends: vec4f, @location(1) shape: vec4f, @location(2) ink: vec4f, @location(3) make: u32) -> T {
  let a = ends.xy; let b = ends.zw; let d = b - a; let straight = max(length(d), 0.01); let side = vec2f(-d.y, d.x) / straight;
  let long = straight + 8.0 / 3.0 * shape.x * shape.x / straight; let half_ = 0.5 * shape.y;
  // Room for a soft edge and for its shadow
  let room = half_ + select(3.5, 6.0, make == 2u) * F.px.x + 1.0;
  let corner = array<vec2u, 6>(vec2u(0u, 0u), vec2u(1u, 0u), vec2u(1u, 1u), vec2u(0u, 0u), vec2u(1u, 1u), vec2u(0u, 1u))[i % 6u];
  let t = mix(-room / long, 1.0 + room / long, f32(i / 6u + corner.x) / f32(PIECES)); let s = clamp(t, 0.0, 1.0);
  let mid = a + d * s + side * (4.0 * s * (1.0 - s) * shape.x); let way = normalize(d + side * (4.0 * (1.0 - 2.0 * s) * shape.x));
  let across = (f32(corner.y) * 2.0 - 1.0) * room; let run = t * long;
  let p = mid + way * (run - s * long) + vec2f(-way.y, way.x) * across;
  return T(clipAt(p), vec2f(run, across), way, vec4f(long, half_, shape.zw), ink, make);
}
// How far outside of a thread's middle line a point is
fn off(at: vec2f, long: f32) -> f32 { return length(vec2f(at.x - clamp(at.x, 0.0, long), at.y)); }
const LAMP = vec3f(-0.450, -0.585, 0.675);
const HALF = vec3f(-0.246, -0.320, 0.915); // halfway between the lamp and the eye
@fragment fn fs(i: T) -> @location(0) vec4f {
  let k = F.px.x; let long = i.shape.x; let metal = i.make == 1u; let knot = i.make == 2u; let cord = i.make == 3u;
  let side = vec2f(-i.way.y, i.way.x); let run = i.at.x;
  // It gets thinner where it goes into the cloth
  let end = min(run, long - run); let into = select(smoothstep(-0.5 * i.shape.y, 4.0 * k, end), 1.0, cord || knot);
  let h = i.shape.y * mix(0.72, 1.0, into);
  let have = clamp(h - off(i.at, long) + 0.5, 0.0, 1.0);
  // Its shadow lies on whatever was sewn before
  let fall = FALL * k * select(1.0, 1.5, cord || knot);
  let under = off(i.at - vec2f(dot(fall, i.way), dot(fall, side)), long);
  let shade = smoothstep(h + 1.4 * k, h - 1.2 * k, under) * 0.42;
  if (have + shade <= 0.004) { discard; }
  var c: vec3f; let q = clamp(i.at.y / max(h, 0.5), -1.0, 1.0);
  if (knot) {
    // Two turns of thread, seen from above
    let p = i.at.x * i.way + i.at.y * side; let r = length(p) / max(h, 0.5); let turn = atan2(p.y, p.x) / 6.2832; let round = fract(r * 1.9 - turn + i.shape.w) * 2.0 - 1.0;
    let way = normalize(vec3f(-p.y, p.x, 0.001)); let n = normalize(vec3f(normalize(p + 0.001) * (0.55 * round + 0.75 * r), sqrt(max(1.0 - 0.8 * r * r, 0.1))));
    let shine = pow(max(1.0 - pow(dot(way, HALF), 2.0), 0.0), 16.0) * (1.0 - round * round);
    c = i.ink.rgb * (0.50 + 0.52 * max(dot(n, LAMP), 0.0)) * (1.0 - 0.34 * pow(abs(round), 3.0)) + shine * 0.16;
  } else {
    let z = sqrt(1.0 - 0.96 * q * q); let slope = select(i.shape.z * (1.0 - 2.0 * clamp(run / long, 0.0, 1.0)) * 1.6, 0.0, cord);
    let wave = select(7.0, 3.4, metal) * k; let twist = 6.2832 * (run / wave + i.shape.w + q * select(0.34, 0.55, metal || cord));
    // Each strand winds around the others, so the light breaks along it
    let way = normalize(vec3f(i.way + side * sin(twist) * select(0.10, 0.30, metal || cord), slope));
    let shine = pow(max(1.0 - pow(dot(way, HALF), 2.0), 0.0), select(24.0, 9.0, metal)) * z;
    let n = normalize(vec3f(side * q, z)); let ply = 0.5 + 0.5 * cos(twist);
    let round = 0.68 + 0.42 * max(dot(n, LAMP), 0.0) / 0.90;
    c = i.ink.rgb * round * (1.0 - select(0.13, 0.34, metal || cord) * (1.0 - ply) * (1.0 - ply)) * mix(1.0 - 0.6 * i.shape.z, 1.0, into);
    c += shine * mix(vec3f(0.95, 0.92, 0.86), i.ink.rgb, select(0.45, 0.25, metal)) * select(0.30, 0.62, metal);
  }
  return vec4f(c * have, have + (1.0 - have) * shade);
}";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_part_of_a_stitch_lies_on_the_stitch() {
        // Its bow stands on its own chord, so it is a tenth of a pixel off at most
        let s = Stitch { bow: 6.0, ..Stitch::new([10.0, 20.0], [50.0, 32.0], 4.0, [0.5; 3]) };
        let p = s.part(0.2, 0.7);
        for i in 0..=10 { let t = i as f64 / 10.0; assert!(far(p.at(t), s.at(0.2 + 0.5 * t)) < 0.1, "at {t}"); }
    }
}
