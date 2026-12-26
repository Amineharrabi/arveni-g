// Shape language of the vector look: every form is redrawn as a designed flat shape.
import { add, sub, mul, mad, norm, dot, cross, mix, mix3, clamp, smooth, hex, rng, noise, spline, depthOf, project, camera, len, TAU } from '../core.js';

export const rgba = (h, a = 1) => [...hex(h), a];
const blend = (a, b, t) => a.map((x, i) => mix(x, b[i], t));

// A growing list of flat colored triangles in world space
export class Flat {
  constructor() { this.a = new Float32Array(1 << 18); this.n = 0; }
  reset() { this.n = 0; return this; }
  get count() { return this.n / 7; }
  get data() { return this.a.subarray(0, this.n); }
  v(p, c) {
    if (this.n + 7 > this.a.length) { const b = new Float32Array(this.a.length * 2); b.set(this.a); this.a = b; }
    const a = this.a, k = c[3] ?? 1; let n = this.n;
    a[n++] = p[0]; a[n++] = p[1]; a[n++] = p[2]; a[n++] = c[0] * k; a[n++] = c[1] * k; a[n++] = c[2] * k; a[n++] = k; this.n = n;
  }
  tri(a, b, c, ca, cb = ca, cc = ca) { this.v(a, ca); this.v(b, cb); this.v(c, cc); }
  quad(a, b, c, d, ca, cb = ca, cc = cb, cd = ca) { this.tri(a, b, c, ca, cb, cc); this.tri(a, c, d, ca, cc, cd); }
  fan(points, center, at) {
    const f = typeof at === 'function' ? at : () => at, cc = f(center);
    for (let i = 0; i < points.length; i++) { const a = points[i], b = points[(i + 1) % points.length]; this.tri(center, a, b, cc, f(a), f(b)); }
  }
  strip(A, B, ca, cb = ca) {
    const f = (c, i) => (typeof c === 'function' ? c(i) : c);
    for (let i = 0; i < A.length - 1; i++) this.quad(A[i], B[i], B[i + 1], A[i + 1], f(ca, i), f(cb, i), f(cb, i + 1), f(ca, i + 1));
  }
}

// ------------------------------------------------------------------ foliage
// A crown mass has an edge made of leaf tips: convex sides that meet in a point.
const TIP = [0, 0.012, 0.035, 0.07, 0.12, 0.18, 0.25, 0.33, 0.42, 0.51, 0.6, 0.67, 0.74, 0.81, 0.87, 0.92, 0.96, 0.985];
function leafyEdge(R, tips, amp) {
  const w = Array.from({ length: tips }, () => 0.7 + R() * 0.6), sum = w.reduce((a, b) => a + b, 0), out = [];
  const h = [R() * TAU, R() * TAU, 0.05 + R() * 0.04, 0.03 + R() * 0.03];
  let a = R() * TAU;
  for (let k = 0; k < tips; k++) {
    const span = (w[k] / sum) * TAU, tall = amp * (0.75 + R() * 0.5), peak = 0.6;
    for (const u of TIP) {
      const x = u < peak ? u / peak : 1 - (u - peak) / (1 - peak);
      out.push({ a: a + u * span, base: 1 + h[2] * Math.sin(2 * (a + u * span) + h[0]) + h[3] * Math.sin(3 * (a + u * span) + h[1]), tip: tall * (Math.max(0, x) ** 0.62 - 0.45), k, x });
    }
    a += span;
  }
  return out;
}

export function designCrown(oak) {
  const heart = oak.crown;
  return oak.lobes.map((l, i) => {
    const R = rng(i * 13 + 77), tips = 13 + Math.round(R() * 4);
    return {
      i, r: l.r * 1.1, node: l.node, c: l.c, off: sub(l.c, heart), ph: R() * TAU,
      back: leafyEdge(R, tips, 0.17), body: leafyEdge(R, tips, 0.17), mid: leafyEdge(R, 12, 0.2),
      lights: [[0.1, 0.56, 0.42], [0.62, 0.62, 0.25], [-0.5, 0.64, 0.24]].map(([da, d, s]) => ({ da: da + (R() - 0.5) * 0.3, d, s: s * (0.9 + R() * 0.2), edge: leafyEdge(R, 9, 0.26) })),
      glyphs: Array.from({ length: 9 }, (_, k) => ({ a: (k / 9) * TAU + R() * 0.5, d: 0.97 + R() * 0.16, tilt: (R() - 0.5) * 1.3, size: 0.24 + R() * 0.14, tone: R(), ph: R() * TAU })),
      sparks: Array.from({ length: 5 }, () => ({ a: (R() - 0.5) * 2.2, d: 0.25 + R() * 0.45, tilt: (R() - 0.5) * 2, size: 0.16 + R() * 0.08 })),
      dusk: Array.from({ length: 7 }, () => ({ a: Math.PI + (R() - 0.5) * 2.5, d: 0.3 + R() * 0.5, tilt: (R() - 0.5) * 1.6, size: 0.17 + R() * 0.1 })),
    };
  });
}

