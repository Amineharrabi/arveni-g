// Thin WebGPU layer plus the light and color rules looks can share.
import { STRIDE, hex, mix3 } from './core.js';

export async function openGPU(width, height) {
  const adapter = await navigator.gpu?.requestAdapter({ powerPreference: 'high-performance' });
  if (!adapter) throw new Error('No GPU available to WebGPU.');
  const device = await adapter.requestDevice({
    requiredFeatures: ['float32-filterable'].filter((f) => adapter.features.has(f)),
    requiredLimits: { maxBufferSize: adapter.limits.maxBufferSize, maxStorageBufferBindingSize: adapter.limits.maxStorageBufferBindingSize },
  });
  const errors = [];
  device.lost.then((why) => { if (why.reason !== 'destroyed') fetch('/fail', { method: 'POST', body: `The graphics card dropped this worker: ${why.message}` }); });
  device.addEventListener('uncapturederror', (e) => { if (errors.length < 4) errors.push(e.error.message); });

  const g = {
    device, width, height, errors,
    texture(w, h, format, extra = {}) {
      const { layers = 1, samples = 1, mips = 1, copy = false, usage = 0 } = extra;
      return device.createTexture({ size: [w, h, layers], format, sampleCount: samples, mipLevelCount: mips,
        usage: GPUTextureUsage.RENDER_ATTACHMENT | (samples === 1 ? GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST : 0) | (copy ? GPUTextureUsage.COPY_SRC : 0) | usage });
    },
    uniform: (floats) => device.createBuffer({ size: Math.ceil(floats / 4) * 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST }),
    write: (buffer, data) => device.queue.writeBuffer(buffer, 0, data.buffer, data.byteOffset, data.byteLength),
    // A vertex buffer that grows when it has to
    stream() {
      let buffer = null;
      return { set(data) {
        if (!data.byteLength) return buffer;
        if (!buffer || buffer.size < data.byteLength) { buffer?.destroy(); buffer = device.createBuffer({ size: Math.ceil(data.byteLength * 1.3 / 16) * 16, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST }); }
        g.write(buffer, data); return buffer;
      }, get buffer() { return buffer; } };
    },
    shader: (code) => device.createShaderModule({ code }),
    sampler: (o = {}) => device.createSampler({ magFilter: 'linear', minFilter: 'linear', mipmapFilter: 'linear', ...o }),
    pipeline({ code, vs = 'vs', fs = 'fs', targets, buffers = [], depth, samples = 1, topology = 'triangle-list' }) {
      const module = typeof code === 'string' ? g.shader(code) : code;
      return device.createRenderPipeline({
        layout: 'auto', vertex: { module, entryPoint: vs, buffers }, primitive: { topology }, multisample: { count: samples },
        ...(targets ? { fragment: { module, entryPoint: fs, targets: targets.map((t) => (typeof t === 'string' ? { format: t } : t)) } } : {}),
        ...(depth ? { depthStencil: { format: 'depth32float', depthWriteEnabled: true, depthCompare: 'less', ...depth } } : {}),
      });
    },
    // entries: buffers, textures or samplers in binding order
    bind: (pipeline, entries, group = 0) => device.createBindGroup({ layout: pipeline.getBindGroupLayout(group),
      entries: entries.map((e, i) => (e === null ? null : { binding: i, resource: e instanceof GPUBuffer ? { buffer: e } : e instanceof GPUTexture ? e.createView() : e })).filter(Boolean) }),
    async read(texture) {
      const row = Math.ceil((width * 4) / 256) * 256;
      const buffer = device.createBuffer({ size: row * height, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
      const enc = device.createCommandEncoder();
      enc.copyTextureToBuffer({ texture }, { buffer, bytesPerRow: row }, [width, height]);
      device.queue.submit([enc.finish()]);
      await buffer.mapAsync(GPUMapMode.READ);
      const src = new Uint8Array(buffer.getMappedRange()), out = new Uint8Array(width * height * 4);
      if (row === width * 4) out.set(src); else for (let y = 0; y < height; y++) out.set(src.subarray(y * row, y * row + width * 4), y * width * 4);
      buffer.unmap(); buffer.destroy();
      return out;
    },
  };
  return g;
}

export const OVER = { color: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' }, alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' } }; // premultiplied
export const MESH_LAYOUT = { arrayStride: STRIDE * 4, attributes: [
  { shaderLocation: 0, offset: 0, format: 'float32x3' }, { shaderLocation: 1, offset: 12, format: 'float32x3' },
  { shaderLocation: 2, offset: 24, format: 'float32x3' }, { shaderLocation: 3, offset: 36, format: 'float32' }] };

export const FULLSCREEN = /* wgsl */`
struct Full { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn full(@builtin(vertex_index) i: u32) -> Full {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Full(vec4f(p * 2.0 - 1.0, 0.0, 1.0), vec2f(p.x, 1.0 - p.y));
}`;

// ---------------------------------------------------------------- materials
// A material is five steps from deep shadow to full light, the way a painter mixes them.
export const MATERIALS = ['grass', 'leaf', 'bark', 'skin', 'spot', 'blush', 'sucker', 'eye', 'iris', 'pupil', 'glint', 'line', 'felt', 'band', 'lining', 'sea', 'headland', 'flower', 'title'];
export const MAT = Object.fromEntries(MATERIALS.map((m, i) => [m, i]));

export function rampFrom(base, shadow, light, depth = 1) {
  const b = hex(base), s = hex(shadow), l = hex(light), dark = (k) => b.map((c) => c * k);
  return [mix3(dark(0.34), s, 0.5 * depth), mix3(dark(0.66), s, 0.26 * depth), b, mix3(b, l, 0.42), mix3(b, l, 0.78)];
}
export function packRamps(table) {
  const out = new Float32Array(MATERIALS.length * 20);
  MATERIALS.forEach((m, i) => (table[m] ?? table.grass).forEach((c, k) => { out.set(c, i * 20 + k * 4); out[i * 20 + k * 4 + 3] = 1; }));
  return out;
}
export const meshMaterials = (patches) => patches.map((p) => ({ ...p, mat: typeof p.mat === 'string' ? MAT[p.mat] : p.mat }));

// ------------------------------------------------------------- shared shading
export const SCENE_FLOATS = 16 * 2 + 4 * 6;
export function packScene(cam, light, sun, key, t, size, extra = [0, 0, 0, 0]) {
  const o = new Float32Array(SCENE_FLOATS);
  o.set(cam.vp, 0); o.set(light, 16); o.set([...cam.eye, t], 32); o.set([...sun, cam.s], 36); o.set([...key, cam.aspect], 40);
  o.set([size[0], size[1], 1 / size[0], 1 / size[1]], 44); o.set(extra, 48); o.set([...cam.f, 0], 52);
  return o;
}
export const SCENE = /* wgsl */`
struct Scene { vp: mat4x4f, light: mat4x4f, eye: vec4f, sun: vec4f, key: vec4f, size: vec4f, extra: vec4f, forward: vec4f };
struct Ramps { c: array<vec4f, ${MATERIALS.length * 5}> };
@group(0) @binding(0) var<uniform> S: Scene;
@group(0) @binding(1) var<uniform> R: Ramps;
@group(0) @binding(2) var shadowMap: texture_depth_2d;
@group(0) @binding(3) var shadowSampler: sampler_comparison;

fn hash1(n: f32) -> f32 { return fract(sin(n * 127.1) * 43758.5453); }
fn hash2(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
fn vnoise(p: vec2f) -> f32 {
  let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash2(i), hash2(i + vec2f(1, 0)), u.x), mix(hash2(i + vec2f(0, 1)), hash2(i + vec2f(1, 1)), u.x), u.y);
}
fn fbm2(p: vec2f) -> f32 { return vnoise(p) * 0.55 + vnoise(p * 2.03 + 7.1) * 0.29 + vnoise(p * 4.1 + 3.7) * 0.16; }

fn ramp(mat: f32, l: f32) -> vec3f {
  let x = clamp(l, 0.0, 1.0) * 4.0; let i = min(3.0, floor(x)); let k = i32(mat + 0.5) * 5 + i32(i);
  return mix(R.c[k].rgb, R.c[k + 1].rgb, smoothstep(0.0, 1.0, x - i));
}
fn shadowAt(p: vec3f, spread: f32) -> f32 {
  let q = S.light * vec4f(p, 1.0); let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
  var s = 0.0;
  for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
    s += textureSampleCompareLevel(shadowMap, shadowSampler, uv + vec2f(f32(x), f32(y)) * spread / 4096.0, q.z - 0.0012);
  } }
  if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) { return 1.0; }
  return s / 25.0;
}
// How bright a surface reads, 0 to 1. The sun is low, so form comes from the cheated key light.
fn lightAt(p: vec3f, n0: vec3f, mat: f32, spread: f32) -> f32 {
  let v = normalize(S.eye.xyz - p); let n = select(-n0, n0, dot(n0, v) > -0.15);
  let sh = shadowAt(p + n * 0.04, spread);
  let wrap = clamp((dot(n, S.key.xyz) + 0.32) / 1.32, 0.0, 1.0);
  var l = 0.07 + 0.2 * (0.5 + 0.5 * n.y) + 0.6 * wrap * mix(0.42, 1.0, sh);
  let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * max(0.0, dot(n, S.sun.xyz) * 0.7 + 0.45);
  l += rim * mix(0.12, 0.6, sh);
  if (mat < 1.5) { l += 0.3 * sh * pow(max(dot(-v, S.sun.xyz), 0.0), 3.0); }
  return l;
}
`;
