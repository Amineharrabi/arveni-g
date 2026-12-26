//! What ink and water do on the paper
use crate::{hand::Tool, paints::{Paints, SHELL}};
use arveni::model::Time;
use g_core::*;

fn v3(c: V3) -> String { format!("vec3f({:?}, {:?}, {:?})", c[0], c[1], c[2]) }

/// What never changes in a film
pub fn head(stage: &dyn Stage, p: &Paints) -> String {
    let sky = stage.sky();
    let tools: String = Tool::ALL.iter().map(|t| format!("const T_{} = {}u; ", format!("{t:?}").to_uppercase(), *t as u8)).collect();
    format!("
const PAPER = {}; const INK = {}; const WASH = {}; const RED = {}; const SHELL = {};
const LIGHT = {}; const HOUR = {}; const SNOW = {};
{tools}
{}{COMMON}", v3(p.paper), v3(p.takes(p.ink)), v3(p.takes(p.wash)), v3(p.takes(p.red)), v3(SHELL), v3(sky.light),
        match sky.time { Time::Dawn => 0, Time::Day => 1, Time::Dusk => 2, Time::Night => 3 }, stage.cover() == arveni::model::Cover::Snow, g_render::shade::FOG)
}

const COMMON: &str = "
const RING = array<vec2f, 16>(vec2f(0.9808, 0.1951), vec2f(0.8315, 0.5556), vec2f(0.5556, 0.8315), vec2f(0.1951, 0.9808), vec2f(-0.1951, 0.9808), vec2f(-0.5556, 0.8315), vec2f(-0.8315, 0.5556), vec2f(-0.9808, 0.1951), vec2f(-0.9808, -0.1951), vec2f(-0.8315, -0.5556), vec2f(-0.5556, -0.8315), vec2f(-0.1951, -0.9808), vec2f(0.1951, -0.9808), vec2f(0.5556, -0.8315), vec2f(0.8315, -0.5556), vec2f(0.9808, -0.1951));
fn solid(who: vec2u) -> bool { return kindOf(who) >= ACTOR; }
// 1 where nothing nearer than `z` meters stands within `gap` pixels. Paper stays bare around whatever is in front.
fn room(p: vec2f, z: f32, who: u32, gap: f32) -> f32 {
  var open = 0.0;
  for (var i = 0; i < 16; i++) { let q = p + gap * RING[i]; let w = whoAt(q); open += select(1.0, 0.0, solid(w) && w.x != who && farAt(q) < z); }
  return smoothstep(11.5, 15.0, open);
}
// Hairs of a brush side by side, 0 to 1 and 0.5 on average: `q` from edge to edge of it, `run` along it in half widths, `half_` its half width in pixels.
// Hairs of five sizes, and those too thin for the picture fade away. None of them ever changes its place in the brush, so nothing crawls when it comes closer.
fn strands(q: f32, run: f32, seed: f32, half_: f32) -> f32 {
  var sum = 0.0; var all = 1e-3; let bend = q + 0.12 * (vnoise(vec2f(run * 0.22, seed * 31.0)) - 0.5);
  for (var i = 0; i < 5; i++) {
    let n = array<f32, 5>(4.0, 9.0, 21.0, 47.0, 105.0)[i]; let w = array<f32, 5>(0.36, 0.34, 0.32, 0.28, 0.2)[i] * smoothstep(1.0, 2.6, half_ / (n * F.px.x));
    sum += w * (vnoise(vec2f(bend * n + seed * 37.0, run * (0.2 + 0.09 * f32(i)) + f32(i) * 11.0 + seed * 91.0)) - 0.5); all += w * w;
  }
  return clamp(0.5 + sum / sqrt(all) * 1.05, 0.0, 1.0);
}
";

