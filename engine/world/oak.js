// An oak that grows. Buds compete for light inside the crown (space colonization),
// branches thicken by what they carry, and wind bends thin wood more than thick.
import { rng, noise, add, sub, mul, mad, norm, len, dot, cross, clamp, TAU } from '../core.js';

export function growOak(film, thing, base) {
  const age = clamp(thing.age ?? 60, 10, 200), R = rng(film.seed * 31 + 5);
  const H = 3.4 + 6.4 * (1 - Math.exp(-age / 55)) * 1.35, trunkH = H * 0.2, spread = H * 0.6;

  // The crown is a crowd of leafy masses with sky between them
  const lobes = [];
  const count = 15;
  for (let i = 0; i < count; i++) {
    const az = i * 2.39996 + 0.4, u = (i + 0.5) / count, el = Math.asin(clamp(u * 1.08 - 0.12, -0.1, 0.98));
    const out = Math.cos(el) * (0.86 + R() * 0.2);
    lobes.push({
      c: [Math.cos(az) * out * spread * 0.8, H * 0.47 + Math.sin(el) * H * 0.37 + (R() - 0.5) * H * 0.05, Math.sin(az) * out * spread * 0.62],
      r: H * (0.155 + R() * 0.055) * (1.05 - 0.15 * u), seed: i, index: i,
    });
  }

  const buds = [];
  for (const l of lobes) for (let i = 0; i < 250; i++) {
    const d = norm([R() - 0.5, R() - 0.5, R() - 0.5]), q = R() ** 0.4 * l.r;
    buds.push({ p: [l.c[0] + d[0] * q, l.c[1] + d[1] * q * 0.8, l.c[2] + d[2] * q], near: 0, d: 1e9, alive: true });
  }

  const pos = [], parent = [], reach = [];
  const put = (p, from) => { pos.push(p); parent.push(from); reach.push(from < 0 ? 0 : reach[from] + len(sub(p, pos[from]))); return pos.length - 1; };
  let tip = put([0, -0.35, 0], -1);
  for (let y = 0; y < trunkH; y += 0.22) tip = put([0.16 * Math.sin(y * 1.5) + 0.05 * y, y, 0.1 * Math.sin(y * 1.1 + 1)], tip);
  const step = 0.27, kill = 0.42;
  let fresh = 0;
  for (let round = 0; round < 170; round++) {
    for (const b of buds) if (b.alive) for (let i = fresh; i < pos.length; i++) {
      const d = len(sub(b.p, pos[i]));
      if (d < b.d) { b.d = d; b.near = i; if (d < kill) b.alive = false; }
    }
    fresh = pos.length;
    const pull = new Map();
    for (const b of buds) if (b.alive) {
      const g = pull.get(b.near) ?? [0, 0, 0];
      pull.set(b.near, add(g, norm(sub(b.p, pos[b.near]))));
    }
    if (!pull.size) break;
    for (const [i, g] of pull) {
      const came = parent[i] >= 0 ? norm(sub(pos[i], pos[parent[i]])) : [0, 1, 0];
      const q = pos[i], gnarl = [noise(q[0] * 0.9, q[1] * 0.9, q[2] * 0.9), noise(q[0] * 0.9 + 40, q[1] * 0.9, q[2] * 0.9) * 0.6, noise(q[0] * 0.9, q[1] * 0.9 + 40, q[2] * 0.9)];
      put(mad(q, norm(add(add(norm(g), mul(came, 0.55)), mul(gnarl, 0.55))), step), i);
    }
    if (pos.length > 9000) break;
  }

  const n = pos.length, kids = new Uint16Array(n), load = new Float64Array(n), radius = new Float32Array(n);
  for (let i = n - 1; i > 0; i--) { if (!kids[i]) load[i] = 1; load[parent[i]] += load[i]; kids[parent[i]]++; }
  const trunkR = 0.13 + age * 0.0052;
  for (let i = 0; i < n; i++) radius[i] = Math.max(0.011, trunkR * (load[i] / load[0]) ** 0.46);
  const heir = new Int32Array(n).fill(-1); // the main limb keeps its girth through a fork
  for (let i = 1; i < n; i++) if (heir[parent[i]] < 0 || load[i] > load[heir[parent[i]]]) heir[parent[i]] = i;
  for (let i = 1; i < n; i++) if (heir[parent[i]] === i) radius[i] = Math.max(radius[i], radius[parent[i]] * 0.9);
  const flex = new Float32Array(n);
  const longest = Math.max(...reach);
  for (let i = 0; i < n; i++) flex[i] = (reach[i] / longest) ** 1.7 * 0.75 + (1 - radius[i] / trunkR) ** 6 * 0.12 * (reach[i] / longest);

  const nearestLobe = (p) => lobes.reduce((m, l) => (len(sub(p, l.c)) / l.r < len(sub(p, m.c)) / m.r ? l : m));
  const heart = [0, H * 0.55, 0];
  const leaves = [];
  for (let i = 1; i < n; i++) {
    if (load[i] > 2.5 || reach[i] < trunkH * 1.6) continue;
    const l = nearestLobe(pos[i]);
    for (let k = 0; k < 9; k++) {
      const p = mad(pos[i], norm([R() - 0.5, R() - 0.45, R() - 0.5]), 0.1 + R() * 0.34);
      const nrm = norm(add(add(mul(norm(sub(p, l.c)), 1), mul(norm(sub(p, heart)), 0.55)), [(R() - 0.5) * 0.5, 0.15 + (R() - 0.5) * 0.5, (R() - 0.5) * 0.5]));
      leaves.push({ p: add(p, base), n: nrm, node: i, lobe: l.index, size: 0.15 + R() * 0.1, seed: R(), depth: clamp(1 - len(sub(p, l.c)) / (l.r * 1.25)) });
    }
  }
  for (let i = 0; i < n; i++) pos[i] = add(pos[i], base);
  for (const l of lobes) {
    l.c = add(l.c, base);
    let best = 0, d = 1e9;
    for (let i = 0; i < n; i += 3) { const q = len(sub(pos[i], l.c)); if (q < d) { d = q; best = i; } }
    l.node = best;
  }

  // Wind: how far a piece of wood at this node is pushed at time t
  const sway = (i, t, wind) => {
    const p = pos[i], f = flex[i];
    if (f < 1e-4) return [0, 0, 0];
    const w = wind.at(p, t), hum = Math.sin(t * 2.1 + p[0] * 0.5 + p[2] * 0.4) * 0.16 * (0.3 + w);
    const push = f * (w * 1.15 + hum);
    return [wind.dir[0] * push, -push * push * 0.16 + f * 0.1 * Math.sin(t * 3.1 + p[2]) * w, wind.dir[2] * push + f * 0.1 * Math.sin(t * 2.4 + p[0]) * w];
  };
  const pose = (t, wind) => {
    const moved = new Array(n);
    for (let i = 0; i < n; i++) moved[i] = add(pos[i], sway(i, t, wind));
    return {
      nodes: moved,
      leaf: (k) => {
        const l = leaves[k], w = wind.at(l.p, t), flutter = 0.03 * (0.4 + 1.6 * w);
        const s = sub(moved[l.node], pos[l.node]);
        return [l.p[0] + s[0] + flutter * Math.sin(t * 7 + l.seed * 90), l.p[1] + s[1] + flutter * Math.sin(t * 8.3 + l.seed * 50), l.p[2] + s[2]];
      },
      lobes: lobes.map((l) => ({ ...l, c: add(l.c, sub(moved[l.node], pos[l.node])), wind: wind.at(l.c, t) })),
    };
  };
  return { base, H, trunkH, trunkR, spread, pos, parent, kids, radius, load, reach, leaves, lobes, pose, crown: add(base, heart) };
}

// Bark ring at a node: roots flare at the ground, ridges run up the trunk
export function ringAt(oak, nodes, i, sides, grow = 1) {
  const p = nodes[i], q = oak.parent[i] >= 0 ? nodes[oak.parent[i]] : [p[0], p[1] - 1, p[2]];
  const axis = norm(sub(p, q));
  const a = norm(cross(axis, Math.abs(axis[2]) > 0.92 ? [1, 0, 0] : [0, 0, 1])), b = cross(axis, a);
  const up = Math.max(0, p[1] - oak.base[1]), P = [], N = [];
  for (let k = 0; k < sides; k++) {
    const t = (k / sides) * TAU, d = add(mul(a, Math.cos(t)), mul(b, Math.sin(t)));
    const flare = oak.reach[i] < oak.trunkH * 1.2 ? 1 + 0.95 * Math.exp(-up / 0.42) * (0.75 + 0.45 * Math.cos(t * 5 + 1)) + 0.05 * Math.sin(t * 9) : 1;
    P.push(mad(p, d, oak.radius[i] * grow * flare)); N.push(d);
  }
  return { P, N, axis };
}
