//! Where a title stands, for looks that letter in open sky. The world gives it a clear piece of sky, but it can only guess
//! how wide the letters are, and it thinks of one line. Here the letters are known: the words may step aside for whatever
//! would hide them, and break into lines where that makes them clearly larger.
use crate::{shade::aim, text::Line, text::P2};
use arveni::model::{Act, Time};
use g_core::*;
use std::collections::HashMap;

/// Ems of a short title, in letter heights
const SIZE: f64 = 1.25;
/// The em of the largest short title, in half pictures. Broken titles get no larger.
const LARGE: f64 = 0.25;
/// From this em on, one line has all the presence a title needs
const ENOUGH: f64 = 0.18;

/// A title that has found its place for as long as it stands. Lengths are letter heights, from the place the world had in mind.
pub struct Spot { /** the middle of every letter */ pub at: Vec<P2>, /** how large an em is */ pub size: f64, pub lines: usize, title: Title, near: f64 }
impl Spot {
    /// Larger letters also take larger steps when they arrive and when they blow away
    pub fn stride(&self) -> f64 { (self.size / SIZE).max(1.0) }
    /// Where a point is in the world. A title that keeps its place beside the sun has to hang as far away,
    /// but the letters themselves stay close, along the line of sight: air would bleach them.
    pub fn place(&self, cam: &Cam, x: f64, y: f64) -> V3 { mad(cam.eye, sub(self.title.place(x, y), cam.eye), self.near / self.title.depth) }
    /// Meters to an em there
    pub fn em(&self) -> f64 { self.title.height * self.near / self.title.cam.s * self.size }
}

/// The places of all titles of a film, each found once
#[derive(Default)]
pub struct Spots(HashMap<(usize, usize), Spot>);
impl Spots {
    pub fn of(&mut self, line: &Line, t: &Title, stage: &dyn Stage, state: &State) -> &Spot {
        // Which title of the shot stands now, counted as the world does it
        let nth = stage.film().shots.get(state.shot).and_then(|s| s.events.iter().rposition(|e| matches!(e.act, Act::Title { .. }) && state.tau >= e.t - 0.1)).unwrap_or(0);
        self.0.entry((state.shot, nth)).or_insert_with(|| settle(line, t, stage, state.shot, nth))
    }
}

/// What lettering has to mind. The numbers are the price for touching it at all, and for being covered by it from edge to edge.
#[derive(Clone, Copy)]
enum Kind { /** leaves, wood, bodies and the hill */ Solid, /** sun or moon */ Light, Land, Cloud, Star }
const PRICES: [[f64; 2]; 5] = [[1.0, 12.0], [0.0, 6.0], [0.2, 2.0], [0.15, 1.5], [0.02, 0.3]];

/// The plane the words hang in, as a map of everything that passes in front of it or behind it while they stand.
/// Lengths are half pictures of the opening camera, from the place the world had in mind.
struct Sky { cams: Vec<Cam>, wide: isize, high: isize, /** by kind: how many marked cells lie to the left and below */ sums: Vec<Vec<u32>>, floor: f64, /** how far out words may stand */ edge: f64 }
const CELL: f64 = 0.02;

