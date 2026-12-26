//! What lies under the thread: the linen itself, a dark ground of stitches under every body, patches of finer cloth, and sheets of thin fabric for fog.
use bytemuck::{Pod, Zeroable};
use g_core::*;
use g_draw::View;
use wgpu::*;

/// Two sets of threads that go over and under each other. It belongs to the picture and stays where it is, because it is what everything is sewn on.
const WEAVE: &str = "
// -1 to 1 or so: how much light a thread of the weave gets. `gap` is the width of one thread in pixels at 1080 lines.
fn weave(p: vec2f, gap: f32) -> f32 {
  // Threads wander a little, and none is as thick as the next
  let q = p / gap + 0.32 * vec2f(vnoise(vec2f(floor(p.x / gap) * 5.3, p.y * 0.03)), vnoise(vec2f(p.x * 0.03, floor(p.y / gap) * 5.3 + 40.0))) - 0.16;
  let c = floor(q); let f = fract(q) - 0.5; let s = select(-1.0, 1.0, (i32(c.x) + i32(c.y)) % 2 == 0);
  let slub = 0.20 * vnoise(vec2f(c.x * 7.7, p.y * 0.022)); let slab = 0.20 * vnoise(vec2f(p.x * 0.022, c.y * 7.7 + 90.0));
  // How high both of them stand here. The higher one can be seen, so where one passes over the other it looks long and pointed.
  let warp = cos(3.1416 * f.x) * (0.80 + slub) + 0.34 * s * cos(3.1416 * f.y); let weft = cos(3.1416 * f.y) * (0.80 + slab) - 0.34 * s * cos(3.1416 * f.x);
  let up = warp > weft; let high = max(warp, weft); let side = select(f.y, f.x, up);
  return 1.7 * (high - 0.86) - 1.3 * side * select(1.3, 1.0, up) + 2.2 * (select(slab, slub, up) - 0.10) + select(-0.10, 0.10, up);
}";
pub fn linen(cloth: V3) -> String {
    format!("{WEAVE}
@fragment fn fs(i: Full) -> @location(0) vec4f {{
  if (F.page.w > 1.5) {{ return vec4f(F.page.rgb, 1.0); }}
  let p = i.pos.xy / F.px.x;
  // A small picture has no room for it, and half a weave is a pattern of its own
  let w = 0.07 * smoothstep(0.3, 0.75, F.px.x);
  let soft = 0.018 * (fbm2(p * 0.004) - 0.5);
  return vec4f(vec3f({:?}, {:?}, {:?}) * (1.0 + w * weave(p, 6.0) + soft), 1.0);
}}", cloth[0], cloth[1], cloth[2])
}

/// From one distance to another, so that sheets of fog can lie between
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Reach { pub from: f32, pub to: f32 }
pub const REACH: VertexBufferLayout<'static> = VertexBufferLayout { array_stride: 8, step_mode: VertexStepMode::Instance, attributes: &vertex_attr_array![0 => Float32x2] };
/// Gaps between threads show what is below them. That is a layer of the dark thread, never the cloth.
/// A sheet of cloth is no thread at all: it is cut from finer fabric and sewn on.
pub fn ground() -> String {
    format!("{WEAVE}
@group(1) @binding(0) var dyes: texture_2d<f32>;
struct R {{ @builtin(position) pos: vec4f, @location(0) @interpolate(flat) reach: vec2f }};
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) reach: vec2f) -> R {{ return R(vec4f(vec2f(f32(i & 1u), f32(i >> 1u)) * 4.0 - 1.0, 0.0, 1.0), reach); }}
fn same(a: vec2u, p: vec2f) -> f32 {{ return f32(whoAt(p).x >> 16u == a.x >> 16u); }}
@fragment fn fs(i: R) -> @location(0) vec4f {{
  let p = i.pos.xy; let who = whoAt(p); let kind = kindOf(who);
  if (kind < TREE || kind == LOOSE) {{ discard; }}
  let z = farAt(p); if (z < i.reach.x || z >= i.reach.y) {{ discard; }}
  let mat = matOf(who); let at = vec2i(i32(mat), i32(tintOf(who)) * 2);
  let r = 1.7 * F.px.x; let all = 0.25 * (same(who, p + vec2f(r, 0.0)) + same(who, p - vec2f(r, 0.0)) + same(who, p + vec2f(0.0, r)) + same(who, p - vec2f(0.0, r)));
  var c = textureLoad(dyes, at, 0).rgb * 0.86; var a = smoothstep(0.35, 0.95, all);
  if (mat == M_CLOTH) {{ c = textureLoad(dyes, at + vec2i(0, 1), 0).rgb * (0.90 + 0.13 * formAt(p).w + 0.075 * weave(p / F.px.x, 3.6)) * select(0.86, 1.0, placeAt(p).w > 0.5); }}
  if (mat == M_GLASS) {{ c = textureLoad(dyes, at + vec2i(0, 1), 0).rgb * (0.95 + 0.06 * weave(p / F.px.x, 3.0)); a *= 0.45; }}
  return vec4f(c, 1.0) * a;
}}")
}

