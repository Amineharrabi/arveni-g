//! Chalk on a board that remembers what was on it.
//!  shape   - open outlines and nothing else: no light, no shadow, no area of color
//!  surface - the tooth of slate, which holds more chalk the harder a stick is pressed, and two wide wipes for every shot
//!  motion  - each pose is held for two frames, and the last three shine through where they were rubbed out
//! Whatever is left of an earlier drawing is drawn again from the stage at exactly that time, so a picture never depends on the one before.
mod board;
mod body;
mod hand;
mod place;
mod title;
mod turn;

use board::*;
use body::*;
use g_core::*;
use g_draw::*;
use g_render::{gpu::*, look::*};
use hand::*;
use place::*;
use std::{collections::{HashMap, VecDeque}, rc::Rc};
use title::*;
use turn::*;

pub const LOOK: LookInfo = LookInfo {
    name: "chalk",
    doc: "Chalk lines on a board that remembers the last poses. The best one for explaining how something works",
    motion: Motion { stiffness: 180.0, damping: 10.0, exaggerate: 1.45, hold: 2 },
    open: |gpu, stage| Ok(Box::new(Chalk::new(gpu, stage)?)),
};

/// How much of the last three poses can still be seen
const PAST: [f64; 3] = [0.3, 0.17, 0.09];

/// The lines of everybody at one moment, known by its time
type Moment = (u64, u32, Rc<Vec<Trace>>);

enum Thing { Actor(usize), Prop(usize), Plant(usize) }

struct Chalk<'a> {
    facts: Facts<'a>, out: Canvas, tooth: Canvas, board: Board,
    /// Chalk onto the picture, and rubbed out lines onto their own canvas
    chalk: Step, rub: Step, grain: Option<Step>,
    pen: Pen, past: Pen, casting: Casting,
    moments: VecDeque<Moment>, plan: Option<Plan>, words: Option<Words>, last: Option<usize>,
}

/// What goes into the facts: round crowns to draw on, and no faces, because those are drawn from their marks
const SHOW: Show = Show { crown: Crown::Lobes, loose: false, discs: false, limbs: 15, shadow: false, keep: &|_, p| !is_face(p) };

impl<'a> Chalk<'a> {
    fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Self> {
        let facts = Facts::new(gpu, stage)?;
        let (out, tooth) = (Canvas::output(gpu), Canvas::output(gpu));
        let board = Board::new(&facts, &tooth);
        let grain = Some(facts.step(Shape::Full, TOOTH, &tooth, None, &[]));
        let chalk = facts.step(Shape::Pen, CHALK, &out, Some(OVER), &[&tooth.tex, &board.under.tex]);
        let rub = facts.step(Shape::Pen, OLD, &board.old, Some(OVER), &[]);
        let casting = cast(stage, &Sticks::of(stage.sky().time).sticks, &[]);
        gpu.check()?;
        Ok(Chalk { facts, out, tooth, board, chalk, rub, grain, pen: Pen::default(), past: Pen::default(), casting, moments: VecDeque::new(), plan: None, words: None, last: None })
    }

