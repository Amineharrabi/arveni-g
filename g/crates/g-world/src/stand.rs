//! Four frames that are made by where the lens stands, not by how far back it is: `tiny` from afar, `low` out of the grass,
//! `long` straight against the light, `over` past somebody's back. Each has one formula, and tries a few places before it settles.
use crate::{flesh::*, shoot::*, story::*};
use arveni::model::{Cover, Film, Frame, LandForm, Time};
use g_core::*;

/// What a frame can choose within its formula, found once for the whole shot
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    /// The angle it looks from
    pub az: f64,
    /// Where the subject stands from left to right, -1 to 1. For `over`: on which side of the back it stands, -1 or 1.
    pub x: f64,
    /// Height of the lens and distance, compared to what the frame asks for
    pub up: f64, pub back: f64,
    /// Only for `over`: how far behind the back, and the tangent of half its lens
    pub behind: f64, pub half: f64,
}
impl Default for Stand { fn default() -> Self { Stand { az: VIEW, x: 0.0, up: 1.0, back: 1.0, behind: 1.7, half: 0.35 } } }

/// Everybody a picture is about, as one box turned toward the camera
struct Group { away: V3, /** the middle of their feet */ foot: V3, span: f64, tall: f64, /** the tallest and the smallest of them */ big: f64, small: f64 }
impl Group {
    fn new(rooms: &[Room], az: f64) -> Group {
        let (side, away) = ([az.cos(), 0.0, -az.sin()], [az.sin(), 0.0, az.cos()]);
        let ends = |v: V3, r: f64| rooms.iter().map(|q| dot(q.p, v)).zip(rooms).fold((f64::MAX, f64::MIN), |m, (x, q)| (m.0.min(x - r * q.r), m.1.max(x + r * q.r)));
        let ((lo, hi), (back, front)) = (ends(side, 1.0), ends(away, 0.0));
        let floor = rooms.iter().map(|r| r.p[1]).fold(f64::MAX, f64::min);
        let top = rooms.iter().map(|r| r.p[1] + r.high).fold(f64::MIN, f64::max);
        let mid = add(mul(side, 0.5 * (lo + hi)), mul(away, 0.5 * (back + front)));
        Group { away, foot: [mid[0], floor, mid[2]], span: hi - lo, tall: top - floor, big: rooms.iter().map(|r| r.high).fold(0.0, f64::max), small: rooms.iter().map(|r| r.high).fold(f64::MAX, f64::min) }
    }
    /// How far back a lens can go before the land ends
    fn most(&self) -> f64 {
        let way = |p: f64, d: f64, lo: f64, hi: f64| if d > 1e-6 { (hi - p) / d } else if d < -1e-6 { (lo - p) / d } else { 1e3 };
        way(self.foot[0], self.away[0], -43.0, 41.0).min(way(self.foot[2], self.away[2], -18.0, 22.0)).max(4.0)
    }
    /// A place for its middle that keeps all of it in the picture
    fn within(&self, x: f64, wide: f64) -> f64 { let free = (0.88 - 0.5 * self.span / wide).max(0.0); clamp(x, -free, free) }
}

/// Where a lens in `eye` has to look so that `p` is at this place in the picture, -1 to 1. `half` is the tangent of half its angle.
fn toward(eye: V3, p: V3, at: [f64; 2], half: f64, aspect: f64) -> V3 {
    let (d, x, y) = (sub(p, eye), at[0] * half * aspect, at[1] * half);
    let long = len(d).max(1e-6);
    let tilt = clamp(d[1] / long * ((1.0 + x * x + y * y) / (1.0 + y * y)).sqrt(), -1.0, 1.0).asin() - y.atan();
    let turn = heading(d) + x.atan2(tilt.cos() - y * tilt.sin());
    mad(eye, [turn.sin() * tilt.cos(), tilt.sin(), turn.cos() * tilt.cos()], long)
}
/// Where a curve that goes up once and then down first reaches 0. If it never does: the place from where on it rises less than `worth` a meter.
/// When the curve changes a little, so does this.
fn first_rise(curve: impl Fn(f64) -> f64, most: f64, worth: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, most);
    for _ in 0..30 { let (a, b) = (lo + 0.4 * (hi - lo), lo + 0.6 * (hi - lo)); if curve(a) - worth * a < curve(b) - worth * b { lo = a; } else { hi = b; } }
    let top = 0.5 * (lo + hi);
    if curve(top) <= 0.0 { return top; }
    (lo, hi) = (0.0, top);
    for _ in 0..30 { let m = 0.5 * (lo + hi); if curve(m) < 0.0 { lo = m; } else { hi = m; } }
    hi
}
fn lens(half: f64) -> f64 { half.atan().to_degrees() * 2.0 }
const TAN_25: f64 = 0.466_307_658_155;

