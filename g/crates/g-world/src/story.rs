//! The rehearsal: walks through the script once and works out who goes where, and where every prop is.
use crate::{flesh::*, loose::*, layout, machine::Machine, made::Creature, moves::*, arms::{Armed, Reach, SIDE}, ride::{Course, Ride}, shoot::VIEW, veer::Veer, walk::Gait};
use arveni::model::{Act, Film};
use g_core::*;
use g_place::Wind;

/// Something that can be looked at
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look { Viewer, Sky, Actor(usize), Prop(usize), Tree(usize), /** one part of something built */ Part(usize, usize) }

pub struct Player {
    pub name: String, pub s: f64, pub tint: u8, /** a body that stands on arms */ pub body: Option<Armed>,
    /// What else grows on a body with arms, or all of one without
    pub made: Option<Creature>, pub grown: Option<Creature>, pub built: Option<Machine>, pub hops: bool,
    /// Floor radius, how far the head is ahead of the feet, height of the head's top and of the eyes
    pub r: f64, pub ahead: f64, pub tall: f64, pub face: f64,
    /// Radius of the head where a prop sits, and how far that is ahead of the feet
    pub head: f64, pub brow: f64,
    /// How far they reach toward whoever they look at, eyes and snout included
    pub front: f64,
    pub home: V3,
}
impl Player {
    /// It walks and grabs with arms
    pub fn arms(&self) -> bool { self.body.is_some() }
    /// How big a body with arms is for whoever wants to stand beside it
    pub fn room(&self) -> f64 { self.r / 0.7 }
    fn arm_at(&self, az: f64) -> usize { self.body.as_ref().map_or(0, |b| b.arm_at(az)) }
    /// Whether that arm is on its own left
    fn left(&self, arm: usize) -> bool { self.body.as_ref().is_none_or(|b| b.angle(arm).sin() > 0.0) }
    pub fn long(&self) -> f64 { self.built.as_ref().map_or(2.0 * self.r, |m| { let [w, _, l] = m.size(); w.max(l) }) }
}

/// Where a prop that fits sits on somebody: `r` is the radius of the head, `dome` how round it is on top, `sunk` how deep it goes into the prop.
#[derive(Clone, Copy, Debug)]
pub struct Crown { pub p: V3, pub up: V3, pub r: f64, pub dome: f64, pub sunk: f64, pub yaw: f64, pub root: V3, pub s: f64, pub bob: f64 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Doze, Wake { jolt: bool }, Startle, Smile, Watch(Look), Notice(Look), Wave(usize), Chase(usize),
    Leap { running: bool, catch: bool }, Wear(usize),
    Give { prop: usize, to: usize, land: f64, worn: bool }, Receive { prop: usize, from: usize, land: f64 },
    Glide { to: Look, end: f64 },
}
/// Times are film seconds. Something already going on when a shot opens starts before the cut.
#[derive(Clone, Copy, Debug)]
pub struct Beat { pub t: f64, pub shot: usize, pub act: Do }

#[derive(Clone, Debug)]
enum PropDo {
    Lie(V3), Worn(usize), Hang { tree: usize },
    Fly(Flight),
    /// Always a step ahead of whoever wants it
    Tease { by: usize, cut: bool, until: f64 },
    Caught { by: usize, side: f64 },
    Wear { by: usize },
    Give { by: usize, to: usize, worn: bool, far: bool, land: f64 },
}
#[derive(Clone, Debug)]
struct PropBeat { t: f64, shot: usize, act: PropDo }

pub struct Scene { pub start: f64, pub end: f64, pub tracks: Vec<Track> }
#[derive(Default)]
pub struct Story { pub scenes: Vec<Scene>, pub beats: Vec<Vec<Beat>>, props: Vec<Vec<PropBeat>>, pub steps: Vec<(f64, usize)>, /** when each gift is asked for, and when it lands */ pub gifts: Vec<(f64, f64)>, /** for every prop, where the wind has to take it around leaves */ pub veers: Vec<Vec<Veer>> }
/// One stretch of time a prop is in the wind. `free`: it opens with a cut, so the prop may be anywhere near.
/// `lands`: it ends on the ground. `home`: the script needs it again afterwards, just where it would have come down.
pub struct Stretch { pub from: f64, pub to: f64, pub free: bool, pub lands: bool, pub home: bool }

/// Everything on stage
pub struct Cast<'a> {
    /// Where soles rest, and what a lens has to stay above. Only in snow is there a difference.
    pub film: &'a Film, pub ground: Ground<'a>, pub surface: Ground<'a>, pub wind: &'a Wind, pub trees: &'a [Tree], pub tree_names: &'a [String],
    pub players: &'a [Player], pub props: &'a [Loose],
}
impl Cast<'_> {
    pub fn look(&self, name: &str) -> Option<Look> {
        match name {
            "viewer" => Some(Look::Viewer),
            "sky" => Some(Look::Sky),
            _ if name.contains('/') => { let (who, part) = name.split_once('/')?; let a = self.actor(who)?; Some(Look::Part(a, self.players[a].built.as_ref()?.node(part)?)) }
            _ => self.actor(name).map(Look::Actor).or_else(|| self.prop(name).map(Look::Prop)).or_else(|| self.tree_names.iter().position(|n| n == name).map(Look::Tree)),
        }
    }
    pub fn actor(&self, name: &str) -> Option<usize> { self.players.iter().position(|p| p.name == name) }
    pub fn prop(&self, name: &str) -> Option<usize> { self.props.iter().position(|p| p.name == name) }
}

pub const CATCH: f64 = AIR * 0.46; // into the leap, the arm closes on it

