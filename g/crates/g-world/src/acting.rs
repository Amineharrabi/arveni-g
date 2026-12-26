//! The performance. Every beat of the script changes the pose; the pose at any moment is all beats so far, in order.
//! Eyes move first, then the head, then the body.
use crate::{flesh::*, made::Poise, moves::*, arms::{Armed, Reach, Skull, SIDE}, story::*, walk::*};
use arveni::model::Frame;
use g_core::*;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct Mouth { pub open: f64, pub smile: f64 }
impl Mouth { fn mix(self, b: Mouth, t: f64) -> Mouth { Mouth { open: mix(self.open, b.open, t), smile: mix(self.smile, b.smile, t) } } }
const fn mouth(open: f64, smile: f64) -> Mouth { Mouth { open, smile } }

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub root: V3, pub vel: V3,
    /// How high the body is carried: 0.2 at rest
    pub body: f64,
    pub yaw: f64, /** The head ahead of the body, for bodies that have a neck */ pub turn: f64,
    pub lean_f: f64, pub lean_x: f64,
    pub lid: f64, pub smile: f64, pub startle: f64, pub mouth: Mouth, pub sleep: f64,
    pub sit: f64, pub run: f64, pub air: f64, pub gait: f64, pub stride: f64,
    pub step: Step,
    pub look: Look, pub look_from: Look, /** Seconds since the eyes moved on */ pub look_t: f64,
}

/// What everybody can see when they act: the stage, the plan, and where the camera is
pub struct Scenery<'a> { pub c: &'a Cast<'a>, pub story: &'a Story, pub eyes: &'a [Vec<V3>], pub light: V3 }
pub const EYE_RATE: f64 = 30.0;

/// 1 almost everywhere, and 0 for what is right behind: there a turn to the left becomes one to the right
fn behind(d: f64) -> f64 { smooth(0.0, 0.5, PI - d.abs()) }
/// Which way to turn for something at this angle from the lens. It goes through zero, so nothing that passes by can make a body flip.
fn side(d: f64) -> f64 { (d / 0.16).tanh() * behind(d) }

/// How much the eyes smile, this long after they began. Fully arched ones can't see, so that lasts for a moment and a little of it stays.
fn beam(since: f64) -> f64 { mix(1.7, 1.12, smooth(0.8, 1.6, since)) }
fn bump(a: f64, b: f64, x: f64) -> f64 { if x <= a || x >= b { 0.0 } else { ((x - a) / (b - a) * PI).sin() } }