/// How high the grass stands, in meters
pub fn grass(film: &Film) -> f64 {
    let land = &film.place.land;
    if land.form == LandForm::Nothing || land.of != Cover::Grass { 0.0 } else if film.place.long_grass { 0.36 } else { 0.16 }
}
/// Radius of the sun or the moon as every look draws it, in radians
fn disc(time: Time) -> f64 { match time { Time::Dusk => 0.068, Time::Dawn => 0.06, Time::Day => 0.055, Time::Night => 0.05 } }
/// How deep the straight line from the lens to `p` goes through the ground, in meters
fn buried(ground: Ground, eye: V3, p: V3) -> f64 { (1..24).map(|i| { let q = mix3(eye, p, i as f64 / 24.0); ground(q[0], q[2]) - q[1] }).fold(0.0, f64::max) }
/// How much of a ball around `p` hides behind leaves and twigs, 0 to 1
pub fn veiled(c: &Cast, eye: V3, p: V3, r: f64) -> f64 {
    let (way, far) = (norm(sub(p, eye)), len(sub(p, eye)));
    let near = |t: &&Tree| { let d = sub(t.crown, eye); len(sub(d, mul(way, clamp(dot(d, way), 0.0, far)))) < t.height.max(t.spread) };
    let share = |q: V3, size: f64| {
        let d = sub(q, eye);
        let k = dot(d, way);
        if k < 0.05 || k > far - 0.5 * r { return 0.0; }
        // Compared at the distance of the leaf, which looks bigger the nearer it is
        let ball = r * k / far;
        if len(sub(d, mul(way, k))) < ball + size { (size / ball).powi(2).min(1.0) } else { 0.0 }
    };
    c.trees.iter().filter(near).map(|t| t.leaves.iter().map(|l| share(l.p, 0.45 * l.size)).sum::<f64>()).sum::<f64>().min(1.0)
}