// Outline points of an edge, drawn on the plane facing the camera
function ring(edge, c, r, cam, { squash = 0.84, wind = 0, t = 0, ph = 0, push = [0, 0] } = {}) {
  return edge.map((e) => {
    const rr = r * (e.base + e.tip * (1 + 0.22 * wind * Math.sin(t * 6.5 + e.k * 1.9 + ph)));
    let x = Math.cos(e.a) * rr, y = Math.sin(e.a) * rr * squash;
    x += push[0] * (0.12 * y + 0.05 * e.x * r) + 0.02 * wind * r * Math.sin(t * 4 + e.k); y += push[1] * 0.08 * y;
    return add(c, add(mul(cam.r, x), mul(cam.u, y)));
  });
}

// Pointed leaf with a two-tone fold along its rib
export function leaf(out, c, along, across, size, dark, light, fat = 0.36) {
  const L = [], C = [], Rr = [];
  for (let i = 0; i <= 16; i++) {
    const u = i / 16, w = Math.sin(Math.PI * u ** 0.85) ** 0.85 * fat * size, m = add(c, mul(along, (u - 0.5) * 2 * size));
    const bow = 0.12 * size * Math.sin(Math.PI * u);
    C.push(mad(m, across, bow)); L.push(mad(m, across, bow + w)); Rr.push(mad(m, across, bow - w));
  }
  out.strip(L, C, light); out.strip(C, Rr, dark);
}

export const CROWN = {
  back: rgba('#0a2f4d'), tones: [
    { body: rgba('#0c4257'), mid: rgba('#0f5f68'), light: rgba('#1b8576') },
    { body: rgba('#0f5563'), mid: rgba('#148075'), light: rgba('#46b07a') },
    { body: rgba('#12666b'), mid: rgba('#1f9a7f'), light: rgba('#a5d468') },
  ], gold: rgba('#ffd35c'),
};
function toneAt(q) {
  const x = clamp(q) * 1.999, i = x | 0, f = x - i, a = CROWN.tones[i], b = CROWN.tones[i + 1];
  return { body: blend(a.body, b.body, f), mid: blend(a.mid, b.mid, f), light: blend(a.light, b.light, f) };
}

export function drawCrown(out, crown, lobes, cam, KEY, t, which, layer, windDir) {
  const lx = dot(KEY, cam.r), ly = dot(KEY, cam.u), la = Math.atan2(ly, lx), LL = Math.hypot(lx, ly);
  const wx = dot(windDir, cam.r);
  for (const m of crown) {
    if (which && !which(m)) continue;
    const l = lobes[m.i], c = l.c, w = l.wind, o = { wind: w, t, ph: m.ph, push: [wx * w, 0.4 * w] };
    if (layer === 'back') { out.fan(ring(m.back, mad(c, cam.f, 0.6), m.r * 1.1, cam, o), c, CROWN.back); continue; }
    const q = clamp(0.5 + (dot(m.off, cam.r) * lx + dot(m.off, cam.u) * ly) / LL / 7.5 - dot(m.off, cam.f) * 0.05), T = toneAt(q);
    const at = (a, d) => add(c, add(mul(cam.r, Math.cos(a) * d * m.r), mul(cam.u, Math.sin(a) * d * m.r * 0.84)));
    const glyph = (g, a, d, colA, colB, k = 1) => {
      const p = at(a, d), s = a + g.tilt + wx * w * 0.5 * Math.sin(a) + 0.16 * w * Math.sin(t * 7 + (g.ph ?? a * 9));
      const dir = add(mul(cam.r, Math.cos(s)), mul(cam.u, Math.sin(s)));
      leaf(out, p, dir, norm(cross(cam.f, dir)), g.size * k, colA, colB);
    };
    for (const g of m.glyphs) glyph(g, g.a, g.d, T.body, g.tone > 0.35 ? T.mid : T.body);
    const low = blend(T.body, CROWN.back, 0.55), pts = ring(m.body, c, m.r, cam, o);
    out.fan(pts, c, (p) => blend(low, T.body, smooth(-0.8, 0.35, dot(sub(p, c), cam.u) / m.r)));
    out.fan(ring(m.mid, at(la, 0.15), m.r * 0.8, cam, o), at(la, 0.15), T.mid);
    // lit clusters stretch along the sunny edge instead of sitting there as discs
    for (const s of m.lights) { const p = at(la + s.da, s.d), g = la + s.da * 0.8, ax = { r: add(mul(cam.r, -Math.sin(g)), mul(cam.u, Math.cos(g))), u: add(mul(cam.r, Math.cos(g)), mul(cam.u, Math.sin(g))) }; out.fan(ring(s.edge, p, m.r * s.s * 1.24, ax, { ...o, push: [0, 0], squash: 0.6 }), p, T.light); }
    const hush = blend(T.body, T.mid, 0.5);
    for (const s of m.dusk) glyph(s, la + s.a, s.d, s.d < 0.5 ? T.body : hush, s.d < 0.5 ? hush : T.mid);
    for (const s of m.sparks) glyph(s, la + s.a, s.d, T.light, blend(T.light, CROWN.gold, 0.55 * q));
    for (const g of m.glyphs) { let d = Math.abs(((g.a - la + Math.PI * 3) % TAU) - Math.PI); if (d < 1.15 && g.tone > 0.25) glyph(g, g.a + 0.12, g.d - 0.1, T.light, blend(T.light, CROWN.gold, 0.35 + 0.5 * q), 0.9); }
  }
}

