// Clay: the plain view of the world, for checking shape, light and staging.
// Gouache also uses this pass as its underdrawing.
import { Mesh, ortho, sub, mad, norm, mul, cross, add } from '../core.js';
import { ringAt } from '../world/oak.js';
import { KEY } from '../world/land.js';
import { MAT, MATERIALS, MESH_LAYOUT, SCENE, SCENE_FLOATS, meshMaterials, packRamps, packScene, rampFrom } from '../gpu.js';

export const CLAY = {
  shadow: '#2b2f5e', light: '#ffd27a',
  base: { grass: '#6d8743', leaf: '#66803a', bark: '#7a5140', spot: '#b8423f', blush: '#f4866a', sucker: '#ffd3b0', eye: '#fff3dc', iris: '#e2a03c', pupil: '#1c1428', glint: '#ffffff', line: '#4a1a2c', lining: '#191a30', sea: '#8d86ac', headland: '#8a76a2', flower: '#f7d9c0', title: '#fff1d0' },
};
export function ramps(world, palette, colors) {
  const t = Object.values(world.film.place.things), octo = t.find((x) => x.kind === 'octopus'), hat = t.find((x) => x.kind === 'bowler');
  const base = { ...palette.base, skin: colors[octo?.skin ?? 'coral'], felt: colors[hat?.felt ?? 'ink'], band: colors[hat?.band ?? 'cream'] };
  const table = Object.fromEntries(MATERIALS.map((m) => [m, rampFrom(base[m] ?? '#ff00ff', palette.shadow, palette.light, palette.depth)]));
  for (const flat of ['pupil', 'glint', 'line']) { const c = rampFrom(base[flat], base[flat], base[flat])[2]; table[flat] = [c, c, c, c, c]; }
  table.eye[0] = table.eye[1]; // whites never go black
  return table;
}

// Everything solid, as triangles
export function solid(world, state, mesh, { leaves = true, ground = true } = {}) {
  mesh.reset();
  const { oak } = world, nodes = state.oak.nodes;
  if (ground) mesh.patch({ ...world.land.hill, mat: MAT.grass });
  const rings = new Map(), ring = (i, s) => { const k = i * 16 + s; let r = rings.get(k); if (!r) rings.set(k, (r = ringAt(oak, nodes, i, s))); return r; };
  for (let i = 1; i < nodes.length; i++) {
    const s = oak.radius[i] > 0.12 ? 14 : oak.radius[i] > 0.04 ? 7 : 4, a = ring(oak.parent[i], s), b = ring(i, s);
    for (let k = 0; k < s; k++) {
      const m = (k + 1) % s;
      mesh.v(a.P[k], a.N[k], MAT.bark); mesh.v(a.P[m], a.N[m], MAT.bark); mesh.v(b.P[m], b.N[m], MAT.bark);
      mesh.v(a.P[k], a.N[k], MAT.bark); mesh.v(b.P[m], b.N[m], MAT.bark); mesh.v(b.P[k], b.N[k], MAT.bark);
    }
  }
  if (leaves) for (let i = 0; i < oak.leaves.length; i++) {
    const l = oak.leaves[i], p = state.oak.leaf(i), a = norm(cross(l.n, [Math.sin(l.seed * 40), 0.4, Math.cos(l.seed * 40)])), b = cross(a, l.n), s = l.size;
    const q = [mad(p, a, s), mad(p, b, s * 0.55), mad(p, a, -s), mad(p, b, -s * 0.55)];
    mesh.tri(q[0], q[1], q[2], l.n, MAT.leaf); mesh.tri(q[0], q[2], q[3], l.n, MAT.leaf);
  }
  for (const f of state.loose) {
    const a = [Math.cos(f.spin), Math.sin(f.spin), 0.3], b = norm(cross(a, [Math.sin(f.tilt), 0.2, Math.cos(f.tilt)])), s = f.size * f.fade, n = norm(cross(a, b));
    mesh.tri(mad(f.p, a, s), mad(f.p, b, s * 0.6), mad(f.p, a, -s), n, MAT.leaf); mesh.tri(mad(f.p, a, s), mad(f.p, a, -s), mad(f.p, b, -s * 0.6), n, MAT.leaf);
  }
  return character(state, mesh);
}
export function character(state, mesh) {
  for (const p of meshMaterials([...state.pip.patches, ...state.hat.patches])) mesh.patch(p);
  for (const d of state.pip.discs) {
    const a = norm(cross(d.n, [0.3, 1, 0.2])), b = cross(a, d.n), pts = [];
    for (let i = 0; i < 9; i++) { const t = (i / 9) * Math.PI * 2; pts.push(add(d.p, add(mul(a, Math.cos(t) * d.r), mul(b, Math.sin(t) * d.r)))); }
    mesh.fan(pts, d.p, d.n, MAT[d.mat], () => [0, 0, 0]);
  }
  return mesh;
}

