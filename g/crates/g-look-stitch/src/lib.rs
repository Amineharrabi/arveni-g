//! Embroidery on linen. Sky and ground are bare cloth. Direction, shine and thickness of the thread carry the form, not light, and every kind of thing has its own stitch.
//!
//! [`thread`] is the one mark everything is made of, [`sew`] knows how a needle goes through a shape, [`yarn`] is the basket. Then there is a file for each kind of thing.
//! Where a stitch lies is decided on the surface it belongs to, once, so nothing is chosen again from one pose to the next.
pub mod body;
pub mod cloth;
pub mod face;
pub mod land;
pub mod sew;
pub mod sky;
pub mod thread;
pub mod title;
pub mod tree;
pub mod yarn;

use crate::{body::fill, cloth::*, land::Pile, sew::*, thread::*, yarn::Yarn};
use g_core::*;
use g_draw::*;
use g_render::{gpu::*, look::*};
use rayon::prelude::*;
use wgpu::*;

pub const LOOK: LookInfo = LookInfo {
    name: "stitch", doc: "Embroidery: silky thread on linen, a stitch of its own for everything",
    motion: Motion { stiffness: 160.0, damping: 13.0, exaggerate: 1.1, hold: 3 }, open: |gpu, stage| Ok(Box::new(Embroidery::new(gpu, stage)?)),
};
/// No picture needs more stitches than this
pub const MOST: usize = 25_000;

/// What is decided when a shot begins, and stays
struct Plan { shot: usize, view: View, bed: land::Bed, trees: Vec<tree::Grown> }

pub struct Embroidery<'a> {
    facts: Facts<'a>, out: Canvas, small: Canvas, shrink: Step,
    linen: Step, ground: Step, organza: Step, thread: Step,
    yarn: Yarn, plan: Option<Plan>, words: Option<title::Words>,
    strands: Store, reach: Store, hangs: Store,
}

fn keep(_: Who, p: &Patch) -> bool { !matches!(p.piece, Piece::Eye(_) | Piece::Mouth) && !face::is_marking(p) }
const SHOW: Show<'static> = Show { crown: Crown::Bare, loose: false, discs: false, limbs: 0, shadow: true, keep: &keep };

impl<'a> Embroidery<'a> {
    pub fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Embroidery<'a>> {
        let facts = Facts::new(gpu, stage)?;
        let yarn = Yarn::here(stage);
        let (out, small) = (Canvas::output(gpu), Canvas::new(gpu, gpu.width.div_ceil(2), gpu.height.div_ceil(2), TextureFormat::Rg32Uint, 1));
        // The dark thread of every color and material, and the middle one below it
        let sets = yarn.sets();
        let (w, h) = (MATS as u32, sets.len() as u32 * 2);
        let dyes = gpu.texture(w, h, TextureFormat::Rgba8Unorm, TexOpts::default());
        let bytes: Vec<u8> = sets.iter().flat_map(|set| [0, 1].into_iter().flat_map(move |i| set.iter().flat_map(move |t| [t[i][0], t[i][1], t[i][2], 1.0].map(|x| (clamp01(x) * 255.0 + 0.5) as u8)))).collect();
        gpu.queue.write_texture(dyes.texture.as_image_copy(), &bytes, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        let made = Embroidery {
            shrink: facts.step(Shape::Full, Seen::PACK, &small, None, &[]),
            linen: facts.step(Shape::Full, &linen(yarn.cloth), &out, None, &[]),
            ground: facts.step(Shape::Own(&[REACH]), &ground(), &out, Some(OVER), &[&dyes]),
            organza: facts.step(Shape::Own(&[HANG]), &organza(yarn.cloth), &out, Some(OVER), &[]),
            thread: facts.step(Shape::Own(&[LAYOUT]), &thread::code(), &out, Some(OVER), &[]),
            strands: Store::new(BufferUsages::VERTEX), reach: Store::new(BufferUsages::VERTEX), hangs: Store::new(BufferUsages::VERTEX),
            plan: None, words: None, yarn, facts, out, small,
        };
        gpu.check()?;
        Ok(made)
    }