/// Washes. Red channel: ink. Green: the color of the hour. Blue: red. Alpha: how far it spreads into the paper.
pub const LAY: &str = "
@group(1) @binding(0) var table: texture_2d<f32>;
fn moment(i: i32) -> vec4f { return textureLoad(table, vec2i(i, 0), 0); }
fn row(who: vec2u) -> i32 { return 1 + i32(indexOf(who)) + select(0, i32(moment(0).w), kindOf(who) == PROP); }
fn thin(z: f32) -> f32 { let m = moment(0); return mix(0.95, 0.12, smoothstep(0.8 * m.x, 5.0 * m.x, z)) * (1.0 - fog(m.y, m.z, z)); }
// Sweeps of a wide wet brush, one over the other: each has one edge where it dried and one where it ran out. 1 on average.
fn laps(p: vec2f, much: f32) -> f32 {
  var d = 1.0 - 0.8 * much; for (var i = 0; i < 3; i++) { let n = fbm2(p * (0.8 + 0.5 * f32(i)) + f32(i) * 17.0 + 3.0); d += much * smoothstep(0.47, 0.5, n) * smoothstep(0.86, 0.5, n); }
  return d;
}
// From the eye through a pixel
fn sight(p: vec2f) -> vec3f { let q = vec2f(p.x * F.size.z * 2.0 - 1.0, 1.0 - p.y * F.size.w * 2.0); return normalize(F.ahead.xyz + (F.right.xyz * q.x * F.right.w + F.up.xyz * q.y) / F.ahead.w); }
// Where the sky begins: a wash that was there before anybody else, in the color of the hour or in ink
fn heaven(p: vec2f) -> vec2f {
  let k = F.px.x; let d = sight(p);
  let at = vec2f(atan2(d.x, -d.z), asin(d.y));
  // Sweeps run straight across the picture, as seen by the first camera of the shot, so they stay where they are when it moves on
  let flat_ = vec2f(at.x, clamp(d.y / max(d.x * moment(1).x + d.z * moment(1).y, 0.12), -4.0, 4.0)); let air = 1.0 - 0.6 * min(moment(0).y, 1.0);
  // How high a hand's width is in this picture. A long lens sees less of the sky, and should not see less paper.
  let hand = min(0.2 * F.size.y / F.px.y, 0.16); let streaks = laps(vec2f(flat_.x * select(0.45, 0.22, HOUR == 3), flat_.y * 1.8) / hand, select(0.2, 0.08, HOUR == 3)); let rag = fbm2(flat_ / hand * vec2f(1.6, 5.0) + 11.0);
  if (HOUR == 3) {
    // Nobody paints a moon. They wet the sky around it, darkest right beside it, and let that dry out into the paper long before it is everywhere.
    let off = acos(clamp(dot(d, LIGHT), -1.0, 1.0)); let rim = 0.05 + (5.0 + 3.0 * (fbm2(at / hand * 5.0) - 0.5)) * k / F.px.y;
    let around = smoothstep(rim, rim + 2.5 * k / F.px.y, off);
    let away = vec2f(at.x - atan2(LIGHT.x, -LIGHT.z), at.y - asin(LIGHT.y)) / (hand + 0.05);
    let reach = length(away * vec2f(0.3, select(0.62, 0.8, away.y < 0.0))) + 0.75 * (fbm2(flat_ / hand * vec2f(0.5, 1.7) + 23.0) - 0.5) + 0.25 * (rag - 0.5);
    let cloud = smoothstep(1.02, 0.86, reach) * (0.75 + 0.25 * smoothstep(0.9, 0.2, reach));
    // What the brush still had in it, further out
    let veil = 0.26 * smoothstep(0.5, 0.56, fbm2(flat_ / hand * vec2f(0.22, 1.2) + 5.0)) * smoothstep(0.2, 1.2, at.y / hand);
    return vec2f(0.0, streaks * around * max(cloud, veil) * smoothstep(-0.25, 0.25, at.y / hand) * air);
  }
  var out = vec2f(0.0);
  let high = at.y / hand;
  if (HOUR == 0 || HOUR == 2) {
    let way = atan2(LIGHT.x, -LIGHT.z); let side = (at.x - way) / (6.0 * hand);
    out.y = 0.5 * streaks * smoothstep(1.05, 0.1, high + 0.9 * (rag - 0.5)) * smoothstep(-0.5, 0.15, high + 0.5 * (rag - 0.5)) * exp(-side * side) * air;
  }
  // Snow is the paper itself. What shows it is a breath of ink right behind it.
  if (SNOW) { out.x = select(0.05, 0.1, HOUR == 1) * smoothstep(1.3, -0.2, high + 0.7 * (rag - 0.5)) * smoothstep(-0.5, 0.0, high) * air; }
  return out;
}
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = i.uv * F.size.xy; let k = F.px.x;
  var out = vec4f(0.0, 0.0, 0.0, 0.25); let here = whoAt(p);
  if (F.page.w < 0.5 && kindOf(here) < ACTOR) {
    if (kindOf(here) == NOBODY) { out = vec4f(heaven(p), 0.0, 0.25); }
    if (kindOf(here) == LAND) {
      // Wet at the ridge, gone a little below it
      var deep = 1.0; for (var j = 1; j <= 10; j++) { if (kindOf(whoAt(p - vec2f(0.0, f32(j) * 9.0 * k))) == NOBODY) { deep = (f32(j) - cell(vec2i(p))) * 0.1; break; } }
      let own = moment(4 + i32(indexOf(here)));
      let left = pow(1.0 - clamp(deep, 0.0, 1.0), 1.4) * (0.7 + 0.6 * fbm2(p * vec2f(0.008, 0.02) / k));
      out = vec4f(own.x * left, own.y * left, 0.0, mix(0.2, 1.0, smoothstep(0.0, 0.3, deep)));
    }
    if (out.r + out.g > 0.0) { let open = room(p, 1e9, 0u, 4.0 * k); out.r *= open; out.g *= open; }
  }
  // The wash of a body slips a little against its outline
  let near = select(whoAt(p + vec2f(4.0, -5.0) * k), here, kindOf(here) >= ACTOR);
  if (kindOf(near) >= ACTOR) {
    let own = textureLoad(table, vec2i(i32(patchOf(near)), row(near)), 0);
    let q = p + vec2f(4.0, -5.0) * k * clamp(own.y / 160.0, 0.0, 1.0) * f32(own.w < 3.0); let who = whoAt(q);
    if (kindOf(who) >= ACTOR) {
      let part = textureLoad(table, vec2i(i32(patchOf(who)), row(who)), 0); let z = farAt(q); let form = formAt(q);
      let kind = u32(part.w); let lit = fract(part.w) * 2.0; let seed = f32(who.x % 97u);
      let toward = -sight(q); let facing = abs(dot(form.xyz, toward));
      // A wide brush goes around the side that lies away from the light, from one end of that crescent to the other. `form.w` runs across it, `turn` along it.
      // So its hairs follow the shape, and the wash ends where the brush ran out and not where the light does.
      let u = normalize(toward - F.key.xyz * dot(toward, F.key.xyz) + vec3f(1e-4, 0.0, 0.0)); let turn = atan2(dot(form.xyz, cross(F.key.xyz, u)), dot(form.xyz, u));
      let at = placeAt(q).xy / part.z; let along = 0.8 * turn + 1.6 * at.y; let fine = smoothstep(50.0, 170.0, part.y);
      let hair = mix(0.5, vnoise(vec2f(form.w * 11.0 + 3.0 * at.x, along * 1.7) + seed) * 0.5 + vnoise(vec2f(form.w * 29.0 + 8.0 * at.x, along * 2.8) + seed * 3.0) * 0.5, mix(0.4, 1.0, fine)) - 0.5;
      let pool = fbm2(at * 1.6 + seed * 3.0) - 0.5; let drier = 0.25 + 0.6 * smoothstep(-0.9, 1.5, along + 3.0 * pool);
      let first = smoothstep(0.08, -0.08, form.w - 0.1 - drier * hair - 0.35 * pool);
      let second = smoothstep(0.06, -0.06, form.w + 0.3 + 1.1 * drier * hair + 0.5 * pool);
      // A dark body is one flat wash all over, only that the brush doesn't quite reach its edge toward the light. Everybody else is paper there.
      let open = smoothstep(0.28, 0.45, form.w) * smoothstep(0.06, -0.06, facing - 0.36 - 0.9 * drier * hair - 0.5 * pool);
      var d = part.x * max(first * 0.74 + second * 0.34, lit * (1.0 - open) * (0.84 + 0.2 * second)) * (1.0 + 0.5 * (fbm2(at * 2.6 + seed + 20.0) - 0.5) + 0.35 * hair * fine);
      // Below a stroke that points at us everything is as dark as the stroke
      if (kind > 2u) { d = part.x; }
      // What we see from the side would only leave crumbs along the outline
      d *= thin(z) * f32(kind > 0u) * smoothstep(0.05, 0.16, facing);
      d *= room(q, z - 0.02 - 0.03 * z, who.x, clamp(0.05 * part.y, 1.5, 6.0) * k);
      if (d > 0.0) { out.a = mix(0.16, 0.7, smoothstep(0.5, 0.72, vnoise(at * 2.7 + seed + 50.0)) * (1.0 - lit)); }
      if (kind == 2u || kind == 4u) { out.b = d * 1.6; } else { out.r = max(out.r, d); }
    }
  }
  return out;
}";