impl Plan {
    /// Eye, aim and lens of one of the four frames. For `over` the last room is the back it looks past.
    pub fn stands(&self, c: &Cast, rooms: &[Room], far: f64) -> (V3, V3, f64) {
        let (s, aspect, ground) = (&self.stand, self.aspect, c.surface);
        let x = if self.passes { 0.0 } else { s.x };
        let up = 0.45 * rooms.iter().map(|r| r.up).fold(0.0, f64::max);
        if let (Frame::Over, [face, .., back]) = (self.frame, rooms) { return self.past(c, face, back, far); }
        let g = Group::new(rooms, s.az);
        // What is nearest to the lens is lowest in the picture
        let foot = add(mad(g.foot, g.away, if self.frame == Frame::Low { 0.6 * g.small.min(0.5 * g.span) } else { 0.0 }), [0.0, up, 0.0]);
        match self.frame {
            Frame::Tiny => {
                // Two may be bigger, so that the smaller one can still be seen
                let want = if self.subjects.len() > 1 { (g.small / 0.052).max(g.big / 0.09) } else { g.big / 0.052 }.max(g.span / (1.6 * self.aspect));
                let d = (want / (2.0 * TAN_25) * far).min(g.most());
                let half = clamp(want * far / (2.0 * d), TAN_25, 0.577);
                let eye = mad(foot, g.away, d);
                let eye = [eye[0], ground(eye[0], eye[2]) + 1.3 * s.up, eye[2]];
                // Somebody high in the air is high in the picture, for without the land below nobody sees how big the place is
                let foot = [foot[0], foot[1].min(ground(foot[0], foot[2]) + 0.12 * d), foot[2]];
                (eye, toward(eye, foot, [g.within(x, d * half * aspect), -0.46], half, aspect), lens(half))
            }
            Frame::Long => {
                let light = self.light[1] / len(flat(self.light)).max(1e-6);
                let high = (1.9 * g.tall).max(g.span / (0.8 * aspect)) * far;
                // In an upright picture a title can only stand above the disc, so the disc has to leave some sky there
                let least = if self.titled && aspect <= 1.0 { disc(c.film.place.sky.time) / 0.6 } else { 0.0702 };
                let d = ((high / 2.0 / least.max(4.5f64.to_radians().tan())).min(15.0) * s.back).clamp(1.2, g.most());
                let half = clamp(high / 2.0 / d, least, 0.577);
                let eye = mad(foot, g.away, d);
                let eye = [eye[0], (foot[1] + 0.62 * g.tall - d * light).max(ground(eye[0], eye[2]) + 0.35 * s.up), eye[2]];
                (eye, toward(eye, foot, [g.within(x, d * half * aspect), -0.62], half, aspect), lens(half))
            }
            _ => {
                let d = (1.8 * g.tall).max(g.span / (if self.subjects.len() > 1 { 1.68 } else { 1.4 } * TAN_25 * aspect)) * far * s.back;
                let eye = mad(foot, g.away, d);
                let eye = [eye[0], (g.foot[1] + (0.28 * g.tall).min(0.8) * s.up).max(ground(eye[0], eye[2]) + 0.22), eye[2]];
                (eye, toward(eye, foot, [g.within(x, d * TAN_25 * aspect), -0.86], TAN_25, aspect), 50.0)
            }
        }
    }

    /// From behind one to the face of the other
    fn past(&self, c: &Cast, face: &Room, back: &Room, far: f64) -> (V3, V3, f64) {
        let s = &self.stand;
        let to = flat(sub(face.p, back.p));
        let apart = len(to).max(0.8 * (face.r + back.r)).max(0.2);
        let dir = if len(to) > 1e-3 { norm(to) } else { [0.0, 0.0, -1.0] };
        let half = (s.half * far).min(0.7);
        let behind = s.behind * s.half * far / half;
        let (long, wide) = (apart + behind, half * self.aspect);
        // Side by side in the picture, with air between them, and no further aside than that takes. Two who are close never have
        // that much. For them it goes on while there is something to gain, or it would end up beside them instead of behind one.
        let air = |x: f64| {
            let between = (x / behind).atan() - (x / long).atan();
            (between - (back.r / behind.hypot(x) + face.r / long.hypot(x)) - 0.2 * s.up * wide).min(between - 0.6 * wide)
        };
        let step = first_rise(air, 1.2 * long, 0.3 * wide / long);
        let eye = add(mad(back.p, dir, -behind), mul([-dir[2], 0.0, dir[0]], s.x * step));
        // As high as the one in front, but not so high that the other one is seen from above
        let high = (back.p[1] + back.high).min(face.p[1] + 0.8 * face.high + 0.22 * long).max((c.surface)(eye[0], eye[2]) + clamp(0.9 * back.high, 0.22, 0.35)) + (s.back - 1.0) * face.high.max(back.high);
        let eye = [eye[0], high, eye[2]];
        let share = face.high / (2.0 * half * len(flat(sub(face.p, eye))));
        let low = (-share - if self.titled { 0.22 } else { 0.05 }).max(-0.9);
        let foot = add(face.p, [0.0, 0.45 * face.up, 0.0]);
        (eye, toward(eye, foot, [0.3 * s.x, low], half, self.aspect), lens(half))
    }
    /// The lens for a pair that far apart: whoever is looked at takes two fifths of the height, and the back a third of the width.
    /// Past somebody huge we stand close, with a long lens for the small one beyond, so the back is a dark flank along one side.
    /// Past somebody small we stand close too, with a lens wide enough for the huge one above them.
    fn pair(&mut self, face: &Room, back: &Room, apart: f64) {
        let (close, small) = (1.6 * back.r + 0.9, 0.14 * clamp(face.high / 0.5, 0.45, 1.0));
        let most = mix(0.4245, 0.7, smooth(0.45, 0.2, back.high / face.high));
        let (mut half, mut behind) = (0.35, close);
        for _ in 0..8 {
            half = clamp((face.high / 0.84).max(face.r / (0.3 * self.aspect)) / (apart + behind), small, most);
            behind = clamp(back.r.min(1.2 * face.high.max(face.r)) / (0.45 * half * self.aspect), close, 3.0 * back.r + 1.6).max(face.high / (1.6 * half) - apart);
        }
        (self.stand.half, self.stand.behind) = (half, behind);
    }

