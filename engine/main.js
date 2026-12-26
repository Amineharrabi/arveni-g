// Runs one job from arveni.py: read the script, build the world, hand it to a look.
import { readFilm, ScriptError, COLORS } from './lang.js';
import { buildWorld } from './world/index.js';
import { openGPU } from './gpu.js';

const post = (path, body = '') => fetch(path, { method: 'POST', body });
const log = (m) => post('/log', String(m));

async function run() {
  const job = await (await fetch('/job.json')).json();
  const film = readFilm(await (await fetch('/' + job.film)).text());
  if (job.mode === 'check') return log(`${job.film} reads fine: "${film.title}", ${film.shots.length} shots, ${film.dur}s at ${film.fps}fps.`);

  const even = (n) => Math.round((n * job.scale) / 2) * 2, W = even(film.size[0]), H = even(film.size[1]);
  const look = await import(`./looks/${job.look}.js`).catch((e) => { throw new Error(`Couldn't load the look "${job.look}": ${e.message}`); });
  let start = performance.now();
  const world = buildWorld(film, look.motion);
  await log(`world built in ${Math.round(performance.now() - start)}ms: ${world.oak.pos.length} branches, ${world.oak.leaves.length} leaves`);
  if (job.mode === 'score') return post('/score', JSON.stringify(world.timeline()));
  const gpu = await openGPU(W, H);
  const painter = await look.create({ gpu, world, film, colors: COLORS });
  // A look may hold a pose for several frames, as hand-made animation does
  const hold = look.motion?.hold ?? 1;
  const time = (f) => (Math.floor(f / hold) * hold) / film.fps;
  const check = async () => { await gpu.device.queue.onSubmittedWorkDone(); if (gpu.errors.length) throw new Error('GPU: ' + gpu.errors.join('\n')); };

  if (job.mode === 'still') {
    for (const t of job.at) {
      const f = Math.round(t * film.fps);
      start = performance.now();
      painter.render(world.at(time(f)), Math.floor(f / hold));
      const pixels = await gpu.read(painter.output);
      await check();
      await post(`/frame?w=${W}&h=${H}&label=${t.toFixed(2)}`, pixels);
      await log(`${t.toFixed(2)}s drawn in ${Math.round(performance.now() - start)}ms`);
    }
    return;
  }
  const total = Math.round(film.dur * film.fps);
  let last = -1, pixels = null;
  const [part, parts] = job.part ?? [0, 1]; // several workers can share one film
  const first = Math.floor((total * part) / parts), end = Math.floor((total * (part + 1)) / parts);
  for (let f = first; f < end; f++) {
    const pose = Math.floor(f / hold);
    if (pose !== last) { painter.render(world.at(time(f)), pose); pixels = await gpu.read(painter.output); last = pose; }
    if (f % 48 === 0) await check();
    await post(`/frame?w=${W}&h=${H}&fps=${film.fps}&total=${end - first}`, pixels);
  }
  await check();
}

run().then(() => post('/done'), (e) => post('/fail', e instanceof ScriptError ? e.message : `${e.stack ?? e}`));
