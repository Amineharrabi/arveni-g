// Paper: cut sheets under a lamp, moved by hand and photographed on threes.
//  shape   - everything is a flat sheet with a scissor or torn edge
//  surface - fibre, thickness, stacked shadows
//  motion  - each pose is held for three frames, and no piece goes back exactly where it was
import { add, sub, mul, mad, norm, dot, cross, mix, mix3, clamp, smooth, hash, noise, fbm, project, hex, rng, TAU } from '../core.js';
import { openTable } from './paper-stack.js';

export const motion = { hold: 3, stiffness: 190, damping: 11, exaggerate: 1.15 };

const C = Object.fromEntries(Object.entries({
  sky0: '#3f3d6b', sky1: '#5f4f86', sky2: '#8f6592', sky3: '#c67f8b', sky4: '#e9a183', sky5: '#f2bf8d', sky6: '#f7d8a8',
  halo: '#f6b765', sun: '#fbd273', core: '#fff0c4', cloud: '#fbe3cb', cloudBack: '#eab4a4',
  far0: '#b98aa0', far1: '#9a7498', far2: '#7c628e', glint: '#fbd98c',
  sea0: '#8f82a8', sea1: '#7d79a5', sea2: '#6b6f9e', sea3: '#5a6595', sea4: '#4b5a89', sea5: '#3e4e7b', sea6: '#33436c',
  bark: '#6f4a3a', barkLit: '#93674b', slit: '#54362f',
  leaf0: '#28473f', leaf1: '#355a43', leaf2: '#476e44', leaf3: '#628347', leaf4: '#8c9a48', leaf5: '#c2a64a',
  hillA: '#b9a552', hillB: '#9c9a4b', hillC: '#7d8b45', hillD: '#5f7a43', hillE: '#486a44', hillF: '#365a45', hillG: '#294a42', hillH: '#203b3a',
  petal: '#fdeedd', petal2: '#f3a7a0', pistil: '#f0b445', white: '#fff6e6', iris: '#e9a93c', black: '#231a2e', line: '#5b1f30', rust: '#c9713a', letter: '#fdf0d9',
}).map(([k, v]) => [k, hex(v)]));
const tint = (c, to, t) => mix3(c, to, t);

const ROWS = { // where the strips of hill stand, front to back planes of constant z
  wide: { behind: [-6, -3.2], mid: [-0.5, 0.7], front: [2.4, 3.8, 5.3, 6.9, 8.6] },
  close: { behind: [-6, -3.2], mid: [-0.6, 0.55], front: [2.36, 2.95] },
  side: { behind: [-6, -3.4], mid: [-1.1, -0.25], front: [1.5, 2.3, 3.2, 4.2] },
};

