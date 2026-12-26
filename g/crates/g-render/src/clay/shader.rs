//! The shaders of the table. Everything on it is clay, so there is one surface shader; how a piece was made decides its marks.

/// What the shaders know about a moment, and what is lit by which lamp. See [`super::Clay::set`] for where the numbers come from.
pub const SET: &str = "
const NEARS = 16; const FARS = 8; const DOMES = 16;
struct Set {
  vp: mat4x4f, eye: vec4f, forward: vec4f, size: vec4f, board: vec4f, pool: vec4f, lamp: vec4f, middle: vec4f, beam: vec4f, back: vec4f,
  key: vec4f, room: vec4f, paint: vec4f, bounce: vec4f, shift: vec4f, air: vec4f, page: vec4f, place: vec4f, waves: vec4f, planes: vec4f, focus: vec4f, blur: vec4f,
  views: array<mat4x4f, 40>, domes: array<vec4f, 16>,
};
@group(0) @binding(0) var<uniform> T: Set;
";

/// Draws what lamps see. The instance says which lamp, and whether the piece goes along with the camera.
pub const CAST: &str = "
@vertex fn vs(@location(0) p: vec3f, @builtin(instance_index) i: u32) -> @builtin(position) vec4f { return T.views[i & 63u] * vec4f(p + T.shift.xyz * f32(i >> 6u), 1.0); }
";

pub const CLAY: &str = "
@group(0) @binding(1) var<storage, read> clays: array<vec4f>;
@group(0) @binding(2) var nearView: texture_depth_2d_array;
@group(0) @binding(3) var farView: texture_depth_2d_array;
@group(0) @binding(4) var domeView: texture_depth_2d_array;
@group(0) @binding(5) var closer: sampler_comparison;
@group(0) @binding(6) var underView: texture_depth_2d_array;
const SMOOTH = 0; const SKIN = 1; const FACE = 2; const GROOVE = 3; const GROUND = 4; const PINCH = 5; const BARK = 6; const PELLET = 7; const ROLL = 8; const SLAB = 9; const WIRE = 10; const GLOW = 11; const BOARD = 12;

struct V { @builtin(position) pos: vec4f, @location(0) p: vec3f, @location(1) n: vec3f, @location(2) c: vec3f, @location(3) @interpolate(flat) code: u32 };
@vertex fn vs(@location(0) p0: vec3f, @location(1) n: vec3f, @location(2) c: vec3f, @location(3) code: f32, @builtin(instance_index) i: u32) -> V {
  let p = p0 + T.shift.xyz * f32(i); return V(T.vp * vec4f(p, 1.0), p, n, c, u32(code));
}

// Whole number arithmetic is the same on every card
fn cell(p: vec2i) -> f32 {
  var v = bitcast<vec2u>(p) * 1664525u + 1013904223u; v.x += v.y * 1664525u; v.y += v.x * 1664525u;
  v ^= v >> vec2u(16u); v.x += v.y * 1664525u; v.y += v.x * 1664525u; v ^= v >> vec2u(16u);
  return f32(v.x >> 8u) / 16777216.0;
}
// Smooth noise around 0 with its slope: slope in xy, value in z
fn wavy(p: vec2f) -> vec3f {
  let c = floor(p); let i = vec2i(c); let f = p - c; let u = f * f * (3.0 - 2.0 * f); let d = 6.0 * f * (1.0 - f);
  let a = cell(i); let b = cell(i + vec2i(1, 0)); let e = cell(i + vec2i(0, 1)); let g = cell(i + vec2i(1, 1));
  return vec3f(d.x * mix(b - a, g - e, u.y), d.y * mix(e - a, g - b, u.x), mix(mix(a, b, u.x), mix(e, g, u.x), u.y) - 0.5);
}
fn turned(a: f32) -> vec2f { return vec2f(cos(a), sin(a)); }