    /// Try the places a frame can stand in, and keep the best picture. The price it could not avoid says how good that is.
    pub fn settle(&mut self, c: &Cast, story: &Story, highs: &[f64], shot: usize) -> f64 {
        let scene = &story.scenes[shot];
        let mut tries: Vec<(f64, Stand)> = Vec::new();
        let first = self.stand;
        let mut add = |cost: f64, s: Stand| tries.push((cost, s));
        // Some room ahead of whoever looks or goes to one side
        let ahead = |az: f64| -clamp(1.4 * dot(self.way, [az.cos(), 0.0, -az.sin()]), -1.0, 1.0);
        let one = self.subjects.len() == 1;
        match self.frame {
            Frame::Tiny => for (i, az) in [0.12, -0.12, 0.34, -0.34, 0.56, -0.56, 0.8, -0.8].into_iter().enumerate() { for (k, side) in [1.0, -1.0].into_iter().enumerate() { for (u, up) in [1.0, 0.55, 1.6].into_iter().enumerate() {
                add(0.2 * i as f64 + 0.25 * k as f64 + 0.3 * u as f64, Stand { az, x: 0.35 * side, up, ..first });
            } } },
            // Between two there may be more air than the disc is wide, so there the lens can go further aside
            Frame::Long => for (i, off) in [0.0, 0.02, -0.02, 0.04, -0.04, 0.1, -0.1, 0.17, -0.17].into_iter().enumerate().take(if one { 5 } else { 9 }) { for back in [1.0, 0.8, 1.25, 0.65, 1.6, 0.5, 2.0, 2.6, 3.3, 4.2] {
                let az = heading(flat(self.light)) + std::f64::consts::PI + off;
                let x = if self.titled && self.aspect > 1.0 { 0.36 } else if one { 0.16 * ahead(az) } else { 0.0 };
                for up in [1.0, 0.65] { add(0.15 * i as f64 + 0.7 * f64::ln(back).abs() + if up < 1.0 { 0.2 } else { 0.0 }, Stand { az, x, back, up, ..first }); }
            } },
            // A step to one side can bring a big face beside it all the way in, or out
            Frame::Low => for (i, off) in [0.0, 0.22, -0.3, 0.5, -0.6, 0.8, -0.9, 1.1, -1.2].into_iter().enumerate() { for back in [1.0, 1.35] { for up in [1.0, 1.6] { for aside in [0.0, -0.3, 0.3] {
                let az = VIEW + off;
                add(0.4 * i as f64 + 4.0 * (back - 1.0) + 2.0 * (up - 1.0) + f64::abs(aside), Stand { az, x: if one { 0.18 * ahead(az) + aside } else { 0.0 }, up, back, ..first });
            } } } },
            _ => {
                // From the viewer's side of the two, unless something stands there. Then further aside, or higher.
                let [face, .., back] = &self.rooms(c, story, highs, shot, mix(scene.start, scene.end, 0.5))[..] else { return 0.0 };
                let (near, apart) = (if face.p[0] >= back.p[0] { 1.0 } else { -1.0 }, clamp01((face.p[0] - back.p[0]).abs()));
                for (i, x) in [near, -near].into_iter().enumerate() { for (k, up) in [1.0, 1.75, 2.5, 3.5].into_iter().enumerate() { for back in [1.0, 1.2, 1.5, 1.9] {
                    add(1.5 * i as f64 * apart + 0.4 * k as f64 + 1.2 * (back - 1.0), Stand { x, up, back, ..first });
                } } }
            }
        }
        let mut best = (first, f64::MAX, f64::MAX);
        tries.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (cost, s) in tries {
            if cost >= best.1 { break; }
            self.stand = s;
            self.keep_still(c, story, highs, shot);
            let price = self.price(c, story, highs, shot);
            if cost + price < best.1 - 1e-9 { best = (s, cost + price, price); }
        }
        self.stand = best.0;
        self.keep_still(c, story, highs, shot);
        best.2
    }