    /// The box of sticks for this moment, and what it draws on. A place that is nothing but a color gives the slate a tint of it: a bright wall would be no board.
    fn sticks(&self, state: &State) -> Sticks {
        let (stage, own) = (self.facts.stage, Sticks::of(self.facts.stage.sky().time));
        let bright = |c: V3| (0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]).max(0.02);
        match (&state.page, stage.film().place.land.color.as_ref().and(stage.plain())) {
            (Some(p), _) => own.on(p.real),
            (None, Some(c)) => own.on(mix3(own.slate, mul(c, bright(own.slate) / bright(c)), 0.7)),
            _ => own,
        }
    }

    /// The lines of all bodies at a moment. The facts are drawn for it on the way, unless they are known already.
    fn moment(&mut self, state: &State, pose: u32) -> Res<Rc<Vec<Trace>>> {
        let chains = self.facts.chains(state, &SHOW)?;
        self.keep(state, pose, &chains)
    }
    fn keep(&mut self, state: &State, pose: u32, chains: &[Chain]) -> Res<Rc<Vec<Trace>>> {
        let view = self.facts.view;
        let mut none = Pen::default();
        let lines = Rc::new(traces(&Hand { view, map: Some(self.facts.map()?), pen: &mut none }, state, chains));
        self.moments.push_back((state.t.to_bits(), pose, lines.clone()));
        if self.moments.len() > 8 { self.moments.pop_front(); }
        Ok(lines)
    }

    /// Everything of one moment onto a board that lies ready
    fn scene(&mut self, state: &State, pose: u32) -> Res<Rc<Vec<Trace>>> {
        let (stage, sticks) = (self.facts.stage, self.sticks(state));
        self.facts.draw(state, pose, &SHOW)?;
        let chains = self.facts.chains(state, &SHOW)?;
        let lines = self.keep(state, pose, &chains)?;
        let view = self.facts.view;
        if self.plan.as_ref().is_none_or(|p| p.shot != state.shot) { self.plan = Some(Plan::new(stage, state, &view)); }
        let Some(plan) = self.plan.as_ref() else { return Ok(lines) };
        if let Some(t) = &state.title { if self.words.as_ref().is_none_or(|w| !w.fits(state, t)) { self.words = Some(Words::new(stage, state, t, view.w, view.h)); } }
        self.pen.clear();
        let mut h = Hand { view, map: Some(self.facts.map()?), pen: &mut self.pen };
        let turn = (pose / 2 % 2) as i64;
        let scene = Scene { stage, state, plan, sticks: &sticks, turn };
        let land = state.page.is_none() && stage.plain().is_none();
        let white = Way { ink: sticks.white, ..Way::default() };
        if land {
            scene.sky(&mut h);
            scene.distance(&mut h);
            scene.ground(&mut h);
            scene.trees(&mut h, &chains);
            for (i, t) in stage.trees().iter().enumerate() { zigzag(&mut h, stage, t.base, [-3.2 * t.trunk_r, 3.6 * t.trunk_r], 1.0, view.k, &Way { who: Who::Ground.code(0), seed: 40 + 2 * i as i64 + turn, ..white }); }
        }
        // Whatever is farther away is drawn first
        let mut order: Vec<(f64, Thing)> = state.actors.iter().enumerate().map(|(i, a)| (view.cam.depth(a.middle), Thing::Actor(i))).collect();
        order.extend(state.props.iter().enumerate().filter(|p| p.1.owner.is_none_or(|o| o >= state.actors.len())).map(|(j, p)| (view.cam.depth(p.p), Thing::Prop(j))));
        if land { order.extend(scene.plants(&view.cam).into_iter().map(|(z, i)| (z, Thing::Plant(i)))); }
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, thing) in order {
            let i = match thing { Thing::Actor(i) => i, Thing::Plant(i) => { scene.plant(&mut h, i); continue } Thing::Prop(j) => { prop(&mut h, &lines, stage, j, &state.props[j], &sticks, pose); continue } };
            let a = &state.actors[i];
            if a.patches.is_empty() { continue; }
            let (who, seed, large) = (Who::Actor(i).code(0), pose as i64 * 53 + i as i64 * 17, size(&a.patches, &view));
            let own = Way { ink: sticks.sticks[self.casting.actors.get(i).map_or(0, |c| c % 3)], who, seed, ..Way::default() };
            ground(&mut h, stage, a.root, &a.patches, a.scale, &Way { who: Who::Ground.code(0), seed: 70 + 2 * i as i64 + turn, ..white });
            if i == state.focus {
                construction(&mut h, a, large, &Way { alpha: 0.16, room: 4.0, ..white });
                shading(&mut h, state, i, large, &Way { alpha: 0.42, ..own });
            }
            outline(&mut h, &lines, Who::Actor(i), large, &own);
            joints(&mut h, state, i, &own);
            face(&mut h, a, &sticks, own.ink, &own);
            for (j, p) in state.props.iter().enumerate().filter(|p| p.1.owner == Some(i)) { prop(&mut h, &lines, stage, j, p, &sticks, pose); }
        }
        for (i, t) in plan.turnings.iter().enumerate() { arrow(&mut h, state, t, i as i64, &Way { seed: turn, ..white }); }
        // The words take a color that nobody has, if there is one
        let free = (0..3).find(|c| !self.casting.actors.iter().take(state.actors.len()).any(|a| a % 3 == *c)).unwrap_or(0);
        if let (Some(t), Some(w)) = (&state.title, &self.words) { w.draw(&mut h, t, &sticks, sticks.sticks[free], turn); }
        self.pen.send(self.facts.gpu);
        Ok(lines)
    }

    /// The last poses of this shot, the oldest first: how much of each is left, its number, and its lines
    fn past(&mut self, state: &State, pose: u32) -> Res<Vec<(f64, u32, Rc<Vec<Trace>>)>> {
        let stage = self.facts.stage;
        let (fps, hold) = (stage.film().fps as f64, LOOK.motion.hold);
        let start = stage.film().shots.get(state.shot).map_or(0.0, |s| s.start);
        let mut out = Vec::new();
        for (n, share) in PAST.iter().enumerate().rev() {
            let back = n as u32 + 1;
            if pose < back { continue; }
            // Exactly the time that this pose was given when it was drawn
            let then = pose - back;
            let on_beat = (pose * hold) as f64 / fps;
            let t = if (on_beat - state.t).abs() < 1e-3 { (then * hold) as f64 / fps } else { state.t - (back * hold) as f64 / fps };
            if t < start - 1e-9 { continue; }
            let known = self.moments.iter().find(|m| m.0 == t.to_bits() && m.1 == then).map(|m| m.2.clone());
            out.push((*share, then, match known { Some(l) => l, None => {
                let old = stage.at(t);
                self.facts.draw(&old, then, &SHOW)?;
                self.moment(&old, then)?
            } }));
        }
        Ok(out)
    }

    /// Draw the last poses as they were, for the finger that rubs them out. Where a body hardly moved there is nothing to see, or every line would get a halo.
    fn rubbed(&mut self, state: &State, past: &[(f64, u32, Rc<Vec<Trace>>)], now: &[Trace]) {
        let (gpu, sticks) = (self.facts.gpu, self.sticks(state));
        let view = View::new(state.cam, gpu.width as f64, gpu.height as f64);
        let cell = 14.0 * view.k;
        let key = |p: P| ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32);
        let mut near: HashMap<(i32, i32), Vec<P>> = HashMap::new();
        for q in now.iter().flat_map(|t| &t.points).filter(|q| q.seen > 0.3) { near.entry(key(q.at)).or_default().push(q.at); }
        let apart = |p: P| { let (x, y) = key(p); (-1..=1).flat_map(|i| (-1..=1).map(move |j| (x + i, y + j))).filter_map(|c| near.get(&c)).flatten().map(|q| far(*q, p)).fold(cell, f64::min) / view.k };
        self.past.clear();
        for (share, then, lines) in past {
            let left: Vec<Trace> = lines.iter().filter(|t| t.main).map(|t| Trace { points: t.points.iter().map(|q| Point { seen: q.seen * smooth(5.0, 13.0, apart(q.at)), ..*q }).collect(), ..t.clone() }).collect();
            let mut h = Hand { view, map: None, pen: &mut self.past };
            let way = |ink: V3, i: usize| Way { ink, alpha: *share, seed: *then as i64 * 53 + i as i64 * 17, ..Way::default() };
            for i in 0..state.actors.len() { outline(&mut h, &left, Who::Actor(i), 400.0, &way(sticks.sticks[self.casting.actors.get(i).map_or(0, |c| c % 3)], i)); }
            for i in 0..state.props.len() { outline(&mut h, &left, Who::Prop(i), 400.0, &way(sticks.white, i)); }
        }
        self.past.send(gpu);
    }
}