// Marks of a thumb, about one to a cell of 1 by 1: slope in xy, height in z. `lines` is how clearly the lines of the skin show.
// With `live`, somebody touched the piece again between two pictures: every mark is made anew after a few poses.
fn thumbs(p: vec2f, seed: i32, live: bool, lines: f32) -> vec3f {
  var o = vec3f(0.0); let c = vec2i(floor(p));
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
    let i = c + vec2i(x, y); let s = i + vec2i(seed * 17, seed * 31); let h = cell(s); if (h < 0.3) { continue; }
    let again = select(0, i32(floor((T.forward.w + h * 97.0) / (4.0 + floor(h * 6.0)))) * 131, live);
    let a = cell(s + vec2i(again + 101, 7)); let b = cell(s + vec2i(again, 211)); let t = cell(s + vec2i(57, again + 83)) * 6.2832;
    let d = p - vec2f(i) - 0.5 - (vec2f(a, b) - 0.5) * 0.8; let ax = turned(t); let ay = vec2f(-ax.y, ax.x);
    let q = vec2f(dot(d, ax) * 1.2, dot(d, ay) * 1.75); let w = 1.0 - dot(q, q);
    if (w <= 0.0) { continue; }
    // Pushed in with a clear edge on one side, and rubbed out on the other
    let edge = mix(2.0 * w, smoothstep(0.0, 0.3, w), 0.5 + 0.5 * q.y);
    o += vec3f((q.x * 1.2 * ax + q.y * 1.75 * ay) * 2.0 * edge, -w * w) * (0.3 + 0.7 * h);
    if (lines > 0.0 && b > 0.45) {
      let k = q + vec2f(0.35, 1.25); let r = length(k); let along = r * 44.0 + 1.6 * sin(q.x * 2.6 + t) + 2.0 * q.y * q.x;
      o += vec3f((k.x * 1.2 * ax + k.y * 1.75 * ay) / max(r, 0.05) * cos(along) * smoothstep(0.0, 0.35, w) * lines, 0.0);
    }
  } }
  return o;
}

const NEAR_SIDE = 1536.0; const FAR_SIDE = 1536.0; const DOME_SIDE = 1024.0; const UNDER_SIDE = 512.0;
fn away(z: f32, near: f32, far: f32) -> f32 { return near * far / (far - z * (far - near)); }
fn depthOf(d: f32, near: f32, far: f32) -> f32 { return far * (d - near) / (max(d, near) * (far - near)); }

// How much of a lamp can be seen from here, 0 to 1. First it asks how far away the things are that are in the way, then it looks past
// them as softly as such a wide lamp does.
fn seen(p: vec3f, n: vec3f, first: i32, count: i32, lamp: vec4f, planes: vec2f, texel: f32) -> f32 {
  let to = lamp.xyz - p; let dist = length(to); let l = to / dist; let nl = max(dot(n, l), 0.2);
  let a = normalize(cross(l, vec3f(0.12, 1.0, 0.07))); let b = cross(l, a);
  let q = p + n * (texel * 1.6 + 0.004); let off = 0.9 * texel + 0.0012 * dist; let wide = 0.09 * lamp.w;
  var gap = 0.0; var hits = 0.0;
  for (var i = 0; i < count; i++) {
    let t = turned(f32(i) * 2.399963) * sqrt((f32(i) + 0.5) / f32(count)) * wide; let o = a * t.x + b * t.y;
    let c = T.views[first + i] * vec4f(q + o - l * dot(o, n) / nl, 1.0); let uv = c.xy / c.w * vec2f(0.5, -0.5) + 0.5;
    if (c.w <= planes.x || any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0))) { continue; }
    var z = 1.0;
    if (first == 0) { z = textureLoad(nearView, vec2i(uv * NEAR_SIDE), i, 0); } else { z = textureLoad(farView, vec2i(uv * FAR_SIDE), i, 0); }
    let g = c.w - away(z, planes.x, planes.y); if (g > off) { gap += g; hits += 1.0; }
  }
  gap /= max(hits, 1.0); let soft = clamp(lamp.w * gap / max(dist - gap, 0.3 * dist) * 0.42, 0.9 * texel, wide * 2.0);
  var sum = 0.0;
  for (var i = 0; i < count; i++) {
    let m = T.views[first + i];
    for (var k = 0; k < 4; k++) {
      let s = f32(i * 4 + k); let t = turned(s * 2.399963) * sqrt((s + 0.5) / f32(count * 4)) * soft; let o = a * t.x + b * t.y;
      let c = m * vec4f(q + o - l * dot(o, n) / nl, 1.0); let uv = c.xy / c.w * vec2f(0.5, -0.5) + 0.5;
      if (c.w <= planes.x || any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0))) { sum += 1.0; continue; }
      let z = depthOf(c.w - off, planes.x, planes.y);
      if (first == 0) { sum += textureSampleCompareLevel(nearView, closer, uv, i, z); } else { sum += textureSampleCompareLevel(farView, closer, uv, i, z); }
    }
  }
  return sum / f32(count * 4);
}