// ------------------------------------------------------------------- limbs
// Only the wood that matters: thick chains, smoothed into long tapering ribbons.
export function designLimbs(oak, thin = 0.055) {
  const kids = oak.pos.map(() => []);
  oak.parent.forEach((p, i) => { if (p >= 0) kids[p].push(i); });
  const chains = [], todo = [[0, -1]];
  while (todo.length) {
    const [start, from] = todo.pop(), ids = from >= 0 ? [from, start] : [start];
    let i = start;
    while (kids[i].length) {
      const next = kids[i].reduce((a, b) => (oak.load[b] > oak.load[a] ? b : a));
      for (const k of kids[i]) if (k !== next && oak.radius[k] > thin) todo.push([k, i]);
      if (oak.radius[next] < thin * 0.8) break;
      ids.push(next); i = next;
    }
    if (ids.length > 5) chains.push({ ids, trunk: from < 0, first: from < 0 ? 0 : 1 });
  }
  for (const c of chains) {
    const raw = c.ids.map((i, k) => oak.radius[k < c.first ? c.ids[1] : i]), n = raw.length;
    c.w = raw.map((_, k) => { let a = 0, s = 0; for (let j = -5; j <= 5; j++) { const q = clamp(k + j, 0, n - 1), g = Math.exp(-j * j / 9); a += raw[q] * g; s += g; } return a / s; });
    c.steps = Math.max(24, Math.round(n * 4));
    c.size = Math.max(...c.w);
  }
  return chains.sort((a, b) => a.size - b.size);
}
export const WOOD = { dark: rgba('#33154a'), mid: rgba('#4d1f5c'), lit: rgba('#a4405f'), rim: rgba('#ff9d5c') };

