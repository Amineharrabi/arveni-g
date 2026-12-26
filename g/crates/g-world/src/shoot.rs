//! Cameras and titles. Frames are composed from the real sizes and places of whoever is in them.
use crate::{flesh::*, moves::Step, stand::{veiled, Stand}, story::*};
use arveni::model::{Act, Frame, Kind, LandForm};
use g_core::*;

/// Everything about a shot's camera that stays the same while it runs
pub struct Plan {
    pub frame: Frame, pub start: f64, dur: f64, pub aspect: f64,
    pub subjects: Vec<Look>, drift: Option<V3>,
    /// Somebody else the camera goes to meet. At the end of the shot they are in the picture too.
    meets: Option<Look>,
    /// They were in the picture from the start, so they may not slip out of it on the way
    keeps: bool,
    /// Who waves in this shot, and needs room for it
    waves: Vec<usize>,
    /// Size of the frame compared to the prototype's, and the angle it looks from
    k: f64, az: f64,
    /// How much further back it stands so that whoever is with the subject is in the picture too
    back: f64,
    /// The same again, measured on the finished bodies of those it names, `FAR_RATE` times a second. Empty if nobody is cut.
    pub far: Vec<f64>,
    /// Which way the subject looks or runs: -1 left, 1 right
    lead: f64,
    wide: [V3; 4],
    /// The prop leaves somebody's head in this shot
    fov: f64,
    lift: Option<f64>, leap: Option<f64>,
    /// Extra room above, for a prop on its way from one head to another
    above: f64,
    moves: bool,
    /// Whose back it looks past, and where one of the frames in `stand` stands
    pub past: Option<Look>, pub stand: Stand,
    /// By actor: how high it is above its feet and half as wide as it is, measured on finished bodies. Empty before there are any.
    pub sizes: Vec<[f64; 2]>,
    /// Toward the sun or the moon, where the subject goes or looks, and how light it is
    pub light: V3, pub way: V3, pub tone: f64,
    pub titled: bool,
    still: bool,
    /// All that a camera that doesn't move has in front of it, and how much further back it stands for that
    pub held: Option<(Vec<Room>, f64)>,
    /// Its subjects go further than one picture is wide. They come in and leave.
    pub passes: bool,
    /// The frame the script asked for makes no sense here. This one does, and that is why.
    pub instead: Option<(Frame, String)>,
}
/// Box around a subject: feet, height, half width, and how far it is off the ground
#[derive(Clone, Copy, Debug)]
pub struct Room { pub p: V3, pub high: f64, pub r: f64, pub up: f64 }

pub const FAR_RATE: f64 = 10.0;
/// Seconds a camera takes to step back, and it starts that long before it has to be there
const CALM: f64 = 1.0;
/// How far to the side it likes to stand, in radians
pub const VIEW: f64 = 0.26;
const WIDE_FOV: f64 = 40.0;
/// The prototype's wide shot, measured from the foot of a tree 9.138 m tall
const WIDE_EYE: V3 = [4.0, 1.72306, 20.9];
const WIDE_AIM: V3 = [-2.3, 3.32306, -0.5];

impl Plan {
    /// `sizes` are empty until there are bodies to measure
    pub fn new(c: &Cast, story: &Story, highs: &[f64], sizes: Vec<[f64; 2]>, shot: usize, light: V3) -> Plan {
        let s = &c.film.shots[shot];
        let scene = &story.scenes[shot];
        let mut subjects: Vec<Look> = s.camera.on.iter().filter_map(|n| c.look(n)).collect();
        // From afar nobody sees a part of anything
        if matches!(s.camera.frame, Frame::Tiny | Frame::Long) { for l in &mut subjects { if let Look::Part(a, _) = *l { *l = Look::Actor(a); } } }
        // A worn or held prop is filmed by filming whoever has it
        for l in &mut subjects { if let Look::Prop(h) = *l { if let Some(a) = story.carrier(c, h, shot, scene.start + 0.01) { *l = Look::Actor(a); } } }
        subjects.dedup();
        if subjects.is_empty() { subjects.push(if c.players.is_empty() { if c.trees.is_empty() { Look::Viewer } else { Look::Tree(0) } } else { Look::Actor(0) }); }
        let first = subjects[0];
        let actor = subjects.iter().find_map(|l| if let Look::Actor(a) = l { Some(*a) } else { None });
        let find = |f: &dyn Fn(&Act) -> bool, who: Option<&str>| s.events.iter().find(|e| f(&e.act) && who.is_none_or(|w| w == e.who)).map(|e| scene.start + e.t);
        let name = actor.map(|a| c.players[a].name.as_str());
        let lift = find(&|a| matches!(a, Act::Lift), None).filter(|_| subjects.len() == 1 && actor.is_some());
        let leap = name.and_then(|n| find(&|a| matches!(a, Act::Leap | Act::Catch { .. }), Some(n)));
        let moves = subjects.iter().any(|l| matches!(l, Look::Actor(a) if scene.tracks[*a].moving()));
        let mut p = Plan {
            frame: s.camera.frame, start: scene.start, dur: s.dur, aspect: c.film.size[0] as f64 / c.film.size[1].max(1) as f64, subjects, drift: None, meets: None, keeps: false, waves: s.events.iter().filter(|e| matches!(e.act, Act::Wave { .. })).filter_map(|e| c.actor(&e.who)).collect(), k: 1.0, az: VIEW, back: 1.0, far: Vec::new(), lead: -1.0,
            wide: [[0.0; 3]; 4], fov: WIDE_FOV, lift, leap, moves, above: if s.events.iter().any(|e| matches!(e.act, Act::Give { .. })) { 0.3 } else { 0.0 },
            past: s.camera.past.as_ref().and_then(|n| c.look(n)), stand: Stand::default(), sizes, light, way: [0.0; 3], tone: actor.map_or(0.6, |a| tone(c, a)), titled: s.events.iter().any(|e| matches!(e.act, Act::Title { .. })), still: s.camera.still, held: None, passes: false, instead: None,
        };
        if let Some(Look::Prop(h)) = p.past { if let Some(a) = story.carrier(c, h, shot, scene.start + 0.01) { p.past = Some(Look::Actor(a)); } }
        let to = s.camera.drifts_toward.as_ref().and_then(|n| c.look(n));
        p.drift = to.map(|l| p.room(c, story, highs, l, shot, scene.start).p);
        p.meets = to.map(|l| match l { Look::Prop(h) => story.carrier(c, h, shot, scene.start + 0.01).map_or(l, Look::Actor), _ => l }).filter(|l| matches!(l, Look::Actor(_) | Look::Prop(_)) && !p.subjects.contains(l));
        if let Some(a) = actor {
            let track = &scene.tracks[a];
            let way = track.end(scene.end, c.ground)[0] - track.from[0];
            let look = story.beats[a].iter().rev().filter(|b| b.shot == shot && b.t < scene.start + 0.5 || b.shot < shot).find_map(|b| match b.act { Do::Watch(l) if !matches!(l, Look::Viewer | Look::Sky) => Some(l), _ => None });
            let long = c.players[a].made.as_ref().is_some_and(|m| m.shows_side) || c.players[a].built.is_some();
            let near = scene.tracks.iter().enumerate().filter(|(b, _)| *b != a).map(|(_, t)| t.from[0] - track.from[0]).min_by(|x, y| x.abs().total_cmp(&y.abs()));
            p.way = if way.abs() > 0.5 { norm(flat(sub(track.end(scene.end, c.ground), track.from))) } else if let Some(l) = look { norm(flat(sub(p.room(c, story, highs, l, shot, scene.start).p, track.from))) } else { [0.0; 3] };
            if way.abs() > 0.5 { p.lead = way.signum(); }
            else if let Some(l) = look { let d = p.room(c, story, highs, l, shot, scene.start).p[0] - track.from[0]; if d.abs() > 0.4 { p.lead = d.signum(); } }
            else if long { p.lead = match near { Some(d) => if d < 0.0 { -1.0 } else { 1.0 }, None => if track.from[0] > 1.5 { -1.0 } else { 1.0 } }; }
        }
        p.k = match first { Look::Part(a, i) => c.players[a].built.as_ref().map_or(1.0, |m| clamp(m.part_size(i) / 0.5, 0.05, 20.0)),
            Look::Actor(a) if c.players[a].built.is_some() => clamp((highs[a] * 1.1).max(0.62 * c.players[a].long()) / if p.frame == Frame::Close { 1.5 } else { 1.36 }, 0.05, 20.0),
            Look::Actor(a) => if c.players[a].made.is_some() { clamp((highs[a] + 0.12).max(1.1 * c.players[a].ahead) / if p.frame == Frame::Close { 1.75 } else { 1.36 }, 0.3, 3.0) } else { c.players[a].s / 0.92 }, _ => 1.0 };
        if p.side_by_side() { p.az = 0.0; }
        if p.stands_apart() {
            p.instead = p.begin(c, story, highs, shot);
            if p.instead.is_none() { let price = p.settle(c, story, highs, shot); p.doubt(c, price); }
            return p;
        }
        p.keep_still(c, story, highs, shot);
        if p.frame == Frame::Wide { p.compose_wide(c, story, highs, shot, light); } else { p.find_clear_view(c, story, highs, shot, light); }
        if p.still { p.keep_still(c, story, highs, shot); }
        if p.frame == Frame::Medium { p.make_room(c, story, highs, shot); }
        // Even half in the picture counts: nobody is cut in two while the camera makes up its mind
        if let Some(l) = p.meets { let r = p.room(c, story, highs, l, shot, p.start); p.keeps = p.at(c, story, highs, shot, p.start).project(add(r.p, [0.0, 0.4 * r.high, 0.0]))[0].abs() < 1.0; }
        p
    }

