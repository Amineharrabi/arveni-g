//! What every shader of a hand-drawing look starts with.
use g_core::{Mat, FAR, MATS, NEAR};

/// The moment, facts about every pixel, and noise. [`crate::Facts::step`] puts this in front of a look's own code.
pub fn head() -> String {
    let mats: String = Mat::ALL.iter().map(|m| format!("const M_{} = {}u; ", format!("{m:?}").to_uppercase(), *m as u8)).collect();
    format!("const MATS = {MATS}u; {mats}\nconst LENS_NEAR = {NEAR:?}; const LENS_FAR = {FAR:?};\n{FRAME}{FACTS}{NOISE}")
}

pub const FRAME: &str = "
struct Frame {
  vp: mat4x4f, light: mat4x4f, // onto the picture, and onto the shadow map
  under: mat4x4f, // onto the map for shadows close under bodies, on pages and in plain places
  eye: vec4f,   // w: film time
  ahead: vec4f, // w: lens, 1 / tan(half of what it sees from top to bottom)
  right: vec4f, // w: width over height
  up: vec4f,    // w: number of the drawing
  key: vec4f,   // toward where form reads from. w: number of the shot
  sun: vec4f,   // toward where shadows come from. w: 1 at night
  size: vec4f,  // width and height of the picture, and one over each
  px: vec4f,    // pixels here for one at 1080 lines, pixels per meter one meter away, meters per pixel of the shadow map, its depth in meters
  page: vec4f,  // the color to draw over, where there is no landscape. w: 0 landscape, 1 plain place, 2 page
  real: vec4f,  // the color that will really be there. w: how light it is, 0 to 1
};
@group(0) @binding(0) var<uniform> F: Frame;
fn onPicture(p: vec3f) -> vec4f { return F.vp * vec4f(p, 1.0); }
// From pixels to where the card draws
fn clipAt(px: vec2f) -> vec4f { return vec4f(px.x * F.size.z * 2.0 - 1.0, 1.0 - px.y * F.size.w * 2.0, 0.0, 1.0); }
";

/// Positions are pixels of the picture, whatever the size of the canvas
pub const FACTS: &str = "
@group(0) @binding(1) var formMap: texture_2d<f32>;
@group(0) @binding(2) var placeMap: texture_2d<f32>;
@group(0) @binding(3) var whoMap: texture_2d<u32>;
@group(0) @binding(4) var depthMap: texture_depth_2d;
@group(0) @binding(5) var soft: sampler;
fn texel(p: vec2f) -> vec2i { return vec2i(clamp(p, vec2f(0.0), F.size.xy - 1.0)); }
fn formAt(p: vec2f) -> vec4f { return textureLoad(formMap, texel(p), 0); }   // normal, and its light n.key
fn placeAt(p: vec2f) -> vec4f { return textureLoad(placeMap, texel(p), 0); } // meters along a row and across the rows, direction of the row, 1 lit 0 in shadow
fn whoAt(p: vec2f) -> vec2u { return textureLoad(whoMap, texel(p), 0).xy; }
fn farAt(p: vec2f) -> f32 { return LENS_NEAR * LENS_FAR / (LENS_FAR - textureLoad(depthMap, texel(p), 0) * (LENS_FAR - LENS_NEAR)); } // meters away
const NOBODY = 0u; const GROUND = 1u; const LAND = 2u; const TREE = 3u; const LOOSE = 4u; const ACTOR = 5u; const PROP = 6u;
fn kindOf(who: vec2u) -> u32 { return who.x >> 28u; }
fn indexOf(who: vec2u) -> u32 { return (who.x >> 16u) & 4095u; }
fn patchOf(who: vec2u) -> u32 { return who.x & 65535u; }
fn matOf(who: vec2u) -> u32 { return who.y & 31u; }
fn tintOf(who: vec2u) -> u32 { return who.y >> 5u; }
";

pub const NOISE: &str = "
// Whole number arithmetic is the same on every card
fn cell3(p: vec3i) -> f32 {
  var v = bitcast<vec3u>(p) * 1664525u + 1013904223u; v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
  v ^= v >> vec3u(16u); v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
  return f32(v.x >> 8u) / 16777216.0;
}
fn cell(p: vec2i) -> f32 { return cell3(vec3i(p, 77)); }
// Smooth noise, 0 to 1, with one bump for each whole number
fn vnoise(p: vec2f) -> f32 {
  let c = floor(p); let i = vec2i(c); let f = p - c; let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(cell(i), cell(i + vec2i(1, 0)), u.x), mix(cell(i + vec2i(0, 1)), cell(i + vec2i(1, 1)), u.x), u.y);
}
fn vnoise3(p: vec3f) -> f32 {
  let c = floor(p); let i = vec3i(c); let f = p - c; let u = f * f * (3.0 - 2.0 * f);
  let a = mix(mix(cell3(i), cell3(i + vec3i(1, 0, 0)), u.x), mix(cell3(i + vec3i(0, 1, 0)), cell3(i + vec3i(1, 1, 0)), u.x), u.y);
  let b = mix(mix(cell3(i + vec3i(0, 0, 1)), cell3(i + vec3i(1, 0, 1)), u.x), mix(cell3(i + vec3i(0, 1, 1)), cell3(i + vec3i(1, 1, 1)), u.x), u.y);
  return mix(a, b, u.z);
}
fn fbm2(p: vec2f) -> f32 { return vnoise(p) * 0.55 + vnoise(p * 2.03 + 7.1) * 0.29 + vnoise(p * 4.1 + 3.7) * 0.16; }
// Fibers of paper, 0 to 1 and 0.5 on average: long thin bumps that lie in every direction. Give it pixels at 1080 lines, so that it belongs to the picture.
fn fibers(p: vec2f) -> f32 {
  var s = 0.0;
  for (var i = 0; i < 4; i++) {
    let a = f32(i) * 0.785 + 0.3; let q = mat2x2f(cos(a), -sin(a), sin(a), cos(a)) * (p + 6.0 * vnoise(p * 0.02 + f32(i) * 9.0));
    s += vnoise(q * vec2f(0.045, 0.6) + f32(i) * 31.0);
  }
  return clamp(0.5 + (s * 0.25 - 0.5) * 1.8, 0.0, 1.0);
}
";

