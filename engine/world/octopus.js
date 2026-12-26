// Flesh around a skeleton. Takes a pose, returns patches that any look can use.
import { add, sub, mul, mad, norm, dot, cross, len, mix, mix3, clamp, smooth, spline, bezier, rotate, patch, noise, TAU } from '../core.js';
import { KEY } from './land.js';

const PROFILE = [[0, 1.03], [0.27, 0.99], [0.48, 0.85], [0.565, 0.63], [0.52, 0.4], [0.405, 0.2], [0.35, 0.05], [0.24, -0.08]];
const RAD = Math.PI / 180;

export function buildOctopus(pose, scale) {
  const S = scale, U = norm(pose.up), F0 = [Math.sin(pose.yaw), 0, Math.cos(pose.yaw)];
  const X = norm(cross(U, F0)), F = cross(X, U), sq = pose.squash, wide = 1 / Math.sqrt(sq);
  const local = (x, y, z) => add(pose.neck, add(add(mul(X, x * S * wide), mul(U, y * S * sq)), mul(F, z * S * wide)));
  const head = (az, s) => {
    const [w0, y] = spline(PROFILE, s);
    const w = Math.max(0, w0) ;
    return local(Math.sin(az) * w, y, Math.cos(az) * w * 0.96 - 0.15 * smooth(0.45, 1.05, y));
  };
  const level = (y) => { let a = 0, b = 1; for (let i = 0; i < 22; i++) { const m = (a + b) / 2; if (spline(PROFILE, m)[1] > y) a = m; else b = m; } return a; };
  const skinAt = (az, y) => {
    const s = level(y), p = head(az, s), e = 0.02;
    const n = norm(cross(sub(head(az + e, s), head(az - e, s)), sub(head(az, s - e), head(az, s + e))));
    return { p, n: dot(n, sub(p, local(0, 0.45, 0))) < 0 ? mul(n, -1) : n };
  };
  const middle = local(0, 0.45, 0);
  const out = [], discs = [];

  out.push(patch('skin', 41, 26, (u, v) => head(u * TAU, v), { outward: middle, part: 'head', wrap: true }));
  const decal = (mat, part, az, y, wa, wy, lift = 0.008) => out.push(patch(mat, 15, 4, (u, v) => {
    const q = skinAt(az + Math.cos(u * TAU) * v * wa, y + Math.sin(u * TAU) * v * wy);
    return mad(q.p, q.n, lift * S);
  }, { outward: middle, part }));
  for (const [az, y, r] of [[2.2, 0.8, 0.11], [-1.35, 0.76, 0.09], [-0.95, 0.88, 0.06], [1.25, 0.86, 0.075], [1.55, 0.66, 0.055], [-1.75, 0.58, 0.07], [0.35, 0.86, 0.05], [3.0, 0.6, 0.12], [-2.5, 0.75, 0.1]])
    decal('spot', 'spot', az, y, r / 0.52, r * 0.85, 0.006);
  decal('blush', 'cheek', 0.98, 0.29, 0.2, 0.05); decal('blush', 'cheek', -0.98, 0.29, 0.2, 0.05);

  // Eyes, lids, gaze
  const cap = (mat, part, c, dir, half, r, nv = 6) => {
    const a = norm(cross(dir, Math.abs(dir[1]) > 0.95 ? [1, 0, 0] : [0, 1, 0])), b = cross(a, dir);
    out.push(patch(mat, 25, nv, (u, v) => {
      const t = u * TAU, h = v * half;
      return add(c, mul(add(mul(dir, Math.cos(h)), mul(add(mul(a, Math.cos(t)), mul(b, Math.sin(t))), Math.sin(h))), r));
    }, { outward: c, part }));
  };
  const eyes = [];
  for (const side of [-1, 1]) {
    const part = side < 0 ? 'eyeL' : 'eyeR';
    const q = skinAt(side * 0.62, 0.47), r = 0.172 * S * (1 + 0.14 * pose.startle);
    const o = norm(add(q.n, mul(F, 0.35))), c = mad(q.p, q.n, -r * 0.32);
    let g = norm(sub(pose.gaze, c));
    const limit = Math.cos((pose.look === 'hat' ? 25 : 38) * RAD); // keep the pupil readable from the side
    for (let i = 0; i < 8 && dot(g, o) < limit; i++) g = norm(add(g, mul(o, 0.35)));
    eyes.push({ c, r, out: o, gaze: g });
    cap('eye', part, c, o, Math.PI * 0.62, r, 9);
    cap('iris', part, c, g, 0.86, r * 1.014);
    cap('pupil', part, c, g, 0.6 * (1 - 0.18 * pose.startle), r * 1.028);
    cap('glint', part, c, norm(add(add(mul(g, 0.9), mul(KEY, 0.3)), mul(U, 0.32))), 0.2, r * 1.045, 4);
    cap('glint', part, c, norm(add(add(mul(g, 1), mul(KEY, -0.26)), mul(U, -0.2))), 0.09, r * 1.045, 4);
    const ex = norm(cross(U, o)), eu = cross(o, ex);
    const lidPoint = (el, az, k) => add(c, mul(add(add(mul(o, Math.cos(el) * Math.cos(az)), mul(ex, Math.cos(el) * Math.sin(az))), mul(eu, Math.sin(el))), r * k));
    const lid = clamp(pose.lid, -0.3, 1), low = mix(76, -30, lid) * RAD, lift = mix(-62, -31, smooth(0.35, 1, lid) + pose.smile * 0.35) * RAD;
    const shell = (mat, a, b, k) => out.push(patch(mat, 17, 8, (u, v) => lidPoint(mix(a, b, v), (u * 2 - 1) * 1.85, k), { outward: c, part }));
    shell('skin', 108 * RAD, low, 1.085); shell('skin', -100 * RAD, lift, 1.075);
    shell('line', low + 1.6 * RAD, low - 3.6 * RAD, 1.1);
  }

  const m = pose.mouth, my = 0.215;
  out.push(patch('line', 19, 3, (u, v) => {
    const k = u * 2 - 1, th = (0.013 + m.open * 0.075) * Math.sqrt(Math.max(0, 1 - k * k)) + 0.002;
    const q = skinAt(k * m.w, my + m.smile * 0.062 * k * k + mix(th, -th, v));
    return mad(q.p, q.n, 0.012 * S);
  }, { outward: middle, part: 'mouth' }));

  // Tentacles: a bezier from body to foot, then a tail that lies down and curls
  const tips = [];
  for (let k = 0; k < 8; k++) {
    const az = ((k + 0.5) / 8) * TAU, foot = pose.feet[k];
    const dirLocal = norm(add(mul(X, Math.sin(az)), mul(F, Math.cos(az))));
    const from = local(Math.sin(az) * 0.17, 0.1, Math.cos(az) * 0.16);
    const o = norm([dirLocal[0], 0, dirLocal[2]]);
    const pts = [];
    const reach = foot.reach ?? 0, L = 26;
    const f = foot.p, tail = foot.tail * S;
    for (let i = 0; i <= 12; i++) pts.push(bezier(from, add(mad(from, dirLocal, 0.3 * S), mul(U, -0.03 * S)), add(mad(f, o, -0.24 * S), [0, (0.1 + foot.lift) * S, 0]), f, i / 12));
    let d = norm(mix3(o, foot.dir ?? o, 0.6)), p = f, ang = foot.pitch ?? 0;
    const sideAxis = norm(cross(d, [0, 1, 0]));
    for (let i = 1; i <= L - 12; i++) {
      const s = i / (L - 12);
      ang += foot.curl * s * s * 0.55;
      const yaw = foot.snake * Math.sin(s * 4 + foot.phase);
      let h = rotate(d, [0, 1, 0], yaw);
      h = rotate(h, sideAxis, ang);
      p = mad(p, h, tail / (L - 12));
      pts.push(p);
    }
    if (reach > 0) {
      const C = foot.target, b1 = add(mad(from, dirLocal, 1.15 * S), mul(U, -0.05 * S)), b2 = add(C, add(mul(U, -0.62 * S), mul(dirLocal, 0.62 * S))); // goes around the head, not through it
      for (let i = 0; i <= L; i++) pts[i] = mix3(pts[i], bezier(from, b1, b2, C, i / L), reach);
    }
    const rad = (s) => S * (0.128 * (1 - s) ** 0.8 + 0.014);
    for (let i = 3; i <= L; i++) { const g = pose.ground(pts[i][0], pts[i][2]) + rad(i / L) * 0.75; if (pts[i][1] < g) pts[i][1] = g; }
    const frames = [];
    let side = null;
    for (let i = 0; i <= L; i++) {
      const T = norm(sub(pts[Math.min(L, i + 1)], pts[Math.max(0, i - 1)]));
      if (!side) side = norm(cross(T, U)); else side = norm(mad(side, T, -dot(side, T)));
      if (len(side) < 0.5) side = X;
      frames.push({ T, side, up: cross(side, T) });
    }
    const tube = patch('skin', 13, L + 1, (u, v) => {
      const i = Math.round(v * L), g = frames[i], t = u * TAU, r = rad(v);
      return add(pts[i], add(mul(g.side, Math.cos(t) * r), mul(g.up, Math.sin(t) * r * 0.92)));
    }, { part: `tentacle${k}` });
    for (let j = 0; j <= L; j++) for (let i = 0; i < 13; i++) {
      const g = frames[j], t = (i / 12) * TAU;
      let n = add(mul(g.side, Math.cos(t)), mul(g.up, Math.sin(t)));
      if (j < 7) { const q = tube.P[j * 13 + i]; n = norm(mix3(norm(sub(q, middle)), n, j / 7)); }
      tube.N[j * 13 + i] = n;
    }
    tube.spine = pts; tube.rad = pts.map((_, i) => rad(i / L));
    out.push(tube);
    for (let j = 6; j < L; j++) {
      const g = frames[j], r = rad(j / L);
      const n = norm(add(mul(g.up, -1), mul(g.side, (j % 2 ? 1 : -1) * 0.45)));
      discs.push({ p: mad(pts[j], n, r * 0.99), n, r: r * 0.44, mat: 'sucker', part: tube.part });
    }
    tips.push(pts[L]);
  }
  return { patches: out, discs, eyes, tips, top: head(0, level(0.93)), crown: local(0, 0.93, -0.12), U, F, X, middle, S };
}

