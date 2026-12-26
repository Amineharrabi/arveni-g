// Gouache: the picture is built from brush strokes and nothing else.
// Every stroke is anchored to a point on something in the world, so when the oak
// sways its paint sways with it instead of crawling across the screen.
import { rng, noise, fbm, add, sub, mul, mad, norm, cross, dot, mix, mix3, clamp, smooth, hash, onPatch, depthOf, hex, TAU } from '../core.js';
import { SEA_LEVEL } from '../world/land.js';
import { FULLSCREEN, MAT, OVER, SCENE } from '../gpu.js';
import { CLAY, SKY, CLAY_WGSL, ramps, worldPass } from './clay.js';

export const motion = { stiffness: 150, damping: 11, exaggerate: 1.1 };

const PALETTE = { ...CLAY, shadow: '#2a2a5e', light: '#ffd382', base: { ...CLAY.base, bark: '#7d4b3c', headland: '#83709f' } };
const MIXED = {
  grass: ['#1c3047', '#285350', '#4f7a42', '#8f9847', '#e2b763'],
  leaf: ['#1b2c45', '#27504c', '#4d7a3c', '#a59a3c', '#f6cc5c'],
};

// ----------------------------------------------------------------- brushes
const LAYERS = 16, BW = 256, BH = 64;
function brushTexel(layer, x, y) { // x along the stroke 0..1, y across -1..1
  const s = layer * 13.1, ay = Math.abs(y);
  const hair = 0.5 + 0.5 * (noise(y * 11 + s, x * 1.3 + s) * 0.65 + noise(y * 27 + s, x * 2.6) * 0.45);
  let a, h;
  if (layer < 10) { // flat bristle brush, runs dry toward the end
    const from = 0.05 + 0.05 * noise(y * 5, s), to = 0.95 - 0.2 * Math.abs(noise(y * 7, s + 5));
    a = smooth(from - 0.035, from + 0.025, x) * (1 - smooth(to - 0.09, to + 0.03, x)) * (1 - smooth(0.8, 0.98, ay + 0.1 * noise(x * 6, s)));
    a *= smooth(-0.02, 0.2, hair + 0.42 - x * (0.35 + 0.05 * (layer % 5)));
    h = hair * 0.8 + 0.32 * smooth(0.55, 0.86, ay) + 0.25 * (1 - smooth(0, 0.14, x));
  } else if (layer < 13) { // rigger: one flick from thick to thin
    const w = 0.92 * (1 - x) ** 0.75 * smooth(-0.02, 0.1, x);
    a = 1 - smooth(w * 0.72, w + 0.04, ay); h = 0.4 + 0.5 * hair;
  } else { // filbert dab for leaves
    const w = Math.sqrt(Math.max(0, 1 - (x * 2 - 1) ** 2)) * (0.98 - 0.35 * x) + 0.09 * noise(x * 7 + s, y * 3);
    a = (1 - smooth(w * 0.76, w + 0.05, ay)) * smooth(0.0, 0.05, x) * smooth(0, 0.22, hair + 0.3 - 0.25 * x);
    h = hair * 0.7 + 0.45 * smooth(w * 0.4, w * 0.8, ay);
  }
  return [clamp(a), clamp(h)];
}
function makeBrushes(gpu) {
  const mips = 7, tex = gpu.texture(BW, BH, 'rg8unorm', { layers: LAYERS, mips });
  for (let l = 0; l < LAYERS; l++) {
    let w = BW, h = BH, img = new Float32Array(w * h * 2);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) img.set(brushTexel(l, (x + 0.5) / w, ((y + 0.5) / h) * 2 - 1), (y * w + x) * 2);
    for (let m = 0; m < mips; m++) {
      gpu.device.queue.writeTexture({ texture: tex, mipLevel: m, origin: [0, 0, l] }, Uint8Array.from(img, (v) => v * 255), { bytesPerRow: w * 2 }, [w, h]);
      const nw = Math.max(1, w >> 1), nh = Math.max(1, h >> 1), next = new Float32Array(nw * nh * 2);
      for (let y = 0; y < nh; y++) for (let x = 0; x < nw; x++) for (let c = 0; c < 2; c++) {
        const at = (i, j) => img[(Math.min(h - 1, j) * w + Math.min(w - 1, i)) * 2 + c];
        next[(y * nw + x) * 2 + c] = (at(x * 2, y * 2) + at(x * 2 + 1, y * 2) + at(x * 2, y * 2 + 1) + at(x * 2 + 1, y * 2 + 1)) / 4;
      }
      img = next; w = nw; h = nh;
    }
  }
  return tex;
}