impl Sky {
    /// `tight`: the words will take little room around them, so mind leaves that blow about, and keep farther from the edge of the picture
    fn seen(t: &Title, stage: &dyn Stage, shot: usize, nth: usize, tight: bool) -> Sky {
        let (wide, high) = ((2.2 * t.cam.aspect / CELL) as isize, (2.2 / CELL) as isize);
        let (w, h) = (2 * wide as usize, 2 * high as usize);
        let mut maps = vec![vec![false; w * h]; PRICES.len()];
        let (unit, heart) = (t.depth / t.cam.s, t.place(0.0, 0.0));
        let mut mark = |cam: &Cam, p: V3, kind: Kind| {
            let d = sub(p, cam.eye);
            let k = dot(sub(heart, cam.eye), t.cam.f) / dot(d, t.cam.f);
            if k.is_nan() || k <= 0.0 { return; }
            let q = sub(mad(cam.eye, d, k), heart);
            let (i, j) = ((dot(q, t.cam.r) / unit / CELL).floor() as isize + wide, (dot(q, t.cam.u) / unit / CELL).floor() as isize + high);
            if (0..w as isize).contains(&i) && (0..h as isize).contains(&j) { maps[kind as usize][j as usize * w + i as usize] = true; }
        };
        // Until the shot ends, the wind takes it, or the next title comes
        let (start, dur, events) = stage.film().shots.get(shot).map_or((0.0, 1.0, &[][..]), |s| (s.start, s.dur, &s.events[..]));
        let from = events.get(nth).map_or(0.0, |e| e.t);
        let to = events.iter().skip(nth + 1).find_map(|e| match e.act { Act::Gust { power, .. } if power >= 0.4 => Some(e.t + 0.6), Act::Title { .. } => Some(e.t), _ => None }).unwrap_or(dur).min(dur - 1e-3).max(from);
        let (sky, mut cams, mut floor) = (stage.sky(), Vec::new(), f64::MIN);
        let calm = stage.at(start).trees;
        for k in 0..7 {
            let s = stage.at(start + mix(from, to, k as f64 / 6.0));
            let cam = &s.cam;
            for tree in if tight { &s.trees } else { &calm } { for p in tree.leaves.iter().chain(&tree.nodes) { mark(cam, *p, Kind::Solid); } }
            for p in s.actors.iter().flat_map(|a| &a.patches).chain(s.props.iter().flat_map(|h| &h.patches)).chain([stage.hill()]).flat_map(|p| &p.p) { mark(cam, *p, Kind::Solid); }
            for p in stage.headlands().iter().flat_map(|h| &h.ridge) { for k in 0..12 { mark(cam, [p[0], mix(stage.level(), p[1], k as f64 / 11.0), p[2]], Kind::Land); } }
            // The sky itself: a patch around a direction, with its half width and half height
            let mut patch = |az: f64, el: f64, w: f64, h: f64, n: usize, kind: Kind| for i in 0..n {
                let (r, a) = ((i as f64 / n as f64).sqrt(), i as f64 * 2.4);
                mark(cam, mad(cam.eye, aim(az + w / el.cos().max(0.1) * r * a.cos(), el + h * r * a.sin()), 1000.0), kind);
            };
            patch(sky.light[0].atan2(-sky.light[2]), sky.light[1].asin(), 0.066, 0.066, 1200, Kind::Light);
            for c in &sky.clouds { patch(c.az, c.el, c.w, c.h, 900, Kind::Cloud); }
            if sky.time == Time::Night { for s in sky.stars.iter().filter(|s| s.size > 0.55) { patch(s.az, s.el, 0.02, 0.02, 60, Kind::Star); } }
            floor = floor.max(cam.project(mad(cam.eye, norm([cam.f[0], 0.0, cam.f[2]]), 1000.0))[1]);
            cams.push(s.cam);
        }
        let sums = maps.iter().map(|m| {
            let mut sum = vec![0u32; (w + 1) * (h + 1)];
            for j in 0..h { let mut row = 0; for i in 0..w { row += u32::from(m[j * w + i]); sum[(j + 1) * (w + 1) + i + 1] = sum[j * (w + 1) + i + 1] + row; } }
            sum
        }).collect();
        Sky { cams, wide, high, sums, floor, edge: if tight { 0.91 } else { 0.95 } }
    }

    /// How much of a box is covered, 0 to 1. A box is left, right, bottom, top.
    fn share(&self, kind: usize, b: [f64; 4]) -> f64 {
        let at = |x: f64, half: isize| ((x / CELL).floor() as isize + half).clamp(0, 2 * half) as usize;
        let (x0, x1, y0, y1) = (at(b[0], self.wide), at(b[1] + CELL, self.wide), at(b[2], self.high), at(b[3] + CELL, self.high));
        let sum = |x: usize, y: usize| self.sums[kind][y * (2 * self.wide as usize + 1) + x] as f64;
        (sum(x1, y1) + sum(x0, y0) - sum(x0, y1) - sum(x1, y0)) / (((x1 - x0) * (y1 - y0)).max(1)) as f64
    }

    /// What is wrong with lettering that fills these boxes: 0 if nothing touches it and every camera sees all of it
    fn flaw(&self, t: &Title, boxes: &[[f64; 4]]) -> f64 {
        let (mut cost, mut all) = (0.0, [f64::MAX, f64::MIN, f64::MAX, f64::MIN]);
        for b in boxes {
            all = [all[0].min(b[0]), all[1].max(b[1]), all[2].min(b[2]), all[3].max(b[3])];
            for (kind, [touch, cover]) in PRICES.iter().enumerate() { let s = self.share(kind, *b); if s > 0.0 { cost += (touch + cover * s) / boxes.len() as f64; } }
        }
        for cam in &self.cams {
            let [p, q] = [[all[0], all[2]], [all[1], all[3]]].map(|c| cam.project(t.place(c[0] / t.height, c[1] / t.height)));
            let out = (-self.edge - p[0]).max(q[0] - self.edge).max(q[1] - self.edge).max(self.floor + 0.06 - p[1]);
            if out > 0.0 { cost += 0.4 + 12.0 * out; }
        }
        cost
    }
}

/// One way to break the text: where the middle of each letter stands, and the box around the ink of each line. In ems, from the middle.
struct Block { at: Vec<P2>, rows: Vec<[f64; 4]> }