/// What the fragment of a stroke knows, for looks that draw with a [`crate::Pen`]
pub const STROKE: &str = "
struct Stroke {
  @builtin(position) pos: vec4f,
  @location(0) at: vec3f,    // pixels of the picture, and meters away
  @location(1) off: vec2f,   // pixels to the right of its middle line, and half its width there
  @location(2) run: vec2f,   // pixels from its start and to its end. Below zero in the room beyond them
  @location(3) place: vec2f, // meters on the surface it was drawn on, or pixels of its own where it lies on nothing
  @location(4) load: f32,    // how much is on the brush
  @location(5) ink: vec4f,
  @location(6) @interpolate(flat) more: vec2f, // two numbers of the look's own, such as a seed and a kind
  @location(7) @interpolate(flat) who: u32,    // whose stroke this is, as in whoAt(p).x
};
@vertex fn strokeVs(@location(0) at: vec3f, @location(1) off: vec2f, @location(2) run: vec2f, @location(3) place: vec2f, @location(4) load: f32, @location(5) ink: vec4f, @location(6) more: vec2f, @location(7) who: u32) -> Stroke {
  return Stroke(clipAt(at.xy), at, off, run, place, load, ink, more, who);
}
// -1 at its left edge, 0 in the middle, 1 at its right edge
fn across(s: Stroke) -> f32 { return s.off.x / max(s.off.y, 0.5); }
// Pixels beyond its nearer end, 0 along the stroke itself
fn beyond(s: Stroke) -> f32 { return max(max(-s.run.x, -s.run.y), 0.0); }
// How much of this pixel it covers if its ends are round. A line thinner than a pixel gets paler, not thinner.
fn cover(s: Stroke) -> f32 { return clamp(max(s.off.y, 0.5) - length(vec2f(s.off.x, beyond(s))) + 0.5, 0.0, 1.0) * min(s.off.y * 2.0, 1.0); }
fn hairsAt(q: f32, run: vec2f, seed: f32) -> f32 { return 0.65 * vnoise3(vec3f(q, run) + seed * 13.0) + 0.35 * vnoise3(vec3f(q * 1.6 + 5.0, run * 1.7) + seed * 7.0) - 0.5; }
// No hair is thinner than a pixel and a half, or it would break into dots
fn hairsOf(s: Stroke, hairs: f32) -> f32 { return max(min(hairs, s.off.y * 1.3), 1.0); }
// Hairs of a brush, 0 to 1: `hairs` of them side by side, each mark 18 times as long as it is wide. They are tied to the surface, so they don't slide
// when the line starts somewhere else. Coming closer, marks of half the length take over slowly.
fn bristles(s: Stroke, hairs: f32) -> f32 {
  let n = hairsOf(s, hairs); let long = 36.0 * max(s.off.y, 1.5) / n; let unit = select(F.px.y / max(s.at.z, 0.01), 1.0, s.at.z <= 0.0); let step = log2(max(unit / long, 1e-4)); let t = smoothstep(0.0, 1.0, fract(step));
  let q = across(s) * n * 0.5; let run = s.place * exp2(floor(step));
  return clamp(0.5 + ((1.0 - t) * hairsAt(q, run, s.more.x) + t * hairsAt(q, run * 2.0, s.more.x)) / sqrt(t * t + (1.0 - t) * (1.0 - t)), 0.0, 1.0);
}
// The same coverage from a brush that runs dry: where the load is low, only some hairs touch
fn dry(s: Stroke, hairs: f32) -> f32 {
  let wet = s.load - 0.35 * beyond(s) / max(s.off.y, 0.5) - 0.12 * across(s) * across(s);
  let rim = 0.12 + 0.12 * hairsOf(s, hairs) / max(s.off.y, 1.0);
  return cover(s) * smoothstep(-rim, rim, wet - bristles(s, hairs));
}
// 1 where the thing it was drawn on is the nearest thing in the picture
fn mine(s: Stroke) -> f32 { return f32(whoAt(s.at.xy).x == s.who); }
// 1 unless something stands in front of the stroke, by more than `slack` meters
fn clearView(s: Stroke, slack: f32) -> f32 { return f32(farAt(s.at.xy) > s.at.z - slack); }
";
