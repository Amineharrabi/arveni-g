// The tabletop: sheets of cut paper stacked back to front under a lamp.
// A sheet is a bunch of 2D triangles in pixels. The GPU turns it into a mask,
// roughens the edge, blurs a shadow from it and lays it on the pile.
import { hash } from '../core.js';
import { FULLSCREEN, OVER } from '../gpu.js';

const PARAMS = 16;

export class Stack {
  constructor(W, H) { this.W = W; this.H = H; this.k = H / 1080; this.v = new Float32Array(1 << 21); this.reset(0); }
  reset(pose) { this.n = 0; this.sheets = []; this.pose = pose; this.push = [0, 0, 0]; this.about = [0, 0]; return this; }
  tri(ax, ay, bx, by, cx, cy) {
    if (this.n + 6 > this.v.length) { const b = new Float32Array(this.v.length * 2); b.set(this.v); this.v = b; }
    const v = this.v; let n = this.n;
    v[n++] = ax; v[n++] = ay; v[n++] = bx; v[n++] = by; v[n++] = cx; v[n++] = cy; this.n = n;
  }
  fan(p) {
    let x = 0, y = 0; for (const q of p) { x += q[0]; y += q[1]; } x /= p.length; y /= p.length;
    for (let i = 0; i < p.length; i++) { const a = p[i], b = p[(i + 1) % p.length]; this.tri(x, y, a[0], a[1], b[0], b[1]); }
  }
  // everything below a line, down past the bottom of the frame
  under(p) {
    const y = this.H + 60 * this.k;
    for (let i = 0; i < p.length - 1; i++) { const a = p[i], b = p[i + 1]; this.tri(a[0], a[1], b[0], b[1], b[0], y); this.tri(a[0], a[1], b[0], y, a[0], y); }
  }
  disc(x, y, rx, ry = rx, turn = 0, n = 22) {
    const c = Math.cos(turn), s = Math.sin(turn), p = [];
    for (let i = 0; i < n; i++) { const t = (i / n) * Math.PI * 2, u = Math.cos(t) * rx, w = Math.sin(t) * ry; p.push([x + u * c - w * s, y + u * s + w * c]); }
    this.fan(p);
  }
  // a strip that follows points, with a half width at each
  ribbon(p, w, round = true) {
    const L = [], R = [];
    for (let i = 0; i < p.length; i++) {
      const a = p[Math.max(0, i - 1)], b = p[Math.min(p.length - 1, i + 1)];
      const dx = b[0] - a[0], dy = b[1] - a[1], l = Math.hypot(dx, dy) || 1;
      L.push([p[i][0] - (dy / l) * w[i], p[i][1] + (dx / l) * w[i]]); R.push([p[i][0] + (dy / l) * w[i], p[i][1] - (dx / l) * w[i]]);
    }
    for (let i = 0; i < p.length - 1; i++) { this.tri(...L[i], ...R[i], ...R[i + 1]); this.tri(...L[i], ...R[i + 1], ...L[i + 1]); if (round) this.disc(p[i][0], p[i][1], w[i], w[i], 0, 12); }
    if (round) this.disc(...p.at(-1), w.at(-1), w.at(-1), 0, 12);
  }
  // gap: how far the sheet floats above what's below it, in pixels at 1080p
  sheet(color, o, draw) {
    const first = this.n, { seed = this.sheets.length, gap = 6, torn = 0, warp = 2, boil = 0.7, jitter = 0.5, turn = 0.0008, dark = 0.42, edge = 1, blur } = o;
    draw(this);
    if (this.n === first) return null;
    const v = this.v; let x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9;
    for (let i = first; i < this.n; i += 2) { x0 = Math.min(x0, v[i]); x1 = Math.max(x1, v[i]); y0 = Math.min(y0, v[i + 1]); y1 = Math.max(y1, v[i + 1]); }
    const cx = o.origin?.[0] ?? (x0 + x1) / 2, cy = o.origin?.[1] ?? (y0 + y1) / 2;
    // nobody puts a piece back exactly where it was
    const r = (i) => hash(this.pose * 31 + i, seed * 7 + 3) * 2 - 1, k = this.k;
    const ang = r(1) * turn, c = Math.cos(ang), s = Math.sin(ang), dx = r(2) * jitter * k, dy = r(3) * jitter * k;
    const [gx, gy, ga] = this.push, gc = Math.cos(ga), gs = Math.sin(ga);
    for (let i = first; i < this.n; i += 2) {
      let x = v[i] - cx, y = v[i + 1] - cy, X = cx + x * c - y * s + dx, Y = cy + x * s + y * c + dy;
      x = X - this.about[0]; y = Y - this.about[1];
      v[i] = this.about[0] + x * gc - y * gs + gx * k; v[i + 1] = this.about[1] + x * gs + y * gc + gy * k;
    }
    const sheet = { first: first / 2, count: (this.n - first) / 2, box: [x0 - 4, y0 - 4, x1 + 4, y1 + 4], color, torn, ox: cx + dx, oy: cy + dy, seed, gap: gap * k, sigma: (blur ?? 1.5 + gap * 0.62) * k, dark, warp: warp * k, boil: boil * k, ghost: 0, edge };
    if (x1 < -80 * k || y1 < -80 * k || x0 > this.W + 80 * k || y0 > this.H + 80 * k) { this.n = first; return null; }
    this.sheets.push(sheet);
    return sheet;
  }
  // One shadow for several sheets that lift off the background together
  lift(from, o) {
    const group = this.sheets.slice(from);
    if (!group.length) return;
    const last = group.at(-1), a = group[0], box = group.reduce((b, s) => [Math.min(b[0], s.box[0]), Math.min(b[1], s.box[1]), Math.max(b[2], s.box[2]), Math.max(b[3], s.box[3])], [1e9, 1e9, -1e9, -1e9]);
    this.sheets.splice(from, 0, { ...a, count: last.first + last.count - a.first, box, gap: o.gap * this.k, sigma: (o.blur ?? o.gap * 0.7) * this.k, dark: o.dark ?? 0.35, ghost: 1 });
  }
}

