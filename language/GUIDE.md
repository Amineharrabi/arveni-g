# Writing films in arveni

You write what exists and what happens. The engine, G, grows the world, builds what you invent, acts the scene, frames the shots, draws every frame and composes the sound. The same script can be painted, drawn flat or cut from paper, so never describe style. Describe the story.

This guide is about writing well. Run `g words` for every word there is, with options and limits. Any other word is an error.

## Three whole films

They have neither ground nor hour nor frames in common, and yours should have nothing in common with them either.

An empty place, where only two characters count:

```
film "The Loan" { seed: 7 }

make hermit {
  size:  0.9
  body:  spiral(size: 0.9, turns: 2, color: plum)
  eyes:  stalks(kind: slit, long: 0.24, color: mint) on front of body
  mouth: mouth(kind: small) on front of body
}
make keeper {
  body:  spun(outline: "0 1.1, 0.22 1.02, 0.3 0.8, 0.22 0.5, 0.36 0.16, 0.3 0", color: ink)
  arms:  arms(count: 6, long: 0.7, thick: 0.1) under body
  eyes:  eyes(kind: heavy) on front of body
  mouth: mouth on front of body
}

place nowhere {
  land:   nothing(color: mustard)
  wind:   calm
  keeper: keeper on crest
  hat:    bowler(felt: wine) on keeper
  hermit: hermit far left of keeper
}

shot ask for 5s {
  camera: over keeper on hermit
  hermit: glides to keeper
  at 0.5s keeper: watches hermit
  at 3s   hermit: watches hat
}

shot lend for 5s {
  camera: close on hermit and keeper
  at 0.5s keeper: gives hat to hermit
  at 3.5s hermit: smiles, watches viewer
}
```

A huge place with somebody tiny in it, and then the sun behind them:

```
film "Too Hot" { seed: 21 }

make strider {
  moves: hops
  size:  1.2
  body:  blob(long: 0.5, tall: 0.4, wide: 0.36, color: wine)
  neck:  limb(long: 0.6, thick: 0.1, curl: 0.4) on front of body
  eyes:  eyes(kind: almond, apart: 1.2) on front of neck
  legs:  limb(long: 0.9, thick: 0.06, count: 4) under body
  tail:  limb(long: 0.5, thick: 0.08, curl: 1.4, color: mustard) on back of body
}

place desert {
  sky:     dusk(sun: behind, clouds: none)
  land:    dunes
  wind:    breeze(0.4)
  strider: strider on crest
}

shot alone for 5s {
  camera: tiny on strider
  at 1s title: "Too Hot" in sky, arrives word by word
}

shot sun for 4s {
  camera:  long on strider
  strider: watches sky
  at 2s    strider: dozes
}
```

Fog and snow, so that one lamp is the whole world:

```
film "First Light" { seed: 3 }

make lantern {
  foot: disc(size: 0.7, thick: 0.08, of: stone)
  post: bar(long: 2.2, thick: 0.09, of: wood) on top of foot
  arm:  bar(long: 0.6, thick: 0.06, facing: front) on front of top of post
  lamp: ball(size: 0.34, of: light) under front of arm
}
make cub {
  body:  blob(long: 0.6, tall: 0.62, wide: 0.6, color: rose)
  legs:  limb(long: 0.2, thick: 0.12, count: 4) under body
  eyes:  eyes(kind: bead) on front of body
  mouth: mouth on front of body
}

place plain {
  sky:     day(clouds: none)
  land:    flat(of: snow)
  air:     fog(0.6)
  lantern: lantern on crest
  cub:     cub left of lantern
}

shot arrive for 5s {
  camera: wide on lantern
  cub:    glides to lantern
}

shot wonder for 4s {
  camera: low on cub, holds still
  cub:    watches lantern
  at 1.5s lantern: lights lamp
  at 2.2s cub: startled
}
```

## Work in this order