impl Scenery<'_> {
    pub fn eye(&self, shot: usize, t: f64) -> V3 {
        let e = &self.eyes[shot];
        let x = clamp((t - self.story.scenes[shot].start) * EYE_RATE, 0.0, (e.len() - 1) as f64);
        let i = (x as usize).min(e.len().saturating_sub(2));
        mix3(e[i], e[(i + 1).min(e.len() - 1)], x - i as f64)
    }
    /// Roughly where something to look at is
    pub fn spot(&self, look: Look, from: V3, shot: usize, t: f64) -> V3 {
        match look {
            Look::Viewer => self.eye(shot, t),
            Look::Actor(b) => { let p = self.story.scenes[shot].tracks[b].at(t, self.c.ground).p; add(p, [0.0, self.c.players[b].face, 0.0]) }
            Look::Prop(h) => self.story.prop_spot(self.c, h, shot, t),
            Look::Tree(k) => self.c.trees[k].crown,
            Look::Part(b, i) => self.story.part_spot(self.c, b, i, shot, t),
            Look::Sky => {
                // Up and to the side where the light is, but never so far that the face is lost
                let cam = heading(flat(sub(self.eye(shot, t), from)));
                let az = cam + 1.45 * (self.light[0] * cam.cos() / 0.1).tanh();
                add(from, [az.sin() * 60.0, 48.0, az.cos() * 60.0])
            }
        }
    }

    /// Who the camera looks at past this one's back
    fn faces(&self, a: usize, shot: usize, t: f64) -> Option<Look> {
        let camera = &self.c.film.shots[shot].camera;
        let carried = |l: Look| if let Look::Prop(h) = l { self.story.carrier(self.c, h, shot, t).map_or(l, Look::Actor) } else { l };
        let find = |n: &String| self.c.look(n).map(carried);
        if camera.past.as_ref().and_then(find) != Some(Look::Actor(a)) { return None; }
        camera.on.first().and_then(find)
    }

    pub fn pose(&self, a: usize, shot: usize, t: f64) -> Pose {
        let me = &self.c.players[a];
        let scene = &self.story.scenes[shot];
        let step = scene.tracks[a].at(t, self.c.ground);
        let root = step.p;
        // Everybody plays toward the lens. Only whoever has it behind them plays toward the other one.
        let other = self.faces(a, shot, t);
        let cam = heading(flat(sub(other.map_or_else(|| self.eye(shot, t), |l| self.spot(l, root, shot, t)), root)));
        let long = other.is_none() && me.made.as_ref().is_some_and(|m| m.shows_side);
        // Which side somebody favors is settled when the shot begins. If it followed whoever is nearest, they would flip.
        let home = scene.tracks[a].from;
        let near = scene.tracks.iter().enumerate().filter(|(b, _)| *b != a && other.is_none()).map(|(_, tr)| tr.from[0] - home[0]).min_by(|x, y| x.abs().total_cmp(&y.abs()));
        let facing = match near { Some(d) => if d < 0.0 { -1.0 } else { 1.0 }, None => if home[0] > 1.5 { -1.0 } else { 1.0 } };
        let frame = self.c.film.shots[shot].camera.frame;
        let wide = frame == Frame::Wide;
        // How far from the lens a long body may turn. The closer we are, the more face we want to see.
        let profile = match frame { Frame::Close => 0.95, Frame::Medium => 1.05, _ => 1.15 };
        // At ease the face is cheated toward the camera. A long body shows its side, or there would be nothing to see.
        let ease = if long { cam + facing * 0.85 } else { cam - if wide { 0.0 } else { clamp(cam * 0.24, -0.1, 0.1) } + if near.is_some_and(|d| d.abs() < 5.0) { facing * 0.16 } else { 0.0 } };
        let toward = |look: Look| {
            if look == Look::Viewer { return if long { cam + facing * 0.62 } else { cam }; }
            let to = flat(sub(self.spot(look, root, shot, t), root));
            let d = wrap(heading(to) - cam);
            let yaw = if long { cam + clamp(0.85 * d.abs(), 0.62, profile) * side(d) } else { { let most = if matches!(look, Look::Prop(_)) { 0.88 } else { 0.7 }; cam + clamp(0.6 * d, -most, most) * behind(d) } };
            mix(ease, yaw, smooth(0.15, 0.9, len(to)))
        };
        // Whoever turns around shows us the face on the way. That also means there is only one way round, so nobody can flip.
        let turn = |from: f64, to: f64, w: f64| cam + mix(wrap(from - cam), wrap(to - cam), w);
        // On the way somewhere, this much of the turn back to the lens is kept
        let cheat = |way: f64, share: f64| { let d = wrap(cam - way); d * share * behind(d) };
        let k = 1.0 - step.run - step.air;
        // A face that always smiles can't smile, so at ease it doesn't
        let mut p = Pose {
            root, vel: step.vel, body: 0.2, yaw: ease, turn: 0.0, lean_f: 0.0, lean_x: 0.0, lid: 0.0, smile: 0.0, startle: 0.0, mouth: mouth(0.0, 0.2), sleep: 0.0,
            sit: k.max(0.0), run: step.run, air: step.air, gait: step.gait, stride: STRIDE_LENGTH, step, look: other.unwrap_or(Look::Viewer), look_from: other.unwrap_or(Look::Viewer), look_t: 9.0,
        };
        let see = |p: &mut Pose, look: Look, q: f64| if q >= 0.0 && p.look != look { p.look_from = p.look; p.look = look; p.look_t = q; };
        let mut alert: f64 = 0.0;
        let late = if long { 0.2 } else { 0.0 }; // a heavy body follows its head
        for b in self.story.beats[a].iter().filter(|b| b.shot <= shot) {
            let q = t - b.t;
            // Seen from behind they have eyes for the other one, whatever they were about before
            if q < -0.6 || other.is_some() && b.shot < shot && !matches!(b.act, Do::Doze | Do::Wake { .. } | Do::Smile | Do::Startle) { continue; }
            match b.act {
                Do::Doze => if q >= 0.0 {
                    let w = smooth(0.0, 1.5, q);
                    p.sleep = mix(p.sleep, 1.0, w);
                    p.startle *= 1.0 - w;
                    p.lean_f -= 0.05 * bump(0.5, 1.0, q); // nods off, catches itself, gives in
                    if w > 0.5 { p.look = Look::Viewer; p.look_t = 9.0; }
                },
                Do::Wake { jolt } => if q >= 0.0 {
                    if jolt { p.sleep *= 1.0 - smooth(0.0, 0.09, q); } else {
                        // One eye, a blink, a good stretch
                        p.sleep *= 1.0 - (0.45 * smooth(0.0, 0.35, q) - 0.3 * bump(0.35, 0.75, q) + 0.55 * smooth(0.7, 1.2, q)).max(0.0);
                        p.body += 0.09 * bump(0.6, 2.0, q);
                        p.lean_f -= 0.12 * bump(0.6, 1.9, q);
                        p.mouth = p.mouth.mix(mouth(0.9, 0.3), bump(0.55, 1.7, q).powf(0.7));
                        p.lid += 0.7 * bump(0.7, 1.6, q);
                    }
                },
                Do::Startle => if q >= 0.0 {
                    let (up, calm, over) = (smooth(0.0, 0.1, q), smooth(0.5, 1.1, q), 1.0 - smooth(3.2, 4.8, q));
                    p.startle = (1.0 - calm * 0.65) * over;
                    p.body += (0.16 * up - 0.05 * calm) * over;
                    p.mouth = p.mouth.mix(mouth(mix(1.0, 0.6, calm), 0.0), over);
                    p.smile = mix(p.smile, 0.0, over);
                },
                Do::Notice(look) => if q >= 0.0 {
                    p.yaw = turn(p.yaw, toward(look), 0.3 * smooth(0.12, 0.6, q));
                    see(&mut p, look, q);
                    alert = alert.max(0.02 * smooth(0.05, 0.3, q));
                },
                Do::Watch(look) => if q >= 0.0 {
                    let known = p.look == look;
                    let w = if known { smooth(late, late + 0.4, q) } else { smooth(0.1 + late, 0.55 + 1.5 * late, q) };
                    let flies = matches!(look, Look::Prop(_)) && p.startle > 0.0;
                    let away = if flies { smooth(b.t + 1.1, self.story.scenes[b.shot].end, t) } else { 0.0 };
                    let to = toward(look);
                    // Turning all the way around takes a long body a while
                    let w2 = if long { mix(w, smooth(0.2, 2.0, q), smooth(1.1, 1.9, wrap(to - p.yaw).abs())) } else { w };
                    p.yaw = turn(p.yaw, to, w2);
                    let (f, x) = match look { Look::Sky => (-0.3, 0.05 * facing), Look::Viewer => (0.05, 0.08), _ if flies => (0.16 + 0.12 * away, 0.0), _ => (0.07, 0.03) };
                    p.lean_f = mix(p.lean_f, f, w);
                    p.lean_x = mix(p.lean_x, x, w);
                    if flies { p.mouth.open = mix(p.mouth.open, 0.32, away); }
                    if look == Look::Sky { p.mouth = p.mouth.mix(mouth(0.16, 0.75), 0.8 * w); p.smile = mix(p.smile, 0.55, w); }
                    see(&mut p, look, q);
                    alert = alert.max(0.04 * w);
                },
                Do::Smile => if q >= 0.0 {
                    let (w, calm) = (smooth(0.0, 0.35, q), smooth(2.6, 4.2, q));
                    p.smile = mix(p.smile, beam(q - 0.35), w);
                    p.mouth = p.mouth.mix(mouth(mix(0.34, 0.1, calm), 1.5), w);
                    p.lid = mix(p.lid, -0.06, w);
                    p.startle *= 1.0 - w;
                    p.body += 0.06 * (q * 9.0).sin() * (-q * 2.4).exp(); // happiness bounces
                    p.lean_x = mix(p.lean_x, 0.07 * facing, w * (1.0 - 0.5 * calm));
                },
                Do::Wave(b) => if q >= 0.0 {
                    let (w, e) = (smooth(0.05, 0.5, q), smooth(0.1, 0.45, q) * (1.0 - smooth(1.9, 2.4, q)));
                    see(&mut p, Look::Actor(b), q);
                    p.yaw = turn(p.yaw, toward(Look::Actor(b)), w);
                    p.smile = mix(p.smile, beam(q - 0.5), w);
                    p.mouth = p.mouth.mix(mouth(0.16 + 0.3 * e, 1.45), w);
                    p.body += 0.05 * e + 0.018 * (q * 13.0).sin() * e - 0.05 * bump(0.0, 0.25, q);
                    p.lean_x += 0.09 * (q * 6.5).sin() * e;
                    p.lean_f = mix(p.lean_f, 0.08, w);
                },
                Do::Chase(h) => if q >= 0.0 {
                    let w = step.run.max(step.air);
                    if let Some(d) = step.dir {
                        let way = heading(d);
                        let yaw = way + cheat(way, 1.0 / 3.0); // running, but the face stays in the picture
                        p.yaw = turn(p.yaw, yaw, if w >= 1.0 { 1.0 } else { smooth(0.0, 0.3, q) * smooth(0.0, 0.7, w.max(1.0 - smooth(0.0, 0.5, q))) });
                    }
                    let beat = p.gait / p.stride * PI * 4.0;
                    p.lean_f = mix(p.lean_f, 0.34, w) - 0.3 * bump(0.0, 0.3, q);
                    p.body = mix(p.body, 0.34 + 0.045 * beat.sin(), w);
                    p.smile = mix(p.smile, 0.1, w);
                    p.startle *= 1.0 - w;
                    let tau = t - self.story.scenes[b.shot].start;
                    let puff = (1.0 - w) * (1.0 - smooth(1.0, 4.0, q)); // out of breath afterwards
                    p.mouth = p.mouth.mix(mouth(0.5 + 0.2 * (tau * 9.0).sin(), 0.7), w.max(0.8 * puff));
                    see(&mut p, Look::Prop(h), 9.0f64.min(q));
                },
                Do::Leap { running, catch } => {
                    let j = q / AIR;
                    if j < 0.0 {
                        let crouch = if running { smooth(-0.3, -0.05, j) } else { smooth(-0.5, -0.15, j) } * (1.0 - smooth(-0.05, 0.0, j));
                        p.lean_f -= crouch * if running { 0.25 } else { -0.1 };
                        p.body -= crouch * if running { 0.2 } else { 0.17 };
                    } else if j < 1.0 {
                        p.body = 0.3;
                        p.lean_f = mix(0.1, -0.12, j);
                        p.startle = 0.5 * smooth(0.0, 0.05, j);
                        p.mouth = mouth(1.0, 0.9);
                    } else {
                        let landed = q - AIR;
                        let rest = smooth(0.15, 1.1, landed);
                        let done = if catch { 0.0 } else { smooth(1.2, 2.2, landed) };
                        let (calm, body, lean) = (p.mouth, p.body, p.lean_f);
                        p.body = mix(mix(0.3, 0.22, rest), body, done);
                        p.lean_f = lean * done;
                        p.startle = 0.0;
                        if running {
                            let way = heading(match scene.tracks[a].moves.iter().rev().find_map(|m| if let Move::Leap { dir, .. } = m { Some(*dir) } else { None }) { Some(d) if b.shot == shot => d, _ => [ease.sin(), 0.0, ease.cos()] });
                            let from = way + cheat(way, mix(1.0 / 3.0, 0.44, smooth(0.0, 0.15, landed)));
                            if b.shot == shot { p.yaw = turn(from, ease, smooth(0.5, 1.3, landed)); }
                        }
                        if catch { p.smile = 0.3; }
                        p.mouth = mouth(mix(0.8, 0.3, rest), 1.1).mix(calm, done);
                    }
                }
                Do::Wear(h) => if q >= 0.0 {
                    let (w, calm) = (smooth(0.55, 1.1, q), smooth(4.0, 5.5, q));
                    p.yaw = turn(p.yaw, ease, w);
                    p.lid = mix(p.lid, -0.06, w);
                    p.smile = mix(p.smile, beam(q - 1.1), w);
                    p.mouth = p.mouth.mix(mouth(mix(0.3, 0.1, calm), 1.5), w);
                    if q > 0.6 + 0.2 { see(&mut p, Look::Viewer, q - 0.8); } else { see(&mut p, Look::Prop(h), 9.0); }
                },
                Do::Give { prop, to, land, worn } => if q >= 0.0 {
                    let end = land - b.t;
                    let round = smooth(0.4, 0.95, q);
                    if q < 0.62 { if worn || p.look != Look::Prop(prop) { see(&mut p, Look::Prop(prop), q); } }
                    else if q < end - 0.35 { p.look_from = Look::Prop(prop); p.look = Look::Actor(to); p.look_t = q - 0.62; }
                    else if q < end + 0.25 { p.look_from = Look::Actor(to); p.look = Look::Prop(prop); p.look_t = q - end + 0.35; }
                    else { p.look_from = Look::Prop(prop); p.look = Look::Actor(to); p.look_t = q - end - 0.25; }
                    p.yaw = turn(p.yaw, toward(Look::Actor(to)), round);
                    let out = smooth(0.85, 1.25, q) * (1.0 - smooth(end + 0.15, end + 0.8, q));
                    // looks up at it, gathers, takes it, leans in to offer it
                    let up = smooth(0.0, 0.25, q) * (1.0 - smooth(0.55, 0.9, q)) * if worn { 1.0 } else { 0.3 };
                    p.lean_f = mix(p.lean_f, 0.05, round) - 0.13 * up + 0.2 * out;
                    p.body += 0.07 * up - 0.05 * bump(0.3, 0.6, q) + 0.03 * out;
                    p.startle *= 1.0 - round;
                    let glad = smooth(end + 0.05, end + 0.5, q);
                    p.smile = mix(p.smile, mix(0.8, 1.15, glad), round);
                    p.mouth = p.mouth.mix(mouth(mix(0.06, 0.14, glad), 1.35), round);
                    p.body += 0.045 * ((q - end) * 9.0).sin() * (-(q - end).max(0.0) * 3.0).exp() * if q > end { 1.0 } else { 0.0 };
                },
                Do::Receive { prop, from, land } => {
                    let end = land - b.t;
                    let awake = 1.0 - p.sleep;
                    if q >= 0.7 && awake > 0.5 {
                        // Notices, can't believe it, ducks a little to help, then feels it settle
                        let n = smooth(0.7, 1.0, q);
                        p.yaw = turn(p.yaw, toward(Look::Actor(from)), smooth(0.8, 1.4, q));
                        if q < end + 0.65 { see(&mut p, Look::Prop(prop), q - 0.7); } else { p.look_from = Look::Prop(prop); p.look = Look::Actor(from); p.look_t = q - end - 0.65; }
                        p.startle = p.startle.max(0.55 * n * (1.0 - smooth(end - 0.3, end, q)));
                        p.lean_f = mix(p.lean_f, 0.1, n * (1.0 - smooth(end, end + 0.8, q)));
                        p.body += 0.07 * n * (1.0 - smooth(end - 0.4, end - 0.05, q));
                        p.mouth = p.mouth.mix(mouth(0.55, 0.3), n * (1.0 - smooth(end - 0.1, end + 0.2, q)));
                        let on = q - end;
                        if on > -0.3 { p.body -= 0.05 * smooth(-0.3, -0.05, on) * (1.0 - smooth(0.0, 0.5, on)); p.lid = p.lid.max(0.85 * bump(-0.12, 0.26, on)); }
                        if on > 0.0 {
                            p.body -= 0.1 * (on * 10.0).sin() * (-on * 3.6).exp();
                            let glad = smooth(0.35, 0.85, on);
                            p.lean_f -= 0.1 * bump(0.1, 0.8, on); // looks up at the brim
                            p.smile = mix(p.smile, 1.2, glad);
                            p.mouth = p.mouth.mix(mouth(0.16, 1.4), glad);
                        }
                    } else if q > end && awake <= 0.5 { p.body -= 0.05 * ((q - end) * 10.0).sin() * (-(q - end) * 4.0).exp(); }
                }
                Do::Glide { to, end } => if q >= 0.0 {
                    see(&mut p, to, q);
                    let going = smooth(0.0, 0.45, q) * (1.0 - smooth(end, end + 0.7, t));
                    p.yaw = turn(p.yaw, toward(to), smooth(0.1, 0.6, q));
                    // Sent somewhere else on the way, it turns from the old path into the new one
                    let own = scene.tracks[a].moves.iter().rev().skip_while(|m| m.start() > t).skip(1).find_map(|m| if let Move::Glide(g) = m { (g.t0 == b.t).then(|| g.place(g.covered(t).0).1) } else { None });
                    if let Some(d) = own.or(step.dir) {
                        let way = heading(d);
                        let to = way + cheat(way, if long { 0.27 } else if me.arms() { 0.52 } else { 0.4 });
                        let far = (wrap(to - cam) - wrap(p.yaw - cam)).abs(); // turning around takes longer than turning a little
                        p.yaw = turn(p.yaw, to, smooth(0.0, 0.45 + 0.25 * (far - 1.0).max(0.0), q) * (1.0 - smooth(end, end + 0.7, t)));
                    }
                    p.lean_f = mix(p.lean_f, 0.1 * step.glide, going) - 0.08 * bump(0.0, 0.4, q) - 0.06 * bump(-0.25, 0.5, t - end);
                    alert = alert.max(0.05 * going);
                    if me.arms() {
                        // Carried a little higher, it rocks from one team of arms to the other and sinks between two steps
                        let (g, turn) = (step.glide, step.turns * TAU);
                        p.body += (0.045 - 0.03 * (2.0 * turn).cos()) * g;
                        p.lean_f += (0.035 * (2.0 * turn - 0.9).sin() - 0.05) * g;
                        p.lean_x += 0.07 * (turn + 0.4).sin() * g;
                        p.yaw += 0.06 * (turn - 0.5).sin() * g;
                    }
                },
            }
        }
        // Asleep: slumped, breathing slowly
        let z = p.sleep;
        let breath = (t * 2.3 + a as f64 * 1.1).sin();
        if z > 0.0 {
            p.lid = mix(p.lid, 0.98, z);
            p.body = mix(p.body, 0.19 + 0.014 * breath, z);
            p.lean_f += 0.1 * z;
            p.lean_x += 0.1 * z;
            p.mouth = p.mouth.mix(mouth(0.05 + 0.04 * breath, 0.7), z);
        }
        p.body += alert * (1.0 - z);
        // Nobody awake is ever quite still
        let idle = (1.0 - z) * p.sit * (1.0 - p.startle);
        let seed = a as f64 * 13.0 + 2.0;
        p.lean_x += 0.035 * noise(t * 0.45, seed, 0.0) * idle;
        p.lean_f += 0.025 * noise(t * 0.4, seed + 5.0, 0.0) * idle;
        p.body += 0.008 * breath * idle;
        // The head goes where the eyes went, a moment later
        if me.made.is_some() {
            // More of it for eyes in which nothing moves
            let turns = me.made.as_ref().map_or(0.6, |m| m.turns());
            let (most, share) = if long { (0.95, 1.0) } else { (0.5 + 1.1 * (turns - 0.6), turns) };
            let want = |look: Look| {
                let to = flat(sub(self.spot(look, root, shot, t), root));
                let d = if look == Look::Viewer { 0.0 } else { wrap(heading(to) - cam) };
                // what is right above needs no turning
                let by = wrap(cam + clamp(0.8 * d, -profile, profile) * behind(d) - p.yaw);
                clamp(by * share, -most, most) * smooth(0.0, 1.5, PI - by.abs()) * smooth(0.35, 1.0, len(to)) // no neck looks straight back
            };
            p.turn = mix(want(p.look_from), want(p.look), smooth(0.05, 0.4, p.look_t)) * (1.0 - z);
        }
        p
    }

    /// Eyes dart; they never slide
    pub fn gaze(&self, p: &Pose, a: usize, t: f64, find: &dyn Fn(Look) -> V3, eye: V3) -> V3 {
        let w = smooth(0.0, 0.1, p.look_t);
        let to = if w >= 1.0 { find(p.look) } else { mix3(add(eye, mul(norm(sub(find(p.look_from), eye)), 6.0)), add(eye, mul(norm(sub(find(p.look), eye)), 6.0)), w) };
        // Small glances around the thing, so a stare stays alive
        let beat = (t * 0.7 + a as f64 * 0.37).floor() as i64;
        let far = len(sub(to, eye));
        let dart = if p.sleep > 0.5 || p.startle > 0.3 || matches!(p.look, Look::Prop(_)) { 0.0 } else { 0.05 * far };
        let glance = |b: i64| [hash(b, 71 + a as i64) - 0.5, (hash(b, 93 + a as i64) - 0.5) * 0.6, 0.0];
        let u = smooth(0.0, 0.06, (t * 0.7 + a as f64 * 0.37).fract());
        add(to, mul(mix3(glance(beat - 1), glance(beat), u), dart))
    }
}