const COMMON = /* wgsl */`
struct Sheet { color: vec4f, place: vec4f, drop: vec4f, more: vec4f };
struct Table { size: vec4f, pose: vec4f };
@group(0) @binding(0) var<storage, read> sheets: array<Sheet>;
@group(0) @binding(1) var<uniform> T: Table;
struct F { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat) id: u32 };
@vertex fn quad(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> F {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return F(vec4f(p * 2.0 - 1.0, 0.0, 1.0), vec2f(p.x, 1.0 - p.y), id);
}
fn h2(p: vec2f) -> f32 { let q = fract(p * vec2f(0.1031, 0.1030)); let r = q + dot(q, q.yx + 33.33); return fract((r.x + r.y) * (r.x * 7.13 + r.y * 3.77 + 1.31)); }
fn smoothNoise(p: vec2f) -> f32 { let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(h2(i), h2(i + vec2f(1, 0)), u.x), mix(h2(i + vec2f(0, 1)), h2(i + vec2f(1, 1)), u.x), u.y); }
// Straight between its corners, the way scissors move: snip, turn, snip
fn snip(p: vec2f) -> f32 { let i = floor(p); let f = fract(p);
  return mix(mix(h2(i), h2(i + vec2f(1, 0)), f.x), mix(h2(i + vec2f(0, 1)), h2(i + vec2f(1, 1)), f.x), f.y); }
fn wander(q: vec2f, s: Sheet) -> vec2f {
  let sd = s.place.z * 17.3; let k = T.size.w;
  var w = (vec2f(snip(q / (34.0 * k) + sd), snip(q / (34.0 * k) + sd + 91.7)) - 0.5) * 2.0 * s.drop.w;
  let beat = T.pose.x * 5.17 + sd;
  w += (vec2f(snip(q / (23.0 * k) + beat), snip(q / (23.0 * k) - beat)) - 0.5) * 2.0 * s.more.y;
  if (s.color.w > 0.0) {
    w += (vec2f(smoothNoise(q / (13.0 * k) + sd), smoothNoise(q / (13.0 * k) + sd + 47.0)) - 0.5) * 9.0 * k * s.color.w;
    w += (vec2f(smoothNoise(q / (4.0 * k) + sd), smoothNoise(q / (4.0 * k) + sd + 11.0)) - 0.5) * 4.5 * k * s.color.w;
  }
  return w;
}`;