1. **Say the story in one sentence**, with a want and a change: *Pip loses their hat, chases it, and gets it back.* If nothing changes, it is a picture, not a film.
2. **Cast it.** One to three characters, at most two hats or other light things. Every character needs a reason to be there. Things that differ in size, shape and color read best.
3. **Choose the ground, then the hour, then the frames.** They decide more about the picture than anything else you write. The usual hill at dusk with a tree on it is what everybody writes. See below for what else there is.
4. **Break it into 3 to 6 shots.** Each shot shows one new thing.
5. **Check, look, fix.** `g check film.arv` lists every mistake with its line and usually shows how to write it. If that takes two lines, it says "`one` and below it `the other`". `g still film.arv --look clay --at 2,6.5,11` draws moments. Look at them. Then `g render film.arv --look gouache`.

## Shots

- Start wide so we know where we are. Move closer as it gets personal. End wide, or on a face.
- `wide` shows the place with everybody in it, small. `medium` shows a character and what is around them. `close` is for feelings. `side` is for anything that runs, chases or glides.
- `tiny` puts one small figure into a big, empty picture: alone, lost, or on a very long way. `low` looks up from the ground and makes anybody important. `long` puts somebody in front of a huge sun or moon and needs a low one. `over dot on pip` looks past the back of one to the face of the other, and is the best frame for two who want something from each other.
- **No two shots in a row with the horizon at the same height.** After `wide` comes `low` or `close`, not `medium`.
- `holds still` stops every movement of the camera. A still picture after a moving one is like holding your breath. `tiny` and `long` always hold still.
- Every camera can hold two: `close on pip and dot`. Name both whenever the shot is about what is between them: a look, a gift, a goodbye. It keeps both of them whole, hats included, and steps back if they stand apart. If one of them walks far away, use `wide`.
- Point the camera at whoever the shot is about. `drifts toward` moves it slowly to what matters next. Use it once or twice in a film.
- A title belongs in a wide shot with calm air. Keep it to one to three short words. Any length is allowed and always fits the picture, but from about 24 letters on it can only do so by getting small, and then it is no longer a title but a line of text. It stays until the shot ends, or until a gust of 0.4 or more carries its letters away, which can be a lovely way to start trouble.
- The sun or moon stands on the left of the picture, except from the `side`. With `sky: dusk(sun: behind)` or `night(moon: behind)` it stands behind everybody: dark figures with a bright edge. The hour is the same for the whole film.

## The place

- `land: hill` is soft and friendly. `flat` is a ruler line for a horizon: honest, empty, large. `dunes` are one side light and one side dark. `nothing` is a single color without a horizon, where only the characters exist: good for a quarrel, a joke or a gift.
- `of: snow` and `of: sand` change the ground of a hill or a plain. Nothing grows on them, so whoever stands there is the only thing to see.
- `air: fog(0.5)` hides what is far away. Whoever the camera looks at stays clear. It makes any place quiet, and a light in it precious.
- Leave things out. A place with one thing in it is a picture, a place with a tree, the sea, headlands, flowers and clouds is a catalogue.

## Time

Acting takes time. Leave room for it, or the shot ends before the moment lands.

| what | how long |
|---|---|
| a look, a smile, waking up | about 1s |
| `waves at` | 2.5s |
| `leaps, catches` | caught after 0.5s, landed after 1s |
| `wears` | 1s |
| `chases` | until the next verb; 1 to 3s is a good run |
| `gives` | the hat lands after 2 to 2.5s; let faces react for 1s more |
| `glides to` something near / far away | 2s / 4 to 6s, see below |
| title, letter by letter / word by word | 0.1s a letter / 0.35s a word |

- `glides to` is the one word for going somewhere: to a creature, a hat or a tree, stopping beside it. A creature with arms walks on them, any other slides or hops. The walker hurries a little to arrive before the shot ends. If that is impossible, the walk goes on in the next shot.
- Let a shot breathe for half a second before the first action, and for a second after the last.
- A shot is usually 3 to 7 seconds. A whole film of 15 to 30 seconds is plenty.
- Order matters in feelings: first something happens, then someone notices, then they act. Space these 0.3 to 0.8 seconds apart: the hat lifts at 1.7s, Pip wakes at 2.0s, Pip looks for it at 2.9s.

## Characters who feel alive

