//! Bodies invented in a `make` block. Parts are grown from each other's surfaces, never just stacked.
//! A creature is built once at rest to find where everything is attached, then posed for every moment.
use crate::{arms::Armed, dye::Colors, face::*, flesh::*};
use arveni::model::{Make, Shape, Side};
use g_core::*;
use std::f64::consts::PI;

/// Everything about a made body that changes from moment to moment
#[derive(Clone, Copy, Debug)]
pub struct Poise {
    pub root: V3, pub yaw: f64,
    /// The head turns ahead of the body
    pub turn: f64,
    pub up: V3, pub squash: f64,
    /// Drawn up tall (1) or slumped (-1), and 0 to 1 fast asleep
    pub perk: f64, pub sleep: f64,
    /// Meters covered and how fast it goes, for ripples and feet
    pub gait: f64, pub going: f64,
    /// Springs: how far the head and the loose ends trail behind
    pub lag: V3, pub loose: V3,
    /// 0 to 1: makes room for a prop
    pub covered: f64,
    pub air: f64, pub t: f64,
    /// How much higher or lower the body is carried than at rest on flat ground
    pub settle: f64,
}
impl Poise {
    fn rest() -> Poise { Poise { root: [0.0; 3], yaw: 0.0, turn: 0.0, up: Y, squash: 1.0, perk: 0.0, sleep: 0.0, gait: 0.0, going: 0.0, lag: [0.0; 3], loose: [0.0; 3], covered: 0.0, air: 0.0, t: 0.0, settle: 0.0 } }
}

#[derive(Clone, Copy, Debug)]
enum Form { Slug { l: f64, t: f64, h: f64 }, Blob { l: f64, t: f64, w: f64 },
    /// Radius and height from top to bottom, its widest radius, and how high it is
    Spun { rows: [[f64; 2]; ROWS], r: f64, h: f64 },
    Spiral { r: f64, turns: f64 }, Limb { l: f64, r: f64, curl: f64 } }

const ROWS: usize = 27;

struct Part { form: Form, tint: u8, piece: u8, side: Side, seats: Vec<Seat>, head: bool, /** sits on a limb, and has to find the ground by itself */ loose: bool, /** limbs that carry the body */ leg: bool }
/// One copy of a part: where it is glued on, and which patch it became
#[derive(Clone, Copy)]
struct Seat { pin: Option<Pin>, dir: V3, patch: usize, k: usize }

/// The front of a head, addressed by angle, so eyes and mouths can slide over it
struct Chart { pins: Vec<Pin> }
impl Chart {
    fn new(patches: &[Patch], which: usize, hub: V3) -> Chart { Chart { pins: (0..FRONT.len()).map(|k| Pin::find(patches, which, hub, FRONT.dir(k))).collect() } }
    fn at(&self, patches: &[Patch], az: f64, el: f64) -> (V3, V3) { FRONT.blend(az, el, |k| self.pins[k].at(patches)) }
}

enum Feature { Eyes(Eyes), Stalks { l: f64, r: f64, eyes: Eyes }, Mouth(Lips), /** which patch they are on, and for each its place on it and its size there */ Spots { on: usize, at: Vec<[f64; 4]> } }
struct Trait { what: Feature, chart: usize, piece: u8, tint: u8 }

pub struct Creature {
    parts: Vec<Part>, traits: Vec<Trait>, charts: Vec<Chart>,
    /// It stands on arms, and its body moves with them
    pub armed: Option<Armed>,
    pub tint: u8,
    /// Length of the body, and height of its underside when it stands on legs
    pub long: f64, stand: f64, pub legs: bool,
    /// Which way a shell's point sticks out, chosen to face the viewer
    pub apex: f64,
    hub: V3, hub_r: f64, crown: Option<Pin>,
    pub shows_side: bool,
}
/// What the rest of the engine wants to know about its size
#[derive(Clone, Copy, Debug)]
pub struct Measure { pub r: f64, pub ahead: f64, pub tall: f64, pub high: f64, pub face: f64, pub head: f64, /** how far anything of it, face included, reaches toward whoever it looks at */ pub front: f64, /** how far ahead of the feet a prop sits */ pub brow: f64 }

fn w_of(v: &[f64; 4]) -> f64 { v[2] }
/// The lowest point over the ground
fn lowest(patches: &[Patch], ground: Ground) -> f64 { patches.iter().flat_map(|p| &p.p).map(|p| p[1] - ground(p[0], p[2])).fold(f64::MAX, f64::min) }

