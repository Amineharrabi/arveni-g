//! The world engine: a checked film in, everything that exists at any moment out.
//! It never knows which look will draw it.
mod acting;
mod arms;
mod dye;
mod face;
mod flesh;
mod layout;
mod loose;
mod machine;
mod made;
mod moves;
mod ride;
mod sheet;
mod shoot;
mod solid;
mod stand;
mod story;
mod veer;
mod walk;

use acting::*;
use arveni::model::{Film, Frame, Kind, Time};
use dye::Colors;
use face::Mood;
use flesh::*;
use g_core::*;
use g_place::{Land, Wind};
use machine::{Machine, Motion3};
use made::{Creature, Poise};
use arms::{Reach, Skull};
use loose::{Loose, PropPose};
use rayon::prelude::*;
use solid::Frame as Axes;
use story::*;

pub struct World {
    film: Film, land: Land, wind: Wind, motion: Motion,
    trees: Vec<Tree>, tree_names: Vec<String>, players: Vec<Player>, props: Vec<Loose>, tints: Vec<Tint>,
    /// Full height of each player, stalks and all, with room for a prop
    highs: Vec<f64>,
    story: Story, plans: Vec<shoot::Plan>, banners: Vec<Vec<shoot::Banner>>, cams: Vec<Vec<Cam>>, eyes: Vec<Vec<V3>>,
    /// By shot, then by actor
    springs: Vec<Vec<Springs>>,
    /// A flat page instead of a landscape, and how much of it each solid thing takes
    page: Option<g_page::Layout>, bodies: Vec<(String, [f64; 4])>,
    /// Which shots got another frame than they asked for, and why
    notes: Vec<String>,
}

/// Where a body carries itself right now, before it is given flesh
enum Frame3 { Armed(Skull), Made(Poise, Flesh), Built(Axes, Flesh) }

/// Build the world and rehearse every shot. `motion` is the look's temperament.
pub fn build(mut film: Film, motion: Motion) -> World {
    let page = g_page::Layout::new(&film);
    if page.is_some() { sheet::even(&mut film); }
    let land = if page.is_some() { Land::flat(&film, vec![]) } else { Land::new(&film) };
    let wind = Wind::new(&film);
    let things = &film.place.things;
    let grown: Vec<_> = things.iter().filter(|t| matches!(t.kind, Kind::Tree { .. })).collect();
    let tree_names: Vec<String> = grown.iter().map(|t| t.name.clone()).collect();
    let mut trees: Vec<Tree> = grown.par_iter().map(|t| g_place::grow(&film, t, [0.0; 3])).collect();

    let mut colors = Colors::new(film.place.sky.time);
    let (mut players, mut highs, mut props) = (Vec::new(), Vec::new(), Vec::new());
    for t in things { match &t.kind {
        Kind::Made { make } => if let Some(plan) = film.make(make).filter(|m| m.loose() && page.is_none()) {
            props.push(Loose::new(&film, &t.name, plan, &mut colors));
        } else if let Some(plan) = film.make(make).filter(|m| m.built) {
            let m = Machine::new(&film, plan, &mut colors);
            let ([w, tall, l], [_, ahead]) = (m.size(), m.ends());
            players.push(Player { name: t.name.clone(), s: (tall / 1.06).max(0.1), tint: m.tint, body: None, made: None, grown: None, built: Some(m), hops: false, r: 0.25 * (w + l), ahead, tall, face: 0.5 * tall, head: 0.2 * w.min(l), brow: 0.0, front: ahead, home: [0.0; 3] });
            highs.push(tall);
        } else if let Some(plan) = film.make(make) {
            let (mut body, m) = Creature::new(plan, &mut colors);
            if let Some(b) = body.armed.take() {
                let (s, high) = (b.s, b.high);
                // Halfway between how wide the body is and how wide it stands
                let r = (0.5 * (b.wide + 0.135) + 0.5 * (b.stance() + 0.14)) * s;
                let bare = body.bare();
                highs.push(((1.5 + high) * s).max(if bare { 0.0 } else { m.high + 0.1 * s }));
                players.push(Player { name: t.name.clone(), s, tint: body.tint, made: None, grown: (!bare).then_some(body), built: None, hops: false, r, ahead: (b.wide - 0.065) * s, tall: (1.155 + high) * s, face: (0.67 + high) * s, head: b.head * s, brow: -0.13 * s, front: (b.wide + 0.115) * s, home: [0.0; 3], body: Some(b) });
                continue;
            }
            players.push(Player { name: t.name.clone(), s: (m.high / 1.06).max(0.1), tint: body.tint, body: None, made: Some(body), grown: None, built: None, hops: plan.moves == arveni::model::Moves::Hops, r: m.r, ahead: m.ahead, tall: m.tall, face: m.face, head: m.head, brow: m.brow, front: m.front, home: [0.0; 3] });
            highs.push(m.high.max(m.tall + 0.25 * m.head / 0.3));
        },
        Kind::Tree { .. } | Kind::Text { .. } | Kind::Rule { .. } | Kind::Panel { .. } => {}
    } }
    let ground = |x: f64, z: f64| land.footing(x, z);
    if page.is_none() { cast(&film, &mut players, &mut trees, &tree_names, &ground, land.ground, &mut props); }
    // Turn shells so the pointed side is the one people see
    for i in 0..players.len() {
        let others: Vec<f64> = (0..players.len()).filter(|j| *j != i).map(|j| players[j].home[0] - players[i].home[0]).collect();
        let right = others.iter().copied().min_by(|a, b| a.abs().total_cmp(&b.abs())).map_or(players[i].home[0] <= 1.5, |d| d >= 0.0);
        if let Some(m) = &mut players[i].made { m.apex = if right { -1.0 } else { 1.0 }; }
    }

    let mut w = World { land, wind, motion, trees, tree_names, players, props, tints: colors.sets, highs, story: Story::default(), plans: vec![], banners: vec![], cams: vec![], eyes: vec![], springs: vec![], film, page, bodies: vec![], notes: vec![] };
    if w.page.is_some() { w.settle(); } else { w.rehearse(); }
    w
}