/// Springs for one actor in one shot, rehearsed ahead of time: the head, its prop, and loose ends
pub struct Springs { from: f64, rows: Vec<[V3; 3]>, /** where body and head really face */ facing: Vec<[f64; 2]>, /** places for eight walking feet */ pub steps: Option<Steps> }
const RATE: f64 = 120.0;
/// Nobody turns faster than this, in radians per second, whatever the script asks for
const SPIN: f64 = 9.0;
const PRE: f64 = 1.0;
impl Springs {
    pub fn rehearse(s: &Scenery, a: usize, shot: usize, feel: &Motion) -> Springs {
        let me = &s.c.players[a];
        if me.built.is_some() { return Springs { from: 0.0, rows: vec![[[0.0; 3]; 3]; 2], facing: vec![[0.0; 2]; 2], steps: None }; }
        let scene = &s.story.scenes[shot];
        let from = scene.start - PRE;
        let n = ((scene.end - from) * RATE).ceil() as usize + 2;
        let first = s.pose(a, shot, from);
        let mut now = [first.yaw, first.yaw + first.turn];
        let mut facing = Vec::with_capacity(n);
        let mut goal = |t: f64| {
            let p = s.pose(a, shot, t);
            for (is, to) in now.iter_mut().zip([p.yaw, p.yaw + p.turn]) { *is += clamp(wrap(to - *is), -SPIN / RATE, SPIN / RATE); }
            facing.push(now);
            let (f, _) = axes(now[1]);
            let head = add(p.root, [0.0, p.body * me.s, 0.0]);
            (head, mad(head, f, 0.42 * me.s))
        };
        let step = 1.0 / RATE;
        let (mut prev, mut prev_e) = goal(from - step);
        let (mut q, mut e) = goal(from);
        let (mut v, mut prop, mut hv, mut ev) = (mul(sub(q, prev), RATE), [0.0; 3], [0.0; 3], mul(sub(e, prev_e), RATE));
        let mut rows = Vec::with_capacity(n);
        for i in 0..n {
            let (g, ge) = goal(from + i as f64 * step);
            let (gv, gev) = (mul(sub(g, prev), RATE), mul(sub(ge, prev_e), RATE));
            (prev, prev_e) = (g, ge);
            for k in 0..3 {
                v[k] += (feel.stiffness * (g[k] - q[k]) + feel.damping * (gv[k] * 0.86 - v[k])) * step;
                q[k] += v[k] * step;
                hv[k] += (420.0 * (q[k] - g[k] - prop[k]) - 16.0 * hv[k]) * step;
                prop[k] += hv[k] * step;
                ev[k] += (0.62 * feel.stiffness * (ge[k] - e[k]) + 0.62 * feel.damping * (gev[k] * 0.8 - ev[k])) * step;
                e[k] += ev[k] * step;
            }
            rows.push([mul(sub(q, g), feel.exaggerate), mul(prop, feel.exaggerate), mul(sub(e, ge), feel.exaggerate)]);
        }
        let mut springs = Springs { from, rows, facing: facing.split_off(2), steps: None };
        if let Some(b) = &me.body {
            let rest = |arm: usize, t: f64, behind: bool| home(b, arm, scene.tracks[a].at(t, s.c.ground).p, springs.faces(if behind { late(arm, t) } else { t })[0]);
            let steps = Steps::new(&scene.tracks[a], b, &rest);
            springs.steps = steps;
        }
        springs
    }
    pub fn at(&self, t: f64) -> [V3; 3] {
        let x = clamp((t - self.from) * RATE, 0.0, (self.rows.len() - 1) as f64);
        let i = (x as usize).min(self.rows.len() - 2);
        std::array::from_fn(|k| mix3(self.rows[i][k], self.rows[i + 1][k], x - i as f64))
    }
    /// The same pose, turned no further than there was time for
    pub fn turned(&self, p: Pose, t: f64) -> Pose {
        let [body, head] = self.faces(t);
        Pose { yaw: body, turn: wrap(head - body), ..p }
    }
    fn faces(&self, t: f64) -> [f64; 2] {
        let x = clamp((t - self.from) * RATE, 0.0, (self.facing.len() - 1) as f64);
        let i = (x as usize).min(self.facing.len() - 2);
        std::array::from_fn(|k| mix(self.facing[i][k], self.facing[i + 1][k], x - i as f64))
    }
}

