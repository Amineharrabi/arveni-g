// Vector: studio motion graphics. Flat color, crisp edges, designed silhouettes.
import { Mesh, ortho, add, sub, mul, mad, norm, dot, mix, hex, smooth, depthOf, cross, STRIDE } from '../core.js';
import { KEY } from '../world/land.js';
import { FULLSCREEN, MAT, MATERIALS, MESH_LAYOUT, OVER } from '../gpu.js';
import { Flat, Plants, designCrown, designLimbs, flow, drawCrown, drawFar, drawLimbs, drawLoose, drawPlants, drawWind, limbLine, plantGround, refine, rgba } from './vector-shapes.js';

// Quick to react, slow to settle: everything lands with a bounce
export const motion = { stiffness: 260, damping: 9, exaggerate: 1.55 };

const SHADE_DIR = norm([-0.62, 0.23, -0.77]); // long shadows that still fit the frame
const FONT = '"Segoe UI Black", "Arial Black", sans-serif';

const COMMON = /* wgsl */`
struct U { vp: mat4x4f, light: mat4x4f, eye: vec4f, sun: vec4f, key: vec4f, right: vec4f, up: vec4f, fwd: vec4f, pip: vec4f, res: vec4f };
@group(0) @binding(0) var<uniform> S: U;
fn step_(edge: f32, v: f32) -> f32 { let w = max(fwidth(v) * 0.7, 1e-5); return smoothstep(edge - w, edge + w, v); }
fn h3(a: u32, b: u32, c: u32) -> vec3f { return vec3f(f32(a), f32(b), f32(c)) / 255.0; }
`;
const SHADOW = /* wgsl */`
@group(0) @binding(1) var shadowMap: texture_depth_2d;
@group(0) @binding(2) var shadowSampler: sampler_comparison;
fn shade(p: vec3f) -> f32 {
  let q = S.light * vec4f(p, 1.0); let uv = q.xy * vec2f(0.5, -0.5) + 0.5; var s = 0.0; var n = 0.0;
  for (var y = -3; y <= 3; y++) { for (var x = -3; x <= 3; x++) {
    let k = exp(-f32(x * x + y * y) * 0.16); s += k * textureSampleCompareLevel(shadowMap, shadowSampler, uv + vec2f(f32(x), f32(y)) * 1.7 / 4096.0, q.z - 0.0009); n += k;
  } }
  if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) { return 1.0; }
  return s / n;
}`;

const BACK = COMMON + FULLSCREEN + /* wgsl */`
fn sky(deg: f32) -> vec3f {
  var c = mix(vec3f(1.0, 0.80, 0.39), vec3f(1.0, 0.55, 0.27), smoothstep(0.0, 5.0, deg));
  c = mix(c, vec3f(0.95, 0.33, 0.43), smoothstep(4.0, 11.5, deg));
  c = mix(c, vec3f(0.67, 0.21, 0.60), smoothstep(10.0, 18.5, deg));
  c = mix(c, vec3f(0.32, 0.15, 0.58), smoothstep(17.0, 28.0, deg));
  return mix(c, vec3f(0.13, 0.09, 0.38), smoothstep(27.0, 46.0, deg));
}
fn band(i: i32) -> vec3f {
  let b = array<vec3f, 7>(h3(255u,178u,102u), h3(248u,121u,112u), h3(214u,79u,138u), h3(163u,60u,158u), h3(117u,48u,160u), h3(84u,39u,150u), h3(62u,32u,132u));
  return b[i];
}
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let xy = vec2f(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0);
  let d = normalize(S.fwd.xyz + S.right.xyz * xy.x * S.right.w + S.up.xyz * xy.y * S.up.w);
  let deg = degrees(asin(d.y)); let az = atan2(d.x, -d.z); let ang = degrees(acos(clamp(dot(d, S.sun.xyz), -1.0, 1.0)));
  var c = sky(max(deg, 0.0));
  let breathe = sin(S.eye.w * 0.9) * 0.18;
  c = mix(c, vec3f(1.0, 0.86, 0.50), 0.16 * (1.0 - step_(16.5 + breathe * 2.0, ang)));
  c = mix(c, vec3f(1.0, 0.86, 0.50), 0.22 * (1.0 - step_(10.8 + breathe * 1.4, ang)));
  c = mix(c, vec3f(1.0, 0.89, 0.55), 0.34 * (1.0 - step_(6.7 + breathe, ang)));
  c = mix(c, vec3f(1.0, 0.965, 0.80), 1.0 - step_(4.05, ang));
  // The sea is six flat shelves with a slow swell along each edge
  var s = band(0); let down = -deg; let e = array<f32, 6>(0.55, 1.5, 3.0, 5.2, 8.6, 13.5);
  for (var k = 0; k < 6; k++) { let sw = e[k] * 0.055 * (sin(az * (52.0 - f32(k) * 6.0) + S.eye.w * (0.7 + 0.1 * f32(k)) + f32(k) * 2.0) + 0.5 * sin(az * 23.0 - S.eye.w * 0.5 + f32(k))); s = mix(s, band(k + 1), step_(e[k] + sw, down)); }
  return vec4f(mix(c, s, step_(0.0, down)), 1.0);
}`;