export function limbLine(chain, nodes, oak, face) {
  const pts = chain.ids.map((i) => nodes[i]), sm = pts.map((_, k) => { // iron out growth wobble
    let a = [0, 0, 0], s = 0; for (let j = -3; j <= 3; j++) { const q = k + j; if (q < 0 || q >= pts.length) continue; const g = Math.exp(-j * j / 4); a = mad(a, pts[q], g); s += g; } return mul(a, 1 / s); });
  sm[0] = pts[0];
  const out = [];
  for (let i = 0; i <= chain.steps; i++) {
    const u = i / chain.steps, p = spline(sm, u), T = norm(sub(spline(sm, Math.min(1, u + 0.02)), spline(sm, Math.max(0, u - 0.02))));
    let w = spline(chain.w, u) * 1.32 * (1 - 0.85 * smooth(0.55, 1, u));
    const y = p[1] - oak.base[1];
    if (chain.trunk) w *= 1 + 1.15 * Math.exp(-Math.max(0, y + 0.1) / 0.36);
    out.push({ p, w, side: norm(cross(face, T)), T, u });
  }
  return out;
}
export function drawLimbs(out, chains, nodes, oak, cam, KEY) {
  const L = [dot(KEY, cam.r), dot(KEY, cam.u)];
  const lines = chains.map((c) => ({ c, line: limbLine(c, nodes, oak, cam.f) }));
  for (const { line } of lines) out.strip(line.map((q) => mad(q.p, q.side, q.w)), line.map((q) => mad(q.p, q.side, -q.w)), WOOD.dark);
  // Light wraps each limb as a solid strip, with a thin hot rim on the sun side
  for (const { c, line } of lines) for (const [th, col] of [[0.18, WOOD.mid], [0.5, WOOD.lit], [0.86, WOOD.rim]]) {
    const A = [], B = [];
    for (const q of line) {
      const k = dot(q.side, cam.r) * L[0] + dot(q.side, cam.u) * L[1], s = Math.sign(k) || 1, kk = Math.abs(k), kz = 0.3, R = Math.hypot(kk, kz);
      const x = th >= R ? 1 : clamp(Math.sin(Math.asin(th / R) - Math.atan2(kz, kk)), -1, 1);
      A.push(mad(q.p, q.side, s * q.w)); B.push(mad(q.p, q.side, s * q.w * x));
    }
    if (c.size > (th > 0.8 ? 0.1 : 0.05)) out.strip(A, B, col);
  }
  const trunk = lines.find((l) => l.c.trunk)?.line;
  if (trunk) for (const [u, x, h, w] of [[0.1, 0.25, 0.32, 0.05], [0.16, -0.3, 0.24, 0.045], [0.21, 0.42, 0.2, 0.04], [0.27, -0.05, 0.26, 0.045]]) {
    const q = trunk[Math.round(u * (trunk.length - 1))], A = [], B = [];
    for (let i = 0; i <= 20; i++) { const v = i / 20, m = mad(mad(q.p, q.side, -x * q.w), q.T, (v - 0.5) * 2 * h), g = Math.sin(v * Math.PI) * w; A.push(mad(m, q.side, g)); B.push(mad(m, q.side, -g)); }
    out.strip(A, B, WOOD.dark);
  }
}