/// Who is on stage and where. Trees arrive grown at the origin and leave standing in their places.
pub fn cast(film: &Film, players: &mut [Player], trees: &mut [Tree], tree_names: &[String], ground: Ground, land: g_place::Ground, props: &mut [Loose]) {
    let things = &film.place.things;
    let find = |n: &str| players.iter().position(|p| p.name == n);
    let sizes: Vec<layout::Size> = things.iter().map(|t| match (&t.kind, find(&t.name), tree_names.iter().position(|n| *n == t.name)) {
        (_, Some(a), _) => layout::Size { r: if !players[a].arms() { players[a].r.max(0.85 * players[a].ahead) } else { players[a].r }, crown: 0.0, tall: players[a].tall },
        (_, _, Some(k)) => layout::Size { r: trees[k].trunk_r * 1.3, crown: trees[k].spread, tall: 0.0 },
        _ => { let (broad, high) = props.iter().find(|p| p.name == t.name).map_or((1.0, 0.27), |p| (p.broad(), p.high)); layout::Size { r: 0.35 * broad, crown: 0.0, tall: high / 0.9 } }
    }).collect();
    let skirt = |i: usize, tall: f64| {
        tree_names.iter().position(|n| *n == things[i].name).map_or(0.0, |k| boughs(&trees[k], tall))
    };
    let spots = layout::arrange(film, &sizes, &skirt, land);
    for (t, p) in things.iter().zip(&spots) {
        let p = [p[0], ground(p[0], p[2]), p[2]];
        if let Some(a) = players.iter().position(|q| q.name == t.name) { players[a].home = p; }
        if let Some(k) = tree_names.iter().position(|n| *n == t.name) {
            let tree = &mut trees[k];
            let by = sub(p, tree.base);
            tree.base = p;
            tree.crown = add(tree.crown, by);
            for q in tree.pos.iter_mut().chain(tree.leaves.iter_mut().map(|l| &mut l.p)).chain(tree.lobes.iter_mut().map(|l| &mut l.c)) { *q = add(*q, by); }
        }
    }
    for (i, t) in things.iter().enumerate() {
        let Some(prop) = props.iter_mut().find(|p| p.name == t.name) else { continue };
        let on = t.at.as_ref().filter(|(how, _)| *how == arveni::model::How::On).map(|(_, n)| n.as_str());
        let wearer = on.and_then(|n| players.iter().position(|p| p.name == n));
        let tree = on.and_then(|n| tree_names.iter().position(|m| m == n));
        let p = spots[i];
        prop.start = match (wearer, tree) { (Some(a), _) => Start::Worn(a), (_, Some(k)) => Start::Tree(k), _ => Start::Ground([p[0], ground(p[0], p[2]), p[2]]) };
        prop.made_for(wearer.map(|a| players[a].head));
    }
}

