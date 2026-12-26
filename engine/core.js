// Small math kit: vectors, curves, deterministic randomness, meshes.

export const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const mul = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
export const mad = (a, b, s) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s];
export const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const len = (a) => Math.hypot(a[0], a[1], a[2]);
export const norm = (a) => { const l = len(a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };
export const mix = (a, b, t) => a + (b - a) * t;
export const mix3 = (a, b, t) => [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)];
export const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
export const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a)); return t * t * (3 - 2 * t); };
export const TAU = Math.PI * 2;

export function rotate(v, axis, angle) {
  const c = Math.cos(angle), s = Math.sin(angle);
  return add(add(mul(v, c), mul(cross(axis, v), s)), mul(axis, dot(axis, v) * (1 - c)));
}

export function rng(seed) {
  let a = (seed * 0x9e3779b1) >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function hash3(x, y, z) {
  let h = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(z, 2147483647);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
export const hash = (i, j = 0) => hash3(i | 0, j | 0, 7);

// Smooth noise in -1..1
export function noise(x, y = 0, z = 0) {
  const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z);
  let u = x - xi, v = y - yi, w = z - zi;
  u = u * u * (3 - 2 * u); v = v * v * (3 - 2 * v); w = w * w * (3 - 2 * w);
  const l = (a, b, t) => a + (b - a) * t;
  const c = (i, j, k) => hash3(xi + i, yi + j, zi + k);
  return l(l(l(c(0, 0, 0), c(1, 0, 0), u), l(c(0, 1, 0), c(1, 1, 0), u), v),
    l(l(c(0, 0, 1), c(1, 0, 1), u), l(c(0, 1, 1), c(1, 1, 1), u), v), w) * 2 - 1;
}
export const fbm = (x, y = 0, z = 0) => noise(x, y, z) * 0.55 + noise(x * 2.1, y * 2.1, z * 2.1) * 0.28 + noise(x * 4.3, y * 4.3, z * 4.3) * 0.17;

export function bezier(a, b, c, d, t) {
  const s = 1 - t, x = s * s * s, y = 3 * s * s * t, z = 3 * s * t * t, w = t * t * t;
  return [a[0] * x + b[0] * y + c[0] * z + d[0] * w, a[1] * x + b[1] * y + c[1] * z + d[1] * w, a[2] * x + b[2] * y + c[2] * z + d[2] * w];
}

// Smooth curve through evenly spaced values
export function spline(points, t) {
  const n = points.length - 1, f = clamp(t) * n, i = Math.min(n - 1, Math.floor(f)), u = f - i;
  const p = (k) => points[clamp(k, 0, n)];
  const g = (a, b, c, d) => 0.5 * (2 * b + (c - a) * u + (2 * a - 5 * b + 4 * c - d) * u * u + (3 * b - a - 3 * c + d) * u * u * u);
  const [a, b, c, d] = [p(i - 1), p(i), p(i + 1), p(i + 2)];
  return Array.isArray(b) ? b.map((_, k) => g(a[k], b[k], c[k], d[k])) : g(a, b, c, d);
}

export function hex(h) { const n = parseInt(h.slice(1), 16); return [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255]; }

// ------------------------------------------------------------------- camera

export function camera(eye, target, fov, aspect, roll = 0) {
  const f = norm(sub(target, eye));
  let r = norm(cross(f, [0, 1, 0]));
  let u = cross(r, f);
  if (roll) { r = rotate(r, f, roll); u = rotate(u, f, roll); }
  const s = 1 / Math.tan((fov * Math.PI) / 360), near = 0.1, far = 4000;
  const view = [r[0], u[0], -f[0], 0, r[1], u[1], -f[1], 0, r[2], u[2], -f[2], 0, -dot(r, eye), -dot(u, eye), dot(f, eye), 1];
  const proj = [s / aspect, 0, 0, 0, 0, s, 0, 0, 0, 0, far / (near - far), -1, 0, 0, (near * far) / (near - far), 0];
  return { eye, target, fov, aspect, f, r, u, s, vp: matmul(proj, view) };
}
export function ortho(center, dir, half, depth) {
  const f = norm(dir), r = norm(cross(f, [0, 1, 0])), u = cross(r, f), eye = mad(center, f, -depth / 2);
  const view = [r[0], u[0], -f[0], 0, r[1], u[1], -f[1], 0, r[2], u[2], -f[2], 0, -dot(r, eye), -dot(u, eye), dot(f, eye), 1];
  return matmul([1 / half, 0, 0, 0, 0, 1 / half, 0, 0, 0, 0, -1 / depth, 0, 0, 0, 0, 1], view);
}
export function matmul(a, b) {
  const o = new Array(16).fill(0);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) o[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k];
  return o;
}
export const depthOf = (cam, p) => (p[0] - cam.eye[0]) * cam.f[0] + (p[1] - cam.eye[1]) * cam.f[1] + (p[2] - cam.eye[2]) * cam.f[2];
export function project(cam, p) {
  const d = sub(p, cam.eye), z = dot(d, cam.f);
  return [(dot(d, cam.r) * cam.s) / cam.aspect / z, (dot(d, cam.u) * cam.s) / z, z];
}
export function unproject(cam, x, y, z) {
  return add(cam.eye, add(mul(cam.f, z), add(mul(cam.r, (x * z * cam.aspect) / cam.s), mul(cam.u, (y * z) / cam.s))));
}

