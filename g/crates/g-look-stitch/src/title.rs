//! Lettering in satin. It is sewn from left to right, and it finds a place where there is nothing but cloth.
use crate::{sew::*, thread::*, yarn::Yarn};
use arveni::model::Act;
use g_core::*;
use g_render::text::{line, Line, Voice};

/// Ems for each letter height, and the largest em in half pictures
const SIZE: f64 = 1.16;
const LARGE: f64 = 0.25;
/// What is wider than this many ems gets broken into lines
const SHORT: f64 = 10.0;
/// Threads of a letter lie this far from level, in radians
pub const SLANT: f64 = 18.0 * TAU / 360.0;

/// How the words are set for a whole shot: where every letter's pen starts in ems, how many letter heights make an em, and the middle of it all in letter heights
pub struct Words { of: (usize, String), line: Line, pens: Vec<[f64; 2]>, em: f64, mid: [f64; 2] }

/// What one camera sees that words should not touch, in half pictures: middle and half size of things, and where the sky ends
struct Sight { cam: Cam, things: Vec<[f64; 4]>, floor: f64 }
fn sights(stage: &dyn Stage, state: &State, title: &Title) -> Vec<Sight> {
    let (cams, light) = (stage.cams(state.shot), stage.sky().light);
    let Some(shot) = stage.film().shots.get(state.shot) else { return vec![] };
    let from = shot.events.iter().filter(|e| matches!(&e.act, Act::Title { text, .. } if *text == title.text)).map(|e| e.t).fold(shot.dur, f64::min);
    let plain = stage.plain().is_some();
    (0..5).filter_map(|i| {
        let t = mix(from, shot.dur, i as f64 / 4.0);
        let cam = *cams.get((t / shot.dur * cams.len().saturating_sub(1) as f64).round() as usize)?;
        let round = |p: V3, w: f64, h: f64| { let q = cam.project(p); (q[2] > 0.3).then(|| [q[0] * cam.aspect, q[1], w * cam.s / q[2], h * cam.s / q[2]]) };
        let mut things: Vec<[f64; 4]> = stage.trees().iter().flat_map(|t| &t.lobes).filter_map(|l| round(l.c, 1.1 * l.r, 1.05 * l.r)).collect();
        things.extend(stage.trees().iter().filter_map(|t| round(add(t.base, [0.0, 0.4 * t.height, 0.0]), 2.5 * t.trunk_r, 0.42 * t.height)));
        things.extend(stage.at(shot.start + t.min(shot.dur - 1e-3)).actors.iter().filter_map(|a| round(mix3(a.root, a.top, 0.5), 0.7 * a.scale, 0.62 * len(sub(a.top, a.root)))));
        if !plain { things.extend(round(mad(cam.eye, light, 1000.0), 90.0, 90.0)); }
        // The sky ends where the ground begins, or the sea
        let level = norm([cam.f[0], 0.0, cam.f[2]]);
        let floor = if plain { -1.0 } else { (0..14).map(|i| { let p = mad(cam.eye, level, 2.0 * 1.35f64.powi(i)); cam.project([p[0], stage.height(p[0], p[2]).max(stage.level()), p[2]]) }).filter(|q| q[2] > 0.3).map(|q| q[1]).fold(cam.project(mad(cam.eye, level, 1000.0))[1], f64::max) };
        Some(Sight { cam, things, floor })
    }).collect()
}

/// The text in `n` lines as even as they get: the pen of each letter, and half the size of all of it, in ems
fn block(line: &Line, n: usize) -> Option<(Vec<[f64; 2]>, [f64; 2])> {
    let l = &line.letters;
    let gaps: Vec<usize> = (1..l.len().saturating_sub(1)).filter(|i| l[*i].glyph.ch.is_whitespace()).collect();
    let ink = |a: usize, b: usize| l[a..b].iter().filter(|p| !p.glyph.outline.is_empty()).fold([f64::MAX, f64::MIN], |q, p| [q[0].min(p.x + p.glyph.min[0]), q[1].max(p.x + p.glyph.max[0])]);
    let rows = |cuts: &[usize]| -> Vec<[f64; 2]> { let mut from = 0; cuts.iter().chain([&l.len()]).map(|to| { let r = ink(from, *to); from = *to; r }).collect() };
    let wide = |cuts: &[usize]| rows(cuts).iter().map(|r| r[1] - r[0]).fold(0.0, f64::max);
    let cuts: Vec<usize> = match n {
        1 => vec![],
        2 => gaps.iter().map(|a| vec![*a]).min_by(|a, b| wide(a).total_cmp(&wide(b)))?,
        _ => gaps.iter().enumerate().flat_map(|(i, a)| gaps[i + 1..].iter().map(|b| vec![*a, *b])).min_by(|a, b| wide(a).total_cmp(&wide(b)))?,
    };
    let (rows, full, step) = (rows(&cuts), wide(&cuts), 1.12);
    if rows.iter().any(|r| r[1] <= r[0]) { return None; }
    let pens = l.iter().enumerate().map(|(i, p)| { let k = cuts.iter().filter(|c| i >= **c).count(); [p.x - 0.5 * (rows[k][0] + rows[k][1]), step * ((n - 1) as f64 / 2.0 - k as f64) - 0.5 * line.cap] }).collect();
    Some((pens, [full / 2.0 + 0.05, (step * (n - 1) as f64 + line.cap) / 2.0 + 0.12]))
}