    /// Everybody and everything that was built, each with its own distance
    fn figures(&mut self, hand: &Hand, state: &State, pile: &mut Pile) -> Res<()> {
        let (k, behind) = (hand.k, hand.behind);
        let chains = self.facts.chains(state, &SHOW)?;
        let facts = &mut self.facts;
        let mut jobs: Vec<(Who, usize, &Patch, Ruler)> = Vec::new();
        for (i, a) in state.actors.iter().enumerate() { for (n, p) in a.patches.iter().enumerate() { if keep(Who::Actor(i), p) { jobs.push((Who::Actor(i), n, p, facts.ruler(state.shot, Who::Actor(i), n))); } } }
        for (i, a) in state.props.iter().enumerate() { for (n, p) in a.patches.iter().enumerate() { if keep(Who::Prop(i), p) { jobs.push((Who::Prop(i), n, p, facts.ruler(state.shot, Who::Prop(i), n))); } } }
        let yarn = &self.yarn;
        let filled: Vec<(Who, Vec<Stitch>)> = jobs.par_iter().filter(|j| !matches!(j.2.mat, Mat::Cloth | Mat::Glass)).map(|(who, n, p, ruler)| {
            let make = if matches!(p.mat, Mat::Metal | Mat::Light) { Make::Metal } else { Make::Floss };
            (*who, fill(hand, p, ruler, who.code(*n), yarn.of(p.mat, p.tint), make))
        }).collect();
        let part = |code: u32| { let (who, n) = Who::read(code); match who { Who::Actor(i) => state.actors[i].patches.get(n), Who::Prop(i) => state.props[i].patches.get(n), _ => None } };
        let sheet = |code: u32| part(code).filter(|p| matches!(p.mat, Mat::Cloth | Mat::Glass)).map(|p| yarn.of(p.mat, p.tint)[0]);
        let thick = |code: u32| part(code).map_or(f64::MAX, |p| body::thick(p, hand));
        let depth = |i: usize| hand.view.cam.depth(state.actors[i].root);
        for (me, z) in (0..state.actors.len()).map(|i| (Who::Actor(i), depth(i))).chain(state.props.iter().enumerate().map(|(i, p)| (Who::Prop(i), p.owner.filter(|_| p.mode != PropMode::Air).map_or(hand.view.cam.depth(p.p), |o| depth(o) - 0.01)))) {
            let mut all: Vec<Stitch> = filled.iter().filter(|f| f.0 == me).flat_map(|f| f.1.iter().copied()).collect();
            // Somebody small gets finer lines, or they would be all there is of him
            let tall = match me { Who::Actor(i) => len(sub(state.actors[i].top, state.actors[i].root)), Who::Prop(i) => state.props[i].scale, _ => 1.0 } * hand.view.unit(z);
            let small = clamp(0.4 + tall / (420.0 * k), 0.55, 1.0);
            let mine: Vec<&Chain> = chains.iter().filter(|c| Who::read(c.who).0 == me).collect();
            all.extend(body::blanket(hand, &mine, &sheet));
            all.extend(body::edges(hand, &mine, yarn.outline, behind.then_some(yarn.metal), small, &thick));
            if let Who::Actor(i) = me {
                let a = &state.actors[i];
                let seed = 6_000_000 + i as i64 * 100_000;
                for d in &a.discs { body::sucker(hand, d, yarn.of(d.mat, d.tint), &mut all); }
                for (n, p) in a.patches.iter().enumerate().filter(|(_, p)| face::is_marking(p)) { face::marking(hand, p, yarn.of(p.mat, p.tint)[1], seed + n as i64, &mut all); }
                let skin = a.patches.iter().find(|p| p.piece == Piece::Head).or(a.patches.first()).map_or(yarn.of(Mat::Skin, a.tint), |p| yarn.of(p.mat, p.tint));
                // The far eye first
                let mut eyes: Vec<&EyeState> = a.eyes.iter().collect();
                eyes.sort_by(|a, b| hand.view.cam.depth(b.c).total_cmp(&hand.view.cam.depth(a.c)));
                for m in &a.mouths { face::marks(hand, &eyes::mouth_marks(m), m.c, m.x, m.r, yarn, skin, seed + 9000, &mut all); }
                for e in eyes { face::marks(hand, &eyes::marks(e), e.c, e.x, e.r, yarn, skin, seed + 9100 + e.index as i64, &mut all); }
            }
            pile.extend(all.into_iter().map(|s| (z, s)));
        }
        Ok(())
    }
}

