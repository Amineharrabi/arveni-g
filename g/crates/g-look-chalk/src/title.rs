//! Titles: letters as outlines, then filled with quick strokes, and a wavy line below. They are written on the board, not into the world, so they stay where they are when the camera moves.
use crate::hand::*;
use arveni::model::Act;
use g_core::*;
use g_draw::*;
use g_render::text::{self, Line, Voice};

/// How the words stand on the board for a whole shot: the middle of every letter in pixels, pixels per em, and the line below from end to end
pub struct Words { key: (usize, String), line: Line, at: Vec<P>, em: f64, below: [P; 2] }

/// What the words must not touch at one moment: middle and half size of bodies, crowns and the light, and how high the land reaches in 48 columns
struct Sight { things: Vec<[f64; 4]>, land: Vec<f64> }
const COLUMNS: usize = 48;

fn sights(stage: &dyn Stage, state: &State, title: &Title, w: f64, h: f64) -> Vec<Sight> {
    let cams = stage.cams(state.shot);
    let Some(shot) = stage.film().shots.get(state.shot) else { return Vec::new() };
    let from = shot.events.iter().filter(|e| matches!(&e.act, Act::Title { text, .. } if *text == title.text)).map(|e| e.t).fold(shot.dur, f64::min);
    (0..5).filter_map(|i| {
        let t = mix(from, shot.dur, i as f64 / 4.0);
        let v = View::new(*cams.get((t / shot.dur * cams.len().saturating_sub(1) as f64).round() as usize)?, w, h);
        let mut things = Vec::new();
        let mut round = |p: V3, rx: f64, ry: f64| { let q = v.px(p); if q[2] > 0.3 && q[0].is_finite() { things.push([q[0], q[1], rx * v.unit(q[2]), ry * v.unit(q[2])]); } };
        for t in stage.trees() { for l in &t.lobes { round(l.c, 1.15 * l.r, 1.15 * l.r); } round(add(t.base, [0.0, 0.5 * t.height, 0.0]), 0.06 * t.height, 0.5 * t.height); }
        round(mad(v.cam.eye, stage.sky().light, 1000.0), 130.0, 130.0);
        let then = stage.at(shot.start + t.min(shot.dur - 1e-3));
        for patches in then.actors.iter().map(|a| &a.patches).chain(then.props.iter().map(|p| &p.patches)) {
            let b = patches.iter().flat_map(|p| p.p.iter().step_by(5)).map(|p| v.px(*p)).filter(|q| q[2] > 0.3 && q[0].is_finite()).fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, q| [b[0].min(q[0]), b[1].max(q[0]), b[2].min(q[1]), b[3].max(q[1])]);
            if b[0] < b[1] { things.push([(b[0] + b[1]) / 2.0, (b[2] + b[3]) / 2.0, (b[1] - b[0]) / 2.0, (b[3] - b[2]) / 2.0]); }
        }
        let mut land = vec![h; COLUMNS];
        if stage.plain().is_none() { for q in stage.hill().p.iter().step_by(3).map(|p| v.px(*p)).filter(|q| q[2] > 0.5 && q[0] >= 0.0 && q[0] < w) { let c = (q[0] / w * COLUMNS as f64) as usize; land[c] = land[c].min(q[1]); } }
        Some(Sight { things, land })
    }).collect()
}

