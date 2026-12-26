//! Titles cut from heavy card, each letter on a backing sheet so it reads on any sky.
use crate::place::Scene;
use crate::stack::*;
use arveni::model::Act;
use g_core::*;
use g_render::text::{self, Line, Voice, P2};

pub struct Words { text: String, home: (usize, [f64; 2]), line: Line, tris: Vec<Vec<[P2; 3]>>, pub set: Set }
/// How the words are set for a whole shot: the middle of every letter in ems, how many letter heights make an em, and the middle of it all
/// in letter heights from the place the world had in mind
pub struct Set { pub at: Vec<P2>, pub em: f64, pub mid: P2, pub depth: f64 }
/// Ems for each letter height
const SIZE: f64 = 1.16;
/// The largest em, in half pictures
const LARGE: f64 = 0.2 * SIZE;
/// Up to three short words are fine where the world put them. What is wider than this many ems gets broken into lines.
const SHORT: f64 = 10.0;
/// How far out in the sky a title hangs
pub const FAR: f64 = 42.0;

impl Words {
    pub fn new(stage: &dyn Stage, state: &State, title: &Title) -> Words {
        let line = text::line(&title.text, Voice::Heavy);
        let tris = line.letters.iter().map(|l| l.glyph.triangles()).collect();
        let em = SIZE * line.fit(title, SIZE);
        let one = Set { at: line.letters.iter().map(|l| [l.mid(), 0.0]).collect(), em, mid: [0.0; 2], depth: title.depth };
        let set = if line.width > SHORT {
            let leaves = stage.trees().iter().flat_map(|t| &t.lobes).map(|l| title.cam.depth(l.c) - 1.2 * l.r).filter(|d| *d > 0.0).fold(FAR, f64::min);
            let (sights, leaves) = (sights(stage, state, title), (0.85 * leaves).max(1.2));
            // Larger letters if there is a clear place for them, otherwise smaller ones that touch nothing
            let (now, tiny) = (em * title.height, 0.36 * LARGE);
            let [large, small] = [1.15 * now, (0.6 * now).max(tiny.min(now))].map(|least| settle(title, &line, &sights, leaves, least));
            large.filter(|s| s.depth == FAR).or(small).unwrap_or(one)
        } else { one };
        Words { text: title.text.clone(), home: (state.shot, title.middle), line, tris, set }
    }
    pub fn fits(&self, state: &State, title: &Title) -> bool { self.text == title.text && self.home == (state.shot, title.middle) }
    /// How far away it hangs. It never hides behind leaves.
    pub fn depth(&self) -> f64 { self.set.depth }
}

/// What one camera sees that lettering must not touch. Everything is in half pictures, so x runs from -aspect to aspect.
pub struct Sight { pub cam: Cam, /** middle and half size of crowns, bodies and the light */ pub things: Vec<[f64; 4]>, /** where the sky ends */ pub floor: f64 }

/// The shot from the moment the title comes to the end
pub fn sights(stage: &dyn Stage, state: &State, title: &Title) -> Vec<Sight> {
    let (cams, light) = (stage.cams(state.shot), stage.sky().light);
    let Some(shot) = stage.film().shots.get(state.shot) else { return Vec::new() };
    let from = shot.events.iter().filter(|e| matches!(&e.act, Act::Title { text, .. } if *text == title.text)).map(|e| e.t).fold(shot.dur, f64::min);
    (0..5).filter_map(|i| {
        let t = mix(from, shot.dur, i as f64 / 4.0);
        let cam = *cams.get((t / shot.dur * cams.len().saturating_sub(1) as f64).round() as usize)?;
        let round = |p: V3, w: f64, h: f64| { let q = cam.project(p); (q[2] > 0.3).then(|| [q[0] * cam.aspect, q[1], w * cam.s / q[2], h * cam.s / q[2]]) };
        let mut things: Vec<[f64; 4]> = stage.trees().iter().flat_map(|t| &t.lobes).filter_map(|l| round(l.c, 1.15 * l.r, 1.05 * l.r)).collect();
        things.extend(stage.trees().iter().filter_map(|t| round(add(t.base, [0.0, 0.5 * t.height, 0.0]), 0.12 * t.height, 0.52 * t.height)));
        things.extend(stage.at(shot.start + t.min(shot.dur - 1e-3)).actors.iter().filter_map(|a| round(mix3(a.root, a.top, 0.5), 0.7 * a.scale, 0.7 * len(sub(a.top, a.root)))));
        things.extend(round(mad(cam.eye, light, 1000.0), 118.0, 118.0));
        let level = norm([cam.f[0], 0.0, cam.f[2]]);
        Some(Sight { cam, things, floor: cam.project(mad(cam.eye, level, 1000.0))[1] })
    }).collect()
}