    /// One of the frames in `stand`
    pub fn stands_apart(&self) -> bool { matches!(self.frame, Frame::Tiny | Frame::Low | Frame::Long | Frame::Over) }
    /// Everybody in front of the camera at one moment, the back it looks past last
    pub fn rooms(&self, c: &Cast, story: &Story, highs: &[f64], shot: usize, t: f64) -> Vec<Room> {
        let mut all: Vec<Room> = self.subjects.iter().map(|l| self.room(c, story, highs, *l, shot, t)).collect();
        // Past a tree means past its trunk
        if let (Frame::Over, Some(l)) = (self.frame, self.past) { let r = self.room(c, story, highs, l, shot, t); all.push(if let Look::Tree(k) = l { Room { high: 1.8, r: 1.4 * c.trees[k].trunk_r, ..r } } else { r }); }
        all
    }
    /// One picture for the whole shot. It holds all of the way its subjects go, unless that is much longer than the picture is wide:
    /// then it waits where they are for the longest time.
    pub fn keep_still(&mut self, c: &Cast, story: &Story, highs: &[f64], shot: usize) {
        if !self.still { return; }
        let n = (self.dur / 0.25).ceil().max(2.0) as usize;
        let all: Vec<Vec<Room>> = (0..=n).map(|i| self.rooms(c, story, highs, shot, self.start + self.dur * i as f64 / n as f64)).collect();
        let mid: Vec<Room> = (0..all[0].len()).map(|k| {
            let ends = |i: usize| all.iter().map(|r| r[k].p[i]).fold((f64::MAX, f64::MIN), |m, x| (m.0.min(x), m.1.max(x)));
            let ((x0, x1), (y, _), (z0, z1)) = (ends(0), ends(1), ends(2));
            Room { p: [0.5 * (x0 + x1), y, 0.5 * (z0 + z1)], up: 0.0, ..all[0][k] }
        }).collect();
        // How far out somebody reaches, 1 being the edge
        let named = self.subjects.len();
        let reach = |cam: &Cam, rooms: &[Room]| rooms[..named].iter().flat_map(|r| [-1.0, 1.0].map(|x| { let q = cam.project(add(r.p, add(mul(cam.r, x * r.r.min(2.2)), [0.0, r.high, 0.0]))); if q[2] > 0.0 { q[0].abs().max(q[1].abs()) } else { 9.0 } })).fold(0.0, f64::max);
        (self.passes, self.held) = (false, Some((mid.clone(), 1.0)));
        if self.frame == Frame::Wide { return; }
        // Behind a trunk or leaves is as bad as outside. The frames in `stand` weigh that themselves.
        let (apart, start, dur, who) = (self.stands_apart(), self.start, self.dur, self.subjects.clone());
        let hidden = |cam: &Cam, i: usize| !apart && who.iter().zip(&all[i]).any(|(l, r)| {
            let (face, but) = (mad(r.p, Y, r.up + 0.75 * r.high), if let Look::Actor(a) = l { Some(*a) } else { None });
            posts(c, story, highs, shot, start + dur * i as f64 / n as f64, cam.eye, face, &[but]) > 1.0 || veiled(c, cam.eye, face, 0.35 * r.high.min(1.5)) > 0.3
        });
        let edge = reach(&self.from(c, story, highs, shot, self.start, 1.0), &mid).max(0.92);
        // Against the light the picture may hardly grow, or the disc would shrink
        for i in 0..if self.frame == Frame::Long { 7 } else { 16 } {
            self.held = Some((mid.clone(), 1.0 + 0.05 * i as f64));
            let cam = self.from(c, story, highs, shot, self.start, 1.0);
            if all.iter().all(|r| reach(&cam, r) <= edge + 1e-9) { return; }
        }
        self.passes = true;
        // And stands back as far as it takes to have them in the picture for almost half of the shot
        for far in [1.0, 1.25, 1.6, 2.0, 2.5] {
            let best = (0..=n).map(|i| {
                self.held = Some((all[i].iter().map(|r| Room { up: 0.0, ..*r }).collect(), far));
                let cam = self.from(c, story, highs, shot, self.start, 1.0);
                // Out of equals the one in the middle of the way
                (i, all.iter().enumerate().filter(|(j, r)| reach(&cam, r) <= edge + 1e-9 && !hidden(&cam, *j)).count() as f64 - 0.01 * all[i][..named].iter().zip(&mid).map(|(a, b)| len(sub(a.p, b.p))).sum::<f64>())
            }).fold((0, f64::MIN), |m, x| if x.1 > m.1 { x } else { m });
            self.held = Some((all[best.0].iter().map(|r| Room { up: 0.0, ..*r }).collect(), far));
            if best.1 >= 0.45 * n as f64 { break; }
        }
    }

