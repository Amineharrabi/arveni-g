# What comes next

## Open since 26 December 2026

Work paused here, in the middle of building nine looks. All of them run and are joined. This is what is known to be missing.

The looks:

- [ ] `shadow`, `ink`, `chalk`, `woodcut`, `stitch` and the new `clay` had no final check. Look at them in motion first: slow cameras, people walking, every ground at every hour.
- [ ] `clay`: level ground is still too even, and at night the table is lighter than the sky behind it. The two tests in `g-render/tests/grounds.rs` that say so are marked `ignore`. Take the mark off when it is done.
- [ ] `woodcut`: some eyes disappear in the shade of a face. `vector`: the edges of a roof cross each other at the corners.
- [ ] Small things full of detail clot to black in the looks that draw lines, such as a whole bicycle in a wide shot.

The world:

- [ ] Eyes as tall as a very flat body break apart.
- [ ] `long` on dunes: the far dune covers the lower half of the sun. `low` loses somebody who walks behind a bigger body.
- [ ] Short thick limbs end in rough feet.
- [ ] In `over` on level ground, titles stick to the upper edge.

The library: an umbrella, a telescope and a rocket were tried and left out, because hinged ribs, tripods and fins did not come out right.

The test that matters: a new model writes a film with an unfamiliar thing in it, and G may not be changed for it. See [GENERALITY.md](GENERALITY.md).

# What came up after arveni 0.2

**First: the generic layer in [GENERALITY.md](GENERALITY.md).** Everything below waits for it.

On 24 December 2026 twelve AI models that had never seen arveni each wrote a film from [GUIDE.md](GUIDE.md) and `g words` alone. The films are in [films/first-authors](../films/first-authors). The second group had a corrected guide and harder stories.

| film | model | mistakes in the first draft |
|---|---|---|
| lighthouse | small | none |
| first-snow | small | `startled` for a made creature |
| thief | medium | none |
| goodbye | large | none |
| lullaby | small | none |
| race | small | a made creature puts on a loose hat |
| stranger | small | a snail without a `make` block |
| free | small | none |
| old-tree | medium | an octopus that glides |
| two-hats | medium | none |
| birthday | medium | an octopus that glides |
| moon | large | none |

7 of 12 first drafts were valid. The other 5 had one mistake each. All 12 films passed after at most a few checks.

## Faults their films showed in G

All of them are fixed. They stay here because they are good things to look at after a change.

First group:

- [x] Titles of 13 letters or more touch or cross the left edge and go behind the tree (goodbye at 2.6s, thief at 3.6s, lighthouse at 2.8s). A title has to fit the open sky.
- [x] Two characters far apart: one is cut by the right edge (thief at 24.6s, lighthouse at 8s). A camera that names two has to hold both, waving arms included.
- [x] `medium on pip, drifts toward olm` loses Olm while she walks away (goodbye at 17.8s). A drift has to reach what it drifts toward.

Second group:

- [x] `pip: octopus under pine`: the low boughs cover Pip's face (free at 7s and 10s). Under a pine means outside its boughs.
- [x] A small creature's hat on a big octopus sinks into the head and cannot be seen (two-hats at 11.3s). It should sit on top, tiny and ridiculous.
- [x] `medium on oak` cuts off the octopus standing below it (old-tree at 8.5s). Whoever stands with the subject belongs in the picture.

Third group, found by an independent reviewer:

- [x] `close on pip and quill` cuts off Quill and the new hat while they are still far apart (two-hats at 25.5s and 27.1s). A camera that names two is now measured on the posed bodies and hats, and steps back as little as it needs.
- [x] A walker stops with its face against a long snout. Both faces and both hats now count, also as the camera sees them.
- [x] The blown hat of somebody who stands to the right of a tree flies through the crown. The wind now takes it under, over or in front of the leaves.
- [x] The big shell in the-visit has a hole beside its inner coil (17s to 26s). A shell is closed, for any size and number of turns.

The first three are measured in g-world/tests/seen.rs, the shell in g-world/src/made.rs.

Still open, found while fixing these:

- [ ] The oak in old-tree shows the dark cut end of a root where the hill falls away behind it (5s to 10s).
- [ ] In about 1 of 200 random scripts an invented creature still stands in a tree or crosses another walker (`MANY=3000`, g-world/tests/any_script.rs).
- [ ] A visitor who comes to somebody's back or tail can still touch it: only the way to the face is measured. So can two whom the script places side by side and who never walk.
- [ ] A hat that starts deep inside or behind a pine needs up to a second to come into view. If the script needs the hat again after it has landed, it also has to come down where it would have, even behind leaves.

In the reader:

- [x] A made creature that `wears` a loose hat was told to write `dot: catches hat`, which it cannot do. The message now names an octopus who can catch it and give it away (`language/tests/bad/hat-for-a-creature.arv`).
- [x] `film "X" { size: 1080x1080, seed: 3 }` failed without showing the corrected lines. Every comma between settings or instructions that need their own lines now shows those lines (`language/tests/bad/shared-lines.arv`).
- [x] The guide asked for short titles and the reader took long ones. Both now say the same: any length is valid, and from about 24 letters a title gets small.

## Words the authors missed

In order of how many of the twelve asked for them.

1. More for made creatures: startled, a greeting, picking up, holding and giving things
2. Feelings besides a smile, for everybody: sad, shy, puzzled, proud, looks away
3. ~~An octopus that walks to somebody.~~ Done: two authors simply wrote `pip: glides to nib` and expected it to work, so now it does ([films/the-visit.arv](../films/the-visit.arv))
4. A touch: leaning on somebody, a hug, tucking somebody in
5. Where a blown hat goes: onto a branch, onto somebody's head
6. Ways of moving: slowly, sneaking, stopping, looking back
7. Time and weather that change during the film: dusk into night, first snow
8. The moon as somebody: `watches moon`, `close on bit and moon`
9. Small things: a lantern, a cake with a candle, a window with light

From `films/promo.arv`: panels, charts and logos that grow out of the same world.
