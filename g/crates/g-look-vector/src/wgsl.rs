//! What the card does: flat tones with hard edges, soft by exactly one pixel.
use crate::GRID;

/// The ground as everything that stands on it knows it. `F` holds how far it turns to the light, on a grid.
pub fn ground() -> String {
    let [nx, nz, x, wide, z, deep] = GRID;
    format!("const GRID = vec2i({nx}, {nz});
fn cell(p: vec2f) -> vec2f {{ return vec2f((p.x - ({x:?})) * {:?}, ({z:?} - p.y) * {:?}); }}", (nx - 1.0) / wide, (nz - 1.0) / deep) + GROUND
}
const GROUND: &str = "
@group(0) @binding(3) var<storage, read> F: array<f32>;
// A smooth surface through the grid, so that the bands of light are clean curves however close we are. x: how lit, y: how fast that changes, per meter
fn slope(p: vec2f) -> vec2f {
  let q = cell(p); let i = floor(q); let t = q - i; let s = 1.0 - t; var v = vec3f(0.0);
  let wx = vec4f(s.x * s.x * s.x, ((3.0 * t.x - 6.0) * t.x) * t.x + 4.0, ((3.0 - 3.0 * t.x) * t.x + 3.0) * t.x + 1.0, t.x * t.x * t.x) / 6.0;
  let wy = vec4f(s.y * s.y * s.y, ((3.0 * t.y - 6.0) * t.y) * t.y + 4.0, ((3.0 - 3.0 * t.y) * t.y + 3.0) * t.y + 1.0, t.y * t.y * t.y) / 6.0;
  let dx = vec4f(-s.x * s.x, (3.0 * t.x - 4.0) * t.x, (2.0 - 3.0 * t.x) * t.x + 1.0, t.x * t.x) * 0.5;
  let dy = vec4f(-s.y * s.y, (3.0 * t.y - 4.0) * t.y, (2.0 - 3.0 * t.y) * t.y + 1.0, t.y * t.y) * 0.5;
  for (var b = 0; b < 4; b++) { for (var a = 0; a < 4; a++) {
    let k = clamp(vec2i(i) + vec2i(a, b) - 1, vec2i(0), GRID - 1); v += F[k.y * GRID.x + k.x] * vec3f(wx[a] * wy[b], dx[a] * wy[b], wx[a] * dy[b]);
  } }
  return vec2f(v.x, length(v.yz * (cell(vec2f(1.0, -1.0)) - cell(vec2f(0.0)))));
}
fn far(p: vec3f) -> f32 { return smoothstep(4.0, 24.0, distance(S.eye.xyz, p)); }
// The color of the ground in the light and in shadow. a, b and c say which bands we are above.
struct Two { light: vec3f, dark: vec3f };
fn tones(a: f32, b: f32, c: f32, far: f32) -> Two {
  let light = mix(S.ground[0].rgb, S.ground[1].rgb, far); let dark = mix(S.shade[0].rgb, S.shade[1].rgb, far);
  return Two(mix(mix(S.ground[2].rgb, light, a), mix(S.ground[3].rgb, S.ground[4].rgb, c), b), mix(dark, mix(S.shade[2].rgb, S.shade[3].rgb, c), b));
}
const BANDS = vec3f(0.43, 0.545, 0.645);
// Where grass grows on a plain, 0 to 0.5: everything above this is one flat patch
const GROWN = 0.12;
// Any ground but a hill. `slope_` is what the grid knows, and `up` how level the ground is.
fn even(p: vec2f, slope_: vec2f, up: f32, w: f32, wUp: f32) -> Two {
  if (S.land.x > 1.5) {
    // A dune is a long light slope, lighter toward its edge, and a short steep side, dark whatever the hour
    let lit = mix(S.ground[0].rgb, S.ground[3].rgb, over(0.0145, 1.0 - up, wUp)); let steep = over(0.045, 1.0 - up, wUp);
    let dark = mix(S.shade[1].rgb, S.shade[0].rgb, over(0.115, 1.0 - up, wUp));
    return Two(mix(lit, dark, steep), mix(S.shade[0].rgb, dark, steep));
  }
  let z = band(p); var c = plains(z, w); var d = mix(S.shade[0].rgb, S.shade[1].rgb, over(7.2, -z, w) - over(27.5, -z, w));
  if (S.land.y < 0.5) { let on = over(GROWN, slope_.x, slope_.y); c = mix(c, S.ground[3].rgb, 0.42 * on); d = mix(d, S.shade[3].rgb, 0.5 * on); }
  return Two(c, d);
}
";
/// Level ground in a few wide bands of one color each. They wander a little, as fields do. The same ones as `Stage::dark` in g-core.
pub const PLAIN: &str = "
fn band(p: vec2f) -> f32 { return p.y + 1.9 * sin(p.x * 0.11 + 1.0) + 0.8 * sin(p.x * 0.29 + 4.0); }
fn plains(z: f32, w: f32) -> vec3f {
  let c = mix(mix(S.plain[0].rgb, S.plain[1].rgb, over(7.2, -z, w)), S.plain[2].rgb, over(27.5, -z, w));
  return mix(mix(c, S.plain[3].rgb, over(64.0, -z, w)), S.plain[4].rgb, over(160.0, -z, w));
}
";

pub const COMMON: &str = "
struct U {
  vp: mat4x4f, light: mat4x4f, eye: vec4f, sun: vec4f, key: vec4f, right: vec4f, up: vec4f, fwd: vec4f, res: vec4f,
  // disc: 0 sun, 1 crescent, 2 full moon; sea or not; how many crowns; 1 where the land is level up to the horizon
  what: vec4f, rings: vec4f,
  sky: array<vec4f, 6>, sea: array<vec4f, 7>, halo: vec4f, inner: vec4f, disc: vec4f, crater: vec4f,
  ground: array<vec4f, 6>, shade: array<vec4f, 4>, grass: array<vec4f, 5>, petals: array<vec4f, 4>, heart: array<vec4f, 2>, ink: vec4f, near: array<vec4f, 4>,
  // crowns: middle and half width, half height
  crowns: array<vec4f, 8>,
  // The color of a flat page, and 1 if there is one
  page: vec4f,
  // 0 hill, 1 flat, 2 dunes, 3 nothing; 0 grass, 1 sand, 2 snow; 1 if the light is behind; 1 if the sky is flat too
  land: vec4f,
  // How much fog, how far the air is clear, how high the lens is over the plain that reaches the horizon, how high the sun
  air: vec4f,
  // Ripples: waves per meter in x and z, 1 if there are any
  waves: vec4f, mist: vec4f, plain: array<vec4f, 5>,
};
@group(0) @binding(0) var<uniform> S: U;
fn step_(edge: f32, v: f32) -> f32 { return over(edge, v, fwidth(v) * 0.7); }
// The same where nobody can ask how fast `v` changes
fn over(edge: f32, v: f32, w0: f32) -> f32 { let w = max(w0, 1e-5); return smoothstep(edge - w, edge + w, v); }
// Fog in flat steps: 0, 25, 50 and 80 %
fn shelves(f: f32, w: f32) -> f32 { return 0.25 * over(0.13, f, w) + 0.25 * over(0.375, f, w) + 0.3 * over(0.64, f, w); }
fn fogAt(dist: f32) -> f32 { return fog(S.air.x, S.air.y, dist); }
";
pub const SHADOW: &str = "
@group(0) @binding(1) var shadowMap: texture_depth_2d;
@group(0) @binding(2) var shadowSampler: sampler_comparison;
// 1 in the light. `n` taps to each side, `gap` map pixels apart.
fn lit(p: vec3f, n: i32, gap: f32) -> f32 {
  let q = S.light * vec4f(p, 1.0); let uv = q.xy * vec2f(0.5, -0.5) + 0.5; var s = 0.0; var all = 0.0;
  if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) { return 1.0; }
  let fall = 1.45 / f32(n * n);
  for (var y = -n; y <= n; y++) { for (var x = -n; x <= n; x++) {
    let k = exp(-f32(x * x + y * y) * fall); all += k;
    s += k * textureSampleCompareLevel(shadowMap, shadowSampler, uv + vec2f(f32(x), f32(y)) * gap / 4096.0, q.z - 0.0003);
  } }
  return s / all;
}
// For the ground: every map pixel around the point counts, so a hard edge drawn from this has no teeth.
// Most of the picture is far from any edge, and nine looks are enough to know.
fn drawn(p: vec3f) -> f32 {
  let rough = lit(p, 1, 6.0); if (rough < 0.001 || rough > 0.999) { return rough; }
  return lit(p, 6, 1.0);
}";