    /// Two bodies seen from the side are held like any other two, only straight from the side. A prop on the run is not: there the camera runs along.
    fn side_by_side(&self) -> bool { self.frame == Frame::Side && self.subjects.len() > 1 && self.subjects.iter().all(|l| matches!(l, Look::Actor(_) | Look::Tree(_))) }
    /// Whoever it names, if those are several or one that jumps, and have to be whole: actors, and props that nobody has
    pub fn named(&self) -> Option<(Vec<usize>, Vec<usize>)> {
        if self.frame == Frame::Wide || self.passes || self.subjects.len() < 2 && !self.stands_apart() && (self.leap.is_none() || self.frame == Frame::Close) { return None; }
        Some((self.subjects.iter().filter_map(|l| if let Look::Actor(a) = l { Some(*a) } else { None }).collect(), self.subjects.iter().filter_map(|l| if let Look::Prop(h) = l { Some(*h) } else { None }).collect()))
    }
    /// How far back it has to stand at this moment. The furthest of the seconds around counts, softened, so it never hurries.
    fn far(&self, t: f64) -> f64 {
        if self.far.is_empty() { return 1.0; }
        if self.still { return self.far.iter().copied().fold(1.0, f64::max); }
        let r = CALM * FAR_RATE;
        soften((t - self.start) * FAR_RATE, r, |i| (i - r as i64..=i + r as i64).filter_map(|k| self.far.get(k.max(0) as usize)).fold(1.0, |a, b| a.max(*b)))
    }

    /// Whoever stands with the subject belongs in the picture, from head to foot
    fn make_room(&mut self, c: &Cast, story: &Story, highs: &[f64], shot: usize) {
        let scene = &story.scenes[shot];
        let times: Vec<f64> = (0..6).map(|j| mix(scene.start, scene.end, j as f64 / 5.0)).collect();
        let with = |b: usize, t: f64| self.subjects.iter().any(|l| {
            let (p, reach) = match *l {
                Look::Actor(a) => (scene.tracks[a].at(t, c.ground).p, c.players[a].r + 1.0),
                Look::Tree(k) => (c.trees[k].base, 0.5 * c.trees[k].spread + 1.0),
                _ => return false,
            };
            len(flat(sub(scene.tracks[b].at(t, c.ground).p, p))) < reach + c.players[b].r
        });
        let company: Vec<usize> = (0..c.players.len()).filter(|b| !self.subjects.contains(&Look::Actor(*b)) && self.meets != Some(Look::Actor(*b)) && times.iter().all(|t| with(*b, *t))).collect();
        let mut best = (0, 1.0);
        for i in 0..16 {
            self.back = 1.0 + 0.045 * i as f64;
            let whole = |b: &&usize| times.iter().all(|t| {
                let (cam, me, p) = (self.at(c, story, highs, shot, *t), &c.players[**b], scene.tracks[**b].at(*t, c.ground).p);
                // Its arms lie around it, also toward the lens
                let r = if !me.arms() { me.r.max(me.ahead) } else { 1.15 * me.room() };
                [mul(cam.r, r), mul(cam.r, -r), mul(norm(flat(cam.f)), -r)].iter().all(|v| { let q = cam.project(add(p, *v)); q[0].abs() < 0.97 && q[1] > -0.97 })
            });
            let fit = company.iter().filter(whole).count();
            if fit > best.0 { best = (fit, self.back); }
            if best.0 == company.len() { break; }
        }
        self.back = best.1;
    }

