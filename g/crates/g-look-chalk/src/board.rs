//! The board: slate with a tooth that holds chalk, two wide wipes for each shot, and what they left of everything drawn before.
use g_core::*;
use g_draw::*;
use g_render::gpu::*;
use wgpu::*;

/// The grain of the slate, which decides where chalk sticks. It belongs to the picture and never moves.
/// Red: how hard a stick has to press to leave something here, evenly spread from 0 to 1. Green: wide faint patches. Blue: a coarser grain, for broad strokes.
pub const TOOTH: &str = "
fn even(n: f32, wide: f32) -> f32 { return 1.0 / (1.0 + exp((0.5 - n) * wide)); }
@fragment fn fs(i: Full) -> @location(0) vec4f {
  // No finer than the pixels of a small picture can show
  let p = i.pos.xy / max(F.px.x, 0.62); let q = mat2x2f(0.8, 0.6, -0.6, 0.8) * p;
  let fine = 0.46 * vnoise(p / 1.7) + 0.34 * vnoise(q / 2.6 + 40.0) + 0.2 * vnoise(p / 6.0 + 9.0);
  let rough = 0.5 * vnoise(q / 3.2 + 80.0) + 0.3 * vnoise(p / 2.0 + 21.0) + 0.2 * vnoise(p / 13.0);
  return vec4f(even(fine, 11.0), fbm2(p / 260.0 + 3.0), even(rough, 10.0), 1.0);
}";

/// What a drawing needs to know about its board, as rows of four numbers
pub const NOTES: u32 = 8;
const HEAD: &str = "
@group(1) @binding(0) var notes: texture_2d<f32>;
@group(1) @binding(1) var toothMap: texture_2d<f32>;
@group(1) @binding(2) var oldMap: texture_2d<f32>;
@group(1) @binding(3) var lastMap: texture_2d<f32>;
fn note(i: i32) -> vec4f { return textureLoad(notes, vec2i(i, 0), 0); }
fn read(t: texture_2d<f32>, p: vec2f) -> vec4f { return textureSampleLevel(t, soft, p * F.px.x * F.size.zw, 0.0); }
struct Wipe { across: f32, wide: f32, way: vec2f, done: f32 };
// A wide cloth that crosses the picture in a flat bow. `across` is -1 to 1 inside of it.
fn wipe(p: vec2f, i: i32) -> Wipe {
  let a = note(2 + 2 * i); let b = note(3 + 2 * i); let mid = 0.5 * F.size.x / F.px.x; let x = (p.x - mid) / 960.0;
  let tilt = a.y + 2.0 * a.z * x; let way = normalize(vec2f(1.0, tilt));
  let off = (p.y - (a.x + 960.0 * (a.y * x + a.z * x * x))) * way.x;
  let ragged = 90.0 * vnoise(vec2f(off * 0.03, b.y)) + 26.0 * vnoise(vec2f(off * 0.21, b.y + 7.0)) - 25.0 * abs(off) / a.w;
  let gone = select(2.0 * mid - p.x, p.x, b.z > 0.0) + ragged;
  return Wipe(off / a.w, a.w, way, smoothstep(0.0, 26.0, b.x * (2.0 * mid + 160.0) - gone) * smoothstep(1.02, 0.985, abs(off / a.w)));
}
fn fog(amount: f32, clear: f32, dist: f32) -> f32 {
  if (amount <= 0.0) { return 0.0; }
  let deep = max(dist - clear, 0.0); return 1.0 - exp(-0.02 * exp(2.3 * amount) * deep * deep / max(deep + 0.4 * clear, 1e-6));
}
";
/// Alpha says how much of the new drawing there is: nothing yet where the cloth hasn't been
const BOARD: &str = "
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = i.pos.xy / F.px.x; let tooth = textureLoad(toothMap, vec2i(i.pos.xy), 0); let first = note(0); let chalk = note(1).rgb;
  if (F.page.w > 1.5) { let o = read(oldMap, p); return vec4f(F.page.rgb * (1.0 - o.a) + o.rgb, 1.0); }
  var c = vec3f(note(6).rgb); let light = note(6).w;
  // Slate is never one color
  c *= 1.0 + 0.1 * (tooth.g - 0.5) + 0.05 * (tooth.r - 0.5);
  var way = vec2f(1.0, 0.0); var done = 0.0; var dust = 0.012 * tooth.b; var inside = 0.0;
  for (var k = 0; k < 2; k++) {
    let w = wipe(p, k); let off = w.across * w.wide; let seed = note(3 + 2 * k).y;
    let along = dot(p, w.way);
    // The threads of the cloth: wide pale ones and many fine ones, which come and go along the way
    let wide = vnoise(vec2f(off * 0.021 + seed, along * 0.0011)); let thin = vnoise(vec2f(off * 0.17 + seed, along * 0.0021)); let hair = vnoise(vec2f(off * 0.62 + seed, along * 0.004));
    let rim = smoothstep(0.93, 0.99, abs(w.across)) * vnoise(vec2f(along * 0.012, seed));
    let left = 0.006 + 0.05 * wide * wide + 0.05 * pow(thin, 3.0) + 0.035 * pow(hair, 3.0) + 0.07 * rim;
    dust = mix(dust, left * (0.55 + 0.9 * tooth.b), w.done); way = normalize(mix(way, w.way, w.done)); inside = mix(inside, 1.0, w.done); done = max(done, w.done);
  }
  let over = first.x; let fresh = max(done, over);
  if (first.y > 0.5) {
    // What the cloth has crossed is smeared along its way. Where it never came, the old lines are only a little paler.
    let ink = textureLoad(lastMap, vec2i(i.pos.xy), 0).rgb - c; var smear = vec3f(0.0);
    // Each thread of the cloth pulls the chalk its own way
    let thread = vnoise(vec2f(dot(p, vec2f(-way.y, way.x)) * 0.33, 5.0)); var all = 0.0;
    for (var k = 0; k < 28; k++) { let s = (f32(k) + tooth.b) / 28.0; let w = 1.0 - s; let q = p - way * (s * (90.0 + 190.0 * thread) - 30.0); smear += read(lastMap, q).rgb * w; all += w; }
    smear = smear / all - c;
    c += mix(ink * mix(1.0, 0.16, over), 0.34 * smear * (0.4 + 1.1 * thread) + 0.03 * ink, inside) ;
  }
  c = mix(c, chalk, clamp(dust * light, 0.0, 1.0));
  // The last poses, rubbed out with a finger: the chalk stays in the pores
  let old = (read(oldMap, p) * 2.0 + read(oldMap, p + way * 3.0) + read(oldMap, p - way * 3.0)) * 0.25 * (0.55 + 0.9 * (1.0 - tooth.r));
  c = c * (1.0 - old.a) + old.rgb;
  // Fog is chalk dust under the palm of a hand
  if (first.z > 0.0) {
    let to = F.ahead.xyz + F.right.xyz * (i.uv.x * 2.0 - 1.0) * F.right.w / F.ahead.w + F.up.xyz * (1.0 - i.uv.y * 2.0) / F.ahead.w; let long = length(to);
    let at = i.pos.xy + (vec2f(vnoise(p * 0.11), vnoise(p * 0.11 + 50.0)) - 0.5) * 9.0 * F.px.x; let who = whoAt(at);
    let far = select(farAt(at) * long, 12.0 / max(to.y / long, 0.001), kindOf(who) == NOBODY);
    let rubbed = vnoise(vec2f(p.x * 0.0021, p.y * 0.03)) * 0.5 + vnoise(vec2f(p.x * 0.006 + 9.0, p.y * 0.12)) * 0.3 + 0.2 * tooth.b;
    c = mix(c, chalk, fog(first.z, first.w, far) * (0.07 + 0.24 * rubbed) * light);
  }
  return vec4f(c, fresh);
}";
/// Old lines, before they are rubbed out
pub const OLD: &str = "@fragment fn fs(s: Stroke) -> @location(0) vec4f { return vec4f(s.ink.rgb, 1.0) * s.ink.a * cover(s) * min(s.load * 1.2, 1.0); }";