impl Words {
    pub fn fits(&self, state: &State, title: &Title) -> bool { self.key.0 == state.shot && self.key.1 == title.text }
    /// As large as they can be in a place that stays empty for the whole shot
    pub fn new(stage: &dyn Stage, state: &State, title: &Title, w: f64, h: f64) -> Words {
        let line = text::line(&title.text, Voice::Heavy);
        let sights = sights(stage, state, title, w, h);
        let want = [(title.middle[0] + 1.0) * w / 2.0, (1.0 - title.middle[1]) * h / 2.0];
        let blocks: Vec<(Vec<P>, P)> = (1..=3).filter_map(|n| rows(&line, n)).collect();
        // How much of a place is taken, in ems
        let taken = |c: P, half: P, em: f64| sights.iter().map(|s| {
            let things: f64 = s.things.iter().map(|t| { let over = |k: usize| (half[k] + t[k + 2] + 0.12 * em - (c[k] - t[k]).abs()).max(0.0).min(2.0 * half[k]); over(0) * over(1) }).sum();
            let col = |x: f64| ((x / w * COLUMNS as f64).max(0.0) as usize).min(COLUMNS - 1);
            let high = s.land[col(c[0] - half[0])..=col(c[0] + half[0])].iter().copied().fold(h, f64::min);
            things + (c[1] + half[1] + 0.25 * em - high).max(0.0) * half[0]
        }).fold(0.0, f64::max) / (em * em);
        let mut best: Option<(f64, usize, P, f64)> = None;
        let mut em = 0.17 * h;
        while em > 0.055 * h {
            for (n, (_, half)) in blocks.iter().enumerate() {
                let half = [half[0] * em, (half[1] + 0.16) * em];
                let (mx, my) = (0.045 * w + half[0], 0.06 * h + half[1]);
                if mx > w / 2.0 || my > h / 2.0 { continue; }
                for i in 0..=24 { for j in 0..=16 {
                    let c = [mix(mx, w - mx, i as f64 / 24.0), mix(my, h - my, j as f64 / 16.0)];
                    let cost = 30.0 * taken(c, half, em) + far(c, want) / h + 0.15 * (c[0] - w / 2.0).abs() / h + 0.12 * n as f64 + 2.4 * (0.17 - em / h) / 0.17;
                    if best.is_none_or(|b| cost < b.0) { best = Some((cost, n, c, em)); }
                } }
            }
            em *= 0.88;
        }
        let (_, n, c, em) = best.unwrap_or((0.0, 0, want, 0.06 * h));
        let (seats, half) = blocks.get(n).cloned().unwrap_or_default();
        // Nobody writes on a perfect line
        let wander = |x: f64, i: usize| 0.035 * (x * 0.9 + 1.0).sin() + 0.03 * (hash(i as i64, 211) - 0.5);
        let at = seats.iter().enumerate().map(|(i, s)| [c[0] + s[0] * em, c[1] + (s[1] + wander(s[0], i)) * em]).collect();
        let y = c[1] + (half[1] + 0.2) * em;
        Words { key: (state.shot, title.text.clone()), line, at, em, below: [[c[0] - half[0] * em, y], [c[0] + half[0] * em, y]] }
    }

    pub fn draw(&self, h: &mut Hand, title: &Title, sticks: &Sticks, fill: V3, turn: i64) {
        let (k, em, cap) = (h.view.k, self.em, self.line.cap);
        let way = |i: i64| Way { ink: sticks.white, seed: 2 * (900 + 7 * i) + turn, boil: 0.7, least: 0.0, ..Way::default() };
        let mut there = 0.0;
        for (i, (l, placed)) in title.letters.iter().zip(&self.line.letters).enumerate() {
            there += l.alpha / title.letters.len().max(1) as f64;
            let (Some(at), n) = (self.at.get(i), i as i64) else { continue };
            if l.alpha < 0.02 || placed.glyph.outline.is_empty() { continue; }
            // They come stroke by stroke. When they go, a finger rubs them off where they stand.
            let going = l.alpha < 1.0 && l.rot > 0.03;
            let (drawn, press) = if going { (1.0, l.alpha) } else { (l.alpha, 1.0) };
            let (sn, cs) = (0.09 * (hash(n, 212) - 0.5)).sin_cos();
            let loops: Vec<Vec<P>> = placed.glyph.outline.iter().map(|o| o.iter().map(|q| { let (x, y) = ((q[0] - placed.glyph.advance / 2.0) * em, (cap / 2.0 - q[1]) * em); [at[0] + x * cs - y * sn, at[1] + x * sn + y * cs] }).collect()).collect();
            if press == 1.0 { for o in &loops { h.wipe(grown(o, 7.0 * k)); } }
            let gap = 0.088 * em;
            let strokes = across(&loops, gap, n);
            let many = strokes.len() as f64 * clamp01((drawn - 0.45) / 0.55);
            for (j, s) in strokes.iter().enumerate().take(many.ceil() as usize) { h.flick(s, 0.62 * gap, [0.74 * press, 0.5 * press], &Way { ink: fill, alpha: 0.72, seed: 31 * n + j as i64, ..way(n) }); }
            for (j, o) in loops.iter().enumerate() {
                let all: Vec<Point> = o.iter().map(|p| Point::new(*p, 1.0, clamp(0.05 * em, 3.2 * k, 7.0 * k), 0.88 * press)).collect();
                let share = clamp01(drawn / 0.7);
                let mut p = h.even(&all, true);
                if share < 1.0 { p.truncate((p.len() as f64 * share) as usize); }
                h.line(p, share >= 1.0, &way(40 * n + j as i64));
            }
        }
        let (a, b) = (self.below[0], self.below[1]);
        let (waves, share) = (((b[0] - a[0]) / (0.62 * em)).round().max(2.0), clamp01(1.6 * there - 0.6));
        let points: Vec<Point> = (0..=80).map(|j| { let t = share * j as f64 / 80.0; Point::new([mix(a[0], b[0], t), a[1] + 0.07 * em * (t * waves * TAU).sin() - 0.05 * em * t], 1.0, clamp(0.05 * em, 3.2 * k, 7.0 * k), 0.8) }).collect();
        if share > 0.02 { h.draw(&points, false, &Way { ink: fill, ..way(-9) }); }
    }
}