/// The head hangs on the body by a spring, so weight and follow-through come for free
pub fn skull(p: &Pose, lag: V3, b: &Armed, wind: V3, gust: f64, t: f64, a: usize) -> Skull {
    let (f, x) = axes(p.yaw);
    let s = b.s;
    let neck = [p.root[0] + lag[0] * 0.35, p.root[1] + (p.body + b.high) * s + clamp(lag[1], -0.12, 0.2) * 0.5, p.root[2]];
    let mut up = [clamp(lag[0] * 1.5, -0.5, 0.5), 1.0, clamp(lag[2] * 1.5, -0.5, 0.5)];
    up = add(up, add(mul(f, p.lean_f), mul(x, p.lean_x)));
    up = norm(add(up, mul(wind, 0.07 * gust * (0.7 + 0.5 * noise(t * 2.2, 5.0 + a as f64 * 7.0, 0.0)))));
    Skull { neck, up, yaw: p.yaw, squash: clamp(1.0 + lag[1] * 1.5 + 0.012 * (t * 2.3).sin(), 0.8, 1.3), s }
}

/// The same feelings, for a body made of parts
#[allow(clippy::too_many_arguments)]
pub fn poise(p: &Pose, springs: [V3; 3], tall: f64, wind: V3, gust: f64, t: f64, a: usize, covered: f64) -> Poise {
    let (f, x) = axes(p.yaw);
    let most = 0.3 * tall;
    let soft = |v: V3, most: f64| { let l = len(v); if l < 1e-9 { v } else { mul(v, most * (l / most).tanh() / l) } };
    let lag = soft(mul(springs[0], 0.9), most);
    let up = norm(add(add(Y, add(mul(f, p.lean_f * 0.8), mul(x, p.lean_x * 0.7))), mul(wind, 0.05 * gust * (0.7 + 0.5 * noise(t * 2.2, 5.0 + a as f64 * 7.0, 0.0)))));
    Poise {
        root: p.root, yaw: p.yaw, turn: p.turn, up, squash: clamp(1.0 + p.step.squash + springs[0][1] * 1.4 / tall.max(0.2) + 0.014 * (t * 2.3 + a as f64).sin() * (1.0 + p.sleep), 0.7, 1.35),
        perk: clamp((p.body - 0.2) * 5.0, -0.8, 1.0), sleep: p.sleep, gait: p.gait, going: p.step.glide, lag: [lag[0], lag[1] * 0.3, lag[2]], loose: soft(mul(springs[2], 0.8), 0.55 * most + 0.05),
        covered, air: smooth(0.0, 0.06, p.step.hop), t, settle: 0.0,
    }
}

/// The arm that waves, if somebody is waving
pub fn wave(beats: &[Beat], shot: usize, t: f64, b: &Armed, h: &Skull) -> Option<Reach> {
    let began = beats.iter().rev().find(|b| b.shot <= shot && matches!(b.act, Do::Wave(_)) && t >= b.t && t < b.t + 2.7)?.t;
    let q = t - began;
    let amount = smooth(0.0, 0.42, q) * (1.0 - smooth(1.95, 2.6, q));
    let (f, x) = axes(h.yaw);
    let side = if h.yaw < 0.0 { 1.0 } else { -1.0 }; // the arm on the camera's side, clear of the face
    let (s, swing) = (h.s, (q * 11.5).sin() * smooth(0.25, 0.6, q));
    let to = add(h.neck, add(add(mul(x, side * (0.86 + 0.26 * swing) * s), mul(h.up, (1.2 - 0.07 * swing * side) * s)), mul(f, 0.2 * s)));
    // the elbow swings the other way, a beat behind
    let bow = mul(x, side * (0.05 - 0.3 * (q * 11.5 - 1.1).sin() * smooth(0.25, 0.6, q)) * s);
    Some(Reach { arm: b.arm_at(side * SIDE), amount, to, bow })
}