/// A sheet of organza that hangs from above the picture down to the ground at some distance. Whatever is further away is seen through it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Hang { at: [f32; 2], /** pixels above its hem */ up: f32, far: f32 }
pub const HANG: VertexBufferLayout<'static> = VertexBufferLayout { array_stride: 16, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![0 => Float32x4] };
pub fn organza(cloth: V3) -> String {
    format!("{WEAVE}
struct S {{ @builtin(position) pos: vec4f, @location(0) up: f32, @location(1) @interpolate(flat) far: f32 }};
@vertex fn vs(@location(0) a: vec4f) -> S {{ return S(clipAt(a.xy), a.z, a.w); }}
@fragment fn fs(i: S) -> @location(0) vec4f {{
  let p = i.pos.xy; if (kindOf(whoAt(p)) != NOBODY && farAt(p) < i.far) {{ discard; }}
  let up = i.up / F.px.x; let hem = smoothstep(12.0, 10.5, up);
  let a = mix(0.46, 0.68, hem) * smoothstep(0.0, 1.2, up) * (1.0 + 0.10 * weave(p / F.px.x + 1.7, 3.4));
  let c = mix(vec3f({:?}, {:?}, {:?}), vec3f(1.0), 0.30) * (1.0 + 0.03 * weave(p / F.px.x, 3.4)) * (1.0 - 0.10 * smoothstep(2.2, 0.6, abs(up - 11.5)));
  return vec4f(min(c, vec3f(1.0)), 1.0) * a;
}}", cloth[0], cloth[1], cloth[2])
}
/// The hem of a sheet, and the sheet as triangles
pub fn sheet(stage: &dyn Stage, v: &View, far: f64) -> (Vec<[f64; 2]>, Vec<Hang>) {
    let step = 0.02;
    let hem: Vec<[f64; 2]> = (((v.yaw - v.half) / step).floor() as i64..=((v.yaw + v.half) / step).ceil() as i64).map(|i| {
        let az = i as f64 * step;
        let (x, z) = (v.cam.eye[0] + az.sin() * far, v.cam.eye[2] - az.cos() * far);
        // It hangs in folds, and just clear of the ground
        v.at([x, stage.height(x, z).max(stage.level()) + 0.012 * far * (0.5 + 0.5 * noise(az * 9.0, far, 1.0)), z])
    }).filter(|p| p[0].is_finite() && p[1].is_finite()).collect();
    let point = |p: [f64; 2], top: bool| Hang { at: [p[0] as f32, if top { -20.0 } else { p[1] as f32 }], up: if top { (p[1] + 20.0) as f32 } else { 0.0 }, far: far as f32 };
    let tris = hem.windows(2).flat_map(|w| [point(w[0], true), point(w[1], true), point(w[1], false), point(w[0], true), point(w[1], false), point(w[0], false)]).collect();
    (hem, tris)
}
/// How far away sheets hang: where a little and where most of a thing should be hidden. The far one first.
pub fn sheets(amount: f64, clear: f64) -> Vec<f64> {
    [0.68, 0.34].iter().filter_map(|much| (0..240).map(|i| clear + 1.0 + 0.5 * i as f64 * (1.0 + i as f64 * 0.01)).find(|d| fog(amount, clear, *d) > *much)).collect()
}
