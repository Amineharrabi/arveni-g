// The .arv reader: text -> syntax tree -> checked film.
// Its author is a model, so every error says what was expected and how to fix it.

export class ScriptError extends Error {}

const TOKEN = /[ \t\r]+|#[^\n]*|(\n)|"([^"\n]*)"|(\d+)([x-])(\d+)|(-?\d+(?:\.\d+)?)(s\b)?|([A-Za-z_][\w-]*)|([{}():,])/y;

function tokenize(src) {
  const out = [];
  let line = 1;
  TOKEN.lastIndex = 0;
  while (TOKEN.lastIndex < src.length) {
    const at = TOKEN.lastIndex;
    const m = TOKEN.exec(src);
    if (!m) throw new ScriptError(`line ${line}: I don't understand "${src.slice(at, at + 12).split('\n')[0]}" here.`);
    if (m[1]) { out.push({ k: 'nl', line }); line++; }
    else if (m[2] !== undefined) out.push({ k: 'str', v: m[2], line });
    else if (m[3]) out.push({ k: m[4] === 'x' ? 'size' : 'range', v: [+m[3], +m[5]], line });
    else if (m[6]) out.push({ k: 'num', v: +m[6], sec: !!m[7], line });
    else if (m[8]) out.push({ k: 'word', v: m[8], line });
    else if (m[9]) out.push({ k: m[9], line });
  }
  out.push({ k: 'eof', line });
  return out;
}

function show(t) {
  return t.k === 'nl' ? 'the end of the line' : t.k === 'eof' ? 'the end of the file'
    : t.k === 'str' ? `"${t.v}"` : t.k === 'num' ? `${t.v}${t.sec ? 's' : ''}` : t.v ?? t.k;
}

function parse(src) {
  const toks = tokenize(src);
  let i = 0;
  const peek = () => toks[i];
  const fail = (t, msg) => { throw new ScriptError(`line ${t.line}: ${msg}`); };
  const take = (k, hint) => (peek().k === k ? toks[i++] : fail(peek(), `expected ${hint ?? `"${k}"`} but found ${show(peek())}.`));
  const skip = () => { while (peek().k === 'nl') i++; };

  function item() {
    const t = toks[i++];
    if (t.k === 'word' && peek().k === '(') {
      i++;
      const args = { _: [] };
      while (peek().k !== ')') {
        if (peek().k === 'word' && toks[i + 1].k === ':') {
          const key = toks[i].v; i += 2;
          args[key] = toks[i++].v;
        } else args._.push(toks[i++].v);
        if (peek().k === ',') i++;
        else if (peek().k !== ')') fail(peek(), `expected "," or ")" inside ${t.v}(...) but found ${show(peek())}.`);
      }
      i++;
      return { call: t.v, args, line: t.line };
    }
    if (['word', 'str', 'num', 'size', 'range'].includes(t.k)) return { [t.k]: t.v, sec: t.sec, line: t.line };
    return fail(t, `expected a value but found ${show(t)}.`);
  }

  function statement(at) {
    const name = take('word', 'a name');
    take(':', `":" after "${name.v}"`);
    const clauses = [[]];
    while (!['nl', '}', 'eof'].includes(peek().k)) {
      if (peek().k === ',') { i++; clauses.push([]); } else clauses.at(-1).push(item());
    }
    if (!clauses[0].length) fail(name, `"${name.v}:" needs something after it.`);
    return { name: name.v, clauses, at, line: name.line };
  }

  function body() {
    skip(); take('{'); skip();
    const list = [];
    while (peek().k !== '}') {
      if (peek().k === 'eof') fail(peek(), 'a "{" was never closed with "}".');
      let at = 0;
      if (peek().k === 'word' && peek().v === 'at') {
        i++;
        const t = take('num', 'a time such as 1.5s after "at"');
        if (!t.sec) fail(t, `write the time with a unit: "at ${t.v}s".`);
        at = t.v;
      }
      list.push(statement(at));
      skip();
    }
    i++;
    return list;
  }

  const tree = { film: null, place: null, shots: [] };
  for (skip(); peek().k !== 'eof'; skip()) {
    const head = take('word', '"film", "place" or "shot"');
    if (head.v === 'film') tree.film = { title: take('str', 'the film title in quotes').v, body: body(), line: head.line };
    else if (head.v === 'place') tree.place = { name: take('word', 'a name for the place').v, body: body(), line: head.line };
    else if (head.v === 'shot') {
      const name = take('word', 'a name for the shot').v;
      const f = take('word', '"for" and a duration');
      if (f.v !== 'for') fail(f, `write the duration as: shot ${name} for 4s`);
      const dur = take('num', 'a duration such as 4s');
      if (!dur.sec) fail(dur, `write the duration with a unit: "${dur.v}s".`);
      tree.shots.push({ name, dur: dur.v, body: body(), line: head.line });
    } else fail(head, `"${head.v}" can't start a block. Use film, place or shot.`);
  }
  return tree;
}