export const lightMatrix = (world, state) => {
  const close = state.shot.camera.frame !== 'wide', c = close ? add(state.pip.root, [0, 1, 0]) : add(world.oak.base, [0, 4, 1]);
  return ortho(c, mul(world.sun, -1), close ? 11 : 14, 90);
};

export const SKY = /* wgsl */`
// Dusk: warm at the horizon by the sun, cooling upward and away from it
fn skyBase(d: vec3f) -> vec3f {
  let e = asin(clamp(d.y, -1.0, 1.0)); let ang = acos(clamp(dot(d, S.sun.xyz), -1.0, 1.0));
  let near = exp(-ang * 1.5);
  var c = mix(vec3f(0.99, 0.75, 0.49), vec3f(0.95, 0.56, 0.45), smoothstep(0.02, 0.17, e));
  c = mix(c, vec3f(0.71, 0.43, 0.56), smoothstep(0.13, 0.36, e));
  c = mix(c, vec3f(0.36, 0.33, 0.57), smoothstep(0.3, 0.66, e));
  c = mix(c, vec3f(0.19, 0.23, 0.45), smoothstep(0.6, 1.15, e));
  c = mix(c, c * vec3f(0.8, 0.83, 1.06), (1.0 - near) * 0.55);
  c = mix(c, vec3f(1.0, 0.83, 0.5), clamp(exp(-ang * 5.2) * 0.95, 0.0, 1.0));
  return c;
}
fn skyColor(d: vec3f) -> vec3f {
  let ang = acos(clamp(dot(d, S.sun.xyz), -1.0, 1.0));
  return mix(skyBase(d), vec3f(1.0, 0.95, 0.76), smoothstep(0.075, 0.062, ang));
}
fn haze(c: vec3f, p: vec3f) -> vec3f {
  let v = p - S.eye.xyz; let dist = length(v); let d = v / dist;
  let flat_ = normalize(vec3f(d.x, 0.045, d.z));
  return mix(c, skyBase(flat_), 1.0 - exp(-max(dist - 14.0, 0.0) * 0.0026));
}`;

export const CLAY_WGSL = SCENE + SKY + /* wgsl */`
struct V { @builtin(position) pos: vec4f, @location(0) world: vec3f, @location(1) n: vec3f, @location(2) @interpolate(flat) mat: f32 };
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) c: vec3f, @location(3) m: f32) -> V { return V(S.vp * vec4f(p, 1.0), p, n, m); }
struct O { @location(0) color: vec4f, @location(1) info: vec4f };
@fragment fn fs(i: V) -> O {
  let l = lightAt(i.world, normalize(i.n), i.mat, 1.6);
  return O(vec4f(haze(ramp(i.mat, l), i.world), 1.0), vec4f((i.mat + 1.0) / 32.0, l, 0.0, 1.0));
}
struct B { @builtin(position) pos: vec4f, @location(0) d: vec3f };
@vertex fn backVs(@builtin(vertex_index) i: u32) -> B {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
  let right = normalize(cross(S.forward.xyz, vec3f(0.0, 1.0, 0.0))); let up = cross(right, S.forward.xyz);
  return B(vec4f(p, 0.99999, 1.0), S.forward.xyz + right * p.x * S.key.w / S.sun.w + up * p.y / S.sun.w);
}
fn seaColor(d: vec3f) -> vec3f {
  let mirror = normalize(vec3f(d.x, max(0.02, -d.y * 1.4), d.z));
  let away = acos(clamp(dot(normalize(vec2f(d.x, d.z)), normalize(S.sun.xz)), -1.0, 1.0));
  var c = mix(skyBase(mirror) * vec3f(0.74, 0.74, 0.9), vec3f(0.3, 0.33, 0.55), 0.38);
  let far = 14.0 / max(0.002, -d.y); let ripple = vnoise(vec2f(d.x * far * 0.12, far * 0.5 + S.eye.w * 0.6));
  return mix(c, vec3f(1.0, 0.83, 0.52), smoothstep(0.5, 0.78, ripple) * exp(-away * 9.0) + 0.35 * exp(-away * 12.0));
}
@fragment fn backFs(i: B) -> O {
  let d = normalize(i.d);
  if (d.y < 0.0) { return O(vec4f(seaColor(d), 1.0), vec4f(${(MAT.sea + 1) / 32}, 0.5, 0.0, 1.0)); }
  return O(vec4f(skyColor(d), 1.0), vec4f(0.0, 1.0, 0.0, 1.0));
}`;