    /// A picture against the light that would show no light gives way to an ordinary one, and so does one past a back that would show no face
    pub fn doubt(&mut self, c: &Cast, price: f64) {
        if self.frame == Frame::Over && price > 3.5 { self.instead = Some((Frame::Medium, "something stands between the two from everywhere behind the first, so \"over\" became medium on both.".into())); }
        if self.frame != Frame::Long || price < 2.0 { return; }
        let who = self.subjects.iter().find_map(|l| match l { Look::Actor(a) => Some(c.players[*a].name.as_str()), Look::Tree(k) => Some(c.tree_names[*k].as_str()), _ => None }).unwrap_or("it");
        self.instead = Some((Frame::Medium, format!("the {} can't be brought behind {who} with nothing in between, so \"long\" became medium.", if c.film.place.sky.time == Time::Night { "moon" } else { "sun" })));
    }

    /// What is wrong with the picture: somebody hidden, or without what this frame is about
    fn price(&self, c: &Cast, story: &Story, highs: &[f64], shot: usize) -> f64 {
        const LOOKS: usize = 9;
        let scene = &story.scenes[shot];
        let named = self.subjects.len();
        // Bodies in the way count as wide as they really are, legs and all
        let body = |b: usize| self.sizes.get(b).copied().unwrap_or([highs[b], c.players[b].r.max(c.players[b].ahead)]);
        let whole = |cam: &Cam, rooms: &[Room]| rooms.iter().map(|r| 6.0 * clamp01(buried(c.surface, cam.eye, mad(r.p, Y, 0.1 * r.high)) / (0.3 * r.high))).sum::<f64>()
            + match self.frame { Frame::Long => self.glow(c, cam, rooms), Frame::Tiny => rooms.iter().map(|r| self.lost(c, cam, r)).sum::<f64>(), _ => 0.0 };
        let hidden = (0..LOOKS).map(|j| {
            let t = mix(scene.start, scene.end, j as f64 / (LOOKS - 1) as f64);
            let (cam, rooms) = (self.at(c, story, highs, shot, t), self.rooms(c, story, highs, shot, t));
            let but = [self.subjects[0], *self.subjects.last().unwrap_or(&Look::Viewer), self.past.unwrap_or(Look::Viewer)].map(|l| if let Look::Actor(a) = l { Some(a) } else { None });
            // Whoever stands right in front of the lens fills the picture. Those it is about can only come that near if it doesn't move.
            let mut cost = scene.tracks.iter().enumerate().filter(|(b, _)| self.held.is_some() || !but.contains(&Some(*b))).map(|(b, tr)| {
                let (p, [high, r]) = (tr.at(t, c.ground).p, body(b));
                if cam.eye[1] < p[1] + high + 0.2 { 6.0 * smooth(r + 0.5, 0.8 * r, len(flat(sub(cam.eye, p)))) } else { 0.0 }
            }).sum::<f64>();
            for l in &self.subjects {
                let Look::Actor(a) = *l else { continue };
                let face = add(scene.tracks[a].at(t, c.ground).p, [0.0, c.players[a].face, 0.0]);
                if self.passes && cam.project(face)[0].abs() > 1.0 { continue; }
                cost += 5.0 * veiled(c, cam.eye, face, 0.35 * c.players[a].tall.min(1.5)) + posts(c, story, highs, shot, t, cam.eye, face, &[Some(a), but[2]]) + if self.frame == Frame::Over { 0.0 } else { 4.0 * overlap(c, story, shot, t, &cam, a) };
            }
            if self.held.is_none() { cost += whole(&cam, &rooms[..named]); }
            cost += 3.0 * veiled(c, cam.eye, mad(cam.eye, cam.f, 1.2), 0.7);
            if let (Frame::Over, Some(back)) = (self.frame, rooms.last()) {
                // Leaves in front of the back are as bad, and a back that isn't there is worse
                let head = mad(back.p, Y, 0.85 * back.high);
                let q = cam.project(head);
                let [x0, x1] = [-back.r, back.r].map(|x| cam.project(mad(head, cam.r, x))[0]);
                let shows = (x1.min(1.0) - x0.max(-1.0)) / (x1 - x0).clamp(1e-6, 2.0);
                cost += 0.5 * posts(c, story, highs, shot, t, cam.eye, head, &[but[0], but[2]]) + 3.0 * veiled(c, cam.eye, head, 0.4 * back.high.min(1.5))
                    + 4.0 * (clamp01((-0.5 - q[1]) / 0.4) + clamp01((0.4 - shows) / 0.3)) + clamp01(q[1] - 1.0);
            }
            // Left, right, bottom and top in the picture
            let frame = |p: V3, [high, r]: [f64; 2]| { let [x0, x1] = [-r, r].map(|x| cam.project(mad(p, cam.r, x))[0]); [x0, x1, cam.project(p)[1], cam.project(mad(p, Y, high))[1]] };
            let face = frame(rooms[0].p, [rooms[0].high, rooms[0].r]);
            // How much of its upper half is behind something nearer
            let behind = |b: [f64; 4]| { let half = 0.5 * (face[2] + face[3]); clamp01((face[1].min(b[1]) - face[0].max(b[0])) / (face[1] - face[0]).max(1e-6)) * clamp01((b[3] - half) / (face[3] - half).max(1e-6)) };
            if let (Frame::Over, Some(back)) = (self.frame, rooms.last()) { cost += 5.0 * behind(frame(back.p, [back.high, back.r])); }
            // Whoever is named is the picture. Somebody else in front of it may take a corner of it, but no corner should cut through a big face.
            let far = dot(sub(rooms[0].p, cam.eye), cam.f);
            cost += scene.tracks.iter().enumerate().filter(|(b, _)| !but.contains(&Some(*b))).map(|(b, tr)| {
                let p = tr.at(t, c.ground).p;
                let d = dot(sub(p, cam.eye), cam.f);
                if d < 0.2 { return 0.0; }
                let b = frame(p, body(b));
                let [x0, x1, y0, y1] = b.map(|x| clamp(x, -1.0, 1.0));
                let (wide, high) = ((x1 - x0) / (b[1] - b[0]).max(1e-6), 0.5 * (y1 - y0));
                let cut = if self.frame == Frame::Low { 3.0 * wide * (1.0 - wide) * smooth(0.2, 0.6, high) } else { 0.0 };
                if d > far { return cut; }
                cut + 12.0 * (0.5 * (x1 - x0) * high - 0.04).max(0.0) + if self.frame == Frame::Over { 3.0 * behind(b) } else { 0.0 }
            }).sum::<f64>();
            cost
        }).sum::<f64>() / (LOOKS * named) as f64;
        // Through a wide lens the disc is small, and one of two much bigger than the other
        let wide = if self.frame == Frame::Long { 8.0 * (1.0 / self.at(c, story, highs, shot, self.start).s - 0.14).max(0.0) } else { 0.0 };
        wide + hidden + self.held.as_ref().map_or(0.0, |h| whole(&self.at(c, story, highs, shot, self.start), &h.0[..named]) / named as f64)
    }