const FLAT = COMMON + /* wgsl */`
struct V { @builtin(position) pos: vec4f, @location(0) c: vec4f };
@vertex fn vs(@location(0) p: vec3f, @location(1) c: vec4f) -> V { return V(S.vp * vec4f(p, 1.0), c); }
@fragment fn fs(i: V) -> @location(0) vec4f { return i.c; }`;

const HILL = COMMON + SHADOW + /* wgsl */`
struct V { @builtin(position) pos: vec4f, @location(0) w: vec3f, @location(1) n: vec3f };
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec3f) -> V { return V(S.vp * vec4f(p, 1.0), p, n); }
@fragment fn fs(i: V) -> @location(0) vec4f {
  let n = normalize(i.n); let v = normalize(S.eye.xyz - i.w); let dist = distance(S.eye.xyz, i.w);
  let form = dot(n, S.key.xyz); let far = smoothstep(4.0, 24.0, dist);
  var lit = mix(h3(23u,132u,130u), h3(37u,160u,138u), far);
  var dark = mix(h3(14u,62u,106u), h3(18u,82u,116u), far);
  let a = step_(0.43, form); let b = step_(0.545, form); let c = step_(0.645, form);
  lit = mix(mix(h3(20u,112u,124u), lit, a), mix(h3(62u,184u,140u), h3(150u,216u,118u), c), b);
  dark = mix(dark, mix(h3(19u,84u,120u), h3(26u,104u,126u), c), b);
  let graze = dot(n, v); lit = mix(lit, h3(214u,236u,128u), 1.0 - step_(0.05, graze));
  return vec4f(mix(dark, lit, step_(0.5, shade(i.w + n * 0.03))), 1.0);
}`;

const PLANT = COMMON + SHADOW + /* wgsl */`
struct V { @builtin(position) pos: vec4f, @location(0) c: vec4f };
@vertex fn vs(@location(0) p: vec3f, @location(1) foot: vec3f, @location(2) lit: vec3f, @location(3) dark: vec3f, @location(4) a: f32) -> V {
  return V(S.vp * vec4f(p, 1.0), vec4f(mix(dark, lit, smoothstep(0.3, 0.7, shade(foot))) * a, a));
}
@fragment fn fs(i: V) -> @location(0) vec4f { return i.c; }`;

// The octopus and its hat: three flat tones, a crisp terminator and a hot rim
const BODY = COMMON + /* wgsl */`
struct Tones { c: array<vec4f, ${MATERIALS.length * 4}> };
@group(0) @binding(1) var<uniform> T: Tones;
struct V { @builtin(position) pos: vec4f, @location(0) w: vec3f, @location(1) n: vec3f, @location(2) info: vec3f, @location(3) @interpolate(flat) mat: u32 };
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) c: vec3f, @location(3) m: f32) -> V { return V(S.vp * vec4f(p, 1.0), p, n, c, u32(m + 0.5)); }
@vertex fn hullVs(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) c: vec3f, @location(3) m: f32) -> V {
  let grow = S.res.z * dot(p - S.eye.xyz, S.fwd.xyz); return V(S.vp * vec4f(p + n * grow, 1.0), p, n, c, u32(m + 0.5));
}
@fragment fn hullFs(i: V) -> @location(0) vec4f {
  if (dot(i.n, S.eye.xyz - i.w) > 0.0) { discard; }
  return vec4f(T.c[i.mat * 4u].rgb * vec3f(0.62, 0.55, 0.78), 1.0);
}
@fragment fn fs(i: V) -> @location(0) vec4f {
  let v = normalize(S.eye.xyz - i.w); var n = normalize(i.n); if (dot(n, v) < -0.2) { n = -n; }
  let k = i.mat * 4u; let base = T.c[k + 1u]; let up = clamp((i.w.y - S.pip.y) / S.pip.w, 0.0, 1.0);
  let form = dot(n, S.key.xyz); let nv = max(dot(n, v), 0.0);
  let low = T.c[k].rgb * mix(0.86, 1.04, up);
  var c = mix(low, base.rgb * mix(vec3f(0.93, 0.84, 0.92), vec3f(1.0), up), step_(0.12, form));
  c = mix(c, T.c[k + 2u].rgb, step_(0.74, form));
  // tentacles tuck into shade where they leave the body
  let tuck = step_(0.17, i.info.x); c = select(c, mix(low, c, tuck), i.info.x > 0.0);
  let side = dot(n, normalize(S.sun.xyz - v * dot(S.sun.xyz, v))); let rim = (1.0 - nv) * smoothstep(0.1, 0.75, side);
  c = mix(c, T.c[k + 3u].rgb, step_(0.62, rim) * base.a);
  return vec4f(c, 1.0);
}`;

