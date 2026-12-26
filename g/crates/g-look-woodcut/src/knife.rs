//! How the knife goes over a surface. Everything here is WGSL for the two plates: `k` is the black block, `dye` the color block below it.
//!
//! A cut follows the rows of a surface. The light on the form decides how wide it opens: not at all in the dark, until neighbors meet and the ground
//! is cleared where the light falls. So what is left is a black shape whose edge runs out into points, never a tone. Cuts belong to meters on
//! the surface, and when rows close up every second one narrows until it is gone. Nothing appears, and nothing is redrawn.
use g_draw::wgsl::NOISE;

/// Meters around the thickest wood there can be
pub const WOOD: f64 = 12.0;
pub fn code() -> String { format!("const WOOD = {WOOD:?};\n{SCENE}{NOISE}{CUTS}{BODY}{GROUND}{SKY}{LEAVES}") }

const SCENE: &str = "
struct Scene {
  vp: mat4x4f,
  eye: vec4f,   // w: film time
  key: vec4f,   // toward where form reads from. w: 1 if the light stands behind everybody
  size: vec4f,  // of the plates in pixels, and one over each
  px: vec4f,    // pixels of the plates for one at 1080 lines, pixels at 1080 lines per meter one meter away, fog, meters of clear air
  place: vec4f, // hour, cover, form of the land, 0 landscape 1 plain place 2 page 3 page on which the black ink is light
  waves: vec4f, // of sand and snow: across x and z in waves per meter, meters from crest to crest, seed of the film
  light: vec4f, // toward sun or moon. w: radius of its disc
  ahead: vec4f, right: vec4f, up: vec4f, // of the lens. w: 1 / tan(half of what it sees), width over height, water
};
@group(0) @binding(0) var<uniform> S: Scene;
@group(0) @binding(1) var placeMap: texture_2d<f32>;
@group(0) @binding(2) var whoMap: texture_2d<u32>;
struct Plates { @location(0) k: vec4f, @location(1) dye: vec4f };
const DAWN = 0.0; const DAY = 1.0; const DUSK = 2.0; const NIGHT = 3.0;
fn plates(k: f32, dye: vec4f) -> Plates { return Plates(vec4f(k, 0.0, 0.0, 1.0), dye); }
";

const CUTS: &str = "
fn fogAt(dist: f32) -> f32 {
  if (S.px.z <= 0.0) { return 0.0; }
  let deep = max(dist - S.px.w, 0.0); return 1.0 - exp(-0.02 * exp(2.3 * S.px.z) * deep * deep / max(deep + 0.4 * S.px.w, 1e-6));
}
fn seeded(row: f32, seed: f32) -> f32 { return cell(vec2i(i32(round(row * 16.0)), i32(seed))); }
// Which cut this is, how far from its middle we are and how far it is to the next one, in pixels at 1080 lines, how much of its width it has,
// how many of the finest rows lie between two, and how far the odd ones are still open
struct Row { row: f32, off: f32, gap: f32, share: f32, step: f32, fine: f32 };
fn shareOf(row: f32, step: f32, fine: f32) -> f32 { return select(2.0 - fine, fine, (i32(round(row / step)) & 1) != 0); }
// `q` counts the finest rows there are, `px` is how far apart they lie on the picture. Rows closer than `want` leave out every second one.
fn rowAt(q: f32, px: f32, want: f32) -> Row {
  let s = exp2(ceil(log2(want / max(px, 1e-5)))); let gap = px * s; let f = smoothstep(want, want * 1.7, gap);
  let r = q / s; let id = floor(r + 0.5);
  return Row(id * s, (r - id) * gap, gap, shareOf(id * s, s, f), s, f);
}
// The cut on the other side of us. A wide one reaches over the middle between the two.
fn beside(r: Row) -> Row { let way = select(-1.0, 1.0, r.off >= 0.0); let row = r.row + way * r.step; return Row(row, r.off - way * r.gap, r.gap, shareOf(row, r.step, r.fine), r.step, r.fine); }
// How much of this pixel is gone if the cut is `half` wide to both sides. The knife can't make lines finer than a pixel.
fn gone(half: f32, off: f32) -> f32 { return clamp((half - abs(off)) * S.px.x + 0.5, 0.0, 1.0) * smoothstep(0.25, 0.6, half); }
// Mist is cut out of whatever stands in it: level strips that grow until they meet. They hang in the air, so they are tied to directions.
fn misted(p: vec3f, f: f32) -> f32 {
  if (f <= 0.01) { return 0.0; }
  let d = p - S.eye.xyz; let el = atan2(d.y, length(d.xz)); let az = atan2(d.x, -d.z);
  let r = rowAt(el * 1024.0, S.px.y / 1024.0, 7.0); let o = beside(r);
  return max(gone(veil(r, az, f), r.off), gone(veil(o, az, f), o.off));
}
fn veil(r: Row, az: f32, f: f32) -> f32 {
  let n = 0.65 * vnoise(vec2f(az * 9.0 + r.row * 3.7, r.row * 0.61)) + 0.35 * vnoise(vec2f(az * 31.0, r.row * 1.3));
  return 0.55 * r.gap * r.share * smoothstep(0.75 * n, 0.75 * n + 0.3, f);
}
";