    /// `long` without a disc behind the head is nothing, and neither is one that is all behind it. Behind two who stand further apart it hangs between them.
    fn glow(&self, c: &Cast, cam: &Cam, rooms: &[Room]) -> f64 {
        let (light, size) = (self.light, disc(c.film.place.sky.time));
        // The land behind them may rise higher than the light stands, or a trunk hide it
        let wood = |way: V3| c.trees.iter().enumerate().filter(|(k, _)| !self.subjects.contains(&Look::Tree(*k))).any(|(_, t)| {
            let (d, w) = (flat(sub(t.base, cam.eye)), flat(way));
            let k = dot(d, w) / dot(w, w).max(1e-9);
            k > 0.0 && len(sub(d, mul(w, k))) < t.trunk_r && cam.eye[1] + way[1] * k < t.base[1] + t.trunk_h
        });
        let open = |way: V3| (1..=30).all(|i| { let q = mad(cam.eye, way, 1.5 * i as f64); (c.surface)(q[0], q[2]) < q[1] }) && !wood(way);
        let marks = rooms.iter().flat_map(|r| [0.4, 0.6, 0.8, 0.95].map(|k| norm(sub(mad(r.p, Y, k * r.high), cam.eye))));
        let share = marks.filter(|way| dot(*way, light) > size.cos() && open(*way)).count() as f64 / (4 * rooms.len()) as f64;
        let q = cam.project(mad(cam.eye, light, 1000.0));
        let (mut left, mut right) = (f64::MIN, f64::MAX);
        for r in rooms { for x in [-1.0, 1.0] { let e = cam.project(mad(r.p, cam.r, x * r.r))[0]; if cam.project(r.p)[0] < q[0] { left = left.max(e); } else { right = right.min(e); } } }
        let between = if rooms.len() > 1 && left > f64::MIN && right < f64::MAX && q[2] > 0.0 && (-0.7..0.8).contains(&q[1]) && open(light) { 0.85 * clamp01((right - left) * cam.aspect / (2.0 * size * cam.s)) } else { 0.0 };
        // What of the disc still shows beside and above them, a fifth of it at least
        let (q0, d) = (mad(cam.eye, light, 1000.0), 1000.0 * size.tan());
        let over = |p: [f64; 3]| rooms.iter().any(|r| { let (f, h) = (cam.project(r.p), cam.project(mad(r.p, Y, r.high))); (p[0] - f[0]).abs() < 0.8 * (cam.project(mad(r.p, cam.r, r.r))[0] - f[0]).abs() && p[1] < h[1] });
        let shows = (0..24).filter(|i| { let (a, k) = (*i as f64 * 2.4, ((*i as f64 + 0.5) / 24.0).sqrt() * d); { let p = add(q0, add(mul(cam.r, k * a.cos()), mul(cam.u, k * a.sin()))); !over(cam.project(p)) && open(norm(sub(p, cam.eye))) } }).count() as f64 / 24.0;
        let shut = c.trees.iter().flat_map(|t| &t.lobes).filter(|l| { let d = sub(l.c, cam.eye); let k = dot(d, light); k > 0.0 && len(sub(d, mul(light, k))) < l.r + 0.5 * size * k }).count();
        let crowded = if self.titled && cam.aspect <= 1.0 { 3.0 * (q[1] + size * cam.s - 0.66).max(0.0) } else { 0.0 };
        3.0 * (1.0 - share.max(between)) + (0.6 * shut as f64).min(2.0) + 4.0 * (0.25 - shows).max(0.0) + crowded
    }