// How much of the bright room can be seen from here, 0 to 1
fn open(p: vec3f, n: vec3f) -> f32 {
  let r = T.middle.w; let texel = 2.0 * r / DOME_SIDE; let q = p + n * (texel * 2.0 + 0.01); var sum = 0.0; var all = 0.0; let deep = 2.0 * r + 24.0;
  for (var i = 0; i < DOMES; i++) {
    let d = T.domes[i].xyz; let w = max(dot(n, d) + 0.12, 0.0) / max(d.y, 0.3);
    if (w <= 0.0) { continue; }
    all += w; let c = T.views[NEARS + FARS + i] * vec4f(q, 1.0); let uv = c.xy * vec2f(0.5, -0.5) + 0.5; let edge = max(abs(c.x), abs(c.y));
    if (edge >= 1.0) { sum += w; continue; }
    var s = 0.0; let z = c.z - (0.012 + texel) / deep;
    for (var k = 0; k < 4; k++) { let o = turned(f32(k) * 1.5708 + f32(i) * 0.7) * 1.7 / DOME_SIDE; s += textureSampleCompareLevel(domeView, closer, uv + o, i, z); }
    sum += w * mix(s * 0.25, 1.0, smoothstep(0.85, 1.0, edge));
  }
  // What faces the table sees little of the room, whoever is in the way
  return (sum + 0.25) / (all + 0.7);
}
// The shadow of a place that is nothing: only what is closer than a few hand's breadths darkens it
fn touching(p: vec3f) -> f32 {
  let r = T.middle.w; let deep = 2.0 * r + 24.0; var sum = 0.0; var all = 0.0;
  for (var i = 0; i < DOMES; i++) {
    let w = 1.0; all += w; let c = T.views[NEARS + FARS + i] * vec4f(p, 1.0); if (max(abs(c.x), abs(c.y)) >= 0.99) { continue; }
    let at = (c.xy * vec2f(0.5, -0.5) + 0.5) * UNDER_SIDE - 0.5; let f0 = floor(at); let f = at - f0; var s = 0.0;
    for (var y = 0; y < 4; y++) { for (var x = 0; x < 4; x++) {
      let z = textureLoad(underView, vec2i(f0) + vec2i(x - 1, y - 1), i, 0); let gap = (c.z - z) * deep;
      let near = 1.0 - max(abs(vec2f(f32(x), f32(y)) - 1.0 - f) - 0.5, vec2f(0.0)) / 1.5; // a soft square of four by four
      s += select(0.0, smoothstep(0.6, 0.12, gap), z > 0.0 && gap > -0.02) * near.x * near.y;
    } }
    sum += w * min(s / 9.0, 1.0);
  }
  return sum / all;
}

// Nothing in a room is pure white, and paint takes light softly
fn film(c: vec3f) -> vec3f {
  let x = max(c, vec3f(0.0)); let a = 0.55; let top = 1.0 - (1.0 - a) * (1.0 - a) / (x - 2.0 * a + 1.0);
  return pow(select(top, x, x < vec3f(a)), vec3f(1.0 / 2.2));
}
fn tone(c: vec3f) -> vec3f { return film(c * 0.62); }

// Where the ground is dark by itself, 0 to 1: `Stage::dark` in g-core
fn dark(p: vec3f, n: vec3f) -> f32 {
  if (T.place.x > 1.5) { return smoothstep(0.97, 0.85, n.y); }
  if (T.place.x < 0.5) { return 0.0; }
  let z = p.z + 1.9 * sin(p.x * 0.11 + 1.0) + 0.8 * sin(p.x * 0.29 + 4.0);
  return smoothstep(-6.5, -8.0, z) - smoothstep(-25.0, -30.0, z) + smoothstep(-58.0, -70.0, z) - smoothstep(-130.0, -190.0, z);
}
// Where a point lies in the small waves of sand and snow: `Ripples::phase` in g-core
fn ripplePhase(p: vec3f) -> f32 { return dot(T.waves.xy, p.xz) + 0.9 * sin(0.55 * p.x + 1.3 * p.z) + 0.5 * sin(1.9 * p.x - 0.7 * p.z + 2.0); }

// How bright the board is without anything in front of it
fn wash(p: vec3f) -> f32 {
  let d = (p - T.pool.xyz - T.shift.xyz) / T.pool.w; let w = wavy(p.xz * 0.11 + p.y * 0.07).z * 0.25;
  return T.paint.w + T.bounce.w * exp(-dot(d, d) * (1.0 + w));
}