// --------------------------------------------------------------- far things
export function pill(out, c, right, up, w, h, col, col2 = col) {
  const pts = [], cols = [];
  for (let s = 0; s < 2; s++) for (let i = 0; i <= 10; i++) { const a = (s ? Math.PI / 2 : -Math.PI / 2) + (i / 10) * Math.PI, dx = (s ? -1 : 1) * Math.max(0, w - h) + Math.cos(a) * h; pts.push(add(c, add(mul(right, dx), mul(up, Math.sin(a) * h)))); cols.push(mix(0, 1, clamp(0.5 + Math.sin(a) * 0.5))); }
  for (let i = 0; i < pts.length; i++) { const j = (i + 1) % pts.length; out.tri(c, pts[i], pts[j], blend(col, col2, 0.5), blend(col, col2, cols[i]), blend(col, col2, cols[j])); }
}
export function drawFar(out, world, cam, t, clear = () => true) {
  const D = 1500, eye = cam.eye, dirAt = (az, el) => [Math.sin(az) * Math.cos(el), Math.sin(el), -Math.cos(az) * Math.cos(el)];
  for (let i = 0; i < 46; i++) { // a few early stars
    const R = rng(i + 900), az = -1.6 + R() * 2.6, el = 0.27 + R() * 0.35, s = (0.0007 + R() * 0.0011) * D * (0.75 + 0.25 * Math.sin(t * (1 + R()) + i)), a = 0.75 * smooth(0.26, 0.42, el);
    const c = mad(eye, dirAt(az, el), D), r = [Math.cos(az), 0, Math.sin(az)], u = [0, 1, 0], pts = [];
    for (let k = 0; k < 8; k++) { const q = (k / 8) * TAU, d = k % 2 ? s * 0.42 : s * 1.7; pts.push(add(c, add(mul(r, Math.cos(q) * d), mul(u, Math.sin(q) * d)))); }
    out.fan(pts, c, rgba('#ffe9ff', a));
  }
  // Long stacked clouds with flat undersides that catch the sun
  const sunAz = Math.atan2(world.sun[0], -world.sun[2]);
  for (const c of world.land.clouds) {
    const R = rng(c.seed * 10 + 3), az = c.az + t * 0.0016, r = [Math.cos(az), 0, Math.sin(az)], u = [0, 1, 0], P = mad(eye, dirAt(az, c.el), D), h = c.h * D * 0.42, w = c.w * D * 0.62;
    r.splice(0, 3, ...cam.r); u.splice(0, 3, ...cam.u);
    if (!clear(project(cam, P))) continue;
    const near = Math.exp(-Math.abs(az - sunAz) * 1.6), hi = smooth(0.1, 0.4, c.el);
    const top = blend(rgba('#c2478f'), rgba('#7a35a5'), hi), low = blend(rgba('#ff8a5c'), rgba('#d65a9c'), hi * 0.8), hot = blend(low, rgba('#ffd98a'), near * 0.75);
    const kind = (c.seed / 17.3) % 3 | 0, side = R() < 0.5 ? -1 : 1, rows = [[[0.14, 1.2, 0.6], [0.34, 2.3, 0.3], [0, 0, 1]], [[-0.24, 1.15, 0.5], [0, 0, 1]], [[0.3, 1.25, 0.42], [-0.34, 1.05, 0.34], [0, 0, 1], [0.1, 2.35, 0.24]]][kind].map(([x, y, k]) => [x * side, y, k]);
    for (const [x, y, k] of rows) pill(out, add(P, add(mul(r, x * w), mul(u, y * h))), r, u, w * k, h * 0.92, blend(low, top, 0.25 + y * 0.25), top);
    pill(out, add(P, add(mul(r, (-0.12 - R() * 0.1) * side * w), mul(u, -0.4 * h))), r, u, w * (0.58 + 0.25 * R()), h * 0.45, hot);
    pill(out, add(P, add(mul(r, (0.35 + 0.3 * R()) * side * w), mul(u, -1.75 * h))), r, u, w * (0.22 + 0.2 * R()), h * 0.36, blend(low, top, 0.3));
  }
  // Headlands: each range is two flat ridges
  const LAND = [['#f0697c', '#d9548a'], ['#a33f95', '#83338f'], ['#6b2b8c', '#4d2380']];
  for (const h of world.land.headlands) {
    const [a, b] = LAND[h.index].map((x) => rgba(x)), base = -14, fold = h.pts.map((p, i) => [p[0], base + (p[1] - base) * (0.56 + 0.16 * Math.sin(i * 0.19 + h.index * 2)) * smooth(0, 9, i) * smooth(0, 9, h.pts.length - 1 - i), p[2]]), foot = h.pts.map((p) => [p[0], base, p[2]]);
    out.strip(h.pts, foot, a, blend(a, rgba('#ff9a6a'), 0.22)); out.strip(fold, foot, b);
  }
  // Glitter: rounded dashes that breathe
  for (let i = 0; i < 74; i++) {
    const R = rng(i + 300), v = i / 74, down = 0.0075 + 0.2 * v ** 1.7, spread = 0.045 + 0.13 * v, side = R() < 0.62 ? (R() - 0.5) * spread : (R() - 0.5) * 2.4;
    const inPath = Math.abs(side) < spread, az = sunAz + side + 0.002 * Math.sin(t * 0.8 + i), pulse = Math.max(0, Math.sin(t * (1 + R() * 1.1) + R() * TAU) * 0.6 + 0.5);
    const d = 420, P = mad(eye, dirAt(az, -down), d), h = d * (0.0007 + 0.0034 * v), w = d * (0.012 + 0.03 * v) * (inPath ? 1.15 : 0.9) * (0.55 + 0.9 * R()) * pulse;
    if (w > h * 1.2) pill(out, P, cam.r, cam.u, w, h * clamp(pulse * 2), inPath ? rgba(v < 0.35 ? '#fff0b8' : '#ffcf6b') : rgba(v < 0.3 ? '#ffb27a' : '#a957c0', 0.85));
  }
}

