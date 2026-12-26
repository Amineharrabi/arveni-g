//! The table one shot is played on: a painted board that curves around its far side, and a lamp close by.
//! It is set up anew for every shot, from where the lens and the people will be, and stands still while the shot lasts.
use super::clays::Hour;
use arveni::model::LandForm;
use g_core::*;

/// The board: upright, round around the stage, and leaning over it far above. Its middle is as high as the horizon painted on it.
#[derive(Clone, Copy, Debug)]
pub struct Board { pub o: V3, pub r: f64, /** where it begins to lean over, above the horizon */ pub top: f64 }
impl Board {
    /// Where a look from here in this direction ends: the point, which way the board faces there, and how far that is
    pub fn hit(&self, from: V3, d: V3) -> (V3, V3, f64) {
        let c = sub(from, self.o);
        let (a, b, k) = (d[0] * d[0] + d[2] * d[2], c[0] * d[0] + c[2] * d[2], c[0] * c[0] + c[2] * c[2] - self.r * self.r);
        let t = if a > 1e-9 { (-b + (b * b - a * k).max(0.0).sqrt()) / a } else { 1e9 };
        if c[1] + t * d[1] <= self.top || d[1] <= 0.0 { let t = t.min(1e4); let p = mad(from, d, t); return (p, norm([self.o[0] - p[0], 0.0, self.o[2] - p[2]]), t); }
        let up = add(self.o, [0.0, self.top, 0.0]);
        let c = sub(from, up);
        let b = dot(c, d);
        let t = -b + (b * b - dot(c, c) + self.r * self.r).max(0.0).sqrt();
        let p = mad(from, d, t);
        (p, norm(sub(up, p)), t)
    }
}

/// Moments of a shot at which somebody looks before the table is set up
const LOOKS: usize = 9;
/// The far side of the stage. The board never stands nearer than this, or it would cut into the ground people see.
fn rear(form: LandForm) -> f64 { match form { LandForm::Dunes => -20.5, _ => -9.5 } }

#[derive(Clone, Debug)]
pub struct Table {
    /// Where the lens stands on average, and what is level ahead and to the right of it
    pub eye: V3, pub ahead: V3, pub right: V3,
    pub board: Board,
    /// How far the board is, straight ahead, and how much of its width the lens sees
    pub deep: f64, pub wide: f64,
    /// The lowest angle anybody looks at, under the horizon
    pub down: f64,
    /// The far things go along with a lens that travels far, 0 to 1, as if the table was moved on under it
    pub follow: f64,
    /// Where the lamp hangs and how wide it is. What it points at, and how far around that shadows are fine.
    pub lamp: V3, pub bulb: f64, pub middle: V3, pub near: f64,
    /// The same for the lamp of the board, which is far away
    pub beam: V3, pub back: V3, pub far: f64,
    /// How far from the lens a level table begins to rise to its horizon
    pub rise: f64, level: f64,
}