// ---------------------------------------------------------------- vocabulary

// What each kind of thing can do. The phrase on the left is what the script
// says; the value is the action the world engine performs.
const VERBS = {
  octopus: { dozes: 'doze', wakes: 'wake', startled: 'startle', watches: 'watch', chases: 'chase', leaps: 'leap', catches: 'catch', wears: 'wear' },
  bowler: { lifts: 'lift', tumbles: 'tumble' },
  wind: { gust: 'gust', breeze: 'breeze' },
  tree: {},
};
const KINDS = { tree: ['kind', 'age'], octopus: ['size', 'skin'], bowler: ['felt', 'band'] };
export const COLORS = {
  coral: '#ee6a4d', plum: '#8a4a86', teal: '#2e8f8a', mustard: '#dca12f',
  ink: '#2c3660', moss: '#5b6b35', wine: '#7d2740', cream: '#f0dcb4', red: '#c8372d',
};

function distance(a, b) {
  const d = Array.from({ length: a.length + 1 }, (_, i) => [i]);
  for (let j = 0; j <= b.length; j++) d[0][j] = j;
  for (let i = 1; i <= a.length; i++) for (let j = 1; j <= b.length; j++)
    d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] !== b[j - 1]));
  return d[a.length][b.length];
}
function suggest(word, options) {
  const best = options.map((o) => [distance(word, o), o]).sort((a, b) => a[0] - b[0])[0];
  return best && best[0] <= Math.max(2, word.length / 3) ? ` Did you mean "${best[1]}"?` : '';
}