impl World {
    fn rehearse(&mut self) {
        let n = self.film.shots.len();
        let story = self.with_cast(|c| Story::rehearse(c));
        self.story = story;
        if self.page.is_some() { self.watch(n); return; }
        let all: Vec<usize> = (0..n).collect();
        let mut sizes = vec![vec![]; n];
        self.plan(&all, &sizes);
        (self.cams, self.eyes, self.springs) = (vec![vec![]; n], vec![vec![]; n], (0..n).map(|_| vec![]).collect());
        self.shoot(&all);
        // Some frames need the real size of a body, and that is there only once somebody has looked at it
        let exact: Vec<usize> = (0..n).filter(|i| self.plans[*i].stands_apart()).collect();
        for i in &exact { sizes[*i] = self.measure(*i); }
        self.plan(&exact, &sizes);
        self.shoot(&exact);
        // From where the cameras stand, leaves may hide a prop that flies by
        let veers: Vec<Vec<veer::Veer>> = (0..self.props.len()).into_par_iter().map(|h| self.story.stretches(h, self.film.dur).iter().filter_map(|air| self.with_cast(|c| veer::veer(c, &self.story, h, air, &|t| { let i = self.shot_at(t); (i, self.camera(i, t)) }))).collect()).collect();
        if veers.iter().any(|v| !v.is_empty()) {
            self.story.veers = veers;
            self.plan(&all, &sizes);
            self.shoot(&all);
        }
        // Now that everybody can be seen, some cameras turn out to stand too close
        let far: Vec<(usize, Vec<f64>)> = (0..n).filter_map(|i| Some((i, self.too_close(i)?))).collect();
        for (i, far) in &far { self.plans[*i].far.clone_from(far); }
        self.shoot(&far.iter().map(|f| f.0).collect::<Vec<_>>());
        self.banners = self.with_cast(|c| (0..n).map(|i| shoot::banners(c, &self.story, &self.highs, i, &self.cams[i], self.land.sky.light)).collect());
    }
    /// Where the cameras of these shots stand. A frame that makes no sense for what is in front of it gives way to one that does.
    fn plan(&mut self, shots: &[usize], sizes: &[Vec<[f64; 2]>]) {
        for i in shots {
            let new = |w: &World| w.with_cast(|c| shoot::Plan::new(c, &w.story, &w.highs, sizes[*i].clone(), *i, w.land.sky.light));
            let mut plan = new(self);
            // Nothing gives way before its bodies have been measured
            if let Some((frame, why)) = plan.instead.take().filter(|_| !sizes[*i].is_empty()) {
                let shot = &mut self.film.shots[*i];
                if let Some(past) = shot.camera.past.take() { if !shot.camera.on.contains(&past) { shot.camera.on.push(past); } }
                shot.camera.frame = frame;
                self.notes.push(format!("shot {}: {why}", shot.name));
                plan = new(self);
            }
            if *i < self.plans.len() { self.plans[*i] = plan; } else { self.plans.push(plan); }
        }
    }
    /// What the script can't know: a frame that had to give way to another
    pub fn notes(&self) -> &[String] { &self.notes }
    /// Height above the feet and half the width, as this shot's camera sees them, of everybody on stage. What is nearer to the lens than the feet
    /// looks wider, and counts as wide as it looks. Worn things count, arms only as far as they stay near.
    fn measure(&self, shot: usize) -> Vec<[f64; 2]> {
        let s = &self.film.shots[shot];
        let all: Vec<Vec<[f64; 2]>> = (0..7).into_par_iter().map(|k| {
            let t = s.start + (s.dur - 1e-3) * k as f64 / 6.0;
            let cam = self.camera(shot, t);
            let (actors, props) = self.with_scenery(|sc| self.perform(sc, shot, t, &cam));
            actors.iter().enumerate().map(|(a, me)| {
                let low = self.players[a].built.as_ref().map_or(0.0, |m| m.low());
                let near = me.patches.iter().flat_map(|p| p.p.iter().take(if matches!(p.piece, Piece::Arm(_)) { p.p.len() * 6 / 10 } else { p.p.len() }));
                let worn = props.iter().filter(|h| h.owner == Some(a) && h.mode == PropMode::Worn).flat_map(|h| h.patches.iter().flat_map(|p| &p.p));
                let deep = |p: V3| dot(sub(p, cam.eye), cam.f);
                near.chain(worn).fold([0.05f64, 0.05], |m, q| [m[0].max(q[1] - me.root[1] - low), m[1].max(dot(sub(*q, me.root), cam.r).abs() * clamp(deep(me.root) / deep(*q).max(1e-6), 1.0, 1.6))])
            }).collect()
        }).collect();
        (0..self.players.len()).map(|a| all.iter().fold([0.05f64, 0.05], |m, v| [m[0].max(v[a][0]), m[1].max(v[a][1])])).collect()
    }
    /// A lens in the grass looks along a path that is mown just low enough to show whoever stands at its end: 1 as it grew, near 0 cut
    fn sight(&self, state: &State, x: f64, z: f64) -> f64 {
        // From afar nobody misses the feet, but somebody smaller than the grass would be gone
        let cover = match state.frame { Frame::Low | Frame::Long | Frame::Over => 0.12, Frame::Tiny => 0.35, _ => return 1.0 };
        let (eye, grass) = (state.cam.eye, stand::grass(&self.film));
        if grass == 0.0 { return 1.0; }
        let named = &self.film.shots[state.shot].camera.on;
        state.actors.iter().filter(|a| named.contains(&a.name)).fold(1.0, |k, a| {
            let (way, p) = (flat(sub(a.root, eye)), [x - eye[0], 0.0, z - eye[2]]);
            let long = len(way).max(1e-6);
            let (along, aside) = (dot(p, way) / long, (p[0] * way[2] - p[2] * way[0]).abs() / long);
            let u = along / long;
            if u <= 0.0 || u > 1.05 { return k; }
            // Higher than this, a blade covers too much
            let line = mix(eye[1], a.root[1] + cover * (a.top[1] - a.root[1]), u) - self.land.height(x, z);
            let over = 1.0 - clamp(line / grass, 0.12, 1.0);
            k * (1.0 - over * smooth(1.35, 0.8, aside / (u * 0.6 * a.scale + 0.05)))
        })
    }
    /// Run the cameras of these shots, and everything that swings while it is watched
    fn shoot(&mut self, shots: &[usize]) {
        let seen: Vec<(Vec<Cam>, Vec<V3>)> = shots.par_iter().map(|i| {
            let s = &self.film.shots[*i];
            ((0..24).map(|k| self.camera(*i, s.start + k as f64 / 23.0 * s.dur)).collect(), (0..=(s.dur * EYE_RATE).ceil() as usize + 1).map(|k| self.camera(*i, s.start + k as f64 / EYE_RATE).eye).collect())
        }).collect();
        for (i, (cams, eyes)) in shots.iter().zip(seen) { (self.cams[*i], self.eyes[*i]) = (cams, eyes); }
        let jobs: Vec<(usize, usize)> = shots.iter().flat_map(|i| (0..self.players.len()).map(move |a| (*i, a))).collect();
        let mut done: Vec<Springs> = jobs.par_iter().map(|(i, a)| self.with_scenery(|s| Springs::rehearse(s, *a, *i, &self.motion))).collect();
        for i in shots { self.springs[*i] = done.drain(..self.players.len()).collect(); }
    }
    /// A camera that names two holds both, whole, props included. How far does it have to step back for that? `None` if it is fine where it is.
    fn too_close(&self, shot: usize) -> Option<Vec<f64>> {
        let (plan, s) = (&self.plans[shot], &self.film.shots[shot]);
        let (who, loose) = plan.named()?;
        // One that jumps only has to keep its body in the picture
        let one = who.len() + loose.len() == 1;
        let edge = if one && !plan.stands_apart() { 1.0 } else { 0.95 };
        let far: Vec<f64> = (0..=(s.dur * shoot::FAR_RATE).ceil() as usize).into_par_iter().map(|k| {
            let t = (s.start + k as f64 / shoot::FAR_RATE).min(s.start + s.dur - 1e-3);
            let (actors, props) = self.with_scenery(|sc| self.perform(sc, shot, t, &self.camera(shot, t)));
            // How far out each point may be: to the side, up and down
            let mut points: Vec<(V3, [f64; 3])> = Vec::new();
            for a in &who {
                let me = &actors[*a];
                let half = 0.5 * (me.top[1] - me.root[1]);
                for p in &me.patches { for (i, q) in p.p.iter().enumerate().step_by(2) {
                    // Arms may come to the edge, and the tips of those that lie in the grass may leave the picture. Waving ones may not.
                    if !matches!(p.piece, Piece::Arm(_)) { points.push((*q, [edge, edge, 1.0])); }
                    else if !one && i / p.nu <= p.nv * 7 / 10 || !one && q[1] - me.root[1] > half { points.push((*q, [1.0, 0.98, 1.06])); }
                } }
            }
            for (h, prop) in props.iter().enumerate() {
                if loose.contains(&h) || !one && self.with_cast(|c| self.story.carrier(c, h, shot, t)).is_some_and(|a| who.contains(&a)) { points.extend(prop.patches.iter().flat_map(|p| &p.p).map(|q| (*q, [0.95, 0.95, 1.0]))); }
            }
            let whole = |far: f64| {
                let cam = self.with_cast(|c| plan.from(c, &self.story, &self.highs, shot, t, far));
                points.iter().all(|(p, most)| { let q = cam.project(*p); q[2] > 0.0 && q[0].abs() <= most[0] && q[1] <= most[1] && q[1] >= -most[2] })
            };
            if whole(1.0) { return 1.0; }
            let (mut lo, mut hi) = (1.0, 3.0);
            for _ in 0..12 { let m = (lo + hi) / 2.0; if whole(m) { hi = m; } else { lo = m; } }
            hi
        }).collect();
        far.iter().any(|f| *f > 1.0).then_some(far)
    }
    fn with_cast<R>(&self, f: impl FnOnce(&Cast) -> R) -> R {
        let (ground, surface) = (|x: f64, z: f64| self.land.footing(x, z), |x: f64, z: f64| self.land.height(x, z));
        f(&Cast { film: &self.film, ground: &ground, surface: &surface, wind: &self.wind, trees: &self.trees, tree_names: &self.tree_names, players: &self.players, props: &self.props })
    }
    fn with_scenery<R>(&self, f: impl FnOnce(&Scenery) -> R) -> R {
        self.with_cast(|c| f(&Scenery { c, story: &self.story, eyes: &self.eyes, light: self.land.sky.light }))
    }
    fn camera(&self, shot: usize, t: f64) -> Cam {
        if self.page.is_some() { return sheet::camera(&self.film); }
        self.with_cast(|c| self.plans[shot].at(c, &self.story, &self.highs, shot, t))
    }
    fn shot_at(&self, t: f64) -> usize { self.film.shots.iter().rposition(|s| t >= s.start - 1e-6).unwrap_or(0) }