- Without instructions, characters already breathe, blink, sway and glance at what happens nearby. You only write what the story needs.
- `watches` is the strongest verb. Who looks at whom tells the audience what matters. Give each character in a close shot something to watch.
- One action at a time per character: let a walk or a wave finish before the next verb. Two characters can act together.
- A look, a smile and sleep last until something replaces them, also across cuts. `startled` wears off by itself after about 4 seconds.
- What somebody can do depends on what they have. Eyes watch, doze, wake, startle and smile. A mouth shows it better. `arms` wave, chase, leap, catch and give. Everybody can go somewhere and wear a hat. So give the big actions to whoever has arms, and let the others want, come closer and answer with their eyes. Who crosses the hill to whom is a story already.
- Each shot begins where the last one ended: places, looks, and who has the hat.
- `watches viewer` breaks the spell on purpose. Save it for the end.

## The hat, and the wind

A hat is worn, held or loose, and the reader follows it through the whole film. The same goes for every light thing: a letter, a kite, an umbrella, anything whose `make` says `moves: tumbles`.

- The wind takes it only when you say so: `hat: lifts off, tumbles downwind`. Add `wind: gust(0.8) for 2s` just before, so we see why.
- Now it is loose, and stays loose until somebody catches it, also in a later shot: `pip: chases hat`, then `pip: leaps, catches hat`.
- A chase ends a few steps to the left of where it began. Before a gift, let one `glides to` the other, or the hat has to fly between them. Whoever caught it can walk back with the hat in an arm.
- Now it is held: they can wear it or give it away. Whoever gets it wears it at once.
- Whoever has arms can give a hat they hold or a hat they wear. Whoever has none gets a hat only as a gift, also in their sleep. Nobody can take a hat off somebody else's head.
- A hat sits on the part that has the eyes, and keeps the size it was made in. A big hat on a small head is a joke that always works, and so is a tiny one on a big head.

## Inventing a creature

Only `tree` is grown by G. Everybody and everything in the [`library`](library) is an arveni script that comes along, from `cat` and `whale` to `windmill` and `gramophone`: read them, they show how it is done. `g words` lists them all. Everything else, also everybody in these examples, exists only if your file has a `make` block for it. A `make octopus` of your own replaces the one that comes along.

Think of a silhouette someone could recognize as a shadow, then name its parts from the body outward.

- The body decides who it is: `slug` is slow and soft, `blob` is round and friendly, `spiral` is a shell with somebody inside, `limb` is a stem or a worm, and `spun` is any round shape you can draw as half an outline: a bell, a pear, a bottle.
- `arms` under a `blob` or a `spun` body make somebody who walks, waves, chases, catches and gives. Eight soft ones are an octopus, ten thin ones a crab, five thick ones something nobody has seen.
- **Give it eyes**, or it cannot act. `stalks` are curious, `eyes` are direct.
- **Choose the eyes like a costume.** `bead` is shy, `tall` is eager, `wedge` is sly, `slit` is cool, `level` is calm, `heavy` is tired, `line` is gentle, `almond` is proud, `hollow` is haunted. Two characters, two kinds: `eyes(kind: slit, color: mint)`.
- **Where they sit matters as much.** `apart: 1.3` puts them on the sides and makes prey, `count: 1` makes a riddle, `count: 6` a crowd. `tilt: -14` looks sad.
- A mouth is optional. `line` and `small` say little, `long` runs around the whole head, `grin` waits for its moment.
- Sizes are in meters, before the creature's own `size` multiplies them all. A small octopus is about 1 m tall, a big one 1.5 m, a grown oak 9 m.
- The body looks forward along its length. `on front of` is where the face goes, so a round blob there becomes a nose or a muzzle, not a belly. On a `slug` the front is the raised head and the top is its back. On a `limb` the top is the tip: a head on a neck, a flower on a stem.
- Vary the sizes. One big shape, one or two medium, a few small. A creature whose parts are all alike looks like a toy box.
- Two or three colors: one for the body, one strong accent, and `ink` or `cream` for small things. A part without a color has the color of the part it stands on.
- `moves: hops` for light creatures with legs, `tumbles` for light things that the wind may take, `glides` for everything else.
- **Settings make one block serve many.** `make snail(shell: plum, size: small) { size: small 0.7, big 1.2` and so on: then `dot: snail(shell: teal, size: big)` is another one.

