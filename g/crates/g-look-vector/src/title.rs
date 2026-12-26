//! The title as a block of solid letters, cut from the font's own outlines and set where the sky is open.
use crate::{palette::Palette, shape::*};
use g_core::*;
use g_render::text::{self, P2};

/// How far the block goes back, in ems
const THICK: P2 = [0.085, -0.085];
/// The largest em, in half pictures
const LARGE: f64 = 0.34;

struct Solid { edges: Vec<(P2, P2)>, face: Vec<[P2; 3]> }
/// One way to break the text into lines: where the middle of each letter stands, and half the size of the block. In ems.
struct Block { at: Vec<P2>, half: P2, lines: usize }

/// What one camera sees that lettering must not touch. Sizes are in half pictures, so x runs from -aspect to aspect.
pub struct Sight<'a> { pub cam: &'a Cam, /** middle and half size of every crown, face and light */ pub things: Vec<[f64; 4]>, /** where the sky ends */ pub floor: f64, pub light: Option<f64> }

/// A title that has found its place for a whole shot
pub struct Words { pub title: Title, letters: Vec<Solid>, at: Vec<P2>, /** ems, in letter heights */ size: f64, mid: P2, half: P2 }

impl Words {
    pub fn new(title: Title, sights: &[Sight]) -> Words {
        let line = text::line(&title.text, text::Voice::Heavy);
        let letters = line.letters.iter().map(|l| {
            let g = &l.glyph;
            let mid = |p: P2| [p[0] - g.advance / 2.0, p[1] - line.cap / 2.0];
            Solid {
                edges: g.outline.iter().flat_map(|c| (0..c.len()).map(move |i| (mid(c[i]), mid(c[(i + 1) % c.len()])))).collect(),
                face: g.triangles().iter().map(|t| t.map(mid)).collect(),
            }
        }).collect();
        let blocks: Vec<Block> = (1..=3).filter_map(|n| block(&line, n, title.cam.aspect < 1.0)).collect();
        let (block, em, mid) = settle(&title, &blocks, sights);
        let size = em / title.height;
        let (at, half) = blocks.get(block).map_or((vec![], [0.0; 2]), |b| (b.at.iter().map(|p| [mid[0] + p[0] * size, mid[1] + p[1] * size]).collect(), b.half.map(|h| h * size)));
        Words { title, letters, at, size, mid, half }
    }

    /// Two corners of the block on a picture, both from -1 to 1
    pub fn corners(&self, cam: &Cam) -> [V3; 2] { [-1.0, 1.0].map(|s| cam.project(self.title.place(self.mid[0] + s * self.half[0], self.mid[1] + s * self.half[1]))) }

    pub fn draw(&self, out: &mut Flat, t: &Title, pal: &Palette) {
        let unit = t.height * t.depth / t.cam.s * self.size;
        let (side, face) = (ink(pal.title_side), ink(pal.title));
        for part in 0..2 { for ((l, at), solid) in t.letters.iter().zip(&self.at).zip(&self.letters) {
            if l.alpha <= 0.0 || l.ch == ' ' { continue; }
            // Letters never fade: they spring open and shrink away
            let a = l.alpha - 1.0;
            let pop = unit * if l.dx < 0.0 { l.alpha } else { (1.0 + 3.2 * a * a * a + 2.2 * a * a).max(0.0) };
            let c = t.place(at[0] + l.dx, at[1] + l.dy);
            let (s, k) = l.rot.sin_cos();
            // The block goes back the same way for every letter, however it turns
            let at = |p: P2, back: f64| add(c, add(mul(t.cam.r, pop * (p[0] * k - p[1] * s + THICK[0] * back)), mul(t.cam.u, pop * (p[0] * s + p[1] * k + THICK[1] * back))));
            if part == 0 {
                for (a, b) in &solid.edges { out.strip(&[at(*a, 0.0), at(*a, 1.0)], &[at(*b, 0.0), at(*b, 1.0)], side, side); }
                for f in &solid.face { let i = f.map(|p| out.put(at(p, 1.0), side)); out.i.extend(i); }
            } else { for f in &solid.face { let i = f.map(|p| out.put(at(p, 0.0), face)); out.i.extend(i); } }
        } }
    }
}