    pub fn room(&self, c: &Cast, story: &Story, highs: &[f64], l: Look, shot: usize, t: f64) -> Room {
        let scene = &story.scenes[shot];
        match l {
            Look::Actor(a) => {
                let (track, me) = (&scene.tracks[a], &c.players[a]);
                let r = if let Some(m) = &me.built {
                    // How wide it is seen from the front, turned as it is
                    let ([w, _, l], yaw) = (m.size(), track.ride.as_ref().map_or(0.0, |r| r.at(t).yaw));
                    0.5 * (w * yaw.cos()).hypot(l * yaw.sin())
                } else if me.made.is_some() { me.ahead.max(me.r) } else { me.room() * if self.frame == Frame::Medium { 1.05 } else { 0.72 } };
                let r = if self.waves.contains(&a) { r.max(1.25 * me.s) } else { r };
                let [high, r] = self.sizes.get(a).copied().unwrap_or([highs[a], r]);
                if !track.moving() { let p = track.at(t, c.ground).p; return Room { p: [p[0], p[1] + me.built.as_ref().map_or(0.0, |m| m.low()), p[2]], high, r, up: 0.0 }; }
                // Follow through a soft lens: what happens in the next half second already counts
                let (mut p, mut up, mut w) = ([0.0; 3], 0.0, 0.0);
                for k in -12..=12 {
                    let g = (-(k * k) as f64 / 60.0).exp();
                    let u = clamp(t + k as f64 * 0.05, scene.start - 0.5, scene.end);
                    let q = track.at(u, c.ground).p;
                    p = mad(p, q, g);
                    up += (q[1] - (c.ground)(q[0], q[2])) * g;
                    w += g;
                }
                let p = mul(p, 1.0 / w);
                if let Some(m) = &me.built { return Room { p: [p[0], p[1] + m.low(), p[2]], high, r, up: 0.0 }; } // the camera flies along
                Room { p: [p[0], (c.ground)(p[0], p[2]), p[2]], high, r, up: up / w }
            }
            Look::Part(a, i) => {
                let (p, r) = (story.part_spot(c, a, i, shot, t), c.players[a].built.as_ref().map_or(1.0, |m| m.part_size(i)));
                Room { p: [p[0], p[1] - 0.86 * r / 0.5, p[2]], high: 1.06 * r / 0.5, r, up: 0.0 }
            }
            Look::Prop(h) => {
                // The frames in `stand` are close to what they follow, so there it goes through a soft lens as well
                let soft = |spot: &dyn Fn(f64) -> V3| { let all = (-14..=14).map(|k| ((-(k * k) as f64 / 60.0).exp(), spot(clamp(t + 0.05 * k as f64, scene.start, scene.end - 0.001)))); let (w, p) = all.fold((0.0, [0.0; 3]), |m, (g, q)| (m.0 + g, mad(m.1, q, g))); mul(p, 1.0 / w) };
                let spot = |t: f64| story.prop_spot(c, h, shot, t);
                let p = if self.stands_apart() { soft(&spot) } else { spot(t) };
                Room { p: [p[0], p[1].min((c.ground)(p[0], p[2]) + 2.0), p[2]], high: 0.5, r: 0.45, up: 0.0 }
            }
            Look::Tree(k) => { let tree = &c.trees[k]; Room { p: tree.base, high: tree.height, r: tree.spread, up: 0.0 } }
            _ => Room { p: [0.7, (c.ground)(0.7, 1.4), 1.4], high: 1.0, r: 1.0, up: 0.0 },
        }
    }

    fn compose_wide(&mut self, c: &Cast, story: &Story, highs: &[f64], shot: usize, _light: V3) {
        let scene = &story.scenes[shot];
        let main = self.room(c, story, highs, self.subjects[0], shot, scene.start);
        // The place is built around its tree; without one, around whoever is there
        let tree = match self.subjects[0] { Look::Tree(k) => Some(k), _ => (0..c.trees.len()).filter(|k| len(flat(sub(c.trees[*k].base, main.p))) < 11.0).min_by(|a, b| len(sub(c.trees[*a].base, main.p)).total_cmp(&len(sub(c.trees[*b].base, main.p)))) };
        let (base, mut k) = match tree { Some(k) => { let t = &c.trees[k]; (t.base, clamp(0.88 * t.height / 9.13773 + 0.12 * t.spread / 5.48264, 0.55, 1.4)) } None => { let k = 0.55 * clamp(main.high / 1.06, 0.7, 2.5); (add(main.p, [1.1 * k, 0.0, -2.9 * k]), k) } };
        // Asked for people, it comes closer than for the place itself: they are the picture, the tree only shelters them
        let tallest = self.subjects.iter().map(|l| if let Look::Actor(a) = l { highs[*a] } else { 1e9 }).fold(0.0, f64::max);
        if tree.is_some() { k = k.min(clamp(tallest / 2.15, 0.36, 2.0)); }
        let mut shift = 0.0;
        let tall = self.aspect < 1.3;
        let lift = if tall { 2.4 } else { 0.0 }; // less grass, more sky
        let make = |k: f64, shift: f64| {
            let (e, a) = (add(base, add(mul(WIDE_EYE, k), [shift * 0.6, 0.0, 0.0])), add(base, add(mul(WIDE_AIM, k), [shift, lift * k, 0.0])));
            let Some(d) = self.drift else { return [e, a, mix3(e, main.p, 0.025), mix3(a, main.p, 0.01)] };
            let left = if d[0] < base[0] - 4.5 * k { -1.0 } else { 1.0 };
            let (pe, pa) = (add(d, [-2.1 * k * left, -0.17, -1.0 * k]), add(d, [-1.4 * k * left, -0.57 * k, -1.4 * k]));
            [e, a, mix3(e, pe, 0.2), mix3(a, pa, 0.2)]
        };
        // How far left, right and down the actors reach in the picture, and then the same with the tree
        let extent = |w: [V3; 4], fov: f64, aspect: f64, with_tree: bool| {
            let (mut lo, mut hi, mut low) = (0.0f64, 0.0f64, 0.0f64);
            for cam in [Cam::new(w[0], w[1], fov, aspect), Cam::new(w[2], w[3], fov, aspect)] {
                for (a, track) in scene.tracks.iter().enumerate() { for t in [scene.start, scene.end] {
                    let p = track.at(t, c.ground).p;
                    let r = c.players[a].ahead.max(c.players[a].r);
                    for q in [add(p, [-r, 0.0, 0.0]), add(p, [r, highs[a], 0.0])] { let s = cam.project(q); lo = lo.min(s[0]); hi = hi.max(s[0]); low = low.min(s[1]); }
                } }
                if let (Some(k), true) = (tree, with_tree) {
                    let t = &c.trees[k];
                    for x in [-0.6, 0.6] { let s = cam.project(add(t.base, [x * t.spread, 0.6 * t.height, 0.0])); lo = lo.min(s[0]); hi = hi.max(s[0]); }
                }
            }
            (lo, hi, low)
        };
        // Step back until everybody is in it. Where the land ends, a wider lens has to do the rest.
        // In a tall picture the tree does not fit by itself.
        let furthest = ((26.0 - base[2]) / WIDE_EYE[2]).max(k);
        for _ in 0..60 {
            let (lo, hi, low) = extent(make(k, shift), self.fov, self.aspect, tall);
            if lo > -0.86 && hi < 0.86 && low > -0.9 || self.fov > 62.0 { break; }
            if lo < -0.86 && hi < 0.5 { shift -= 0.35 * k; } else if hi > 0.86 && lo > -0.5 { shift += 0.35 * k; } else if k * 1.05 < furthest { k *= 1.05; } else { self.fov += 1.5; }
        }
        // If it still cannot hold everything, somebody comes before the tree
        for _ in 0..40 {
            let (lo, hi, _) = extent(make(k, shift), self.fov, self.aspect, false);
            if lo < -0.86 && hi < 0.8 { shift -= 0.15 * k; } else if hi > 0.86 && lo > -0.8 { shift += 0.15 * k; } else { break; }
        }
        self.k = k;
        self.wide = make(k, shift);
        for i in [0, 2] { let e = &mut self.wide[i]; e[1] = e[1].max((c.surface)(e[0], e[2]) + 0.6); }
    }