export async function openTable(gpu) {
  const { device, width: W, height: H } = gpu, hw = Math.ceil(W / 2), hh = Math.ceil(H / 2);
  const maskMS = gpu.texture(W, H, 'r8unorm', { samples: 4 }), mask = gpu.texture(W, H, 'r8unorm');
  const blurA = gpu.texture(hw, hh, 'r8unorm'), blurB = gpu.texture(hw, hh, 'r8unorm'), pile = gpu.texture(W, H, 'rgba16float');
  const output = gpu.texture(W, H, 'rgba8unorm', { copy: true });
  const table = gpu.uniform(8), linear = gpu.sampler(), tile = gpu.sampler({ addressModeU: 'repeat', addressModeV: 'repeat' });
  const fibre = fibres(gpu), stream = gpu.stream();
  const MAX = 512, params = device.createBuffer({ size: MAX * PARAMS * 4, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST });

  const cut = gpu.pipeline({ samples: 4, targets: ['r8unorm'], buffers: [{ arrayStride: 8, attributes: [{ shaderLocation: 0, offset: 0, format: 'float32x2' }] }], code: `
    struct Table { size: vec4f, pose: vec4f }; @group(0) @binding(0) var<uniform> T: Table;
    @vertex fn vs(@location(0) p: vec2f) -> @builtin(position) vec4f { return vec4f(p.x / T.size.x * 2.0 - 1.0, 1.0 - p.y / T.size.y * 2.0, 0.0, 1.0); }
    @fragment fn fs() -> @location(0) vec4f { return vec4f(1.0); }` });
  const blurCode = (axis) => COMMON + /* wgsl */`
    @group(0) @binding(2) var src: texture_2d<f32>; @group(0) @binding(3) var smp: sampler;
    @fragment fn fs(i: F) -> @location(0) vec4f {
      let sigma = sheets[i.id].drop.y; var sum = 0.0; var total = 0.0;
      for (var k = -9; k <= 9; k++) { let x = f32(k) / 9.0 * 2.5; let g = exp(-x * x * 0.5);
        sum += g * textureSampleLevel(src, smp, i.uv + ${axis} * x * sigma / T.size.xy, 0.0).r; total += g; }
      return vec4f(sum / total);
    }`;
  const blurX = gpu.pipeline({ vs: 'quad', targets: ['r8unorm'], code: blurCode('vec2f(1.0, 0.0)') });
  const blurY = gpu.pipeline({ vs: 'quad', targets: ['r8unorm'], code: blurCode('vec2f(0.0, 1.0)') });
  const lay = gpu.pipeline({ vs: 'quad', targets: [{ format: 'rgba16float', blend: OVER }], code: COMMON + /* wgsl */`
    @group(0) @binding(2) var mask: texture_2d<f32>; @group(0) @binding(3) var soft: texture_2d<f32>;
    @group(0) @binding(4) var fibre: texture_2d<f32>; @group(0) @binding(5) var smp: sampler; @group(0) @binding(6) var tile: sampler;
    const LAMP = vec2f(-0.86, -0.51);
    fn at(p: vec2f) -> f32 { return textureSampleLevel(mask, smp, p / T.size.xy, 0.0).r; }
    @fragment fn fs(i: F) -> @location(0) vec4f {
      let s = sheets[i.id]; let k = T.size.w; let p = i.pos.xy; let q = p - s.place.xy; let w = wander(q, s);
      let m = select(at(p + w), 0.0, s.more.x > 0.5);
      // the shadow leans away from the lamp and softens with height
      let away = -LAMP * vec2f(1.0, 1.05) * s.drop.x;
      let sh = textureSampleLevel(soft, smp, (p + w * 0.6 - away) / T.size.xy, 0.0).r;
      let near = at(p + w + LAMP * 2.6 * k) * 0.3 * (1.0 - s.more.x);
      let a = 1.0 - (1.0 - sh * s.drop.z) * (1.0 - near);
      let ink = vec3f(0.15, 0.075, 0.13);
      if (m < 0.002) { return vec4f(ink * a, a); }

      // paper: fibre, tooth, and a sheet that never lies quite flat
      let turn = s.place.z * 2.4; let r = mat2x2f(cos(turn), sin(turn), -sin(turn), cos(turn));
      let f = textureSampleLevel(fibre, tile, r * q / (1024.0 * k) + vec2f(h2(vec2f(s.place.z, 3.0)), h2(vec2f(s.place.z, 8.0))), 0.0);
      let slope = transpose(r) * (f.gb - 0.5);
      let wave = smoothNoise(q / (190.0 * k) + s.place.z) - smoothNoise(q / (190.0 * k) + s.place.z + LAMP * 0.35);
      let tone = (h2(vec2f(s.place.z, 21.0)) - 0.5) * 0.05 * s.more.z;
      var c = s.color.rgb * (1.0 + tone);
      c *= 1.0 + (f.r - 0.5) * 0.2 - dot(slope, LAMP) * 0.46 + wave * 0.17;
      c = mix(c, select(c * 0.72, mix(c, vec3f(1.0, 0.96, 0.88), 0.5), f.a > 0.5), abs(f.a - 0.5) * 0.9);

      // cut edge: the thickness of the sheet catches the lamp on one side
      let lit = m * (1.0 - at(p + w + LAMP * 1.35 * k)); let shade = m * (1.0 - at(p + w - LAMP * 1.5 * k));
      c = mix(c, mix(c, vec3f(1.0, 0.95, 0.86), 0.4), lit * s.more.w); c *= 1.0 - shade * 0.2 * s.more.w;
      // torn edge: the pale core shows where the colored face peeled back
      if (s.color.w > 0.0) {
        var inner = 1.0; let rr = (1.5 + 8.0 * smoothNoise(q / (17.0 * k) + s.place.z * 3.0) * smoothNoise(q / (5.0 * k) + 9.0)) * k * s.color.w;
        for (var j = 0; j < 10; j++) { let t = f32(j) * 0.6283; inner = min(inner, at(p + w + vec2f(cos(t), sin(t)) * rr)); }
        let core = vec3f(0.97, 0.92, 0.84) * (0.93 + (f.r - 0.5) * 0.5);
        c = mix(mix(core, c, 0.16), c, inner);
      }
      return vec4f(c * m + ink * a * (1.0 - m), m + a * (1.0 - m));
    }` });
  const photo = gpu.pipeline({ vs: 'full', targets: ['rgba8unorm'], code: FULLSCREEN + /* wgsl */`
    struct Table { size: vec4f, pose: vec4f }; @group(0) @binding(0) var pile: texture_2d<f32>; @group(0) @binding(1) var<uniform> T: Table;
    fn g(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(12.9898, 78.233))) * 43758.5453); }
    @fragment fn fs(i: Full) -> @location(0) vec4f {
      var c = textureLoad(pile, vec2i(i.pos.xy), 0).rgb;
      let d = length((i.uv - vec2f(0.33, 0.27)) * vec2f(1.0, 0.82));
      let lamp = smoothstep(1.02, 0.0, d);
      c *= mix(vec3f(0.74, 0.7, 0.76), vec3f(1.1, 1.055, 0.985), lamp);
      let v = (i.uv - 0.5) * vec2f(1.0, 0.95); c *= 1.0 - smoothstep(0.42, 0.78, length(v)) * 0.3;
      c *= T.pose.y; c += (g(i.pos.xy + T.pose.x * 3.7) - 0.5) * 0.012;
      return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), 1.0);
    }` });

  const cutBind = gpu.bind(cut, [table]), xBind = gpu.bind(blurX, [params, table, mask, linear]), yBind = gpu.bind(blurY, [params, table, blurA, linear]);
  const layBind = gpu.bind(lay, [params, table, mask, blurB, fibre, linear, tile]), photoBind = gpu.bind(photo, [pile, table]);
  const view = Object.fromEntries(Object.entries({ maskMS, mask, blurA, blurB, pile, output }).map(([k, t]) => [k, t.createView()]));

  return { output, stack: new Stack(W, H), shoot(stack) {
    const sheets = stack.sheets.slice(0, MAX), data = new Float32Array(sheets.length * PARAMS);
    sheets.forEach((s, i) => data.set([...s.color, s.torn, s.ox, s.oy, s.seed % 97, 0, s.gap, s.sigma, s.dark, s.warp, s.ghost, s.boil, 1, s.edge], i * PARAMS));
    gpu.write(params, data);
    gpu.write(table, new Float32Array([W, H, 0, H / 1080, stack.pose % 512, 1 + (hash(stack.pose, 77) - 0.5) * 0.012, 0, 0]));
    const buffer = stream.set(stack.v.subarray(0, stack.n)), enc = device.createCommandEncoder();
    const begin = (target, extra = {}) => enc.beginRenderPass({ colorAttachments: [{ view: target, loadOp: 'clear', storeOp: 'store', clearValue: [0, 0, 0, 0], ...extra }] });
    begin(view.pile).end();
    sheets.forEach((s, i) => {
      const m = Math.ceil(s.gap * 1.2 + s.sigma * 2.6 + 14 * stack.k), x0 = Math.max(0, Math.floor(s.box[0] - m)), y0 = Math.max(0, Math.floor(s.box[1] - m));
      const x1 = Math.min(W, Math.ceil(s.box[2] + m)), y1 = Math.min(H, Math.ceil(s.box[3] + m));
      if (x1 <= x0 || y1 <= y0) return;
      const half = [x0 >> 1, y0 >> 1, Math.min(hw, (x1 + 1) >> 1) - (x0 >> 1), Math.min(hh, (y1 + 1) >> 1) - (y0 >> 1)];
      let p = begin(view.maskMS, { resolveTarget: view.mask, storeOp: 'discard' });
      p.setPipeline(cut); p.setBindGroup(0, cutBind); p.setVertexBuffer(0, buffer); p.draw(s.count, 1, s.first); p.end();
      p = begin(view.blurA); p.setPipeline(blurX); p.setBindGroup(0, xBind); p.setScissorRect(...half); p.draw(3, 1, 0, i); p.end();
      p = begin(view.blurB); p.setPipeline(blurY); p.setBindGroup(0, yBind); p.setScissorRect(...half); p.draw(3, 1, 0, i); p.end();
      p = begin(view.pile, { loadOp: 'load' }); p.setPipeline(lay); p.setBindGroup(0, layBind); p.setScissorRect(x0, y0, x1 - x0, y1 - y0); p.draw(3, 1, 0, i); p.end();
    });
    const p = begin(view.output); p.setPipeline(photo); p.setBindGroup(0, photoBind); p.draw(3); p.end();
    device.queue.submit([enc.finish()]);
  } };
}