/// All lines of one body
fn outline(h: &mut Hand, lines: &[Trace], who: Who, size: f64, way: &Way) {
    let me = who.code(0) >> 16;
    for t in lines.iter().filter(|t| t.who >> 16 == me) {
        h.line(t.points.clone(), t.closed, &Way { who: t.who, seed: way.seed + t.part, least: clamp(0.05 * size, 3.0, 12.0) * if t.main { 1.0 } else { 1.35 }, ..*way });
    }
}
fn prop(h: &mut Hand, lines: &[Trace], stage: &dyn Stage, j: usize, p: &Prop, sticks: &Sticks, pose: u32) {
    let way = Way { ink: sticks.white, who: Who::Prop(j).code(0), seed: pose as i64 * 53 + j as i64 * 17 + 400, ..Way::default() };
    if p.owner.is_none() || p.mode == PropMode::Air { ground(h, stage, p.p, &p.patches, p.scale, &Way { who: Who::Ground.code(0), seed: 90 + j as i64, ..way }); }
    outline(h, lines, Who::Prop(j), size(&p.patches, &h.view), &way);
}

impl Look for Chalk<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        let (gpu, stage) = (self.facts.gpu, self.facts.stage);
        if let Some(grain) = self.grain.take() {
            self.facts.aim(state, pose);
            let mut enc = gpu.encoder();
            grain.fill(&mut self.tooth.begin(&mut enc, Some([0.0; 4])));
            gpu.queue.submit([enc.finish()]);
        }
        let fps = stage.film().fps as f64;
        let cut = (state.tau * fps).max(0.0);
        // What was on the board when the last shot ended. It stays for the whole new one.
        let before = if state.page.is_none() { state.shot.checked_sub(1).and_then(|s| stage.film().shots.get(s)) } else { None };
        if let (Some(shot), true) = (before, self.last != Some(state.shot)) {
            let frame = ((shot.start + shot.dur) * fps - 1.0).max(0.0) as u32 / LOOK.motion.hold;
            let old = stage.at((frame * LOOK.motion.hold) as f64 / fps);
            self.plan = None;
            self.scene(&old, frame)?;
            self.paint(&old, false, 99.0, true)?;
            self.plan = None;
            self.last = Some(state.shot);
        }
        let past = self.past(state, pose)?;
        let now = self.scene(state, pose)?;
        self.rubbed(state, &past, &now);
        self.paint(state, before.is_some(), cut, false)?;
        gpu.check()
    }
    fn output(&self) -> &Tex { &self.out.tex }
}
impl Chalk<'_> {
    /// The board, then everything on it. `aside` keeps the picture as what the next shot finds on its board.
    fn paint(&mut self, state: &State, last: bool, cut: f64, aside: bool) -> Res<()> {
        let (gpu, sticks) = (self.facts.gpu, self.sticks(state));
        let mut enc = gpu.encoder();
        { let mut pass = self.board.old.begin(&mut enc, Some([0.0; 4])); if !aside { self.past.draw(&mut pass, &self.rub); } }
        self.board.lay(&self.facts, &mut enc, sticks.slate, sticks.white, state, cut, last);
        let to = if aside { &self.board.last } else { &self.out };
        {
            let mut pass = to.begin(&mut enc, Some([0.0; 4]));
            self.board.same.fill(&mut pass);
            self.pen.draw(&mut pass, &self.chalk);
        }
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
}