    /// Go around whatever would stand between the lens and a face
    fn find_clear_view(&mut self, c: &Cast, story: &Story, highs: &[f64], shot: usize, light: V3) {
        let scene = &story.scenes[shot];
        let base = self.az;
        let shines = |cam: &Cam| light[1] > 0.0 && { let q = cam.project(mad(cam.eye, light, 1000.0)); q[2] > 0.0 && q[0].abs() < 0.95 && q[1].abs() < 0.95 };
        let mut lit = [false; 6];
        let mut best = (base, f64::MAX);
        for (i, off) in [0.0, 0.22, -0.3, 0.5, -0.6, 0.8, -0.9, 1.1, -1.2].into_iter().enumerate() {
            self.az = base + off;
            let mut cost = i as f64 * 0.4;
            for j in 0..6 {
                let t = mix(scene.start, scene.end, j as f64 / 5.0);
                let cam = self.at(c, story, highs, shot, t);
                // The sun and the moon make a picture: once there, they are not given up for little
                if i == 0 { lit[j] = shines(&cam); } else if lit[j] && !shines(&cam) { cost += 0.7; }
                for l in &self.subjects {
                    let Look::Actor(a) = *l else { continue };
                    let face = add(scene.tracks[a].at(t, c.ground).p, [0.0, c.players[a].face, 0.0]);
                    cost += blocked(c, story, highs, shot, t, cam.eye, face, a) + 4.0 * overlap(c, story, shot, t, &cam, a);
                }
            }
            if cost < best.1 - 1e-9 { best = (self.az, cost); }
        }
        self.az = best.0;
    }

    pub fn at(&self, c: &Cast, story: &Story, highs: &[f64], shot: usize, t: f64) -> Cam { self.from(c, story, highs, shot, t, self.far(t)) }
    /// The camera, that many times further back than its frame asks for
    pub fn from(&self, c: &Cast, story: &Story, highs: &[f64], shot: usize, t: f64, far: f64) -> Cam {
        // A still camera is always at the first moment of its shot
        let (t, far) = self.held.as_ref().map_or((t, far), |h| (self.start, far * h.1));
        let q = (t - self.start) / self.dur;
        let ease = q * q * (3.0 - 2.0 * q) * 0.7 + q * 0.3;
        let calm = if self.still { 0.0 } else { 1.0 };
        let hand = |k: f64| [noise(t * 0.5, 1.0, 0.0) * 0.03 * k * calm, noise(t * 0.45, 2.0, 0.0) * 0.02 * k * calm, 0.0];
        let k = self.k;
        let rooms = self.held.as_ref().map_or_else(|| self.rooms(c, story, highs, shot, t), |h| h.0.clone());
        let g = rooms[0].p;
        // A view that is turned around its subject by the plan's angle, instead of the prototype's own
        let turned = |v: V3, by: f64| rotate(v, Y, by);
        // The offsets are made for 16:9. A narrower picture stands further back and looks less far ahead.
        let narrow = clamp(self.aspect * 9.0 / 16.0, 0.3, 1.0);
        let (back, ahead) = (1.0 + 0.55 * (1.0 - narrow), narrow.powf(0.6));
        let hop = [0.0, 0.6 * rooms.iter().map(|r| r.up).fold(0.0, f64::max), 0.0];
        let mut cam = match self.frame {
            Frame::Wide => (mix3(self.wide[0], self.wide[2], ease), mix3(self.wide[1], self.wide[3], ease), self.fov),
            Frame::Close if rooms.len() == 1 => {
                let follow = self.lift.map_or(0.0, |l| smooth(l + 0.1, l + 1.1, t) * (1.0 - 0.5 * smooth(l + 1.7, self.start + self.dur, t)));
                let look = if follow > 0.0 && c.wind.dir[0] > 0.0 { 1.0 } else { -1.0 };
                let aim = [(0.42 * self.lead + 0.42 * look * follow) * ahead, 0.86 + 0.24 * follow, 0.0];
                let eye = turned([1.35 * back, 1.02, mix(5.0, 4.55, ease) * back], self.az - VIEW);
                let hand = add(hand(k), hop);
                let (eye, aim) = (add(g, add(mul(eye, k), hand)), add(g, add(mul(aim, k), hand)));
                (if self.still { mad(aim, sub(eye, aim), far) } else { eye }, aim, 32.0)
            }
            Frame::Side if !self.side_by_side() => {
                let dir = self.lead;
                let done = self.leap.map_or(0.0, |l| smooth(l, l + 2.2, t));
                let end = self.start + self.dur;
                let eye = [-dir * mix(3.0, 2.5, done) * back, mix(1.05, 1.25, done), (mix(6.9, 5.3, done) - 0.35 * smooth(end - 2.0, end, t)) * back];
                let aim = [dir * if self.passes { 0.0 } else { mix(1.15, 0.5, done) } * ahead, mix(1.25, 1.12, done), 0.0];
                let p = [g[0], g[1], if self.moves { g[2] } else { rooms[0].p[2] }];
                let (eye, aim) = (add(p, mul(turned(eye, self.az - VIEW), k)), add(p, mul(aim, k)));
                (if far > 1.0 { mad(aim, sub(eye, aim), far) } else { eye }, aim, 36.0)
            }
            Frame::Tiny | Frame::Low | Frame::Long | Frame::Over => {
                let (eye, aim, fov) = self.stands(c, &rooms, far);
                let mut hand = hand(0.1 * len(sub(aim, eye)));
                // It may shake, but not into the ground
                hand[1] = hand[1].max((c.surface)(eye[0] + hand[0], eye[2] + hand[2]) + 0.21 - eye[1]);
                (add(eye, hand), add(aim, hand), fov)
            }
            _ => self.hold(&rooms, k, ease, t, hop, far),
        };
        if self.stands_apart() {
            // On its way toward something else it only leans over, an eighth of the picture at most, or it would lose whom it is about
            if let Some(to) = self.drift {
                let (by, most) = (mul(flat(sub(to, cam.1)), 0.1), 0.25 * len(sub(cam.1, cam.0)) * (cam.2 / 2.0).to_radians().tan() * self.aspect);
                cam.1 = add(cam.1, mul(by, ease * (most / len(by).max(1e-9)).min(1.0)));
            }
        } else if self.frame != Frame::Wide {
            if let Some(l) = self.meets {
                // It sets out for them early and has them in the picture well before the cut. Whoever walks leans ahead of themselves.
                let to = self.room(c, story, highs, l, shot, t);
                let both: Vec<Room> = rooms.iter().copied().chain([Room { r: 1.2 * to.r, ..to }]).collect();
                let (one, other) = (cam, self.hold(&both, k, ease, t, hop, far));
                let between = |w: f64| (mix3(one.0, other.0, w), mix3(one.1, other.1, w), mix(one.2, other.2, w));
                let mut w = smooth(0.04, 0.8, q);
                let kept = |w: f64| { let c = between(w); holds(&Cam::new(c.0, c.1, c.2, self.aspect), &both[both.len() - 1]) };
                if self.keeps && !kept(w) {
                    let (mut lo, mut hi) = (w, 1.0);
                    for _ in 0..24 { let m = (lo + hi) / 2.0; if kept(m) { hi = m; } else { lo = m; } }
                    w = hi;
                }
                cam = between(w);
            } else if let (Some(to), true) = (self.drift, rooms.len() == 1 && self.frame != Frame::Medium) { let by = mul(flat(sub(to, g)), 0.1 * ease); cam.0 = add(cam.0, by); cam.1 = add(cam.1, by); }
            cam.0[1] = cam.0[1].max((c.surface)(cam.0[0], cam.0[2]) + 0.35);
        }
        Cam::new(cam.0, cam.1, cam.2, self.aspect)
    }