pub const BACK: &str = "
// Light as flat discs around the sun, one in the next, as far as the picture goes. A sun that stands high is outside of it: then they rise from the horizon.
fn discs(ang: f32, deg: f32, az: f32) -> vec3f {
  let low = smoothstep(0.42, 0.25, S.air.w); let side = az - atan2(S.sun.x, -S.sun.z); let away = degrees(atan2(sin(side), cos(side)));
  let m = mix(length(vec2f(deg * 1.15, away * 0.16)), ang, low); let at = mix(vec4f(4.5, 9.5, 16.5, 25.0), vec4f(10.5, 17.0, 25.0, 34.0), low);
  var c = S.sky[0].rgb;
  for (var k = 0; k < 4; k++) { c = mix(c, S.sky[k + 1].rgb, step_(at[k] + 0.25 * sin(S.eye.w * 0.7 - f32(k)), m)); }
  return mix(c, S.sky[5].rgb, step_(mix(37.0, 45.0, low), m));
}
// Dunes behind dunes on the horizon, each a light slope and a dark one with an edge between them. Returns how much of them is here, and how much is dark.
fn distant(az: f32, deg: f32, k: f32) -> vec2f {
  let q = az * (3.1 + 1.3 * k) + k * 2.7 + 0.4 * sin(az * 2.3 + k); let f = fract(q); let i = floor(q); let tall = (1.5 - 0.45 * k) * (0.7 + 0.3 * sin(i * 2.4 + k * 5.0));
  let ridge = select(pow((1.0 - f) / 0.3, 1.3), pow(f / 0.7, 1.7), f < 0.7) * tall + 0.35 - 0.5 * k; let down = (ridge - deg) / tall;
  let edge = 0.7 - 0.22 * down + 0.05 * sin(down * 5.0); return vec2f(step_(0.0, ridge - deg), step_(edge, f) * (1.0 - step_(1.0 - 0.5 * down * down, f)));
}
fn sky(deg: f32) -> vec3f {
  var c = mix(S.sky[0].rgb, S.sky[1].rgb, smoothstep(0.0, 5.0, deg));
  c = mix(c, S.sky[2].rgb, smoothstep(4.0, 11.5, deg));
  c = mix(c, S.sky[3].rgb, smoothstep(10.0, 18.5, deg));
  c = mix(c, S.sky[4].rgb, smoothstep(17.0, 28.0, deg));
  return mix(c, S.sky[5].rgb, smoothstep(27.0, 46.0, deg));
}
@fragment fn fs(i: Full) -> @location(0) vec4f {
  if (S.page.w > 0.5) { return vec4f(S.page.rgb, 1.0); }
  let xy = vec2f(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0);
  let d = normalize(S.fwd.xyz + S.right.xyz * xy.x * S.right.w + S.up.xyz * xy.y * S.up.w);
  let deg = degrees(asin(clamp(d.y, -1.0, 1.0))); let az = atan2(d.x, -d.z); 
  // Sun, moon and their rings are true circles anywhere in the picture. Perspective would stretch them near its edges.
  let ahead = dot(S.sun.xyz, S.fwd.xyz); let off = (vec2f(xy.x * S.right.w, xy.y * S.up.w) - vec2f(dot(S.sun.xyz, S.right.xyz), dot(S.sun.xyz, S.up.xyz)) / max(ahead, 0.01)) * max(ahead, 0.01);
  let ang = select(180.0, degrees(atan(length(off))), ahead > 0.01);
  let bold = S.land.w > 0.5; var c = sky(max(deg, 0.0)); if (bold) { c = discs(ang, max(deg, 0.0), az); }
  // What lies in front of it hides its lower part in flat steps, and never quite the sun
  let hid = fogAt(12.0 / max(d.y, 0.001)); let veil = shelves(hid, fwidth(hid) * 0.7); c = mix(c, S.mist.rgb, veil);
  let breathe = sin(S.eye.w * 0.9) * 0.18; let r = S.rings.w;
  if (!bold || S.air.x > 0.0) {
    c = mix(c, S.halo.rgb, S.rings.x * (1.0 - step_(r * 4.07 + breathe * 2.0, ang)));
    c = mix(c, S.halo.rgb, S.rings.y * (1.0 - step_(r * 2.67 + breathe * 1.4, ang)));
  }
  c = mix(c, S.inner.rgb, S.rings.z * (1.0 - step_(r * 1.65 + breathe, ang)));
  // The disc, and on a moon its flat seas
  let q = off / tan(radians(r));
  var face = S.disc.rgb;
  if (S.what.x > 1.5) {
    // Drops that run together, the way the real ones do
    let spots = array<vec3f, 9>(vec3f(-0.42, 0.42, 0.25), vec3f(-0.12, 0.5, 0.17), vec3f(0.12, 0.36, 0.13), vec3f(-0.5, 0.02, 0.16), vec3f(0.42, 0.3, 0.16), vec3f(0.52, 0.02, 0.18), vec3f(0.3, -0.12, 0.09), vec3f(-0.1, -0.5, 0.17), vec3f(0.16, -0.58, 0.11));
    var m = 0.0; for (var k = 0; k < 9; k++) { let o = (q - spots[k].xy) * vec2f(0.86, 1.0) / spots[k].z; m += exp(-1.2 * dot(o, o)); }
    face = mix(face, S.crater.rgb, step_(0.42, m));
  }
  var on = 1.0 - step_(1.0, length(q)); if (S.what.x > 0.5 && S.what.x < 1.5) { on *= step_(0.94, length(q - vec2f(0.5, 0.24))); }
  c = mix(c, face, on * step(0.01, ahead) * (1.0 - 0.6 * veil));
  // Everything below the horizon, first the plain that meets it
  let away = S.air.z / max(-d.y, 1e-4); let p = S.eye.xz + d.xz * away; let z = band(p); let wz = min(fwidth(z), 400.0) * 0.7;
  let dim = fogAt(away); let dimmed = shelves(dim, fwidth(dim) * 0.7);
  let down = -deg; let e = array<f32, 6>(0.55, 1.5, 3.0, 5.2, 8.6, 13.5); var s = S.sea[0].rgb;
  if (S.what.y > 0.5) {
    // The sea is flat shelves with a slow swell along each edge
    for (var k = 0; k < 6; k++) { let f = f32(k); let sw = e[k] * 0.055 * (sin(az * (52.0 - f * 6.0) + S.eye.w * (0.7 + 0.1 * f) + f * 2.0) + 0.5 * sin(az * 23.0 - S.eye.w * 0.5 + f)); s = mix(s, S.sea[k + 1].rgb, step_(e[k] + sw, down)); }
  }
  if (S.land.x > 0.5) {
    var g = plains(z, wz);
    if (S.land.x > 1.5) {
      g = S.plain[2].rgb;
      for (var k = 0; k < 2; k++) { let f = f32(k); let o = distant(az, deg, f); c = mix(c, mix(mix(S.plain[4].rgb, S.plain[2].rgb, 0.5 * f), mix(S.mist.rgb, S.plain[3].rgb, 0.55 + 0.25 * f), o.y), o.x * (1.0 - veil)); }
    }
    if (S.what.y > 0.5) {
      // Water, and where it meets the plain a pale line that comes and goes
      let coast = p.y - (-40.0 + 3.0 * sin(p.x * 0.045) + 1.2 * sin(p.x * 0.13 + 2.0)); let foam = 1.1 + 0.6 * sin(S.eye.w * 0.8 + p.x * 0.2);
      g = mix(mix(s, S.halo.rgb, 0.8 * over(-foam, coast, wz)), g, over(0.0, coast, wz));
    }
    return vec4f(mix(c, mix(g, S.mist.rgb, dimmed), step_(0.0, down)), 1.0); // a plain ends in a ruled line
  }
  if (S.what.y > 0.5) { return vec4f(mix(c, mix(s, S.mist.rgb, dimmed), step_(0.0, down)), 1.0); }
  // Without a sea there is land: hills behind hills, nearer ones rounder and darker
  let roll = 0.75 * sin(az * 7.0 + 1.0) + 0.5 * sin(az * 13.0 + 2.6) + 0.22 * sin(az * 29.0);
  for (var k = 0; k < 6; k++) { let f = f32(k);
    let top = e[k] - 0.9 + (0.35 + 0.22 * f) * (sin(az * (9.0 + 1.7 * f) + f * 2.4) + 0.45 * sin(az * (21.0 - 1.3 * f) + f * 4.1));
    s = mix(s, S.sea[k + 1].rgb, step_(top, down)); }
  return vec4f(mix(c, mix(s, S.mist.rgb, dimmed), step_(-0.9 - 0.8 * roll, down)), 1.0);
}";