// -------------------------------------------------------------- ground plants
export function plantGround(world, index, size) {
  const cams = world.cams[index], frame = world.shots[index].camera.frame, n = { wide: 900, close: 560, side: 1250 }[frame];
  const list = world.land.scatter(cams, n, 71 + index * 19, frame === 'wide' ? 6 : 2.6, frame === 'wide' ? 34 : 22);
  const mid = cams[12];
  // A row along the skyline so the hill never ends in a bare edge
  for (let i = 0; i < 260; i++) { const R = rng(i + 5000), x = -30 + i * 0.22 + R() * 0.2; let z = -1, best = -1e9; for (let q = -9; q < 3; q += 0.25) { const p = [x, world.land.height(x, q), q], s = dot(sub(p, mid.eye), mid.u) / depthOf(mid, p); if (s > best) { best = s; z = q; } } if (R() < 0.8) list.push([x, z + (R() - 0.7) * 0.5, R(), R(), R()]); }
  const many = world.land.flowers;
  return list.map(([x, z, a, b, c]) => {
    const p = [x, world.land.height(x, z) - 0.02, z], R = rng((a * 1e6) | 0), flower = many && c < 0.13 * many, d = depthOf(mid, p);
    const crowding = cams.some((k) => { const q = depthOf(k, p); return q > 0 && q < 2.1 && Math.abs(project(k, p)[0]) < 1.5; });
    if (crowding || (!flower && noise(x * 0.42 + 9, z * 0.55, 4) + (a - 0.5) * 0.5 < -0.02)) return null; // grass grows in drifts
    return { p, d, flower, hue: R() < 0.55 ? 0 : 1, h: (flower ? 0.3 : 0.2) + a * 0.26, tone: b,
      blades: Array.from({ length: flower ? 2 : 3 + ((b * 3) | 0) }, (_, k, m = flower ? 2 : 3 + ((b * 3) | 0)) => ({ x: ((k - (m - 1) / 2) / m) * 0.62, h: 0.62 + 0.38 * (1 - Math.abs((k - (m - 1) / 2) / m) * 1.5) + R() * 0.2, lean: ((k - (m - 1) / 2) / m) * 1.25 + (R() - 0.5) * 0.25 })) };
  }).filter(Boolean).sort((p, q) => q.d - p.d);
}

export class Plants { // position 3, foot 3, lit 3, shade 3, alpha 1
  constructor() { this.a = new Float32Array(1 << 20); this.n = 0; }
  reset() { this.n = 0; }
  get count() { return this.n / 13; }
  get data() { return this.a.subarray(0, this.n); }
  v(p, foot, lit, dark, alpha = 1) {
    if (this.n + 13 > this.a.length) { const b = new Float32Array(this.a.length * 2); b.set(this.a); this.a = b; }
    const a = this.a; a.set(p, this.n); a.set(foot, this.n + 3); a[this.n + 6] = lit[0]; a[this.n + 7] = lit[1]; a[this.n + 8] = lit[2]; a[this.n + 9] = dark[0]; a[this.n + 10] = dark[1]; a[this.n + 11] = dark[2]; a[this.n + 12] = alpha; this.n += 13;
  }
}
const GRASS = { root: hex('#1b8a80'), tip: hex('#8fd877'), tip2: hex('#38b487'), darkRoot: hex('#0f4468'), darkTip: hex('#1b6a7c'), petal: [hex('#ffe9c9'), hex('#ff7fa8')], petalDark: [hex('#a98bc4'), hex('#9a4391')], heart: hex('#ffb93b'), heartDark: hex('#a3557a') };
export function drawPlants(out, plants, state, cam, wind, keep) {
  const pip = state.pip.root, r = cam.r, wx = dot(wind.dir, r);
  for (const g of plants) {
    if (!keep(g)) continue;
    const down = state.trample(g.p[0], g.p[2]), H = g.h * mix(0.35, 1, down), w = wind.at(g.p, state.t), hum = 0.05 * Math.sin(state.t * 3 + g.p[0] * 2);
    const tip = g.tone > 0.45 ? GRASS.tip : GRASS.tip2, foot = add(g.p, [0, 0.05, 0]);
    const curve = (b, u, tall) => { const bend = (b.lean * 0.55 + wx * w * 0.75 + hum) * u ** 1.7 * tall; return add(g.p, add(mul(r, b.x * 0.13 + bend), [0, tall * u * (1 - 0.18 * Math.min(1, Math.abs(bend / tall)) * u), 0])); };
    for (const b of g.blades) {
      const tall = H * b.h * (g.flower ? 0.6 : 1), wide = 0.019 + 0.02 * g.h;
      let last = null;
      for (let i = 0; i <= 9; i++) {
        const u = i / 9, p = curve(b, u, tall), s = wide * (0.35 + 0.65 * smooth(0, 0.35, u)) * (1 - u) ** 0.7, al = smooth(0, 0.3, u), A = mad(p, r, -s), B = mad(p, r, s), lit = mix3(GRASS.root, tip, u), dk = mix3(GRASS.darkRoot, GRASS.darkTip, u);
        if (last) { out.v(last.A, foot, last.lit, last.dk, last.al); out.v(last.B, foot, last.lit, last.dk, last.al); out.v(B, foot, lit, dk, al); out.v(last.A, foot, last.lit, last.dk, last.al); out.v(B, foot, lit, dk, al); out.v(A, foot, lit, dk, al); }
        last = { A, B, lit, dk, al };
      }
    }
    if (!g.flower) continue;
    const off = sub(g.p, pip), before = -dot(off, cam.f), hides = smooth(-0.1, 0.1, before) * (1 - smooth(1.3, 1.6, before)) * (1 - smooth(0.5, 0.8, Math.abs(dot(off, r)))); // never in front of the face
    if (hides > 0.97) continue;
    const stem = { x: 0, lean: 0.1 }, tall = H * 1.15 * (1 - 0.7 * hides); let last = null;

    for (let i = 0; i <= 6; i++) { const p = curve(stem, i / 6, tall), A = mad(p, r, -0.007), B = mad(p, r, 0.007); if (last) for (const q of [last[0], last[1], B, last[0], B, A]) out.v(q, foot, GRASS.tip2, GRASS.darkTip); last = [A, B]; }
    const c = curve(stem, 1, tall), s = (0.038 + g.h * 0.035) * smooth(0.25, 0.8, down) * (1 - hides), pc = GRASS.petal[g.hue], pd = GRASS.petalDark[g.hue], turn = g.tone * 6 + 0.15 * Math.sin(state.t * 2 + g.p[0]);
    const lift = mad(c, cam.f, -0.01), at = (a, d) => add(lift, add(mul(r, Math.cos(a) * d), mul(cam.u, Math.sin(a) * d * 0.86)));
    for (let k = 0; k < 5; k++) { const a = turn + (k / 5) * TAU, m = at(a, s * 0.62); for (let i = 0; i < 16; i++) { const e = (j) => { const q = (j / 16) * TAU; return add(m, add(mul(r, Math.cos(q) * s * 0.44), mul(cam.u, Math.sin(q) * s * 0.42))); }; out.v(m, foot, pc, pd); out.v(e(i), foot, pc, pd); out.v(e(i + 1), foot, pc, pd); } }
    for (let i = 0; i < 16; i++) { const n = mad(lift, cam.f, -0.004); out.v(n, foot, GRASS.heart, GRASS.heartDark); for (const j of [i, i + 1]) out.v(add(n, sub(at((j / 16) * TAU, s * 0.34), lift)), foot, GRASS.heart, GRASS.heartDark); }
  }
}

