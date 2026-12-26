# Can arveni build what nobody planned for?

## Where it stands

The generic layer below is built. What follows after this section is the test that asked for it, kept as it was written.

| done when | state |
|---|---|
| 1. Octopus and bowler are scripts, and The Hat still plays | Done. Both are in [`library`](library). The octopus is a lathe shape on eight arms, the bowler is three lathe shapes in felt |
| 2. The two tests pass with fresh models and a locked G, each in under 100 lines | Open. [The flying bicycle](../films/the-flying-bicycle.arv) takes 78 lines and [the promo](../films/halo.arv) 54, but both were written by the model that built G |
| 3. So do three more things, chosen after G is locked | Open |
| 4. A test fails if the name of an object appears in G | Done: `g/crates/g-world/tests/no_nouns.rs`. `tree` is the one exception, G still grows trees itself |

Tested on 25 December 2026. Two models that had never seen arveni got the guide, the word list and the finished `g` program, but not the source. G was locked: its files had the same checksums before and after.

| test | result |
|---|---|
| [A mechanical wooden flying bicycle](../docs/generality/bicycle-story.md) | Fails. One still reads as a bicycle, but nothing can turn, drive, fold or fly |
| [A product promo with exact type and layout](../docs/generality/promo-brief.md) | Fails. No page, no chosen size, position or color, and the lamp stands on a hill at sunrise |

Both were stopped after about 23 minutes, before a final version and before the second half of the task, where they would have proposed words of their own. The design below is therefore ours alone.

## What they had to do

![The last bicycle draft](../docs/generality/bicycle-attempt.jpg)

- [The bicycle](../docs/generality/bicycle-attempt.arv) took 1,062 lines, so the model wrote [a Python program](../docs/generality/bicycle-attempt-generator.py) to write the arveni. It used trigonometry to find the `curl` that makes a limb end where a spoke should end.
- A wheel is two bent arms. It cannot turn, so the model built 17 frozen versions of the machine or its gears, spread them over the hill and cut from one to the next.
- To fly, the bicycle stands on a thin blue pole.
- The machine needs eyes, because without them it cannot be turned to face a direction.

![The last promo draft](../docs/generality/promo-attempt.jpg)

- [The lamp](../docs/generality/promo-attempt.arv) unfolds because it is an animal waking up. Its light goes on through a cut to a second lamp.
- Columns are made of spaces inside one title. Counting numbers are three titles in three shots.
- The dark background is a black slab standing in the grass.

## Why

1. **G knows four kinds of thing:** tree, octopus, bowler, made creature (`Kind` in `g/crates/arveni/src/model.rs`). Octopus and bowler are Rust code. A bicycle would have become a fifth.
2. **`make` builds animals.** Parts grow out of each other in one of five directions. No part can end at a chosen place, so nothing can be framed, spanned or closed.
3. **Nothing has a joint.** Movement comes from verbs for animals, so there is nothing to turn, hinge or drive.
4. **A film is always a hill with one title in the sky.**

Underneath, the looks draw plain surfaces and don't care what they belong to. About 200 of 17,000 lines name an octopus, a hat or a kind of tree. They are few, but they sit in the middle.

## The generic layer

The rule: **G contains no nouns.** G knows matter, joints, forces, light and type. Every object is a script.

**Build.** Few shapes, and parts that reach from one thing to another.

- `bar`, `ring`, `disc`, `ball`, `box`, `sheet`, next to `blob`, `limb` and `spiral`
- `from A to B`, `around A`, `through A`, `across A`, `12 around`, `on both sides`
- `of: wood`, `metal`, `cloth`, `glass`, `skin`: what it is made of. The look decides how that is drawn
- A `make` can be a part of another `make`

**Move.** Joints are part of the thing, and movement passes through them.

- `turns on A`, `hinges on A from 0 to 120`, `slides along A`
- `drives B 2.5 times`: gears, chains, belts and strings in one word
- `rolls`, `opens`, `follows PATH`, `lifts`, for anything with the right joint. `watches` needs eyes and `catches` needs an arm, whoever has them

**Set.** A flat page is a place like any other, and text is a thing like any other.

- `page(color: #F6F1E7, margin: 120, columns: 3, gap: 40)` instead of a hill
- `text("38 h", size: 112, weight: bold)`, on the same `baseline` as another, or at a `margin`, `column` or `middle`
- `counts from 0`, and colors by code as well as by name

## How it would read

The sketch from that day. Most of it became real, some words came out differently. [`GUIDE.md`](GUIDE.md) and `g words` have the real ones.

```
make wheel {
  rim:    ring(size: 0.7, thick: 0.03, of: wood)
  hub:    ball(size: 0.08, of: wood) in middle of rim
  spokes: bar(thick: 0.01, of: wood) from hub to rim, 12 around
}

make flyer {
  back:   wheel
  front:  wheel 1.1 in front of back
  crank:  disc(size: 0.2, of: wood) between back and front
  post:   bar(long: 0.6, of: wood) on top of crank
  frame:  bar(of: wood) from crank to back, from post to back, from post to front
  belt:   band(of: cloth) around crank and back
  ribs:   bar(long: 1.4, thick: 0.02, of: wood) on post, 5 on both sides
  wings:  sheet(of: cloth) across ribs

  crank:  turns on frame, drives back 2.5 times
  ribs:   hinge on post from -30 to 50, driven by back
}

shot off for 5s {
  camera: side on flyer
  flyer:  rolls down hill
  at 2s   flyer: lifts, follows a curve over sea
}
```

```
place sheet {
  page: page(color: #F6F1E7, margin: 120, columns: 3, gap: 40)
  head: text("Light that / folds away.", size: 112, line: 1.05) at left margin
  hours: text("38 h", size: 96, weight: bold) in column 1
  grams: text("410 g", size: 96, weight: bold) in column 2, on baseline of hours
}
```

## Done when

1. `octopus.rs`, `hat.rs` and the words `octopus` and `bowler` are gone from G. Both are arveni scripts in a library, and The Hat still plays.
2. The two tests above pass with fresh models and a locked G, each in under 100 lines.
3. So do three more things that are chosen only after G is locked.
4. A test fails if the name of an object appears in G's source.
