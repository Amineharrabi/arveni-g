# arveni 0.4

arveni describes a film: what exists, and what happens. It never says how to draw it.
The same script renders in every look. Scripts are written by AI models, so the language follows four rules.

1. **Few words, all of them real.** Every word changes the film. A word the reader doesn't know is an error, never ignored.
2. **Relations, not coordinates.** `pip: octopus left of oak`. There is no x, y or z.
3. **Lazy scripts still look good.** Everything optional has a good default.
4. **Mistakes teach.** The reader reports every problem at once, with the line, what was expected, and the nearest real word.

All words, with their options and limits, live in [`vocabulary.json`](vocabulary.json). Readers load that file; they don't repeat it.

## Shape of a file

```
file   = { film | place | make | shot } ;
film   = "film" STRING [ block ] ;
place  = "place" NAME block ;
make   = "make" NAME [ "(" arg { "," arg } ")" ] block ;
shot   = "shot" NAME "for" TIME block ;
block  = "{" { line } "}" ;
line   = [ "at" TIME ] NAME ":" clause { "," clause } ( NEWLINE | before "}" ) ;
clause = item { item } ;
item   = NAME [ "(" [ arg { "," arg } ] ")" ] | STRING | NUMBER | TIME | SIZE ;
arg    = [ NAME ":" ] ( NAME | NUMBER | STRING ) ;
```

- `#` starts a comment that runs to the end of the line, except where a color belongs: `color: #F6F1E7`, `turns #14171F`.
- NAME is a letter or `_`, then letters, digits, `_` or `-`. TIME is a number with `s`: `1.5s`. SIZE is `1920x1080`.
- A file has one `film`, one `place`, at least one `shot`, and any number of `make` blocks, in any order. Shots play in the order they are written.
- `tree` and `tree()` mean the same: every default.
- The names in `reserved` in the vocabulary are taken.

## film

`size`, `fps` and `seed`, all optional, each on its own line.

## place

| line | takes | default |
|---|---|---|
| `sky:` | `dawn` `day` `dusk` `night`, with `sun: low`, `high` or `behind`, `moon: behind` | `day` |
| `far:` | `sea`, `headlands(0-3)`, separated by commas | nothing far away |
| `land:` | `hill`, `flat`, `dunes`, `nothing` | `hill` |
| `air:` | `clear` or `fog(0-1)` | `clear` |
| `wind:` | `calm` or `breeze(0-1)` | `breeze(0.3)` |

`calm` is a breeze of 0.05. Every other line adds a thing: `NAME: KIND(args) [RELATION TARGET]`.

- `hill` and `flat` take `of: grass`, `sand` or `snow`, `dunes` take `sand` or `snow`. `grass:` and `flowers:` only go with grass.
- `nothing` takes a `color:` and is that color everywhere. It has no `sky:`, no `far:` and no `air:`. Bodies still cast a small shadow under them.
- `behind` puts a low sun or a full moon behind whoever the camera looks at.
- Fog hides by distance, counted from what the camera looks at, which stays clear.
- KIND is `tree`, the name of a `make` block, or a script from [`library`](library). A `make` block with the same name replaces the one in the library.
- TARGET is a thing in this place, or `crest`. Things may refer to things written later, but not in a circle.
- Without a relation, the engine finds a good spot.
- A light thing, one with `moves: tumbles`, is worn if it is `on` a creature. A creature can wear one.

### A page

`page: page(settings)` makes the place a flat page instead of a landscape. Then it has no `sky:`, `far:`, `land:`, `air:` or `wind:`, and no trees. All lengths on a page are pixels of the film.

- Things on a page: `text("words", settings)`, `rule(settings)`, `panel(settings)`, and anything from a `make` block or the library.
- In a text, ` / ` starts a new line and `*stars*` make a word heavier. A star without a partner is a star.
- After the settings comes the place: one phrase for left to right, one for top to bottom, with a comma between them. Both are optional. `in middle` and `in middle of NAME` set both. A place may only name things written above it.
- Left and right edges are edges of ink, not of the room that a font leaves beside a letter. `in middle` centers the ink. The top of a text is the top of its tallest letter in the first line, its bottom is its last baseline. Baselines, rules and panels stand on whole pixels.
- What is `under` or `above` something keeps to its columns and its alignment, unless its place says otherwise.
- A thing from a `make` block gets all the room its place allows. It is made to fit with everything it does in the whole film, and it stands on the bottom edge with `at bottom margin`.

