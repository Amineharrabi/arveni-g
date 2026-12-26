//! Cut paper under a lamp, moved by hand.
//!  shape   - everything is a flat sheet with a scissor or torn edge
//!  surface - fibre, thickness, stacked shadows
//!  motion  - each pose is held for three frames, and no piece goes back exactly where it was
mod body;
#[cfg(test)]
mod check;
mod fibre;
mod land;
mod paints;
mod place;
mod stack;
mod table;
mod title;
mod tree;
mod view;

use arveni::model::Species;
use g_core::*;
use g_render::gpu::{Gpu, Res, Tex};
use g_render::look::{Look, LookInfo};
use paints::Paints;
use place::Scene;
use table::Table;
use title::Words;
use view::{Plan, View};

pub const LOOK: LookInfo = LookInfo {
    name: "paper",
    doc: "Cut paper under a lamp, moved by hand: fibre, lit edges, stacked shadows, and each pose held for three frames",
    motion: Motion { stiffness: 190.0, damping: 11.0, exaggerate: 1.15, hold: 3 },
    open: |gpu, stage| Ok(Box::new(Paper::new(gpu, stage)?)),
};

struct Paper<'a> { stage: &'a dyn Stage, table: Table<'a>, paints: Paints, plan: Option<(usize, Plan)>, words: Option<Words> }

/// What stands on the ground, back to front
enum Thing { Row(usize), Mist(usize), Tree(usize), Actor(usize), Prop(usize), Loose(bool), Title }

impl<'a> Paper<'a> {
    fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Self> {
        let mut paints = Paints::here(stage);
        if paints.lightbox {
            // At night the lamp hangs behind the moon, wherever the film starts looking for it
            let l = stage.sky().light;
            if let Some(cam) = stage.cams(0).first() {
                let q = cam.project(add(cam.eye, mul(l, 1000.0)));
                if q[2] > 0.0 { paints.lamp.at = [clamp(q[0] * 0.5 + 0.5, 0.12, 0.88), clamp(0.5 - q[1] * 0.5, 0.08, 0.45)]; }
            }
        }
        if stage.trees().iter().any(|t| t.species == Species::Pine) {
            let cast: Vec<_> = stage.at(0.0).actors.iter().map(|a| (a.tint, stage.tints().get(a.tint as usize).and_then(|t| t.skin).unwrap_or(body::CORAL))).collect();
            paints.make_room(&cast);
        }
        Ok(Paper { stage, table: Table::new(gpu)?, paints, plan: None, words: None })
    }
}

impl Look for Paper<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        let st = &mut self.table.stack;
        st.clear(pose);
        let plan = match self.plan.take() { Some((shot, p)) if shot == state.shot => p, _ => Plan::new(self.stage, state, st.w, st.h) };
        let view = View::new(state.cam, st.w, st.h);
        // A place that is nothing is bare, like a page
        let bare = state.page.as_ref().map(|p| p.color).or_else(|| self.stage.plain());
        // A green hill in clear air has always been without them: its strips are too narrow for a long shadow
        let flat = self.paints.soil.is_some() || self.paints.behind;
        let shadows = if flat && state.page.is_none() { land::thrown(self.stage, state) } else { Vec::new() };
        let scene = Scene { stage: self.stage, paints: &self.paints, view, plan: &plan, state, shadows: &shadows };
        if let (Some(c), None) = (bare, &state.page) { scene.nowhere(st, c); }
        if bare.is_none() { scene.sky(st); scene.distance(st); }
        if let Some(t) = &state.title { if self.words.as_ref().is_none_or(|w| !w.fits(state, t)) { self.words = Some(Words::new(self.stage, state, t)); } }
        let title = |st: &mut stack::Stack| if let (Some(t), Some(w)) = (&state.title, &self.words) { scene.title(st, t, w); };

        let mut things: Vec<(f64, Thing)> = plan.rows.iter().enumerate().filter(|_| bare.is_none()).map(|(i, r)| (r.d, Thing::Row(i))).collect();
        things.extend(plan.mist.iter().enumerate().filter(|_| bare.is_none()).filter_map(|(i, m)| m.row.map(|_| (m.d + 1e-3, Thing::Mist(i)))));
        things.extend(self.stage.trees().iter().enumerate().map(|(i, t)| (plan.along(t.base), Thing::Tree(i))));
        // A body stands on the strip under its nearest foot, so no strip ever cuts through its legs
        let feet: Vec<f64> = state.actors.iter().enumerate().map(|(i, a)| plan.cue(i, state.t).map_or_else(|| plan.feet(self.stage, a)[0], |c| c.stand) - 0.01).collect();
        things.extend(feet.iter().enumerate().map(|(i, d)| (*d, Thing::Actor(i))));
        for (i, h) in state.props.iter().enumerate() {
            if h.owner.is_some_and(|o| o < state.actors.len()) && h.mode != PropMode::Air { continue; }
            // A prop that has just left a head is still in front of it
            let d = plan.along(h.p);
            let near = state.actors.iter().zip(&feet).filter(|(a, _)| (plan.along(a.root)..plan.along(a.root) + 1.4 * a.scale).contains(&d)).map(|q| *q.1).fold(d, f64::min);
            things.push((if near < d { near - 1e-4 } else { d }, Thing::Prop(i)));
        }
        // A title hangs in the sky, unless leaves would hide it there
        match (&state.title, &self.words) { (Some(_), Some(w)) if w.depth() < 40.0 => things.push((w.depth(), Thing::Title)), (Some(_), _) => title(st), _ => {} }
        let subject = state.actors.get(state.focus);
        let (mine, d) = (subject.map_or(plan.focus, |a| state.cam.depth(a.middle)), feet.get(state.focus).copied().unwrap_or(plan.focus));
        if !state.loose.is_empty() { things.push((d + 1e-3, Thing::Loose(false))); things.push((d - 2e-3, Thing::Loose(true))); }
        things.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, thing) in things {
            match thing {
                Thing::Row(i) => scene.strip(st, i),
                Thing::Mist(i) => scene.mist(st, &plan.mist[i]),
                Thing::Tree(i) => scene.tree(st, i),
                Thing::Actor(i) => scene.creature(st, i),
                Thing::Prop(i) => scene.flying(st, i),
                Thing::Title => title(st),
                Thing::Loose(front) => scene.loose(st, front, mine),
            }
        }
        let p = &self.paints;
        let mut lamp = p.lamp;
        // From behind, the lamp stands where the sun is when the shot begins
        if p.behind && bare.is_none() {
            let q = plan.open.cam.project(add(plan.open.cam.eye, mul(self.stage.sky().light, 1000.0)));
            if q[2] > 0.0 { lamp.at = [clamp(q[0] * 0.5 + 0.5, 0.1, 0.9), clamp(0.5 - q[1] * 0.5, 0.05, 0.6)]; }
        }
        self.plan = Some((state.shot, plan));
        self.table.shoot(&lamp, p.torn, p.glow, p.dim, bare)
    }
    fn output(&self) -> &Tex { &self.table.output }
}