const CROWN = [[0, 0.27], [0.12, 0.262], [0.2, 0.215], [0.232, 0.12], [0.232, 0]];
export function buildHat(pose) {
  const S = pose.scale, U = norm(pose.up), X = norm(cross(U, Math.abs(U[2]) > 0.95 ? [1, 0, 0] : [0, 0, 1])), Z = cross(X, U);
  const T = pose.turn ?? 0;
  const at = (a, w, y) => add(pose.p, add(add(mul(X, Math.cos(a + T) * w * S), mul(Z, Math.sin(a + T) * w * S)), mul(U, y * S)));
  const inside = at(0, 0, 0.08);
  const spin = (mat, part, rows, nv, outward = inside) => patch(mat, 33, nv, (u, v) => { const [w, y] = spline(rows, v), a = u * TAU; return at(a, Math.max(0, w), y + (w > 0.24 ? 0.055 * ((w - 0.24) / 0.13) ** 2 * (0.35 + Math.cos(a) ** 2) : 0)); }, { outward, part, wrap: true });
  return {
    patches: [
      spin('lining', 'hatInside', [[0, -0.004], [0.12, -0.004], [0.225, -0.004]], 3, at(0, 0, 1)),
      spin('felt', 'hatBrim', [[0.22, 0.004], [0.3, -0.002], [0.375, 0.006]], 5, at(0, 0, -4)),
      spin('felt', 'hatCrown', CROWN, 12),
      spin('band', 'hatBand', [[0.247, 0.085], [0.249, 0.045], [0.249, 0.008]], 3),
    ], p: pose.p, U, S,
  };
}