// ----------------------------------------------------------------- strokes
const F = 16, BIG = 100000;
class Strokes {
  constructor(n) { this.a = new Float32Array(n * F); this.k = new Float64Array(n); this.b = new Float32Array(n * F); this.n = 0; this.max = n; }
  // Higher key = further away = painted sooner
  put(key, p, mat, dir, length, n, width, seed, tone = 0, alpha = 1, brush = seed * 10) {
    if (this.n >= this.max) throw new Error('Gouache ran out of paint: raise the stroke limit.');
    const a = this.a; let i = this.n * F;
    a[i++] = p[0]; a[i++] = p[1]; a[i++] = p[2]; a[i++] = mat; a[i++] = dir[0]; a[i++] = dir[1]; a[i++] = dir[2]; a[i++] = length;
    a[i++] = n[0]; a[i++] = n[1]; a[i++] = n[2]; a[i++] = width; a[i++] = seed; a[i++] = tone; a[i++] = alpha; a[i] = Math.floor(brush);
    this.k[this.n] = Math.round((BIG - key) * 256) * 262144 + this.n; this.n++;
  }
  sorted(...splits) {
    const k = this.k.subarray(0, this.n).sort(), limits = splits.map((s) => Math.round((BIG - s) * 256) * 262144), cut = splits.map(() => this.n);
    for (let i = 0; i < this.n; i++) {
      for (let j = 0; j < cut.length; j++) if (cut[j] === this.n && k[i] > limits[j]) cut[j] = i;
      const from = (k[i] % 262144) * F; this.b.set(this.a.subarray(from, from + F), i * F);
    }
    return { data: this.b.subarray(0, this.n * F), cut };
  }
}

const LAYOUT = { arrayStride: F * 4, stepMode: 'instance', attributes: [0, 1, 2, 3].map((i) => ({ shaderLocation: i, offset: i * 16, format: 'float32x4' })) };
const PAINT = SCENE + SKY + CLAY_WGSL.match(/fn seaColor[\s\S]*?\n}/)[0] + /* wgsl */`
struct Clouds { n: vec4f, c: array<vec4f, 12> };
@group(0) @binding(4) var brushes: texture_2d_array<f32>;
@group(0) @binding(5) var brushSampler: sampler;
@group(0) @binding(6) var solidDepth: texture_depth_2d;
@group(0) @binding(7) var<uniform> clouds: Clouds;
struct P { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) color: vec3f, @location(2) @interpolate(flat) brush: i32, @location(3) @interpolate(flat) alpha: f32, @location(4) @interpolate(flat) grad: f32 };

fn cloudy(c0: vec3f, d: vec3f) -> vec3f {
  var c = c0; let az = atan2(d.x, -d.z); let el = asin(d.y);
  for (var i = 0; i < i32(clouds.n.x); i++) {
    let k = clouds.c[i]; let q = vec2f((az - k.x) / k.z, (el - k.y) / k.w);
    let body = 1.0 - q.x * q.x - q.y * q.y * select(0.55, 2.2, q.y < 0.0) + (fbm2(vec2f(az * 13.0 + k.x * 40.0, el * 46.0)) - 0.5) * 1.5;
    let a = smoothstep(0.05, 0.75, body);
    let sunward = exp(-abs(az - atan2(S.sun.x, -S.sun.z)) * 1.6);
    let tint = mix(vec3f(0.56, 0.42, 0.62), mix(vec3f(0.98, 0.62, 0.5), vec3f(1.0, 0.86, 0.6), sunward), smoothstep(0.55, -0.75, q.y));
    c = mix(c, tint, a * 0.82);
  }
  return c;
}
fn linearDepth(z: f32) -> f32 { return 0.1 * 4000.0 / (4000.0 - z * 3999.9); }

@vertex fn vs(@builtin(vertex_index) v: u32, @location(0) a: vec4f, @location(1) b: vec4f, @location(2) c: vec4f, @location(3) e: vec4f) -> P {
  var o: P; o.pos = vec4f(2.0, 2.0, 2.0, 1.0);
  let mat = a.w; let sky = mat < -0.5; let p = select(a.xyz, S.eye.xyz + a.xyz * 1500.0, sky);
  let c0 = S.vp * vec4f(p, 1.0);
  if (c0.w < 0.25) { return o; }
  let half_ = S.size.xy * 0.5; let s0 = c0.xy / c0.w * half_;
  if (any(abs(s0) > half_ * 1.35)) { return o; }
  let view = normalize(S.eye.xyz - p); let n = c.xyz;
  let solid = mat > 2.5 && mat < 14.5;
  if (((solid && mat != ${MAT.felt}.0) || mat == ${MAT.bark}.0 || mat == ${MAT.grass}.0) && dot(n, view) < -0.12) { return o; }
  if (solid) {
    let px = vec2i(clamp(vec2f(s0.x + half_.x, half_.y - s0.y), vec2f(0.0), S.size.xy - 1.0));
    if (linearDepth(textureLoad(solidDepth, px, 0)) < c0.w - 0.05) { return o; }
  }
  let step_ = select(0.04, 1.0, c0.w > 60.0);
  let c1 = S.vp * vec4f(p + b.xyz * step_, 1.0); var d = c1.xy / c1.w * half_ - s0;
  let perMeter = S.sun.w * half_.y / c0.w; let seen = length(d) / (perMeter * step_);
  if (length(d) < 0.0001) { d = vec2f(1.0, 0.0); }
  d = normalize(d);
  let wob = (hash1(e.x * 91.0 + S.extra.x) - 0.5) * 0.11; d = vec2f(d.x * cos(wob) - d.y * sin(wob), d.x * sin(wob) + d.y * cos(wob));
  let q = vec2f(f32(v == 1u || v == 2u || v == 4u), f32(v == 2u || v == 4u || v == 5u));
  let L = max(b.w * perMeter * clamp(seen, 0.42, 1.0), 2.2 * S.extra.y); let W = max(c.w * perMeter, 1.5 * S.extra.y);
  let at = s0 + d * (q.x - 0.5) * L + vec2f(-d.y, d.x) * (q.y - 0.5) * W;
  o.pos = vec4f(at / half_, 0.5, 1.0); o.uv = q;

  var col: vec3f; o.grad = 0.0;
  if (sky) { col = cloudy(skyColor(a.xyz), a.xyz); }
  else if (mat == ${MAT.sea}.0) { col = seaColor(normalize(p - S.eye.xyz)); if (e.y > 0.5) { col = vec3f(1.0, 0.87, 0.58); } }
  else if (mat == ${MAT.title}.0) { col = ramp(mat, 0.62 + e.y); }
  else {
    let l = lightAt(p, n, mat, select(1.6, 3.0, mat < 1.5)) + e.y;
    col = haze(ramp(mat, l), p);
  }
  if (e.w > 9.5 && e.w < 12.5) { o.grad = 1.0; }
  let h = vec3f(hash1(e.x * 17.0), hash1(e.x * 29.0 + 1.0), hash1(e.x * 43.0 + 2.0)) - 0.5;
  let loose = select(select(1.0, 0.6, solid), 0.45, sky || mat == ${MAT.sea}.0);
  col *= 1.0 + h.x * 0.17 * loose; col += vec3f(h.y * 0.075, h.z * 0.03, -h.y * 0.06) * loose;
  o.color = col; o.brush = i32(e.w); o.alpha = e.z;
  return o;
}
struct Paint { @location(0) color: vec4f, @location(1) body: vec4f };
@fragment fn fs(i: P) -> Paint {
  let t = textureSample(brushes, brushSampler, i.uv, i.brush); let a = t.r * i.alpha;
  if (a < 0.004) { discard; }
  var c = i.color * (0.9 + 0.2 * t.g); c *= mix(1.0, 0.74 + 0.5 * i.uv.x, i.grad);
  return Paint(vec4f(c * a, a), vec4f(t.g * a, 0.0, 0.0, a));
}`;

