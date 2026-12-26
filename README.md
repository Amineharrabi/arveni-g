# arveni and G

**arveni** is a small language for making videos from code. **G** is the engine that plays them. You write what exists and what happens. G grows the world, acts the scene, moves the camera, draws every frame and composes the sound.

![The Gift: a hat changes hands while the film changes its look nine times](docs/the-gift.gif)

A script never says what a film looks like. The look is chosen when it is rendered, so one script is a painting, a woodcut, a shadow play or a piece of embroidery:

![One moment of The Gift in clay, gouache, vector, paper, shadow, ink, chalk, woodcut and stitch](docs/nine-looks.jpg)

This is the part of [films/the-gift.arv](films/the-gift.arv) you see above:

```
shot give for 6.5s {
  camera: close on dot and pip
  dot:    watches hat
  pip:    watches dot
  at 1.6s pip: gives hat to dot
  at 3.8s dot: smiles
  at 4.2s pip: smiles
}
```

No coordinates, no keyframes, no models to load. arveni is made to be written by AI models: few words, relations instead of numbers, good defaults, and error messages that show the corrected line.

## Nine looks

None of them is a filter over a 3D picture. Each one draws the scene in its own way, with its own marks and its own rhythm of movement.

| look | |
|---|---|
| `gouache` | Thick paint. Every pixel belongs to a brush stroke that sticks to what it paints |
| `vector` | Flat modern illustration: bold color, long shadows |
| `paper` | Cut paper under a lamp, moved by hand, each pose held for three frames |
| `clay` | Figures of modeling clay on a table in a studio |
| `shadow` | Dyed puppets behind a glowing cloth |
| `ink` | A brush and one red seal on rice paper. Most of the picture stays empty |
| `chalk` | Chalk lines on a board that remembers the last poses |
| `woodcut` | A black block and two colors. Light is what the knife took away |
| `stitch` | Embroidery: silky thread on linen |

![Too Hot, a creature on a dune against the sun, in all nine looks](docs/too-hot.jpg)

## Things are built, not loaded

G knows matter, joints, light and type. It doesn't know a single object. A bicycle is a script: wheels, a crank, a belt that drives the back wheel, and wings that fold out like a fan ([films/the-flying-bicycle.arv](films/the-flying-bicycle.arv)).

![The crank and belt of the flying bicycle in all nine looks](docs/bicycle.jpg)

A [library](language/library) of characters and things comes along, written in arveni as well. Most of them are about ten lines.

![27 things from the library, each in a different look](docs/library.jpg)

## Nine kinds of eyes

Eyes decide who somebody is. Every kind has its own way to look, to be startled, to smile and to sleep. If a script names none, arveni picks one that suits the body and tries to give everybody in the film a different one.

![Nine kinds of eyes watching, startled, smiling and dozing](docs/eyes.jpg)

## Try it

You need [Rust](https://rustup.rs), [FFmpeg](https://ffmpeg.org) on the PATH, and a graphics card that supports Vulkan, Metal or DirectX 12. So far G has only been run on Windows with an NVIDIA card.

```
cargo install --path g/crates/g-cli
g check  films/the-gift.arv
g still  films/the-gift.arv --look all --at 12.5
g render films/the-gift.arv --look woodcut
```

The first line builds G and puts the `g` command next to `cargo`. Films and pictures go to `out/g`.

On Windows, use Rust's standard `msvc` toolchain. The `gnu` one may need extra linker settings.

## Write a film

- [language/GUIDE.md](language/GUIDE.md) teaches how to write well. Give an AI model this file and the output of `g words`, and ask for a film.
- `g words` prints the whole language on one page.
- [language/SPEC.md](language/SPEC.md) has the exact rules.
- [films/guide](films/guide) holds the three films from the guide, and [films/first-authors](films/first-authors) twelve films by AI models that had never seen arveni.

## State of the project

This is an early version (0.4), and work on it is paused. The language, the engine and all nine looks run. The five newest looks, `shadow`, `ink`, `chalk`, `woodcut` and `stitch`, and the new `clay` are young: expect rough spots, most of all in motion. [language/NEXT.md](language/NEXT.md) lists what is known to be open.

## What is where

| folder | |
|---|---|
| `language` | The rules, the vocabulary, the guide, the library and test scripts |
| `films` | Scripts. `promo.arv` is a sketch with words that do not exist yet |
| `g/crates/arveni` | Reads a script and reports every mistake |
| `g/crates/g-core` | What the world hands to a look: bodies, eyes, cameras, math |
| `g/crates/g-place` | Land, sky, wind and trees that grow branch by branch |
| `g/crates/g-world` | Bodies, machines, acting and cameras |
| `g/crates/g-page` | Type and layout for flat pages |
| `g/crates/g-sound` | Music and sound that follow the story |
| `g/crates/g-render` | The shared base for drawing, and the clay look |
| `g/crates/g-draw` | Calm lines, strokes and fills for looks that draw by hand |
| `g/crates/g-look-*` | One crate for each of the other looks |
| `g/crates/g-cli` | The `g` command |
| `engine`, `arveni.py`, `sound.py` | The first prototype, in JavaScript and Python. G is tested against numbers saved from it |
| `tools` | Compare two films |

A new look is one crate and one line in `g/crates/g-cli/src/main.rs`.

## License

Use arveni and G under the [MIT license](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), whichever you prefer.
