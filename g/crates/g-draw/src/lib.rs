//! What looks need that draw by hand: brush, chalk, knife, thread, anything that puts marks on a picture instead of shading a surface.
//!
//! [`Facts`] says what is true about every pixel. [`Facts::chains`] finds the lines a draftsman would draw. A [`Pen`] turns points into strokes and
//! outlines into shapes. A [`Step`] is one way to paint, into a [`Canvas`] or a [`Pair`]. [`Strips`] cuts the ground into upright rows, [`cast`] shares out
//! a small palette, [`View`] knows where things land on the picture, and [`wgsl`] has noise and paper for the shaders.
//!
//! This is a whole look: ink around everybody, on paper. `examples/sketch.rs` is a longer one, with strips, a wash and a palette.
//! ```no_run
//! use g_core::*;
//! use g_draw::*;
//! use g_render::{gpu::*, look::*};
//!
//! pub const LOOK: LookInfo = LookInfo { name: "ink", doc: "Ink on paper", motion: Motion { hold: 2, ..g_render::clay::LOOK.motion }, open: |gpu, stage| Ok(Box::new(Ink::new(gpu, stage)?)) };
//! /// `F.page.w` is 2 on a page: then only what stands on it is drawn, over exactly this color
//! const PAPER: &str = "@fragment fn fs(i: Full) -> @location(0) vec4f { return vec4f(select(vec3f(0.95, 0.92, 0.86) * (0.96 + 0.06 * fibers(i.pos.xy / F.px.x)), F.page.rgb, F.page.w > 1.5), 1.0); }";
//! const BRUSH: &str = "@fragment fn fs(s: Stroke) -> @location(0) vec4f { return s.ink * dry(s, 9.0); }";
//!
//! struct Ink<'a> { facts: Facts<'a>, out: Canvas, paper: Step, brush: Step, pen: Pen }
//! impl<'a> Ink<'a> {
//!     fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Self> {
//!         let (facts, out) = (Facts::new(gpu, stage)?, Canvas::output(gpu));
//!         Ok(Ink { paper: facts.step(Shape::Full, PAPER, &out, None, &[]), brush: facts.step(Shape::Pen, BRUSH, &out, Some(OVER), &[]), pen: Pen::default(), facts, out })
//!     }
//! }
//! impl Look for Ink<'_> {
//!     fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
//!         let show = Show { crown: Crown::Lobes, limbs: 12, ..Show::default() };
//!         self.facts.draw(state, pose, &show)?;
//!         let (gpu, k) = (self.facts.gpu, self.facts.view.k);
//!         self.pen.clear();
//!         for line in self.facts.chains(state, &show)?.iter().filter(|c| c.kind == Kind::Contour) { for run in line.runs() {
//!             let dots: Vec<Dot> = run.spots.iter().map(|s| s.dot(6.0 * k * s.there(14.0, 40.0), 0.8)).collect();
//!             self.pen.line(&dots, run.closed, &Nib { ink: [0.1, 0.1, 0.12], who: line.who, more: [(line.who % 97) as f64, 0.0], room: 2.0, ..Nib::default() });
//!         } }
//!         self.pen.send(gpu);
//!         let mut enc = gpu.encoder();
//!         {
//!             let mut pass = self.out.begin(&mut enc, Some([0.0; 4]));
//!             self.paper.fill(&mut pass);
//!             self.pen.draw(&mut pass, &self.brush);
//!         }
//!         gpu.queue.submit([enc.finish()]);
//!         gpu.check()
//!     }
//!     fn output(&self) -> &Tex { &self.out.tex }
//! }
//! ```
//! Good to know:
//! * Lengths in a design are pixels at 1080 lines. Multiply them by `view.k` here and by `F.px.x` in WGSL. Positions are always real pixels, from the top left.
//! * Randomness comes from what doesn't move: the `who` of a chain, the `place` of a spot, a pixel of paper. Never from the point where a line begins or from the order of
//!   things, and nothing may remember the frame before. `F.up.w` is the number of the drawing, for lines that should tremble.
//! * Contours alone draw a figure. [`Kind::Border`], [`Kind::Crease`] and [`Kind::Seam`] are lines inside of it: draw them thinner, or leave them out for a silhouette.
//! * Width times [`Spot::there`] makes every line begin, end and disappear softly. Short crumbs stay away by themselves.
//! * Parts that a look draws in its own way, such as eyes, are left out with `keep` in [`Show`]. Their outlines go to [`View::outline`] and from there to [`Pen::fill`].
//! * On a page and in a plain place the ground is only there to catch shadows. Ink must be chosen by `State::page`'s `real` or by `F.real`, never by its `color`.
//! * Colors in G are premultiplied by their alpha. `s.ink * cover(s)` is right, `vec4f(s.ink.rgb, cover(s))` is not.
//! * To see all facts and lines of a moment as pictures: `cargo run --release -p g-draw --example see -- FILM.arv SECONDS FOLDER`. How calm the lines are: `--example calm`.
pub mod cast;
pub mod facts;
pub mod pen;
pub mod strips;
pub mod tools;
pub mod trace;
pub mod view;
pub mod wgsl;
pub use cast::*;
pub use facts::*;
pub use pen::*;
pub use strips::*;
pub use tools::*;
pub use trace::*;
pub use view::*;