impl Story {
    pub fn rehearse(c: &Cast) -> Story {
        let n = c.players.len();
        let mut s = Story { scenes: Vec::new(), beats: vec![Vec::new(); n], props: Vec::new(), steps: Vec::new(), gifts: Vec::new(), veers: Vec::new() };
        for p in c.props {
            let act = match p.start { Start::Worn(a) => PropDo::Worn(a), Start::Ground(q) => PropDo::Lie(q), Start::Tree(tree) => PropDo::Hang { tree } };
            s.props.push(vec![PropBeat { t: f64::MIN, shot: 0, act }]);
        }
        let mut pos: Vec<V3> = c.players.iter().map(|p| flat(p.home)).collect();
        let (mut chasing, mut asleep, mut lost): (Vec<Option<usize>>, Vec<bool>, Vec<Option<(usize, f64)>>) = (vec![None; n], vec![false; n], vec![None; n]);
        // A jump or a walk that a cut interrupts is finished in the next shot
        let mut underway: Vec<Vec<Move>> = vec![Vec::new(); n];
        let rides: Vec<Option<std::sync::Arc<Ride>>> = c.players.iter().enumerate().map(|(a, me)| me.built.as_ref().map(|m| {
            let others = c.players.iter().enumerate().filter(|(b, _)| *b != a).map(|(_, p)| (p.home, p.r));
            let spot = |name: &str| match c.look(name)? { Look::Actor(b) => Some((c.players[b].home, c.players[b].r)), Look::Tree(k) => Some((c.trees[k].base, c.trees[k].trunk_r)), Look::Prop(h) => Some((flat(s.prop_spot_at_rest(c, h)), 0.3)), _ => None };
            std::sync::Arc::new(Ride::new(m, &me.name, me.home, &Course { film: c.film, ground: c.ground, posts: trunks(c).into_iter().chain(others).collect(), spot: &spot }))
        })).collect();
        for (i, shot) in c.film.shots.iter().enumerate() {
            let (start, end) = (shot.start, shot.start + shot.dur);
            s.scenes.push(Scene { start, end, tracks: pos.iter().zip(&mut underway).zip(&rides).map(|((p, m), r)| Track { from: *p, moves: std::mem::take(m), ride: r.clone() }).collect() });
            // What the last shot left unfinished goes on, unless this one opens with something else
            let mut events: Vec<(f64, usize, Act)> = Vec::new();
            for a in 0..n {
                let mine = |f: &dyn Fn(&Act) -> bool| shot.events.iter().any(|e| e.who == c.players[a].name && e.t < 0.05 && f(&e.act));
                if let Some(h) = chasing[a] {
                    if !mine(&|_| true) { events.push((0.0, a, Act::Chase { target: c.props[h].name.clone() })); }
                }
            }
            let was_running: Vec<bool> = chasing.iter().map(|c| c.is_some()).collect();
            for a in 0..n {
                if let (Some(h), false) = (chasing[a], events.iter().any(|e| e.1 == a && matches!(e.2, Act::Chase { .. }))) {
                    let again = shot.events.iter().any(|e| e.t < 0.05 && matches!(&e.act, Act::Chase { target } if *target == c.props[h].name));
                    if !again { s.let_go(c, h, start, i); }
                }
                chasing[a] = None;
            }
            events.extend(shot.events.iter().filter_map(|e| c.actor(&e.who).map(|a| (e.t, a, e.act.clone())).or_else(|| c.prop(&e.who).map(|h| (e.t, n + h, e.act.clone())))));
            events.sort_by(|a, b| a.0.total_cmp(&b.0));

            for (k, (te, who, act)) in events.iter().enumerate() {
                let (t, a) = (start + te, *who);
                let same = |f: &dyn Fn(&Act) -> bool| events.iter().any(|e| e.1 == a && (e.0 - te).abs() < 0.16 && f(&e.2));
                let early = if *te < 0.05 { start - 1.5 } else { t }; // already so when the shot opens
                if a >= n { // props
                    let h = a - n;
                    let owner = s.owner(h);
                    let chased = events.iter().any(|e| (e.0 - te).abs() < 0.05 && matches!(&e.2, Act::Chase { target } if *target == c.props[h].name));
                    let far = if matches!(act, Act::Tumble) || same(&|e| matches!(e, Act::Tumble)) { 1.0 } else { 0.4 };
                    let lifts = matches!(act, Act::Lift);
                    if !lifts && (same(&|e| matches!(e, Act::Lift)) || chased || matches!(s.props[h].last().map(|b| &b.act), Some(PropDo::Tease { .. }))) { continue; }
                    let from = s.prop_spot(c, h, i, t);
                    let flight = Flight::new(t, from, None, far, &c.props[h], &trunks(c), &Air { ground: c.ground, dir: c.wind.dir, gust: &|t| c.wind.strength(t) });
                    s.props[h].push(PropBeat { t, shot: i, act: PropDo::Fly(flight) });
                    for b in 0..n { // it catches the eye of everyone who is awake
                        if len(flat(sub(pos[b], from))) > 9.0 { continue; }
                        if asleep[b] { if owner == Some(b) { lost[b] = Some((h, t)); } continue; }
                        s.beats[b].push(Beat { t: t + if owner == Some(b) { 0.25 } else { 0.45 }, shot: i, act: Do::Notice(Look::Prop(h)) });
                    }
                    continue;
                }
                let me = &c.players[a];
                // It has its ride, but whatever has a face can show something with it
                if me.built.is_some() && !matches!(act, Act::Doze | Act::Wake | Act::Startle | Act::Smile | Act::Watch { .. }) { continue; }
                let beat = |s: &mut Story, t: f64, act: Do| s.beats[a].push(Beat { t, shot: i, act });
                match act {
                    Act::Doze => {
                        // Nobody sleeps on their feet: whoever walks arrives first
                        let there = s.scenes[i].tracks[a].moves.iter().rev().find_map(|m| if let Move::Glide(Glide { feet: Some(_), t1, .. }) = m { Some(*t1) } else { None }).filter(|t1| *t1 > t);
                        beat(&mut s, there.unwrap_or(if *te < 0.05 { start - 4.0 } else { t }), Do::Doze);
                        asleep[a] = true;
                    }
                    Act::Wake => {
                        beat(&mut s, t, Do::Wake { jolt: same(&|e| matches!(e, Act::Startle)) });
                        asleep[a] = false;
                        if let Some((h, _)) = lost[a].take().filter(|l| t - l.1 < 5.0) { beat(&mut s, t + 0.22, Do::Notice(Look::Prop(h))); }
                    }
                    Act::Startle => { if asleep[a] { beat(&mut s, t, Do::Wake { jolt: true }); asleep[a] = false; } beat(&mut s, t, Do::Startle); }
                    Act::Smile => beat(&mut s, if *te < 0.05 { early } else { t }, Do::Smile),
                    Act::Watch { target } => if let Some(l) = c.look(target) { beat(&mut s, early, Do::Watch(l)); },
                    Act::Wave { target } => if let Some(b) = c.actor(target) {
                        beat(&mut s, t, Do::Wave(b));
                        // Nobody ignores a wave
                        let busy = shot.events.iter().any(|e| e.who == c.players[b].name && start + e.t > t && start + e.t < t + 1.2);
                        if !asleep[b] && !busy { s.beats[b].push(Beat { t: t + 0.6, shot: i, act: Do::Notice(Look::Actor(a)) }); }
                    },
                    Act::Chase { target } => {
                        let Some(h) = c.prop(target) else { continue };
                        let stop = events[k..].iter().find(|e| e.1 == a && e.0 >= *te && matches!(e.2, Act::Leap | Act::Catch { .. } | Act::Doze | Act::Wave { .. } | Act::Wear { .. } | Act::Give { .. } | Act::Glide { .. }) && e.0 > te + 0.05);
                        let leaps = stop.is_some_and(|e| matches!(e.2, Act::Leap | Act::Catch { .. }));
                        let t1 = stop.map_or(end, |e| start + e.0);
                        let here = flat(s.scenes[i].tracks[a].at(t, c.ground).p);
                        let (cut, dir) = (*te < 0.05, if c.wind.dir[0] < 0.0 { -1.0 } else { 1.0 });
                        // A cut into a run may cheat: they come from a few steps back, and pass where the hill's edge shows them best
                        let lane = clamp(0.5 - here[2], -0.9, 0.9);
                        let from = if cut && !was_running[a] { [here[0] - dir * 1.5 * me.s / 0.92, 0.0, here[2] + lane] } else { here };
                        let lane = if cut { 0.0 } else { lane };
                        let dist = Run::speed(me.s) * (t1 - t).max(0.1);
                        let base = [from[0], 0.0, from[2] + lane];
                        let bumps = Bumps::around(base, [dir, 0.0, 0.0], dist + 4.0, &s.in_the_way(c, &pos, a, &[], 0.75 * me.s));
                        let run = |aside: f64| Move::Run(Run { t0: t, t1, from: if cut { add(from, [0.0, 0.0, aside]) } else { from }, dir, dist, lane: if cut { 0.0 } else { lane + aside }, bumps: bumps.clone(), cut });
                        s.go(c, i, a, t, &run);
                        s.beats[a].push(Beat { t: if cut { start - 1.5 } else { t }, shot: i, act: Do::Chase(h) });
                        if !matches!(s.props[h].last().map(|b| &b.act), Some(PropDo::Tease { .. })) { s.props[h].push(PropBeat { t, shot: i, act: PropDo::Tease { by: a, cut, until: t1 } }); }
                        else if let Some(PropBeat { act: PropDo::Tease { until, .. }, .. }) = s.props[h].last_mut() { *until = t1; }
                        if !leaps { if t1 >= end - 1e-6 { chasing[a] = Some(h); } else { s.let_go(c, h, t1, i); } }
                    }
                    Act::Leap | Act::Catch { .. } => {
                        let grab = match act { Act::Catch { target } => c.prop(target), _ => events.iter().filter(|e| e.1 == a && e.0 >= *te && e.0 < te + AIR).find_map(|e| if let Act::Catch { target } = &e.2 { c.prop(target) } else { None }) };
                        if s.beats[a].last().is_some_and(|b| b.shot == i && matches!(b.act, Do::Leap { .. }) && t - b.t < AIR) || matches!(act, Act::Catch { .. }) && same(&|e| matches!(e, Act::Leap)) { continue; }
                        let step = s.scenes[i].tracks[a].at(t - 1e-6, c.ground);
                        let running = step.run > 0.5;
                        let from = flat(step.p);
                        let (dir, to) = if running {
                            // If somebody stands in the way it lands shorter, further, or passes beside them
                            let (d, far) = (step.dir.unwrap_or([-1.0, 0.0, 0.0]), 2.4 * me.s / 0.92);
                            let ways = s.in_the_way(c, &pos, a, &[], me.r);
                            let clash = |to: V3| [0.25, 0.5, 0.75, 1.0].iter().flat_map(|k| { let p = mix3(from, to, *k); ways.iter().map(move |(q, r)| (r - len(flat(sub(*q, p)))).max(0.0)) }).sum::<f64>();
                            let spots = [0.0, 0.7, -0.7, 1.3, -1.3].iter().flat_map(|z| [1.0, 0.8, 1.2, 0.6].map(|k| mad(mad(from, d, far * k), [0.0, 0.0, *z], 1.0)));
                            let best = spots.map(|p| (clash(p), p)).reduce(|a, b| if b.0 < a.0 - 1e-6 { b } else { a });
                            (d, best.map_or(from, |b| b.1))
                        } else if let Some(h) = grab {
                            let way = flat(sub(s.prop_spot(c, h, i, t), from));
                            let d = if len(way) < 0.1 { [-1.0, 0.0, 0.0] } else { norm(way) };
                            (d, mad(from, d, clamp(len(way) - 0.4 * me.s, 0.0, 3.4))) // it jumps to the prop, and the wind brings the prop the rest of the way
                        } else { ([-1.0, 0.0, 0.0], from) };
                        // Somebody small doesn't jump as high as a grown one, or the camera would lose them
                        let up = if running || grab.is_some() { 1.3 } else { 1.0 } * clamp(me.tall / 1.06, 0.3, 1.0);
                        s.scenes[i].tracks[a].moves.push(Move::Leap { t0: t, from, to, dir, up, running, gait: step.gait });
                        s.beats[a].push(Beat { t, shot: i, act: Do::Leap { running, catch: grab.is_some() } });
                        chasing[a] = None;
                        if let Some(h) = grab { s.props[h].push(PropBeat { t, shot: i, act: PropDo::Caught { by: a, side: if dir[0] < 0.0 { -1.0 } else { 1.0 } } }); }
                        else if running { if let Some(h) = (0..c.props.len()).find(|h| matches!(s.props[*h].last().map(|b| &b.act), Some(PropDo::Tease { by, .. }) if *by == a)) { s.let_go(c, h, t, i); } }
                    }
                    Act::Wear { target } => if let Some(h) = c.prop(target) {
                        beat(&mut s, t, Do::Wear(h));
                        s.props[h].push(PropBeat { t, shot: i, act: PropDo::Wear { by: a } });
                    },
                    Act::Give { target, to } => {
                        let (Some(h), Some(b)) = (c.prop(target), c.actor(to)) else { continue };
                        let worn = !matches!(s.props[h].last().map(|b| &b.act), Some(PropDo::Caught { .. }));
                        let there = s.scenes[i].tracks[b].at(t + 1.8, c.ground).p;
                        let far = len(flat(sub(there, s.scenes[i].tracks[a].at(t + 1.0, c.ground).p))) - c.players[b].ahead > 2.0 * me.s + 0.2;
                        let skip = if worn { 0.0 } else { 0.55 }; // already in hand
                        let land = t - skip + if far { 1.55 + clamp(0.35 + 0.09 * len(flat(sub(there, pos[a]))), 0.5, 1.1) } else { 2.2 };
                        s.beats[a].push(Beat { t: t - skip, shot: i, act: Do::Give { prop: h, to: b, land, worn } });
                        if !asleep[b] { s.beats[b].push(Beat { t: t - skip, shot: i, act: Do::Receive { prop: h, from: a, land } }); }
                        s.props[h].push(PropBeat { t: t - skip, shot: i, act: PropDo::Give { by: a, to: b, worn, far, land } });
                        s.gifts.push((t, land));
                    }
                    Act::Glide { target } => {
                        let Some(look) = c.look(target) else { continue };
                        let arms = me.arms();
                        if arms && asleep[a] { beat(&mut s, t, Do::Wake { jolt: false }); asleep[a] = false; }
                        // Whoever still runs or flies comes to a stop before they walk
                        let ready = match s.scenes[i].tracks[a].moves.last() { Some(Move::Leap { t0, .. }) => t0 + AIR + 0.35, Some(Move::Run(r)) => r.t1 + 0.4, _ => t };
                        let (cut, t) = (*te < 0.05 && ready <= t, t.max(ready));
                        let here = flat(s.scenes[i].tracks[a].at(t, c.ground).p);
                        let to = s.beside(c, &pos, a, here, look, i, end);
                        let way = flat(sub(to, here));
                        let dist = len(way);
                        // On the far side of somebody: then around them, not through them
                        let around = matches!(look, Look::Actor(b) if passes(here, to, s.scenes[i].tracks[b].end(end, c.ground)) < 0.8 * (me.r + c.players[b].r));
                        if dist < 0.12 { beat(&mut s, t, Do::Notice(look)); continue; }
                        // Many arms can hurry, but only a chase is a run
                        let (cruise, top) = if arms { (1.03, 1.7) } else { (1.2, 2.6) };
                        let (cruise, top) = (cruise * me.tall.clamp(0.4, 1.6).sqrt(), top * me.tall.clamp(0.4, 1.6).sqrt());
                        // Arrive in time for the end of the shot if that is possible, or keep going in the next one
                        let room = end - t - 0.7;
                        let long = (dist / cruise + 0.6).min(room.max(dist / top + 0.4)).max(0.7);
                        let hops = if me.hops { (dist / (0.75 * me.tall.clamp(0.4, 1.6))).ceil().max(1.0).min((long / 0.42).ceil()) as u32 } else { 0 };
                        let mut things = s.in_the_way(c, &pos, a, if around { &[] } else { std::slice::from_ref(&look) }, me.r * 0.8);
                        // A pine is walked around outside its low boughs, or the prop stays in them
                        if arms { for (k, (way, tree)) in things.iter_mut().zip(c.trees).enumerate() { if look != Look::Tree(k) { way.1 = way.1.max(boughs(tree, me.tall) + 0.6 * me.r); } } }
                        let bumps = Bumps::around(here, norm(way), dist, &things);
                        let wave = me.made.as_ref().map_or(0.5, |m| m.long * 0.5).max(0.25);
                        let way = Glide { t0: t, t1: t + long, from: here, to, bumps, lane: 0.0, hops, high: 0.3 * me.tall, wave, cut, feet: None };
                        let feet = me.body.as_ref().map(|b| Gait::new(t, t + long, b, |t| way.covered(t).0));
                        let glide = |lane: f64| Move::Glide(Glide { lane, feet: feet.clone(), ..way.clone() });
                        s.go(c, i, a, t, &glide);
                        s.beats[a].push(Beat { t, shot: i, act: Do::Glide { to: look, end: t + long } });
                        if let Look::Actor(b) = look { // the visited one looks up when they come close, unless told otherwise
                            let told = shot.events.iter().any(|e| e.who == c.players[b].name && start + e.t > t && matches!(e.act, Act::Watch { .. } | Act::Wave { .. }));
                            if !asleep[b] && !told && t + long < end { s.beats[b].push(Beat { t: t + long - 0.9, shot: i, act: Do::Notice(Look::Actor(a)) }); }
                        }
                    }
                    _ => {}
                }
                // Footsteps and positions are read off the finished tracks below
            }
            for a in 0..n {
                s.beats[a].sort_by(|x, y| (x.shot, x.t).partial_cmp(&(y.shot, y.t)).unwrap_or(std::cmp::Ordering::Equal));
                let track = &s.scenes[i].tracks[a];
                pos[a] = track.end(end, c.ground);
                let now = track.moves.iter().rposition(|m| m.start() <= end).unwrap_or(0);
                underway[a] = track.moves.iter().skip(now).filter(|m| match m { Move::Leap { t0, .. } => t0 + AIR + 1.1 > end, Move::Glide(g) => g.t1 > end, _ => false }).cloned().collect();
                s.footsteps(c, i, a);
            }
        }
        s.steps.sort_by(|a, b| a.0.total_cmp(&b.0));
        s
    }