const TITLE = COMMON + /* wgsl */`
@group(0) @binding(1) var glyphs: texture_2d<f32>; @group(0) @binding(2) var smp: sampler;
struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) c: vec4f };
@vertex fn vs(@location(0) p: vec3f, @location(1) uv: vec2f, @location(2) c: vec4f) -> V { return V(S.vp * vec4f(p, 1.0), uv, c); }
@fragment fn fs(i: V) -> @location(0) vec4f { return i.c * textureSample(glyphs, smp, i.uv).a; }`;

const FINAL = FULLSCREEN + /* wgsl */`
@group(0) @binding(0) var t: texture_2d<f32>;
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = vec2i(i.pos.xy) * 2; var c = vec3f(0.0);
  for (var y = 0; y < 2; y++) { for (var x = 0; x < 2; x++) { c += textureLoad(t, p + vec2i(x, y), 0).rgb * 0.25; } }
  // half a step of dither keeps the sky gradient from banding in 8 bits
  let d = fract(52.9829189 * fract(dot(i.pos.xy, vec2f(0.06711056, 0.00583715)))) - 0.5;
  return vec4f(c + d / 255.0, 1.0);
}`;

function tones(world, colors) {
  const things = Object.values(world.film.place.things), octo = things.find((x) => x.kind === 'octopus'), hat = things.find((x) => x.kind === 'bowler');
  const skin = hex(colors[octo?.skin ?? 'coral']), felt = hex(colors[hat?.felt ?? 'ink']), band = hex(colors[hat?.band ?? 'cream']);
  const to = (a, h, k) => a.map((x, i) => mix(x, hex(h)[i], k)), vivid = (c, k) => { const g = (c[0] + c[1] + c[2]) / 3; return c.map((x) => Math.min(1, Math.max(0, g + (x - g) * k))); };
  const flat = (h) => [hex(h), hex(h), hex(h), hex(h)], s = vivid(skin, 1.32);
  const table = {
    skin: [to(s, '#7d1470', 0.5), s, to(s, '#ffb25e', 0.62), hex('#fff0a8')],
    spot: [to(s, '#5c0f66', 0.68), to(s, '#a3123f', 0.55), to(s, '#d8323a', 0.6), hex('#fff0a8')],
    blush: [to(s, '#d02a86', 0.6), to(s, '#ff5f8f', 0.7), to(s, '#ff7f8f', 0.7), hex('#ffd0c0')],
    sucker: [hex('#d9659a'), hex('#ffc3b4'), hex('#ffe2c4'), hex('#fff0c8')],
    eye: [hex('#cdbcf2'), hex('#ffffff'), hex('#ffffff'), hex('#ffffff')], iris: [hex('#e88a1e'), hex('#ffb62e'), hex('#ffd057'), hex('#ffd057')],
    pupil: flat('#260b3f'), glint: flat('#ffffff'), line: flat('#5a0d45'),
    felt: [to(felt, '#150b45', 0.62), to(felt, '#2b2a86', 0.5), to(felt, '#6f68e0', 0.62), hex('#ffe2b4')],
    band: [to(band, '#a05aa8', 0.55), band, hex('#fff6dc'), hex('#ffffff')], lining: [hex('#180b3d'), hex('#23124f'), hex('#2f1a63'), hex('#ffc27d')],
  };
  const out = new Float32Array(MATERIALS.length * 16);
  MATERIALS.forEach((m, i) => (table[m] ?? flat('#ff00ff')).forEach((c, k) => { out.set(c, i * 16 + k * 4); out[i * 16 + k * 4 + 3] = ['skin', 'spot', 'felt', 'band', 'lining'].includes(m) ? 1 : 0; }));
  return out;
}