const BODY: &str = "
const AROUND = 0.0; const HARD = 1.0; const INK = 2.0; const BARE = 3.0; const LAND = 4.0; const BARK = 5.0; const BIRCH = 6.0;
struct V {
  @builtin(position) pos: vec4f, @location(0) p: vec3f, @location(1) n: vec4f, @location(2) at: vec2f, @location(3) gap: f32,
  @location(4) @interpolate(flat) ink: vec4f, @location(5) @interpolate(flat) more: vec4f, // way of cutting, seed, meters around it, how dark it is by itself
};
fn onPlate(c: vec4f, d: vec3f) -> vec2f { let b = S.vp * vec4f(d, 0.0); return (b.xy * c.w - c.xy * b.w) / max(c.w * c.w, 1e-4) * 0.5 * S.size.xy; }
@vertex fn bodyVs(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) t: vec4f, @location(3) s: vec4f, @location(4) at: vec2f, @location(5) ink: vec4f, @location(6) more: vec4f) -> V {
  // How far apart two rows that are a meter apart lie on the picture
  let c = S.vp * vec4f(p, 1.0); let a = onPlate(c, t.xyz); let b = onPlate(c, s.xyz); let unit = S.px.y / max(c.w, 0.05);
  let gap = select(abs(a.x * b.y - a.y * b.x) / max(length(a), 0.02 * unit * S.px.x), length(b), more.x == BARK) / S.px.x;
  return V(c, p, n, at, clamp(gap, 0.06 * unit, 1.2 * unit), ink, more);
}
// How wide a cut is open here, to each side
fn opened(i: V, r: Row, light: f32, lo: f32) -> f32 {
  // Every cut ends where it likes, and several together are wide or narrow, or they would be stripes
  let at = i.at / i.more.z; let seed = i.more.y;
  let l = light + 0.17 * (seeded(r.row, seed) - 0.5) + 0.2 * (vnoise(vec2f(at.x * 7.0 + r.row * 5.3, seed)) - 0.5) + 0.5 * (vnoise(vec2f(at.x * 2.6 + 3.0, seed + at.y * 4.4)) - 0.5);
  return 0.57 * r.gap * r.share * smoothstep(lo, lo + 0.34, l);
}
// What is left of the block on a round form
fn around(i: V, light: f32) -> f32 {
  let seed = i.more.y; let girth = i.more.z;
  let want = clamp(0.05 * girth * i.gap, 4.5, 12.0);
  let wave = 0.16 * want / i.gap * (vnoise(vec2f(i.at.x / girth * 11.0, seed + i.at.y / girth * 5.0)) - 0.5) * 2.0;
  let r = rowAt((i.at.y + wave) * 100.0, i.gap / 100.0, want); let o = beside(r); let lo = mix(-0.02, 0.74, i.more.w);
  var cut = max(gone(opened(i, r, light, lo), r.off), gone(opened(i, o, light, lo), o.off));
  // A few ridges stay between two cuts
  let between = r.row + sign(r.off) * 0.31; let ridge = vnoise(vec2f(i.at.x / girth * 13.0 + between * 9.1, seed + 40.0));
  cut *= 1.0 - gone(0.2 * r.gap * r.share * smoothstep(0.5, 0.78, ridge) * smoothstep(lo + 0.72, lo + 0.25, light), 0.5 * r.gap - abs(r.off));
  // A few cuts stand alone in the dark
  let lone = step(0.86, seeded(r.row, seed + 9.0)) * smoothstep(0.6, 0.85, vnoise(vec2f(i.at.x / girth * 9.0 + r.row * 3.1, seed + 80.0))) * smoothstep(lo - 0.55, lo - 0.4, light);
  return 1.0 - max(cut, gone(1.5 * lone, r.off));
}
// Long cuts with a point at both ends run up the wood, and black ridges stay between them. The side away from the light is left alone.
fn slit(at: vec2f, r: Row, light: f32, seed: f32) -> f32 {
  let h = seeded(r.row, seed); let t = at.y / mix(0.7, 1.6, h) + 9.0 * h; let c = fract(t); let one = cell(vec2i(i32(floor(t)), i32(round(r.row * 16.0))));
  let part = vnoise(vec2f(at.x * 7.0, at.y * 0.8 + seed));
  return 0.56 * r.gap * r.share * smoothstep(0.0, 0.3, c) * (1.0 - smoothstep(0.45, 0.98, c)) * smoothstep(0.2, 0.42, light + 0.3 * (one - 0.5) + 0.8 * (part - 0.5));
}
fn bark(at: vec2f, light: f32, seed: f32, px: f32) -> f32 {
  let r = rowAt((at.x + 0.012 * (vnoise(vec2f(at.y * 2.3, at.x * 9.0)) - 0.5)) * 256.0, px / 256.0, clamp(0.03 * px, 6.0, 15.0)); let o = beside(r);
  return 1.0 - max(gone(slit(at, r, light, seed), r.off), gone(slit(at, o, light, seed), o.off));
}
// Birch is left as paper. Bars across it stay black, and so does its dark side.
fn birch(at: vec2f, light: f32, seed: f32) -> f32 {
  let up = at.y * 100.0; let px = 1.0 / max(length(vec2f(dpdx(up), dpdy(up))) * S.px.x, 1e-5); let r = rowAt(up, px, 6.0); let o = beside(r);
  let on = smoothstep(vec2f(-0.42), vec2f(-0.12), light + 0.3 * (vec2f(seeded(r.row, seed), seeded(o.row, seed)) - 0.5));
  var k = 1.0 - max(gone(0.56 * r.gap * r.share * on.x, r.off), gone(0.56 * o.gap * o.share * on.y, o.off));
  for (var i = 0; i < 2; i++) {
    let y = at.y * 6.0 + f32(i) * 0.5; let c = floor(y); let h = cell(vec2i(i32(c), i32(seed) + 7 * i)); let g = cell(vec2i(i32(c), i32(seed) + 50 + i));
    let side = abs(fract(at.x - h + 0.5) - 0.5) / mix(0.05, 0.17, g); let off = (y - c - 0.5) / 6.0 * 100.0 * px;
    k = max(k, gone(mix(1.2, 4.0, g) / 100.0 * 100.0 * px * 0.55 * sqrt(max(1.0 - side * side, 0.0)), off + 0.12 * (vnoise(at * vec2f(30.0, 4.0)) - 0.5) * 6.0 * px));
  }
  return k;
}
@fragment fn bodyFs(i: V) -> Plates {
  let n = normalize(i.n.xyz); let light = mix(dot(n, S.key.xyz), 1.6, i.n.w); let way = i.more.x;
  var k = 1.0; var dye = i.ink;
  if (way == AROUND) { k = around(i, light); }
  else if (way == HARD) { let lo = mix(-0.1, 0.86, i.more.w) + 0.06 * (vnoise(i.at * 9.0 + i.more.y) - 0.5); k = 1.0 - smoothstep(-0.5, 0.5, (light - lo) / max(fwidth(light - lo), 1e-4)); }
  else if (way == BARE) { k = 0.0; }
  else if (way == BARK) { k = bark(i.at, dot(n, S.key.xyz), i.more.y, max(i.gap * i.n.w * WOOD, 1.0)); }
  else if (way == BIRCH) { k = birch(i.at, dot(n, S.key.xyz), i.more.y); }
  else if (way == LAND) {
    // Far land is one flat color. Cuts slant down its dark side.
    let low = i.at.y; let q = i.at.x + 0.55 * low; let r = rowAt(q * 512.0, S.px.y / 512.0, 9.0);
    let n = vnoise(vec2f(q * 26.0, 3.0 + i.more.y)); let deep = vnoise(vec2f(q * 90.0, i.more.y));
    k = gone(0.34 * r.gap * r.share * smoothstep(0.42, 0.62, n) * smoothstep(0.015 + 0.075 * deep, 0.0, abs(low - 0.012)), r.off);
    k *= 1.0 - S.px.z; dye = vec4f(1.0, 0.0, 0.0, 1.0);
  }
  if (S.place.w > 2.5) { k = 1.0 - k; }
  let f = select(fogAt(distance(i.p, S.eye.xyz)), 0.0, S.place.w > 0.5); let cut = misted(i.p, f);
  return plates(k * (1.0 - cut), dye * vec4f(vec3f(1.0 - cut * smoothstep(0.45, 0.8, f)), 1.0));
}
";