    /// Sets off, keeping to one side when others are on the same way at the same time
    fn go(&mut self, c: &Cast, shot: usize, a: usize, t0: f64, way: &dyn Fn(f64) -> Move) {
        let scene = &self.scenes[shot];
        let crowd = |m: &Move| {
            let mine = Track { from: scene.tracks[a].from, moves: vec![m.clone()], ride: None };
            // a little beyond the cut too, for whoever is still on the way then
            (1..=((scene.end + 3.0 - t0) * 8.0) as usize).map(|k| {
                let t = t0 + k as f64 / 8.0;
                let p = mine.end(t, c.ground);
                scene.tracks.iter().enumerate().filter(|(b, _)| *b != a).map(|(b, tr)| (c.players[a].r + c.players[b].r - len(sub(tr.end(t, c.ground), p))).max(0.0)).sum::<f64>()
            }).sum::<f64>()
        };
        let step = c.players[a].r + c.players.iter().enumerate().filter(|(b, _)| *b != a).map(|(_, p)| p.r).fold(0.0, f64::max) + 0.1;
        let mut best = (f64::MAX, way(0.0));
        for k in [0.0, 0.6, -0.6, 1.1, -1.1, 1.7, -1.7] {
            let m = way(k * step);
            let cost = crowd(&m);
            if cost < best.0 - 1e-3 { best = (cost, m); }
            if best.0 < 1e-3 { break; }
        }
        self.scenes[shot].tracks[a].moves.push(best.1);
    }