/// Whatever stands on the ground, seen from the light. What is nearest to the ground wins.
pub const RISE: &str = "@vertex fn vs(@location(0) p: vec3f) -> @builtin(position) vec4f { return S.light * vec4f(p, 1.0); }";

pub const FLAT: &str = "
struct V { @builtin(position) pos: vec4f, @location(0) c: vec4f };
@vertex fn vs(@location(0) p: vec3f, @location(1) c: vec4f) -> V { return V(S.vp * vec4f(p, 1.0), c); }
@fragment fn fs(i: V) -> @location(0) vec4f { return i.c; }";

pub const HILL: &str = "
struct V { @builtin(position) pos: vec4f, @location(0) w: vec3f, @location(1) n: vec3f };
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec3f) -> V { return V(S.vp * vec4f(p, 1.0), p, n); }
@group(0) @binding(4) var underMap: texture_depth_2d;
// How close things are above the ground here, 0 to 1. Nothing further up than .6 m counts, and nothing that is buried deeper than a foot sinks in. The samples stay on a grid and only their weights move with us.
fn touching(p: vec3f) -> f32 {
  let q = S.light * vec4f(p, 1.0); if (max(abs(q.x), abs(q.y)) >= 1.0) { return 0.0; }
  let gap = max(round(0.02 * S.res.w), 1.0); let at = (q.xy * vec2f(0.5, -0.5) + 0.5) * 4096.0 / gap; let k = floor(at); var s = 0.0;
  for (var y = -3; y <= 4; y++) { for (var x = -3; x <= 4; x++) {
    let o = k + vec2f(f32(x), f32(y)); let z = textureLoad(underMap, vec2i(o * gap), 0); let w = max(4.0 - abs(o.x - at.x), 0.0) * max(4.0 - abs(o.y - at.y), 0.0);
    if (z > 0.0 && z < q.z + 0.0006) { s += w * clamp(1.0 - (q.z - z) * 200.0 / 0.6, 0.0, 1.0); }
  } }
  return s / 256.0;
}
fn dice(p: vec2i) -> f32 { var h = u32(p.x) * 374761393u ^ u32(p.y) * 668265263u; h = (h ^ (h >> 13u)) * 1274126177u; return f32((h ^ (h >> 16u)) & 65535u) / 65535.0; }
// Smooth noise from 0 to 1
fn soft(p: vec2f) -> f32 {
  let i = vec2i(floor(p)); let t = fract(p); let u = t * t * (3.0 - 2.0 * t);
  return mix(mix(dice(i), dice(i + vec2i(1, 0)), u.x), mix(dice(i + vec2i(0, 1)), dice(i + vec2i(1, 1)), u.x), u.y);
}
// A few long strokes along the ripples of sand and snow, one for several waves. They swell and run out.
fn strokes(p: vec2f) -> vec2f {
  if (S.waves.z < 0.5) { return vec2f(0.0); }
  let k = (dot(S.waves.xy, p) + 0.9 * sin(0.55 * p.x + 1.3 * p.y) + 0.5 * sin(1.9 * p.x - 0.7 * p.y + 2.0)) / 5.0;
  let i = floor(k + 0.5); let w = max(fwidth(k), 1e-4);
  // Along a stroke only what is across the waves stays the same, so this runs along it
  let swell = soft(vec2f(dot(p, normalize(vec2f(-S.waves.y, S.waves.x))) * 0.34 + i * 7.31, i * 3.7)); let wide = 0.045 * smoothstep(0.6, 0.9, swell);
  let off = k - i; let there = step(1e-4, wide) * (1.0 - smoothstep(0.08, 0.24, w));
  return vec2f(1.0 - smoothstep(wide - 0.7 * w, wide + 0.7 * w, abs(off)), 1.0 - smoothstep(wide * 0.6 - 0.7 * w, wide * 0.6 + 0.7 * w, abs(off - wide * 1.6))) * there;
}
// Light that falls through the leaves: gaps in the crown, thrown along the sun as long pointed flecks. More of them toward its edge.
fn flecks(p: vec3f) -> f32 {
  let r = normalize(cross(S.sun.xyz, vec3f(0.0, 1.0, 0.0))); let u = cross(r, S.sun.xyz); var on = 0.0;
  for (var k = 0; k < i32(S.what.z); k++) {
    let crown = S.crowns[k * 2]; let tall = S.crowns[k * 2 + 1].x; let way = crown.xyz - p; if (dot(way, S.sun.xyz) < 0.0) { continue; }
    let q = vec2f(dot(p - crown.xyz, r), dot(p - crown.xyz, u)); let out = length(q / vec2f(crown.w, tall)); if (out > 1.0) { continue; }
    let size = 0.11 * crown.w + 0.12; let g = q / size + vec2f(0.0, f32(k) * 9.3); let at = vec2i(floor(g));
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
      let c = at + vec2i(x, y); let luck = dice(c * 3 + 11); if (luck > 0.62 * smoothstep(0.1, 0.85, out)) { continue; }
      // Leaves move in front of them, so they open and close
      let beat = sin(S.eye.w * (0.7 + 0.9 * dice(c * 5 + 2)) + 40.0 * luck); let big = 0.75 + 0.5 * dice(c * 7 + 5) + 0.16 * beat;
      let d = g - vec2f(c) - vec2f(0.25 + 0.5 * dice(c * 9 + 1), 0.25 + 0.5 * dice(c * 13 + 3)) - vec2f(0.05 * beat, 0.0);
      let lean = d.x - 0.35 * (dice(c * 17 + 9) - 0.5) * d.y; let reach = 0.42 * big; let e = abs(d.y) / reach;
      let edge = 0.17 * big * (1.0 - e * e) - abs(lean); let w = max(fwidth(d.x) + fwidth(d.y) * 0.3, 1e-4); on = max(on, smoothstep(-0.7 * w, 0.7 * w, edge) * step(e, 1.0));
    } }
  }
  return on;
}
@fragment fn fs(i: V) -> @location(0) vec4f {
  let n = normalize(i.n); let v = normalize(S.eye.xyz - i.w);
  // Where there is nothing, only what touches the ground leaves a mark on it: a flat dark one, and a paler one around it
  if (S.land.x > 2.5) { let k = touching(i.w); return vec4f(S.page.rgb * mix(vec3f(1.0), vec3f(0.6, 0.55, 0.68), 0.35 * step_(0.12, k) + 0.65 * step_(0.45, k)), 1.0); }
  // A page has no slopes, it only shows the shadow of what stands on it
  if (S.page.w > 0.5) { return vec4f(S.page.rgb * mix(vec3f(0.86, 0.85, 0.88), vec3f(1.0), step_(0.5, drawn(i.w + vec3f(0.0, 0.004, 0.0)))), 1.0); }
  // The same slopes catch the light at every time of day: they are drawn, not measured
  let f = slope(i.w.xz); let on = vec3f(step_(BANDS.x, f.x), step_(BANDS.y, f.x), step_(BANDS.z, f.x)); let deep = far(i.w);
  var c = tones(on.x, on.y, on.z, deep); let hill = S.land.x < 0.5; let up = n.y; let wide = vec3f(fwidth(band(i.w.xz)), fwidth(f.x), fwidth(up)) * 0.7;
  if (!hill) { c = even(i.w.xz, vec2f(f.x, wide.y), up, wide.x, wide.z); }
  let draw = strokes(i.w.xz) * select(1.0, 1.0 - step_(0.035, 1.0 - up), S.land.x > 1.5);
  c.light = mix(mix(c.light, S.ground[3].rgb, 0.8 * draw.y), S.ground[2].rgb, 0.75 * draw.x); c.dark = mix(c.dark, S.shade[2].rgb, draw.x);
  // Every band of light throws an echo: strokes that follow its edge, swell and run out
  for (var k = 0; k < 3; k++) {
    if (!hill) { break; }
    let away = (BANDS[k] - f.x) / max(f.y, 0.01); let up = away < 0.0; let w = max(fwidth(away), 1e-4); var line = 0.0;
    // Lighter ones outside the band, darker ones inside
    let over = tones(f32(!up || k > 0), f32((!up && k > 0) || k > 1), f32(!up && k > 1), deep);
    for (var j = 0; j < 3; j++) {
      let swell = soft(i.w.xz * vec2f(0.42, 0.6) + vec2f(f32(k) * 7.3 + f32(j) * 3.1 + f32(up) * 4.4, f32(j) * 5.7)); let wide = (0.054 - 0.013 * f32(j)) * smoothstep(0.42, 0.75, swell);
      let off = abs(abs(away) - 0.26 - 0.3 * f32(j)); line = max(line, (1.0 - smoothstep(wide - 0.7 * w, wide + 0.7 * w, off)) * step(1e-4, wide) * (1.0 - smoothstep(0.0, 0.5, w)));
    }
    line *= select(0.5, 0.4, up); c.light = mix(c.light, over.light, line); c.dark = mix(c.dark, over.dark, line);
  }
  let light = mix(c.light, S.ground[5].rgb, (1.0 - step_(0.05, dot(n, v))) * f32(hill));
  let sun = step_(0.5, drawn(i.w + n * 0.03)); let fleck = flecks(i.w);
  let dim = fogAt(distance(S.eye.xyz, i.w)) * (1.0 + 0.07 * sin(i.w.x * 0.6 + S.eye.w * 0.25)); // its edges sway a little
  return vec4f(mix(mix(c.dark, light, max(sun, fleck)), S.mist.rgb, shelves(dim, fwidth(dim) * 0.7)), 1.0);
}";

