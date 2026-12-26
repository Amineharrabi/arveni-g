//! Titles: letters cut out of a slab and pressed onto the board, one after the other.
use super::{clays::*, still::code, table::Table, title};
use crate::text;
use g_core::*;
use std::collections::HashMap;

/// A letter in ems around its middle, lying on its back: points, and which way they face
struct Slab(Vec<(V3, V3)>);
struct Words { line: text::Line, letters: Vec<Slab> }
#[derive(Default)]
pub struct Letters { words: HashMap<String, Words>, spots: title::Spots }

impl Letters {
    pub fn build(&mut self, stage: &dyn Stage, table: &Table, state: &State, own: u8, out: &mut Mesh) {
        let Some(t) = &state.title else { return };
        let w = self.words.entry(t.text.clone()).or_insert_with(|| {
            let line = text::line(&t.text, text::Voice::Heavy);
            let letters = line.letters.iter().map(|l| cut(&l.glyph, line.cap)).collect();
            Words { line, letters }
        });
        let spot = self.spots.of(&w.line, t, stage, state);
        let (unit, stride) = (spot.em(), spot.stride());
        let plain = stage.plain().is_some();
        for (i, ((l, at), slab)) in t.letters.iter().zip(&spot.at).zip(&w.letters).enumerate() {
            if l.alpha < 0.02 { continue; }
            let c = spot.place(&t.cam, at[0] + l.dx * stride, at[1] + l.dy * stride);
            // As large as it would be in the air, seen from where the title was placed
            let (c, n, grow) = if plain { (c, mul(t.cam.f, -1.0), 1.0) } else {
                let d = sub(c, t.cam.eye);
                let (p, n, far) = table.board.hit(t.cam.eye, norm(d));
                (p, n, far / len(d).max(1e-6))
            };
            // Before it is pressed on, a hand holds it in front of the board
            let (size, off) = (unit * grow * smooth(0.0, 0.35, l.alpha), 0.5 * unit * grow * (1.0 - smooth(0.1, 1.0, l.alpha)));
            let x = norm(cross([0.0, 1.0, 0.0], n));
            let y = cross(n, x);
            let (s, k) = l.rot.sin_cos();
            let turn = |v: V3| add(add(mul(x, v[0] * k - v[1] * s), mul(y, v[0] * s + v[1] * k)), mul(n, v[2]));
            let code = code(own, Bit::Title, 60 + i);
            for (p, m) in &slab.0 { out.v(add(mad(c, turn(*p), size), mul(n, off)), turn(*m), code, [0.0, p[0] * size, p[1] * size]); }
        }
    }
}

/// Cut a letter out of a slab: flat in front, its edge rubbed once with a finger
fn cut(g: &text::Glyph, cap: f64) -> Slab {
    const THICK: f64 = 0.085;
    const ROUND: f64 = 0.03;
    let mid = [g.advance / 2.0, cap / 2.0];
    // Every outline point, how to move it inward, and its outward normal
    let loops: Vec<Vec<(text::P2, text::P2)>> = g.outline.iter().map(|c| (0..c.len()).map(|i| {
        let (a, b, d) = (c[(i + c.len() - 1) % c.len()], c[i], c[(i + 1) % c.len()]);
        let side = |p: text::P2, q: text::P2| { let l = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-9); [-(q[1] - p[1]) / l, (q[0] - p[0]) / l] };
        let (n0, n1) = (side(a, b), side(b, d));
        let k = (1.0 + n0[0] * n1[0] + n0[1] * n1[1]).max(0.5);
        (b, [(n0[0] + n1[0]) / k, (n0[1] + n1[1]) / k])
    }).collect()).collect();
    // Fonts disagree about which way outlines run. The outer one, with the largest box, tells.
    let area = |c: &[text::P2]| (0..c.len()).map(|i| { let (a, b) = (c[i], c[(i + 1) % c.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>();
    let outer = g.outline.iter().map(|c| area(c)).max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(1.0);
    let out = if outer > 0.0 { -1.0 } else { 1.0 };
    let ring = |inset: f64| -> Vec<Vec<text::P2>> { loops.iter().map(|c| c.iter().map(|(p, n)| [p[0] - n[0] * out * inset, p[1] - n[1] * out * inset]).collect()).collect() };
    let mut v = Vec::new();
    let place = |p: text::P2, z: f64| [p[0] - mid[0], p[1] - mid[1], z];
    // Front, then three steps around the edge, then the side down to the board
    let steps: Vec<(f64, f64, f64)> = (0..=3).map(|k| { let a = k as f64 / 3.0 * TAU / 4.0; (ROUND * (1.0 - a.sin()), THICK - ROUND * (1.0 - a.cos()), a) }).chain([(0.0, -0.01, TAU / 4.0)]).collect();
    let rings: Vec<_> = steps.iter().map(|s| ring(s.0)).collect();
    for t in text::triangles(&rings[0]) { for p in t { v.push((place(p, THICK), [0.0, 0.0, 1.0])); } }
    for k in 0..steps.len() - 1 { for (c, l) in loops.iter().enumerate() { for i in 0..l.len() {
        let j = (i + 1) % l.len();
        let (d0, d1) = (l[i].1, l[j].1);
        // Sharp corners stay sharp: use the edge's own normal unless the neighbors nearly agree
        let (a, b) = (rings[k][c][i], rings[k][c][j]);
        let e = [l[j].0[0] - l[i].0[0], l[j].0[1] - l[i].0[1]];
        let el = e[0].hypot(e[1]).max(1e-9);
        let flat = [-e[1] / el, e[0] / el];
        let own = |d: text::P2| { let m = d[0].hypot(d[1]).max(1e-9); let d = [d[0] / m, d[1] / m]; if d[0] * flat[0] + d[1] * flat[1] > 0.9 { d } else { flat } };
        let nl = |d: text::P2, a: f64| { let d = own(d); norm([d[0] * out * a.sin(), d[1] * out * a.sin(), a.cos()]) };
        let (p, q) = (rings[k + 1][c][i], rings[k + 1][c][j]);
        let quad = [(place(a, steps[k].1), nl(d0, steps[k].2)), (place(b, steps[k].1), nl(d1, steps[k].2)), (place(q, steps[k + 1].1), nl(d1, steps[k + 1].2)), (place(p, steps[k + 1].1), nl(d0, steps[k + 1].2))];
        for m in [0, 1, 2, 0, 2, 3] { v.push(quad[m]); }
    } } }
    Slab(v)
}