    fn perform(&self, s: &Scenery, shot: usize, t: f64, cam: &Cam) -> (Vec<Actor>, Vec<Prop>) {
        let (c, ground) = (s.c, s.c.ground);
        let gust = self.wind.strength(t);
        let n = self.players.len();
        // Bodies first, then props that sit on them, then arms that hold the props and eyes that follow them
        let poses: Vec<Pose> = (0..n).map(|a| { let p = s.pose(a, shot, t); if let Some(r) = &self.story.scenes[shot].tracks[a].ride { let q = r.at(t); Pose { root: q.p, yaw: q.yaw, turn: 0.0, ..p } } else { self.springs[shot][a].turned(p, t) } }).collect();
        let lags: Vec<[V3; 3]> = (0..n).map(|a| self.springs[shot][a].at(t)).collect();
        let frames: Vec<Frame3> = (0..n).map(|a| match &self.players[a].made {
            None if self.players[a].built.is_some() => {
                let (Some(m), Some(ride)) = (&self.players[a].built, &self.story.scenes[shot].tracks[a].ride) else { return Frame3::Built(Axes::HOME, Flesh::default()) };
                ride.motion(t, |now| { let now = Motion3 { gust, ..now }; Frame3::Built(now.root, m.body(&now)) })
            }
            None => {
                let Some(b) = &self.players[a].body else { return Frame3::Built(Axes::HOME, Flesh::default()) };
                Frame3::Armed(skull(&poses[a], lags[a][0], b, self.wind.dir, gust, t, a))
            }
            Some(body) => {
                let p = poise(&poses[a], lags[a], self.players[a].tall, self.wind.dir, gust, t, a, self.story.covered(a, shot, t));
                let (p, flesh) = body.set_down(p, ground);
                Frame3::Made(p, flesh)
            }
        }).collect();
        let crown = |a: usize| -> Crown {
            let (me, p) = (&self.players[a], &poses[a]);
            // A prop may fly up from its head, but it hardly sinks into it
            let bob = lags[a][0][1] / me.s;
            let high = if me.hops { 0.13 } else { 0.3 }; // at every hop only a little
            let bob = me.s * if bob < 0.0 { 0.05 * (bob / 0.05).tanh() } else { high * (bob / high).tanh() };
            match &frames[a] {
                Frame3::Armed(h) => {
                    let f = axes(h.yaw).0;
                    let top = me.body.as_ref().map_or(0.955, |b| b.crown());
                    Crown { p: add(h.neck, add(mul(h.up, top * h.s * h.squash), mul(f, -0.13 * h.s))), up: h.up, r: me.head, dome: 3.0 * me.head, sunk: 0.25 * me.head, yaw: h.yaw, root: p.root, s: h.s, bob }
                }
                Frame3::Built(f, _) => Crown { p: mad(f.p, f.y, me.built.as_ref().map_or(me.tall, |m| m.low() + m.size()[1])), up: f.y, r: me.head, dome: me.head, sunk: 0.0, yaw: p.yaw, root: p.root, s: me.s, bob: 0.0 },
                Frame3::Made(q, flesh) => {
                    let (at, up) = me.made.as_ref().map_or((p.root, Y), |m| m.crown(flesh, q));
                    Crown { p: at, up, r: me.head, dome: me.head, sunk: 0.2 * me.head, yaw: p.yaw + p.turn, root: p.root, s: me.s, bob }
                }
            }
        };
        let mut arms: Vec<Vec<Reach>> = vec![Vec::new(); n];
        let props: Vec<PropPose> = (0..self.props.len()).map(|h| {
            let (pose, holding) = self.story.prop(c, h, shot, t, &crown);
            for (a, r) in holding { arms[a].push(r); }
            pose
        }).collect();
        let faces: Vec<V3> = frames.iter().zip(&self.players).zip(&poses).map(|((f, me), p)| match f {
            Frame3::Armed(h) => add(h.neck, mul(h.up, 0.47 * h.s)),
            Frame3::Built(q, _) => mad(q.p, q.y, me.built.as_ref().map_or(0.0, |m| m.low() + 0.5 * m.size()[1])),
            Frame3::Made(q, _) => add(add(p.root, [0.0, me.face * q.squash, 0.0]), mul(axes(p.yaw).0, me.ahead * 0.8)),
        }).collect();
        let actors = frames.into_iter().enumerate().map(|(a, frame)| {
            let (me, p) = (&self.players[a], &poses[a]);
            let find = |l: Look| match l {
                Look::Viewer => add(cam.eye, [0.0, 0.4, 0.0]),
                Look::Prop(h) => add(props[h].p, mul(props[h].up, self.props[h].heart())),
                Look::Actor(b) => faces[b],
                other => s.spot(other, p.root, shot, t),
            };
            // Never right on a cut, and never while a prop changes heads: that is the moment to see faces
            let busy = self.story.beats[a].iter().any(|b| matches!(b.act, Do::Give { land, .. } | Do::Receive { land, .. } if t > b.t && t < land + 0.9));
            let since = |by: f64| s.gaze(&Pose { look_t: p.look_t - by, ..*p }, a, t - by, &find, faces[a]);
            // Wide in the dark, and for whatever is loose and could be caught
            let dark = match self.film.place.sky.time { Time::Day => 0.0, Time::Dawn | Time::Dusk => 0.38, Time::Night => 0.93 };
            let mood = Mood {
                gaze: since(0.0), late: since(0.08), lid: p.lid - 0.25 * p.startle, sleep: p.sleep, smile: p.smile, startle: p.startle, mouth: p.mouth,
                blinks: (p.lid < 0.4 && p.startle <= 0.4 && t - self.film.shots[shot].start > 0.4 && !busy).then_some(a),
                wide: clamp01(dark + if matches!(p.look, Look::Prop(_)) { 0.52 * smooth(0.0, 0.3, p.look_t) } else { 0.0 }),
                key: self.land.sky.key, view: cam.eye, lens: cam.s * self.film.size[1] as f64 / 2.0, t,
            };
            let (f, x) = axes(p.yaw + p.turn);
            let (flesh, top, middle, up) = match frame {
                Frame3::Armed(h) => {
                    let Some(b) = &me.body else { unreachable!("only a body with arms is held like one") };
                    arms[a].extend(wave(&self.story.beats[a], shot, t, b, &h));
                    let feet = arms::plant(b, p, h.neck, t, ground, |k| if p.sit > 0.0 { self.springs[shot][a].turned(*p, walk::late(k, t)).yaw } else { p.yaw }, self.springs[shot][a].steps.as_ref());
                    let body = b.body(&h, me.tint);
                    // What else grows on it, and whatever face that has
                    let mut flesh = match &me.grown {
                        Some(m) => {
                            let q = Poise { up: h.up, yaw: h.yaw, turn: 0.0, squash: h.squash, ..poise(p, lags[a], me.tall, self.wind.dir, gust, t, a, self.story.covered(a, shot, t)) };
                            let mut flesh = m.grow(Some(body), &q, ground);
                            m.face(&mut flesh, &q, &mood);
                            flesh
                        }
                        None => Flesh { patches: vec![body], ..Flesh::default() },
                    };
                    let (top, middle) = b.dress(&mut flesh, me.tint, &h, &feet, &arms[a], &mood, ground);
                    (flesh, top, middle, h.up)
                }
                Frame3::Built(q, mut flesh) => {
                    if let (Some(m), Some(ride)) = (&me.built, &self.story.scenes[shot].tracks[a].ride) { ride.motion(t, |now| m.face(&mut flesh, &now, &mood)); }
                    let (low, tall) = me.built.as_ref().map_or((0.0, 1.0), |m| (m.low(), m.size()[1]));
                    (flesh, mad(q.p, q.y, low + tall), mad(q.p, q.y, low + 0.45 * tall), q.y)
                }
                Frame3::Made(q, mut flesh) => {
                    let top = me.made.as_ref().map_or(p.root, |m| {
                        m.face(&mut flesh, &q, &mood);
                        m.crown(&flesh, &q).0
                    });
                    let mid = add(p.root, [0.0, me.tall * 0.45, 0.0]);
                    (flesh, top, mid, q.up)
                }
            };
            let lid = flesh.eyes.first().map_or(mood.lid, |e| e.lid);
            Actor {
                name: me.name.clone(), body: if me.built.is_some() { Body::Built } else if me.made.is_some() { Body::Made } else { Body::Armed }, tint: me.tint, patches: flesh.patches, discs: flesh.discs, eyes: flesh.eyes, mouths: flesh.mouths, tips: flesh.tips,
                root: p.root, middle, top, up, fwd: f, side: x, scale: me.s, lid, smile: p.smile,
            }
        }).collect();
        let props = props.iter().zip(&self.props).map(|(h, prop)| prop.build(h, t, gust, self.land.sky.key)).collect();
        (actors, props)
    }
}