/// Breaks a line into `n` rows as even as they get: the middle of each letter, and half the size of all of it, in ems. None if it has too few words for that.
fn rows(line: &Line, n: usize) -> Option<(Vec<P>, P)> {
    let l = &line.letters;
    let gaps: Vec<usize> = (0..l.len()).filter(|i| l[*i].glyph.ch.is_whitespace()).collect();
    if l.is_empty() || gaps.len() + 1 < n { return None; }
    let end = |i: usize| l[i].x + l[i].glyph.advance;
    let ends = |cuts: &[usize]| -> Vec<[usize; 2]> { let mut from = 0; cuts.iter().copied().chain([l.len()]).map(|to| { let r = [from, to]; from = to + 1; r }).collect() };
    let long = |r: &[usize; 2]| if r[0] < r[1] { end(r[1] - 1) - l[r[0]].x } else { 0.0 };
    let cuts: Vec<Vec<usize>> = match n { 1 => vec![vec![]], 2 => gaps.iter().map(|g| vec![*g]).collect(), _ => gaps.iter().enumerate().flat_map(|(i, a)| gaps[i + 1..].iter().map(|b| vec![*a, *b])).collect() };
    let widest = |c: &Vec<usize>| ends(c).iter().map(long).fold(0.0, f64::max);
    let best = cuts.into_iter().min_by(|a, b| widest(a).total_cmp(&widest(b)))?;
    let (rows, every) = (ends(&best), 1.12);
    let mut at = vec![[0.0; 2]; l.len()];
    for (j, r) in rows.iter().enumerate() {
        let mid = if r[0] < r[1] { (l[r[0]].x + end(r[1] - 1)) / 2.0 } else { 0.0 };
        for i in r[0]..r[1] { at[i] = [l[i].mid() - mid, (j as f64 - (n - 1) as f64 / 2.0) * every]; }
    }
    Some((at, [widest(&best) / 2.0, line.cap / 2.0 + (n - 1) as f64 / 2.0 * every]))
}

/// Strokes of 45 degrees inside of a letter
fn across(loops: &[Vec<P>], gap: f64, seed: i64) -> Vec<Vec<P>> {
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let turned: Vec<Vec<P>> = loops.iter().map(|o| o.iter().map(|p| [D * (p[0] + p[1]), D * (p[1] - p[0])]).collect()).collect();
    let (lo, hi) = turned.iter().flatten().fold((f64::MAX, f64::MIN), |b, p| (b.0.min(p[0]), b.1.max(p[0])));
    let n = ((hi - lo) / gap).clamp(0.0, 200.0) as i64;
    let mut out = Vec::new();
    for j in 0..n {
        let u = lo + (j as f64 + 0.5 + 0.3 * (hash(j, seed + 220) - 0.5)) * gap;
        let mut cuts: Vec<(f64, i32)> = Vec::new();
        for o in &turned { for i in 0..o.len() { let (a, b) = (o[i], o[(i + 1) % o.len()]); if (a[0] > u) != (b[0] > u) { cuts.push((mix(a[1], b[1], (u - a[0]) / (b[0] - a[0])), if b[0] > a[0] { 1 } else { -1 })); } } }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut wind = 0;
        for i in 0..cuts.len().saturating_sub(1) {
            wind += cuts[i].1;
            let (a, b) = (cuts[i].0 + 0.3 * gap, cuts[i + 1].0 - 0.3 * gap * (1.0 + hash(j, seed + 221)));
            if wind != 0 && b - a > 0.4 * gap { out.push([a, (a + b) / 2.0, b].map(|w| [D * (u - w), D * (u + w)]).to_vec()); }
        }
    }
    out
}