    fn footsteps(&mut self, c: &Cast, i: usize, a: usize) {
        let scene = &self.scenes[i];
        let track = &scene.tracks[a];
        if !track.moving() || track.ride.is_some() { return; }
        let me = &c.players[a];
        let stride = STRIDE_LENGTH * if me.made.is_some() { me.tall } else { 1.0 };
        let walks = me.made.as_ref().is_none_or(|m| m.legs);
        let (mut last, mut up) = ((track.at(scene.start, c.ground).gait / stride * 4.0).floor() as i64, false);
        let mut found = Vec::new();
        for k in 1..((scene.end - scene.start) * 240.0) as usize {
            let t = scene.start + k as f64 / 240.0;
            let s = track.at(t, c.ground);
            if s.hop > 0.02 { up = true; } else if up { up = false; found.push((t, a)); }
            if s.air > 0.0 || !walks || me.hops || me.arms() && s.glide > 0.0 { continue; }
            let n = (s.gait / stride * 4.0).floor() as i64;
            if n > last { last = n; if s.run > 0.3 || s.glide > 0.05 { found.push((t, a)); } }
        }
        // So many feet land too close together to hear each one: two of every four are heard
        found.extend(crate::walk::walks(track).iter().flat_map(|w| &w.3).filter(|p| matches!(p.arm % 4, 0 | 3) && p.land >= scene.start && p.land < scene.end).map(|p| (p.land, a)));
        self.steps.extend(found);
    }

    /// The chase is over and nobody has the prop: the wind keeps it
    fn let_go(&mut self, c: &Cast, h: usize, t: f64, shot: usize) {
        if !matches!(self.props[h].last().map(|b| &b.act), Some(PropDo::Tease { .. })) { return; }
        let seen = if shot > 0 && t <= self.scenes[shot].start + 1e-6 { shot - 1 } else { shot };
        let (a, b) = (self.prop_spot(c, h, seen, t - 0.05), self.prop_spot(c, h, seen, t));
        let v = mul(sub(b, a), 20.0);
        let flight = Flight::new(t, b, Some([clamp(v[0], -3.5, 3.5), clamp(v[1], -1.0, 1.0), clamp(v[2], -1.0, 1.0)]), 1.0, &c.props[h], &trunks(c), &Air { ground: c.ground, dir: c.wind.dir, gust: &|t| c.wind.strength(t) });
        self.props[h].push(PropBeat { t, shot, act: PropDo::Fly(flight) });
    }

    /// Where one part of something built is
    pub fn part_spot(&self, c: &Cast, a: usize, i: usize, shot: usize, t: f64) -> V3 {
        match (&c.players[a].built, &self.scenes[shot].tracks[a].ride) { (Some(m), Some(r)) => r.motion(t, |now| m.part(&now, i)), _ => c.players[a].home }
    }
    /// Where a prop is before anything happens
    fn prop_spot_at_rest(&self, c: &Cast, h: usize) -> V3 { match c.props[h].start { Start::Ground(p) => p, Start::Worn(a) => c.players[a].home, Start::Tree(k) => c.trees[k].base } }
    /// Who has a prop on or in hand
    pub fn carrier(&self, _c: &Cast, h: usize, shot: usize, t: f64) -> Option<usize> {
        let b = self.props[h].iter().rev().find(|b| b.shot <= shot && b.t <= t)?;
        match b.act { PropDo::Worn(a) | PropDo::Caught { by: a, .. } | PropDo::Wear { by: a } => Some(a), PropDo::Give { by, to, land, .. } => Some(if t < land { by } else { to }), _ => None }
    }
    /// How much a head has made room for a prop
    pub fn covered(&self, a: usize, shot: usize, t: f64) -> f64 {
        self.props.iter().map(|beats| {
            let Some(k) = beats.iter().rposition(|b| b.shot <= shot && b.t <= t) else { return 0.0 };
            let was = k > 0 && matches!(beats[k - 1].act, PropDo::Worn(b) | PropDo::Wear { by: b } | PropDo::Give { to: b, .. } if b == a);
            match beats[k].act {
                PropDo::Worn(b) if b == a => 1.0,
                PropDo::Wear { by } if by == a => smooth(0.0, 0.5, t - beats[k].t),
                PropDo::Give { to, land, .. } if to == a => smooth(land - 0.75, land - 0.3, t),
                PropDo::Give { .. } if was => 1.0 - smooth(0.6, 1.1, t - beats[k].t),
                _ if was => 1.0 - smooth(0.0, 0.3, t - beats[k].t),
                _ => 0.0,
            }
        }).fold(0.0, f64::max)
    }

    fn owner(&self, h: usize) -> Option<usize> {
        match self.props[h].last().map(|b| &b.act) {
            Some(PropDo::Worn(a) | PropDo::Caught { by: a, .. } | PropDo::Wear { by: a } | PropDo::Give { to: a, .. }) => Some(*a),
            _ => None,
        }
    }

    /// The same with the edge of what they have on their head
    fn front(&self, c: &Cast, a: usize) -> f64 {
        let me = &c.players[a];
        (0..c.props.len()).filter(|h| self.owner(*h) == Some(a)).map(|h| me.brow + 0.39 * c.props[h].broad() * c.props[h].worn(me.head)).fold(me.front, f64::max)
    }

    fn in_the_way(&self, c: &Cast, pos: &[V3], me: usize, but: &[Look], r: f64) -> Vec<(V3, f64)> {
        let mut out: Vec<(V3, f64)> = trunks(c).into_iter().map(|(p, tr)| (p, tr + r + 0.15)).collect();
        let last = self.scenes.last();
        for (b, p) in pos.iter().enumerate() {
            if b == me || but.contains(&Look::Actor(b)) { continue; }
            // where they stand, or where they are going
            let to = last.map_or(*p, |s| s.tracks[b].end(s.end + 9.0, c.ground));
            out.push((to, c.players[b].r + r + 0.15));
        }
        out
    }