impl Stage for World {
    fn film(&self) -> &Film { &self.film }
    fn sky(&self) -> &SkyState { &self.land.sky }
    fn trees(&self) -> &[Tree] { &self.trees }
    fn headlands(&self) -> &[Headland] { &self.land.headlands }
    fn hill(&self) -> &Patch { &self.land.hill }
    fn tints(&self) -> &[Tint] { &self.tints }
    fn height(&self, x: f64, z: f64) -> f64 { self.land.height(x, z) }
    fn ground_normal(&self, x: f64, z: f64) -> V3 { self.land.normal(x, z) }
    fn wind_dir(&self) -> V3 { self.wind.dir }
    fn wind_at(&self, p: V3, t: f64) -> f64 { self.wind.at(p, t) }
    fn cams(&self, shot: usize) -> &[Cam] { self.cams.get(shot).map_or(&[], |c| c) }
    fn scatter(&self, shot: usize, n: usize, seed: i64, near: f64, far: f64) -> Vec<[f64; 5]> {
        let mut all = self.land.scatter(self.cams(shot), n, seed, near, far);
        // What stands right before a lens that is no higher than the grass would be all there is to see
        let free = |c: &Cam| match self.film.shots[shot].camera.frame { Frame::Low => 1.2, Frame::Over => 0.9, Frame::Long => (0.4 * len(sub(c.target, c.eye))).max(1.2), _ => 0.0 };
        if self.page.is_none() { all.retain(|p| self.cams(shot).iter().all(|c| (p[0] - c.eye[0]).hypot(p[1] - c.eye[2]) >= free(c))); }
        all
    }