/// One way to break the text into lines: the middle of each letter, and half the size of all of it. In ems.
struct Block { at: Vec<P2>, half: P2 }

/// Breaks the text into `n` lines as even as they get. None if it has too few words for that.
fn block(line: &Line, n: usize, centered: bool) -> Option<Block> {
    let l = &line.letters;
    let gaps: Vec<usize> = (1..l.len().saturating_sub(1)).filter(|i| l[*i].glyph.ch.is_whitespace()).collect();
    // From the left to the right end of the ink of some letters
    let ink = |a: usize, b: usize| l[a..b].iter().filter(|p| !p.glyph.outline.is_empty()).fold([f64::MAX, f64::MIN], |q, p| [q[0].min(p.x + p.glyph.min[0]), q[1].max(p.x + p.glyph.max[0])]);
    let rows = |cuts: &[usize]| -> Vec<[f64; 2]> { let mut from = 0; cuts.iter().chain([&l.len()]).map(|to| { let r = ink(from, *to); from = *to; r }).collect() };
    let wide = |cuts: &[usize]| rows(cuts).iter().map(|r| r[1] - r[0]).fold(0.0, f64::max);
    let cuts: Vec<usize> = match n {
        1 => Vec::new(),
        2 => gaps.iter().map(|a| vec![*a]).min_by(|a, b| wide(a).total_cmp(&wide(b)))?,
        _ => gaps.iter().enumerate().flat_map(|(i, a)| gaps[i + 1..].iter().map(|b| vec![*a, *b])).min_by(|a, b| wide(a).total_cmp(&wide(b)))?,
    };
    let (rows, full) = (rows(&cuts), wide(&cuts));
    if rows.iter().any(|r| r[1] <= r[0]) { return None; }
    // The rims of two lines must not touch
    let step = 1.06;
    let at = l.iter().enumerate().map(|(i, p)| {
        let k = cuts.iter().filter(|c| i >= **c).count();
        let slack = if centered { (full - (rows[k][1] - rows[k][0])) / 2.0 } else { 0.0 };
        [p.mid() - rows[k][0] + slack - full / 2.0, step * ((n - 1) as f64 / 2.0 - k as f64)]
    }).collect();
    Some(Block { at, half: [full / 2.0 + 0.06, (step * (n - 1) as f64 + line.cap) / 2.0 + 0.2] })
}

/// The largest block in the clearest place: inside the picture, away from crowns, faces and the light, as long as the shot lasts.
/// If something must be covered after all, the words come in front of the `leaves`, which are that far away.
/// None if the letters would get smaller than `least`, an em in half pictures.
fn settle(t: &Title, line: &Line, sights: &[Sight], leaves: f64, least: f64) -> Option<Set> {
    let (aspect, home) = (t.cam.aspect, [t.middle[0] * t.cam.aspect, t.middle[1]]);
    let local = |x: f64, y: f64| [(x - home[0]) / t.height, (y - home[1]) / t.height];
    // Room around the words, in half pictures
    const AIR: f64 = 0.05;
    let mut best: Option<(f64, Set, bool)> = None;
    for n in 1..=3 {
        let Some(b) = block(line, n, aspect < 1.0) else { continue };
        for step in 0..40 {
            let em = LARGE * 0.955f64.powi(step);
            if em < least { break; }
            let [w, h] = b.half.map(|x| x * em);
            for row in 0..22 { for col in 0..45 {
                let (x, y) = (aspect * (-0.88 + 0.04 * col as f64), 0.93 - h - 0.04 * row as f64);
                let mut cost = 1.3 * (LARGE / em).ln() + 0.05 * n as f64 + 0.05 * (x - home[0]).abs() + 0.12 * (y - 0.6).abs();
                let (mut covered, mut out) = (false, false);
                for s in sights {
                    if best.as_ref().is_some_and(|b| cost >= b.0) { break; }
                    let [p, q] = [(x - w, y - h), (x + w, y + h)].map(|(x, y)| { let l = local(x, y); let p = s.cam.project(t.place(l[0], l[1])); [p[0] * s.cam.aspect, p[1]] });
                    let edge = (p[0] + aspect).min(aspect - q[0]).min(1.0 - q[1]);
                    // Never cut off by the edge of the picture, never in the sea
                    out |= edge < 0.03 || p[1] < s.floor;
                    if out { break; }
                    cost += 4.0 * (0.07 - edge).max(0.0) + 5.0 * (s.floor + 0.08 - p[1]).max(0.0);
                    for [cx, cy, rx, ry] in &s.things {
                        let near = ((cx - clamp(*cx, p[0], q[0])) / rx).hypot((cy - clamp(*cy, p[1], q[1])) / ry);
                        covered |= near < 1.0;
                        cost += if near < 1.0 { 1.0 + 2.0 * (1.0 - near) } else { 0.5 * (1.0 - (near - 1.0) * rx.min(*ry) / AIR).max(0.0).powi(2) };
                    }
                }
                if !out && best.as_ref().is_none_or(|b| cost < b.0) { best = Some((cost, Set { at: b.at.clone(), em: em / t.height, mid: local(x, y), depth: t.depth }, covered)); }
            } }
        }
    }
    best.map(|(_, set, covered)| Set { depth: if covered { leaves.min(0.9 * FAR) } else { FAR }, ..set })
}