// --------------------------------------------------------------- moving air
function camAt(world, state, t) {
  const cams = world.cams[state.index], x = clamp((t - state.shot.start) / state.shot.dur) * (cams.length - 1), i = Math.min(cams.length - 2, x | 0), f = x - i, a = cams[i], b = cams[i + 1];
  return camera(mix3(a.eye, b.eye, f), mix3(a.target, b.target, f), a.fov, a.aspect);
}
export function drawWind(out, world, state) {
  const { t, cam } = state, N = 9;
  for (let i = 0; i < N; i++) {
    const life = 1.35 + 0.35 * ((i * 0.37) % 1), off = i * 0.61, cyc = Math.floor((t + off) / life), born = cyc * life - off, q = (t - born) / life;
    const power = smooth(0.5, 0.72, world.wind.strength(born + 0.3)); if (power <= 0 || born + life * 0.5 < state.shot.start) continue;
    const R = rng(i * 31 + cyc * 7 + 9), at = camAt(world, state, born), D = len(sub(at.target, at.eye)) * (1.06 + R() * 0.5), hh = D * Math.tan((at.fov * Math.PI) / 360);
    const go = Math.sign(dot(world.wind.dir, at.r)) || -1, L = hh * (2.4 + R() * 1.1), x0 = -go * hh * (0.1 + 1.5 * R()), y0 = hh * (-0.25 + 1.05 * R()), curl = R() < 0.5 ? hh * (0.15 + 0.07 * R()) : 0, at0 = 0.42 + 0.3 * R(), ph = R() * TAU, amp = hh * (0.04 + 0.05 * R());
    const c0 = mad(at.eye, at.f, D), path = (s) => { const k = smooth(at0, at0 + 0.26, s) * TAU, x = go * (L * s + curl * Math.sin(k)), y = amp * Math.sin(s * 5 + ph) + curl * (1 - Math.cos(k)); return add(c0, add(mul(at.r, x0 + x), mul(at.u, y0 + y))); };
    const ease = 1 - (1 - q) ** 1.6, head = ease * 1.5, a = clamp(head - 0.5), b = clamp(head); if (b - a < 0.02) continue;
    const A = [], B = [], n = 90, wide = hh * 0.0075 * (0.7 + 0.6 * R());
    for (let k = 0; k <= n; k++) { const v = k / n, s = mix(a, b, v), p = path(s), T = norm(sub(path(s + 0.004), path(s - 0.004))), side = norm(cross(cam.f, T)), w = wide * Math.sin(Math.PI * v ** 1.4) ** 0.7; A.push(mad(p, side, w)); B.push(mad(p, side, -w)); }
    out.strip(A, B, rgba('#fff3dc', 0.72 * power * smooth(0, 0.12, q) * smooth(0, 0.2, 1 - q)));
  }
}
const FALL = [['#1b8576', '#46b07a'], ['#3aa67b', '#a5d468'], ['#e8903a', '#ffd35c'], ['#148075', '#7cc96f']];
export function drawLoose(out, state) {
  for (const f of state.loose) {
    const a = norm([Math.cos(f.spin), Math.sin(f.spin), 0.35 * Math.sin(f.tilt)]), b0 = cross(state.cam.f, a), fold = 0.35 + 0.65 * Math.abs(Math.cos(f.tilt + f.spin * 0.7)), [d, l] = FALL[f.seed % 4];
    leaf(out, f.p, a, mul(norm(b0), fold), f.size * 1.15 * f.fade, rgba(d), rgba(l), 0.42);
  }
}