export async function create({ gpu, world, colors }) {
  const table = await openTable(gpu), st = table.stack, { W, H, k: K } = st;
  const things = Object.values(world.film.place.things), octo = things.find((t) => t.kind === 'octopus'), bowler = things.find((t) => t.kind === 'bowler');
  const skin = hex(colors[octo?.skin ?? 'coral']), felt = hex(colors[bowler?.felt ?? 'ink']), band = hex(colors[bowler?.band ?? 'cream']);
  const sunAz = Math.atan2(world.sun[0], -world.sun[2]), sunEl = Math.asin(world.sun[1]);
  const glyphs = new Map();

  function render(state, pose) {
    const { cam, t, tau } = state, frame = state.shot.camera.frame, foc = (cam.s * H) / 2;
    st.reset(pose);
    const px = (p) => { const q = project(cam, p); return [(q[0] + 1) * 0.5 * W, (1 - q[1]) * 0.5 * H, q[2]]; };
    const sky = (az, el) => px(add(cam.eye, mul([Math.sin(az) * Math.cos(el), Math.sin(el), -Math.cos(az) * Math.cos(el)], 1500)));
    const yaw = Math.atan2(cam.f[0], -cam.f[2]), half = Math.atan(cam.aspect / cam.s) + 0.09;
    const sweep = (step, el) => { const out = []; for (let i = Math.floor((yaw - half) / step); i * step <= yaw + half + step; i++) out.push(sky(i * step, el(i * step))); return out; };
    const still = { jitter: 0.3, turn: 0.0002, boil: 0.35 };

    // ------------------------------------------------------------------ sky
    const full = [[-60, -60], [W + 60, -60], [W + 60, H + 60], [-60, H + 60]];
    st.sheet(C.sky0, { ...still, seed: 1, gap: 0, warp: 0 }, (s) => s.fan(full));
    [0.5, 0.39, 0.295, 0.215, 0.145, 0.078].forEach((e, i) => st.sheet(C[`sky${i + 1}`], { ...still, seed: 2 + i, gap: 13, blur: 13, torn: 1, warp: 3, dark: 0.4 }, (s) => s.under(sweep(0.012, (az) =>
      e * (0.84 + 0.26 * Math.exp(-((az - sunAz) ** 2) / 0.4)) + 0.02 * fbm(az * 5 + i * 13, i) + 0.005 * noise(az * 30, i * 5)))));
    const sun = sky(sunAz, sunEl), wob = (i) => (hash(pose, 60 + i) - 0.5) * 0.02;
    [[0.118, C.halo], [0.092, C.sun], [0.066, C.core]].forEach(([r, c], i) => st.sheet(c, { ...still, seed: 20 + i, gap: 9, dark: 0.36, warp: 2.6 }, (s) => {
      const p = []; for (let j = 0; j < 30; j++) { const a = (j / 30) * TAU + wob(i), q = r * foc * (1 + 0.022 * noise(j * 0.9, i * 7)); p.push([sun[0] + Math.cos(a) * q, sun[1] + Math.sin(a) * q]); } s.fan(p); }));

    const titled = state.shot.title && world.cams[state.index][0];
    world.land.clouds.forEach((c, i) => {
      const az = c.az - t * 0.0016, el = c.el * 0.7 + 0.035, q = sky(az, el), w = c.w * foc * 0.5, h = c.h * foc * 1.75;
      if (titled) { const n = project(titled, add(titled.eye, mul([Math.sin(c.az) * Math.cos(el), Math.sin(el), -Math.cos(c.az) * Math.cos(el)], 900))); if (n[0] < 0.12 && n[1] > 0.22 && n[1] < 0.95) return; }
      const puff = (ox, oy, k, color, seed, gap) => st.sheet(color, { ...still, seed, gap, dark: 0.34, warp: 2 }, (s) => {
        for (let j = 0; j < 6; j++) {
          const u = ((j + 0.5) / 6) * 2 - 1, r = Math.max(w / 6.4, h * (0.5 + 0.95 * hash(j, i + 90)) * (1 - 0.5 * u * u)) * k, wide = Math.min(1.5, Math.max(1, (w * 0.25) / r)), x = q[0] + ox + u * w * k * 0.8, y = q[1] + oy, p = [];
          for (let a = 0; a <= 16; a++) p.push([x + Math.cos((a / 16) * Math.PI) * r * wide, y - Math.sin((a / 16) * Math.PI) * r * 1.05]);
          s.fan([...p, [x - r * wide * 0.8, y + h * 0.2], [x + r * wide * 0.8, y + h * 0.2]]);
        } });
      puff(h * 0.7, -h * 0.34, 0.86, C.cloudBack, 30 + i * 2, 10); puff(0, 0, 1, C.cloud, 31 + i * 2, 7);
    });

    // ------------------------------------------------------------------ sea
    const lands = world.land.headlands, cover = [0.0235, 0.036, 0.064];
    const strips = [0, ...cover.slice(0, lands.length), 0.105, 0.16, 0.235, 0.33];
    strips.forEach((dep, i) => {
      const size = 0.012 + dep * 0.34, amp = i ? 0.0012 + dep * 0.045 : 0.0004, drift = (i % 2 ? 1 : -1) * t * size * 0.22;
      st.sheet(C[`sea${Math.min(6, i)}`], { ...still, seed: 50 + i, gap: 9, blur: 8, warp: 1.6, dark: 0.42 }, (s) => s.under(sweep(Math.min(0.012, size / 7), (az) => {
        const a = (az + drift) / size + i * 0.37; return -dep + amp * (Math.abs(Math.sin(a * Math.PI)) - 0.5) * (0.8 + 0.4 * noise(Math.floor(a), i)); })));
      if (i > 0) st.sheet(C.glint, { ...still, seed: 65 + i, gap: 2.5, warp: 1, jitter: 0.8 }, (s) => {
        for (let j = 0; j < 8 + i; j++) {
          const beat = Math.floor(pose / 2), on = hash(j + beat * 3, i + 11); if (on < 0.35) continue;
          const u = hash(j, i * 3 + 1) * 2 - 1, d = dep + (0.25 + 0.6 * hash(j, i + 5)) * ((strips[i + 1] ?? dep * 1.4) - dep), q = sky(sunAz + u * Math.abs(u) * (0.05 + dep * 0.45), -d);
          s.disc(q[0], q[1], (0.012 + dep * 0.09) * foc * (0.5 + on * 0.6), (0.0012 + dep * 0.011) * foc, 0, 12);
        } });
      if (i < lands.length) {
        const pts = lands[i].pts.map(px).filter((q) => q[2] > 30);
        if (pts.length > 1) st.sheet(C[`far${i}`], { ...still, seed: 80 + i, gap: 9, torn: 0.75, warp: 3, dark: 0.36 }, (s) => s.under(pts));
      }
    });

    // ---------------------------------------------------------------- title
    if (state.title) letters(state.title, px, tau);

    // ------------------------------------------------- hill strips and grass
    const root = state.pip.root, rows = ROWS[frame], gale = world.wind.strength(t);
    const strip = (z, color, tall, o = {}) => {
      const away = cam.eye[2] - z; if (away < 1.1) return;
      const lo = Math.tan(clamp(yaw - half, -1.4, 1.4)) * away + cam.eye[0], hi = Math.tan(clamp(yaw + half, -1.4, 1.4)) * away + cam.eye[0];
      const line = []; for (let x = Math.floor(lo / 0.4) * 0.4 - 0.4; x <= hi + 0.8; x += 0.4) line.push(px([x, world.land.height(x, z), z]));
      const seed = 100 + Math.round((z + 10) * 7), wide = world.cams[state.index][0].eye[2] - z > 9 ? 0.17 : 0.105; // fixed per shot, so grass never re-cuts itself
      st.sheet(color, { seed, gap: 13, blur: 12, warp: 1.4, jitter: 0.4, turn: 0.0004, boil: 0.5, dark: 0.46, ...o }, (s) => {
        s.under(line);
        for (let i = Math.floor(lo / wide) - 1; i <= hi / wide + 1; i++) {
          const x = (i + 0.5 * hash(i, seed)) * wide, patchy = clamp(0.62 + 0.75 * noise(x * 0.55, seed));
          const h = tall * patchy * (0.55 + 0.75 * hash(i, seed + 1)) * state.trample(x, z), g = world.land.height(x, z);
          if (h < 0.03) continue;
          const w = world.wind.at([x, g, z], t), bend = (world.wind.dir[0] * w * 0.95 + (hash(i, seed + 2) - 0.5) * 0.5 + 0.06 * Math.sin(t * 6 + i)) * h, b = wide * 0.62;
          const p0 = px([x - b, g - 0.05, z]), p1 = px([x + b, g - 0.05, z]), m0 = px([x - b * 0.62 + bend * 0.32, g + h * 0.55, z]), m1 = px([x + b * 0.62 + bend * 0.32, g + h * 0.55, z]), tip = px([x + bend, g + h * (1 - Math.min(0.35, w * w * 0.18)), z]);
          s.tri(p0[0], p0[1], p1[0], p1[1], m1[0], m1[1]); s.tri(p0[0], p0[1], m1[0], m1[1], m0[0], m0[1]); s.tri(m0[0], m0[1], m1[0], m1[1], tip[0], tip[1]);
        } });
      if (world.land.flowers && !o.plain) flowers(z, lo, hi, seed);
    };
    const flowers = (z, lo, hi, seed) => {
      const heads = [[], []], stems = [], every = 1.5 / world.land.flowers;
      for (let i = Math.floor(lo / every); i <= hi / every; i++) {
        if (hash(i, seed + 9) > 0.5) continue;
        const x = (i + hash(i, seed + 5)) * every; if (Math.abs(x - root[0]) < 1.25 && Math.abs(z - root[2]) < 1.4) continue;
        const g = world.land.height(x, z), h = 0.24 + 0.2 * hash(i, seed + 6), w = world.wind.at([x, g, z], t), a = px([x, g - 0.05, z]), b = px([x + world.wind.dir[0] * w * h * 0.6, g + h, z]);
        stems.push([a, b]); heads[hash(i, seed + 7) < 0.6 ? 0 : 1].push([b, i]);
      }
      const unit = foc / (cam.eye[2] - z);
      st.sheet(C.hillF, { seed: seed + 40, gap: 3, warp: 0.6 }, (s) => stems.forEach(([a, b]) => s.ribbon([a, [(a[0] * 0.6 + b[0] * 0.4), (a[1] + b[1]) / 2], b], [0.014 * unit, 0.012 * unit, 0.01 * unit], false)));
      heads.forEach((list, c) => st.sheet(c ? C.petal2 : C.petal, { seed: seed + 41 + c, gap: 5, warp: 0.8 }, (s) => list.forEach(([b, i]) => { for (let j = 0; j < 5; j++) { const a = (j / 5) * TAU + i + 0.12 * Math.sin(t * 4 + i); s.disc(b[0] + Math.cos(a) * 0.058 * unit, b[1] + Math.sin(a) * 0.052 * unit, 0.05 * unit, 0.034 * unit, a, 10); } })));
      st.sheet(C.pistil, { seed: seed + 44, gap: 2, warp: 0.5 }, (s) => heads.flat().forEach(([b]) => s.disc(b[0], b[1], 0.032 * unit, 0.032 * unit, 0, 10)));
    };
    strip(rows.behind[0], C.hillA, 0.2, { plain: true }); strip(rows.behind[1], C.hillB, 0.24, { plain: true });
    if (world.oak) tree(state, cam, px, foc, gale);
    rows.mid.forEach((z, i) => strip(z, [C.hillB, C.hillC][i], frame === 'wide' ? 0.26 : 0.2));

    // ------------------------------------------------------------ characters
    const mine = depthTo(cam, state.pip.middle);
    loose(state.loose.filter((l) => depthTo(cam, l.p) >= mine), px, foc, 0);
    creature(state, cam, px, foc);
    loose(state.loose.filter((l) => depthTo(cam, l.p) < mine && depthTo(cam, l.p) > mine * 0.66), px, foc, 1); // nothing huge across the lens
    rows.front.forEach((z, i) => strip(z, [C.hillD, C.hillE, C.hillF, C.hillG, C.hillH][Math.min(4, i + (rows.front.length < 3 ? 1 : 0))], [0.2, 0.3, 0.34, 0.36, 0.4][i]));
    table.shoot(st);
  }

  const depthTo = (cam, p) => dot(sub(p, cam.eye), cam.f);
  // A lobed oak leaf along a bent midrib
  function leaf(s, x, y, a, l, fat, bend = 0, lobed = true) {
    const p = [], w = [], n = lobed ? 20 : 9, c = Math.cos(a), d = Math.sin(a);
    for (let i = 0; i <= n; i++) { const u = i / n, v = bend * u * u * l; p.push([x + c * u * l - d * v, y + d * u * l + c * v]); w.push(l * fat * (lobed ? Math.sin(Math.PI * u ** 0.88) ** 0.62 * (1 + 0.23 * Math.cos(u * TAU * 3.1 + 2.9)) : Math.sin(Math.PI * u ** 0.72)) + 0.35 * K); }
    s.ribbon(p, w, false);
  }

  function tree(state, cam, px, foc, gale) {
    const { oak } = world, trunkDepth = depthTo(cam, add(oak.base, [0, 4, 0]));
    const lobes = state.oak.lobes.map((l) => ({ ...l, z: depthTo(cam, l.c) })).filter((l) => l.z > 1.5).sort((a, b) => b.z - a.z);
    const start = st.sheets.length;
    const mass = (l, order) => {
      const [x, y] = px(l.c), u = foc / l.z, R = l.r * u * 1.08, q = order / (lobes.length - 1), R0 = rng(l.index * 13 + 5), sunny = clamp(0.5 - (l.c[0] - oak.base[0]) / 9), lean = -0.55 * l.wind;
      const flap = (i) => 0.1 * Math.sin(state.t * 5.5 + i * 1.7 + l.index) * (0.35 + l.wind);
      const deep = tint(tint(C.leaf0, C.leaf2, q), C.leaf3, sunny * 0.25), mid = tint(tint(C.leaf1, C.leaf3, q), C.leaf4, sunny * 0.3), lit = tint(C.leaf4, C.leaf5, sunny * 0.9);
      const veins = [], close = state.shot.camera.frame !== 'wide'; // far off, a plain pointed leaf reads better than a lobed one
      const L = 0.62 * u, o = { gap: 9, warp: 1.2, jitter: 0.7, turn: 0.0012, dark: 0.44, origin: [x, y] };
      st.sheet(deep, { ...o, seed: 200 + l.index * 3, gap: 14 }, (s) => {
        const p = []; for (let i = 0; i < 16; i++) { const a = (i / 16) * TAU, r = R * (0.84 + 0.1 * noise(i * 0.8, l.index)); p.push([x + Math.cos(a) * r, y + Math.sin(a) * r * 0.84]); } s.fan(p);
        for (let i = 0; i < 34; i++) { const a = (i / 34) * TAU + R0() * 0.16, r = R * (0.68 + 0.14 * R0()); leaf(s, x + Math.cos(a) * r, y + Math.sin(a) * r * 0.84, a + (R0() - 0.5) * 0.8 + lean * Math.sin(a) * -0.5 + flap(i), L * (0.75 + R0() * 0.45), close ? 0.25 : 0.2, (R0() - 0.5) * 0.5, close); }
      });
      const scatter = (color, n, seed, bias, reach, size) => st.sheet(color, { ...o, seed, gap: 6 }, (s) => {
        for (let i = 0; i < n; i++) { const a = R0() * TAU, r = Math.sqrt(R0()) * R * reach, X = x + Math.cos(a) * r - R * bias, Y = y + Math.sin(a) * r * 0.78 - R * bias * 0.85;
          const a1 = Math.atan2(Y - y - R * 0.1, X - x) + (R0() - 0.5) * 1.1 + lean * 0.4 + flap(i + 40), l1 = L * size * (0.75 + R0() * 0.5), b1 = (R0() - 0.5) * 0.6;
          leaf(s, X, Y, a1, l1, close ? 0.24 : 0.19, b1, close); veins.push([X, Y, a1, l1, b1]); }
      });
      const vein = (color, seed) => { // only worth cutting when the camera is close
        const list = veins.splice(0); if (!close) return;
        st.sheet(color, { ...o, seed, gap: 0.4, warp: 0.5, dark: 0.08, edge: 0 }, (s) => list.forEach(([X, Y, a, l1, b]) => { const p = []; for (let i = 0; i <= 5; i++) { const u = -0.1 + i * 0.19, v = b * u * u * l1; p.push([X + Math.cos(a) * u * l1 - Math.sin(a) * v, Y + Math.sin(a) * u * l1 + Math.cos(a) * v]); } s.ribbon(p, [0.016, 0.015, 0.013, 0.01, 0.007, 0.003].map((k) => k * l1), false); }));
      };
      const id = 201 + l.index * 3;
      // up close one sheet of leaves is too few: glue on more, in more tones, so they shade each other
      if (close) { scatter(tint(deep, mid, 0.5), 30, 600 + l.index * 6, 0, 0.98, 0.74); vein(deep, 601 + l.index * 6); scatter(mid, 26, id, 0.06, 0.9, 0.74); vein(tint(deep, mid, 0.3), 602 + l.index * 6); scatter(tint(mid, lit, 0.4), 20, 603 + l.index * 6, 0.12, 0.86, 0.7); }
      else { scatter(tint(deep, mid, 0.55), 26, id + 400, 0, 0.95, 0.85); scatter(mid, 30, id, 0.06, 0.88, 0.82); }
      vein(mid, 604 + l.index * 6); scatter(lit, (close ? 10 : 6) + Math.round(12 * sunny), id + 1, 0.3, close ? 0.75 : 0.62, close ? 0.68 : 0.8); vein(tint(mid, lit, 0.4), 605 + l.index * 6);
    };
    const limbs = (min, grow, shift, color, seed, gap, cut = 0) => st.sheet(color, { seed, gap, warp: 2.4, jitter: 0.4, turn: 0.0004, dark: 0.44 }, (s) => {
      for (let i = 1; i < oak.pos.length; i++) {
        if (oak.radius[i] < min) continue;
        const j = oak.parent[i], a = px(state.oak.nodes[j]), b = px(state.oak.nodes[i]); if (a[2] < 0.6 || b[2] < 0.6) continue;
        if (cut && noise(oak.reach[i] * 1.1, cut, oak.radius[i] * 3) < 0.05) continue; // long cracks, not dashes
        const flare = (n) => { const up = Math.max(0, state.oak.nodes[n][1] - oak.base[1]); return oak.reach[n] < oak.trunkH * 1.3 ? 1 + 0.85 * Math.exp(-up / 0.42) : 1; };
        const ra = ((oak.radius[j] * flare(j) * foc) / a[2]), rb = ((oak.radius[i] * flare(i) * foc) / b[2]);
        const wa = Math.min(ra, rb * 1.5) * grow, wb = rb * grow;
        s.ribbon([[a[0] + ra * shift, a[1]], [b[0] + rb * shift, b[1]]], [wa, wb], wb > 1);
      } });
    const back = lobes.filter((l) => l.z > trunkDepth + 0.6), front = lobes.filter((l) => l.z <= trunkDepth + 0.6);
    back.forEach((l, i) => mass(l, i));
    limbs(0.05, 1.18, 0, C.bark, 180, 10); limbs(0.13, 0.36, -0.5, C.barkLit, 181, 3); limbs(0.2, 0.055, 0.34, C.slit, 182, 1, 3.3); limbs(0.2, 0.045, -0.04, C.slit, 183, 1, 8.7); limbs(0.24, 0.04, 0.66, C.slit, 184, 1, 5.1);
    front.forEach((l, i) => mass(l, i + back.length));
    st.lift(start, { gap: 34, blur: 24, dark: 0.3 });
  }

  function loose(list, px, foc, side) {
    [C.leaf4, C.rust, C.leaf5].forEach((c, i) => st.sheet(c, { seed: 300 + i + side * 5, gap: side ? 26 : 16, blur: side ? 16 : 10, warp: 0.6, dark: 0.26, jitter: 1 }, (s) => {
      for (const l of list) if (l.seed % 3 === i) { const [x, y, z] = px(l.p), L = (l.size * 2.7 * l.fade * foc) / z; if (L > 3 * K) leaf(s, x, y, l.spin, L, 0.07 + 0.2 * Math.abs(Math.cos(l.tilt)), 0.5 * Math.sin(l.tilt), false); }
    }));
    // a crease down the middle
    st.sheet(C.leaf2, { seed: 320 + side, gap: 0.4, warp: 0.6, dark: 0.1, edge: 0, jitter: 0 }, (s) => {
      for (const l of list) { const [x, y, z] = px(l.p), L = (l.size * 2.7 * l.fade * foc) / z, b = 0.5 * Math.sin(l.tilt); if (L < 14 * K) continue;
        const c = Math.cos(l.spin), d = Math.sin(l.spin), p = []; for (let i = 0; i <= 5; i++) { const u = -0.14 + i * 0.2, v = b * u * u * L; p.push([x + c * u * L - d * v, y + d * u * L + c * v]); }
        s.ribbon(p, [0.022, 0.02, 0.017, 0.013, 0.009, 0.004].map((k) => k * L), false); }
    });
  }

  function creature(state, cam, px, foc) {
    const { pip, hat } = state, U = pip.S * foc / Math.max(1, depthTo(cam, pip.middle));
    const view = (p) => norm(sub(cam.eye, p)), find = (part) => pip.patches.filter((p) => p.part === part);
    const skinOf = (p, floor = 0.04) => (s) => {
      const q = p.P.map(px), turned = p.P.map((v, i) => (floor < -1 ? 1 : dot(p.N[i], view(v)) - floor));
      for (let j = 0; j < p.nv - 1; j++) for (let i = 0; i < p.nu - 1; i++) {
        const a = j * p.nu + i, b = a + 1, c = a + p.nu, d = c + 1;
        for (const tri of [[a, b, d], [a, d, c]]) {
          // trim exactly where the surface turns away, so the cut line stays clean
          const keep = [];
          for (let e = 0; e < 3; e++) {
            const m = tri[e], n = tri[(e + 1) % 3], f = turned[m], g = turned[n];
            if (f >= 0) keep.push(q[m]);
            if (f >= 0 !== g >= 0) keep.push(mix3(q[m], q[n], f / (f - g)));
          }
          for (let e = 1; e < keep.length - 1; e++) s.tri(keep[0][0], keep[0][1], keep[e][0], keep[e][1], keep[e + 1][0], keep[e + 1][1]);
        }
      } };
    const all = (patches, floor) => (s) => patches.forEach((p) => skinOf(p, floor)(s));
    const start = st.sheets.length, mid = px(pip.middle), h = (i) => hash(st.pose, 400 + i) * 2 - 1;
    // the puppet shifts as one, its parts only slightly against each other
    st.about = [mid[0], mid[1]]; st.push = [h(1) * 0.7, h(2) * 0.5, h(3) * 0.004];
    const near = clamp(U / 300, 0.3, 1), o = { warp: 1.3 * near, jitter: 0.35 * near, turn: 0.0025, boil: 0.45 * near, dark: 0.42 };

    const dark = tint(skin, hex('#7a2038'), 0.3), light = tint(skin, hex('#ffc27a'), 0.3), pale = tint(skin, hex('#fff0d8'), 0.72);
    const arms = Array.from({ length: 8 }, (_, k) => { const p = find(`tentacle${k}`)[0]; const m = p.spine.slice(4, 20).reduce((a, q) => a + depthTo(cam, q), 0) / 16; return { k, p, m }; }).sort((a, b) => b.m - a.m);
    const top = Math.max(...pip.patches.find((p) => p.part === 'head').P.slice(0, 5).map((p) => p[1]));
    const raised = (a) => a.p.spine.at(-1)[1] > pip.middle[1] + (top - pip.middle[1]) * 0.55;
    const arm = (a) => {
      const q = a.p.spine.map(px), w = a.p.rad.map((r, j) => (r * 1.06 * foc) / q[j][2]), c = tint(dark, skin, clamp(0.62 - (a.m - depthTo(cam, pip.middle)) / (0.9 * pip.S)));
      st.sheet(a.k % 2 ? tint(c, light, 0.28) : c, { ...o, seed: 410 + a.k, gap: 7 }, (s) => s.ribbon(q.map((z) => [z[0], z[1]]), w));
      st.sheet(pale, { ...o, seed: 420 + a.k, gap: 1.6, warp: 0.5 }, (s) => { for (const d of pip.discs) if (d.part === a.p.part) { const f = dot(d.n, view(d.p)); if (f > 0.12) { const z = px(d.p), r = (d.r * 1.25 * foc) / z[2]; if (r > 0.8 * K) s.disc(z[0], z[1], r, r * (0.45 + 0.55 * f), Math.atan2(-dot(d.n, cam.u), dot(d.n, cam.r)) + Math.PI / 2, 12); } } });
    };
    const eye = (part, seed) => {
      const list = find(part), by = (m) => list.filter((p) => p.mat === m), [upper, lower] = by('skin');
      st.sheet(C.white, { ...o, seed, gap: 5, warp: 0.8 }, all(by('eye'), -2));
      st.sheet(C.iris, { ...o, seed: seed + 1, gap: 2.5, warp: 0.6 }, all(by('iris'), 0.02));
      st.sheet(C.black, { ...o, seed: seed + 2, gap: 2, warp: 0.6 }, all(by('pupil'), 0.02));
      st.sheet(C.white, { ...o, seed: seed + 3, gap: 1.5, warp: 0.3 }, all(by('glint'), 0.02));
      // Lids are flat pieces slid over the eye, level with the head, so they never turn into eyebrows
      const e = pip.eyes[part === 'eyeL' ? 0 : 1], [cx, cy, cz] = px(e.c), r = (e.r * foc) / cz;
      const eu = cross(e.out, norm(cross(pip.U, e.out))), rise = (p) => clamp(dot(sub(p.P[(p.nv - 1) * p.nu + (p.nu >> 1)], e.c), eu) / (e.r * 1.08), -1, 1);
      const ux = dot(pip.U, cam.r), uy = dot(pip.U, cam.u), ul = Math.hypot(ux, uy), at = (x, y) => [cx + (x * uy + y * ux) * r / ul, cy + (x * ux - y * uy) * r / ul];
      const rim = (h, sag, x) => h - sag * (1 - (x * x) / Math.max(0.05, 1.18 - h * h));
      const lid = (h, sag, side, big) => (s) => {
        const w = Math.sqrt(Math.max(0, big * big - h * h)), p = [];
        for (let i = 0; i <= 12; i++) { const x = mix(-w, w, i / 12); p.push(at(x, rim(h, sag, x))); }
        const a0 = Math.atan2(h, w), sweep = side > 0 ? Math.PI - 2 * a0 : -(Math.PI + 2 * a0);
        for (let i = 1; i < 18; i++) { const a = a0 + (sweep * i) / 18; p.push(at(Math.cos(a) * big, Math.sin(a) * big)); }
        const m = at(0, (rim(h, sag, 0) + side * big) / 2); for (let i = 0; i < p.length; i++) { const b = p[(i + 1) % p.length]; s.tri(m[0], m[1], p[i][0], p[i][1], b[0], b[1]); }
      };
      const hi = rise(upper), lo = rise(lower);
      if (lo > -0.74) st.sheet(light, { ...o, seed: seed + 4, gap: 3, warp: 0.6 }, lid(lo, -0.14, -1, 1.06));
      if (hi < 0.76) {
        const sag = mix(0.24, -0.1, smooth(-0.4, 0.6, hi)), w = Math.sqrt(Math.max(0, 1.17 - hi * hi)), brow = [];
        st.sheet(light, { ...o, seed: seed + 5, gap: 5, warp: 0.6 }, lid(hi, sag, 1, 1.09));
        for (let i = 0; i <= 12; i++) { const x = mix(-w, w, i / 12) * 1.03; brow.push(at(x, rim(hi, sag, x))); }
        st.sheet(C.line, { ...o, seed: seed + 6, gap: 1.5, warp: 0.3 }, (s) => s.ribbon(brow, brow.map((_, i) => r * 0.045 * (0.35 + Math.sin((i / 12) * Math.PI)))));
      }
    };
    const low = arms.filter((a) => !raised(a)), high = arms.filter(raised);
    low.forEach(arm);
    const eyes = pip.eyes.map((e, i) => ({ part: i ? 'eyeR' : 'eyeL', f: dot(e.out, view(e.c)), z: depthTo(cam, e.c), seed: 440 + i * 10 })).sort((a, b) => b.z - a.z);
    eyes.filter((e) => e.f < 0.12).forEach((e) => eye(e.part, e.seed));
    st.sheet(skin, { ...o, seed: 401, gap: 11 * near, warp: 2.4 * near }, (s) => { skinOf(find('head')[0], -2)(s); const j = px(mad(pip.middle, pip.U, -0.36 * pip.S)); s.disc(j[0], j[1], 0.385 * U, 0.2 * U, Math.atan2(dot(pip.U, cam.r), dot(pip.U, cam.u)), 30); });
    st.sheet(dark, { ...o, seed: 402, gap: 2.5 }, all(find('spot'), 0.1)); st.sheet(tint(skin, hex('#ffb59c'), 0.62), { ...o, seed: 403, gap: 2.5 }, all(find('cheek'), 0.08));
    st.sheet(C.line, { ...o, seed: 404, gap: 1.5, warp: 0.5 }, all(find('mouth'), 0.02));
    eyes.filter((e) => e.f >= 0.12).forEach((e) => eye(e.part, e.seed));
    high.forEach((a) => {
      arm(a);
      const j = px(a.p.spine[2]), r = 0.04 * U; // a brass fastener holds the arm that waves
      st.sheet(hex('#b98432'), { ...o, seed: 480, gap: 3, warp: 0.2 }, (s) => s.disc(j[0], j[1], r)); st.sheet(hex('#f3d489'), { ...o, seed: 481, gap: 0.5, warp: 0.2 }, (s) => s.disc(j[0] - r * 0.28, j[1] - r * 0.3, r * 0.42));
    });

    // the hat shows its top or its lining depending on how it tumbles
    const part = (n) => hat.patches.filter((p) => p.part === n), above = dot(hat.U, view(hat.p)) > -0.16, lining = tint(felt, [0.05, 0.05, 0.12], 0.5);
    const crown = () => { st.sheet(felt, { ...o, seed: 470, gap: 7, warp: 1.6 }, all(part('hatCrown'), -2)); st.sheet(band, { ...o, seed: 471, gap: 3, warp: 0.7 }, all(part('hatBand'), 0.05)); };
    const brim = () => st.sheet(tint(felt, [0.45, 0.5, 0.75], 0.14), { ...o, seed: 472, gap: 7 }, all(part('hatBrim'), -2));
    if (above) { brim(); crown(); } else { crown(); brim(); if (hat.mode !== 'worn') st.sheet(lining, { ...o, seed: 473, gap: 2 }, all(part('hatInside'), -2)); }
    st.about = [0, 0]; st.push = [0, 0, 0];
    st.lift(start, { gap: clamp(U * 0.07, 12, 30) / K, dark: 0.36 });
  }

  // Letters cut from heavy card
  function glyph(ch) {
    let g = glyphs.get(ch); if (g) return g;
    const size = 420, c = new OffscreenCanvas(size * 1.6, size * 1.6), x = c.getContext('2d', { willReadFrequently: true });
    x.font = `900 ${size}px "Arial Black", "Segoe UI Black", sans-serif`; x.textBaseline = 'alphabetic'; x.fillText(ch, size * 0.2, size * 1.15);
    const w = x.measureText(ch).width / size, d = x.getImageData(0, 0, c.width, c.height).data, runs = [], step = 2;
    for (let j = 0; j < c.height; j += step) for (let i = 0, a = -1; i <= c.width; i++) {
      const on = i < c.width && d[(j * c.width + i) * 4 + 3] > 127;
      if (on && a < 0) a = i; if (!on && a >= 0) { runs.push([a / size - 0.2 - w / 2, i / size - 0.2 - w / 2, 1.15 - 0.36 - j / size, 1.15 - 0.36 - (j + step) / size]); a = -1; }
    }
    glyphs.set(ch, (g = { w, runs })); return g;
  }
  function letters(title, px, tau) {
    const set = [...title.text].map(glyph), gap = 0.015, total = set.reduce((a, g, i) => a + (title.text[i] === ' ' ? 0.3 : g.w) + gap, -gap);
    let x = -total / 2;
    title.letters.forEach((l, i) => {
      const g = set[i], w = title.text[i] === ' ' ? 0.3 : g.w, cx = x + w / 2; x += w + gap;
      if (l.ch === ' ' || l.alpha < 0.02) return;
      const leaving = l.dx < -0.02 && l.alpha < 1 || l.dx < -0.3, up = leaving ? 0 : 1 - l.alpha;
      const size = leaving ? Math.sqrt(l.alpha) : 1 + up * 0.55, flip = leaving ? Math.cos(l.dx * 2.2) * 0.8 + 0.2 : 1;
      const tilt = l.rot + (hash(i, 9) - 0.5) * 0.12, c = Math.cos(tilt) * size, s = Math.sin(tilt) * size, oy = (hash(i, 4) - 0.5) * 0.09 + up * 1.5 + 0.34;
      const at = (u, v) => { u *= flip; return px(title.place(cx + l.dx * (leaving ? 1 : 0.25) + u * c + v * s, l.dy + oy - u * s + v * c)); };
      st.sheet(i % 2 ? C.letter : tint(C.letter, C.core, 0.6), { seed: 500 + i, gap: 11 + up * 40 + (leaving ? 16 : 0), dark: 0.46 - up * 0.2, warp: 2.4, jitter: 0.9, turn: 0.006, boil: 0.5 }, (q) => {
        for (const [a, b, y0, y1] of g.runs) { const A = at(a, y0), B = at(b, y0), D = at(b, y1), E = at(a, y1); q.tri(A[0], A[1], B[0], B[1], D[0], D[1]); q.tri(A[0], A[1], D[0], D[1], E[0], E[1]); }
      });
    });
  }
  return { output: table.output, render };
}