## make

Invents a creature, or builds a thing, from parts. It is a thing as soon as it has a hard part or a joint.

`make lamp(glow: mustard, tall: 0.6, size: small)` has settings: a color, a number or a named size, each with its default. In the block, `color: glow` and `long: tall` take them, and `size: small 0.9, big 1.4` says what the names mean. `lamp(glow: red)` in a place gives others. Each different set makes a thing of its own.

### A creature

```
make snail {
  moves: glides
  size:  0.7
  body:  slug(long: 1.1, thick: 0.2, lift: 0.45, color: sand)
  shell: spiral(size: 0.5, turns: 2.5, color: plum) on top of body
  eyes:  stalks(long: 0.3) on front of body
  mouth: mouth(wide: 0.16) on front of body
}
```

- `moves` is `glides` (default), `hops` or `tumbles`. `size` scales the whole creature, 0.2 to 3, default 1. Lengths are meters before scaling.
- Every other line is a part. The first part is the body and has no `on`. Each later part needs `on PART`, `on top of PART`, `on front of PART`, `on back of PART` or `under PART`, naming a part written above it. Plain `on PART` means its middle.
- Every part except `eyes`, `stalks`, `mouth`, `arms` and `spots` must be able to stand alone as a body. Every part takes `color:`. Without one it takes the color of the part it grows from; the body's default is `coral`.
- `spun(outline: "0 0.5, 0.2 0.44, 0.22 0")` is a shape from the lathe. Each point is how far from the middle and how high, from top to bottom.
- `arms` go on the first part, if that is a `blob` or `spun`. The creature stands and walks on them.
- `watches`, `wakes`, `dozes` and `startled` need `eyes` or `stalks`. `smiles` needs a `mouth`, `eyes` or `stalks`. `waves`, `chases`, `leaps`, `catches` and `gives` need `arms`.

### Eyes and mouths

- `eyes(kind, count, size, apart, tilt)` and `stalks(kind, count, long, eye)`. Kinds: `bead`, `tall`, `wedge`, `slit`, `level`, `heavy`, `line`, `almond`, `hollow`. `g words` says what each is like. A `color:` dyes what is most colorful about them.
- `mouth(kind, wide)`: `line`, `small`, `long`, `grin`.
- They also go on things built from hard parts, and then a lamp can watch, doze, wake, startle and smile.
- **A script that names no kind still gets one, and the reader decides it, not the engine.** Each head has a list of kinds that suit it: a `blob` tall, heavy, line, bead; a `spun` body heavy, almond, tall, line; a `slug` or `limb` slit, almond, heavy; a `spiral` heavy, bead, level; a body on `arms` level, heavy, tall; `stalks` level, heavy, slit, almond. On hard parts eyes are always `hollow`. The reader starts at the sum of the bytes of the make's name, modulo the length of the list, and takes the first kind from there on that nobody else in the film has. Kinds written in the script count first. So a character has the same eyes in every film, two characters don't, and the seed changes nothing. `wedge` is never chosen. The model marks such a part as `chosen`, and `g check` mentions it.
- A mouth without a kind goes with the eyes: `small` with bead and line, `grin` with tall, `long` with level and heavy, else `line`.

### A light thing

With `moves: tumbles` the wind can take it, somebody can wear it, and somebody with arms can chase, catch and give it. It may have hard parts, but nothing on it opens or turns while it flies.

### A thing

