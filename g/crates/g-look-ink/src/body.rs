//! Whoever and whatever stands in the picture. Limbs are one stroke each, everything round has an outline that swells, dries out and opens toward the light.
use crate::{hand::*, paints::{ball, gray, Cast, Part, Table, Way as Method}};
use g_core::{eyes::{self, Role}, *};
use g_draw::*;

pub struct Bodies<'a> { pub state: &'a State, pub cast: &'a Cast, pub key: V3, pub behind: bool, pub pose: u32 }

/// How wide something is on the picture where it is not long: twice its area over half of its outline
fn thickness(o: &[P]) -> f64 {
    let (area, around) = (0..o.len()).fold((0.0, 1e-6), |(s, l), i| { let (a, b) = (o[i], o[(i + 1) % o.len()]); (s + a[0] * b[1] - b[0] * a[1], l + (b[0] - a[0]).hypot(b[1] - a[1])) });
    2.0 * area.abs() / around
}

/// The field of an eye, and the lighter lower half of it, in the list of [`eyes::MATS`]. Here the lower half looks like the upper.
const FIELD: usize = 1;
const LOW: usize = 2;

impl Bodies<'_> {
    fn all(&self) -> impl Iterator<Item = (usize, Who, &Vec<Patch>)> {
        let n = self.state.actors.len();
        self.state.actors.iter().enumerate().map(|(i, a)| (i, Who::Actor(i), &a.patches)).chain(self.state.props.iter().enumerate().map(move |(i, h)| (n + i, Who::Prop(i), &h.patches)))
    }
    /// What the washes have to know about every part: how dark, how large in pixels and in meters, and what kind of wash: 1, 2 in red, 3 and 4 below a stroke, and half of how much of it also lies in the light
    pub fn table(&self, hand: &Hand, table: &mut Table) {
        for (row, who, patches) in self.all() { for (n, p) in patches.iter().enumerate() {
            let part = self.cast.of(who, n);
            let end_on = self.end_on(hand, p, &part);
            if !matches!(part.way, Method::Round | Method::Wash) && end_on == 0.0 { continue; }
            let (c, r) = ball(p);
            let light = if self.behind || matches!(part.way, Method::Wash | Method::Stroke) { 1.0 } else { if part.tone > 0.5 { 0.86 } else { 0.0 } };
            let tone = if self.behind { part.tone.max(0.45) } else { part.tone };
let kind = 1.0 + part.red as u8 as f64 + 2.0 * (part.way == Method::Stroke) as u8 as f64;
            table.set(row, n, [if part.way == Method::Stroke { tone * end_on } else { tone }, 2.0 * r * hand.view.unit(hand.view.cam.depth(c)) / hand.k, part.size, kind + 0.5 * light]);
        } }
    }

    /// How much a limb points at us, 0 to 1. No stroke can paint one of those: it needs a wash and an outline, like anything round.
    fn end_on(&self, hand: &Hand, p: &Patch, part: &Part) -> f64 {
        let (Method::Stroke, Some((line, rad))) = (part.way, &p.spine) else { return 0.0 };
        let dots = hand.along(line, rad);
        let long: f64 = dots.windows(2).map(|w| (w[1].0.at[0] - w[0].0.at[0]).hypot(w[1].0.at[1] - w[0].0.at[1])).sum();
        smooth(2.4, 1.2, long / dots.iter().map(|d| d.0.wide).fold(1e-3, f64::max) - 1.0)
    }
    /// Limbs, bars and rings
    pub fn strokes(&self, hand: &mut Hand) {
        for (_, who, patches) in self.all() { for (n, p) in patches.iter().enumerate() {
            let (part, code) = (self.cast.of(who, n), who.code(n));
            match part.way {
                Method::Stroke => if let Some((line, rad)) = &p.spine { self.limb(hand, line, rad, &part, code) },
                Method::Band => {
                    let line: Vec<V3> = (0..p.nv).map(|j| p.p[j * p.nu + p.nu / 2]).collect();
                    let rad: Vec<f64> = (0..p.nv).map(|j| 0.5 * (1..p.nu).map(|i| len(sub(p.p[j * p.nu + i], p.p[j * p.nu + i - 1]))).sum::<f64>()).collect();
                    let dots: Vec<Dot> = hand.along(&line, &rad).into_iter().map(|(d, v)| Dot { z: d.z - 0.1, wide: (1.8 * d.wide).clamp(1.2 * hand.k, 7.0 * hand.k) * smooth(0.0, 0.06, v) * mix(1.0, 0.5, v), load: 0.85, ..d }).collect();
                    let z = dots.iter().map(|d| d.z).fold(f64::MAX, f64::min);
                    hand.line(z, dots, false, Way { ink: 0.85 * hand.thin(z), gap: 2.0, who: code, seed: seed(code), ..Way::default() });
                }
                _ => {}
            }
        } }
    }
    fn limb(&self, hand: &mut Hand, line: &[V3], rad: &[f64], part: &Part, code: u32) {
        let ring = line.len() > 3 && len(sub(line[0], line[line.len() - 1])) < 1e-6;
        let thick = rad.iter().copied().fold(0.0, f64::max);
        let mut dots = hand.along(line, rad);
        if dots.len() < 2 { return; }
        // The light side of the brush, over the whole stroke, so that it never changes sides in the middle
        let mut side = 0.0;
        for w in dots.windows(2) { let (d, r) = ([w[1].0.at[0] - w[0].0.at[0], w[1].0.at[1] - w[0].0.at[1]], &hand.view.cam); let right = add(mul(r.r, -d[1]), mul(r.u, -d[0])); side -= dot(right, self.key); }
        let long: f64 = dots.windows(2).map(|w| (w[1].0.at[0] - w[0].0.at[0]).hypot(w[1].0.at[1] - w[0].0.at[1])).sum();
        side = clamp(1.6 * side / long.max(1.0), -1.0, 1.0);
        let s = seed(code);
        if ring {
            // It doesn't quite close
            let open = 20.0 / 360.0;
            let from = (dots.len() as f64 * s) as usize % dots.len();
            dots.pop();
            let n = dots.len();
            dots.rotate_left(from % n);
            for (i, d) in dots.iter_mut().enumerate() { d.1 = i as f64 / n as f64; }
            dots.truncate(((1.0 - open) * n as f64) as usize);
        }
        if part.hard && !ring {
            // A round end reaches beyond the last point
            let n = dots.len();
            let cut = ((0.95 * dots[0].0.wide.max(0.6 * hand.k) / long.max(1e-6) * n as f64) as usize).min(n / 4);
            dots.drain(..cut);
            dots.truncate(n - 2 * cut);
        }
        let least = if part.hard { 2.2 } else { 1.6 } * hand.k;
        let dots: Vec<Dot> = dots.into_iter().map(|(d, v)| {
            // Hard things begin and end with a press of the brush, soft ones run out
            let press = if part.hard && !ring { mix(1.12, 0.9, smooth(0.0, 0.12, v.min(1.0 - v))) } else { 1.0 };
            let load = if ring { mix(1.0, 0.3, v.powi(4)) } else if part.hard { mix(1.0, 0.75, v) } else { mix(1.0, 0.33, v * v) };
            Dot { z: d.z - 1.3 * d.wide / hand.view.unit(d.z), wide: (1.9 * d.wide * press).max(least), load, place: [0.0, d.place[1] / part.thick], ..d }
        }).collect();
        let z = dots.iter().map(|d| d.z).sum::<f64>() / dots.len() as f64;
        let wide = 2.0 * thick * hand.view.unit(z) / hand.k;
        let tone = if part.tone < 0.2 { 0.3 } else { part.tone };
        hand.line(z, dots, false, Way { tool: Tool::Limb, ink: (1.15 * tone * hand.thin(z)).min(1.0), red: part.red, gap: (0.3 * wide).clamp(1.5, 6.0), who: code, seed: s, side });
    }

    /// Outlines, from the lines that the tracer finds
    pub fn outlines(&self, hand: &mut Hand, chains: &[Chain], map: &Map) {
        let k = hand.k;
        for c in chains {
            let (who, patch) = Who::read(c.who);
            let part = self.cast.of(who, patch);
            if !matches!(part.way, Method::Round | Method::Bare | Method::Stroke) || c.kind == Kind::Spine { continue; }
            let (p, height) = match who {
                Who::Actor(i) => (self.state.actors.get(i).and_then(|a| a.patches.get(patch)), self.state.actors.get(i).map(|a| len(sub(a.top, a.root)))),
                Who::Prop(i) => (self.state.props.get(i).and_then(|h| h.patches.get(patch)), self.state.props.get(i).map(|h| h.scale)),
                _ => (None, None),
            };
            let (Some(p), Some(height)) = (p, height) else { continue };
            let shown = if part.way == Method::Stroke { self.end_on(hand, p, &part) } else { 1.0 };
            if shown == 0.0 { continue; }
            let (mid, r) = ball(p);
            let unit = hand.view.unit(hand.view.cam.depth(mid)) / k;
            // Large things take a larger brush, small parts of them a smaller one, or they clot
            let base = clamp(0.018 * height * unit, 3.0, 11.0).min(0.11 * 2.0 * r * unit).max(1.2) * if c.kind == Kind::Contour { shown } else { 0.5 * shown };
            let s = seed(c.who);
            let living = matches!(who, Who::Actor(_)) && !part.hard;
            for run in c.runs() {
                // Toward the light it stays open, but only against bare paper. Without a line in front of somebody else, both would fall apart.
                let shut: Vec<f64> = run.spots.iter().map(|q| {
                    let out = [dot(q.n, hand.view.cam.r), -dot(q.n, hand.view.cam.u)];
                    [5.0, 9.0, 14.0].iter().filter(|d| map.at([q.at[0] + out[0] * *d * k, q.at[1] + out[1] * *d * k]).is_some_and(|(w, _)| matches!(Who::read(w).0, Who::Actor(_) | Who::Prop(_)))).count() as f64 / 3.0
                }).collect();
                let dots: Vec<Dot> = run.spots.iter().enumerate().map(|(i, q)| {
                    let light = dot(q.n, self.key);
                    let near = &shut[i.saturating_sub(3)..(i + 4).min(shut.len())];
                    let open = if self.behind || part.hard { 0.0 } else { smooth(0.7, 0.92, light + 0.22 * noise(q.place[0] * 2.4 / r + s * 17.0, q.place[1] * 2.4 / r, 5.0)) * (1.0 - near.iter().sum::<f64>() / near.len() as f64) };
                    let press = 1.0 + 0.45 * noise(q.place[0] * 1.6 / r + s * 40.0, q.place[1] * 1.6 / r, 3.0) - 0.15 * q.n[1];
                    let wide = base * mix(1.0, 0.35, smooth(-0.35, 0.5, light)) * press * (1.0 - open) * q.there(14.0, 40.0);
                    let mut d = q.dot(wide * k, mix(0.95, 0.45, smooth(0.0, 0.6, light)));
                    if living {
                        // Nobody who breathes stands quite still
                        let n = [dot(q.n, hand.view.cam.r), -dot(q.n, hand.view.cam.u)];
                        let by = 0.6 * k * noise(q.place[0] * 3.0 / r, q.place[1] * 3.0 / r + s * 9.0, (self.pose / 4) as f64 * 7.31);
                        d.at = [d.at[0] + n[0] * by, d.at[1] + n[1] * by];
                    }
                    Dot { z: d.z - 0.45 * r, ..d }
                }).collect();
                let z = run.spots.iter().map(|q| q.z).sum::<f64>() / run.spots.len().max(1) as f64;
                hand.line(z - 0.5 * r, dots, run.closed, Way { ink: if part.way == Method::Bare { 0.6 } else { 0.92 } * hand.thin(z), red: part.red, gap: (0.05 * r * unit).clamp(1.5, 6.0), who: c.who, seed: s, ..Way::default() });
            }
        }
    }

    /// Eyes and mouths, from the outlines that everybody shares
    pub fn faces(&self, hand: &mut Hand) {
        for (i, a) in self.state.actors.iter().enumerate() {
            for e in &a.eyes { self.face(hand, i, a, e.patches.start, eyes::marks(e), e.c, e.r, e.out); }
            for m in &a.mouths { self.face(hand, i, a, m.patches.start, eyes::mouth_marks(m), m.c, m.r, m.out); }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn face(&self, hand: &mut Hand, i: usize, a: &Actor, first: usize, marks: Vec<eyes::Mark>, c: V3, r: f64, out: V3) {
        let (view, k) = (hand.view, hand.k);
        let z = view.cam.depth(c);
        if z < NEAR || dot(out, sub(view.cam.eye, c)) < -0.35 * len(sub(view.cam.eye, c)) { return; }
        let unit = view.unit(z) / k;
        let who = Who::Actor(i).code(a.patches.len().min(first)); // no patch of the facts has this number, because faces are not in them
        let front = z - 1.5 * r;
        let way = Way { who, gap: 1.5, seed: hash(first as i64, i as i64), ..Way::default() };
        // Paper first, so that a face reads on any tone
        for m in &marks {
            let o = view.outline(&m.line);
            if o.len() < 3 { continue; }
            let rim: Vec<Dot> = o.iter().map(|p| Dot { z: front, ..Dot::new(*p, (0.22 * r * unit).clamp(1.5, 7.0).min(0.6 * thickness(&o) / k).max(1.5) * k) }).collect();
            hand.area(front, vec![o], front, Way { tool: Tool::Blank, ..way });
            hand.line(front, rim, true, Way { tool: Tool::Blank, ..way });
        }
        let line = (0.09 * r * unit).clamp(1.2, 4.5) * k;
        // Where the field is dark, what lies in it is left out
        let dark = marks.iter().any(|m| m.role == Role::Field && m.slot == FIELD && gray(m.color) < 0.55);
        for m in marks.iter().filter(|m| m.slot != LOW || m.role != Role::Field) {
            let o = view.outline(&m.line);
            if o.len() < 3 { continue; }
            let near = front - 0.001 - m.lift * 0.01;
            // What is seen from the side is thin, and a thick line would fill it up
            let line = line.min(0.3 * thickness(&o)).max(1.0 * k);
            let round = |wide: f64| -> Vec<Dot> { o.iter().enumerate().map(|(i, p)| Dot { z: front, load: 0.95, place: [i as f64 * 0.01, 0.0], ..Dot::new(*p, wide * (1.0 + 0.62 * (i as f64 / o.len() as f64 * TAU + 0.6).sin())) }).collect() };
            match m.role {
                Role::Field | Role::Lid => {
                    let (tool, ink) = match m.role { Role::Lid => (Tool::Skin, 0.08), _ if dark => (Tool::Flat, 0.5), _ => (Tool::Blank, 0.0) };
                    hand.area(near, vec![o.clone()], front, Way { tool, ink, ..way });
                    let d = round(line);
                    hand.line(near, d, true, way);
                }
                Role::Dark if dark => hand.area(near, vec![o], front, Way { tool: Tool::Blank, ..way }),
                Role::Dark | Role::Line => hand.area(near, vec![o], front, Way { tool: Tool::Flat, ink: 0.97, ..way }),
                Role::Light | Role::Glint => hand.area(near, vec![o], front, Way { tool: Tool::Blank, ..way }),
            }
        }
    }
}