/// Strokes. Red channel: ink. Green: red. Alpha: how much they cover. Blue: how much of that leaves the washes below as they are.
pub const BRUSH: &str = "
@group(1) @binding(0) var wet: texture_2d<f32>;
@fragment fn fs(s: Stroke) -> @location(0) vec4f {
  let tool = u32(s.ink.a * 255.0 + 0.5); let p = s.at.xy; let z = select(s.at.z, 1e9, s.at.z <= 0.0); let here = whoAt(p); let k = F.px.x;
  if (here.x != s.who && (kindOf(here) == GROUND || kindOf(here) == LAND) && F.page.w < 0.5 && farAt(p) < z - 0.25 - 0.05 * z) { discard; }
  let q = across(s); let half_ = max(s.off.y, 0.5); var d = s.ink.r; var c = cover(s); let wide = smoothstep(2.0, 9.0, half_ / k); var under = 0.0;
  switch (tool) {
    case T_LINE: { c = dry(s, 6.0); }
    case T_LIMB: {
      // Flat where the brush was wet, with a bundle of its hairs that holds more ink, and where it runs dry the paper shows between them
      let hair = strands(q, s.place.y, s.more.x, half_); let t = q * s.more.y;
      let bundle = smoothstep(-0.12, 0.12, t - 0.25 + 0.9 * (hair - 0.5)) * abs(s.more.y);
      d *= (0.62 + 0.38 * smoothstep(0.1, 0.8, s.load)) * (1.0 + wide * (0.2 * bundle + 0.26 * (hair - 0.5) + 0.16 * smoothstep(0.84, 0.97, abs(q))));
      c *= mix(1.0, smoothstep(-0.05, 0.05, 1.35 * s.load - 0.1 * q * q + 0.12 * t - 0.4 * beyond(s) / half_ - hair), wide);
    }
    case T_BARK: { let hair = strands(q * 1.6, s.place.y * 0.8, s.more.x, half_ * 1.6); c *= smoothstep(-0.05, 0.05, s.load + 0.16 * q * s.more.y - 0.14 * q * q - hair) * smoothstep(0.0, 0.2, s.load); d *= 0.85 + 0.3 * hair; }
    case T_BLANK: { d = 0.0; }
    // Only what was painted before goes away, and the wash of whoever stands behind. The sky stays.
    case T_WIPE: { d = 0.0; under = f32(kindOf(here) < ACTOR); }
    case T_SKIN: { d = max(d, textureSampleLevel(wet, soft, p * F.size.zw, 0.0).r); }
    case T_DAB: {
      // Pressed down wet: no two edges alike, darker where the water stood last
      let at = vec2f(s.off.x, s.run.x) / half_; let rag = fbm2(at * 0.9 + s.more.x * 60.0) - 0.5; let to = length(vec2f(q, beyond(s) / half_)) + 0.75 * rag * wide;
      let edge = mix(1.2 / half_, 0.3, s.more.y); c = min(c * 4.0, 1.0) * smoothstep(1.0, 1.0 - edge, to + 0.12 * wide);
      d *= s.load * mix(1.0, 0.78 + 0.5 * smoothstep(0.55, 0.9, to) + 0.5 * rag, wide); c *= mix(0.82, 0.6, s.more.y);
      // Plain water with a little ink in it lies on top of a wash and doesn't take it away
      under = s.more.y;
    }
    case T_DRY: { let b = bristles(s, 26.0); c *= mix(0.8, smoothstep(-0.06, 0.06, s.load + 0.1 - 0.1 * q * q - 0.3 * beyond(s) / half_ - b), smoothstep(1.0, 4.0, half_ / k)); }
    case T_LETTER: {
      // Letters are written downward, so that is how the hairs run, and further down there is less on the brush
      let turn = (fract(s.more.x) - 0.5) * 6.2832; let seed = floor(s.more.x); let at = vec2f(s.place.x * cos(turn) - s.place.y * sin(turn), s.place.x * sin(turn) + s.place.y * cos(turn)) / k;
      let hair = 0.5 * vnoise((at + vec2f(0.12 * at.y, 0.0)) * vec2f(0.36, 0.035) + seed) + 0.5 * vnoise((at + vec2f(0.12 * at.y, 0.0)) * vec2f(0.9, 0.06) + seed * 3.0);
      c *= smoothstep(-0.08, 0.08, s.more.y - hair); d *= 0.9 + 0.2 * vnoise(at * 0.05 + seed);
    }
    case T_SEAL: { let grit = vnoise(s.place / k * 0.35); let worn = vnoise(s.place / k * 0.09 + 9.0); c *= smoothstep(0.1, 0.22, grit * 0.5 + worn * 0.62); d *= 0.88 + 0.2 * worn; }
    default: {}
  }
  // Where a limb is sunk into something else, its end must not come out on the other side. The brush was lifted there.
  if (tool == T_LIMB && half_ > 1.5 && s.who >= (ACTOR << 28u)) {
    var own = 2.0 * f32(here.x == s.who);
    for (var i = 0; i < 16; i++) { own += f32(whoAt(p + max(2.0 * k, 0.3 * half_) * RING[i]).x == s.who); }
    c *= smoothstep(1.0, 5.0, own);
  }
  c *= room(p, z, s.who, s.ink.b * 16.0 * k);
  if (c <= 0.0) { discard; }
  d = clamp(d, 0.0, 1.0);
  return vec4f(select(vec2f(d, 0.0), vec2f(0.0, d), s.ink.g > 0.5), under, 1.0) * c;
}";