```
make hare {
  moves: hops
  size:  0.8
  body:  blob(long: 0.7, tall: 0.75, wide: 0.6, color: rose)
  ears:  limb(long: 0.55, thick: 0.09, count: 2) on top of body
  eyes:  eyes(kind: bead, apart: 1.2) on front of body
  mouth: mouth(kind: small) on front of body
  tail:  blob(long: 0.18, tall: 0.18, wide: 0.18, color: snow) on back of body
  legs:  limb(long: 0.25, thick: 0.1, count: 4) under body
}
```

## Building a thing

A bicycle, a lamp, a crane: anything with hard parts is built in a `make` block, at exact places and with real joints. If the parts are where they are in the real thing, it will look and move like the real thing.

```
make lamp {
  base:  disc(size: 0.2, thick: 0.03, of: metal, color: ink)
  lower: bar(long: 0.42, thick: 0.014) on top of base
  upper: bar(long: 0.4, thick: 0.012) on top of lower
  head:  ring(size: 0.2, thick: 0.02, of: light, color: mustard) on top of upper
  lower: hinges from 78 to 18
  upper: hinges from -170 to -62
  head:  hinges from 0 to -75
}
```

- **Think like whoever builds it.** What carries the rest comes first. Then every part names what it touches. Real sizes in meters keep the proportions right.
- **Make a small thing once.** A wheel is a make of its own: rim, hub, `spokes: bar from hub to rim, 12 around`. The bicycle then has `back: wheel` and `front: wheel 1.2 in front of back`.
- **Join what belongs together with `from ... to ...`.** A bar between two parts always fits, also when you move one of them later.
- **Tilt comes from joints and `lean`**, never from guesswork with distances. `hinges from A to B` rests at A, and `opens` moves it to B. Degrees go up from where the part was placed, forward is positive.
- **Let one movement cause another.** `crank: turns, drives wheel 2.5 times` is worth more than two movements at the same time.
- Then the story uses it: `lamp: opens lower for 1.4s`, `turns crank`, `lights head`, `rolls left`, `flies over sea`.
- Draw two stills early, one at rest and one with everything open, before you write the rest of the film.

## A page

For a promo, a title or an explainer the place is a page. Write it like a designer thinks: a grid, a few sizes, and what hangs on what.

```
place sheet {
  page:  page(color: #F6F1E7, margin: 120, columns: 6, gap: 40)
  lamp:  lamp in right half
  head:  text("Light that / folds away.", size: 112, line: 1.05, weight: bold) at left margin
  hours: text("38 h", size: 72, weight: bold) in column 1
  life:  text("battery life", size: 32) in column 1, 28 under hours
  grams: text("410 g", size: 72, weight: bold) in column 2, on baseline of hours
  all:   text("total weight", size: 32) in column 2, on baseline of life
}

shot one for 3s { shows: lamp, head }
shot two for 4s {
  shows: lamp, hours, life, grams, all
  lamp:  opens lower, opens upper, opens head
  at 1s lamp:  lights head
  at 1s hours: appears, counts from 0 for 1.5s
  at 1.2s grams: appears, counts from 0 for 1.5s
}
```

- **Choose the columns by the smallest thing.** Three columns in half of the page are `columns: 6`.
- **Two or three sizes are enough**, and each clearly larger than the next: 112, 72, 32.
- **Let things hang on each other**: `on baseline of hours`, `28 under hours`. Then one change moves all of it.
- One idea in each shot, and time to read it: about a third of a second for each word, and never less than 2 seconds.
- Things come and go by themselves with `shows:`. Use `appears` only where the moment matters.
- `g check` measures the page. It says which text doesn't fit and which size would. Believe it.

## Common mistakes

- **Extra words.** `pip: smiles warmly` is an error. If it is not in `g words`, it does not exist.
- **Coordinates and styles.** There are none. Write `dot: snail left of pip`, and choose the look when you render.
- **A verb that is not theirs.** `waves`, `chases`, `leaps`, `catches` and `gives` need `arms`, `startled` needs eyes. Trees only move with the wind. A creature without eyes cannot watch.
- **Everything at once.** If three things happen in the same second, the audience sees none of them.
- **Seconds without a unit.** `for 4s`, `at 1.5s`.
- **Two instructions on one line.** A comma goes between the parts of one instruction: `pip: smiles, waves at dot`. Everything with a new name and `:` starts a new line, in the `film` block too: `size: 1080x1080`, and `seed: 3` below it.