/// How a stick is held, or what else touches the board. The second number of a [`Nib`].
pub const LINE: f64 = 0.0;
/// Lying on its side, for broad pale strokes
pub const SIDE: f64 = 1.0;
/// A finger that takes everything away again
pub const WIPE: f64 = 2.0;
/// Pressed hard, for shapes that are filled
pub const SOLID: f64 = 3.0;
pub const CHALK: &str = "
@group(1) @binding(0) var toothMap: texture_2d<f32>;
@group(1) @binding(1) var boardMap: texture_2d<f32>;
// Thin wood that no line shows hides nothing
fn inFront(p: vec2f, who: u32, z: f32) -> bool {
  let w = whoAt(p).x; if (w >> 16u == who >> 16u || farAt(p) > z - 0.05) { return false; }
  if (kindOf(whoAt(p)) != TREE || (w & 65535u) != 0u) { return true; }
  let d = 5.0 * F.px.x; return whoAt(p + vec2f(d, 0.0)).x == w && whoAt(p - vec2f(d, 0.0)).x == w && whoAt(p + vec2f(0.0, d)).x == w && whoAt(p - vec2f(0.0, d)).x == w;
}
@fragment fn fs(s: Stroke) -> @location(0) vec4f {
  let at = vec2i(s.at.xy); let tooth = textureLoad(toothMap, at, 0); let under = textureLoad(boardMap, at, 0); let k = F.px.x; let how = s.more.y;
  if (how > 1.5 && how < 2.5) { return vec4f(under.rgb, 1.0) * cover(s) * s.ink.a; }
  let off = s.off.x / k; let side = across(s);
  // The edge of a stick crumbles, and grooves run along the way it is drawn
  let crumble = (0.7 * tooth.b + 0.3 * tooth.r - 0.5) * min(2.6 * k, s.off.y * 0.9);
  let groove = vnoise(vec2f(off * 0.55 + s.more.x * 17.0, s.place.x * 0.022)) - 0.5;
  var there = clamp(max(s.off.y, 0.5) + crumble - length(vec2f(s.off.x, beyond(s))) + 0.5, 0.0, 1.0) * min(s.off.y * 2.0, 1.0);
  var press = s.load + 0.36 * groove - 0.22 * pow(abs(side), 4.0); var grain = 0.0;
  if (how > 2.5) { there = cover(s); press = 0.84; }
  if (how > 0.5 && how < 1.5) {
    // Only the highest grains touch a stick that lies flat, and more so toward one of its edges
    let wide = vnoise(vec2f(off * 0.16 + s.more.x * 31.0, s.place.x * 0.006)) - 0.5;
    press = s.load + 0.34 * wide + 0.12 * groove + 0.1 * side; there *= smoothstep(1.0, 0.86, abs(side));
    // A finger has gone around whatever stands in front
    let room = (4.0 + 6.0 * vnoise(s.at.xy / k * 0.05)) * k;
    for (var i = 0; i < 9; i++) { let a = f32(i) * 0.7854; let q = s.at.xy + vec2f(cos(a), sin(a)) * select(room, 0.0, i == 8); if (inFront(q, s.who, s.at.z)) { there *= 0.55; } }
    grain = smoothstep(tooth.b - 0.22, tooth.b + 0.22, press) * 0.85;
  } else { grain = smoothstep(tooth.r - 0.17, tooth.r + 0.17, press); }
  return vec4f(s.ink.rgb, 1.0) * (s.ink.a * there * grain * under.a);
}";