    /// A small figure needs something light or dark behind it, and the light somewhere else
    fn lost(&self, c: &Cast, cam: &Cam, r: &Room) -> f64 {
        let place = &c.film.place;
        let hour = |v: [f64; 4]| v[place.sky.time as usize];
        let sky = hour([0.8, 0.8, 0.7, 0.24]);
        let ground = match place.land.of { Cover::Grass => hour([0.5, 0.55, 0.4, 0.2]), Cover::Sand => hour([0.72, 0.76, 0.6, 0.3]), Cover::Snow => hour([0.85, 0.92, 0.72, 0.4]) };
        let me = self.tone * hour([0.9, 1.0, 0.8, 0.5]);
        let behind = |k: f64| {
            let p = mad(r.p, Y, k * r.high);
            let way = norm(sub(p, cam.eye));
            let far = |d: f64| mad(p, way, d);
            if c.trees.iter().flat_map(|t| &t.lobes).any(|l| { let d = sub(l.c, p); let k = dot(d, way); k > 0.0 && len(sub(d, mul(way, k))) < l.r }) { return 0.6 * ground; }
            if (1..40).any(|i| { let q = far(0.5 * i as f64); (c.surface)(q[0], q[2]) > q[1] }) || way[1] < -0.02 && place.sea { ground } else { sky }
        };
        let faint = [0.35, 0.6, 0.9].iter().map(|k| (0.15 - (behind(*k) - me).abs()).max(0.0) / 0.15).sum::<f64>() / 3.0;
        let (d, head) = (cam.project(mad(cam.eye, self.light, 1000.0)), cam.project(mad(r.p, Y, 0.6 * r.high)));
        let gap = if d[2] > 0.0 && self.light[1] > 0.0 { (d[0] - head[0]).abs() } else { 1.0 };
        1.2 * faint + 1.2 * clamp01(1.0 - gap / 0.45)
    }