impl Words {
    pub fn new(stage: &dyn Stage, state: &State, title: &Title) -> Words {
        let line = line(&title.text, Voice::Heavy);
        let of = (state.shot, title.text.clone());
        let em = SIZE * line.fit(title, SIZE);
        let sights = sights(stage, state, title);
        let (aspect, home) = (title.cam.aspect, [title.middle[0] * title.cam.aspect, title.middle[1]]);
        let local = |x: f64, y: f64| [(x - home[0]) / title.height, (y - home[1]) / title.height];
        let mut best: Option<(f64, Vec<[f64; 2]>, f64, [f64; 2])> = None;
        for n in 1..=if line.width > SHORT { 3 } else { 1 } {
            let Some((pens, half)) = block(&line, n) else { continue };
            for step in 0..26 {
                let size = LARGE * 0.94f64.powi(step);
                let [w, h] = half.map(|x| x * size);
                for row in 0..22 { for col in 0..45 {
                    let (x, y) = (aspect * (-0.88 + 0.04 * col as f64), 0.93 - h - 0.05 * row as f64);
                    let mut cost = 1.5 * (LARGE / size).ln() + 0.05 * n as f64 + 0.06 * (x - home[0]).abs() + 0.14 * (y - home[1]).abs();
                    for s in &sights {
                        if best.as_ref().is_some_and(|b| cost >= b.0) { break; }
                        let [p, q] = [(x - w, y - h), (x + w, y + h)].map(|(x, y)| { let l = local(x, y); let p = s.cam.project(title.place(l[0], l[1])); [p[0] * s.cam.aspect, p[1]] });
                        cost += 40.0 * (0.06 - (p[0] + aspect).min(aspect - q[0]).min(1.0 - q[1]).min(p[1] + 1.0)).max(0.0) + 45.0 * (s.floor + 0.05 - p[1]).max(0.0);
                        for [cx, cy, rx, ry] in &s.things {
                            let near = ((cx - clamp(*cx, p[0], q[0])) / rx).hypot((cy - clamp(*cy, p[1], q[1])) / ry);
                            cost += if near < 1.0 { 0.6 + 2.0 * (1.0 - near) } else { 0.3 * (1.5 - near).max(0.0) };
                        }
                    }
                    if best.as_ref().is_none_or(|b| cost < b.0) { best = Some((cost, pens.clone(), size / title.height, local(x, y))); }
                } }
            }
        }
        match best {
            Some((_, pens, em, mid)) => Words { of, line, pens, em, mid },
            None => Words { of, pens: line.letters.iter().map(|l| [l.x, -0.5 * line.cap]).collect(), line, em, mid: [0.0; 2] },
        }
    }
    pub fn fits(&self, state: &State, title: &Title) -> bool { self.of.0 == state.shot && self.of.1 == title.text }

    pub fn sew(&self, hand: &Hand, title: &Title, yarn: &Yarn) -> Vec<Stitch> {
        let k = hand.k;
        let on = |x: f64, y: f64| hand.view.at(title.place(self.mid[0] + x * self.em, self.mid[1] + y * self.em));
        let size = far(on(0.0, 0.0), on(1.0, 0.0));
        // Small letters need a finer thread
        let wide = clamp(size / 34.0, 1.8 * k, 4.2 * k);
        let mut out = Vec::new();
        for (n, ((l, pen), now)) in self.line.letters.iter().zip(&self.pens).zip(&title.letters).enumerate() {
            if now.alpha <= 0.0 || l.glyph.outline.is_empty() { continue; }
            let shape: Vec<Vec<_>> = l.glyph.outline.iter().map(|o| o.iter().map(|p| on(pen[0] + p[0], pen[1] + p[1])).collect()).collect();
            if !shape.iter().flatten().flatten().all(|x: &f64| x.is_finite()) { continue; }
            let mid = on(pen[0] + 0.5 * l.glyph.advance, pen[1]);
            let mut one: Vec<(f64, Stitch)> = Vec::new();
            satin(&shape, [SLANT.cos(), -SLANT.sin()], mid, 0.78 * wide, |a, b, row| {
                let id = 5_000_000 + n as i64 * 4096 + row * 7;
                let more = (0.3 + 0.35 * (row & 1) as f64) * k / far(a, b).max(1.0);
                shorten(Stitch { arch: 0.5, ..Stitch::new(along(a, b, -more), along(a, b, 1.0 + more), wide, yarn.letter) }, LONG * k, id, |s, id| {
                    // Letters stand still: a title has to be read
                    let calm = Hand { k: 0.45 * k, view: hand.view, seen: hand.seen, key: hand.key, pose: hand.pose, behind: hand.behind };
                    if let Some(s) = hand.clip(s, |p, _| hand.seen.at(p).is_none_or(|s| s.who >> 28 < 5)) { one.push((s.at(0.5)[0], calm.alive(s, id))); }
                });
            });
            // The needle goes from left to right
            one.sort_by(|a, b| a.0.total_cmp(&b.0));
            let many = (one.len() as f64 * clamp01(now.alpha)).ceil() as usize;
            out.extend(one.into_iter().take(many).map(|s| s.1));
        }
        out
    }
}