const GROUND: &str = "
fn litAt(pos: vec2f) -> f32 {
  let q = pos * 0.5 - 0.5; let b = floor(q); let f = q - b; let top = vec2i(textureDimensions(placeMap)) - 1; var s = 0.0;
  for (var i = 0; i < 4; i++) {
    let c = vec2i(i & 1, i >> 1); let t = clamp(vec2i(b) + c, vec2i(0), top); let w = mix(1.0 - f, f, vec2f(c));
    s += w.x * w.y * select(1.0, textureLoad(placeMap, t, 0).w, (textureLoad(whoMap, t, 0).x >> 28u) == 1u);
  }
  return s;
}
// Where the ground is dark by itself: `Stage::dark` in g-core
fn darkAt(p: vec3f, n: vec3f) -> f32 {
  if (S.place.z == 2.0) { return smoothstep(0.97, 0.85, n.y); }
  if (S.place.z != 1.0) { return 0.0; }
  let z = p.z + 1.9 * sin(p.x * 0.11 + 1.0) + 0.8 * sin(p.x * 0.29 + 4.0);
  return smoothstep(-6.5, -8.0, z) - smoothstep(-25.0, -30.0, z) + smoothstep(-58.0, -70.0, z) - smoothstep(-130.0, -190.0, z);
}
fn shoreAt(x: f32) -> f32 { return -40.0 + 3.0 * sin(x * 0.045) + 1.2 * sin(x * 0.13 + 2.0); }
fn strip(along: f32, r: Row) -> f32 { return 0.52 * r.gap * r.share * smoothstep(0.3, 0.75, vnoise(vec2f(along * 5.0 + r.row * 2.7, r.row * 0.37)) + 0.35 * (vnoise(vec2f(along * 17.0, r.row)) - 0.5)); }
// Cuts get longer where they get wider, so that far away none is only a crumb
fn long(along: f32, row: f32, step: f32) -> f32 { let s = max(step, 1.0); return 0.6 * vnoise(vec2f(along * 0.62 / s + row * 3.3, row * 0.71)) + 0.4 * vnoise(vec2f(along * 1.9 / s, row * 1.3)); }
fn ripple(along: f32, r: Row, some: f32, snow: f32) -> f32 {
  let m = mix(long(along, r.row, 2.0 * r.step), long(along, r.row, r.step), r.fine) + some;
  return 0.52 * r.gap * r.share * smoothstep(mix(0.42, 0.18, snow), mix(0.7, 0.46, snow), m) * mix(0.86, 1.02, snow);
}
struct G { @builtin(position) pos: vec4f, @location(0) p: vec3f, @location(1) n: vec3f };
@vertex fn groundVs(@location(0) p: vec3f, @location(1) n: vec3f) -> G { return G(S.vp * vec4f(p, 1.0), p, n); }
@fragment fn groundFs(i: G) -> Plates {
  let lit = litAt(i.pos.xy);
  if (S.place.w > 0.5) {
    // Nothing lies here but the shadow, with an edge that was cut in short strokes
    let to = distance(i.p, S.eye.xyz); let s = exp2(round(log2(S.px.y / to / 9.0)));
    let q = i.p.x * s + 0.4 * vnoise(i.p.xz * s * 0.7); let tooth = abs(fract(q) - 0.5) * 2.0;
    let dark = 1.0 - litAt(i.pos.xy + vec2f(0.0, -7.0 * tooth * S.px.x)) * litAt(i.pos.xy); let on = smoothstep(0.4, 0.6, min(1.0 - lit, dark));
    if (on <= 0.0 || S.place.w > 2.5) { discard; }
    return Plates(vec4f(on, 0.0, 0.0, on), vec4f(0.0, 0.0, 0.0, 0.0));
  }
  let n = normalize(i.n); let dist = distance(i.p, S.eye.xyz); let f = fogAt(dist); let dark = darkAt(i.p, n); let far = i.p.y < 1e8;
  let cx = dpdx(i.p.xz); let cy = dpdy(i.p.xz); let flat = length(vec2f(cx.y, cy.y)) * S.px.x; // meters away from us for one pixel
  let water = S.up.w > 0.5 && (S.place.z == 0.0 || i.p.z < shoreAt(i.p.x));
  if (S.place.z == 0.0 && dist > 60.0 || water && dist > 30.0) {
    if (water) { return plates(1.0 - misted(i.p, f), vec4f(1.0 - smoothstep(0.5, 0.8, f), 0.0, 0.0, 1.0)); }
  }
  var half = 0.0; var paper = 1.0; var r: Row; var next = 0.0; let level = f32(S.place.z == 1.0);
  let bare = fbm2(i.p.xz * 0.23 + S.waves.w); let beyond = dist > 60.0 && S.place.z != 1.0;
  if (S.place.y == 0.0 || beyond) {
    // Grass is black, and its blades are cut one by one. Only toward the horizon the land opens in long level strips.
    let z = log2(max(-(i.p.z - 30.0), 1.0)) * 64.0; r = rowAt(z, 1.0 / max(length(vec2f(dpdx(z), dpdy(z))) * S.px.x, 1e-5), 5.0); let o = beside(r);
    let along = i.p.x / max(30.0 - i.p.z, 1.0); let some = smoothstep(22.0 - 10.0 * level, 70.0, dist) * (0.75 - 0.5 * dark); paper = 0.0;
    half = strip(along, r) * some; next = strip(along, o) * some;
  } else {
    // Along the waves the wind has made. The lee side stays black, and so does whatever lies in shadow.
    let q = (dot(S.waves.xy, i.p.xz) + 0.9 * sin(0.55 * i.p.x + 1.3 * i.p.z) + 0.5 * sin(1.9 * i.p.x - 0.7 * i.p.z + 2.0));
    r = rowAt(q * 4.0, 1.0 / max(length(vec2f(dpdx(q), dpdy(q))) * 4.0 * S.px.x, 1e-5), mix(7.0, 13.0, smoothstep(16.0, 3.0, dist))); let o = beside(r);
    let along = dot(i.p.xz, normalize(vec2f(-S.waves.y, S.waves.x))); let snow = f32(S.place.y == 2.0); let some = 0.9 * (bare - 0.45) - 0.33 * smoothstep(0.25, 0.7, dark);
    half = ripple(along, r, some, snow); next = ripple(along, o, some, snow);
  }
  let sun = smoothstep(0.35, 0.65, lit); let clear = 0.54 * r.gap; let o = beside(r);
  let cut = max(max(gone(mix(half, clear, f) * sun, r.off), gone(mix(next, clear, f) * sun, o.off)), misted(i.p, f) * sun);
  return plates(1.0 - cut, vec4f((1.0 - paper) * (1.0 - smoothstep(0.5, 0.8, f)), 0.0, 0.0, 1.0));
}
";