    /// A good place to stop next to something: close enough to talk, side by side for the camera
    #[allow(clippy::too_many_arguments)]
    fn beside(&self, c: &Cast, pos: &[V3], a: usize, here: V3, look: Look, shot: usize, t: f64) -> V3 {
        let me = &c.players[a];
        let (goal, room) = match look {
            Look::Actor(b) => (self.scenes[shot].tracks[b].end(t, c.ground), if !c.players[b].arms() { c.players[b].ahead.max(c.players[b].r) + 0.1 } else { 1.16 * c.players[b].room() }),
            Look::Prop(h) => (flat(self.prop_spot(c, h, shot, t)), 0.45),
            Look::Tree(k) if me.arms() && boughs(&c.trees[k], me.tall) > 0.0 => (flat(c.trees[k].base), boughs(&c.trees[k], me.tall) - 0.16),
            Look::Tree(k) => { let tree = &c.trees[k]; (add(flat(tree.base), [-0.16 * tree.spread, 0.0, 0.26 * tree.spread + 0.4]), 0.3) }
            _ => return here,
        };
        let d = room + if me.arms() { 0.95 * me.room() } else { me.ahead.max(me.r * 0.7) } + 0.16;
        // Between two faces there is always a little air, props and snouts included
        let air = if let Look::Actor(b) = look { self.front(c, a) + self.front(c, b) + 0.14 } else { 0.0 };
        // Already beside them: then it is enough to look
        let close = (me.r + if let Look::Actor(b) = look { c.players[b].r } else { 0.0 } + 0.1).max(air);
        if me.arms() && (close..d.max(air) + 0.3).contains(&len(flat(sub(here, goal)))) { return here; }
        // The others count where they will be standing
        let pos: Vec<V3> = (0..pos.len()).map(|b| self.scenes[shot].tracks[b].end(self.scenes[shot].end + 9.0, c.ground)).collect();
        let from = flat(sub(here, goal));
        let side = if from[0].abs() < 0.3 { if goal[0] > 1.0 { -1.0 } else { 1.0 } } else { from[0].signum() };
        let tilt = clamp(from[2] / from[0].abs().max(0.5), -0.3, 0.3);
        // the first free place, starting on the side they come from
        let mut best = (here, f64::MAX);
        for (k, (sx, z)) in [(side, tilt), (side, tilt + 0.55), (side, tilt - 0.55), (-side, tilt), (-side, 0.5), (side, 1.4), (-side, 1.4)].into_iter().enumerate() {
            // and it has to be seen, from the front and from where cameras like to stand: whoever is closer to the viewer or further away stands further aside
            let aside = (sx * VIEW.cos() - z * VIEW.sin()).abs().min(1.0) / 1.0f64.hypot(z);
            let d = d.max(air / if z.abs() < 1.0 { aside } else { 1.0 });
            let p = add(goal, mul(norm([sx, 0.0, z]), d));
            let clash: f64 = pos.iter().enumerate().filter(|(b, _)| *b != a && look != Look::Actor(*b)).map(|(b, q)| (c.players[b].r + me.r + 0.2 - len(flat(sub(*q, p)))).max(0.0)).sum::<f64>()
                + trunks(c).iter().zip(c.trees).map(|((q, r), tree)| (r + me.r + 0.15).max(if me.arms() { boughs(tree, me.tall) + 0.8 * me.r } else { 0.0 }) - len(flat(sub(*q, p)))).map(|d| d.max(0.0)).sum::<f64>();
            // Nobody should end up in front of somebody else's face either
            let hides: f64 = pos.iter().enumerate().filter(|(b, _)| *b != a).map(|(b, q)| (0.8 * (c.players[b].r + me.r) - (q[0] - p[0]).abs()).max(0.0)).sum();
            // and the way there should not lead through the one they visit
            let mut through = (0.8 * d - passes(here, p, goal)).max(0.0);
            // or through whoever stands with them
            if me.arms() { through += pos.iter().enumerate().filter(|(b, q)| *b != a && look != Look::Actor(*b) && len(flat(sub(**q, goal))) < 3.0).map(|(b, q)| (0.9 * (c.players[b].r + me.r) - passes(here, p, *q)).max(0.0)).sum::<f64>(); }
            let cost = clash * 20.0 + hides + through * 3.0 + k as f64 * 0.1;
            if cost < best.1 { best = (p, cost); }
        }
        best.0
    }

    /// Every time the wind has this prop, until somebody catches it or it comes down. A chase and the flight after it are one.
    pub fn stretches(&self, h: usize, end: f64) -> Vec<Stretch> {
        let mut out: Vec<Stretch> = Vec::new();
        for (k, b) in self.props[h].iter().enumerate() {
            let next = self.props[h].get(k + 1).map_or(end, |n| n.t);
            let (to, free, lands) = match &b.act { PropDo::Fly(f) => (f.down.min(next), false, f.down <= next), PropDo::Tease { cut, .. } => (next, *cut, false), _ => continue };
            let home = lands && (k + 1 < self.props[h].len() || self.beats.iter().flatten().any(|n| n.t > b.t && matches!(n.act, Do::Glide { to: Look::Prop(g), .. } if g == h)));
            match out.last_mut().filter(|o| !o.lands && b.t <= o.to + 1e-9) { Some(o) => (o.to, o.lands, o.home) = (to, lands, home), None => out.push(Stretch { from: b.t, to, free, lands, home }) }
        }
        out
    }
    /// Where the wind would have it now, during the beat that began at `began`, and where it really takes it
    fn aside(&self, c: &Cast, h: usize, began: f64, t: f64, p: V3) -> V3 {
        let Some(v) = self.veers.get(h).and_then(|v| v.iter().find(|v| v.from <= began && began < v.to)) else { return p };
        let q = add(p, v.at(t));
        [q[0], q[1] + (c.ground)(q[0], q[2]) - (c.ground)(p[0], p[2]), q[2]]
    }

    /// Where a prop roughly is, before anybody has been posed
    pub fn prop_spot(&self, c: &Cast, h: usize, shot: usize, t: f64) -> V3 {
        self.prop(c, h, shot, t, &|a| {
            let me = &c.players[a];
            let root = self.scenes[shot].tracks[a].at(t, c.ground).p;
            Crown { p: add(root, [0.0, me.tall, 0.0]), up: Y, r: me.head, dome: me.head, sunk: 0.0, yaw: 0.0, root, s: me.s, bob: 0.0 }
        }).0.p
    }

    /// The prop right now, and the arms that hold it
    pub fn prop(&self, c: &Cast, h: usize, shot: usize, t: f64, crown: &dyn Fn(usize) -> Crown) -> (PropPose, Vec<(usize, Reach)>) {
        let beats = &self.props[h];
        let k = beats.iter().rposition(|b| b.shot <= shot && b.t <= t).unwrap_or(0);
        // The wind starts to bring it into reach a little before the leap
        let soon = beats.get(k + 1).is_some_and(|n| matches!(n.act, PropDo::Caught { .. }) && t > n.t - 0.65);
        self.prop_during(c, h, k + soon as usize, shot, t, crown)
    }