pub const BLADE: &str = "
struct V { @builtin(position) pos: vec4f, @location(0) c: vec4f, @location(1) fold: vec4f, @location(2) side: f32 };
@vertex fn vs(@builtin(vertex_index) k: u32, @location(0) foot: vec3f, @location(1) shape: vec4f, @location(2) tone: f32) -> V {
  let corner = array<vec2u, 6>(vec2u(0u, 0u), vec2u(0u, 1u), vec2u(1u, 1u), vec2u(0u, 0u), vec2u(1u, 1u), vec2u(1u, 0u))[k % 6u];
  let u = f32(k / 6u + corner.x) / 9.0; let side = f32(corner.y) * 2.0 - 1.0;
  let tall = shape.y; let bend = shape.w * pow(u, 1.7) * tall; let stem = tone > 1.5 && tone < 2.5;
  var wide = shape.z * (0.35 + 0.65 * smoothstep(0.0, 0.35, u)) * pow(max(1.0 - u, 0.0), 0.7); if (stem) { wide = shape.z; }
  let p = foot + S.right.xyz * (shape.x + bend + side * wide) + vec3f(0.0, tall * u * (1.0 - 0.18 * min(1.0, abs(bend / max(tall, 1e-4))) * u), 0.0);
  // Close to the lens leaves are dark shapes, folded along the rib
  if (tone > 2.5) { let k = u32(tone + 0.5) - 3u; let c = vec4f(mix(S.near[k].rgb, S.near[k + 1u].rgb, 0.45 * u), 1.0); return V(S.vp * vec4f(p, 1.0), c, vec4f(mix(c.rgb, S.near[k + 1u].rgb, 0.5), 1.0), side); }
  // A blade begins in the color of the ground it grows from, so a tuft never sits on a smudge. In a shadow its tip stays lighter
  // than the shadow, or a tuft at the edge would turn the shadow into a claw.
  let f = slope(foot.xz).x; let on = step(BANDS, vec3f(f)); var root = tones(on.x, on.y, on.z, far(foot)); if (S.land.x > 0.5) { root = even(foot.xz, vec2f(f, 0.0), 1.0, 0.0, 0.0); }
  let dim = shelves(fogAt(distance(S.eye.xyz, foot)), 0.0);
  let tip = select(S.grass[1].rgb, mix(S.grass[2].rgb, S.ground[0].rgb, on.y), tone > 0.5); let rise = u * (1.25 - 0.25 * u);
  var c = mix(root.light, tip, rise); var d = mix(root.dark, mix(S.grass[4].rgb, root.light, 0.36), rise);
  if (stem) { c = mix(root.light, S.grass[2].rgb, smoothstep(0.0, 0.3, u)); d = mix(root.dark, S.grass[4].rgb, smoothstep(0.0, 0.3, u)); }
  // Its tip can reach out of a shadow its foot stands in
  let l = smoothstep(0.1, 0.9, lit(foot + vec3f(0.0, 0.05 + 0.8 * tall * u, 0.0), 2, 7.0)); let e = vec4f(mix(mix(d, c, l), S.mist.rgb, dim), 1.0) * smoothstep(0.0, 0.06, u);
  return V(S.vp * vec4f(p, 1.0), e, e, side);
}
@fragment fn fs(i: V) -> @location(0) vec4f { return mix(i.c, i.fold, step_(0.0, i.side)); }";