/// Breaks the text into `n` lines as even as they get. None if it has too few words for that.
fn block(line: &text::Line, n: usize, centered: bool) -> Option<Block> {
    let l = &line.letters;
    let gaps: Vec<usize> = (1..l.len().saturating_sub(1)).filter(|i| l[*i].glyph.ch.is_whitespace()).collect();
    // The box around the ink of some letters: left, right, below and above the baseline
    let ink = |a: usize, b: usize| l[a..b].iter().filter(|p| !p.glyph.outline.is_empty()).fold([f64::MAX, f64::MIN, 0.0, line.cap], |q, p| {
        let g = &p.glyph;
        [q[0].min(p.x + g.min[0]), q[1].max(p.x + g.max[0]), f64::min(q[2], g.min[1]), f64::max(q[3], g.max[1])]
    });
    let rows = |cuts: &[usize]| -> Vec<[f64; 4]> { let mut from = 0; cuts.iter().chain([&l.len()]).map(|to| { let r = ink(from, *to); from = *to; r }).collect() };
    let wide = |cuts: &[usize]| rows(cuts).iter().map(|r| r[1] - r[0]).fold(0.0, f64::max);
    let cuts: Vec<usize> = match n {
        1 => vec![],
        2 => gaps.iter().map(|a| vec![*a]).min_by(|a, b| wide(a).total_cmp(&wide(b)))?,
        _ => gaps.iter().enumerate().flat_map(|(i, a)| gaps[i + 1..].iter().map(|b| vec![*a, *b])).min_by(|a, b| wide(a).total_cmp(&wide(b)))?,
    };
    let rows = rows(&cuts);
    if rows.iter().any(|r| r[1] <= r[0]) { return None; }
    let full = wide(&cuts);
    // Lines come as close as their tails and tops allow
    let mut base = vec![0.0];
    for r in rows.windows(2) { base.push(base[base.len() - 1] - f64::max(0.84, r[1][3] - r[0][2] + 0.09)); }
    let (top, low) = (rows[0][3], base[rows.len() - 1] + rows[rows.len() - 1][2] + THICK[1]);
    let half = [(full + THICK[0]) / 2.0, (top - low) / 2.0];
    let at = l.iter().enumerate().map(|(i, p)| {
        let k = cuts.iter().filter(|c| i >= **c).count();
        let (r, y) = (rows[k], base[k]);
        let slack = if centered { (full - (r[1] - r[0])) / 2.0 } else { 0.0 };
        [p.x + p.glyph.advance / 2.0 - r[0] + slack - half[0], y + line.cap / 2.0 - (top + low) / 2.0]
    }).collect();
    Some(Block { at, half, lines: n })
}

/// The largest block in the clearest place: inside the picture, away from crowns, faces and the light, as long as the shot lasts.
/// Returns which block, its em in half pictures, and its middle in letter heights from the place the world had in mind.
fn settle(t: &Title, blocks: &[Block], sights: &[Sight]) -> (usize, f64, P2) {
    let (aspect, home) = (t.cam.aspect, [t.middle[0] * t.cam.aspect, t.middle[1]]);
    let local = |x: f64, y: f64| [(x - home[0]) / t.height, (y - home[1]) / t.height];
    let mut best = (f64::MAX, 0, LARGE, [0.0; 2]);
    // Room around the block, in half pictures
    const AIR: f64 = 0.06;
    for (b, block) in blocks.iter().enumerate() { for step in 0..26 {
        let em = LARGE * (1.0 - 0.032 * step as f64);
        let [w, h] = block.half.map(|x| x * em);
        let price = 2.0 * (1.0 - em / LARGE) + 0.11 * (block.lines - 1) as f64;
        for row in 0..22 { for col in 0..45 {
            let (x, y) = (aspect * (-0.88 + 0.04 * col as f64), 0.92 - h - 0.04 * row as f64);
            let mut cost = price + 0.05 * (x - home[0]).abs() + 0.12 * (y - 0.6).abs();
            for s in sights {
                if cost >= best.0 { break; }
                let [p, q] = [(x - w, y - h), (x + w, y + h)].map(|(x, y)| { let l = local(x, y); let p = s.cam.project(t.place(l[0], l[1])); [p[0] * s.cam.aspect, p[1]] });
                let edge = (p[0] + aspect).min(aspect - q[0]).min(1.0 - q[1]);
                cost += 4.0 * (0.105 - edge).max(0.0) + if edge < 0.03 { 2.0 } else { 0.0 } + 5.0 * (s.floor + 0.1 - p[1]).max(0.0);
                // Right above the light is a good place
                if let Some(l) = s.light { cost += 0.06 * (l - x).abs(); }
                for [cx, cy, rx, ry] in &s.things {
                    let (dx, dy) = (cx - clamp(*cx, p[0], q[0]), cy - clamp(*cy, p[1], q[1]));
                    let near = (dx / rx).hypot(dy / ry);
                    if near < 1.0 { cost += 1.0 + 2.0 * (1.0 - near); } else { cost += 0.5 * (1.0 - (near - 1.0) * rx.min(*ry) / AIR).max(0.0).powi(2); }
                }
            }
            if cost < best.0 { best = (cost, b, em, local(x, y)); }
        } }
    } }
    (best.1, best.2, best.3)
}