impl Table {
    pub fn new(stage: &dyn Stage, shot: usize, now: &State) -> Table {
        let (film, own) = (stage.film(), [now.cam]);
        let cams = if stage.cams(shot).is_empty() { &own[..] } else { stage.cams(shot) };
        let flat = film.place.page.is_some() || stage.plain().is_some();
        let form = film.place.land.form;
        let n = cams.len() as f64;
        let eye = mul(cams.iter().fold([0.0; 3], |s, c| add(s, c.eye)), 1.0 / n);
        let ahead = norm(cams.iter().fold([0.0; 3], |s, c| add(s, norm([c.f[0], 0.0, c.f[2]]))));
        let ahead = if len(ahead) < 0.5 { [0.0, 0.0, -1.0] } else { ahead };
        let right = norm(cross(ahead, [0.0, 1.0, 0.0]));
        let travel = cams.iter().map(|c| len(sub(c.eye, eye))).fold(0.0, f64::max);
        let follow = smooth(6.0, 12.0, travel);
        let lens = cams.iter().map(|c| c.aspect / c.s).fold(0.0, f64::max);

        // Who will be where, seen from the lens as it moves along
        let (start, dur) = film.shots.get(shot).map_or((now.t, 0.0), |s| (s.start, s.dur));
        let (mut deep, mut focus, mut stand, mut people) = (6.0f64, Vec::new(), 0.0f64, Vec::new());
        for k in 0..LOOKS {
            let s = stage.at(start + (dur - 1e-3).max(0.0) * k as f64 / (LOOKS - 1) as f64);
            let from = add(eye, mul(sub(s.cam.eye, eye), follow));
            for a in &s.actors {
                let z = dot(sub(a.middle, from), ahead);
                let (q, m) = (s.cam.project(a.middle), 1.0 + a.scale * s.cam.s / z.max(0.3));
                if z > 0.0 && q[2] > 0.0 && q[0].abs() < m && q[1].abs() < m { deep = deep.max(z + a.scale + if flat { 2.0 } else { 6.0 }); stand = stand.max(z + a.scale); people.extend([a.middle, a.top]); }
            }
            let z = s.actors.get(s.focus).map_or(len(sub(s.cam.target, s.cam.eye)), |a| s.cam.depth(a.middle)).max(0.4);
            focus.push((mad(s.cam.eye, s.cam.f, z), z));
        }
        for t in stage.trees() {
            let z = dot(sub(t.base, eye), ahead);
            if z > 0.0 && dot(sub(t.base, eye), right).abs() < 2.0 * z * lens + t.spread { deep = deep.max(z + t.spread + 1.5); stand = stand.max(z + t.trunk_r); }
        }
        if !flat && ahead[2] < -0.3 { deep = deep.max((rear(form) - eye[2]) / ahead[2]); }
        // Wide enough that the lens is always inside
        let mut board = Board { o: [0.0; 3], r: 40.0f64.max(2.2 * deep), top: 0.35 * deep };
        for _ in 0..12 {
            board.o = mad(eye, ahead, deep - board.r);
            if cams.iter().all(|c| len(sub(mad(c.eye, sub(c.eye, eye), -follow), board.o)) < board.r - 2.0) { break; }
            board.r *= 1.4;
        }

        focus.sort_by(|a, b| a.1.total_cmp(&b.1));
        let z = focus[LOOKS / 2].1;
        let middle = mul(focus.iter().fold([0.0; 3], |s, f| add(s, f.0)), 1.0 / LOOKS as f64);
        let seen = (z * lens).max(0.5);
        let roam = focus.iter().map(|f| len(sub(f.0, middle))).fold(0.0, f64::max);
        let hour = Hour::of(stage.sky().time);
        // Always from the left. Nearly the same way in every shot, but never quite away from the lens.
        let front = norm(add(ahead, [-0.27, 0.0, -0.96]));
        let front = if len(front) < 0.5 { ahead } else { front };
        let left = cross([0.0, 1.0, 0.0], front);
        let hang = 2.5 * seen + 1.5;
        let toward = |side: f64, high: f64| {
            let ((s, c), (up, level)) = (f64::to_radians(side).sin_cos(), f64::to_radians(high).sin_cos());
            add(mul(add(mul(left, s), mul(front, -c)), level), [0.0, up, 0.0])
        };
        let (side, high) = if flat { (40.0, 50.0) } else if stage.sky().behind { (168.0, 36.0) } else { (hour.side, hour.high) };
        // Nobody would hang a lamp behind a tree. It goes lower, or to the side, until it reaches whoever is there.
        let round: Vec<(V3, f64)> = stage.trees().iter().flat_map(|t| t.lobes.iter().map(|l| (l.c, 1.2 * l.r)).chain(t.pos.iter().zip(&t.radius).filter(|(_, r)| **r > 0.12).map(|(p, r)| (*p, r + 0.2)))).collect();
        let hidden = |way: V3| {
            let lamp = mad(middle, way, hang);
            let dark = |p: &V3| { let d = sub(lamp, *p); let (far, d) = (len(d), norm(d)); round.iter().any(|(c, r)| { let c = sub(*c, *p); let at = dot(c, d); at > 0.0 && at < 0.68 * far && len(mad(c, d, -at)) < r + 0.05 * hang }) };
            people.iter().filter(|p| dark(p)).count() as f64 / people.len().max(1) as f64
        };
        let mut best = (f64::MAX, toward(side, high));
        if !flat && !stage.sky().behind { for up in [0.0, -8.0, -16.0, -24.0, -32.0] { for off in [0.0, -14.0, 14.0, -28.0, 26.0, -1.7 * side] {
            let way = toward(side + off, (high + up).max(15.0));
            let cost = hidden(way) + 0.007 * f64::abs(up) + 0.006 * f64::abs(off).min(50.0);
            if cost < best.0 { best = (cost, way); }
        } } }
        let way = best.1;
        let far = (0.62 * deep).max(0.45 * deep + 0.8 * deep * lens).max(6.0) + travel * (1.0 - follow);
        let back = mad(eye, ahead, 0.62 * deep);
        let down = cams.iter().map(|c| (1.0 / c.s).atan() - c.f[1].asin()).fold(0.1, f64::max);
        Table {
            eye, ahead, right, board, deep, wide: 1.25 * deep * lens + travel * (1.0 - follow) + 2.0, down: down.min(1.1) + 0.06, follow,
            lamp: mad(middle, way, hang), bulb: 0.1 * hang, middle, near: 1.25 * seen + 0.6 + roam.min(1.5 * seen), beam: mad(back, way, 2.6 * far), back, far, rise: (stand + 0.8).min(deep - 2.0).max(0.5 * deep), level: stage.level(),
        }
    }
    /// How far the far things have gone along by now
    pub fn shift(&self, cam: &Cam) -> V3 { mul(sub(cam.eye, self.eye), self.follow) }
    /// A place on the board: angles from the usual ones of the sky, seen from where the lens stands
    pub fn on(&self, az: f64, el: f64) -> (V3, V3, f64) { self.board.hit(self.eye, crate::shade::aim(az, el)) }

