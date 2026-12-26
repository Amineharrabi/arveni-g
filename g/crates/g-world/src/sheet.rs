//! Solid things on a flat page. The page says how much room each of them has, and they stand just as far away as fills it.
use crate::*;

/// One quiet long lens for everything, a little from above
pub fn camera(film: &Film) -> Cam {
    let (eye, tilt) = ([0.0, 0.0, 9.5], 0.13f64);
    Cam::new(eye, add(eye, [0.0, -tilt.sin(), -tilt.cos()]), 18.0, film.size[0] as f64 / film.size[1].max(1) as f64)
}

/// A ring and a house fill the same room on a page. They are built in the same size too, so that light and shadow treat them alike.
pub fn even(film: &mut Film) {
    let placed: Vec<String> = film.place.things.iter().filter_map(|t| if let Kind::Made { make } = &t.kind { Some(make.clone()) } else { None }).collect();
    for name in placed {
        let Some(make) = film.make(&name) else { continue };
        let big = if make.built { let s = Machine::new(film, make, &mut Colors::new(film.place.sky.time)).size(); s[0].max(s[1]).max(s[2]) } else { Creature::new(make, &mut Colors::new(film.place.sky.time)).1.high };
        let grow = if big > 0.0 { 1.2 / big } else { 1.0 };
        // Doing it twice changes nothing
        if (grow - 1.0f64).abs() > 1e-6 { if let Some(m) = film.makes.iter_mut().find(|m| m.name == name) { m.size *= grow; } }
    }
}

const RATE: f64 = 10.0;
const NONE: [f64; 4] = [1e9, 1e9, -1e9, -1e9];

impl World {
    /// Move everything until what it really covers, in all it does, fits its room
    pub(crate) fn settle(&mut self) {
        let cam = camera(&self.film);
        for p in &mut self.players { p.home = mad(cam.eye, cam.f, 6.0); }
        for round in 0..4 {
            let floors = self.players.iter().map(|p| p.home).collect();
            self.land = Land::flat(&self.film, floors);
            self.rehearse();
            self.bodies = self.covered();
            if round == 3 { break; }
            let (size, homes) = (self.film.size.map(|s| s as f64), self.players.iter().map(|p| p.home).collect::<Vec<_>>());
            for (a, home) in homes.into_iter().enumerate() {
                let name = self.players[a].name.clone();
                let (Some(room), Some((_, r))) = (self.page.as_ref().and_then(|p| p.region(&name)), self.bodies.iter().find(|b| b.0 == name)) else { continue };
                let (wide, tall) = ((r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0));
                let grow = ((room.at[2] - room.at[0]) / wide).min((room.at[3] - room.at[1]) / tall);
                let q = cam.project(home);
                let at = [(q[0] * 0.5 + 0.5) * size[0], (0.5 - q[1] * 0.5) * size[1]];
                let to: [f64; 2] = std::array::from_fn(|k| {
                    let (lo, hi, own) = (room.at[k], room.at[k + 2], (r[k + 2] - r[k]) * grow);
                    lo + (hi - lo - own) * (room.lean[k] + 1.0) / 2.0 + (at[k] - r[k]) * grow
                });
                self.players[a].home = cam.unproject(to[0] / size[0] * 2.0 - 1.0, 1.0 - to[1] / size[1] * 2.0, q[2] / grow);
            }
        }
    }
    /// Cameras that never move, for whatever asks for them
    pub(crate) fn watch(&mut self, n: usize) {
        let cam = camera(&self.film);
        self.cams = vec![vec![cam; 24]; n];
        self.eyes = self.film.shots.iter().map(|s| vec![cam.eye; (s.dur * EYE_RATE).ceil() as usize + 2]).collect();
        let jobs: Vec<(usize, usize)> = (0..n).flat_map(|i| (0..self.players.len()).map(move |a| (i, a))).collect();
        let mut done: Vec<Springs> = jobs.par_iter().map(|(i, a)| self.with_scenery(|s| Springs::rehearse(s, *a, *i, &self.motion))).collect();
        self.springs = (0..n).map(|_| done.drain(..self.players.len()).collect()).collect();
    }
    /// Everything each solid thing covers while it is there, in pixels of the film
    fn covered(&self) -> Vec<(String, [f64; 4])> {
        let (cam, [w, h]) = (camera(&self.film), self.film.size.map(|s| s as f64));
        let Some(page) = &self.page else { return vec![] };
        let steps = (self.film.dur * RATE).ceil() as usize;
        let seen: Vec<Vec<[f64; 4]>> = (0..=steps).into_par_iter().map(|k| {
            let t = (k as f64 / RATE).min(self.film.dur - 1e-3);
            let shot = self.shot_at(t);
            let (actors, _) = self.with_scenery(|s| self.perform(s, shot, t, &cam));
            actors.iter().map(|a| {
                let mut r = NONE;
                if page.play.shown(&a.name, t) <= 0.0 { return r; }
                let balls = a.discs.iter().map(|d| (d.p, d.r)).chain(a.eyes.iter().map(|e| (e.c, e.r)));
                for (p, by) in a.patches.iter().flat_map(|p| p.p.iter().map(|p| (*p, 0.0))).chain(balls) {
                    let q = cam.project(p);
                    let (x, y, by) = ((q[0] * 0.5 + 0.5) * w, (0.5 - q[1] * 0.5) * h, by * cam.s / q[2].max(0.1) * h / 2.0);
                    r = [r[0].min(x - by), r[1].min(y - by), r[2].max(x + by), r[3].max(y + by)];
                }
                r
            }).collect()
        }).collect();
        self.players.iter().enumerate().map(|(a, p)| (p.name.clone(), seen.iter().map(|s| s[a]).fold(NONE, |r, q| [r[0].min(q[0]), r[1].min(q[1]), r[2].max(q[2]), r[3].max(q[3])]))).filter(|(_, r)| r[2] > r[0]).collect()
    }
    /// What a designer would send back, each with the name of the thing it is about. Always empty in a landscape.
    pub fn complaints(&self) -> Vec<(String, String)> { self.page.as_ref().map_or(vec![], |p| p.complaints(&self.bodies)) }
}
