//! The title: letters written with a full brush that runs dry toward the end, and after the last one a print of a square red seal.
use crate::hand::*;
use g_core::*;
use g_draw::P;
use g_render::text::{self, Line, Voice};

/// Letter heights in one em, and the side of the seal in capitals
const EM: f64 = 1.25;
const SEAL: f64 = 0.6;
/// From the last letter to the seal, in ems
const GAP: f64 = 0.16;

pub struct Words { text: String, line: Line }
impl Words {
    pub fn new(text: &str) -> Words { Words { text: text.into(), line: text::line(text, Voice::Serif) } }
    pub fn fits(&self, t: &Title) -> bool { self.text == t.text }

    pub fn paint(&self, hand: &mut Hand, t: &Title) {
        let (line, view) = (&self.line, hand.view);
        // The world kept a place free for the words. The seal shares it with them.
        let more = GAP + SEAL * line.cap;
        let size = EM * line.fit(t, EM) * line.width / (line.width + more);
        let left = -0.5 * more;
        let z = t.depth;
        let count = line.letters.iter().filter(|l| !l.glyph.outline.is_empty()).count().max(1) as f64;
        let outlines = |i: usize, scale: f64, at: P, turn: f64| -> Vec<Vec<P>> {
            let g = &line.letters[i].glyph;
            let (mid, (s, c)) = ([g.advance / 2.0, line.cap / 2.0], turn.sin_cos());
            g.outline.iter().map(|o| view.outline(&o.iter().map(|p| { let q = [(p[0] - mid[0]) * scale, (p[1] - mid[1]) * scale]; t.place(at[0] + q[0] * c - q[1] * s, at[1] + q[0] * s + q[1] * c) }).collect::<Vec<_>>())).filter(|o| o.len() > 2).collect()
        };
        let mut n = 0.0;
        for (i, (l, p)) in t.letters.iter().zip(&line.letters).enumerate() {
            if p.glyph.outline.is_empty() { continue; }
            n += 1.0;
            let o = outlines(i, size, [(p.mid() + left) * size + l.dx, l.dy], l.rot);
            // The brush is dipped once. What is left on it in the last third shows its hairs.
            let left = 1.1 - 0.42 * smooth(0.6, 1.0, n / count);
            hand.area(z, o, z, Way { tool: Tool::Letter, ink: 0.92 * l.alpha, seed: (i * 7) as f64 + (0.5 + l.rot / TAU).rem_euclid(1.0), side: left, gap: 5.0, ..Way::default() });
        }
        // It is stamped when everything is written, and it cuts out the first letter
        let Some(first) = line.letters.iter().position(|l| !l.glyph.outline.is_empty()) else { return };
        let there = t.letters.iter().rev().take(2).map(|l| l.alpha).fold(1.0, f64::min);
        let side = SEAL * line.cap * size;
        let last = t.letters.last().map_or([0.0; 2], |l| [l.dx, l.dy]);
        let at = [(line.width / 2.0 + GAP + left) * size + 0.5 * side + last[0], -0.5 * line.cap * size + 0.5 * side + last[1]];
        let turned = 0.03;
        let g = &line.letters[first].glyph;
        let fit = 0.72 * side / (g.max[0] - g.min[0]).max(g.max[1] - g.min[1]).max(0.05);
        let off = [(g.advance - g.min[0] - g.max[0]) / 2.0 * fit, (line.cap - g.min[1] - g.max[1]) / 2.0 * fit];
        let letter = outlines(first, fit, [at[0] + off[0], at[1] + off[1]], turned);
        let turn = |o: &[P]| (0..o.len()).map(|i| { let (a, b) = (o[i], o[(i + 1) % o.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>();
        let round = letter.iter().map(|o| turn(o)).max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(1.0);
        let (s, c) = f64::sin_cos(turned);
        let mut square = view.outline(&[[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]: P| t.place(at[0] + 0.5 * side * (x * c - y * s), at[1] + 0.5 * side * (x * s + y * c))));
        if square.len() < 3 { return; }
        // Holes run the other way around
        if turn(&square) * round > 0.0 { square.reverse(); }
        hand.area(z - 0.01, [vec![square], letter].concat(), z, Way { tool: Tool::Seal, red: true, ink: 0.95 * there, seed: 5.0, gap: 5.0, ..Way::default() });
    }
}