export function readFilm(src) {
  const tree = parse(src);
  const problems = [];
  const say = (line, msg) => problems.push(`line ${line}: ${msg}`);
  if (!tree.film) throw new ScriptError('The script needs a film block, for example: film "My Film" { fps: 24 }');
  if (!tree.place) throw new ScriptError('The script needs a place block that says what exists.');
  if (!tree.shots.length) throw new ScriptError('The script has no shots. Add one: shot opening for 4s { camera: wide on oak }');

  const film = { title: tree.film.title, size: [1920, 1080], fps: 24, seed: 1 };
  for (const s of tree.film.body) {
    const v = s.clauses[0][0];
    if (s.name === 'size') film.size = v.size;
    else if (s.name === 'fps') film.fps = v.num;
    else if (s.name === 'seed') film.seed = v.num;
    else say(s.line, `film has no setting "${s.name}".${suggest(s.name, ['size', 'fps', 'seed'])} It takes size, fps and seed.`);
  }

  const place = { clouds: 'few', headlands: 0, flowers: 'none', breeze: 0.2, things: {} };
  for (const s of tree.place.body) {
    const first = s.clauses[0][0];
    if (s.name === 'sky') place.clouds = first.args?.clouds ?? 'few';
    else if (s.name === 'far') place.headlands = s.clauses.flat().find((c) => c.call === 'headlands')?.args._[0] ?? 0;
    else if (s.name === 'land') place.flowers = first.args?.flowers ?? 'none';
    else if (s.name === 'wind') place.breeze = first.args?._[0] ?? 0.2;
    else if (first.call) {
      if (!KINDS[first.call]) { say(s.line, `I can't build a "${first.call}" yet.${suggest(first.call, Object.keys(KINDS))} I know: ${Object.keys(KINDS).join(', ')}.`); continue; }
      for (const key of Object.keys(first.args)) {
        if (key !== '_' && !KINDS[first.call].includes(key)) say(s.line, `${first.call} has no "${key}".${suggest(key, KINDS[first.call])} It takes ${KINDS[first.call].join(' and ')}.`);
        if (['skin', 'felt', 'band'].includes(key) && !COLORS[first.args[key]]) say(s.line, `"${first.args[key]}" isn't a color I know.${suggest(first.args[key], Object.keys(COLORS))} Try ${Object.keys(COLORS).join(', ')}.`);
      }
      place.things[s.name] = { ...first.args, species: first.args.kind, kind: first.call };
    } else say(s.line, `"${s.name}" should be built from something, like ${s.name}: tree(age: 60).`);
  }

  const names = Object.keys(place.things);
  const known = [...names, 'camera', 'wind', 'title'];
  let start = 0;
  film.shots = tree.shots.map((shot) => {
    const out = { name: shot.name, dur: shot.dur, start, camera: { frame: 'wide', on: names[0] }, events: [] };
    start += shot.dur;
    for (const s of shot.body) {
      const words = s.clauses.flat();
      if (s.at >= shot.dur) say(s.line, `this happens at ${s.at}s, but shot "${shot.name}" ends at ${shot.dur}s. Move it earlier or make the shot longer.`);
      if (s.name === 'camera') {
        const frame = words[0].word;
        if (!['wide', 'close', 'side'].includes(frame)) say(s.line, `the camera can't be "${frame}".${suggest(frame ?? '', ['wide', 'close', 'side'])} Use wide, close or side.`);
        const on = words[words.findIndex((w) => w.word === 'on') + 1]?.word;
        if (!names.includes(on)) say(s.line, `the camera is pointed at "${on}", which doesn't exist here.${suggest(on ?? '', names)} This place has: ${names.join(', ')}.`);
        const toward = words[words.findIndex((w) => w.word === 'toward') + 1]?.word;
        out.camera = { frame, on, drift: words.some((w) => w.word === 'drifts') ? toward : null };
      } else if (s.name === 'title') {
        out.events.push({ t: s.at, who: 'title', do: 'arrive', text: words[0].str });
      } else if (s.name === 'wind') {
        const g = words[0];
        if (!VERBS.wind[g.call]) say(s.line, `wind can't "${g.call ?? g.word}".${suggest(g.call ?? g.word ?? '', Object.keys(VERBS.wind))} Use gust(0 to 1) or breeze(0 to 1).`);
        out.events.push({ t: s.at, who: 'wind', do: g.call, power: g.args?._[0] ?? 0.6, dur: words.find((w) => w.sec)?.num ?? shot.dur - s.at });
      } else if (names.includes(s.name)) {
        const kind = place.things[s.name].kind;
        for (const clause of s.clauses) {
          const verb = clause[0].word;
          if (!VERBS[kind][verb]) { const can = Object.keys(VERBS[kind]); say(s.line, `${s.name} is a ${kind} and can't "${verb}".${can.length ? `${suggest(verb ?? '', can)} It can: ${can.join(', ')}.` : ' It only reacts to wind for now, so use wind: gust(0.7).'}`); continue; }
          const target = clause[1]?.word;
          if (['watch', 'chase', 'catch', 'wear'].includes(VERBS[kind][verb]) && !names.includes(target)) say(s.line, `${s.name} ${verb} what? "${target}" isn't in this place.${suggest(target ?? '', names)}`);
          out.events.push({ t: s.at, who: s.name, kind, do: VERBS[kind][verb], target });
        }
      } else say(s.line, `nothing here is called "${s.name}".${suggest(s.name, known)} This place has: ${known.join(', ')}.`);
    }
    return out;
  });
  film.dur = start;
  film.place = place;
  if (problems.length) throw new ScriptError(`${problems.length} thing${problems.length > 1 ? 's' : ''} to fix:\n${problems.join('\n')}`);
  return film;
}