@fragment fn fs(i: V) -> @location(0) vec4f {
  let mat = i32(i.code & 31u); let tint = i32((i.code >> 5u) & 255u); let seed = i32(i.code >> 13u);
  let clay = clays[min(tint * 32 + mat, i32(arrayLength(&clays)) - 1)]; let hand = i32(clay.w + 0.5); let own = tint * 32 == i32(T.shift.w);
  let p = i.p; let to = T.eye.xyz - p; let dist = length(to); let v = to / dist;
  // How points on the surface move from pixel to pixel, to tilt it by a height that is given in its own meters
  let px = dpdx(p); let py = dpdy(p); let flat_ = cross(px, py);
  // Thin things are seen from both sides. A round one never turns away before its edge.
  var n0 = normalize(i.n); if (dot(n0, flat_) * sign(dot(flat_, v)) < -0.25 * length(flat_)) { n0 = -n0; }
  n0 = normalize(n0 + v * max(0.02 - dot(n0, v), 0.0)); let ux = dpdx(i.c.yz); let uy = dpdy(i.c.yz); let ax = cross(py, n0); let ay = cross(n0, px); let det = dot(px, ax);
  let one = select(1.0, -1.0, det < 0.0) / max(abs(det), 1e-12);
  let pixel = max(length(ux), length(uy)); // meters
  // Where a piece narrows to a point its marks would be squeezed into lines
  let even = smoothstep(3.5, 1.6, length(one * (ax * ux.x + ay * uy.x))) * smoothstep(3.5, 1.6, length(one * (ax * ux.y + ay * uy.y)));
  if (hand == GROUND && T.page.w > 1.5) { return vec4f(T.page.rgb * (1.0 - 0.55 * min(touching(p) * 1.35, 1.0)), 0.0); }

  var g = vec2f(0.0); var bend = vec3f(0.0); var body = clay.rgb; var n = n0; var shade = 0.0; var press = 0.0;
  let q = i.c.yz; let warm = cell(vec2i(seed, 77)) - 0.5;
  switch (hand) {
    case GROUND: {
      let far = 2.0 * dist / T.eye.w; // meters in a pixel
      let a = thumbs(p.xz * 1.1, 1, false, 0.0); let b = thumbs(p.xz * 3.4, 2, false, 0.4 * smoothstep(0.008, 0.003, far)); let c = wavy(p.xz * 0.45);
      var s = a.xy * 0.07 + b.xy * 0.085 * smoothstep(0.12, 0.04, far) + c.xy * 0.12; press = a.z * 0.5 + b.z * 0.4;
      if (T.waves.z > 0.0) {
        // Raked with a comb
        let k = ripplePhase(p); let on = smoothstep(0.5, 0.2, fwidth(k)) * smoothstep(0.86, 0.95, n0.y) * (0.65 + 0.7 * c.z);
        s = s * 0.6 + T.waves.xy / max(length(T.waves.xy), 1e-4) * T.waves.z * 1.1 * cos(6.2832 * k) * on; press += 0.25 * sin(6.2832 * k) * on;
      }
      bend = vec3f(s.x, 0.0, s.y);
      let real = T.eye.xyz + (p - T.eye.xyz) * max(i.c.y, 1.0); let edge = wavy(p.xz * 1.3).z * 0.12;
      body = mix(body, clays[tint * 32 + 1].rgb, smoothstep(0.42, 0.58, dark(vec3f(real.x, p.y, real.z), n0) + edge)); shade = c.z * 0.1;
    }
    case SKIN: {
      let a = thumbs(q * 7.0, seed, true, 0.45 * smoothstep(0.0036, 0.0014, pixel)); let b = thumbs(q * 3.1 + 5.0, seed + 40, true, 0.0);
      g = (a.xy * 0.06 * smoothstep(0.05, 0.02, pixel) + b.xy * 0.1) * even; press = 0.35 * a.z + 0.3 * b.z;
    }
    case FACE: { g = vec2f(0.0); let e = smoothstep(vec2f(0.72), vec2f(1.0), abs(q)) * sign(q); let t = one * (ax * dot(e, ux) + ay * dot(e, uy)); bend = -t / max(length(t), 1e-6) * 0.6 * max(abs(e.x), abs(e.y)); }
    case GROOVE: { let t = one * (ax * ux.y + ay * uy.y); bend = t / max(length(t), 1e-6) * q.y * 0.9; }
    // Where it comes out of the slab nobody can tell the two apart
    case PINCH: { n0 = normalize(mix(vec3f(0.0, 1.0, 0.0), n0, smoothstep(0.0, 0.06, q.y))); let a = wavy(vec2f(q.x * 26.0, q.y * 5.0) + f32(seed)); g = a.xy * vec2f(0.5, 0.1) * smoothstep(0.02, 0.008, pixel); }
    case BARK: { let a = wavy(vec2f(q.x * 9.0, q.y * 1.6) + f32(seed)); let b = thumbs(vec2f(q.x * 5.0, q.y * 1.5), seed, false, 0.4 * smoothstep(0.005, 0.002, pixel)); g = a.xy * vec2f(0.32, 0.05) + b.xy * vec2f(0.11, 0.03); press = 0.4 * b.z + 0.6 * a.z; }
    case PELLET: { if (abs(q.x) < 2.0) { let a = wavy(q * 1.6 + f32(seed) * 3.7); g = a.xy * 0.3; } }
    case ROLL: { let a = wavy(q * vec2f(1.1, 5.0) + f32(seed) * 1.7); let b = thumbs(q * 2.2, seed, false, 0.0); g = a.xy * vec2f(0.06, 0.16) + b.xy * 0.08; press = 0.4 * b.z; shade = a.z * 0.1; }
    case SLAB: { let a = thumbs(q * 1.7, seed, false, 0.4 * smoothstep(0.013, 0.005, pixel)); let b = wavy(q * 0.8 + f32(seed)); g = a.xy * 0.05 + b.xy * 0.05; press = 0.35 * a.z; }
    case SMOOTH: { let a = wavy(q * 4.5 + f32(seed) * 1.3); let b = wavy(q * 13.0 + f32(seed) * 2.3); g = a.xy * 0.045 + b.xy * 0.02 * smoothstep(0.04, 0.015, pixel); shade = a.z * 0.04; }
    default: {}
  }
  bend += one * (ax * dot(g, ux) + ay * dot(g, uy));
  n = normalize(n0 - bend * min(1.0, 1.6 / max(length(bend), 1e-4)));
  // Pieces of one color were still kneaded one by one
  if (own && hand != BOARD && hand != GROUND) { body *= 1.0 + 0.16 * warm; }
  body *= exp(1.4 * i.c.x + shade + 0.12 * press);

  // The lamp close by, the far one, or some of both
  let k = smoothstep(0.75, 1.0, distance(p, T.middle.xyz) / T.middle.w); var lit = 0.0; var way = vec3f(0.0); var high = vec3f(0.0);
  let l1 = normalize(T.lamp.xyz - p); let l2 = normalize(T.beam.xyz - p); let l = normalize(mix(l1, l2, k)); let nl = max(dot(n, l), 0.0);
  let fall = 0.4 + 0.6 * min(pow(T.key.w / distance(T.lamp.xyz, p), 3.0), 2.2);
  if (hand == BOARD) {
    if (T.air.z < 0.5) { lit = seen(p, n0, NEARS, FARS, T.beam, T.planes.zw, 2.0 * T.back.w / FAR_SIDE); } else { lit = 1.0; }
    let brush = wavy(vec2f(q.x * 0.7, q.y * 3.1)).z * 0.035 + wavy(q * 9.0).z * 0.03 * smoothstep(0.2, 0.05, pixel);
    return vec4f(tone(T.paint.rgb * wash(p) * 2.0 * mix(0.5, 1.0, mix(lit, 0.8, T.air.w)) * (1.0 + brush)), 1.0);
  }
  if (nl > 0.0 && dot(n0, l) > -0.05) {
    if (k < 1.0) { lit += (1.0 - k) * seen(p, n0, 0, NEARS, T.lamp, T.planes.xy, 2.0 * T.middle.w / NEAR_SIDE); }
    if (k > 0.0) { lit += k * seen(p, n0, NEARS, FARS, T.beam, T.planes.zw, 2.0 * T.back.w / FAR_SIDE); }
    lit *= smoothstep(-0.05, 0.08, dot(n0, l));
  }
  lit = mix(lit, 0.62, T.air.w); let sky = mix(open(p, n0), 1.0, 0.5 * T.air.w);
  let round = 0.16 + 0.84 * sky; // however deep a corner is, some light finds its way from piece to piece
  if (hand == GROUND && T.page.w > 0.5) { return vec4f(T.page.rgb * mix(vec3f(0.7, 0.69, 0.71), vec3f(1.0), lit * nl / max(l.y, 0.1) * sky), 0.0); }
  // Its surface is dull. What shines is a faint, broad, gray shimmer.
  let h = max(dot(n, normalize(l + v)), 0.0); let dull = 0.05 * pow(h, 7.0) * nl;
  var light = T.key.rgb * lit * nl * fall + T.room.rgb * round * (0.64 + 0.36 * n.y) + T.bounce.rgb * T.key.rgb * 0.45 * (0.5 - 0.5 * n.y) * (0.3 + 0.7 * sky);
  var c = body * light + T.key.rgb * lit * dull;
  // What is pressed on the board has the light of the board, wherever the other lamp stands
  if (own && hand == SLAB && T.air.z > 0.5) { c = body * wash(p) * (1.5 + 0.5 * n.y); }
  if (hand == GLOW) { let at = max(dot(n0, v), 0.0); c = mix(c, body * (2.2 + 1.2 * at * at), i.c.z); }
  // Whoever has the light behind still has eyes
  if (mat == 7 && !own && T.air.z > 0.5) { let y = dot(c, vec3f(0.3, 0.59, 0.11)); c *= max(1.0, 0.44 / max(y, 1e-3)); }
  let far = dist * select(1.0, max(i.c.y, 1.0), hand == GROUND);
  let gone = fog(T.air.x, T.air.y, far) * select(1.0, 0.5, hand == GLOW);
  return vec4f(tone(mix(c, T.paint.rgb * wash(p) * 2.0, gone)), select(1.0, 0.0, own && mat == 25));
}";