const FINISH = FULLSCREEN + /* wgsl */`
@group(0) @binding(0) var a: texture_2d<f32>;
@group(0) @binding(1) var b: texture_2d<f32>;
@group(0) @binding(2) var s: sampler;
@group(0) @binding(3) var<uniform> u: vec4f; // pose, scale, width, height
fn h2(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
fn vn(p: vec2f) -> f32 { let i = floor(p); let f = fract(p); let w = f * f * (3.0 - 2.0 * f);
  return mix(mix(h2(i), h2(i + vec2f(1, 0)), w.x), mix(h2(i + vec2f(0, 1)), h2(i + vec2f(1, 1)), w.x), w.y); }

// A loose wash of the scene goes down first, so gaps between strokes show color, not canvas
@fragment fn wash(i: Full) -> @location(0) vec4f {
  let w = vec2f(vn(i.pos.xy / (34.0 * u.y)), vn(i.pos.xy / (34.0 * u.y) + 9.0)) - 0.5; var c = vec3f(0.0);
  for (var k = 0; k < 12; k++) { let t = f32(k) * 2.4; let r = sqrt(f32(k) / 12.0) * 13.0 * u.y; c += textureSampleLevel(a, s, i.uv + (w * 22.0 * u.y + vec2f(cos(t), sin(t)) * r) / u.zw, 0.0).rgb; }
  return vec4f(c / 12.0 * vec3f(0.93, 0.9, 0.95), 1.0);
}
// Eyes, mouth, spots and hatband are placed with a small brush, from the drawing underneath
fn detailMask(p: vec2f) -> f32 {
  let m = i32(textureLoad(b, vec2i(p), 0).r * 32.0 + 0.5) - 1;
  return f32(m == ${MAT.eye} || m == ${MAT.iris} || m == ${MAT.pupil} || m == ${MAT.glint} || m == ${MAT.line} || m == ${MAT.band} || m == ${MAT.lining}) + 0.8 * f32(m == ${MAT.sucker}) + 0.62 * f32(m == ${MAT.spot}) + 0.4 * f32(m == ${MAT.blush});
}
struct Paint { @location(0) color: vec4f, @location(1) body: vec4f };
@fragment fn detail(i: Full) -> Paint {
  let f = 11.0 * u.y; let w = (vec2f(vn(i.pos.xy / f + u.x * 3.1), vn(i.pos.xy / f + 31.0 + u.x * 1.7)) - 0.5) * 3.4 * u.y;
  let p = clamp(i.pos.xy + w, vec2f(2.0), u.zw - 3.0); var m = 0.0; var c = vec3f(0.0);
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { let q = p + vec2f(f32(x), f32(y)) * 0.8; let k = detailMask(q); m += k; c += k * textureLoad(a, vec2i(q), 0).rgb; } }
  if (m < 0.05) { discard; }
  let hair = vn(vec2f(i.pos.x / (17.0 * u.y), i.pos.y / (2.3 * u.y))); let al = m / 9.0;
  return Paint(vec4f(c / m * (0.94 + 0.12 * hair) * al, al), vec4f((0.35 + 0.4 * hair) * al, 0.0, 0.0, al));
}
// The body goes in as one solid shape before any form strokes
@fragment fn mass(i: Full) -> Paint {
  let f = 19.0 * u.y; let w = (vec2f(vn(i.pos.xy / f + u.x * 2.3), vn(i.pos.xy / f + 17.0 + u.x * 1.1)) - 0.5) * 6.5 * u.y;
  let p = clamp(i.pos.xy + w, vec2f(2.0), u.zw - 3.0); var m = 0.0; var c = vec3f(0.0);
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { let q = vec2i(p + vec2f(f32(x), f32(y)) * 1.1); let id = i32(textureLoad(b, q, 0).r * 32.0 + 0.5) - 1;
    let k = f32(id >= 3 && id <= 14); m += k; c += k * textureLoad(a, q, 0).rgb; } }
  if (m < 0.5) { discard; }
  let hair = vn(vec2f(i.pos.x / (3.0 * u.y), i.pos.y / (24.0 * u.y))); let al = smoothstep(0.0, 0.6, m / 9.0);
  return Paint(vec4f(c / m * (0.92 + 0.12 * hair) * al, al), vec4f((0.3 + 0.4 * hair) * al, 0.0, 0.0, al));
}
@fragment fn finish(i: Full) -> @location(0) vec4f {
  let p = vec2i(i.pos.xy); let e = 1; let top = vec2i(u.zw) - 1;
  let gx = textureLoad(b, min(p + vec2i(e, 0), top), 0).r - textureLoad(b, max(p - vec2i(e, 0), vec2i(0)), 0).r;
  let gy = textureLoad(b, min(p + vec2i(0, e), top), 0).r - textureLoad(b, max(p - vec2i(0, e), vec2i(0)), 0).r;
  var c = textureLoad(a, p, 0).rgb;
  let relief = clamp((gx * 0.75 + gy * 0.65), -0.5, 0.5);
  c *= 1.0 + relief * 0.3;
  let q = i.pos.xy / u.y; let weave = sin(q.x * 2.1) * sin(q.y * 2.1) * 0.5 + (vn(q * 0.7) - 0.5);
  c *= 1.0 + weave * 0.022;
  let v = i.uv - 0.5; c *= 1.0 - dot(v, v) * 0.34;
  c = mix(vec3f(dot(c, vec3f(0.3, 0.59, 0.11))), c, 1.1);
  c = mix(c, c * c * (3.0 - 2.0 * c), 0.32);
  return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), 1.0);
}`;