/// Breaks the text into `n` lines, as even as they get. None if it has too few words for that.
fn block(line: &Line, n: usize, centered: bool) -> Option<Block> {
    let l = &line.letters;
    let blank = |i: usize| l[i].glyph.ch.is_whitespace();
    let last = (0..l.len()).rfind(|i| !blank(*i))? + 1;
    let ends: Vec<usize> = (1..last).filter(|i| blank(*i) && !blank(i - 1)).chain([last]).collect();
    let wide = |a: usize, b: usize| (l[b - 1].x + l[b - 1].glyph.advance - l[a].x).powi(4);
    // For each word that could end a line: the best way to break everything up to it, as the first letter of every line
    let mut best: Vec<Option<(f64, Vec<usize>)>> = ends.iter().map(|e| Some((wide(0, *e), vec![0]))).collect();
    for _ in 1..n {
        best = (0..ends.len()).map(|k| (0..k).filter_map(|j| {
            let (cost, from) = best[j].as_ref()?;
            Some((cost + wide(ends[j] + 1, ends[k]), [&from[..], &[ends[j] + 1]].concat()))
        }).min_by(|a, b| a.0.total_cmp(&b.0))).collect();
    }
    let from = best.pop()??.1;
    let row = |i: usize| from.partition_point(|f| *f <= i).max(1) - 1;
    // The ink of every line: left, right, below and above its baseline
    let mut rows = vec![[f64::MAX, f64::MIN, 0.0, line.cap]; from.len()];
    for (i, p) in l.iter().enumerate().filter(|(_, p)| !p.glyph.outline.is_empty()) {
        let (r, g) = (&mut rows[row(i)], &p.glyph);
        *r = [r[0].min(p.x + g.min[0]), r[1].max(p.x + g.max[0]), r[2].min(g.min[1]), r[3].max(g.max[1])];
    }
    if rows.iter().any(|r| r[1] <= r[0]) { return None; }
    // Lines come as close as their tails and tops allow
    let mut base = vec![0.0];
    for r in rows.windows(2) { base.push(base[base.len() - 1] - f64::max(0.9, r[1][3] - r[0][2] + 0.1)); }
    let full = rows.iter().map(|r| r[1] - r[0]).fold(0.0, f64::max);
    let middle = (rows[0][3] + base[base.len() - 1] + rows[rows.len() - 1][2]) / 2.0;
    let left: Vec<f64> = rows.iter().map(|r| if centered { -(r[1] - r[0]) / 2.0 } else { -full / 2.0 } - r[0]).collect();
    Some(Block {
        at: l.iter().enumerate().map(|(i, p)| { let k = row(i); [p.mid() + left[k], base[k] + line.cap / 2.0 - middle] }).collect(),
        rows: rows.iter().enumerate().map(|(k, r)| [r[0] + left[k], r[1] + left[k], base[k] + r[2] - middle, base[k] + r[3] - middle]).collect(),
    })
}