impl Scene<'_> {
    pub fn title(&self, st: &mut Stack, title: &Title, words: &Words) {
        let c = self.paints;
        let Set { at: seats, em, mid, .. } = &words.set;
        let em = *em;
        // The same place on the picture, however far away it hangs
        let title = &Title { depth: words.depth(), ..title.clone() };
        // Pixels to an em, to keep the rim of the backing readable at any size
        let unit = title.height * em * self.view.h / 2.0;
        let rim = (0.055 * unit).max(3.4 * st.k) / unit;
        for pass in 0..2 { for (i, (l, placed)) in title.letters.iter().zip(&words.line.letters).enumerate() {
            let (tris, n) = (&words.tris[i], i as i64);
            if l.alpha < 0.02 || tris.is_empty() { continue; }
            // Letters drop onto the table one by one, and are blown off it together
            let leaving = (l.dx < -0.02 && l.alpha < 1.0) || l.dx < -0.3;
            let up = if leaving { 0.0 } else { 1.0 - l.alpha };
            let size = if leaving { l.alpha.sqrt() } else { 1.0 + up * 0.55 };
            let flip = if leaving { (l.dx * 2.2).cos() * 0.8 + 0.2 } else { 1.0 };
            let (sn, cs) = (l.rot + (hash(n, 9) - 0.5) * 0.1).sin_cos();
            let seat = seats.get(i).copied().unwrap_or_default();
            let (x, y) = (mid[0] + seat[0] * em + l.dx * if leaving { 1.0 } else { 0.25 }, mid[1] + seat[1] * em + l.dy + (hash(n, 4) - 0.5) * 0.08 + up * 1.5);
            let half = [placed.glyph.advance / 2.0, words.line.cap / 2.0];
            let at = |p: P2| { let (u, w) = ((p[0] - half[0]) * em * flip * size, (p[1] - half[1]) * em * size); self.view.at(title.place(x + u * cs + w * sn, y - u * sn + w * cs)) };
            let pin = at([half[0], half[1]]);
            let cut = Cut { seed: 500 + n, gap: 7.0 + up * 40.0 + if leaving { 16.0 } else { 0.0 }, dark: 0.46 - up * 0.2, warp: 1.5, boil: 0.4, jitter: 0.7, turn: 0.004, pin: Some(pin), ..Cut::default() };
            if pass == 0 {
                st.sheet(c.backing, Cut { gap: cut.gap + 5.0, warp: 2.4, ..cut }, |s| {
                    for t in tris { s.tri(at(t[0]), at(t[1]), at(t[2])); }
                    for loop_ in placed.glyph.outline.iter() {
                        let mut p: Vec<P> = loop_.iter().map(|q| at(*q)).collect();
                        if let Some(first) = p.first().copied() { p.push(first); }
                        let w = vec![rim * unit * size; p.len()];
                        s.ribbon(&p, &w, true);
                    }
                });
            } else {
                let through = if c.lightbox { 0.5 } else { 0.0 };
                st.sheet(if i % 2 == 1 { c.letter } else { c.letter2 }, Cut { through, ..cut }, |s| for t in tris { s.tri(at(t[0]), at(t[1]), at(t[2])); });
            }
        } }
    }
}
