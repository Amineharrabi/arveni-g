// The world engine: checked film -> everything that exists at time t.
// It never knows which look will draw it. Looks may pass a `motion` temperament.
import { add, sub, mul, mad, norm, mix, mix3, clamp, smooth, noise, camera, unproject, rotate } from '../core.js';
import { makeLand, makeWind, looseLeaves, SUN } from './land.js';
import { growOak } from './oak.js';
import { buildOctopus, buildHat, plantFeet } from './octopus.js';

const RATE = 120, PRE = 1;

export function buildWorld(film, motion = {}) {
  const feel = { stiffness: 170, damping: 12, exaggerate: 1, ...motion };
  const land = makeLand(film), wind = makeWind(film), things = film.place.things;
  const nameOf = (kind) => Object.keys(things).find((k) => things[k].kind === kind);
  const treeName = nameOf('tree'), octoName = nameOf('octopus'), hatName = nameOf('bowler');
  const spot = [2.6, 0, -1.5]; spot[1] = land.height(spot[0], spot[2]);
  const oak = treeName ? growOak(film, things[treeName], spot) : null;
  const S = { small: 0.92, big: 1.35 }[things[octoName]?.size] ?? 1;
  const HOME = [0.7, 1.4], aspect = film.size[0] / film.size[1];
  const ground = (x, z) => [x, land.height(x, z), z];

  const shots = film.shots.map((shot) => {
    const when = (who, what) => shot.events.find((e) => e.who === who && e.do === what)?.t;
    const s = {
      ...shot,
      wake: when(octoName, 'startle') ?? when(octoName, 'wake'), watch: when(octoName, 'watch'),
      chase: when(octoName, 'chase'), leap: when(octoName, 'leap') ?? when(octoName, 'catch'), wear: when(octoName, 'wear'),
      lift: when(hatName, 'lift'), adrift: when(hatName, 'tumble') === 0 && when(hatName, 'lift') === undefined,
      doze: when(octoName, 'doze') !== undefined, title: shot.events.find((e) => e.who === 'title'),
    };
    s.sim = null;
    return s;
  });

  // ---------------------------------------------------------------- blocking
  const RUN = { from: 2.2, to: -10.6, land: -13, z: 0.5, air: 0.95 };
  function block(s, tau) {
    const p = {
      root: ground(...HOME), body: 0.2, yaw: s.camera.frame === 'close' ? 0.2 : 0.32, leanF: 0, leanX: 0, lid: 0, smile: 0.35, startle: 0,
      mouth: { w: 0.17, open: 0, smile: 1 }, sit: 1, run: 0, air: 0, gait: 0, stride: 1.45, vel: [0, 0, 0], look: 'camera', lookAmt: 1,
    };
    if (s.chase !== undefined) {
      const leapAt = s.leap ?? 1e9, runFor = Math.min(leapAt, s.dur);
      const q = tau / runFor, x = mix(RUN.from, RUN.to, q * 0.92 + q * Math.abs(q) * 0.08);
      const j = (tau - leapAt) / RUN.air, landed = tau - leapAt - RUN.air;
      p.yaw = -0.92; p.sit = 0; p.look = 'hat'; p.smile = 0.1;
      if (j < 0) {
        const crouch = smooth(-0.3, -0.05, j) * (1 - smooth(-0.05, 0, j));
        p.root = ground(x, RUN.z); p.run = 1; p.gait = RUN.from - x; p.leanF = 0.34 - crouch * 0.25; p.vel = [-3.1, 0, 0];
        p.body = 0.34 + 0.045 * Math.sin((p.gait / p.stride) * Math.PI * 4) - crouch * 0.2;
        p.mouth = { w: 0.12, open: 0.5 + 0.2 * Math.sin(tau * 9), smile: 0.7 };
      } else if (j < 1) {
        const a = ground(RUN.to, RUN.z), b = ground(RUN.land, RUN.z);
        p.root = [mix(a[0], b[0], j), mix(a[1], b[1], j) + 5.2 * j * (1 - j), RUN.z];
        p.air = smooth(0, 0.16, j) * (1 - smooth(0.88, 1, j)); p.run = 1 - p.air; p.gait = RUN.from - RUN.to; p.body = 0.3;
        p.vel = [-2.6, 5.4 * (1 - 2 * j), 0]; p.leanF = mix(0.1, -0.12, j); p.startle = 0.5; p.mouth = { w: 0.13, open: 1, smile: 0.9 };
      } else {
        const rest = smooth(0.15, 1.1, landed), worn = s.wear !== undefined ? smooth(s.wear + 0.55, s.wear + 1.1, tau) : 0;
        p.root = ground(RUN.land, RUN.z); p.sit = rest; p.run = 1 - rest; p.gait = RUN.from - RUN.to;
        p.body = mix(0.3, 0.22, rest); p.leanF = 0; p.yaw = mix(-0.7, 0.22, smooth(0.5, 1.3, landed));
        p.yaw = mix(p.yaw, 0.3, worn); p.lid = worn * -0.06; p.smile = mix(0.3, 1.7, worn); p.look = worn > 0.4 ? 'camera' : 'hat';
        p.mouth = { w: mix(0.16, 0.24, worn), open: mix(0.8, 0.3, rest), smile: mix(1.1, 1.5, worn) };
      }
      return p;
    }
    if (s.doze) {
      const woke = s.wake === undefined ? 0 : smooth(s.wake, s.wake + 0.09, tau);
      const breath = Math.sin(tau * 2.3);
      p.lid = mix(0.98, 0, woke); p.body = 0.19 + 0.014 * breath * (1 - woke); p.leanX = 0.1 * (1 - woke); p.leanF = 0.1 * (1 - woke);
      p.mouth = { w: 0.12, open: 0.05 + 0.04 * breath, smile: 0.7 };
      if (s.wake !== undefined && tau > s.wake) {
        const q = tau - s.wake, calm = smooth(0.5, 1.1, q);
        p.startle = 1 - calm * 0.65; p.body = 0.2 + 0.16 * smooth(0, 0.1, q) - 0.05 * calm;
        p.mouth = { w: mix(0.07, 0.09, calm), open: mix(1, 0.6, calm), smile: 0 }; p.smile = 0;
      }
      if (s.watch !== undefined) {
        const w = smooth(s.watch, s.watch + 0.4, tau), away = smooth(s.watch + 1.1, s.dur, tau);
        p.look = tau > s.wake + 0.22 ? 'hat' : 'camera';
        p.yaw = mix(p.yaw, -0.62, w); p.leanF += 0.16 * w + 0.12 * away; p.body += 0.04 * w;
        p.mouth.open = mix(p.mouth.open, 0.32, away);
      }
    }
    return p;
  }

  // The head hangs on the body by a spring, so weight and follow-through come for free
  for (const s of shots) {
    const n = Math.ceil((s.dur + PRE) * RATE) + 2, h = [];
    const target = (tau) => { const b = block(s, tau); return [b.root[0], b.root[1] + b.body * S, b.root[2]]; };
    let q = target(-PRE), prev = target(-PRE - 1 / RATE), v = mul(sub(q, prev), RATE), hat = [0, 0, 0], hv = [0, 0, 0];
    for (let i = 0; i < n; i++) {
      const goal = target(i / RATE - PRE), gv = mul(sub(goal, prev), RATE); prev = goal;
      for (let k = 0; k < 3; k++) {
        v[k] += (feel.stiffness * (goal[k] - q[k]) + feel.damping * (gv[k] * 0.86 - v[k])) / RATE;
        q[k] += v[k] / RATE;
        hv[k] += (420 * (q[k] - goal[k] - hat[k]) - 16 * hv[k]) / RATE; hat[k] += hv[k] / RATE;
      }
      h.push([...sub(q, goal), ...hat]);
    }
    s.sim = h;
  }

  // ------------------------------------------------------------- performance
  function perform(s, tau, t) {
    const b = block(s, tau), lag = s.sim[clamp(Math.round((tau + PRE) * RATE), 0, s.sim.length - 1)].map((x) => x * feel.exaggerate);
    const gust = wind.strength(t), F = [Math.sin(b.yaw), 0, Math.cos(b.yaw)], X = [F[2], 0, -F[0]];
    const neck = [b.root[0] + lag[0] * 0.35, b.root[1] + b.body * S + clamp(lag[1], -0.12, 0.2) * 0.5, b.root[2]];
    let up = [clamp(lag[0] * 1.5, -0.5, 0.5), 1, clamp(lag[2] * 1.5, -0.5, 0.5)];
    up = add(up, add(mul(F, b.leanF), mul(X, b.leanX)));
    up = norm(add(up, mul(wind.dir, 0.07 * gust * (0.7 + 0.5 * noise(t * 2.2, 5)))));
    const squash = clamp(1 + lag[1] * 1.5 + 0.012 * Math.sin(t * 2.3), 0.8, 1.3);
    const onHead = (extraTilt = 0) => {
      const X2 = norm([up[1], -up[0], 0]), top = add(neck, add(mul(up, 0.955 * S * squash), mul(F, -0.13 * S)));
      return { p: top, up: norm(add(up, add(mul(X2, 0.1 + extraTilt), mul(wind.dir, 0.12 * gust)))), turn: 0.3 };
    };

    // The hat: worn, in the air, or in a tentacle
    let hat = onHead(), hatMode = 'worn', reach = null;
    if (s.lift !== undefined) {
      const q = tau - s.lift, wobble = smooth(-0.65, 0, q);
      if (q < 0) { hat = onHead(-0.1 - 0.3 * wobble * (0.6 + 0.5 * Math.sin(q * 26))); hat.p = mad(hat.p, up, 0.05 * wobble * S); }
      else {
        const b0 = block(s, s.lift), p0 = [b0.root[0], b0.root[1] + (b0.body + 0.955) * S, b0.root[2]];
        hatMode = 'air';
        hat = { p: add(p0, [-0.55 * q - 0.75 * q * q + 0.12 * Math.sin(q * 5), 1.25 * q - 0.3 * q * q + 0.1 * Math.sin(q * 6), -0.3 * q]), up: rotate([0.12, 1, 0.1], norm([0.35, 0.15, 1]), 0.35 + 3.9 * q + 0.5 * Math.sin(q * 4)), turn: q * 2 };
      }
    } else if (s.adrift) {
      const leapAt = s.leap ?? 1e9, mid = leapAt + RUN.air * 0.46, bAt = block(s, mid);
      const C = add(bAt.root, [-0.42 * S, 2.12 * S, 0.3 * S]);
      const free = (q) => { const x = block(s, Math.min(q, leapAt - 0.01)).root[0] - 1.75 - 0.35 * Math.sin(q * 1.9); return [x, land.height(x, RUN.z) + 1.95 + 0.42 * Math.sin(q * 2.7 + 0.6), RUN.z - 0.15 + 0.35 * Math.sin(q * 1.6)]; };
      const spin = (q) => rotate([0.1, 1, 0.15], norm([0.25, 0.2, 1]), 4.1 * Math.min(q, mid) + 0.6 * Math.sin(q * 3));
      const hold = smooth(leapAt - 0.65, mid, tau);
      hatMode = 'air';
      hat = { p: mix3(free(tau), C, hold), up: spin(tau), turn: tau * 1.6 };
      const k = 2;
      if (tau > leapAt - 0.05) {
        const grab = smooth(leapAt - 0.05, mid - 0.04, tau);
        reach = { k, amount: grab, p: hat.p };
        if (tau >= mid) {
          hatMode = 'held';
          const lift = [-0.3 * S, 1.9 * S, 0.36 * S], settle = smooth(mid, mid + 0.9, tau);
          const wave = 0.07 * Math.sin((tau - mid) * 7) * Math.exp(-(tau - mid) * 1.2);
          const caught = add(b.root, [mix(-0.42, lift[0] / S, settle) * S, mix(2.12, lift[1] / S, settle) * S + lag[1] * 0.6 + wave, mix(0.3, lift[2] / S, settle) * S]);
          const upright = smooth(mid, mid + 0.5, tau);
          hat = { p: caught, up: norm(mix3(spin(mid), [0.18 + wave, 1, 0.1], upright)), turn: mid * 1.6 };
          if (s.wear !== undefined) {
            const w = smooth(s.wear, s.wear + 0.55, tau), h = onHead();
            const arc = [0, 0.22 * Math.sin(w * Math.PI) * S, 0];
            hat = { p: add(mix3(hat.p, h.p, w), arc), up: norm(mix3(hat.up, h.up, w)), turn: mix(hat.turn, h.turn, w) };
            const go = smooth(s.wear + 0.6, s.wear + 1.15, tau);
            if (w >= 1) hatMode = 'worn';
            reach = { k, amount: 1 - go, p: hat.p };
          }
          const R = norm([1, 0, 0.45]);
          reach.p = add(hat.p, mul(R, 0.3 * S * (hatMode === 'worn' ? 1 : 0.55)));
        }
      }
    }
    const cam = shoot(s, tau, t);
    const gaze = b.look === 'hat' ? hat.p : add(cam.eye, [0, 0.4, 0]);
    const feet = plantFeet({ root: b.root, neck, yaw: b.yaw, t, sit: b.sit, run: b.run, air: b.air, gait: b.gait, stride: b.stride, vel: b.vel, ground: land.height, scale: S, reach });
    const blink = b.lid < 0.4 ? Math.max(0, 1 - Math.abs(((t * 0.37 + 0.2) % 1) - 0.5) * 34) * (b.startle > 0.4 ? 0 : 1) : 0;
    const pip = buildOctopus({ ...b, neck, up, squash, gaze, feet, lid: Math.max(b.lid, blink) - b.startle * 0.25, ground: land.height }, S);
    pip.root = b.root;
    return { cam, pip, hat: { ...buildHat({ ...hat, scale: S * 1.06 }), mode: hatMode } };
  }

  // ----------------------------------------------------------------- cameras
  function shoot(s, tau, t) {
    const q = tau / s.dur, ease = q * q * (3 - 2 * q) * 0.7 + q * 0.3, frame = s.camera.frame;
    if (frame === 'wide') {
      const go = s.camera.drift ? ease : 0;
      return camera(mix3([6.6, 4.9, 19.4], [5.0, 4.5, 15.6], go), mix3([0.3, 6.5, -2], [0.1, 5.7, -1.6], go), 40, aspect);
    }
    if (frame === 'close') {
      const g = ground(...HOME), follow = s.lift !== undefined ? smooth(s.lift + 0.1, s.lift + 1.1, tau) * (1 - 0.5 * smooth(s.lift + 1.7, s.dur, tau)) : 0;
      const hand = [noise(t * 0.5, 1) * 0.03, noise(t * 0.45, 2) * 0.02, 0];
      const eye = add(g, add([1.35, 1.02, mix(5.0, 4.55, ease)], hand));
      return camera(eye, add(g, add([-0.42 - 0.42 * follow, 0.86 + 0.24 * follow, 0], hand)), 32, aspect);
    }
    const smoothX = (() => { let a = 0, w = 0; for (let k = -12; k <= 12; k++) { const u = tau + k * 0.05, g = Math.exp(-k * k / 60); a += g * block(s, clamp(u, -0.5, s.dur)).root[0]; w += g; } return a / w; })();
    const done = s.leap !== undefined ? smooth(s.leap, s.leap + 2.2, tau) : 0;
    const base = land.height(smoothX, RUN.z);
    const eye = [smoothX + mix(3.0, 2.5, done), base + mix(1.05, 1.25, done), RUN.z + mix(6.9, 5.3, done) - 0.35 * smooth(s.dur - 2, s.dur, tau)];
    const target = [smoothX + mix(-1.15, -0.5, done), base + mix(1.25, 1.12, done), RUN.z];
    return camera(eye, target, 36, aspect);
  }

  // ------------------------------------------------------------------- title
  function title(s, tau) {
    if (!s.title) return null;
    const cam = shoot(s, 0, 0), q = tau - s.title.t;
    if (q < -0.1) return null;
    const blow = (s.events.find((e) => e.who === 'wind' && e.t > s.title.t)?.t ?? 1e9);
    const text = s.title.text, letters = [...text].map((ch, i) => {
      const inn = smooth(i * 0.1, i * 0.1 + 0.55, q), out = Math.max(0, tau - blow - 0.25 - i * 0.05);
      return {
        ch, index: i, alpha: inn * (1 - smooth(0.55, 1.1, out)),
        // offsets in letter heights: drifts in, sways, and leaves when the gust takes it
        dx: (1 - inn) * 0.9 - 2.6 * out * out, dy: (1 - inn) * -0.35 + 0.05 * Math.sin(tau * 1.6 + i * 0.8) + 0.9 * out * out * (0.5 + 0.5 * Math.sin(i * 2)),
        rot: (1 - inn) * -0.35 + 0.025 * Math.sin(tau * 1.3 + i) + out * (0.8 + 0.4 * Math.sin(i * 3)),
      };
    });
    const depth = 42, height = 0.2, middle = [-0.5, 0.52];
    return { text, letters, cam, depth, height, middle, // height and middle are in screen halves
      place: (x, y) => unproject(cam, middle[0] + (x * height) / cam.aspect, middle[1] + y * height, depth) };
  }

  const shotAt = (t) => shots.findLast((s) => t >= s.start - 1e-6) ?? shots[0];
  // A few cameras along each shot, so looks can put detail where it will be seen
  const cams = shots.map((s) => Array.from({ length: 24 }, (_, i) => shoot(s, (i / 23) * s.dur, 0)));

  // What the sound step needs to know, in seconds
  const timeline = () => ({
    dur: film.dur, rate: 60, wind: Array.from({ length: Math.ceil(film.dur * 60) + 1 }, (_, i) => wind.strength(i / 60)),
    shots: shots.map((s) => {
      const events = Object.fromEntries(['lift', 'watch', 'chase', 'leap', 'wear'].filter((k) => s[k] !== undefined).map((k) => [k, s[k]]));
      if (s.wake !== undefined) events.startle = s.wake;
      if (s.title) events.title = s.title.t;
      const steps = [];
      if (s.chase !== undefined) for (let i = 1, last = 0; i < (s.leap ?? s.dur) * 240; i++) { const b = block(s, i / 240), n = Math.floor((b.gait / b.stride) * 4); if (n > last) { last = n; steps.push(i / 240); } }
      return { start: s.start, dur: s.dur, events, steps, letters: [...(s.title?.text ?? '')] };
    }),
  });

  return {
    film, land, wind, oak, sun: SUN, cams, shots, shotAt, timeline,
    at(t) {
      const s = shotAt(clamp(t, 0, film.dur - 1e-4)), tau = clamp(t - s.start, 0, s.dur), act = perform(s, tau, t);
      const path = act.pip.root;
      return {
        t, tau, shot: s, index: shots.indexOf(s), ...act, title: title(s, tau),
        oak: oak.pose(t, wind), loose: looseLeaves(film, wind, s.camera.frame === 'side' ? [act.cam.target[0] + 5, act.cam.target[1] + 1.6, -1] : oak.crown, t),
        // grass lies down where the octopus is
        trample: (x, z) => 1 - 0.72 * Math.exp(-((x - path[0]) ** 2 + (z - path[2]) ** 2) / 0.62) * (act.pip.middle[1] - land.height(x, z) < 1.6 ? 1 : 0.2),
      };
    },
  };
}