/// The clearest place for the whole time the title stands, then the largest letters
fn settle(line: &Line, t: &Title, stage: &dyn Stage, shot: usize, nth: usize) -> Spot {
    // On one line, close to where the world wants it, with generous room around it. All in letter heights.
    let sky = Sky::seen(t, stage, shot, nth, false);
    let full = SIZE * line.fit(t, SIZE);
    let mut one = (f64::MAX, 0.0, full, [0.0; 2]);
    for k in 0..9 { for i in -20..=20 { for j in -3..=5 {
        let (size, x, y) = (full * (1.0 - 0.05 * k as f64), 0.125 * i as f64, 0.125 * j as f64);
        let price = 0.11 * k as f64 + 0.3 * x.abs() + 0.4 * y.abs();
        if price >= one.0 { continue; }
        let (w, h) = (line.width * size / 2.0 + 0.7, 0.5 * size + 0.15);
        let flaw = sky.flaw(t, &[[x - w, x + w, y - h, y + h].map(|x| x * t.height)]);
        if price + flaw < one.0 { one = (price + flaw, flaw, size, [x, y]); }
    } } }
    let (_, flaw, size, [x, y]) = one;
    let title = Title { text: String::new(), letters: vec![], ..*t };
    let one = Spot { at: line.letters.iter().map(|l| [l.mid() * size + x, y]).collect(), size, lines: 1, title, near: t.depth };
    let em = size * t.height;
    if em >= ENOUGH && flaw < 0.5 { return one; }

    // Broken into lines, or on one line somewhere else. All in half pictures. It hangs as far away as the light, so the two
    // keep their distance while the camera moves, and tight room can be used. One line in its own place reads best:
    // the others need clearly larger letters. The more there is in its way, the less they have to win.
    let far = Title { depth: 1000.0, ..one.title.clone() };
    let sky = Sky::seen(&far, stage, shot, nth, true);
    let small = |em: f64| 1.6 * (1.0 - em / LARGE).max(0.0);
    let least = em * (1.25 - 0.35 * clamp01(2.0 * flaw));
    let mut best = (small(em) + flaw - 0.1, None);
    for n in 1..=(line.letters.len() / 14).clamp(3, 5) {
        let Some(b) = block(line, n, t.cam.aspect < 1.0) else { continue };
        for em in (0..32).map(|k| LARGE * 0.955f64.powi(k)).take_while(|em| *em >= least) { for i in 0..89 { for j in 0..47 {
            let (px, py) = (-0.88 + 0.02 * i as f64, 0.9 - 0.025 * j as f64);
            let price = small(em) + 0.06 * (n - 1) as f64 + 0.12 * (px + 0.5).abs() + 0.15 * (py - 0.55).abs();
            if price >= best.0 { continue; }
            let (x, y) = ((px - t.middle[0]) * t.cam.aspect, py - t.middle[1]);
            let boxes: Vec<[f64; 4]> = b.rows.iter().map(|r| [x + (r[0] - 0.4) * em, x + (r[1] + 0.4) * em, y + (r[2] - 0.2) * em, y + (r[3] + 0.1) * em]).collect();
            // So close to the letters, not even the rim of the light may show
            let shy = if boxes.iter().any(|b| sky.share(Kind::Light as usize, *b) > 0.0) { 0.3 } else { 0.0 };
            let cost = price + shy + sky.flaw(&far, &boxes);
            if cost < best.0 { best = (cost, Some((n, em / t.height, [x, y].map(|x| x / t.height)))); }
        } } }
    }
    let Some((n, size, [x, y])) = best.1 else { return one };
    let Some(b) = block(line, n, t.cam.aspect < 1.0) else { return one };
    Spot { at: b.at.iter().map(|p| [p[0] * size + x, p[1] * size + y]).collect(), size, lines: n, title: far, near: t.depth }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{line, Voice};

    /// The lines of a block as text, and whether every line is as wide as its box says
    fn read(text: &str, n: usize) -> Option<Vec<String>> {
        let l = line(text, Voice::Serif);
        let b = block(&l, n, false)?;
        assert_eq!((b.at.len(), b.rows.len()), (l.letters.len(), n));
        let mut rows = vec![(b.at[0][1], String::new())];
        for (at, p) in b.at.iter().zip(&l.letters) {
            if at[1] != rows[rows.len() - 1].0 { assert!(at[1] < rows[rows.len() - 1].0 - 0.8, "lines go down"); rows.push((at[1], String::new())); }
            let last = rows.len() - 1;
            rows[last].1.push(p.glyph.ch);
            if !p.glyph.outline.is_empty() { assert!(at[0] >= b.rows[last][0] && at[0] <= b.rows[last][1], "{} is outside of its line", p.glyph.ch); }
        }
        Some(rows.into_iter().map(|r| r.1.trim_end().to_string()).collect())
    }

    #[test]
    fn titles_break_between_words_into_even_lines() {
        assert_eq!(read("Finders Keepers", 1).unwrap(), ["Finders Keepers"]);
        assert_eq!(read("Finders Keepers", 2).unwrap(), ["Finders", "Keepers"]);
        assert_eq!(read("The Long Way Home", 2).unwrap(), ["The Long", "Way Home"]);
        assert_eq!(read("A Tale of Two Very Small Props", 3).unwrap(), ["A Tale of", "Two Very", "Small Props"]);
        // Blanks at the end or in a row are no words
        assert_eq!(read("Until  Morning  ", 2).unwrap(), ["Until", " Morning"].map(str::trim_end));
        assert!(read("Goodbye", 2).is_none() && read("Until Morning ", 3).is_none());
        assert!(block(&line("", Voice::Heavy), 1, false).is_none() && block(&line("   ", Voice::Heavy), 1, true).is_none());
    }

    #[test]
    fn a_block_stands_around_its_middle() {
        for centered in [false, true] {
            let b = block(&line("Letters to Nobody at All", Voice::Heavy), 3, centered).unwrap();
            let (left, right) = (b.rows.iter().map(|r| r[0]).fold(f64::MAX, f64::min), b.rows.iter().map(|r| r[1]).fold(f64::MIN, f64::max));
            assert!((left + right).abs() < 1e-9 && (b.rows[0][3] + b.rows[2][2]).abs() < 1e-9);
            // Lines never touch, and begin at one edge or share one middle
            for w in b.rows.windows(2) { assert!(w[1][3] < w[0][2] - 0.05); }
            for r in &b.rows { assert!(if centered { (r[0] + r[1]).abs() } else { (r[0] - left).abs() } < 1e-9); }
        }
    }
}