const SKY: &str = "
struct Full { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn skyVs(@builtin(vertex_index) i: u32) -> Full { let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)); return Full(vec4f(p * 2.0 - 1.0, 0.0, 1.0), vec2f(p.x, 1.0 - p.y)); }
@fragment fn skyFs(i: Full) -> Plates {
  if (S.place.w > 0.5) { return plates(0.0, vec4f(0.0, 0.0, 0.0, select(0.0, 1.0, S.place.w < 1.5))); }
  let d = normalize(S.ahead.xyz * S.ahead.w + S.right.xyz * (i.uv.x * 2.0 - 1.0) * S.right.w + S.up.xyz * (1.0 - i.uv.y * 2.0));
  let night = S.place.x == NIGHT; let apart = acos(clamp(dot(d, S.light.xyz), -1.0, 1.0)); let r = S.light.w;
  // The color is wiped off the block with a cloth, from the top down. It is the only soft thing in the whole print.
  let wiped = 0.9 * (1.0 - smoothstep(0.0, 0.45, i.uv.y));
  let disc = smoothstep(0.0, 1.0, (r - apart) * S.px.y * S.px.x + 0.5);
  if (night) { return plates(1.0 - disc, vec4f(1.0 - disc, 0.0, 0.0, 1.0)); }
  return plates(0.0, vec4f(mix(wiped, select(1.0, 0.0, S.place.x == DAY), disc), 0.0, 0.0, 1.0)); // the sun is paper by day, and a flat color when it is low
}
";