    /// Eye, aim and lens that hold everybody in `rooms`, near or far, with their feet on the lower third line
    fn hold(&self, rooms: &[Room], k: f64, ease: f64, t: f64, hop: V3, far: f64) -> (V3, V3, f64) {
        let (close, two) = (self.frame == Frame::Close, rooms.len() > 1);
        let fov: f64 = if close { 32.0 } else { 34.0 };
        let (mut lo, mut hi, mut floor, mut top) = ([f64::MAX; 3], [f64::MIN; 3], f64::MAX, f64::MIN);
        for r in rooms {
            let high = if r.high > 3.5 && !close { 3.5 } else { r.high }; // nobody frames a whole tree in a medium shot
            let half = r.r.min(2.2);
            for (i, d) in [half, 0.0, 0.0].into_iter().enumerate() { lo[i] = lo[i].min(r.p[i] - d); hi[i] = hi[i].max(r.p[i] + d); }
            floor = floor.min(r.p[1]);
            top = top.max(r.p[1] + high);
        }
        // A jump needs room above it, from the start: nothing may leave the picture
        let (span, tall) = (hi[0] - lo[0], top + (self.above + if self.leap.is_some() { 0.8 } else { 0.0 }) * k - floor);
        let half = (fov / 2.0).to_radians().tan();
        let (mw, mh) = match (close, two) { (true, true) => (0.62, 1.34), (true, false) => (0.8, 1.5), (false, true) => (1.5, 1.95), (false, false) => (2.6, 2.7) };
        let need = ((span + mw * k) / 2.0 / (half * self.aspect)).max(tall * mh / 2.0 / half);
        let mid = [(lo[0] + hi[0]) / 2.0, floor, (lo[2] + hi[2]) / 2.0];
        let (away, side) = ([self.az.sin(), 0.0, self.az.cos()], [self.az.cos(), 0.0, -self.az.sin()]);
        let mut d = (need + (hi[2] - lo[2]).abs() / 2.0) * (1.0 - if self.drift.is_some() { 0.04 } else { 0.07 } * ease);
        // Whoever stands closer to the lens looks bigger and further out. Nobody named may touch the edge.
        if two { for r in rooms { for x in [-1.0, 1.0] { let v = flat(sub(add(r.p, mul(side, x * r.r.min(2.2))), mid)); d = d.max(dot(v, away) + dot(v, side).abs() / (0.92 * half * self.aspect)); } } }
        d *= self.back * far;
        let frame_high = 2.0 * d * half;
        // Feet sit on the lower third line; what is left over goes to the sky
        let aim_y = if close { (tall * 0.5 + 0.06 * frame_high).max(frame_high * 0.5 - 0.17 * frame_high) } else { frame_high * 0.5 - 0.2 * frame_high };
        let lead = if two || self.passes { 0.0 } else { self.lead * 0.13 * frame_high };
        let mut aim = add(mid, [lead, aim_y, 0.0]);
        if let (Some(to), None) = (self.drift, self.meets) { aim = add(aim, mul(flat(sub(to, mid)), 0.14 * ease)); }
        let up = if close { 0.16 } else { 0.22 };
        let eye = add(mad(mid, away, d), [0.0, aim_y + up * d * 0.35, 0.0]);
        let noise = |f: f64, row: f64, by: f64| if self.still { 0.0 } else { noise(t * f, row, 0.0) * by * d / 5.0 };
        let hand = add([noise(0.5, 1.0, 0.03), noise(0.45, 2.0, 0.02), 0.0], hop);
        (add(eye, hand), add(aim, hand), fov)
    }
}

/// How light somebody's first color is, 0 to 1
fn tone(c: &Cast, a: usize) -> f64 {
    let make = c.film.place.things.iter().find(|t| t.name == c.players[a].name).and_then(|t| if let Kind::Made { make } = &t.kind { c.film.make(make) } else { None });
    make.and_then(|m| m.parts.iter().find_map(|p| p.color.as_ref())).map_or(0.6, |c| dot(c.rgb, [0.3, 0.59, 0.11]))
}