    fn trample(&self, state: &State, x: f64, z: f64) -> f64 {
        self.sight(state, x, z) * state.actors.iter().fold(1.0, |k, a| {
            let low = if a.middle[1] - 0.55 * a.scale - self.land.height(a.root[0], a.root[2]) < 0.85 { 1.0 } else { 0.2 }; // not while it is in the air
            let press = |p: V3, r2: f64| 1.0 - 0.72 * (-((x - p[0]).powi(2) + (z - p[2]).powi(2)) / r2).exp() * low;
            let me = self.players.iter().find(|p| p.name == a.name);
            if let Some(m) = me.and_then(|p| p.built.as_ref()) {
                // Hard things press down only the grass right under them
                let [w, _, l] = m.size();
                let d = sub([x, 0.0, z], flat(a.root));
                let (u, v) = (dot(d, flat(a.fwd)) / (0.5 * l + 0.05), dot(d, flat(a.side)) / (0.5 * w.min(l) + 0.05));
                let high = a.root[1] + m.low() - self.land.height(a.root[0], a.root[2]);
                return k * (1.0 - 0.6 * (-(u * u + v * v)).exp() * (1.0 - smooth(0.05, 0.4, high)));
            }
            let Some(body) = me.and_then(|p| p.made.as_ref()) else { return k * press(a.root, 0.62 * (a.scale / 0.92).powi(2)) };
            // a long body lies on a longer strip
            let f = flat(a.fwd);
            let r2 = (0.3 * body.long).powi(2).max(0.02);
            k * press(mad(a.root, f, 0.2 * body.long), r2).min(press(mad(a.root, f, -0.22 * body.long), r2)).min(press(a.root, r2))
        })
    }

