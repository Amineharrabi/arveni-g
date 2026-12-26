//! Ink: brush, water and one red seal. Most of the picture stays empty, and nothing in it is lit: near is black, far is water.
mod body;
mod hand;
mod paints;
mod place;
mod shader;
mod title;
mod tree;

use body::Bodies;
use g_core::*;
use g_draw::*;
use g_render::{gpu::*, look::*};
use hand::Hand;
use paints::{Cast, Paints, Table};
use place::{Growth, Place};
use title::Words;
use tree::{Leaves, Trees};
use wgpu::TextureFormat;

pub const LOOK: LookInfo = LookInfo {
    name: "ink",
    doc: "Brush and one red seal on rice paper. Most of the picture stays empty",
    motion: Motion { stiffness: 120.0, damping: 12.0, exaggerate: 1.2, hold: 2 },
    open: |gpu, stage| Ok(Box::new(Ink::new(gpu, stage)?)),
};

struct Ink<'a> {
    facts: Facts<'a>, cast: Cast, table: Table, leaves: Leaves, growth: Option<Growth>, words: Option<Words>, ground: Ruler,
    /// Washes, soft and at half size, and strokes, sharp and in the order they were painted
    wet: Pair, dry: Canvas, out: Canvas,
    lay: Step, soak: Vec<Swap>, brush: Step, print: Step,
    strokes: Pen,
}
impl<'a> Ink<'a> {
    fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Ink<'a>> {
        let facts = Facts::new(gpu, stage)?;
        let cast = Cast::new(stage);
        let table = Table::new(gpu, &cast);
        let (wet, dry, out) = (Pair::half(gpu, TextureFormat::Rgba16Float), Canvas::new(gpu, gpu.width, gpu.height, TextureFormat::Rgba16Float, 1), Canvas::output(gpu));
        let head = shader::head(stage, &Paints::of(stage.sky().time));
        Ok(Ink {
            lay: facts.step(Shape::Full, &[&head, shader::LAY].concat(), wet.now(), None, &[&table.tex]),
            soak: wet.blur(&facts, 9.0, "textureSampleLevel(was, soft, i.uv, 0.0).a * (0.35 + 1.3 * fibers(p))").into(),
            brush: facts.step(Shape::Pen, &[&head, shader::BRUSH].concat(), &dry, Some(OVER), &[&wet.now().tex]),
            print: facts.step(Shape::Full, &[&head, shader::PRINT].concat(), &out, None, &[&wet.now().tex, &dry.tex]),
            strokes: Pen::default(), leaves: Leaves::new(stage), growth: None, words: None, ground: Ruler::of(stage.hill()), facts, cast, table, wet, dry, out,
        })
    }
}

impl Look for Ink<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        let (gpu, stage) = (self.facts.gpu, self.facts.stage);
        // Faces lie on the skin and are drawn from their own outlines
        let keep = |_: Who, p: &Patch| !matches!(p.piece, Piece::Eye(_) | Piece::Mouth);
        let show = Show { crown: Crown::Bare, loose: false, discs: false, limbs: 0, shadow: false, keep: &keep };
        // Of a tree only a few branches are painted. The facts know all of them, and would keep paper free around twigs that nobody sees.
        let bare = State { trees: vec![], ..state.clone() };
        self.facts.draw(&bare, pose, &show)?;
        let chains = self.facts.chains(&bare, &show)?;
        let view = self.facts.view;
        let focus = state.actors.get(state.focus).map_or(10.0, |a| view.cam.depth(a.middle)).max(0.5);
        let mut hand = Hand::new(view, focus, stage.film().place.fog, state.clear);
        let bodies = Bodies { state, cast: &self.cast, key: stage.sky().key, behind: stage.sky().behind, pose };
        let land = stage.film().place.page.is_none() && stage.plain().is_none();
        self.table.clear(&moment(stage, state, &hand));
        bodies.table(&hand, &mut self.table);
        self.table.send(gpu);
        if self.growth.as_ref().is_none_or(|g| !g.fits(state.shot)) { self.growth = Some(Growth::new(stage, state.shot)); }
        if let Some(growth) = &self.growth {
            let place = Place { stage, state, growth };
            if land {
                let edges = trace(stage.hill(), Who::Ground.code(0), None, &view, &self.ground, Some(self.facts.map()?));
                place.far(&mut hand);
                place.ground(&mut hand, &edges);
                place.growth(&mut hand);
                Trees { stage, state, leaves: &self.leaves }.paint(&mut hand, &self.facts);
            }
            place.rest(&mut hand);
        }
        bodies.strokes(&mut hand);
        bodies.outlines(&mut hand, &chains, self.facts.map()?);
        bodies.faces(&mut hand);
        if let Some(t) = &state.title {
            if self.words.as_ref().is_none_or(|w| !w.fits(t)) { self.words = Some(Words::new(&t.text)); }
            if let Some(w) = &self.words { w.paint(&mut hand, t); }
        }

        self.strokes.clear();
        hand.paint(&mut self.strokes);
        self.strokes.send(gpu);
        let mut enc = gpu.encoder();
        self.lay.fill(&mut self.wet.now().begin(&mut enc, Some([0.0; 4])));
        for s in &self.soak { self.wet.run(&mut enc, s); }
        self.strokes.draw(&mut self.dry.begin(&mut enc, Some([0.0; 4])), &self.brush);
        self.print.fill(&mut self.out.begin(&mut enc, Some([0.0; 4])));
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
    fn output(&self) -> &Tex { &self.out.tex }
}

/// What the washes have to know about the moment: how far away whoever counts is, the fog, and how dark the land beyond the ground is, near to far
fn moment(stage: &dyn Stage, state: &State, hand: &Hand) -> Vec<[f64; 4]> {
    let night = stage.sky().time == arveni::model::Time::Night;
    let tint = matches!(stage.sky().time, arveni::model::Time::Dawn | arveni::model::Time::Dusk);
    let ahead = stage.cams(state.shot).first().map_or(state.cam.f, |c| c.f);
    let ahead = norm([ahead[0], 0.0, ahead[2]]);
    let mut out = vec![[hand.focus, hand.fog, hand.clear, state.actors.len() as f64], [ahead[0], ahead[2], 0.0, 0.0], [0.0; 4], [0.0; 4]];
    let lands = stage.headlands();
    out.extend(lands.iter().map(|l| {
        let behind = lands.iter().filter(|o| o.dist < l.dist).count() as f64;
        let ink = if night { 0.5 } else { 0.42 } * 0.62f64.powf(behind) * (1.0 - 0.7 * hand.fog);
        if tint { [0.65 * ink, 0.8 * ink, 0.0, 0.0] } else { [ink, 0.0, 0.0, 0.0] }
    }));
    out
}