impl Creature {
    pub fn new(make: &Make, colors: &mut Colors) -> (Creature, Measure) {
        let s = make.size;
        let mut c = Creature { parts: Vec::new(), traits: Vec::new(), charts: Vec::new(), armed: armed_body(make), tint: 0, long: 0.5, stand: 0.0, legs: false, apex: -1.0, hub: [0.0; 3], hub_r: 0.2, crown: None, shows_side: false };
        let index = |name: &str| make.parts.iter().position(|p| p.name == name);
        // Which built part each written part became
        let mut built: Vec<Option<usize>> = vec![None; make.parts.len()];
        let mut faces: Vec<(usize, usize)> = Vec::new(); // chart of each part that has one
        // On which chart eyes and mouths are, how large they are, and how far apart
        let (mut plain_eyes, mut plain_mouths): (Vec<(usize, f64, f64)>, Vec<(usize, f64)>) = (Vec::new(), Vec::new());
        // Limbs under the body are legs. Under something that sits on top, or on a limb, they just hang.
        let low = |name: &str| index(name).is_some_and(|i| i == 0 || matches!(make.parts[i].shape, Shape::Blob { .. } | Shape::Spun { .. } | Shape::Spiral { .. }) && make.parts[i].on.as_ref().is_none_or(|(n, side)| *side != Side::Top && index(n) == Some(0)));
        let carries = |p: &arveni::model::Part| matches!((&p.shape, &p.on), (Shape::Limb { .. }, Some((n, Side::Under))) if low(n));
        for p in &make.parts { if let (Shape::Limb { long, .. }, true) = (&p.shape, carries(p)) { c.stand = f64::max(c.stand, long * s * 0.6); c.legs = true; } }
        for (i, p) in make.parts.iter().enumerate() {
            let (parent, side) = match &p.on { Some((n, side)) => (index(n).filter(|j| *j < i).and_then(|j| built[j]).unwrap_or(0), *side), None => (0, Side::Middle) };
            let above = c.parts.get(parent).map(|q| q.tint);
            // The color of a face is that of its marks. It is worn by the skin it is on.
            let face = matches!(p.shape, Shape::Eyes { .. } | Shape::Stalks { .. } | Shape::Mouth { .. });
            let tint = if face { above.unwrap_or(0) } else { colors.skin(p.color.as_ref(), above) };
            if let (Some(b), 0, false) = (&mut c.armed, parent, c.parts.is_empty()) {
                match p.shape {
                    Shape::Arms { count, long, thick, suckers } => { b.arms(count, long, thick, suckers, s, tint); continue; }
                    Shape::Spots { count, size } => { b.spots(count, size, tint); continue; }
                    Shape::Eyes { kind, count, size, apart, tilt } => { b.eyes = Some(Eyes::new(kind, count, size.map(|v| v * s), apart, tilt, side == Side::Top, b.head_r(), colors.eyes(kind, c.tint, p.color.as_ref(), make))); continue; }
                    Shape::Mouth { kind, wide } => { b.mouth = Some(Lips::new(kind, wide * s, b.head_r(), b.eyes.as_ref(), colors.mouth(c.tint, p.color.as_ref()))); continue; }
                    _ => {}
                }
            }
            let (form, count) = match p.shape {
                Shape::Slug { long, thick, lift } => (Form::Slug { l: long * s, t: thick * s * 1.18, h: lift * s }, 1),
                Shape::Blob { long, tall, wide } => (Form::Blob { l: long * s, t: tall * s, w: wide * s }, 1),
                Shape::Spun { ref outline, .. } => {
                    let line = closed(outline);
                    let rows: [[f64; 2]; ROWS] = std::array::from_fn(|i| { let [r, y] = spline(&line, i as f64 / (ROWS - 1) as f64); [r.max(0.0) * s, y * s] });
                    let (lo, hi) = rows.iter().fold((f64::MAX, f64::MIN), |(a, b), r| (a.min(r[1]), b.max(r[1])));
                    (Form::Spun { rows: rows.map(|r| [r[0], r[1] - lo]), r: rows.iter().map(|r| r[0]).fold(0.01, f64::max), h: (hi - lo).max(0.01) }, 1)
                }
                Shape::Spots { count, size } => {
                    if c.parts.is_empty() { continue; }
                    let flesh = c.flesh(&Poise::rest(), &|_, _| 0.0);
                    let on = c.parts[parent].seats[0].patch;
                    let face = make.parts.iter().any(|q| matches!(q.shape, Shape::Eyes { .. } | Shape::Stalks { .. } | Shape::Mouth { .. }) && q.on.as_ref().is_some_and(|o| Some(&o.0) == p.on.as_ref().map(|o| &o.0)));
                    c.traits.push(Trait { what: Feature::Spots { on, at: scattered(&flesh.patches[on], count as usize, size * s, face) }, chart: 0, piece: i.min(255) as u8, tint });
                    continue;
                }
                Shape::Spiral { size, turns } => (Form::Spiral { r: size * s * 0.66, turns }, 1),
                Shape::Limb { long, thick, curl, count } => (Form::Limb { l: long * s, r: thick * s * 0.7, curl }, count.clamp(1, 12) as usize),
                ref face => {
                    if c.parts.is_empty() { continue; }
                    let flesh = c.flesh(&Poise::rest(), &|_, _| 0.0);
                    let chart = match faces.iter().find(|f| f.0 == parent) { Some(f) => f.1, None => {
                        let (hub, _) = c.hub_of(parent, &flesh.patches);
                        c.charts.push(Chart::new(&flesh.patches, c.face_patch(parent), hub));
                        faces.push((parent, c.charts.len() - 1));
                        c.charts.len() - 1
                    } };
                    let r = c.hub_of(parent, &flesh.patches).1;
                    let what = match *face {
                        Shape::Eyes { kind, count, size, apart, tilt } => {
                            let size = size.map(|v| v * s);
                            let az = clamp(0.62 * apart / 0.7, 0.12, 1.25);
                            plain_eyes.push((chart, size.unwrap_or(0.12 * s).min(1.02 * r * az.sin()), az));
                            Feature::Eyes(Eyes::new(kind, count, size, apart, tilt, side == Side::Top, r, colors.eyes(kind, tint, p.color.as_ref(), make)))
                        }
                        Shape::Stalks { kind, count, long, eye } => Feature::Stalks { l: long * s, r: eye * s, eyes: Eyes::new(kind, count, Some(eye * s), 0.7, None, false, r, colors.eyes(kind, tint, p.color.as_ref(), make)) },
                        Shape::Mouth { kind, wide } => {
                            let eyes = c.traits.iter().filter(|t| t.chart == chart).find_map(|t| if let Feature::Eyes(e) = &t.what { Some(e) } else { None });
                            plain_mouths.push((chart, wide * s));
                            Feature::Mouth(Lips::new(kind, wide * s, r, eyes, colors.mouth(tint, p.color.as_ref())))
                        }
                        _ => continue,
                    };
                    c.traits.push(Trait { what, chart, piece: i.min(255) as u8, tint });
                    continue;
                }
            };
            let copies = if c.parts.is_empty() { 1 } else { c.parts[parent].seats.len() };
            let n = count;
            let mut seats = Vec::new();
            if c.parts.is_empty() {
                c.tint = tint;
                seats.push(Seat { pin: None, dir: Y, patch: 0, k: 0 });
            } else {
                let flesh = c.flesh(&Poise::rest(), &|_, _| 0.0);
                for copy in 0..copies.min(12) { for k in 0..n {
                    if seats.len() >= 24 { break; }
                    let (from, dir) = c.where_on(parent, copy, side, k, n, matches!(form, Form::Limb { .. }), &flesh.patches);
                    let which = if side == Side::Front && copy == 0 { c.face_patch(parent) } else { c.parts[parent].seats[copy].patch };
                    seats.push(Seat { pin: Some(Pin::find(&flesh.patches, which, from, dir)), dir, patch: 0, k });
                } }
            }
            // A limb that carries a face ends in a head instead of a point
            let head = make.parts.iter().any(|q| matches!(q.shape, Shape::Eyes { .. } | Shape::Stalks { .. } | Shape::Mouth { .. }) && q.on.as_ref().is_some_and(|o| o.0 == p.name));
            let loose = c.parts.get(parent).is_some_and(|q| q.loose || parent > 0 && matches!(q.form, Form::Limb { .. } | Form::Slug { .. }));
            c.parts.push(Part { form, tint, piece: i.min(255) as u8, side, seats, head, loose, leg: !built.iter().all(|b| b.is_none()) && carries(p) });
            built[i] = Some(c.parts.len() - 1);
            // Seats learn their patch numbers by building once
            let mut next = 0;
            for (i, part) in c.parts.iter_mut().enumerate() { for seat in &mut part.seats { seat.patch = next; next += part.form.patches(i == 0); } }
        }
        // Whatever hangs below the body lifts it: nothing of it may be in the ground
        // Limbs, and what sits on them, find the ground by themselves.
        for _ in 0..3 {
            let flesh = c.flesh(&Poise::rest(), &|_, _| -1e3);
            let low = c.parts.iter().enumerate().filter(|(i, p)| *i == 0 || !p.loose && !matches!(p.form, Form::Limb { .. } | Form::Slug { .. })).flat_map(|(_, p)| p.seats.iter().map(|s| s.patch)).flat_map(|k| &flesh.patches[k].p).map(|p| p[1]).fold(f64::MAX, f64::min);
            if low > -0.03 * s { break; }
            c.stand -= low;
        }
        let flesh = c.flesh(&Poise::rest(), &|_, _| 0.0);
        let head = faces.first().map_or(0, |f| f.0);
        (c.hub, c.hub_r) = c.hub_of(head, &flesh.patches);
        c.crown = if c.parts.is_empty() { None } else { Some(Pin::find(&flesh.patches, c.face_patch(head), c.hub, norm([0.0, 1.0, -0.12]))) };
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in flesh.patches.iter().flat_map(|p| &p.p) { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
        c.long = (hi[2] - lo[2]).max(0.1);
        c.shows_side = c.long > (hi[0] - lo[0]) * 1.5;
        let tall = c.crown.map_or(hi[1], |k| k.at(&flesh.patches).0[1]);
        let mut m = Measure { r: 0.25 * ((hi[0] - lo[0]) + c.long), ahead: hi[2].max(0.1), tall, high: hi[1], face: c.hub[1], head: c.hub_r * 0.92, front: 0.0, brow: c.crown(&flesh, &Poise::rest()).0[2] };
        for t in &c.traits { match t.what {
            Feature::Stalks { l, r, .. } => { m.face = c.hub[1] + c.hub_r * 0.7 + l * 0.9; m.high = m.high.max(m.face + r); }
            Feature::Eyes(_) => m.face = c.hub[1] + c.hub_r * 0.2,
            _ => {}
        } }
        let mut whole = flesh;
        c.face(&mut whole, &Poise::rest(), &Mood::calm([0.0, m.face, 9.0], Y));
        let mut room = Vec::new();
        for &(chart, r, az) in &plain_eyes { room.extend(eye_room(&c.charts[chart], &whole.patches, r, az, m.face)); }
        for &(chart, wide) in &plain_mouths { room.extend(mouth_room(&c.charts[chart], &whole.patches, c.hub_r.max(0.02), plain_eyes.iter().find(|e| e.0 == chart).map(|e| e.1), wide)); }
        let stalks: Vec<f64> = c.traits.iter().flat_map(|t| if let Feature::Stalks { r, eyes, .. } = &t.what { vec![*r; eyes.seats.len()] } else { Vec::new() }).collect();
        // Ends of limbs come before them
        for (i, (tip, r)) in whole.tips[whole.tips.len() - stalks.len()..].iter().zip(stalks).enumerate() { room.extend(stalk_room(*tip, r, if i % 2 == 0 { -1.0 } else { 1.0 }, m.face)); }
        let faces: Vec<usize> = whole.eyes.iter().flat_map(|e| e.patches.start - e.stalk as usize..e.patches.end).chain(whole.mouths.iter().flat_map(|m| m.patches.clone())).collect();
        // It need not look exactly that way: up to 0.6 to either side counts
        let body = whole.patches.iter().enumerate().filter(|(i, _)| !faces.contains(i)).flat_map(|(_, p)| &p.p);
        m.front = body.chain(&room).map(|p| p[0].hypot(p[2]) * (p[0].atan2(p[2]).abs() - 0.6).max(0.0).cos()).fold(0.0, f64::max);
        (c, m)
    }

    /// The patch that has the face: a shell's owner looks out of its opening
    fn face_patch(&self, part: usize) -> usize { self.parts[part].seats[0].patch + if part == 0 && matches!(self.parts[part].form, Form::Spiral { .. }) { 3 } else { 0 } }

    /// Middle of a part's head and its radius, at rest
    fn hub_of(&self, part: usize, patches: &[Patch]) -> (V3, f64) {
        let p = &self.parts[part];
        let q = &patches[self.face_patch(part)];
        if part == 0 && matches!(p.form, Form::Limb { .. } | Form::Spiral { .. }) { return neck_row(q, 1.0); }
        match p.form {
            Form::Slug { l, t, h } => { let g = slug_line(l, t, h, self.stand); let e = g.head; (e, t * 1.0) }
            Form::Limb { r, .. } => { let (pts, rad) = q.spine.as_ref().map_or((&[][..], &[][..]), |s| (&s.0[..], &s.1[..])); let i = if p.head { widest_end(rad) } else { pts.len().saturating_sub(6) }; (pts.get(i).copied().unwrap_or([0.0; 3]), rad.get(i).copied().unwrap_or(r)) }
            Form::Blob { l, t, w } => (middle(q), 0.5 * (l.min(w) * 0.7 + t * 0.3)),
            Form::Spun { r, h, .. } => (middle(q), 0.7 * r + 0.15 * h),
            Form::Spiral { r, .. } => (middle(q), r * 0.9),
        }
    }

    /// The ray that finds a seat: from inside the parent, outward
    #[allow(clippy::too_many_arguments)]
    fn where_on(&self, parent: usize, copy: usize, side: Side, k: usize, n: usize, limb: bool, patches: &[Patch]) -> (V3, V3) {
        let p = &self.parts[parent];
        let q = &patches[p.seats[copy.min(p.seats.len() - 1)].patch];
        let (f, u) = if n > 1 { (k as f64 / (n - 1) as f64 * 2.0 - 1.0, k as f64 / n as f64 * TAU) } else { (0.0, 0.0) };
        let fan = |az: f64, el: f64| [az.sin() * el.cos(), el.sin(), az.cos() * el.cos()];
        let both = if k % 2 == 0 { -1.0 } else { 1.0 };
        if parent == 0 && side == Side::Front && matches!(p.form, Form::Spiral { .. }) {
            return (neck_row(&patches[self.face_patch(0)], 1.0).0, fan(0.75 * f, if limb && n > 1 { -0.6 } else { 0.0 }));
        }
        match p.form {
            // A stem: leaves around the top of the head, arms at its sides
            Form::Limb { .. } if parent == 0 => {
                let at = |v: f64| neck_row(q, v).0;
                match side {
                    Side::Top => (at(1.0), if n > 1 { norm([0.6 * u.sin(), 1.0, 0.6 * u.cos()]) } else { Y }),
                    Side::Front => (at(1.0), fan(0.8 * f, if limb && n > 1 { -0.5 } else { 0.0 })),
                    Side::Back => (at(0.5), fan(PI + 0.6 * f, 0.1)),
                    Side::Under => (at(0.02), fan(u + 0.5 * TAU / n as f64, 0.0)),
                    Side::Middle => (at(0.62 - 0.12 * (k / 2) as f64), if limb { norm([both, 0.1, 0.25]) } else { [0.0, 0.0, 1.0] }),
                }
            }
            Form::Slug { l, t, h } => {
                let y = self.stand + 0.6 * t;
                match side {
                    Side::Top => ([0.0, y, (-0.1 + 0.2 * f) * l], Y),
                    Side::Front => (slug_line(l, t, h, self.stand).head, fan(0.75 * f, if limb && n > 1 { -0.55 } else { 0.0 })),
                    Side::Back => ([0.0, self.stand + 0.4 * t, -0.42 * l], norm([0.5 * f, 0.55, -1.0])),
                    Side::Under => { let row = (k / 2) as f64 / ((n.div_ceil(2)).max(2) - 1) as f64; ([0.0, y, mix(0.2, -0.38, row) * l], norm([both, -0.55, 0.0])) }
                    Side::Middle => ([0.0, y, 0.02 * l + 0.2 * f * l], if limb { norm([both, 0.15, 0.0]) } else { Y }),
                }
            }
            Form::Limb { .. } => {
                let pts = q.spine.as_ref().map_or(vec![[0.0; 3], Y], |s| s.0.clone());
                let at = |v: f64| { let i = ((pts.len() - 1) as f64 * v) as usize; (pts[i], norm(sub(pts[(i + 1).min(pts.len() - 1)], pts[i.saturating_sub(1)]))) };
                match side {
                    Side::Top => { let (p, d) = at(0.93); (p, d) }
                    Side::Front => (at(0.84).0, fan(0.8 * f, 0.0)),
                    Side::Back => (at(0.6).0, fan(PI + 0.5 * f, 0.1)),
                    Side::Under => (at(0.12).0, fan(u, -0.3)),
                    Side::Middle => (at(0.5).0, if limb { [both, 0.1, 0.0] } else { [0.0, 0.0, 1.0] }),
                }
            }
            _ => {
                let c = middle(q);
                match side {
                    Side::Top => (c, if n > 1 { norm([0.55 * f, 1.0, 0.12]) } else { Y }),
                    Side::Front => (c, fan(if n > 1 { 1.0 * f } else { 0.0 }, if limb && n > 1 { -0.1 } else { 0.0 })),
                    Side::Back => (c, fan(PI + 0.5 * f, -0.12)),
                    Side::Under => (c, norm([(u + 0.5 * TAU / n as f64).sin(), -1.15, (u + 0.5 * TAU / n as f64).cos()])),
                    Side::Middle => (c, if n == 1 { if limb { [1.0, 0.0, 0.0] } else { norm([0.55, 0.35, 0.75]) } } else { fan(PI / 2.0 + u, 0.0) }),
                }
            }
        }
    }

    /// The body set down on the ground it really stands on. What it rests on may be far from its middle, on a slope, turned and leaning.
    pub fn set_down(&self, mut p: Poise, ground: Ground) -> (Poise, Flesh) {
        let flesh = self.flesh(&p, ground);
        let up = p.root[1] - ground(p.root[0], p.root[2]); // in a hop
        // A little is nothing: grass hides it, and soft bodies give way
        let deep = 0.15 * self.crown_height().min(1.0);
        // How far it has to go up or down
        let wrong = |flesh: &Flesh| {
            let solid = self.parts.iter().enumerate().filter(|(i, q)| *i == 0 || !q.loose && matches!(q.form, Form::Blob { .. } | Form::Spun { .. } | Form::Spiral { .. })).flat_map(|(_, q)| &q.seats).map(|q| lowest(&flesh.patches[q.patch..q.patch + 1], ground)).fold(f64::MAX, f64::min) - up;
            let low = lowest(&flesh.patches, ground) - up;
            if low > 0.05 { 0.05 - low } else if solid < -deep { -deep - solid } else { 0.0 }
        };
        let mut by = wrong(&flesh);
        if by == 0.0 { return (p, flesh); }
        // What grows on a body turns a little when the body moves, so once may not be enough
        let mut best = (f64::MAX, p, flesh);
        for _ in 0..4 {
            p.settle += by;
            let flesh = self.flesh(&p, ground);
            by = wrong(&flesh);
            if by.abs() < best.0 { best = (by.abs(), p, flesh); }
            if by.abs() < 0.04 { break; }
        }
        (best.1, best.2)
    }

    /// The body and everything grown from it, without the face
    pub fn flesh(&self, p: &Poise, ground: Ground) -> Flesh { self.grow(self.armed.as_ref().map(|b| b.body(&b.at_rest(), self.tint)), p, ground) }
    /// Nothing but a body on arms, so there is nothing to grow and no face to put on
    pub fn bare(&self) -> bool { self.parts.len() <= 1 && self.traits.is_empty() }
    /// The same around a body that is there already
    pub fn grow(&self, mut body: Option<Patch>, p: &Poise, ground: Ground) -> Flesh {
        let mut out = Flesh::default();
        let w = Warp::new(p, self.crown_height(), ground);
        let stand = self.stand + p.settle;
        for part in &self.parts { for seat in &part.seats {
            let a = seat.pin.map(|pin| w.anchor(pin, &out.patches, seat.dir));
            let first = out.patches.len();
            if let (None, Some(body)) = (&a, body.take()) { out.patches.push(body); continue; }
            match (part.form, a) {
                (Form::Slug { l, t, h }, None) => slug(l, t, h, stand, &w, part.piece, &mut out),
                (Form::Slug { l, t, h }, Some(a)) => limb_out(&w, &a, l, t * 0.8, 0.4 + h, part.side, seat, part.piece, true, &mut out),
                (Form::Blob { l, t, w: wide }, None) => blob_body(l, t, wide, stand, &w, part.piece, &mut out),
                (Form::Blob { l, t, w: wide }, Some(a)) => blob_on(l, t, wide, &a, if part.loose { Some(&w) } else { None }, part.piece, &mut out),
                (Form::Spun { rows, h, .. }, None) => spun_body(&rows, h, stand, &w, part.piece, &mut out),
                (Form::Spun { rows, h, .. }, Some(mut a)) => {
                    if part.loose { a.p[1] = a.p[1].max((w.ground)(a.p[0], a.p[2]) + 0.5 * h * (1.0 - a.n[1]).max(0.0)); }
                    spun_on(&rows, h, &a, part.piece, &mut out);
                }
                (Form::Spiral { r, turns }, None) => { let a = w.stand_on(stand); spiral(r, turns, &a, self.apex, 0.02, p, part.piece, &mut out); shell_dweller(r, turns, &a, self.apex, &w, part.piece, &mut out) }
                (Form::Spiral { r, turns }, Some(mut a)) => {
                    if part.loose { a.p[1] = a.p[1].max((w.ground)(a.p[0], a.p[2]) + r * (0.7 - 0.9 * a.n[1]).max(0.0)); } // nor does a shell
                    spiral(r, turns, &a, self.apex, 0.32, p, part.piece, &mut out);
                    let low = if part.loose { lowest(&out.patches[first..], ground) } else { 0.0 };
                    if low < -0.1 * r {
                        out.patches.truncate(first);
                        a.p[1] -= low + 0.1 * r;
                        spiral(r, turns, &a, self.apex, 0.32, p, part.piece, &mut out);
                    }
                }
                (Form::Limb { l, r, curl }, None) => stem(l, r, curl, stand, &w, part.piece, &mut out),
                (Form::Limb { l, r, curl }, Some(a)) => if part.leg { leg(&w, &a, l, r, curl, seat, part.piece, self.long, &mut out) } else { limb_out(&w, &a, l, r, curl, part.side, seat, part.piece, part.head, &mut out) },
            }
            for q in &mut out.patches[first..] { q.tint = part.tint; }
        } }
        out
    }
    fn crown_height(&self) -> f64 { (self.hub[1] + self.hub_r).max(0.2) }

    /// Where a prop goes: the point, and which way is up there
    pub fn crown(&self, flesh: &Flesh, p: &Poise) -> (V3, V3) {
        let Some(pin) = self.crown else { return (add(p.root, [0.0, self.crown_height(), 0.0]), Y) };
        let (q, n) = pin.at(&flesh.patches);
        let (f, _) = axes(p.yaw + p.turn);
        // With eyes on stalks in front, it sits back on the head like a country prop
        let stalks = self.traits.iter().any(|t| matches!(t.what, Feature::Stalks { .. }));
        let (back, tip) = if stalks { (0.2, 0.13) } else { (0.1, 0.1) };
        (add(mad(q, n, -0.2 * self.hub_r), mul(f, -back * self.hub_r)), norm(add(mix3(n, p.up, 0.5), mul(f, -tip))))
    }

    /// How much of a turn the head has to do for its eyes, because nothing in them shows it
    pub fn turns(&self) -> f64 { self.traits.iter().filter_map(|t| match &t.what { Feature::Eyes(e) | Feature::Stalks { eyes: e, .. } => Some(e.turns()), _ => None }).fold(0.6, f64::max) }

    /// Eyes and mouth, once it is known what there is to look at
    pub fn face(&self, flesh: &mut Flesh, p: &Poise, m: &Mood) {
        let (f, x) = axes(p.yaw + p.turn);
        for t in &self.traits {
            if let Feature::Spots { on, at } = &t.what {
                for q in at { let spot = spot_on(&flesh.patches[*on], q).tinted(t.tint); flesh.patches.push(spot); }
                continue;
            }
            let chart = &self.charts[t.chart];
            // Faces lie on the body as it is without them
            let made = std::mem::take(&mut flesh.patches);
            let mut face = Flesh { patches: Vec::with_capacity(24), ..Flesh::default() };
            let skin = FRONT.kept(|k| chart.pins[k].at(&made));
            let head = Head { skin: &skin, r: self.hub_r.max(0.02), f, x, up: p.up, nods: true };
            match &t.what {
                Feature::Eyes(e) => e.wear(&head, m, Piece::Made(t.piece), t.tint, &mut face),
                Feature::Mouth(lips) => lips.wear(&head, m, &mut face),
                Feature::Stalks { l, r, eyes } => self.stalks(*l, *r, eyes, &head, middle_of_hub(&made, chart), p, m, t, &mut face),
                Feature::Spots { .. } => {}
            }
            drop(skin);
            flesh.patches = made;
            flesh.wear(face);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn stalks(&self, l: f64, r: f64, eyes: &Eyes, h: &Head, middle: V3, p: &Poise, m: &Mood, t: &Trait, out: &mut Flesh) {
        let (f, x, n) = (h.f, h.x, eyes.seats.len());
        for i in 0..n {
            // From one side to the other: -1 and 1 for a pair, 0 for a single one
            let side = if n < 2 { 0.0 } else { let k = (i / 2) as f64 / (n / 2) as f64; (1.0 - k) * if i + 1 == n && n % 2 == 1 { 0.0 } else if i % 2 == 0 { -1.0 } else { 1.0 } };
            let (q, n) = (h.skin)(side * 0.62, 0.82);
            let r = r * (1.0 + 0.1 * m.startle);
            let awake = 1.0 - p.sleep;
            let k = p.t * 1.3 + side * 1.7;
            let sway = add(mul(x, 0.05 * k.sin()), mul(f, 0.05 * (k * 0.8 + 1.0).sin()));
            let goal = if i < 2 { m.gaze } else { m.late };
            let look = norm(flat(sub(goal, q)));
            let long = l * mix(0.42, 1.0 + 0.28 * p.perk + 0.18 * m.startle, awake);
            // They reach up and apart, bend toward what they look at, and trail behind when the head moves
            let mut aim = add(add(p.up, mul(x, side * 0.42)), mul(f, 0.22 + 0.75 * p.sleep + 0.35 * p.covered));
            aim = norm(add(add(aim, mul(look, 0.24 * awake)), sway));
            let tip = add(add(mad(q, aim, long), p.loose), [0.0, -0.35 * l * p.sleep, 0.0]);
            let first = norm(add(mul(n, 0.8), add(mul(f, 0.35 + 1.5 * p.covered), mul(x, side * 0.35))));
            let (b0, b1, b2) = (mad(q, n, -0.5 * r), mad(q, first, long * 0.45), mad(tip, norm(add(p.up, mul(first, 0.3))), -long * 0.4));
            let pts: Vec<V3> = (0..=14).map(|i| bezier(b0, b1, b2, tip, i as f64 / 14.0)).collect();
            let rad: Vec<f64> = (0..=14).map(|i| { let v = i as f64 / 14.0; r * (0.36 - 0.1 * v + 0.5 * (-v * 9.0).exp() + 0.12 * smooth(0.75, 1.0, v)) }).collect();
            let (mut skin, _) = tube(Mat::Skin, Piece::Made(t.piece), 13, pts, rad, x, 1.0);
            for j in 0..4 { for i in 0..13 { let o = j * 13 + i; skin.n[o] = norm(mix3(norm(sub(skin.p[o], middle)), skin.n[o], j as f64 / 4.0)); } }
            out.patches.push(skin.tinted(t.tint));
            let see = norm(sub(goal, tip));
            // Turned a little toward us, or a profile would show the back of its eyes
            let us = norm(sub(m.view, tip));
            let face = norm(add(add(add(mul(f, 0.7), mul(see, 0.7 * awake)), mul(x, side * 0.16)), mul(us, 0.75 * (1.0 - 0.5 * p.sleep))));
            let c = add(tip, mul(p.up, r * 0.45));
            // What it looks with cheats toward the lens as well, as in drawn eyes: from the side it would be a thin line
            let far = len(sub(goal, c)).max(0.1);
            let gaze = mad(c, norm(add(mul(sub(goal, c), 1.0 / far), mul(us, 0.55 * awake))), far);
            eyes.on_ball(i, c, r, face, norm(add(p.up, mul(x, side * 0.12))), if side < 0.0 { -1.0 } else { 1.0 }, gaze, m, Piece::Made(t.piece), t.tint, out);
            out.tips.push(tip);
        }
    }
}
/// An outline that starts in the middle, so that nobody looks in from above
fn closed(outline: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut line = outline.to_vec();
    if line[0][0] > 0.02 { line.insert(0, [0.0, outline[0][1]]); }
    line
}
/// A round body with arms stands and moves on them
fn armed_body(make: &Make) -> Option<Armed> {
    if !make.parts.iter().any(|p| matches!(p.shape, Shape::Arms { .. })) { return None; }
    match make.parts.first()?.shape {
        Shape::Spun { ref outline, .. } => Some(Armed::new(closed(outline), 1.0, make.size)),
        Shape::Blob { long, tall, wide } => Some(Armed::new((0..ROWS).map(|i| egg(i as f64 / (ROWS - 1) as f64, 0.0)).map(|[r, y]| [r * wide / 2.0, y * tall]).collect(), long / wide.max(0.01), make.size)),
        _ => None,
    }
}
/// Places for spots on a patch, well apart, not underneath, and clear of a face if there is one
fn scattered(p: &Patch, count: usize, size: f64, face: bool) -> Vec<[f64; 4]> {
    let e = 0.02;
    // How many meters a whole step to the side and along the patch would be, there
    let scale = |u: f64, v: f64| { let g = |a: f64, b: f64| p.sample(a.rem_euclid(1.0), clamp01(b)).p; (len(sub(g(u + e, v), g(u - e, v))) / (2.0 * e), len(sub(g(u, v + e), g(u, v - e))) / (2.0 * e)) };
    let most = (0..200).map(|i| { let (a, b) = scale((i % 20) as f64 / 20.0, 0.05 + 0.1 * (i / 20) as f64); a * b }).fold(1e-9, f64::max);
    let mut out: Vec<([f64; 4], V3, f64)> = Vec::new();
    for i in 0..4000 {
        if out.len() >= count { break; }
        let (u, v, r) = (hash(i, 17), hash(i, 31), size * mix(0.55, 1.15, hash(i, 47)));
        let ((a, b), q) = (scale(u, v), p.sample(u, v));
        if hash(i, 59) > a * b / most || a < 5.0 * r || b < 3.0 * r || v < 0.04 || v > 0.96 { continue; }
        if q.n[1] < -0.3 || face && q.n[2] > 0.45 || out.iter().any(|o| len(sub(o.1, q.p)) < 1.25 * (o.2 + r)) { continue; }
        out.push(([u, v, r / a, r / b], q.p, r));
    }
    out.into_iter().map(|o| o.0).collect()
}
fn spot_on(p: &Patch, [u, v, a, b]: &[f64; 4]) -> Patch {
    let mid = p.sample(*u, *v);
    let far = 0.03 * len(sub(p.sample((u + a).rem_euclid(1.0), *v).p, mid.p));
    let mut spot = Patch::build(Mat::Spot, Piece::Spot, 15, 4, PatchSpec { outward: Some(mad(mid.p, mid.n, -1.0)), wrap: false }, |q, k| {
        let (s, c) = (q * TAU).sin_cos();
        let q = p.sample((u + c * k * a).rem_euclid(1.0), v + s * k * b);
        mad(q.p, q.n, 0.003 + far)
    });
    for n in &mut spot.n { if dot(*n, mid.n) < 0.0 { *n = mul(*n, -1.0); } }
    spot
}
/// How far eyes stand out from a head if they are plain balls that look ahead. People keep this distance to each other whatever kind of eyes they have.
fn eye_room(chart: &Chart, patches: &[Patch], r: f64, az: f64, high: f64) -> Vec<V3> {
    [-az, az].into_iter().flat_map(|az| {
        let (q, n) = chart.at(patches, az, 0.2);
        let (c, out) = (mad(q, n, -0.32 * r), norm(mad(n, [0.0, 0.0, 1.0], 0.35)));
        plain_eye(c, r, out, norm(sub([0.0, high, 9.0], c)))
    }).collect()
}
/// The same at the end of a stalk
fn stalk_room(tip: V3, r: f64, side: f64, high: f64) -> Vec<V3> {
    let (to, c) = ([0.0, high, 9.0], mad(tip, Y, 0.45 * r));
    let see = norm(sub(to, tip));
    let out = norm(add(mul(see, 1.45), [0.16 * side, 0.0, 0.7]));
    let mut all = plain_eye(c, r, out, norm(add(norm(sub(to, c)), mul(see, 0.55))));
    all.extend(cap(c, mul(out, -1.0), 0.56 * PI, 1.07 * r, 7));
    all
}
/// A ball, and on it a disc with a smaller one inside that look somewhere, but not all the way around
fn plain_eye(c: V3, r: f64, out: V3, mut look: V3) -> Vec<V3> {
    for _ in 0..8 { if dot(look, out) >= 1f64.cos() { break; } look = norm(mad(look, out, 0.35)); }
    [(out, 0.62 * PI, 1.0, 8), (look, 0.86, 1.014, 5), (look, 0.6, 1.028, 5)].into_iter().flat_map(|(d, half, k, rows)| cap(c, d, half, k * r, rows)).collect()
}
/// Points on a ball around a direction
fn cap(c: V3, d: V3, half: f64, r: f64, rows: usize) -> impl Iterator<Item = V3> {
    let (a, b) = (across(d), cross(across(d), d));
    (0..25 * (rows + 1)).map(move |k| {
        let ((st, ct), (sh, ch)) = (((k % 25) as f64 / 24.0 * TAU).sin_cos(), ((k / 25) as f64 / rows as f64 * half).sin_cos());
        mad(c, add(mul(d, ch), mul(add(mul(a, ct), mul(b, st)), sh)), r)
    })
}
/// The same for a plain mouth, which sits lower if there are eyes of this size
fn mouth_room(chart: &Chart, patches: &[Patch], head: f64, eyes: Option<f64>, wide: f64) -> Vec<V3> {
    let (el, w) = (eyes.map_or(-0.05, |e| clamp(0.06 - 0.98 * e / head, -0.8, -0.34)), clamp(wide * 0.62 / head, 0.05, 0.9));
    let on = |az: f64, el: f64, high: f64| { let (q, n) = chart.at(patches, az, el); mad(q, n, high * head) };
    let lips = (0..57).map(|i| { let k = (i % 19) as f64 / 9.0 - 1.0; on(k * w, el + (0.013 * (1.0 - k * k).max(0.0).sqrt() + 0.004) * w / 0.17 * 0.9 * (1.0 - (i / 19) as f64), 0.05) });
    let cheeks = (0..120).map(|i| { let ((s, c), v) = (((i % 15) as f64 / 14.0 * TAU).sin_cos(), (i / 15 % 4) as f64 / 3.0); on(if i < 60 { -1.0 } else { 1.0 } * (w + 0.36) + c * v * 0.2, el + 0.16 + s * v * 0.12, 0.035) });
    lips.chain(cheeks).collect()
}
fn middle_of_hub(patches: &[Patch], chart: &Chart) -> V3 {
    let ends = [0, CU - 1, CU * (CV - 1), CU * CV - 1, CU * CV / 2].map(|k| chart.pins[k].at(patches));
    let c = mul(ends.iter().fold([0.0; 3], |a, e| add(a, e.0)), 0.2);
    let n = norm(ends.iter().fold([0.0; 3], |a, e| add(a, e.1)));
    mad(c, n, -0.15 * len(sub(ends[0].0, ends[1].0)))
}
fn middle(p: &Patch) -> V3 {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for q in &p.p { for k in 0..3 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } }
    mul(add(lo, hi), 0.5)
}
/// Fuller below, like something with weight. From top to bottom: radius and height, both up to 1.
fn egg(v: f64, feet: f64) -> [f64; 2] {
    let (s, k) = (v * PI).sin_cos();
    let y = 0.5 + (0.5 + feet) * k;
    [s.max(0.0).powf(0.86) * (1.0 + 0.13 * (0.5 - y) + if feet > 0.0 { 0.08 * smooth(0.25, 0.0, y) } else { 0.0 }), y.max(0.004)]
}
fn spun_body(rows: &[[f64; 2]; ROWS], h: f64, stand: f64, w: &Warp, piece: u8, out: &mut Flesh) {
    let core = w.at([0.0, stand + 0.5 * h, 0.0], 0.0, 0.0);
    out.patches.push(Patch::build(Mat::Skin, Piece::Made(piece), 41, ROWS, PatchSpec { outward: Some(core), wrap: true }, |u, v| {
        let ([r, y], (sa, ca)) = (rows[(v * (ROWS - 1) as f64).round() as usize], (u * TAU).sin_cos());
        w.at([-sa * r, stand + y, -ca * r], smooth(0.2, 0.9, y / h), 0.0)
    }));
}
fn spun_on(rows: &[[f64; 2]; ROWS], h: f64, a: &Anchor, piece: u8, out: &mut Flesh) {
    let at = mad(a.p, a.n, -0.06 * h);
    out.patches.push(Patch::build(Mat::Skin, Piece::Made(piece), 33, ROWS, PatchSpec { outward: Some(mad(at, a.n, 0.45 * h)), wrap: true }, |u, v| {
        let ([r, y], (sa, ca)) = (rows[(v * (ROWS - 1) as f64).round() as usize], (u * TAU).sin_cos());
        add(at, add(add(mul(a.x, -sa * r), mul(a.f, -ca * r)), mul(a.n, y)))
    }));
}
impl Form { fn patches(&self, root: bool) -> usize { match self { Form::Spiral { .. } => 3 + root as usize, _ => 1 } } }

/// Where something is attached: point, outward, forward along the surface, and across
#[derive(Clone, Copy)]
struct Anchor { p: V3, n: V3, f: V3, x: V3 }

/// Bends the rest pose into the current one
struct Warp<'a> { p: &'a Poise, f: V3, x: V3, tall: f64, floor: f64, ground: Ground<'a>, wide: f64 }
impl<'a> Warp<'a> {
    fn new(p: &'a Poise, tall: f64, ground: Ground<'a>) -> Self {
        let (f, x) = axes(p.yaw);
        Warp { p, f, x, tall, floor: ground(p.root[0], p.root[2]), ground, wide: 1.0 / p.squash.max(0.3).sqrt() }
    }
    /// `x` right, `y` up, `z` forward. `turned` is how much of the head's turn applies, around `pivot`.
    fn at(&self, q: V3, turned: f64, pivot: f64) -> V3 {
        let k = (q[1] / self.tall).max(0.0);
        let (mut x, mut z) = (q[0] * self.wide, q[2] * self.wide);
        if turned > 0.0 {
            let (s, c) = (self.p.turn * turned).sin_cos();
            let d = z - pivot;
            (x, z) = (x * c + d * s, pivot - x * s + d * c);
        }
        let y = q[1] * self.p.squash;
        let mut w = add(self.p.root, add(add(mul(self.x, x), mul(self.f, z)), mul(self.p.up, y)));
        w = add(w, mul(self.p.lag, k.powf(1.4).min(1.6)));
        // What is near the ground follows the ground
        let near = (1.0 - smooth(0.1, 0.75, k)) * (1.0 - self.p.air);
        w[1] += ((self.ground)(w[0], w[2]) - self.floor) * near;
        w
    }
    fn anchor(&self, pin: Pin, patches: &[Patch], dir: V3) -> Anchor {
        let (p, n) = pin.at(patches);
        let want = add(add(mul(self.x, dir[0]), mul(self.p.up, dir[1])), mul(self.f, dir[2]));
        let n = norm(add(n, mul(want, 0.6)));
        let along = if dot(n, self.f).abs() > 0.85 { self.p.up } else { self.f };
        let f = norm(mad(along, n, -dot(n, along)));
        Anchor { p, n, f, x: cross(n, f) }
    }
    fn stand_on(&self, h: f64) -> Anchor { let p = self.at([0.0, h, 0.0], 0.0, 0.0); Anchor { p, n: self.p.up, f: self.f, x: self.x } }
}

struct SlugLine { rows: Vec<[f64; 4]>, tops: Vec<f64>, head: V3 }
/// Center line of a slug at rest: height and distance forward, half width and half height, tail to head
fn slug_line(l: f64, t: f64, h: f64, stand: f64) -> SlugLine {
    let rise = smooth(0.0, 1.8 * t, h);
    let hy = mix(0.74 * t, 0.42 * t + h, rise);
    let hz = l * mix(0.43, 0.335, rise);
    let knots: [[f64; 4]; 8] = [
        [-0.62 * l, 0.10 * t, 0.05 * t, 0.05 * t], [-0.50 * l, 0.24 * t, 0.36 * t, 0.26 * t], [-0.33 * l, 0.47 * t, 0.74 * t, 0.54 * t], [-0.13 * l, 0.64 * t, 0.98 * t, 0.74 * t],
        [0.07 * l, 0.66 * t, 0.98 * t, 0.76 * t], [mix(0.25, 0.235, rise) * l, mix(0.68 * t, 0.62 * t + 0.16 * h, rise), 0.86 * t, 0.78 * t],
        [mix(0.36, 0.305, rise) * l, mix(0.72 * t, 0.5 * t + 0.56 * h, rise), 0.72 * t, 0.72 * t], [hz, hy, 0.98 * t, 0.94 * t],
    ];
    const BODY: usize = 38;
    let mut rows: Vec<[f64; 4]> = (0..BODY).map(|i| spline(&knots, (i as f64 / (BODY - 1) as f64).powf(0.96))).collect();
    let mut tops: Vec<f64> = rows.iter().map(|r| smooth(0.3 * t + 0.62 * t, 0.62 * t + 0.62 * h.max(0.5 * t), r[1]) * rise).collect();
    // The head closes like an egg
    let e = [mix(1.0, 0.22, rise), mix(0.1, 0.975, rise)];
    for i in 1..=11 {
        let (s, c) = (i as f64 / 11.0 * PI / 2.0).sin_cos();
        rows.push([hz + e[0] * s * 1.02 * t, hy + e[1] * s * 1.02 * t, 0.98 * t * c.max(0.0), 0.94 * t * c.max(0.0)]);
        tops.push(1.0 * rise);
    }
    for r in &mut rows { r[1] += stand; }
    SlugLine { rows, tops, head: [0.0, hy + stand, hz] }
}

fn slug(l: f64, t: f64, h: f64, stand: f64, w: &Warp, piece: u8, out: &mut Flesh) {
    let p = w.p;
    let lift = (h * (1.0 + 0.55 * p.perk) * (1.0 - 0.5 * p.sleep)).max(0.0);
    let g = slug_line(l, t, lift, stand);
    let pivot = 0.26 * l;
    let nod = 0.5 * t * p.sleep;
    let last = g.rows.len() - 1;
    let wave = |z: f64| ((z / (0.5 * l) + p.gait / (0.5 * l)) * TAU).sin(); // foot waves run back to front
    let skin = Patch::build(Mat::Skin, Piece::Made(piece), 33, last + 1, PatchSpec { outward: None, wrap: true }, |u, v| {
        let i = (v * last as f64).round() as usize;
        let r = g.rows[i];
        let (a, b) = (g.rows[i.saturating_sub(1)], g.rows[(i + 1).min(last)]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let m = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-9);
        let (tz, ty) = if i > 38 { (g.rows[38][0] - g.rows[37][0], g.rows[38][1] - g.rows[37][1]) } else { (d[0] / m, d[1] / m) };
        let tm = (tz * tz + ty * ty).sqrt().max(1e-9);
        let (tz, ty) = (tz / tm, ty / tm);
        let (s, c) = (u * TAU).sin_cos();
        let low = smooth(-0.1, -0.85, c) * (1.0 - g.tops[i]);
        // A soft skirt along the foot, rippling as it goes
        let ripple = wave(r[0]) * (0.25 + p.going) * low;
        let side = w_of(&r) * (1.0 + 0.2 * low + 0.1 * ripple);
        let pulse = 1.0 + 0.05 * p.going * wave(r[0] + 0.12 * l) * (1.0 - g.tops[i]);
        let q = [-s * side, r[1] + c * r[3] * tz * pulse, r[0] - c * r[3] * ty + nod * g.tops[i]];
        let mut q = [q[0], q[1].max(stand + 0.004 + 0.012 * l * (ripple * 0.5).max(0.0)), q[2]];
        if i == 0 { q[1] = q[1].max(0.02 * t); }
        w.at(q, g.tops[i], pivot)
    });
    out.tips.push(skin.p[0]);
    out.patches.push(skin);
}

fn blob_body(l: f64, t: f64, wide: f64, stand: f64, w: &Warp, piece: u8, out: &mut Flesh) {
    let feet = if stand > 0.0 { 0.0 } else { 0.07 };
    let c = [0.0, stand + 0.5 * t, 0.0];
    let core = w.at(c, 0.0, 0.0);
    out.patches.push(Patch::build(Mat::Skin, Piece::Made(piece), 41, 27, PatchSpec { outward: Some(core), wrap: true }, |u, v| {
        let ([full, y], (sa, ca)) = (egg(v, feet), (u * TAU).sin_cos());
        w.at([-sa * full * wide / 2.0, stand + y * t, -ca * full * l / 2.0], smooth(0.2, 0.9, y), 0.0)
    }));
}
fn blob_on(l: f64, t: f64, wide: f64, a: &Anchor, w: Option<&Warp>, piece: u8, out: &mut Flesh) {
    let mut c = mad(a.p, a.n, 0.3 * t);
    // On a foot or a tail it rests on the ground instead of sinking in
    let half = 0.5 * ((a.x[1] * wide).powi(2) + (a.f[1] * l).powi(2) + (a.n[1] * t).powi(2)).sqrt();
    if let Some(w) = w { c[1] = c[1].max((w.ground)(c[0], c[2]) + 0.92 * half); }
    out.patches.push(Patch::build(Mat::Skin, Piece::Made(piece), 33, 21, PatchSpec { outward: Some(c), wrap: true }, |u, v| {
        let ((s, k), (sa, ca)) = ((v * PI).sin_cos(), (u * TAU).sin_cos());
        // It widens where it meets its parent, so the join looks grown
        let foot = 1.0 + 0.3 * smooth(-0.2, -0.9, k);
        let r = s.powf(0.9) * foot;
        add(c, add(add(mul(a.x, -sa * r * wide / 2.0), mul(a.f, -ca * r * l / 2.0)), mul(a.n, k * t / 2.0)))
    }));
}

/// The line a shell winds along. It widens as it goes, each turn rests on the one before, and it climbs along its axis.
struct Coil { whole: f64, b: f64, k: f64, end: f64, c: V3, n: V3, f: V3, x: V3, apex: f64, size: f64 }
impl Coil {
    fn new(size: f64, turns: f64, a: &Anchor, apex: f64, sink: f64, p: &Poise) -> Coil {
        let grow = clamp(3.3 - 0.36 * turns, 1.85, 3.1); // how much wider after each full turn
        let k = (grow - 1.0) / (grow + 1.0);
        let end = size / (1.0 + k) * 1.16; // the opening's distance from the axis
        let tilt = -0.12 + 0.3 * dot(p.lag, a.f) / size.max(0.05);
        let roll = 0.1 * apex + 0.3 * dot(p.lag, a.x) / size.max(0.05);
        let n = norm(add(add(a.n, mul(a.f, tilt)), mul(a.x, roll)));
        let f = norm(mad(a.f, n, -dot(a.f, n)));
        let c = add(mad(a.p, n, end * (1.0 + k * 0.7) - sink * size), mul(f, -0.04 * size));
        Coil { whole: turns * TAU, b: grow.ln() / TAU, k, end, c, n, f, x: cross(n, f), apex, size }
    }
    /// Distance of the tube's middle from the axis at `q` radians
    fn far(&self, q: f64) -> f64 { self.end * ((q - self.whole) * self.b).exp() }
    fn along(&self, r: f64) -> f64 { self.apex * (0.6 * (self.end - r) - 0.1 * self.size) }
    /// Middle of the tube at `q` radians, the way out from the axis there, and the distance from it
    fn at(&self, q: f64) -> (V3, V3, f64) {
        let r = self.far(q);
        let (s, co) = (-PI / 2.0 + 0.3 - (self.whole - q)).sin_cos();
        let e = add(mul(self.f, co), mul(self.n, s));
        (add(mad(self.c, e, r), mul(self.x, self.along(r))), e, r)
    }
    /// Each turn is a little thicker than the room it has, or light would show between them
    fn thick(&self, q: f64) -> f64 {
        self.far(q) * self.k * 1.19 * (1.0 + 0.018 * (q * 9.0).sin()) * (1.0 + 0.1 * smooth(self.whole - 0.35, self.whole - 0.05, q))
    }
    /// The oldest part of a shell is a round knob that fills the first turn. Its middle and radius, and where the tube begins, inside it.
    fn knob(&self) -> (V3, f64, f64) {
        let (r, k) = (self.far(0.0), self.k * 1.19);
        let big = 1.04 * self.far(TAU) * (1.0 - k);
        (mad(self.c, self.x, self.along(0.6 * r)), big, (big / (r * (1.03 + k))).ln() / self.b)
    }
}

#[allow(clippy::too_many_arguments)]
fn spiral(size: f64, turns: f64, a: &Anchor, apex: f64, sink: f64, p: &Poise, piece: u8, out: &mut Flesh) {
    let coil = Coil::new(size, turns, a, apex, sink, p);
    let whole = coil.whole;
    let center = |q: f64| coil.at(q);
    let rows = ((turns * 26.0) as usize).max(18);
    let tube_at = |q: f64, psi: f64, lift: f64| {
        let (m, e, _) = center(q);
        let (s, co) = psi.sin_cos();
        let t = coil.thick(q) + lift;
        add(m, add(mul(e, co * t), mul(coil.x, s * t * 1.06)))
    };
    const NU: usize = 21;
    const KNOB: usize = 10;
    let (heart, big, first) = coil.knob();
    let turn = |j: usize| mix(first, whole, (j - KNOB) as f64 / rows as f64);
    let mut shell = Patch::build(Mat::Skin, Piece::Made(piece), NU, KNOB + rows + 1, PatchSpec { outward: None, wrap: true }, |u, v| {
        let j = (v * (KNOB + rows) as f64).round() as usize;
        if j >= KNOB { return tube_at(turn(j), u * TAU, 0.0); }
        let ((s, co), (su, cu)) = ((j as f64 / (KNOB - 1) as f64 * PI).sin_cos(), (u * TAU).sin_cos());
        add(heart, mul(add(mul(coil.x, coil.apex * co), mul(add(mul(coil.f, cu), mul(coil.n, su)), s)), big))
    });
    for k in 0..shell.p.len() {
        let j = k / NU;
        if j < KNOB { shell.n[k] = norm(sub(shell.p[k], heart)); } else if dot(shell.n[k], sub(shell.p[k], center(turn(j)).0)) < 0.0 { shell.n[k] = mul(shell.n[k], -1.0); }
    }
    out.patches.push(shell);
    // A darker line where the turns meet, on both faces, so the coil reads in every look
    for side in [-1.0, 1.0] {
        let mut line = Patch::build(Mat::Spot, Piece::Made(piece), 5, rows + 1, PatchSpec { outward: None, wrap: false }, |u, v| {
            let q = mix(0.25, whole, v);
            tube_at(q, side * mix(1.86, 2.3, 0.5 + (u - 0.5) * smooth(0.0, 0.12, v)), 0.012 * size)
        });
        for q in 0..line.p.len() { let m = center(mix(0.25, whole, (q / 5) as f64 / rows as f64)).0; if dot(line.n[q], sub(line.p[q], m)) < 0.0 { line.n[q] = mul(line.n[q], -1.0); } }
        out.patches.push(line);
    }
}

const FOOT: usize = 4;
const NECK: usize = 26;
const CAP: usize = 10;
/// A soft column with a round end below and a head on top. `axis`, `rad` and `side` go from 0 at the foot to 1 in the middle of the head.
fn neck(piece: u8, axis: &dyn Fn(f64) -> V3, rad: &dyn Fn(f64) -> f64, side: &dyn Fn(f64) -> V3) -> Patch {
    let (first, last) = (norm(sub(axis(0.05), axis(0.0))), norm(sub(axis(1.0), axis(0.94))));
    let mut rows: Vec<(V3, f64, V3)> = Vec::with_capacity(FOOT + NECK + CAP);
    for i in 0..FOOT { let (s, c) = (i as f64 / FOOT as f64 * PI / 2.0).sin_cos(); rows.push((mad(axis(0.0), first, -0.4 * rad(0.0) * c), rad(0.0) * s, side(0.0))); }
    for i in 0..NECK { let v = i as f64 / (NECK - 1) as f64; rows.push((axis(v), rad(v), side(v))); }
    for i in 1..=CAP { let (s, c) = (i as f64 / CAP as f64 * PI / 2.0).sin_cos(); rows.push((mad(axis(1.0), last, 1.04 * rad(1.0) * s), rad(1.0) * c.max(0.0), side(1.0))); }
    let end = rows.len() - 1;
    Patch::build(Mat::Skin, Piece::Made(piece), 31, rows.len(), PatchSpec { outward: None, wrap: true }, |u, v| {
        let i = (v * end as f64).round() as usize;
        let (c, r, x) = rows[i];
        let t = norm(sub(rows[(i + 1).min(end)].0, rows[i.saturating_sub(1)].0));
        let x = norm(mad(x, t, -dot(x, t)));
        let (s, k) = (u * TAU).sin_cos();
        add(c, add(mul(x, -s * r), mul(cross(t, x), k * r)))
    })
}
/// Middle and radius of a neck, from 0 at the foot to 1 in the head
fn neck_row(q: &Patch, v: f64) -> (V3, f64) {
    let row = (FOOT + (clamp(v, 0.0, 1.0) * (NECK - 1) as f64).round() as usize).min(q.nv - 1) * q.nu;
    let ring = &q.p[row..row + q.nu - 1];
    let c = mul(ring.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / ring.len() as f64);
    (c, len(sub(ring[0], c)))
}

/// A creature that is one upright limb: a wide foot, a waist, and a head that nods over it
fn stem(l: f64, r: f64, curl: f64, stand: f64, w: &Warp, piece: u8, out: &mut Flesh) {
    let p = w.p;
    let head = (1.55 * r).min(0.42 * l);
    let long = (l - head) * (1.0 + 0.14 * p.perk) * (1.0 - 0.22 * p.sleep);
    // The curl leans it back first, then brings the head forward over the foot
    let bend = clamp(curl, -1.5, 1.5) * 0.3 + 0.55 * p.sleep;
    let sway = 0.05 * (p.t * 1.4).sin();
    let axis = |v: f64| {
        let z = long * bend * (v * v - 0.55 * v);
        let x = long * sway * v * v;
        w.at([x, stand + 0.4 * 1.45 * r + long * v * (1.0 - 0.12 * bend * bend * v), z], v, 0.0)
    };
    let rad = |v: f64| spline1(&[1.45 * r, 1.16 * r, 0.9 * r, 0.84 * r, 0.98 * r, 0.86 * head + 0.14 * r, head], v) * w.wide;
    let side = |v: f64| rotate(w.x, p.up, p.turn * smooth(0.2, 0.9, v));
    out.patches.push(neck(piece, &axis, &rad, &side));
    out.tips.push(axis(1.0));
}

/// Whoever lives in a shell: looks out of the opening, and draws back in to sleep
fn shell_dweller(size: f64, turns: f64, a: &Anchor, apex: f64, w: &Warp, piece: u8, out: &mut Flesh) {
    let p = w.p;
    let coil = Coil::new(size, turns, a, apex, 0.02, p);
    let (inside, door) = (coil.at(coil.whole - 0.9).0, coil.at(coil.whole).0);
    let r = 0.92 * coil.thick(coil.whole);
    let come = 1.0 - 0.72 * p.sleep;
    let out_of = norm(add(coil.f, mul(p.up, 0.2)));
    let nose = add(mad(door, out_of, 2.1 * r * come), add(mul(p.up, (1.35 + 0.8 * p.perk) * r * come), add(mul(p.lag, 0.8), mul(p.loose, 0.5))));
    let mut nose = nose;
    nose[1] = nose[1].max((w.ground)(nose[0], nose[2]) + 1.05 * r);
    let (b1, b2) = (mad(door, coil.f, 0.7 * r), mad(nose, p.up, -0.8 * r * come));
    let axis = |v: f64| bezier(inside, b1, b2, nose, v);
    let rad = |v: f64| r * spline1(&[0.55, 0.78, 0.86, 0.84, 0.88, 0.98, 1.02], v);
    let side = |v: f64| rotate(w.x, p.up, p.turn * smooth(0.4, 1.0, v));
    out.patches.push(neck(piece, &axis, &rad, &side));
}
fn spline1(knots: &[f64; 7], v: f64) -> f64 { let k = knots.map(|x| [x]); spline(&k, clamp01(v))[0] }

/// Where a limb's head is: the thickest place in its outer half
fn widest_end(rad: &[f64]) -> usize { (rad.len() / 2..rad.len()).max_by(|a, b| rad[*a].total_cmp(&rad[*b])).unwrap_or(0) }
/// Distances along a limb and how thick it is there. All of them end round: horns and ears stay full, arms and tails taper.
fn limb_shape(l: f64, r: f64, side: Side, head: bool) -> Vec<(f64, f64)> {
    const N: usize = 26;
    let (tip, bulge) = match side { Side::Top => (0.5, 0.26), Side::Under => (0.6, 0.0), _ => (0.3, 0.05) };
    let end = if head { (1.5 * r).min(0.4 * l) } else { (tip * r).min(0.3 * l) };
    (0..=N).map(|i| {
        let v = 1.0 - (1.0 - i as f64 / N as f64).powf(1.7); // more rings where it closes
        let at = v * l;
        let body = r * (mix(1.0, tip, v) + bulge * (v * PI).sin()) + 0.45 * r * (-v * 9.0).exp();
        let round = |r: f64| { let q = clamp((at - (l - end)) / end, 0.0, 1.0); r * (1.0 - q * q).sqrt() };
        if head {
            let full = l - end;
            (v, if at > full { round(end) } else { mix(body, end, smooth(full - 1.9 * end, full, at)) })
        } else { (v, if at > l - end { round(body.min(end * 1.25)) } else { body }) }
    }).collect()
}

/// Arms, tails, horns and necks: they leave the surface at right angles, curl, sway and trail behind
#[allow(clippy::too_many_arguments)]
fn limb_out(w: &Warp, a: &Anchor, l: f64, r: f64, curl: f64, side: Side, seat: &Seat, piece: u8, head: bool, out: &mut Flesh) {
    let p = w.p;
    let shape = limb_shape(l, r, side, head);
    let k = seat.k as f64;
    let up = p.up;
    // Curling is toward the sky for tails and arms, and forward for whatever stands up
    let (d0, toward) = match side {
        Side::Top => (norm(add(a.n, mul(up, 0.5))), w.f),
        Side::Back => (norm(add(a.n, mul(up, 0.05))), up),
        Side::Under => (norm(add(a.n, mul(up, -0.2))), w.f),
        _ => (norm(add(a.n, mul(up, -0.35))), up),
    };
    let axis = norm(cross(d0, toward));
    let (sway, slow) = (0.1 * (p.t * 1.5 + k * 1.9).sin(), 0.12 * (p.t * 1.1 + k * 2.3).cos());
    let mut q = mad(a.p, a.n, -0.5 * r);
    let mut pts = vec![q];
    for i in 1..shape.len() {
        let v = shape[i].0;
        let ang = curl * v.powf(1.5) + sway * v + 0.5 * p.going * (p.gait * 3.0 + k * 2.0 - v * 2.5).sin() * v * 0.4;
        let d = rotate(rotate(d0, axis, ang), up, slow * v);
        q = mad(q, d, (v - shape[i - 1].0) * l);
        pts.push(add(q, mul(p.loose, v * v * (l / 0.4).min(1.2))));
    }
    let rad: Vec<f64> = shape.iter().map(|x| x.1).collect();
    for (q, r) in pts.iter_mut().zip(&rad) { q[1] = q[1].max((w.ground)(q[0], q[2]) + r * 0.8); }
    out.tips.push(pts[pts.len() - 1]);
    let (mut skin, _) = tube(Mat::Skin, Piece::Made(piece), 15, pts, rad, a.x, 1.0);
    for j in 0..5 { for i in 0..15 { let o = j * 15 + i; skin.n[o] = norm(mix3(a.n, skin.n[o], 0.35 + 0.65 * j as f64 / 5.0)); } }
    out.patches.push(skin);
}

/// A leg with a planted foot that steps when the body has moved on
#[allow(clippy::too_many_arguments)]
fn leg(w: &Warp, a: &Anchor, l: f64, r: f64, curl: f64, seat: &Seat, piece: u8, long: f64, out: &mut Flesh) {
    let p = w.p;
    const N: usize = 20;
    let o = norm(flat(a.n));
    let stride = (0.9 * l + 0.25 * long).max(0.1);
    let pair = if seat.k % 2 == 0 { 0.0 } else { 0.5 };
    let phase = (p.gait / stride + pair + 0.25 * (seat.k / 2) as f64).rem_euclid(1.0);
    let swing = phase > 0.6;
    let slide = if swing { mix(-0.5, 0.5, smooth(0.6, 1.0, phase)) } else { mix(0.5, -0.5, phase / 0.6) };
    let hop = if swing { ((phase - 0.6) / 0.4 * PI).sin() } else { 0.0 };
    let walk = smooth(0.0, 0.25, p.going);
    let mut foot = add(mad(flat(a.p), o, 0.34 * l), mul(w.f, slide * stride * 0.6 * walk));
    foot[1] = mix((w.ground)(foot[0], foot[2]) + r * 0.55 + hop * walk * 0.3 * l, a.p[1] - 0.75 * l, p.air);
    let hip = mad(a.p, a.n, -0.6 * r);
    let (b1, b2) = (add(mad(hip, o, 0.42 * l), [0.0, -0.05 * l, 0.0]), add(foot, [0.0, 0.42 * l, 0.0]));
    let mut pts: Vec<V3> = (0..=14).map(|i| bezier(hip, b1, b2, foot, i as f64 / 14.0)).collect();
    // The toe lies down and curls
    let toe = norm(mad(o, w.f, 0.5));
    let axis = norm(cross(toe, Y));
    for i in 1..=N - 14 { let v = i as f64 / (N - 14) as f64; let last = pts[pts.len() - 1]; pts.push(mad(last, rotate(toe, axis, curl * v * v * 0.8), 0.24 * l / (N - 14) as f64)); }
    let rad: Vec<f64> = (0..=N).map(|i| { let v = i as f64 / N as f64; let t = r * (0.62 * (1.0 - v).powf(0.8) + 0.34 + 0.4 * (-v * 9.0).exp()); if i == N { t * 0.45 } else { t } }).collect();
    out.tips.push(pts[N]);
    let (mut skin, _) = tube(Mat::Skin, Piece::Made(piece), 13, pts, rad, norm(cross(o, Y)), 1.0);
    for j in 0..4 { for i in 0..13 { let q = j * 13 + i; skin.n[q] = norm(mix3(o, skin.n[q], 0.3 + 0.7 * j as f64 / 4.0)); } }
    out.patches.push(skin);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;

    /// The largest patch of sky, in pixels, that shows through a body: background with no way out of the picture
    fn hole(p: &Patch, dir: V3) -> usize {
        const N: usize = 260;
        let r = norm(cross(dir, Y));
        let u = cross(r, dir);
        let mut q: Vec<[f64; 2]> = p.p.iter().map(|q| [dot(*q, r), dot(*q, u)]).collect();
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for q in &q { for k in 0..2 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } }
        let k = (N - 8) as f64 / (hi[0] - lo[0]).max(hi[1] - lo[1]);
        for q in &mut q { *q = [4.0 + (q[0] - lo[0]) * k, 4.0 + (q[1] - lo[1]) * k]; }
        let mut full = vec![false; N * N];
        for j in 0..p.nv - 1 { for i in 0..p.nu - 1 {
            let o = j * p.nu + i;
            for t in [[o, o + 1, o + p.nu + 1], [o, o + p.nu + 1, o + p.nu]] {
                let t = t.map(|i| q[i]);
                let edge = |a: [f64; 2], b: [f64; 2], x: f64, y: f64| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
                let area = edge(t[0], t[1], t[2][0], t[2][1]);
                if area.abs() < 1e-9 { continue; }
                let span = |k: usize| t.iter().map(|q| q[k]).fold(f64::MAX, f64::min) as usize..=t.iter().map(|q| q[k]).fold(0.0, f64::max).ceil() as usize;
                for y in span(1) { for x in span(0) { if (0..3).all(|n| edge(t[n], t[(n + 1) % 3], x as f64, y as f64) / area >= -1e-6) { full[y * N + x] = true; } } }
            }
        } }
        // The first stretch of background starts in the corner: that is the outside. All others are holes.
        let mut found = Vec::new();
        for first in 0..N * N {
            let (mut todo, mut n) = (vec![first], 0);
            while let Some(i) = todo.pop() {
                if std::mem::replace(&mut full[i], true) { continue; }
                n += 1;
                let (x, y) = (i % N, i / N);
                if x > 0 { todo.push(i - 1); }
                if x + 1 < N { todo.push(i + 1); }
                if y > 0 { todo.push(i - N); }
                if y + 1 < N { todo.push(i + N); }
            }
            if n > 0 { found.push(n); }
        }
        found.into_iter().skip(1).max().unwrap_or(0)
    }

    #[test]
    fn a_shell_is_closed() {
        let all: Vec<(f64, f64, f64)> = (5..=50).flat_map(|i| [(0.5, i as f64 / 10.0, -1.0), (0.5, i as f64 / 10.0, 1.0)]).chain([0.05, 3.0].into_iter().flat_map(|size| [0.5, 1.0, 2.0, 3.3, 5.0].map(|turns| (size, turns, 1.0)))).collect();
        let bad: Vec<String> = all.par_iter().filter_map(|&(size, turns, apex)| {
            let mut body = Flesh::default();
            let a = Anchor { p: [0.0; 3], n: Y, f: [0.0, 0.0, 1.0], x: [1.0, 0.0, 0.0] };
            spiral(size * 0.66, turns, &a, apex, 0.32, &Poise::rest(), 0, &mut body);
            // From both sides, turned as far as a creature may turn, and from a little below to well above
            let views = [0.0, PI].into_iter().flat_map(|side| [-1.1, -0.7, -0.35, 0.0, 0.35, 0.7, 1.1].map(|az| side + az)).flat_map(|az| [-0.1f64, 0.15, 0.4].map(|el| (az, el)));
            let (n, az, el) = views.map(|(az, el)| (hole(&body.patches[0], [az.cos() * el.cos(), -el.sin(), az.sin() * el.cos()]), az, el)).max_by_key(|v| v.0)?;
            // A lone pixel in the corner between two turns is the raster, not a hole
            (n > 2).then(|| format!("size {size}, {turns} turns: {n} pixels of sky, seen from {az:.2}, {el:.2}"))
        }).collect();
        for b in &bad { println!("{b}"); }
        assert!(bad.is_empty(), "{} shells have holes", bad.len());
    }
}