impl Look for Embroidery<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        let (gpu, stage) = (self.facts.gpu, self.facts.stage);
        self.facts.draw(state, pose, &SHOW)?;
        let mut enc = gpu.encoder();
        self.shrink.fill(&mut self.small.begin(&mut enc, Some([0.0; 4])));
        gpu.queue.submit([enc.finish()]);
        let seen = Seen { w: self.small.tex.texture.width() as usize, h: self.small.tex.texture.height() as usize, a: read(gpu, &self.small.tex)? };
        if self.plan.as_ref().is_none_or(|p| p.shot != state.shot) {
            let first = stage.at(stage.film().shots.get(state.shot).map_or(0.0, |s| s.start));
            let first = if first.shot == state.shot { first } else { state.clone() };
            let view = View::new(first.cam, gpu.width as f64, gpu.height as f64);
            self.plan = Some(Plan { shot: state.shot, view, bed: land::Bed::new(stage, &first, &view), trees: tree::Grown::all(&self.facts, &first) });
        }
        let page = state.page.is_some();
        let bare = page || stage.plain().is_some();
        let view = self.facts.view;
        let hand = Hand { view, seen: &seen, key: stage.sky().key, pose: pose as i64, k: view.k, behind: stage.sky().behind && !bare };

        let mut pile: Pile = Vec::new();
        self.figures(&hand, state, &mut pile)?;
        let (yarn, Some(plan)) = (&self.yarn, &self.plan) else { return Ok(()) };
        land::darning(&hand, &plan.bed, yarn, &mut pile);
        let mut far = Vec::new();
        if !bare {
            far = sky::sew(&hand, &self.facts, &plan.view, yarn);
            land::crests(&hand, &self.facts, yarn, &mut pile);
            land::folds(&hand, stage, &plan.bed, yarn, &mut pile);
            land::growth(&hand, stage, state, &plan.bed, yarn, &mut pile);
            let trees: Vec<(f64, Vec<Stitch>)> = {
                let limbs: Vec<Vec<Patch>> = (0..plan.trees.len()).map(|i| self.facts.limbs(state, i, tree::LIMBS)).collect();
                plan.trees.par_iter().zip(limbs).enumerate().map(|(i, (g, limbs))| (view.cam.depth(stage.trees()[i].base), tree::sew(&hand, stage, state, i, g, limbs, yarn))).collect()
            };
            for (z, t) in trees { pile.extend(t.into_iter().map(|s| (z, s))); }
            tree::loose(&hand, state, yarn, &mut pile);
        }
        let mut last = Vec::new();
        if let Some(title) = state.title.as_ref().filter(|_| !page) {
            if self.words.as_ref().is_none_or(|w| !w.fits(state, title)) { self.words = Some(title::Words::new(stage, state, title)); }
            if let Some(w) = &self.words { last = w.sew(&hand, title, yarn); }
        }
        // Far ones first. Those at one place stay in the order in which they were sewn.
        pile.retain(|s| s.0.is_finite() && s.1.sound());
        pile.sort_by(|a, b| b.0.total_cmp(&a.0));

        let fog = if bare { vec![] } else { sheets(stage.film().place.fog, state.clear) };
        let hung: Vec<_> = fog.iter().map(|d| sheet(stage, &view, *d)).collect();
        let mut strands: Vec<Strand> = far.iter().filter(|s| s.sound()).map(Strand::of).collect();
        let mut ends = vec![strands.len() as u32];
        let mut from = 0;
        for (d, (hem, _)) in fog.iter().zip(&hung) {
            let to = pile.partition_point(|s| s.0 >= *d);
            strands.extend(pile[from..to].iter().map(|s| Strand::of(&s.1)));
            ends.push(strands.len() as u32);
            // The hem lies on the sheet, so it belongs to what comes next
            running(&Path::new(hem.iter().map(|p| [p[0], p[1] - 6.0 * hand.k]).collect()), 12.0 * hand.k, 8.0 * hand.k, 2.4 * hand.k, yarn.cream, 7_000_000, |s, id| if let Some(s) = hand.clip(s, |p, _| seen.at(p).is_none_or(|s| s.who == 0 || s.far > *d)) { strands.push(Strand::of(&hand.alive(s, id))); });
            from = to;
        }
        strands.extend(pile[from..].iter().map(|s| &s.1).chain(last.iter().filter(|s| s.sound())).map(Strand::of));
        ends.push(strands.len() as u32);
        let bounds: Vec<f64> = std::iter::once(1e9).chain(fog.iter().copied()).chain([0.0]).collect();
        let reach: Vec<Reach> = bounds.windows(2).map(|w| Reach { from: w[1] as f32, to: w[0] as f32 }).collect();
        let hangs: Vec<Hang> = hung.iter().flat_map(|h| h.1.iter().copied()).collect();
        let (strands, reach, sheets) = (self.strands.set(gpu, &strands), self.reach.set(gpu, &reach), self.hangs.set(gpu, &hangs));

        let mut enc = gpu.encoder();
        {
            let mut pass = self.out.begin(&mut enc, Some([0.0; 4]));
            self.linen.fill(&mut pass);
            let sew = |pass: &mut RenderPass, a: u32, b: u32| if let Some(s) = strands.filter(|_| b > a) { self.thread.on(pass); pass.set_vertex_buffer(0, s.slice(..)); pass.draw(0..POINTS, a..b); };
            sew(&mut pass, 0, ends[0]);
            let mut hung_at = 0;
            for i in 0..bounds.len() - 1 {
                if let (Some(h), Some((_, s))) = (sheets, i.checked_sub(1).and_then(|i| hung.get(i))) { self.organza.on(&mut pass); pass.set_vertex_buffer(0, h.slice(..)); pass.draw(hung_at..hung_at + s.len() as u32, 0..1); hung_at += s.len() as u32; }
                if let Some(r) = reach { self.ground.on(&mut pass); pass.set_vertex_buffer(0, r.slice(..)); pass.draw(0..3, i as u32..i as u32 + 1); }
                sew(&mut pass, ends[i], ends[i + 1]);
            }
        }
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
    fn output(&self) -> &Tex { &self.out.tex }
}