    fn at(&self, t: f64) -> State {
        let t = clamp(t, 0.0, (self.film.dur - 1e-4).max(0.0));
        let shot = self.shot_at(t);
        let s = &self.film.shots[shot];
        let cam = self.camera(shot, t);
        let (acted, trees) = rayon::join(
            || self.with_scenery(|sc| self.perform(sc, shot, t, &cam)),
            || self.trees.par_iter().map(|tree| g_place::pose(tree, &self.wind, t)).collect::<Vec<_>>(),
        );
        let (mut actors, props) = acted;
        let page = self.page.as_ref().map(|p| p.at(t));
        if let Some(p) = &self.page { // Whoever isn't on the page keeps their place in the list, with nothing to see
            for a in actors.iter_mut().filter(|a| p.play.shown(&a.name, t) <= 0.0) { (a.patches, a.discs, a.eyes, a.mouths, a.tips) = Default::default(); }  }
        let on = s.camera.on.iter().find_map(|n| actors.iter().position(|a| a.name == *n).or_else(|| props.iter().find(|h| h.name == *n).and_then(|h| h.owner)));
        let focus = on.or_else(|| s.events.iter().find_map(|e| actors.iter().position(|a| a.name == e.who))).unwrap_or(0);
        // The farthest of those a shot names decides how far we see clearly
        let named = |n: &String| actors.iter().find(|a| a.name == *n).map(|a| a.middle).or_else(|| props.iter().find(|h| h.name == *n).map(|h| h.p)).or_else(|| self.trees.iter().zip(&self.tree_names).find(|t| t.1 == n).map(|t| mad(t.0.base, Y, 0.5 * t.0.height)));
        let subject = s.camera.on.iter().filter_map(named).map(|p| len(sub(p, cam.eye))).reduce(f64::max).unwrap_or_else(|| len(sub(actors.get(focus).map_or(cam.target, |a| a.middle), cam.eye)));
        // Torn leaves come from the crown, or from trees somewhere outside the picture when the camera travels
        let aim = cam.target;
        let from = if s.camera.frame == Frame::Side { Some([aim[0] - 5.0 * self.wind.dir[0].signum(), aim[1] + 1.6, -1.0]) }
            else { self.trees.iter().map(|t| t.crown).min_by(|a, b| len(sub(*a, aim)).total_cmp(&len(sub(*b, aim)))) };
        let loose = from.filter(|_| !self.trees.is_empty()).map_or(vec![], |p| g_place::loose_leaves(&self.film, &self.wind, p, t));
        State { t, tau: t - s.start, shot, frame: s.camera.frame, title: self.banners.get(shot).and_then(|b| self.with_cast(|c| shoot::title(c, shot, t, self.cams[shot][0], b))), cam, actors, props, trees, loose, focus, gust: self.wind.strength(t), clear: 0.8 * subject, page }
    }

    fn timeline(&self) -> Timeline {
        let rate = 60.0;
        Timeline {
            dur: self.film.dur, rate, wind: (0..=(self.film.dur * rate).ceil() as usize).map(|i| self.wind.strength(i as f64 / rate)).collect(),
            shots: self.film.shots.iter().map(|s| (s.start, s.dur)).collect(),
            cues: self.film.shots.iter().flat_map(|s| s.events.iter().map(|e| Cue { t: s.start + e.t, who: e.who.clone(), act: e.act.clone() })).collect(),
            steps: self.story.steps.iter().map(|(t, a)| (*t, self.players[*a].name.clone())).collect(),
            gifts: self.story.gifts.clone(),
        }
    }
}