// ------------------------------------------------------------------- meshes

export const STRIDE = 10; // position 3, normal 3, color 3, material 1

export class Mesh {
  constructor(size = 1 << 16) { this.a = new Float32Array(size); this.n = 0; }
  reset() { this.n = 0; return this; }
  get count() { return this.n / STRIDE; }
  get data() { return this.a.subarray(0, this.n); }
  v(p, nrm, mat, col = [0, 0, 0]) {
    if (this.n + STRIDE > this.a.length) { const b = new Float32Array(this.a.length * 2); b.set(this.a); this.a = b; }
    const a = this.a; let n = this.n;
    a[n++] = p[0]; a[n++] = p[1]; a[n++] = p[2]; a[n++] = nrm[0]; a[n++] = nrm[1]; a[n++] = nrm[2];
    a[n++] = col[0]; a[n++] = col[1]; a[n++] = col[2]; a[n++] = mat; this.n = n;
  }
  tri(a, b, c, nrm, mat, col, colB = col, colC = col) { this.v(a, nrm, mat, col); this.v(b, nrm, mat, colB); this.v(c, nrm, mat, colC); }
  patch(p, col) {
    const { nu, nv, P, N, mat } = p;
    for (let j = 0; j < nv - 1; j++) for (let i = 0; i < nu - 1; i++) {
      const a = j * nu + i, b = a + 1, c = a + nu, d = c + 1;
      for (const k of [a, b, d, a, d, c]) this.v(P[k], N[k], mat, col);
    }
  }
  // Flat outline filled around its middle
  fan(points, center, nrm, mat, colorAt) {
    const cc = colorAt(center);
    for (let i = 0; i < points.length; i++) {
      const a = points[i], b = points[(i + 1) % points.length];
      this.v(center, nrm, mat, cc); this.v(a, nrm, mat, colorAt(a)); this.v(b, nrm, mat, colorAt(b));
    }
  }
}

// A patch is a grid of surface points. Looks can fill it, paint along it or cut it out.
export function patch(mat, nu, nv, at, { outward, part = '', wrap = false } = {}) {
  const P = [], N = [];
  for (let j = 0; j < nv; j++) for (let i = 0; i < nu; i++) P.push(at(i / (nu - 1), j / (nv - 1)));
  for (let j = 0; j < nv; j++) for (let i = 0; i < nu; i++) {
    const right = i + 1 < nu ? i + 1 : wrap ? 1 : i, left = i > 0 ? i - 1 : wrap ? nu - 2 : 0;
    const du = sub(P[j * nu + right], P[j * nu + left]);
    const dv = sub(P[Math.min(nv - 1, j + 1) * nu + i], P[Math.max(0, j - 1) * nu + i]);
    let n = cross(du, dv);
    const p = P[j * nu + i];
    if (len(n) < 1e-9) n = outward ? sub(p, outward) : [0, 1, 0];
    n = norm(n);
    if (outward && dot(n, sub(p, outward)) < 0) n = mul(n, -1);
    N.push(n);
  }
  return { mat, nu, nv, P, N, part };
}
export function onPatch(p, u, v) {
  const x = clamp(u) * (p.nu - 1), y = clamp(v) * (p.nv - 1);
  const i = Math.min(p.nu - 2, x | 0), j = Math.min(p.nv - 2, y | 0), k = j * p.nu + i;
  const fx = x - i, fy = y - j;
  const g = (A) => mix3(mix3(A[k], A[k + 1], fx), mix3(A[k + p.nu], A[k + p.nu + 1], fx), fy);
  return { p: g(p.P), n: norm(g(p.N)), dir: norm(sub(p.P[k + p.nu], p.P[k])), across: norm(sub(p.P[k + 1], p.P[k])) };
}