// Tentacles as one flowing line: irons out the elbow where the foot lands, ends in a point
export function flow(tube, discs) {
  const { nu, nv } = tube, K = [0.05, 0.12, 0.2, 0.26, 0.2, 0.12, 0.05];
  const run = (A) => A.map((v, i) => { const j = (i / nu) | 0, c = i % nu; if (j < 3) return v; const q = [0, 0, 0]; let s = 0; for (let k = -3; k <= 3; k++) { const m = clamp(j + k, 0, nv - 1), w = K[k + 3], b = A[m * nu + c]; q[0] += b[0] * w; q[1] += b[1] * w; q[2] += b[2] * w; s += w; } return mul(q, 1 / s); });
  const mid = (A, j) => { let q = [0, 0, 0]; for (let i = 0; i < nu - 1; i++) q = add(q, A[j * nu + i]); return mul(q, 1 / (nu - 1)); };
  const P = run(run(tube.P)), N = run(tube.N).map(norm), end = mad(tube.spine[nv - 1], sub(tube.spine[nv - 1], tube.spine[nv - 2]), 0.7);
  const moved = discs.map((d, i) => { const j = i + 6, a = mid(tube.P, j), b = mid(P, j); return { ...d, p: add(b, sub(d.p, a)) }; });
  for (let i = 0; i < nu; i++) P[(nv - 1) * nu + i] = end;
  return { tube: { ...tube, P, N }, discs: moved };
}

// Catmull-Rom subdivision, so curved forms stay curved in close-up
export function refine(p, k = 3) {
  const { nu, nv, P, N } = p, wrap = len(sub(P[Math.floor(nv / 2) * nu], P[Math.floor(nv / 2) * nu + nu - 1])) < 1e-4;
  const U = (nu - 1) * k + 1, V = (nv - 1) * k + 1, W = Array.from({ length: k }, (_, i) => { const t = i / k, a = t * t, b = a * t; return [-0.5 * t + a - 0.5 * b, 1 - 2.5 * a + 1.5 * b, 0.5 * t + 2 * a - 1.5 * b, -0.5 * a + 0.5 * b]; });
  const pass = (A, n, m, at, wrapped) => { // refine along the first axis of an n-by-m grid read through at(i, j)
    const out = [], idx = (i) => (wrapped ? ((i % (n - 1)) + (n - 1)) % (n - 1) : clamp(i, 0, n - 1));
    for (let j = 0; j < m; j++) for (let i = 0; i < (n - 1) * k + 1; i++) {
      const b = Math.min(n - 2, (i / k) | 0), f = i - b * k; if (f === k) { out.push(at(A, idx(n - 1), j)); continue; }
      const w = W[f], q = [0, 0, 0]; for (let h = 0; h < 4; h++) { const v = at(A, idx(b - 1 + h), j); q[0] += v[0] * w[h]; q[1] += v[1] * w[h]; q[2] += v[2] * w[h]; }
      out.push(q);
    }
    return out;
  };
  const both = (A) => { const a = pass(A, nu, nv, (G, i, j) => G[j * nu + i], wrap), b = pass(a, nv, U, (G, j, i) => G[j * U + i], false), out = new Array(U * V); for (let i = 0; i < U; i++) for (let j = 0; j < V; j++) out[j * U + i] = b[i * V + j]; return out; };
  return { ...p, nu: U, nv: V, P: both(P), N: both(N).map(norm) };
}