pub const FLOWER: &str = "
struct V { @builtin(position) pos: vec4f, @location(0) c: vec4f };
@vertex fn vs(@location(0) q: vec3f, @location(1) c: vec3f, @location(2) foot: vec3f, @location(3) how: vec3f) -> V {
  let s = sin(how.y); let k = cos(how.y); let p = vec2f(q.x * k - q.y * s, q.x * s + q.y * k) * how.x;
  let l = smoothstep(0.1, 0.9, lit(foot + vec3f(0.0, 0.05, 0.0), 2, 7.0)); let hue = u32(how.z + 0.5);
  var tint = mix(S.petals[hue + 2u].rgb, S.petals[hue].rgb, l); if (q.z > 0.5) { tint = mix(S.heart[1].rgb, S.heart[0].rgb, l); }
  return V(S.vp * vec4f(c + S.right.xyz * p.x + S.up.xyz * p.y * 0.86, 1.0), vec4f(mix(tint, S.mist.rgb, shelves(fogAt(distance(S.eye.xyz, foot)), 0.0)), 1.0));
}
@fragment fn fs(i: V) -> @location(0) vec4f { return i.c; }";

/// Bodies and props: three flat tones, a crisp line where the light ends, and a hot edge
pub const BODY: &str = "
@group(0) @binding(1) var<storage, read> T: array<vec4f>;
struct V { @builtin(position) pos: vec4f, @location(0) w: vec3f, @location(1) n: vec3f, @location(2) how: vec2f, @location(3) @interpolate(flat) at: u32, @location(4) @interpolate(flat) dim: f32 };
// The fraction of a material code is how much fog there is over the body
fn row(code: f32) -> u32 { let c = u32(code + 0.01); let sets = arrayLength(&T) / 104u; return (min(c >> 5u, sets - 1u) * 26u + (c & 31u)) * 4u; }
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) how: vec3f) -> V { return V(S.vp * vec4f(p, 1.0), p, n, how.xy, row(how.z), fract(how.z + 0.01) / 0.9); }
@vertex fn hullVs(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) how: vec3f) -> V {
  let grow = S.res.z * dot(p - S.eye.xyz, S.fwd.xyz); return V(S.vp * vec4f(p + n * grow, 1.0), p, n, how.xy, row(how.z), fract(how.z + 0.01) / 0.9);
}
@fragment fn hullFs(i: V) -> @location(0) vec4f {
  if (dot(i.n, S.eye.xyz - i.w) > 0.0) { discard; }
  return vec4f(mix(T[i.at].rgb * S.ink.rgb, S.mist.rgb, i.dim), 1.0);
}
@fragment fn fs(i: V) -> @location(0) vec4f {
  // What is painted on a face is flat, whatever the head does below it
  if (i.how.x > 3.5 && i.how.x < 5.5) { return vec4f(mix(i.n * mix(vec3f(1.0), vec3f(0.8, 0.74, 0.88), step_(0.5, i.how.x - 4.0)), S.mist.rgb, i.dim), 1.0); }
  let v = normalize(S.eye.xyz - i.w); var n = normalize(i.n); let lid = i.how.x > 2.5 && i.how.x < 3.5;
  // The line of light on the edge of a head would fill a whole lid there
  let inner = f32(lid); if (dot(n, v) < -0.2 && !lid) { n = -n; }
  let base = T[i.at + 1u]; let up = clamp(i.how.y, 0.0, 1.0); let form = dot(n, S.key.xyz); let nv = max(dot(n, v), 0.0);
  let low = T[i.at].rgb * mix(0.86, 1.04, up);
  var c = mix(low, base.rgb * mix(vec3f(0.93, 0.84, 0.92), vec3f(1.0), up), step_(0.12, form));
  c = mix(c, T[i.at + 2u].rgb, step_(0.74, form)); var edge = 1.0;
  if (S.land.z > 0.5) {
    // Against the light a body is one dark shape. Its own color comes back toward the edge the light comes over, and on that edge it burns.
    let high = S.sun.xyz + vec3f(0.0, 0.45, 0.0); let to = normalize(high - v * dot(high, v)); let d = dot(n, to); let turn = step_(0.62, d) * step_(0.0, i.how.x + 0.5);
    c = mix(low * mix(0.92, 1.05, up), mix(low, base.rgb, 0.7), turn); edge = 0.0;
    // It is two pixels wide at least, and runs out in a point on both sides
    let hot = mix(1.0, max(0.94 - 2.6 * S.res.z * dot(i.w - S.eye.xyz, S.fwd.xyz) / 0.06, 0.8), smoothstep(0.05, 0.75, d)); c = mix(c, T[i.at + 3u].rgb, step_(hot, sqrt(max(1.0 - nv * nv, 0.0))) * base.a * step(-0.5, i.how.x) * (1.0 - inner));
  }
  // Arms tuck into shade where they leave the body
  let tuck = step_(0.17, i.how.x); c = select(c, mix(low, c, tuck), i.how.x > 0.0);
  let side = dot(n, normalize(S.sun.xyz - v * dot(S.sun.xyz, v))); let rim = (1.0 - nv) * smoothstep(0.1, 0.75, side);
  c = mix(c, T[i.at + 3u].rgb, step_(0.62, rim) * base.a * step(-0.5, i.how.x) * edge * (1.0 - inner));
  // A brim is a tone darker than the crown, darkest where the two meet, and bound with a light ribbon. So a prop is a prop from above too.
  let out = -1.0 - i.how.x; let brim = mix(mix(c, low, 0.6) * mix(0.5, 0.74, step_(0.28, out)), T[i.at + 2u].rgb, 0.85 * step_(0.84, out)); c = select(c, brim, out > -0.5);
  // Light shines by itself: 10 and more says how much
  if (i.how.x > 9.0) { c = mix(base.rgb, T[i.at + 2u].rgb, 0.3 + 0.7 * nv) * mix(0.72, 1.0, i.how.x - 10.0); }
  return vec4f(mix(c, S.mist.rgb, i.dim * select(1.0, 0.5, i.how.x > 9.0)), 1.0);
}";

/// Four samples to a pixel, each already smooth by itself
pub const FINAL: &str = "
@group(0) @binding(0) var t: texture_2d<f32>;
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = vec2i(i.pos.xy) * 2; var c = vec3f(0.0);
  for (var y = 0; y < 2; y++) { for (var x = 0; x < 2; x++) { c += textureLoad(t, p + vec2i(x, y), 0).rgb * 0.25; } }
  if (all(c <= vec3f(0.0)) || all(c >= vec3f(1.0))) { return vec4f(c, 1.0); } // nothing to smooth, and a page keeps its color
  // Half a step of dither keeps the sky from banding in 8 bits
  let d = fract(52.9829189 * fract(dot(i.pos.xy, vec2f(0.06711056, 0.00583715)))) - 0.5;
  return vec4f(c + d / 255.0, 1.0);
}";