    /// A plain table is not level. Behind the last thing that stands on it, it rises until it meets the horizon on the board,
    /// so a few steps look like miles. Returns how high it is there, and how far away that place would be on a real plain.
    pub fn plain(&self, stage: &dyn Stage, x: f64, z: f64) -> (f64, f64) {
        let (real, d) = (stage.height(x, z), [x - self.eye[0], z - self.eye[2]]);
        let r = d[0].hypot(d[1]);
        if r <= self.rise || stage.film().place.land.form != LandForm::Flat { return (real, r); }
        let way = [d[0] / r, 0.0, d[1] / r];
        let end = self.board.hit([self.eye[0], self.board.o[1], self.eye[2]], way).2.max(self.rise + 0.5);
        let high = (self.board.o[1] - self.level).max(0.05);
        // Where water begins it ends lower, and the water is above it
        let edge = stage.shore(self.eye[0] + way[0] * 50.0).map_or(0.0, |s| { let far = ((s - self.eye[2]) / way[2].min(-0.15)).max(end + 1.0); high * end / far });
        let u = ((r - self.rise) / (end - self.rise)).max(0.0);
        let y = real + (high - edge) * if u > 1.0 { 1.0 + 1.7 * (u - 1.0) } else { u.powf(1.7) };
        (y, r * high / (self.board.o[1] - y).max(0.002 * high))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whoever_looks_at_the_board_sees_it_everywhere() {
        let b = Board { o: [2.0, 4.0, 14.0], r: 40.0, top: 9.0 };
        for el in -8..=15 { for az in -6..=6 {
            let d = crate::shade::aim(az as f64 * 0.2, el as f64 * 0.1);
            let (p, n, t) = b.hit([1.0, 4.4, 18.0], d);
            assert!(t > 0.0 && dot(n, d) < 0.0, "{az} {el}");
            let c = sub(p, b.o);
            let off = if c[1] <= b.top + 1e-6 { c[0].hypot(c[2]) } else { len(sub(c, [0.0, b.top, 0.0])) };
            assert!((off - b.r).abs() < 1e-6, "{az} {el}: {off}");
        } }
    }
}