export function headlandMesh(world, mesh) {
  for (const h of world.land.headlands) for (let i = 0; i < h.pts.length - 1; i++) {
    const a = h.pts[i], b = h.pts[i + 1], n = norm([-0.4, 0.5, 0.8]), c = [a[0], -14, a[2]], d = [b[0], -14, b[2]];
    mesh.tri(a, b, d, n, MAT.headland); mesh.tri(a, d, c, n, MAT.headland);
  }
  return mesh;
}

// Renders the shadow map and the lit world into textures other looks can read
export function worldPass(gpu, world, table) {
  const { device } = gpu, W = gpu.width, H = gpu.height;
  const scene = gpu.uniform(SCENE_FLOATS), rampBuffer = gpu.uniform(MATERIALS.length * 20);
  gpu.write(rampBuffer, packRamps(table));
  const shadow = gpu.texture(4096, 4096, 'depth32float'), depth = gpu.texture(W, H, 'depth32float');
  const color = gpu.texture(W, H, 'rgba16float'), info = gpu.texture(W, H, 'rgba16float');
  const compare = gpu.sampler({ compare: 'less' }), module = gpu.shader(CLAY_WGSL);
  const targets = ['rgba16float', 'rgba16float'];
  const main = gpu.pipeline({ code: module, targets, buffers: [MESH_LAYOUT], depth: {} });
  const back = gpu.pipeline({ code: module, vs: 'backVs', fs: 'backFs', targets, depth: { depthWriteEnabled: false, depthCompare: 'always' } });
  const cast = gpu.pipeline({ code: `@group(0) @binding(0) var<uniform> m: mat4x4f; @vertex fn vs(@location(0) p: vec3f) -> @builtin(position) vec4f { return m * vec4f(p, 1.0); }`, buffers: [{ ...MESH_LAYOUT, attributes: MESH_LAYOUT.attributes.slice(0, 1) }], depth: {} });
  const lightBuffer = gpu.uniform(16), castBind = gpu.bind(cast, [lightBuffer]);
  const bind = gpu.bind(main, [scene, rampBuffer, shadow, compare]), backBind = gpu.bind(back, [scene]);
  const mesh = new Mesh(1 << 23), stream = gpu.stream();
  return {
    scene, rampBuffer, shadow, compare, depth, color, info, mesh,
    draw(enc, state, options) {
      const light = lightMatrix(world, state);
      gpu.write(lightBuffer, new Float32Array(light));
      gpu.write(scene, packScene(state.cam, light, world.sun, KEY, state.t, [W, H]));
      solid(world, state, mesh, options); headlandMesh(world, mesh);
      const buffer = stream.set(mesh.data);
      let pass = enc.beginRenderPass({ colorAttachments: [], depthStencilAttachment: { view: shadow.createView(), depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'store' } });
      pass.setPipeline(cast); pass.setBindGroup(0, castBind); pass.setVertexBuffer(0, buffer); pass.draw(mesh.count); pass.end();
      pass = enc.beginRenderPass({ colorAttachments: [color, info].map((t) => ({ view: t.createView(), loadOp: 'clear', storeOp: 'store', clearValue: [0, 0, 0, 1] })), depthStencilAttachment: { view: depth.createView(), depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'store' } });
      pass.setPipeline(back); pass.setBindGroup(0, backBind); pass.draw(3);
      pass.setPipeline(main); pass.setBindGroup(0, bind); pass.setVertexBuffer(0, buffer); pass.draw(mesh.count); pass.end();
      return device;
    },
  };
}

export const motion = {};
export async function create({ gpu, world, colors }) {
  const pass = worldPass(gpu, world, ramps(world, CLAY, colors));
  const { FULLSCREEN } = await import('../gpu.js');
  const out = gpu.texture(gpu.width, gpu.height, 'rgba8unorm', { copy: true });
  const show = gpu.pipeline({ code: FULLSCREEN + `@group(0) @binding(0) var t: texture_2d<f32>; @fragment fn fs(i: Full) -> @location(0) vec4f { return textureLoad(t, vec2i(i.pos.xy), 0); }`, vs: 'full', targets: ['rgba8unorm'] });
  const bind = gpu.bind(show, [pass.color]);
  return { output: out, render(state) {
    const enc = gpu.device.createCommandEncoder();
    pass.draw(enc, state);
    const p = enc.beginRenderPass({ colorAttachments: [{ view: out.createView(), loadOp: 'clear', storeOp: 'store' }] });
    p.setPipeline(show); p.setBindGroup(0, bind); p.draw(3); p.end();
    gpu.device.queue.submit([enc.finish()]);
  } };
}