    fn prop_during(&self, c: &Cast, h: usize, k: usize, shot: usize, t: f64, crown: &dyn Fn(usize) -> Crown) -> (PropPose, Vec<(usize, Reach)>) {
        let (beat, what) = (&self.props[h][k], &c.props[h]);
        let size = what.scale;
        let gust = c.wind.strength(t);
        let before = |t: f64| if k == 0 { None } else { Some(self.prop_during(c, h, k - 1, shot, t, crown)) };
        let loose = |p, up, turn| PropPose { p, up, turn, scale: size, mode: PropMode::Air, owner: None };
        let worn = |a: usize| {
            let w = crown(a);
            // The wind works at it for a moment before it goes
            let q = self.props[h].get(k + 1).filter(|n| matches!(n.act, PropDo::Fly(_)) && n.shot == shot).map_or(-9.0, |n| t - n.t);
            let wobble = smooth(-0.65, 0.0, q);
            let tilt = 0.1 - if q > -9.0 { 0.1 + 0.3 * wobble * (0.6 + 0.5 * (q * 26.0).sin()) } else { 0.0 };
            let side = norm([w.up[1], -w.up[0], 0.0]);
            let (fit, scale) = (what.fit(w.r), what.worn(w.r));
            let higher = what.higher(scale, w.r, w.dome, w.sunk);
            let tilt = tilt + 0.3 * (1.0 - (scale / fit).min(fit / scale));
            PropPose {
                p: mad(w.p, w.up, 0.05 * wobble * w.s + w.bob + higher), up: norm(add(w.up, add(mul(side, tilt), mul(c.wind.dir, 0.12 * gust)))), turn: 0.3,
                scale, mode: PropMode::Worn, owner: Some(a),
            }
        };
        let edge = |p: V3, s: f64| mad(p, norm([1.0, 0.0, 0.45]), 0.3 * what.span(s));
        let q = t - beat.t;
        match &beat.act {
            PropDo::Worn(a) => (worn(*a), vec![]),
            PropDo::Lie(p) => {
                // Gusts tug at it
                let tug = 0.16 * gust * (0.5 + 0.5 * noise(t * 2.4, h as f64 + 3.0, 0.0)) * smooth(0.4, 0.8, gust);
                (loose(add(*p, [0.0, 0.02 + 0.3 * tug * what.broad() * size, 0.0]), norm(mad(Y, c.wind.dir, tug)), 0.3), vec![])
            }
            PropDo::Hang { tree } => {
                // on an outer mass of leaves, low and toward the viewer
                let tr = &c.trees[*tree];
                let p = tr.lobes.iter().min_by(|a, b| (a.c[1] - 0.5 * a.c[2]).total_cmp(&(b.c[1] - 0.5 * b.c[2]))).map_or(tr.crown, |l| add(l.c, [0.0, l.r * 0.72, l.r * 0.5]));
                (loose(p, norm(add([0.12, 1.0, 0.2], mul(c.wind.dir, 0.2 * gust))), 0.3), vec![])
            }
            PropDo::Fly(f) => {
                let (p, up, turn) = f.at(t);
                let p = self.aside(c, h, beat.t, t, p);
                let was = if q < 0.16 { before(t) } else { None };
                let Some((a, _)) = was else { return (loose(p, up, turn), vec![]) };
                let w = smooth(-0.02, 0.16, q);
                (PropPose { p: mix3(a.p, p, w), up: norm(mix3(a.up, up, w)), turn: mix(a.turn, turn, w), scale: mix(a.scale, size, w), mode: PropMode::Air, owner: None }, vec![])
            }
            PropDo::Tease { by, cut, until } => {
                let k = c.players[*by].s / 0.92;
                // A cut may fall between the chase and the catch: then the last run still counts
                let lead = self.scenes[..=shot].iter().rev().flat_map(|s| s.tracks[*by].moves.iter().rev()).find_map(|m| match m { Move::Run(r) if r.cut || r.t0 <= t + 1e-6 => Some(r), _ => None });
                let Some(run) = lead else { return (loose(crown(*by).p, Y, 0.0), vec![]) };
                let ahead = run.covered(t.min(until - 0.01)) + (1.75 + 0.35 * (q * 1.9).sin()) * k;
                let (p, _) = run.place(ahead);
                let z = p[2] + (-0.15 + 0.35 * (q * 1.6).sin()) * k;
                let free = loose(self.aside(c, h, beat.t, t, [p[0], (c.ground)(p[0], run.from[2]) + (1.95 + 0.42 * (q * 2.7 + 0.6).sin()) * k, z]), flutter(q), q * 1.6);
                if *cut || q > 0.9 { return (free, vec![]); }
                let w = smooth(0.0, 0.9, q);
                let Some((a, _)) = before(t) else { return (free, vec![]) };
                (PropPose { p: add(mix3(a.p, free.p, w), arc(w, 0.3)), up: norm(mix3(a.up, free.up, w)), turn: mix(a.turn, free.turn, w), scale: size, ..free }, vec![])
            }
            PropDo::Caught { by, side } => {
                let me = crown(*by);
                let (s, mid) = (me.s, beat.t + CATCH);
                let track = &self.scenes[if t < mid { beat.shot } else { shot }].tracks[*by]; // whoever holds it may walk on, also after a cut
                let root = |t: f64| track.at(t, c.ground).p;
                let since = self.props[h][..k].iter().rev().find(|b| matches!(b.act, PropDo::Tease { .. })).map_or(beat.t, |b| b.t);
                let spin = flutter(mid - since);
                let arm = c.players[*by].arm_at(-side * SIDE);
                let grip = |p: V3| mad(p, norm([-side, 0.0, 0.45]), 0.165 * what.span(s));
                if t < mid {
                    let free = before(t).map_or(loose(me.p, Y, 0.0), |b| b.0);
                    let hold = smooth(beat.t - 0.65, mid, t);
                    let p = mix3(free.p, add(root(mid), [0.42 * s * side, 2.12 * s, 0.3 * s]), hold);
                    let up = if since < beat.t { free.up } else { norm(mix3(free.up, spin, hold)) };
                    return (PropPose { p, up, ..free }, vec![(*by, Reach { arm, amount: smooth(beat.t - 0.05, mid - 0.04, t), to: grip(p), bow: [0.0; 3] })]);
                }
                let after = t - mid;
                let settle = smooth(0.0, 0.9, after);
                let wave = 0.07 * (after * 7.0).sin() * (-after * 1.2).exp();
                let p = add(root(t), [mix(0.42, 0.3, settle) * s * side, mix(2.12, 1.9, settle) * s + me.bob * 0.6 + wave, mix(0.3, 0.36, settle) * s]);
                let up = norm(mix3(spin, [0.18 + wave, 1.0, 0.1], smooth(0.0, 0.5, after)));
                let prop = PropPose { p, up, turn: (mid - since) * 1.6, scale: size, mode: PropMode::Held, owner: Some(*by) };
                (prop, vec![(*by, Reach { arm, amount: 1.0, to: grip(p), bow: [0.0; 3] })])
            }
            PropDo::Wear { by } => {
                let on = worn(*by);
                if q > 1.2 { return (on, vec![]); }
                let Some((was, arms)) = before(t) else { return (on, vec![]) };
                let me = crown(*by);
                let w = smooth(0.0, 0.55, q);
                let p = add(mix3(was.p, on.p, w), arc(w, 0.22 * me.s));
                let prop = PropPose { p, up: norm(mix3(was.up, on.up, w)), turn: mix(was.turn, on.turn, w), scale: mix(was.scale, on.scale, w), mode: if w >= 1.0 { PropMode::Worn } else { PropMode::Held }, owner: Some(*by) };
                let arm = arms.first().map_or_else(|| c.players[*by].arm_at(SIDE), |a| a.1.arm);
                let r = edge(p, me.s * if w >= 1.0 { 1.0 } else { 0.55 });
                let r = if c.players[*by].left(arm) { r } else { [2.0 * p[0] - r[0], r[1], r[2]] };
                (prop, vec![(*by, Reach { arm, amount: 1.0 - smooth(0.6, 1.15, q), to: r, bow: [0.0; 3] })])
            }
            PropDo::Give { by, to, worn: from_head, far, land } => {
                let (a, b, long) = (crown(*by), crown(*to), land - beat.t);
                let on = worn(*to);
                if q > long + 0.9 { return (on, vec![]); }
                let held = if *from_head { None } else { before(t) };
                let start = held.as_ref().map_or_else(|| worn(*by), |h| h.0);
                let way = flat(sub(b.p, a.root));
                let (dist, dir) = (len(way), norm(way));
                let go = if *far { long - clamp(long - 1.55, 0.5, 1.1) } else { 1.38 };
                // Held out between them, a little above both heads, and toward the viewer so it hides no face
                let high = (a.p[1] - a.root[1] - 0.02 * a.s).max(b.p[1] + 0.3 * a.s - a.root[1]).max(if c.players[*to].made.is_some() { b.root[1] + 1.25 * c.players[*to].tall - a.root[1] } else { 0.0 });
                let reach = if *far { 0.95 * a.s } else { (dist * 0.56).min(1.25 * a.s) };
                let nudge = 0.035 * a.s * (q * 9.0).sin() * smooth(1.0, 1.15, q) * (1.0 - smooth(go - 0.1, go, q));
                let wind_up = if *far { -0.32 * a.s * smooth(go - 0.32, go - 0.1, q) * (1.0 - smooth(go - 0.08, go + 0.02, q)) } else { 0.0 };
                let out = add(add(a.root, mul(dir, reach + nudge + wind_up)), [0.0, high + 0.5 * nudge - 0.3 * wind_up.abs(), 0.12 * a.s]);
                let take = if *from_head { smooth(0.5, 1.05, q) } else { smooth(0.55, 1.05, q) };
                let lean = norm(mad(Y, dir, -0.2));
                let mut prop = PropPose { p: add(mix3(start.p, out, take), arc(take, 0.17 * a.s)), up: norm(mix3(start.up, lean, take)), turn: mix(start.turn, 0.3, take), scale: mix(start.scale, size, take), mode: if *from_head && take <= 0.0 { PropMode::Worn } else { PropMode::Held }, owner: Some(*by) };
                if q > go {
                    let w = if *far { clamp01((q - go) / (long - go)) } else { smooth(go, long, q) };
                    let spin = if *far { w * TAU * 1.0 } else { 0.0 };
                    // From hand to head it goes over whatever sticks up there, and comes down from behind it
                    let stalks = (1.12 * c.players[*to].tall - (b.p[1] - b.root[1])).max(0.0);
                    let (over, behind) = (stalks + 0.1 * a.s, clamp01(stalks / (0.25 * b.s)) * on.scale);
                    let up = add(mix3(lean, on.up, w), if *far { mul(rotate([0.28, 0.0, 0.0], Y, w * 14.0), (w * std::f64::consts::PI).sin()) } else { mul(dir, 0.75 * behind.min(1.0) * smooth(0.2, 0.6, w) * (1.0 - smooth(0.75, 1.0, w))) });
                    let p = if *far { add(mix3(out, on.p, w), arc(w, 0.3 + 0.13 * dist)) } else {
                        bezier(out, mad(out, Y, 2.0 * over), mad(mad(on.p, Y, 1.9 * over), dir, 1.1 * behind), on.p, w)
                    };
                    prop = PropPose {
                        p, up: norm(up), turn: 0.3 + spin, scale: mix(size, on.scale, w),
                        mode: if w >= 1.0 { PropMode::Worn } else if *far { PropMode::Air } else { PropMode::Held }, owner: if w >= 1.0 { Some(*to) } else if *far { None } else { Some(*by) },
                    };
                }
                let hold = |p: V3, s: f64| add(p, add(mul(dir, -0.34 * what.broad() * s), [0.0, 0.0, 0.1 * s]));
                let let_go = if *far { go } else { long - 0.12 }; // it drops the last bit by itself
                let hand = if *far && q > go { mad(hold(out, size), dir, 0.35 * smooth(go, go + 0.25, q)) } else { hold(prop.p, prop.scale) };
                let amount = if *from_head { smooth(0.1, 0.5, q) } else { 1.0 } * (1.0 - smooth(let_go + if *far { 0.3 } else { 0.0 }, let_go + 0.62, q));
                let arm = held.and_then(|h| h.1.first().map(|r| r.1.arm)).unwrap_or_else(|| c.players[*by].body.as_ref().map_or(0, |b| b.arm_toward(a.yaw, dir)));
                (prop, vec![(*by, Reach { arm, amount, to: hand, bow: mul(dir, -0.25 * a.s) })])
            }
        }
    }
}

/// How close the straight way from a to b comes to p
fn passes(a: V3, b: V3, p: V3) -> f64 {
    let way = flat(sub(b, a));
    let k = clamp01(dot(flat(sub(p, a)), way) / dot(way, way).max(1e-9));
    len(flat(sub(p, mad(a, way, k))))
}

pub const STRIDE_LENGTH: f64 = 1.45;
/// How far from its stem the boughs of a tree hang down to somebody this tall
fn boughs(tree: &Tree, tall: f64) -> f64 {
    let mut low: Vec<f64> = tree.leaves.iter().filter(|l| l.p[1] - tree.base[1] < tall + 0.3).map(|l| len(flat(sub(l.p, tree.base)))).collect();
    if low.len() < 8 { return 0.0; } // a few stray leaves do no harm
    low.sort_by(f64::total_cmp);
    low[low.len() * 99 / 100]
}
pub fn trunks(c: &Cast) -> Vec<(V3, f64)> { c.trees.iter().map(|t| (flat(t.base), t.trunk_r * 1.2)).collect() }