// A tile of construction paper: pressed fibres, tooth, and a few odd flecks.
function fibres(gpu) {
  const N = 1024, canvas = new OffscreenCanvas(N, N), g = canvas.getContext('2d', { willReadFrequently: true });
  let s = 1; const R = () => hash(s++, 501);
  const strands = (count, min, max, thick, alpha) => {
    for (let i = 0; i < count; i++) {
      const x = R() * N, y = R() * N, a = R() * 6.283, l = min + R() * (max - min), b = a + (R() - 0.5) * 1.8;
      g.lineWidth = thick * (0.5 + R()); g.strokeStyle = R() < 0.5 ? `rgba(255,255,255,${alpha * R()})` : `rgba(0,0,0,${alpha * R()})`;
      for (const ox of [-N, 0, N]) for (const oy of [-N, 0, N]) {
        if (x + ox < -90 || x + ox > N + 90 || y + oy < -90 || y + oy > N + 90) continue;
        g.beginPath(); g.moveTo(x + ox, y + oy);
        g.quadraticCurveTo(x + ox + Math.cos(a) * l * 0.5, y + oy + Math.sin(a) * l * 0.5, x + ox + Math.cos(a) * l * 0.5 + Math.cos(b) * l * 0.5, y + oy + Math.sin(a) * l * 0.5 + Math.sin(b) * l * 0.5); g.stroke();
      }
    }
  };
  g.fillStyle = '#808080'; g.fillRect(0, 0, N, N);
  strands(26000, 5, 34, 1.1, 0.3);
  const base = g.getImageData(0, 0, N, N).data;
  g.fillStyle = '#808080'; g.fillRect(0, 0, N, N);
  strands(900, 8, 30, 1.0, 0.85);
  const fleck = g.getImageData(0, 0, N, N).data, h = new Float32Array(N * N), out = new Uint8Array(N * N * 4);
  for (let i = 0; i < N * N; i++) h[i] = base[i * 4] / 255 + (R() - 0.5) * 0.16;
  for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
    const i = y * N + x, dx = h[y * N + ((x + 1) % N)] - h[y * N + ((x + N - 1) % N)], dy = h[((y + 1) % N) * N + x] - h[((y + N - 1) % N) * N + x];
    out[i * 4] = Math.min(255, Math.max(0, h[i] * 255)); out[i * 4 + 1] = Math.min(255, Math.max(0, 128 + dx * 90)); out[i * 4 + 2] = Math.min(255, Math.max(0, 128 + dy * 90)); out[i * 4 + 3] = fleck[i * 4];
  }
  const t = gpu.texture(N, N, 'rgba8unorm');
  gpu.device.queue.writeTexture({ texture: t }, out, { bytesPerRow: N * 4 }, [N, N]);
  return t;
}