/// Everything onto the paper
pub const PRINT: &str = "
@group(1) @binding(0) var wet: texture_2d<f32>;
@group(1) @binding(1) var strokes: texture_2d<f32>;
fn soaked(p: vec2f) -> vec3f { return textureSampleLevel(wet, soft, p * F.size.zw, 0.0).rgb; }
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = i.pos.xy; let k = F.px.x; let at = p / k; let grain = fibers(at);
  // Water creeps along the fibers
  let q = p + ((vec2f(vnoise(at * 0.035), vnoise(at * 0.035 + 40.0)) - 0.5) * 9.0 + (grain - 0.5) * 1.4) * k;
  let e = 2.5 * k; let gx = soaked(q + vec2f(e, 0.0)) - soaked(q - vec2f(e, 0.0)); let gy = soaked(q + vec2f(0.0, e)) - soaked(q - vec2f(0.0, e));
  // Pigment gathers where a wash ends
  var w = soaked(q); w *= 1.0 + 0.6 * clamp((abs(gx) + abs(gy)) / max(w, vec3f(0.05)), vec3f(0.0), vec3f(1.0));
  w *= 0.92 + 0.16 * grain;
  let s = textureLoad(strokes, vec2i(p), 0);
  let left = 1.0 - s.a + s.b; let ink = w.r * left + s.r * (0.96 + 0.08 * grain); let red = w.b * left + s.g; let tint = w.g * left;
  var paper = PAPER; if (F.page.w > 0.5) { paper = F.page.rgb; }
  // On something dark whoever is painted brings their own paper, a little larger than they are
  if (F.page.w > 0.5 && F.real.w < 0.5) {
    var near = 0.0;
    for (var j = 0; j < 16; j++) { let a = f32(j) * 0.3927; let r = select(1.6, 3.4, j % 2 == 0) * k; near += f32(kindOf(whoAt(p + r * vec2f(cos(a), sin(a)))) >= ACTOR); }
    paper = mix(paper, SHELL, smoothstep(1.0, 5.0, near));
  }
  if (F.page.w < 1.5) { paper *= 1.0 + 0.036 * (grain - 0.5) + 0.02 * (vnoise(at * 0.004) - 0.5); }
  return vec4f(paper * exp(-min(ink, 1.05) * INK - tint * WASH - red * RED), 1.0);
}";