/// Which pixels are out of focus and by how much: a lens that is as close to small things as this one can only be sharp at one distance
pub const FOCUS: &str = "
@group(0) @binding(1) var color: texture_2d<f32>;
@group(0) @binding(2) var solid: texture_depth_multisampled_2d;
fn soft(z: f32) -> f32 { // radius in pixels, negative in front
  let d = 0.1 * 4000.0 / (4000.0 - z * 3999.9);
  return select(min(T.blur.x * max(1.0 / T.focus.y - 1.0 / d, 0.0), T.blur.y), -min(T.blur.x * (1.0 / d - 1.0 / T.focus.x), T.blur.z), d < T.focus.x);
}
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let at = vec2i(i.pos.xy); let c = textureLoad(color, at, 0); var s = 1e3;
  for (var k = 0; k < 4; k++) { let r = soft(textureLoad(solid, at, k)); if (abs(r) < abs(s)) { s = r; } }
  return vec4f(c.rgb * c.rgb, s * c.a);
}";

pub const FINISH: &str = "
@group(0) @binding(1) var sharp: texture_2d<f32>;
@group(0) @binding(2) var between: sampler;
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let here = textureLoad(sharp, vec2i(i.pos.xy), 0); var c = here.rgb;
  if (T.page.w > 0.5) { return vec4f(clamp(sqrt(c), vec3f(0.0), vec3f(1.0)), 1.0); }
  let wide = max(T.blur.y, T.blur.z);
  if (wide > 0.4) {
    let mine = max(here.a, 0.0); var sum = c; var all = 1.0; const N = 56;
    for (var k = 0; k < N; k++) {
      let r = sqrt((f32(k) + 0.5) / f32(N)) * wide; let a = f32(k) * 2.399963;
      let s = textureSampleLevel(sharp, between, i.uv + vec2f(cos(a), sin(a)) * r * T.size.zw, 0.0);
      // What is behind reaches over no farther than this place is out of focus itself
      let reach = select(-s.a, min(s.a, mine), s.a >= 0.0); let w = smoothstep(r - 1.0, r + 0.5, reach); sum += s.rgb * w; all += w;
    }
    c = sum / all;
  }
  c = sqrt(c); let v = i.uv - 0.5; c *= 1.0 - dot(v, v) * 0.2;
  // Half a step of dither keeps the board from banding in 8 bits
  let d = fract(52.9829189 * fract(dot(i.pos.xy, vec2f(0.06711056, 0.00583715)))) - 0.5;
  return vec4f(clamp(c + d / 255.0, vec3f(0.0), vec3f(1.0)), 1.0);
}";