/// What stands between the lens and a face
fn blocked(c: &Cast, story: &Story, highs: &[f64], shot: usize, t: f64, eye: V3, face: V3, but: usize) -> f64 {
    let way = sub(face, eye);
    let leaves = |l: &Lobe| { let u = clamp(dot(sub(l.c, eye), way) / dot(way, way), 0.0, 1.0); let d = len(sub(l.c, mad(eye, way, u))); if d < l.r * 1.1 { if u <= 0.0 { 6.0 } else { 2.0 } } else { 0.0 } };
    c.trees.iter().flat_map(|t| &t.lobes).map(leaves).sum::<f64>() + posts(c, story, highs, shot, t, eye, face, &[Some(but)])
}
/// Trunks and bodies between the lens and a face, those in `but` aside
pub fn posts(c: &Cast, story: &Story, highs: &[f64], shot: usize, t: f64, eye: V3, face: V3, but: &[Option<usize>]) -> f64 {
    let way = sub(face, eye);
    // How close the line of sight passes to an upright post
    let post = |p: V3, r: f64, high: f64| {
        let (d, w) = (flat(sub(p, eye)), flat(way));
        let u = clamp(dot(d, w) / dot(w, w).max(1e-9), 0.0, 1.0);
        let gap = len(sub(d, mul(w, u))) - r;
        if u > 0.02 && u < 0.97 && eye[1] + way[1] * u < p[1] + high { (0.25 - gap).clamp(0.0, 0.6) * 4.0 } else { 0.0 }
    };
    let bodies = story.scenes[shot].tracks.iter().enumerate().filter(|(b, _)| !but.contains(&Some(*b)));
    c.trees.iter().map(|tree| post(tree.base, tree.trunk_r * 1.2, tree.trunk_h * 1.6)).sum::<f64>() + bodies.map(|(b, track)| post(track.at(t, c.ground).p, c.players[b].r * 0.8, highs[b] * 0.9)).sum::<f64>()
}

/// Two who stand together should have sky between their faces, a third of the narrower one. How much is missing, or one behind the other, 0 to 1?
pub fn overlap(c: &Cast, story: &Story, shot: usize, t: f64, cam: &Cam, a: usize) -> f64 {
    let steps: Vec<Step> = story.scenes[shot].tracks.iter().map(|tr| tr.at(t, c.ground)).collect();
    let span = |b: usize, toward: V3| {
        let me = &c.players[b];
        let face = add(steps[b].p, [0.0, me.face, 0.0]);
        [mul(cam.r, me.front.min(me.r)), mul(cam.r, -me.front.min(me.r)), mul(toward, me.front)].iter().map(|v| cam.project(add(face, *v))[0]).fold((f64::MAX, f64::MIN), |m, x| (m.0.min(x), m.1.max(x)))
    };
    // Whoever runs past somebody is not with them
    let runs = |b: usize| steps[b].run > 0.0 || steps[b].air > 0.0;
    (0..steps.len()).filter(|b| *b != a && !runs(*b) && !runs(a)).map(|b| {
        let way = flat(sub(steps[b].p, steps[a].p));
        if len(way) > c.players[a].front + c.players[b].front + 1.0 { return 0.0; }
        let ((a0, a1), (b0, b1)) = (span(a, norm(way)), span(b, mul(norm(way), -1.0)));
        clamp01((a1.min(b1) - a0.max(b0)) / (a1 - a0).min(b1 - b0).max(1e-6) + 0.33)
    }).fold(0.0, f64::max)
}

/// Is all of somebody between the left and right edge?
fn holds(cam: &Cam, r: &Room) -> bool { [-1.0, 1.0].iter().all(|x| cam.project(add(r.p, [x * r.r.min(2.2), 0.4 * r.high, 0.0]))[0].abs() < 0.9) }

/// A title of a shot and the piece of sky it was given. Worked out once, before the shot plays.
pub struct Banner { at: f64, text: String, by_word: bool, /** when the wind or the next title takes it */ blow: f64, height: f64, middle: [f64; 2], depth: f64 }

/// How wide a letter is in most heavy fonts, in letter heights
fn width(ch: char) -> f64 {
    match ch { ' ' => 0.38, 'i' | 'j' | 'l' | 'I' | '.' | ',' | '\'' | '!' | ':' | ';' | '|' => 0.42, 'f' | 'r' | 't' | '-' | '(' | ')' => 0.55, 'm' | 'w' | 'M' | 'W' => 1.12, c if c.is_uppercase() || !c.is_ascii() => 0.9, _ => 0.75 }
}