    /// The first guess of a frame, and whether the frame makes sense at all for these bodies and their ways. If not: which one does, and why.
    pub fn begin(&mut self, c: &Cast, story: &Story, highs: &[f64], shot: usize) -> Option<(Frame, String)> {
        let scene = &story.scenes[shot];
        let name = |l: Look| match l { Look::Actor(a) | Look::Part(a, _) => c.players[a].name.clone(), Look::Prop(h) => c.film.place.things.iter().filter(|t| c.prop(&t.name) == Some(h)).map(|t| t.name.clone()).collect(), Look::Tree(k) => c.tree_names[k].clone(), _ => String::new() };
        match self.frame {
            Frame::Over => {
                let Some(past) = self.past else { return Some((Frame::Medium, "\"over\" needs a back to look past.".into())) };
                if past == self.subjects[0] { let asked = &c.film.shots[shot].camera; return Some((Frame::Close, format!("{} and {} are in one place, so there is nobody to look past and \"over\" became close.", asked.past.as_deref().unwrap_or_default(), asked.on.concat()))); }
                let steps = ((scene.end - scene.start) * 10.0).ceil() as usize;
                let at = |i: usize| { let r = self.rooms(c, story, highs, shot, mix(scene.start, scene.end, i as f64 / steps as f64)); (r[0], r[r.len() - 1]) };
                let ways: Vec<V3> = (0..=steps).map(|i| { let (a, b) = at(i); flat(sub(a.p, b.p)) }).collect();
                let (near, wide) = ways.iter().map(|w| len(*w)).fold((f64::MAX, 0.0f64), |m, d| (m.0.min(d), m.1.max(d)));
                let (face, back) = at(0);
                if near < 0.45 * (face.r + back.r) { return Some((Frame::Close, format!("{} and {} are too close together for \"over\", so the camera is close on both.", name(past), name(self.subjects[0])))); }
                // Behind one of two who pass each other a camera would have to race around them
                let turn = ways.windows(2).map(|w| dot(norm(w[0]), norm(w[1])).clamp(-1.0, 1.0).acos()).fold(0.0, f64::max) * steps as f64 / (scene.end - scene.start);
                if turn > 0.7 { return Some((Frame::Medium, format!("{} and {} pass each other, so \"over\" became medium on both.", name(past), name(self.subjects[0])))); }
                self.pair(&face, &back, (near * wide).sqrt());
                if back.high < (0.14 * self.stand.half * self.stand.behind).max(0.35 * grass(c.film)) { return Some((Frame::Low, format!("{} is too small beside {} to look past, so \"over\" became low on both.", name(past), name(self.subjects[0])))); }
            }
            Frame::Tiny | Frame::Long => {
                let tall = self.rooms(c, story, highs, shot, scene.start).iter().map(|r| r.high + r.up).fold(0.0, f64::max);
                if tall < 0.35 * grass(c.film) { return Some((Frame::Medium, format!("{} is lower than the grass and can't be seen from afar, so \"{}\" became medium.", name(self.subjects[0]), if self.frame == Frame::Tiny { "tiny" } else { "long" }))); }
            }
            _ => {}
        }
        None
    }
}
