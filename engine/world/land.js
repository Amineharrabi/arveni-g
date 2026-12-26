// Hill, sea, headlands, clouds, sun and wind.
import { rng, noise, fbm, norm, patch, clamp, smooth, mix } from '../core.js';

export const SUN = norm([-0.62, 0.15, -0.77]); // where the sun is
export const KEY = norm([-0.8, 0.5, 0.33]); // where the light reads from, cheated toward the viewer as painters do
export const SEA_LEVEL = -14;

export function makeLand(film) {
  const s = film.seed * 13.7;
  const height = (x, z) => {
    const crest = 3.2 * Math.exp(-((x - 1) ** 2) / 450 - ((z + 1) ** 2) / 128);
    const knoll = 1.1 * Math.exp(-((x + 13) ** 2) / 13 - ((z - 0.4) ** 2) / 26);
    const cliff = Math.max(0, -z - 9), side = Math.max(0, Math.abs(x + 3) - 27);
    return crest + knoll + 0.2 * fbm(x * 0.17 + s, z * 0.17, 3) - cliff * cliff * 0.05 - side * side * 0.03;
  };
  const normal = (x, z) => {
    const e = 0.15;
    return norm([height(x - e, z) - height(x + e, z), 2 * e, height(x, z - e) - height(x, z + e)]);
  };

  const R = rng(film.seed + 40);
  const ranges = [
    { dist: 720, from: -1.75, to: -0.93, tall: 58 },
    { dist: 480, from: -0.47, to: 0.6, tall: 44 },
    { dist: 270, from: -0.06, to: 1.35, tall: 34 },
  ];
  const headlands = ranges.slice(0, film.place.headlands).map((r, k) => {
    const pts = [];
    for (let i = 0; i <= 90; i++) {
      const u = i / 90, az = mix(r.from, r.to, u);
      const env = smooth(0, 0.35, u) * smooth(0, 0.3, 1 - u);
      const y = SEA_LEVEL + r.tall * env * (0.72 + 0.34 * fbm(az * 5 + k * 9, s));
      pts.push([Math.sin(az) * r.dist, y, -Math.cos(az) * r.dist]);
    }
    return { ...r, pts, index: k };
  });

  const count = { none: 0, few: 5, many: 9 }[film.place.clouds] ?? 5;
  const clouds = Array.from({ length: count }, (_, i) => ({
    az: -1.25 + (i + 0.5) * (1.9 / count) + (R() - 0.5) * 0.12,
    el: 0.1 + 0.3 * ((i * 0.618) % 1) + R() * 0.03,
    w: 0.16 + R() * 0.16, h: 0.018 + R() * 0.018, seed: i * 17.3,
  }));

  const hill = patch('grass', 190, 110, (u, v) => {
    const x = -48 + u * 94, z = 25 - v * 52;
    return [x, height(x, z), z];
  }, { outward: [0, -500, 0], part: 'hill' });

  // Ground points spread the way the camera sees them: dense nearby, sparse far off
  const scatter = (cams, n, seed, near = 1.6, far = 46) => {
    const Q = rng(seed), out = [];
    while (out.length < n) {
      const c = cams[(Q() * cams.length) | 0];
      const d = near * (far / near) ** Q();
      const side = (Q() * 2 - 1) * 1.2 * Math.tan((c.fov * Math.PI) / 360) * c.aspect * d;
      const f = norm([c.f[0], 0, c.f[2]]), r = c.r;
      const x = c.eye[0] + f[0] * d + r[0] * side, z = c.eye[2] + f[2] * d + r[2] * side;
      if (Math.abs(x) < 46 && z > -20 && z < 24) out.push([x, z, Q(), Q(), Q()]);
    }
    return out;
  };
  return { height, normal, headlands, clouds, hill, scatter, flowers: { none: 0, some: 1, many: 2.5 }[film.place.flowers] ?? 0 };
}

export function makeWind(film) {
  const dir = norm([-0.94, 0, -0.34]);
  const gusts = [];
  for (const shot of film.shots) for (const e of shot.events)
    if (e.who === 'wind') gusts.push({ a: shot.start + e.t, b: shot.start + e.t + e.dur, power: e.power, wholeShot: e.t === 0 });
  const strength = (t) => {
    let s = film.place.breeze;
    for (const g of gusts) {
      const rise = g.wholeShot ? (t >= g.a ? 1 : 0) : smooth(g.a, g.a + 0.55, t);
      s = Math.max(s, mix(film.place.breeze, g.power, rise * (1 - smooth(g.b - 0.1, g.b + 0.9, t))));
    }
    return s;
  };
  // Pressure at a point: gusts are waves that travel across the hill
  const at = (p, t) => {
    const along = p[0] * dir[0] + p[2] * dir[2];
    const s = strength(t);
    const wave = noise(along * 0.16 - t * (0.9 + s * 1.3), p[1] * 0.12, p[2] * 0.1);
    const fine = noise(along * 0.55 - t * 2.6, p[1] * 0.4, p[2] * 0.4 + 9);
    return s * (0.72 + 0.55 * wave + 0.2 * fine);
  };
  return { dir, strength, at, gusts };
}

// Loose leaves that only exist while it gusts
export function looseLeaves(film, wind, center, t, n = 70) {
  const out = [];
  for (let i = 0; i < n; i++) {
    const R = rng(i * 7 + 3 + film.seed), life = 2.2 + R() * 1.4;
    const phase = (t + i * 0.37) % life;
    if (wind.strength(t - phase + 0.1) < 0.5) continue; // only a gust shakes one loose
    const v = 4.5 + R() * 4;
    const p = [center[0] + (R() - 0.3) * 9, center[1] + (R() - 0.35) * 5, center[2] + (R() - 0.3) * 8];
    p[0] += wind.dir[0] * v * phase + 0.6 * Math.sin(phase * 3 + i);
    p[1] += 0.7 * Math.sin(phase * 2.3 + i * 2) - 0.45 * phase * phase * 0.5;
    p[2] += wind.dir[2] * v * phase + 0.5 * Math.cos(phase * 2.7 + i);
    out.push({ p, spin: phase * (4 + R() * 5) + i, tilt: i * 1.7 + phase * 2, size: 0.1 + R() * 0.09, fade: clamp(Math.min(phase * 4, (life - phase) * 3)), seed: i });
  }
  return out;
}