// ---------------------------------------------------------------- lettering
function letterStrokes(text, seed) {
  const em = 220, font = `bold ${em}px Georgia, serif`, R = rng(seed);
  const canvas = new OffscreenCanvas(em * 2, em * 2), ctx = canvas.getContext('2d', { willReadFrequently: true });
  ctx.font = font;
  const total = ctx.measureText(text).width;
  return [...text].map((ch, index) => {
    const x0 = ctx.measureText(text.slice(0, index)).width - total / 2, w = ctx.measureText(ch).width;
    ctx.clearRect(0, 0, em * 2, em * 2); ctx.font = font; ctx.fillText(ch, em * 0.5, em * 1.3);
    const src = ctx.getImageData(0, 0, em * 2, em * 2).data, N = em * 2, on = (x, y) => src[((y | 0) * N + (x | 0)) * 4 + 3] / 255;
    const soft = (x, y) => { let s = 0; for (let j = -2; j <= 2; j++) for (let i = -2; i <= 2; i++) s += on(clamp(x + i * 4, 0, N - 1), clamp(y + j * 4, 0, N - 1)); return s / 25; };
    const strokes = [];
    for (let tries = 0; tries < 60000 && strokes.length < 420; tries++) {
      const x = R() * N, y = R() * N, s = on(x, y) ? soft(x, y) : 0;
      if (s < 0.44) continue;
      const g = [soft(x + 5, y) - soft(x - 5, y), soft(x, y + 5) - soft(x, y - 5)], k = Math.hypot(...g);
      const d = k > 0.02 ? [-g[1] / k, g[0] / k] : [0.3, -0.95];
      strokes.push({ x: (x0 + x - em * 0.5 + 0) / em, y: (em * 1.3 - y - em * 0.33) / em, dx: d[0], dy: -d[1], seed: R(), thin: clamp((s - 0.35) / 0.5) });
    }
    return { strokes, mid: [(x0 + w / 2) / em, 0] };
  });
}