/// Every title gets the clearest place in the sky, as long as the shot lasts: away from the edges, the leaves, the heads and the light
pub fn banners(c: &Cast, story: &Story, highs: &[f64], shot: usize, cams: &[Cam], light: V3) -> Vec<Banner> {
    let s = &c.film.shots[shot];
    let titles: Vec<(f64, &String, bool)> = s.events.iter().filter_map(|e| if let Act::Title { text, by_word } = &e.act { Some((e.t, text, *by_word)) } else { None }).collect();
    titles.iter().enumerate().map(|(i, (at, text, by_word))| {
        // A gust takes it. So does the next title, just before it arrives.
        let gust = s.events.iter().find(|e| e.t > *at && matches!(e.act, Act::Gust { power, .. } if power >= 0.4)).map_or(1e9, |e| e.t);
        let blow = gust.min(titles.get(i + 1).map_or(1e9, |n| n.0 - 1.3));
        let open = cams[0];
        let long = text.chars().map(width).sum::<f64>().max(0.8) * 1.06;
        let portrait = open.aspect < 1.0;
        let full = if portrait { (0.2f64).min(1.8 * open.aspect / long) } else { 0.2 };
        let home = if portrait { [0.0, 0.62] } else { [-0.5, 0.52] };
        // What it must not touch, as seen by the camera at three moments: middle, half width, half height, and how much it matters
        let moment = |k: f64| { let u = clamp01(mix(at + 0.4, blow.min(s.dur), k) / s.dur); (&cams[(u * (cams.len() - 1) as f64).round() as usize], s.start + u * s.dur) };
        let views: Vec<(&Cam, Vec<[f64; 5]>)> = [0.0, 0.5, 1.0].map(moment).into_iter().map(|(cam, t)| {
            let ball = |p: V3, r: f64, weight: f64| { let q = cam.project(p); let h = r * cam.s / q[2]; (q[2] > r).then_some([q[0], q[1], h / cam.aspect, h, weight]) };
            let leaves = c.trees.iter().flat_map(|t| &t.lobes).filter_map(|l| ball(l.c, 1.12 * l.r, 1.0));
            let heads = c.players.iter().enumerate().filter_map(|(a, _)| { let p = story.scenes[shot].tracks[a].at(t, c.ground).p; ball(add(p, [0.0, 0.62 * highs[a], 0.0]), 0.5 * highs[a], 1.0) });
            // Letters may touch the sun or the moon, but nobody reads them on one that fills the picture
            let sun = (light[1] > 0.0).then(|| ball(mad(cam.eye, light, 1000.0), 60.0, 0.12)).flatten().map(|[x, y, w, h, k]| if h > 0.35 { [x, y, 1.2 * w, 1.2 * h, 2.0] } else { [x, y, w, h, k] });
            (cam, leaves.chain(heads).chain(sun).collect())
        }).collect();
        // How high the land reaches, from left to right. Only a lens near the ground, or one that looks down, has a title behind it.
        let near_land = matches!(s.camera.frame, Frame::Tiny | Frame::Low | Frame::Long | Frame::Over);
        let land = |cam: &Cam| -> Vec<f64> { (0..=20).map(|i| {
            let way = norm(flat(add(cam.f, mul(cam.r, (0.1 * i as f64 - 1.0) * cam.aspect / cam.s))));
            (1..=30).map(|k| { let p = mad(cam.eye, way, 0.05 * (k * k) as f64); cam.project([p[0], (c.surface)(p[0], p[2]), p[2]]) }).filter(|q| q[2] > 0.05).map(|q| q[1]).fold(-1.0, f64::max)
        }).collect() };
        let seen = near_land && c.film.place.land.form != LandForm::Nothing;
        let lands: Vec<Vec<f64>> = if seen { views.iter().map(|v| land(v.0)).collect() } else { vec![] };
        let mut best = (f64::MAX, full, home);
        for size in 0..12 { for row in 0..9 { for col in 0..29 {
            let (k, middle) = (1.0 - 0.05 * size as f64, [-0.7 + 0.05 * col as f64, 0.28 + 0.06 * row as f64]);
            let (height, wish) = (full * k, 1.7 * (1.0 - k) + 0.45 * (middle[0] - home[0]).abs() + 0.6 * (middle[1] - home[1]).abs());
            if wish >= best.0 { continue; }
            let me = Title { text: String::new(), letters: vec![], cam: open, depth: 42.0, height, middle };
            let (mut cost, mut low) = (wish, 0.0);
            for (i, (cam, things)) in views.iter().enumerate() {
                let (a, b) = (cam.project(me.place(-long / 2.0, -0.62)), cam.project(me.place(long / 2.0, 0.72)));
                let out = (-0.92 - a[0]).max(b[0] - 0.92).max(b[1] - 0.9).max(0.0);
                if out > 0.0 { cost += 1.5 + 12.0 * out; }
                if let Some(land) = lands.get(i) { low += 5.0 * land.iter().enumerate().filter(|(k, _)| (a[0]..=b[0]).contains(&(0.1 * *k as f64 - 1.0))).map(|(_, y)| (y - a[1]).max(0.0)).fold(0.0, f64::max); }
                for [x, y, w, h, weight] in things {
                    // How deep the box reaches into the ellipse
                    let near = ((x - clamp(*x, a[0], b[0])) / w).hypot((y - clamp(*y, a[1], b[1])) / h);
                    if near < 1.0 { cost += weight * (1.0 + 3.0 * (1.0 - near)); }
                }
                if cost >= best.0 { break; }
            }
            // Where the land leaves too little sky, large letters in front of it are better than tiny ones above it
            cost += f64::min(low, 0.9);
            if cost < best.0 { best = (cost, height, middle); }
        } } }
        let (_, height, mut middle) = best;
        let mut depth = 42.0;
        // It hangs far out in the sky, unless leaves would hide it after all: then it comes in front of them
        let me = Title { text: String::new(), letters: vec![], cam: open, depth, height, middle };
        let (mut hidden, mut near) = (0, f64::MAX);
        const LOOK: usize = 11;
        for i in 0..LOOK {
            let way = sub(me.place((i as f64 / (LOOK - 1) as f64 - 0.5) * long, 0.0), open.eye);
            let far = len(way);
            let hit = c.trees.iter().flat_map(|t| &t.lobes).filter_map(|l| {
                let along = dot(sub(l.c, open.eye), way) / far;
                let off = len(sub(l.c, mad(open.eye, way, along / far)));
                (off < 0.9 * l.r && along > 0.0).then(|| along - (l.r * l.r - off * off).sqrt())
            }).fold(f64::MAX, f64::min);
            let hit = if near_land { (1..=40).map(|k| far * (k as f64 / 40.0).powi(2)).find(|d| { let p = mad(open.eye, way, d / far); (c.ground)(p[0], p[2]) > p[1] }).map_or(hit, |d| hit.min(d)) } else { hit };
            if hit < far { hidden += 1; near = near.min(hit); }
        }
        if hidden > 0 { depth = (0.85 * near).max(1.2); }
        if hidden > 0 && near_land {
            // Near letters move through the picture when the lens does, so they start on one side of their place and end on the other
            let me = Title { text: String::new(), letters: vec![], cam: open, depth, height, middle };
            for k in 0..2 { middle[k] -= views.iter().map(|(cam, _)| cam.project(me.place(0.0, 0.0))[k] - me.middle[k]).sum::<f64>() / views.len() as f64; }
        }
        Banner { at: *at, text: (*text).clone(), by_word: *by_word, blow, height, middle, depth }
    }).collect()
}

/// The newest title of the shot, letter by letter
pub fn title(c: &Cast, shot: usize, t: f64, open: Cam, banners: &[Banner]) -> Option<Title> {
    let tau = t - c.film.shots[shot].start;
    let b = banners.iter().rev().find(|b| tau >= b.at - 0.1)?;
    let n = b.text.chars().count().max(1) as f64;
    let q = tau - b.at;
    let mut word = 0;
    let letters = b.text.chars().enumerate().map(|(i, ch)| {
        if ch == ' ' { word += 1; }
        let wait = if b.by_word { word as f64 * 0.34 } else { i as f64 * (2.4 / n).min(0.1) };
        let inn = smooth(wait, wait + 0.55, q);
        let out = (tau - b.blow - 0.25 - i as f64 * (1.6 / n).min(0.05)).max(0.0);
        let fi = i as f64;
        Letter {
            ch, alpha: inn * (1.0 - smooth(0.55, 1.1, out)),
            dx: (1.0 - inn) * 0.9 + 2.6 * out * out * c.wind.dir[0].signum(),
            dy: (1.0 - inn) * -0.35 + 0.05 * (tau * 1.6 + fi * 0.8).sin() + 0.9 * out * out * (0.5 + 0.5 * (fi * 2.0).sin()),
            rot: (1.0 - inn) * -0.35 + 0.025 * (tau * 1.3 + fi).sin() + out * (0.8 + 0.4 * (fi * 3.0).sin()),
        }
    }).collect();
    Some(Title { text: b.text.clone(), letters, cam: open, depth: b.depth, height: b.height, middle: b.middle })
}