/// The board of one film, and what lies on it
pub struct Board { notes: Tex, pub old: Canvas, pub last: Canvas, pub under: Canvas, lay: Step, /** the empty board as the start of a picture */ pub same: Step }
const SAME: &str = "@group(1) @binding(0) var was: texture_2d<f32>; @fragment fn fs(i: Full) -> @location(0) vec4f { return vec4f(textureLoad(was, vec2i(i.pos.xy), 0).rgb, 1.0); }";
impl Board {
    pub fn new(facts: &Facts, tooth: &Canvas) -> Board {
        let gpu = facts.gpu;
        let notes = gpu.texture(NOTES, 1, TextureFormat::Rgba32Float, TexOpts { usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING, ..TexOpts::default() });
        let picture = |format| Canvas::new(gpu, gpu.width, gpu.height, format, 1);
        let (old, last, under) = (picture(TextureFormat::Rgba8Unorm), picture(TextureFormat::Rgba8Unorm), picture(TextureFormat::Rgba8Unorm));
        let lay = facts.step(Shape::Full, &(HEAD.to_owned() + BOARD), &under, None, &[&notes, &tooth.tex, &old.tex, &last.tex]);
        let same = facts.step(Shape::Full, SAME, &under, None, &[&under.tex]);
        Board { notes, old, last, under, lay, same }
    }
    /// Lay the empty board. `cut` counts frames since the shot began, `clear` is [`State::clear`]. `last` says whether there was a drawing before it.
    pub fn lay(&self, facts: &Facts, enc: &mut CommandEncoder, slate: V3, chalk: V3, state: &State, cut: f64, last: bool) {
        let (gpu, seed) = (facts.gpu, state.shot as i64);
        let r = |j: i64| hash(seed * 31 + 7, j);
        // One wipe to the right over the upper half, and one back over the lower half
        let wipe = |i: i64| [250.0 + 535.0 * i as f64 + 50.0 * (r(i) - 0.5), 0.12 * (r(i + 2) - 0.5), 0.09 * (r(i + 4) - 0.5), 262.0 + 34.0 * r(i + 6)];
        let gone = [(cut + 1.2) / 2.6, (cut - 1.0) / 3.2].map(|g| if last { clamp01(g) } else { 1.0 });
        let light = if slate[0] * 0.3 + slate[1] * 0.59 + slate[2] * 0.11 > 0.5 { 0.55 } else { 1.0 };
        let rows: [[f64; 4]; NOTES as usize] = [
            [smooth(4.0, 5.0, cut).max(!last as u8 as f64), last as u8 as f64, facts.stage.film().place.fog, state.clear], [chalk[0], chalk[1], chalk[2], 0.0],
            wipe(0), [gone[0], 11.0 * r(8), 1.0, 0.0], wipe(1), [gone[1], 11.0 * r(9) + 20.0, -1.0, 0.0], [slate[0], slate[1], slate[2], light], [0.0; 4],
        ];
        let data: Vec<f32> = rows.iter().flatten().map(|x| *x as f32).collect();
        gpu.queue.write_texture(self.notes.texture.as_image_copy(), bytemuck::cast_slice(&data), TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(NOTES * 16), rows_per_image: None }, Extent3d { width: NOTES, height: 1, depth_or_array_layers: 1 });
        self.lay.fill(&mut self.under.begin(enc, Some([0.0; 4])));
    }
}