export async function create({ gpu, world, colors }) {
  const { device, width: W, height: H } = gpu, W2 = W * 2, H2 = H * 2, HDR = 'rgba16float', MS = 4;
  const msaa = gpu.texture(W2, H2, HDR, { samples: MS }), depth = gpu.texture(W2, H2, 'depth32float', { samples: MS }), big = gpu.texture(W2, H2, HDR);
  const output = gpu.texture(W, H, 'rgba8unorm', { copy: true }), shadow = gpu.texture(4096, 4096, 'depth32float');
  const scene = gpu.uniform(64), toneBuffer = gpu.uniform(MATERIALS.length * 16), lightBuffer = gpu.uniform(16);
  gpu.write(toneBuffer, tones(world, colors));
  const compare = gpu.sampler({ compare: 'less' }), linear = gpu.sampler();

  const FLAT_LAYOUT = { arrayStride: 28, attributes: [{ shaderLocation: 0, offset: 0, format: 'float32x3' }, { shaderLocation: 1, offset: 12, format: 'float32x4' }] };
  const PLANT_LAYOUT = { arrayStride: 52, attributes: [0, 1, 2, 3, 4].map((k) => ({ shaderLocation: k, offset: k * 12, format: k < 4 ? 'float32x3' : 'float32' })) };
  const HILL_LAYOUT = { arrayStride: 24, attributes: [0, 1].map((k) => ({ shaderLocation: k, offset: k * 12, format: 'float32x3' })) };
  const GLYPH_LAYOUT = { arrayStride: 36, attributes: [{ shaderLocation: 0, offset: 0, format: 'float32x3' }, { shaderLocation: 1, offset: 12, format: 'float32x2' }, { shaderLocation: 2, offset: 20, format: 'float32x4' }] };
  const over = [{ format: HDR, blend: OVER }], solid = [HDR], look = { depthWriteEnabled: false, depthCompare: 'less-equal' };
  const P = {
    back: gpu.pipeline({ code: BACK, vs: 'full', targets: solid, samples: MS, depth: { depthWriteEnabled: false, depthCompare: 'always' } }),
    flat: gpu.pipeline({ code: FLAT, targets: over, buffers: [FLAT_LAYOUT], samples: MS, depth: look }),
    title: gpu.pipeline({ code: TITLE, targets: over, buffers: [GLYPH_LAYOUT], samples: MS, depth: look }),
    hill: gpu.pipeline({ code: HILL, targets: solid, buffers: [HILL_LAYOUT], samples: MS, depth: {} }),
    plant: gpu.pipeline({ code: PLANT, targets: over, buffers: [PLANT_LAYOUT], samples: MS, depth: look }),
    hull: gpu.pipeline({ code: BODY, vs: 'hullVs', fs: 'hullFs', targets: solid, buffers: [MESH_LAYOUT], samples: MS, depth: {} }),
    body: gpu.pipeline({ code: BODY, targets: solid, buffers: [MESH_LAYOUT], samples: MS, depth: { depthCompare: 'less-equal' } }),
    final: gpu.pipeline({ code: FINAL, vs: 'full', targets: ['rgba8unorm'] }),
  };
  const CAST = `@group(0) @binding(0) var<uniform> m: mat4x4f; @vertex fn vs(@location(0) p: vec3f) -> @builtin(position) vec4f { return m * vec4f(p, 1.0); }`;
  const cast = Object.fromEntries([['mesh', STRIDE * 4], ['flat', 28]].map(([k, stride]) => [k, gpu.pipeline({ code: CAST, depth: {}, buffers: [{ arrayStride: stride, attributes: [{ shaderLocation: 0, offset: 0, format: 'float32x3' }] }] })]));

  // Letters, drawn once at high resolution
  const text = world.shots.map((s) => s.title?.title ?? s.title?.text).filter(Boolean).join('') || ' ', chars = [...new Set(text)], EM = 420, CELL = 620;
  const sheet = new OffscreenCanvas(CELL * chars.length, CELL), pen = sheet.getContext('2d');
  pen.font = `900 ${EM}px ${FONT}`; pen.textBaseline = 'middle'; pen.textAlign = 'center'; pen.fillStyle = '#fff';
  chars.forEach((c, i) => pen.fillText(c, CELL * (i + 0.5), CELL * 0.53));
  const glyphs = gpu.texture(sheet.width, CELL, 'rgba8unorm');
  device.queue.copyExternalImageToTexture({ source: sheet }, { texture: glyphs, premultipliedAlpha: true }, [sheet.width, CELL]);
  const widthOf = (s) => pen.measureText(s).width / EM;

  const B = {
    back: gpu.bind(P.back, [scene]), flat: gpu.bind(P.flat, [scene]), title: gpu.bind(P.title, [scene, glyphs, linear]),
    hill: gpu.bind(P.hill, [scene, shadow, compare]), plant: gpu.bind(P.plant, [scene, shadow, compare]),
    body: gpu.bind(P.body, [scene, toneBuffer]), hull: gpu.bind(P.hull, [scene, toneBuffer]), final: gpu.bind(P.final, [big]),
    castMesh: gpu.bind(cast.mesh, [lightBuffer]), castFlat: gpu.bind(cast.flat, [lightBuffer]),
  };

  // A finer hill than the shared one: its skyline has to be a clean curve
  const nx = 520, nz = 250, grid = [], hill = new Float32Array((nx - 1) * (nz - 1) * 36);
  for (let j = 0; j < nz; j++) for (let i = 0; i < nx; i++) { const x = -48 + (i / (nx - 1)) * 94, z = 25 - (j / (nz - 1)) * 48; const e = 1.7, h = world.land.height; grid.push([x, h(x, z), z, ...norm([h(x - e, z) - h(x + e, z), 2 * e, h(x, z - e) - h(x, z + e)])]); } // broad normals: tone bands should be long simple curves
  let n = 0;
  for (let j = 0; j < nz - 1; j++) for (let i = 0; i < nx - 1; i++) { const a = j * nx + i; for (const k of [a, a + 1, a + nx + 1, a, a + nx + 1, a + nx]) { hill.set(grid[k], n); n += 6; } }
  const hillBuffer = gpu.stream().set(hill), hillCount = n / 6;

  const crown = designCrown(world.oak), limbs = designLimbs(world.oak);
  // Draw order is decided once per shot, so nothing swaps places mid-shot
  const plan = world.shots.map((_, i) => {
    const cam = world.cams[i][12], z = (p) => depthOf(cam, p), trunk = z(add(world.oak.base, [0, world.oak.H * 0.4, 0]));
    return { order: [...crown].sort((a, b) => z(b.c) - z(a.c)), behind: new Set(crown.filter((m) => z(m.c) > trunk - 0.5)), plants: plantGround(world, i), trunk: z(world.oak.base) };
  });

  const far = new Flat(), tree = new Flat(), front = new Flat(), caster = new Flat(), plants = new Plants(), body = new Mesh(1 << 22), hull = new Mesh(1 << 22);
  const S = Object.fromEntries(['far', 'tree', 'front', 'caster', 'plants', 'body', 'hull', 'title'].map((k) => [k, gpu.stream()]));

  function titleQuads(title) {
    if (!title) return new Float32Array(0);
    const { cam } = title, size = 1.62, total = widthOf(title.text), out = [];
    const layer = (ox, oy, color, fade) => title.letters.forEach((l, i) => {
      if (l.ch === ' ' || l.alpha <= 0) return;
      const x = widthOf(title.text.slice(0, i + 1)) - widthOf(l.ch) / 2 - total / 2, h = (CELL / EM) / 2 * size, c = title.place((x + l.dx) * size + ox + 0.35, l.dy * size + oy + 0.62);
      // Letters never fade: they spring open and shrink away
      const a1 = l.alpha - 1, pop = l.dx < 0 ? l.alpha : 1 + 3.2 * a1 ** 3 + 2.2 * a1 ** 2, unit = (title.height * title.depth) / cam.s * h * pop;
      const R = add(mul(cam.r, Math.cos(l.rot)), mul(cam.u, Math.sin(l.rot))), Up = cross(R, cam.f), a = fade, u0 = chars.indexOf(l.ch) / chars.length, u1 = u0 + 1 / chars.length;
      const q = [[-1, 1, u0, 0], [1, 1, u1, 0], [1, -1, u1, 1], [-1, -1, u0, 1]].map(([x, y, u, v]) => [...add(c, add(mul(R, x * unit), mul(Up, y * unit))), u, v, color[0] * a, color[1] * a, color[2] * a, a]);
      for (const k of [0, 1, 2, 0, 2, 3]) out.push(...q[k]);
    });
    for (let k = 7; k > 0; k--) layer(0.016 * k, -0.016 * k, hex('#7a2a8f'), 1);
    layer(0, 0, hex('#fff4d6'), 1);
    return new Float32Array(out);
  }

  function emit(state) {
    body.reset();
    hull.reset();
    const suckers = [];
    for (let raw of [...state.pip.patches, ...state.hat.patches]) {
      if (raw.spine) { const f = flow(raw, state.pip.discs.filter((d) => d.part === raw.part)); raw = f.tube; suckers.push(...f.discs); }
      if (raw.mat === 'line' && raw.part.startsWith('eye')) { // the lid crease only shows while an eye closes; on open eyes it reads as a frown
        const eye = state.pip.eyes[raw.part === 'eyeL' ? 0 : 1], q = raw.P[3 * raw.nu + 8], el = dot(norm(sub(q, eye.c)), state.pip.U), keep = 1 - smooth(0.25, 0.6, el);
        if (keep <= 0) continue;
        const c = raw.P.slice(3 * raw.nu, 4 * raw.nu); raw = { ...raw, P: raw.P.map((x, k) => add(c[k % raw.nu], mul(sub(x, c[k % raw.nu]), keep))) };
      }
      if (raw.mat === 'spot' || raw.mat === 'blush') { // decals start at a pole that has no normal of its own
        const rim = raw.N.slice(-raw.nu), mean = norm(rim.reduce((q, n) => add(q, n), [0, 0, 0]));
        raw = { ...raw, N: raw.N.map((n, k) => (k < raw.nu ? mean : n)) };
      }
      const p = refine(raw, 3), { nu, nv, P: pos, N } = p, edged = raw.part === 'head' || raw.mat === 'eye' || raw.part.startsWith('tentacle'), m = MAT[p.mat], tube = p.part.startsWith('tentacle');
      for (let j = 0; j < nv - 1; j++) for (let i = 0; i < nu - 1; i++) { const a = j * nu + i; for (const k of [a, a + 1, a + nu + 1, a, a + nu + 1, a + nu]) { const col = [tube ? 0.001 + ((k / nu) | 0) / (nv - 1) : 0, 0, 0]; body.v(pos[k], N[k], m, col); if (edged) hull.v(pos[k], N[k], m, col); } }
    }
    for (const d of suckers) {
      const r = d.r * smooth(0.12, 0.45, dot(d.n, norm(sub(state.cam.eye, d.p)))); // edge-on suckers would only be slivers
      if (r <= 0) continue;
      const a = norm(cross(d.n, [0.3, 1, 0.2])), b = cross(a, d.n), pts = [];
      for (let i = 0; i < 18; i++) { const t = (i / 18) * Math.PI * 2; pts.push(add(d.p, add(mul(a, Math.cos(t) * r), mul(b, Math.sin(t) * r)))); }
      body.fan(pts, d.p, d.n, MAT[d.mat], () => [0, 0, 0]);
    }
  }

  return { output, render(state) {
    const { cam, t } = state, pl = plan[state.index], pipZ = depthOf(cam, state.pip.root), nodes = state.oak.nodes, lobes = state.oak.lobes;
    const wide = state.shot.camera.frame === 'wide';
    const lightM = ortho(wide ? add(world.oak.base, [0, 3, 3]) : add(state.pip.root, [1.5, 0.6, 1.5]), mul(SHADE_DIR, -1), wide ? 15 : state.shot.camera.frame === 'close' ? 6 : 8, 90);
    const u = new Float32Array(64);
    u.set(cam.vp, 0); u.set(lightM, 16); u.set([...cam.eye, t], 32); u.set([...world.sun, 0], 36); u.set([...KEY, 0], 40);
    u.set([...cam.r, cam.aspect / cam.s], 44); u.set([...cam.u, 1 / cam.s], 48); u.set([...cam.f, 0], 52); u.set([state.pip.root[0], state.pip.root[1], state.pip.root[2], 1.15], 56);
    u.set([W2, H2, 3.0 / (H * cam.s), 0], 60);
    gpu.write(scene, u); gpu.write(lightBuffer, new Float32Array(lightM));

    far.reset(); drawFar(far, world, cam, t, state.shot.title ? (q) => q[0] > 0.1 || q[1] < 0.3 : undefined); // leave clean sky behind lettering
    tree.reset();
    drawCrown(tree, pl.order, lobes, cam, KEY, t, null, 'back', world.wind.dir);
    drawCrown(tree, pl.order, lobes, cam, KEY, t, (m) => pl.behind.has(m), 'front', world.wind.dir);
    drawLimbs(tree, limbs, nodes, world.oak, cam, KEY);
    drawCrown(tree, pl.order, lobes, cam, KEY, t, (m) => !pl.behind.has(m), 'front', world.wind.dir);
    front.reset(); drawWind(front, world, state); drawLoose(front, state);
    // Shadows come from the redesigned tree, not the botanical one
    const sun = { r: norm(cross(mul(SHADE_DIR, -1), [0, 1, 0])), f: mul(SHADE_DIR, -1) }; sun.u = cross(sun.r, sun.f);
    caster.reset(); drawCrown(caster, crown, lobes, sun, KEY, t, null, 'back', world.wind.dir);
    for (const c of limbs) { const line = limbLine(c, nodes, world.oak, sun.f); caster.strip(line.map((q) => mad(q.p, q.side, q.w)), line.map((q) => mad(q.p, q.side, -q.w)), rgba('#000000')); }

    // Plants are drawn far to near, split around the tree and the octopus
    plants.reset();
    const pick = (f) => { const first = plants.count; drawPlants(plants, pl.plants, state, cam, world.wind, f); return [plants.count - first, 1, first]; };
    const z = (g) => depthOf(cam, g.p), behindTree = pick((g) => z(g) > pl.trunk), between = pick((g) => z(g) <= pl.trunk && z(g) > pipZ + 0.12), before = pick((g) => z(g) <= pl.trunk && z(g) <= pipZ + 0.12);
    emit(state);
    const title = titleQuads(state.title);
    const buf = { far: S.far.set(far.data), tree: S.tree.set(tree.data), front: S.front.set(front.data), caster: S.caster.set(caster.data), plants: S.plants.set(plants.data), body: S.body.set(body.data), hull: S.hull.set(hull.data), title: title.length ? S.title.set(title) : null };

    const enc = device.createCommandEncoder();
    let pass = enc.beginRenderPass({ colorAttachments: [], depthStencilAttachment: { view: shadow.createView(), depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'store' } });
    pass.setPipeline(cast.mesh); pass.setBindGroup(0, B.castMesh); pass.setVertexBuffer(0, buf.body); pass.draw(body.count);
    pass.setPipeline(cast.flat); pass.setBindGroup(0, B.castFlat); pass.setVertexBuffer(0, buf.caster); pass.draw(caster.count); pass.end();

    pass = enc.beginRenderPass({ colorAttachments: [{ view: msaa.createView(), resolveTarget: big.createView(), loadOp: 'clear', storeOp: 'discard' }], depthStencilAttachment: { view: depth.createView(), depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'discard' } });
    const draw = (name, buffer, count, first = 0) => { if (!count) return; pass.setPipeline(P[name]); pass.setBindGroup(0, B[name]); if (buffer) pass.setVertexBuffer(0, buffer); pass.draw(count, 1, first); };
    draw('back', null, 3);
    draw('flat', buf.far, far.count);
    if (buf.title) draw('title', buf.title, title.length / 9);
    draw('hill', hillBuffer, hillCount);
    draw('plant', buf.plants, behindTree[0], behindTree[2]);
    draw('flat', buf.tree, tree.count);
    draw('plant', buf.plants, between[0], between[2]);
    draw('hull', buf.hull, hull.count);
    draw('body', buf.body, body.count);
    draw('plant', buf.plants, before[0], before[2]);
    draw('flat', buf.front, front.count);
    pass.end();
    pass = enc.beginRenderPass({ colorAttachments: [{ view: output.createView(), loadOp: 'clear', storeOp: 'store' }] });
    pass.setPipeline(P.final); pass.setBindGroup(0, B.final); pass.draw(3); pass.end();
    device.queue.submit([enc.finish()]);
  } };
}