/// One leaf for each instance, as a pointed shape. The last number of its ink says whether it is black or a cut.
const LEAVES: &str = "
struct L { @builtin(position) pos: vec4f, @location(0) at: vec2f, @location(1) p: vec3f, @location(2) @interpolate(flat) half: vec2f, @location(3) @interpolate(flat) ink: vec4f, @location(4) @interpolate(flat) kind: f32 };
@vertex fn leafVs(@builtin(vertex_index) v: u32, @location(0) p: vec4f, @location(1) way: vec4f, @location(2) ink: vec4f) -> L {
  // Pressed flat onto the block: a leaf turns with the wind but always shows its broad side
  let c = S.vp * vec4f(p.xyz, 1.0); let a = S.right.xyz * way.x + S.up.xyz * way.y; let b = cross(S.ahead.xyz, a);
  let k = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0))[v];
  let half = vec2f(p.w, p.w * way.z); let q = p.xyz + a * k.x * half.x + b * k.y * half.y;
  var pos = S.vp * vec4f(q, 1.0); let back = S.vp * vec4f(q + normalize(q - S.eye.xyz) * way.w, 1.0); pos.z = back.z / back.w * pos.w;
  return L(pos, k, q, half, ink, ink.w);
}
@fragment fn leafFs(i: L) -> Plates {
  let w = 1.0 - i.at.x * i.at.x; if (abs(i.at.y) > pow(max(w, 0.0), 0.8) * (1.0 - 0.25 * i.at.x)) { discard; }
  let f = fogAt(distance(i.p, S.eye.xyz)); let cut = misted(i.p, f);
  return plates(step(0.5, i.kind) * (1.0 - cut), vec4f(i.ink.xyz * (1.0 - cut * smoothstep(0.45, 0.8, f)), 1.0));
}
";