- The first part is the middle. Each later part says where it is, and may only name parts written above it: touching (`on top of post`), at a distance from middle to middle (`0.5 behind front`), from one to another (`bar from post to head`), `in middle of`, `between`, `around` (a band), `across` (a sheet).
- A second place, after a comma, corrects the first one along its own direction only.
- A part can be named with a spot on it, `top of post`, and with the make it is in, `rim of front`.
- `12 around` makes copies around the axis of what the part is on, `5 along` makes copies along it, `on both sides` mirrors it left and right.
- Joints have lines of their own, after the parts they move: `lid: hinges on back of box from 0 to 110`. What stands on a part moves with it. `drives` passes movement on.
- `of:` is the material, `color:` changes its color. A part without either has those of the first part it names.
- A ring on the end of a bar is held by its rim.

## shot

`camera: FRAME [on THING [and THING]] [, drifts toward THING | , holds still]`. FRAME is `wide`, `medium`, `close`, `side`, `tiny`, `low` or `long`, or it is `over THING`, which looks past one thing to exactly one other. Default: `wide` on the first thing. A drift may go toward any thing. `tiny` and `long` always hold still, so they never drift. `long` needs a place with a low sun or a moon.

Every other line gives a thing something to do: `[at TIME] NAME: verb ..., verb ...`. Without `at` it happens at the start of the shot. Verbs on one line happen together.

- `title: "text" [in sky] [, arrives letter by letter | arrives word by word]`. Default: letter by letter. A text of any length is valid. The renderer makes it small enough, or breaks it into lines, so that it stays whole in the picture, so one to three short words look best.
- `wind: gust(0-1) [for TIME]`, or `calm`, or `breeze(0-1)`, which lasts until the end of the film. A gust without a length lasts until the end of the shot.
- `off` in `lifts off` and `downwind` in `tumbles downwind` may be left out. The words `at` in `waves at` and `to` in `glides to` and `gives hat to` may not.
- `watches` also takes `viewer` and `sky`.
- `glides to` is the one word for going somewhere, for every creature. It ends beside the thing, never in it, and with a little air between two faces. A walk that doesn't fit into its shot goes on in the next one.

On a page there is no `camera:`, `title:` or `wind:`. Instead:

- `shows: NAME, NAME and NAME`, or `shows: nothing`, says what is on the page during the shot. Without it, everything is. What was there stays, what is new comes in at the start of the shot, what is not named goes. A caption that is under or beside something and is named nowhere comes and goes with it.
- `appears`, `appears letter by letter`, `word by word` or `line by line` sets the moment itself. `leaves` is for going before the shot is over.
- `counts from 0 for 2s` runs every number in a text up to its value. Digits have equal room, and nothing beside the number moves.
- `turns COLOR for 0.6s` changes a color for good, also of the page: `page: turns ink`. A text without a color of its own is always dark on a light page and light on a dark one.

## Story checks

Each shot begins where the last one ended. The reader follows every light thing through the film and reports what can't happen.

- It is **worn** by someone, **held** by someone, or **loose**. It starts worn if it is `on` a creature, otherwise loose.
- `lifts` and `tumbles` make it loose. `tumbles` needs it to be loose already, or to lift in the same line.
- `chases` and `catches` need it loose. `catches` makes it held.
- `wears` needs it held by that creature, and makes it worn.
- `gives` needs it worn or held by the giver, and makes it worn by the receiver. Nobody can give to themselves, or to someone who is already wearing something.
- Things on one line are checked from left to right. Lines are checked in time order; lines at the same time in written order.

Times must fall inside the shot.

## Layout checks

A page whose lines are all right can still look wrong. Then `g check` fails too, and says so by line: a text that is wider than its place, things that cover each other or leave the page, letters that no font has, and colors nobody can see. `g still` and `g render` print the same lines but draw anyway.

## Errors

One message per problem, `line N: message`, sorted by line. A block that can't be read at all may stop the reader there; problems found before it are still reported. If a word is close to a real one, the message ends its first sentence with `Did you mean "word"?`. Messages say what is possible, not only what is wrong.

## Tests

[`tests/good`](tests/good) holds scripts that must read cleanly. Lines starting with `#=` at the end give a path into the checked film as JSON and the value expected there. Numbers may differ by 1e-9.

[`tests/bad`](tests/bad) holds scripts that must fail. Lines starting with `#!` at the end give a line number and text that a message for that line must contain, ignoring case. The number of problems must equal the number of `#!` lines.