// Eight feet for each way of moving, blended by weight
export function plantFeet({ root, neck, yaw, t, sit, run, air, gait, stride, vel, ground, scale: S, reach }) {
  const F = [Math.sin(yaw), 0, Math.cos(yaw)], X = [Math.cos(yaw), 0, -Math.sin(yaw)];
  return Array.from({ length: 8 }, (_, k) => {
    const az = ((k + 0.5) / 8) * TAU, o = add(mul(X, Math.sin(az)), mul(F, Math.cos(az)));
    const wob = noise(t * 0.55 + k * 7.1, k), wob2 = noise(t * 0.8 + k * 3.3, k + 50);
    const rest = mad(root, o, (0.56 + 0.09 * Math.sin(k * 5.2)) * S);
    const phase = (((gait / stride + (k * 3) / 8) % 1) + 1) % 1, swing = phase > 0.55;
    const slide = swing ? mix(-0.5, 0.5, smooth(0.55, 1, phase)) : mix(0.5, -0.5, phase / 0.55);
    const step = add(mad(root, o, 0.42 * S), mul(F, slide * stride * 0.55)); // planted feet stay where they land
    const hop = swing ? Math.sin(((phase - 0.55) / 0.45) * Math.PI) : 0;
    const float = add(mad(neck, o, 0.42 * S), add(mul(vel, -0.075), [0, (-0.38 + 0.08 * wob) * S, 0]));
    const p = add(add(mul(rest, sit), mul(step, run)), mul(float, air));
    const g = ground(p[0], p[2]) + 0.03 * S;
    p[1] = mix(g + hop * run * 0.24 * S, float[1], air);
    return {
      p, phase: k * 1.9 + t * (0.9 + 5 * run),
      lift: 0.16 * sit + (0.24 + 0.2 * hop) * run + 0.05 * air,
      tail: 0.74 * sit + 0.42 * run + 0.55 * air,
      curl: (0.46 + 0.16 * wob2) * sit + 0.2 * run + (0.34 + 0.1 * wob) * air,
      snake: (0.34 + 0.16 * wob) * sit + 0.25 * run + 0.4 * air,
      pitch: (0.25 + 0.6 * hop) * run - 0.7 * air,
      dir: air + run > 0.5 ? norm(add(o, mul(F, -0.7 * (run + air)))) : o,
      ...(reach && reach.k === k ? { reach: reach.amount, target: reach.p } : {}),
    };
  });
}