// ------------------------------------------------------------------ painter
export async function create({ gpu, world, colors }) {
  const { device, width: W, height: H } = gpu, scale = H / 1080, { oak, land, film } = world;
  const table = ramps(world, PALETTE, colors);
  for (const [m, list] of Object.entries(MIXED)) table[m] = list.map(hex);
  const base = worldPass(gpu, world, table);
  const canvas = gpu.texture(W, H, 'rgba16float'), body = gpu.texture(W, H, 'r16float'), output = gpu.texture(W, H, 'rgba8unorm', { copy: true });
  const brushes = makeBrushes(gpu), aniso = gpu.sampler({ maxAnisotropy: 4 }), linear = gpu.sampler();
  const cloudBuffer = gpu.uniform(52), info = gpu.uniform(4), packed = new Float32Array(52);
  packed[0] = Math.min(12, land.clouds.length);
  land.clouds.slice(0, 12).forEach((c, i) => packed.set([c.az, c.el, c.w, c.h * 1.5], 4 + i * 4));
  gpu.write(cloudBuffer, packed);
  const both = [{ format: 'rgba16float', blend: OVER }, { format: 'r16float', blend: OVER }];
  const paint = gpu.pipeline({ code: PAINT, targets: both, buffers: [LAYOUT] });
  const finish = gpu.shader(FINISH);
  const wash = gpu.pipeline({ code: finish, vs: 'full', fs: 'wash', targets: ['rgba16float'] });
  const detail = gpu.pipeline({ code: finish, vs: 'full', fs: 'detail', targets: both });
  const mass = gpu.pipeline({ code: finish, vs: 'full', fs: 'mass', targets: both });
  const final = gpu.pipeline({ code: finish, vs: 'full', fs: 'finish', targets: ['rgba8unorm'] });
  const paintBind = gpu.bind(paint, [base.scene, base.rampBuffer, base.shadow, base.compare, brushes, aniso, base.depth, cloudBuffer]);
  const washBind = gpu.bind(wash, [base.color, null, linear, info]), detailBind = gpu.bind(detail, [base.color, base.info, null, info]), massBind = gpu.bind(mass, [base.color, base.info, null, info]), finalBind = gpu.bind(final, [canvas, body, null, info]);
  const strokes = new Strokes(230000), stream = gpu.stream();

  // --- what gets painted where, planned once per shot
  const plans = new Map();
  function plan(index) {
    if (plans.has(index)) return plans.get(index);
    const cams = world.cams[index], R = rng(index * 977 + film.seed), eye = cams[12].eye, sunAz = Math.atan2(world.sun[0], -world.sun[2]), sunEl = Math.asin(world.sun[1]);
    const aim = (az, el) => [Math.sin(az) * Math.cos(el), Math.sin(el), -Math.cos(az) * Math.cos(el)];
    const mid = Math.atan2(cams[12].f[0], -cams[12].f[2]), half = 0.78;
    const sky = [];
    for (const [n, length, width, key, alpha] of [[2300, 0.2, 0.062, 0, 1], [5200, 0.1, 0.027, 1, 0.92], [5200, 0.052, 0.012, 2, 0.8]]) for (let i = 0; i < n; i++) {
      const az = mid + (R() * 2 - 1) * half, el = R() ** 1.15 * 0.72 - 0.004, p = aim(az, el);
      // strokes run with the horizon, bend with the air, and circle the sun
      let turn = 0.55 * noise(az * 3.2, el * 6, index) + 0.25 * noise(az * 9, el * 14, 4);
      const toSun = [az - sunAz, el - sunEl], far = Math.hypot(...toSun), ring = Math.atan2(toSun[0], -toSun[1]);
      const pull = Math.exp(-far * 3.4);
      const dx = mix(Math.cos(turn), Math.cos(ring), pull), dy = mix(Math.sin(turn), Math.sin(ring), pull);
      const right = [Math.cos(az), 0, Math.sin(az)], up = cross(right, p);
      const near = far < 0.16 ? 0.5 : 1, s = 0.75 + R() * 0.6;
      sky.push({ p, d: add(mul(right, dx), mul(up, dy)), l: length * s * near * 1500, w: width * s * near * 1500, key, seed: R(), alpha });
    }
    for (let i = 0; i < 620; i++) { // the sun itself, laid in rings
      const r = 0.071 * Math.sqrt(R()), a = R() * TAU, az = sunAz + (Math.cos(a) * r) / Math.cos(sunEl), p = aim(az, sunEl + Math.sin(a) * r);
      const right = [Math.cos(az), 0, Math.sin(az)], up = cross(right, p), s = 0.7 + R() * 0.5;
      sky.push({ p, d: add(mul(right, -Math.sin(a)), mul(up, Math.cos(a))), l: 0.034 * s * 1500, w: 0.0095 * s * 1500, key: 3, seed: R(), alpha: 1 });
    }
    const sea = [];
    for (let i = 0; i < 5200; i++) {
      const glint = i > 4300, az = glint ? sunAz + (R() + R() - 1) * 0.2 : mid + (R() * 2 - 1) * half, el = -0.0025 - R() ** 1.5 * 0.4;
      const d = aim(az, el), dist = (eye[1] - SEA_LEVEL) / -d[1];
      const s = (glint ? 0.35 : 1) * (0.6 + R() * 0.8);
      sea.push({ p: mad(eye, d, dist), l: s * dist * mix(0.035, 0.12, clamp(-el * 6)), w: s * dist * mix(0.003, 0.017, clamp(-el * 6)), glint, seed: R(), key: dist });
    }
    const lands = [];
    for (const h of land.headlands) for (let i = 0; i < 2600; i++) {
      const k = Math.floor(R() * (h.pts.length - 1)), a = h.pts[k], b = h.pts[k + 1], v = 1 - R() ** 1.4, p = [mix(a[0], b[0], R()), 0, a[2]];
      p[1] = mix(SEA_LEVEL + h.dist * 0.004, a[1] - h.dist * 0.004, v);
      lands.push({ p, d: norm(add(sub(b, a), [0, (R() - 0.5) * 1.6 - (1 - v) * 1.2, 0])), l: h.dist * (0.02 + R() * 0.022), w: h.dist * (0.006 + R() * 0.006), tone: (v - 0.75) * 0.34 + (R() - 0.5) * 0.08, seed: R(), key: h.index });
    }
    const ground = land.scatter(cams, 15000, 31 + index, 1.4).map(([x, z, a, b, c]) => ({ x, z, a, b, c, y: land.height(x, z), n: land.normal(x, z) }));
    const grass = land.scatter(cams, 74000, 61 + index, 1.7, 44).map(([x, z, a, b, c]) => ({ x, z, a, b, c, y: land.height(x, z), n: land.normal(x, z), patchy: 0.5 + 0.5 * fbm(x * 0.55, z * 0.55, 2) }));
    const flowers = land.scatter(cams, Math.round(420 * land.flowers), 97 + index, 2.6, 30).filter(([x, z]) => noise(x * 0.5, z * 0.5, 8) > -0.05).map(([x, z, a, b, c]) => ({ x, z, a, b, c, y: land.height(x, z) }));
    const out = { sky, sea, lands, ground, grass, flowers };
    plans.set(index, out);
    return out;
  }
  // --- anchors on things that move
  const R = rng(film.seed + 500), bark = [];
  for (let i = 1; i < oak.pos.length; i++) {
    const r = oak.radius[i], n = r > 0.05 ? Math.ceil(r * 120) : r > 0.02 ? 3 : 1;
    for (let k = 0; k < n; k++) bark.push({ i, a: R() * TAU, u: R(), r, seed: R(), tone: (R() - 0.5) * 0.2 });
  }
  const skinSpots = (count, seed) => { const Q = rng(seed); return Array.from({ length: count }, () => [Q(), Q(), Q(), Q()]); };
  const spots = skinSpots(3600, 77);
  const letters = new Map();

  function lay(state, pose) {
    const { cam, t } = state, P = plan(state.index), wind = world.wind, gust = wind.strength(t);
    strokes.n = 0;
    for (const s of P.sky) strokes.put(9e4 - s.key * 100, s.p, -1, s.d, s.l, [0, 1, 0], s.w, s.seed, 0, s.alpha);
    for (const s of P.sea) {
      const twinkle = s.glint ? smooth(0.35, 0.7, 0.5 + 0.5 * noise(s.seed * 90, t * 1.7)) : 1;
      if (twinkle > 0.02) strokes.put(8.6e4 + Math.min(900, s.key * 0.1) - (s.glint ? 950 : 0), add(s.p, [Math.sin(t * 0.5 + s.seed * 9) * s.l * 0.05, 0, 0]), MAT.sea, cam.r, s.l, [0, 1, 0], s.w, s.seed, s.glint ? 1 : 0, 0.95 * twinkle);
    }
    for (const s of P.lands) strokes.put(8.3e4 - s.key * 100, s.p, MAT.headland, s.d, s.l, [-0.4, 0.5, 0.8], s.w, s.seed, s.tone - 0.12, 0.95);

    if (state.title) {
      const T = state.title;
      if (!letters.has(T.text)) letters.set(T.text, letterStrokes(T.text, film.seed));
      const size = 1.2, unit = (T.height * T.depth) / T.cam.s;
      letters.get(T.text).forEach((g, i) => {
        const l = T.letters[i], c = Math.cos(l.rot), s = Math.sin(l.rot), away = Math.max(0, -l.dx);
        for (const pass of [0, 1]) for (const q of g.strokes) {
          if (l.alpha < q.seed * 0.92 + 0.04) continue; // painted on stroke by stroke
          // Letters keep their shape in the wind. Strokes let go one by one and fly off as flecks.
          const x = (q.x - g.mid[0]) * size, y = q.y * size, fly = Math.max(0, away - 0.12 - 1.5 * q.seed), left = 1 - smooth(0.2, 2.4, fly);
          if (left <= 0.02) continue;
          const px = g.mid[0] * size + x * c - y * s - 0.5 + l.dx - fly * 2.6 + (pass ? 0 : 0.045), py = x * s + y * c + 0.32 + l.dy + fly * 1.3 * (q.seed * 7.3 % 1 - 0.35) - (pass ? 0 : 0.055);
          const d = add(mul(T.cam.r, q.dx * c - q.dy * s), mul(T.cam.u, q.dx * s + q.dy * c));
          strokes.put(pass ? 7.8e4 : 7.9e4, T.place(px, py), pass ? MAT.title : MAT.spot + 0, d, (0.11 + 0.1 * q.thin) * unit * size * left, mul(cam.f, -1), (0.026 + 0.034 * q.thin) * unit * size * left, q.seed, pass ? 0.16 + (q.y - 0.1) * 0.3 : -0.35, pass ? 1 : 0.6);
        }
      });
    }

    for (const g of P.ground) {
      const p = [g.x, g.y, g.z], z = depthOf(cam, p);
      const face = dot(g.n, norm(sub(cam.eye, p)));
      if (z < 0.6 || face < 0.1) continue; // edge-on ground is the grass's job
      const a = g.a * 0.9 - 0.45 + 0.5 * noise(g.x * 0.3, g.z * 0.3), s = 0.1 * z ** 0.72 * (0.7 + g.b * 0.7);
      strokes.put(5e4 + z, p, MAT.grass, norm([Math.cos(a), 0.0, Math.sin(a)]), s * 3.4, g.n, s * clamp(face * 2.2, 0.2, 1), g.c, (g.b - 0.5) * 0.16 - 0.24, 1);
    }
    const root = state.pip.root, room = (x, z) => state.trample(x, z) * (1 - 0.55 * Math.exp(-((x - root[0]) ** 2 + (z - root[2] - 0.5) ** 2) / 1.7));
    const ahead = depthOf(cam, state.pip.root) - 0.34 * state.pip.S;
    for (const g of P.grass) {
      const z = depthOf(cam, [g.x, g.y, g.z]);
      if (z < 1.1) continue;
      const w = wind.at([g.x, g.y, g.z], t), h = (0.12 + 0.27 * g.a * (0.45 + g.patchy)) * (1 + z * 0.018) * room(g.x, g.z) * smooth(0.6, 5.2, z);
      const bend = 0.22 + w * 0.95, d = norm([(g.b - 0.5) * 0.75 + wind.dir[0] * bend, 1, (g.c - 0.5) * 0.6 + wind.dir[2] * bend]);
      strokes.put(z, [g.x + d[0] * h * 0.5, g.y + d[1] * h * 0.45, g.z + d[2] * h * 0.5], MAT.grass, d, h * 1.15, g.n, (0.02 + 0.016 * g.b) * (1 + z * 0.075), g.c, (g.patchy - 0.5) * 0.62 + (g.b - 0.5) * 0.24 + w * 0.08 - 0.23, 1, 10 + g.a * 2.99);
    }
    for (const f of P.flowers) {
      const w = wind.at([f.x, f.y, f.z], t), h = (0.2 + 0.16 * f.a) * room(f.x, f.z), p = [f.x + wind.dir[0] * w * h * 0.7, f.y + h, f.z + wind.dir[2] * w * h * 0.7], z = depthOf(cam, p);
      if (z < 2) continue;
      for (let k = 0; k < 4; k++) { const a = k * 1.6 + f.b * 6; strokes.put(z - 0.05, add(p, [Math.cos(a) * 0.022, Math.sin(a) * 0.022, 0]), MAT.flower, norm([Math.cos(a), Math.sin(a), 0]), 0.064 * (1 + z * 0.03), [-0.5, 0.8, 0.4], 0.044 * (1 + z * 0.03), f.c + k * 0.01, 0.42 - 0.1 * k * f.c, 1, 13 + k % 3); }
    }

    // oak
    const nodes = state.oak.nodes;
    for (const b of bark) {
      const p1 = nodes[b.i], p0 = nodes[oak.parent[b.i]], axis = norm(sub(p1, p0)), side = norm(cross(axis, [0.13, 0.2, 1])), up = cross(axis, side);
      const n = add(mul(side, Math.cos(b.a)), mul(up, Math.sin(b.a))), low = Math.max(0, mix(p0[1], p1[1], b.u) - oak.base[1]);
      const r = b.r * (oak.reach[b.i] < oak.trunkH * 1.2 ? 1 + 0.8 * Math.exp(-low / 0.42) : 1), p = mad(mix3(p0, p1, b.u), n, r * 0.94), z = depthOf(cam, p);
      if (p[1] < land.height(p[0], p[2]) - 0.02) continue; // roots stay underground
      strokes.put(z, p, MAT.bark, norm(mad(axis, n, 0.06)), b.r > 0.02 ? 0.3 + b.r * 1.1 : 0.4, n, b.r > 0.05 ? 0.035 + b.r * 0.26 : b.r * 2.1, b.seed, b.tone);
    }
    for (let i = 0; i < oak.leaves.length; i++) {
      const l = oak.leaves[i], p = state.oak.leaf(i), z = depthOf(cam, p), w = wind.at(p, t);
      const a = l.seed * TAU + 0.35 * Math.sin(t * 5 + l.seed * 40) * w;
      const d = norm([Math.cos(a) + wind.dir[0] * w * 1.1, Math.sin(a) * 0.8 - 0.25, Math.sin(a * 2.3) * 0.5 + wind.dir[2] * w]);
      const inner = l.depth * 0.2;
      if (i % 4 === 0) strokes.put(z + 0.9, mad(p, l.n, -0.28), MAT.leaf, d, l.size * 4.4, l.n, l.size * 2.5, l.seed, -0.07 - inner, 1, l.seed * 10);
      const tone = (hash(i, 3) - 0.5) * 0.26 - inner + 0.07, flat = hash(i, 4) < 0.25;
      strokes.put(z, p, MAT.leaf, d, l.size * (flat ? 1.9 : 1.55), l.n, l.size * (flat ? 0.5 : 0.74), l.seed, tone, 1, flat ? l.seed * 10 : 13 + hash(i, 5) * 2.99);
      const e = hash(i, 6) * TAU, q = [p[0] + Math.cos(e) * l.size * 1.1, p[1] + Math.sin(e) * l.size * 1.1, p[2] + (hash(i, 8) - 0.5) * 0.2];
      strokes.put(z + 0.02, q, MAT.leaf, [d[1], d[0], d[2]], l.size * 1.4, l.n, l.size * 0.6, hash(i, 7), tone + (hash(i, 9) - 0.5) * 0.2, 1, hash(i, 10) < 0.6 ? 13 + hash(i, 11) * 2.99 : hash(i, 12) * 10);
    }
    for (const f of state.loose) {
      const d = [Math.cos(f.spin), Math.sin(f.spin), 0.3], z = depthOf(cam, f.p);
      if (z > 1.2) strokes.put(z, f.p, MAT.leaf, d, f.size * 1.7 * f.fade, norm([Math.sin(f.tilt), 0.6, Math.cos(f.tilt)]), f.size * (0.2 + 0.75 * Math.abs(Math.sin(f.tilt))) * f.fade, hash(f.seed, 9), (hash(f.seed, 4) - 0.3) * 0.4, 1, 10 + (f.seed % 6));
    }

    // octopus and hat: broad strokes for mass, then smaller ones that follow the form
    const S = state.pip.S, actor = ahead;
    let c = 0;
    const cover = (p, count, length, width, layer, along = 1, tone = 0) => {
      for (let i = 0; i < count; i++) {
        const [a, b, e, f] = spots[c++ % spots.length], v = p.spine ? b * 0.97 : 0.03 + b * 0.94, q = onPatch(p, a, v);
        const taper = p.spine ? 0.35 + 0.65 * (1 - v) : 1, sweep = (e - 0.5) * 0.7;
        const d = along ? norm(add(mul(q.dir, Math.cos(sweep)), mul(q.across, Math.sin(sweep)))) : norm(add(mul(q.across, Math.cos(sweep)), mul(q.dir, Math.sin(sweep))));
        strokes.put(actor + 0.04 - layer * 0.008, q.p, MAT[p.mat], d, length * S * (0.7 + 0.6 * f) * mix(0.6, 1, taper), q.n, width * S * (0.75 + 0.5 * e) * taper, f, (e - 0.5) * 0.12 + tone, 1);
      }
    };
    c = 0;
    for (const p of state.pip.patches) if (p.spine) cover(p, 90, 0.15, 0.07, 0);
    for (const p of state.pip.patches) if (p.part === 'head') { cover(p, 480, 0.25, 0.085, 1); cover(p, 1100, 0.14, 0.038, 2); }
    for (const p of state.pip.patches) if (p.spine) cover(p, 190, 0.11, 0.028, 2, 1, 0.03);
    for (const p of state.pip.patches) if (p.part.startsWith('eye') && p.mat === 'skin') cover(p, 70, 0.1, 0.034, 3, 0);
    for (const p of state.hat.patches) if (p.mat === 'felt') { cover(p, 90, 0.11, 0.045, 3, 0); cover(p, 190, 0.075, 0.02, 4, 0, 0.02); }
    return strokes.sorted(actor + 0.06, actor);
  }

  return { output, render(state, pose) {
    const enc = device.createCommandEncoder();
    base.draw(enc, state);
    const { data, cut } = lay(state, pose), buffer = stream.set(data), boil = Math.floor(pose / 4);
    device.queue.writeBuffer(base.scene, 48 * 4, new Float32Array([boil * 7.3, scale, 0, 0]));
    gpu.write(info, new Float32Array([boil % 97, scale, W, H]));
    const into = (views, load, fn) => { const p = enc.beginRenderPass({ colorAttachments: views.map((v) => ({ view: v.createView(), loadOp: load, storeOp: 'store', clearValue: [0.4, 0, 0, 1] })) }); fn(p); p.end(); };
    into([body], 'clear', () => {});
    into([canvas], 'clear', (p) => { p.setPipeline(wash); p.setBindGroup(0, washBind); p.draw(3); });
    into([canvas, body], 'load', (p) => {
      p.setPipeline(paint); p.setBindGroup(0, paintBind); p.setVertexBuffer(0, buffer); p.draw(6, cut[0]);
      p.setPipeline(mass); p.setBindGroup(0, massBind); p.draw(3);
      p.setPipeline(paint); p.setBindGroup(0, paintBind); p.setVertexBuffer(0, buffer); p.draw(6, cut[1] - cut[0], 0, cut[0]);
      p.setPipeline(detail); p.setBindGroup(0, detailBind); p.draw(3);
      p.setPipeline(paint); p.setBindGroup(0, paintBind); p.setVertexBuffer(0, buffer); p.draw(6, strokes.n - cut[1], 0, cut[1]);
    });
    into([output], 'clear', (p) => { p.setPipeline(final); p.setBindGroup(0, finalBind); p.draw(3); });
    device.queue.submit([enc.finish()]);
  } };
}
