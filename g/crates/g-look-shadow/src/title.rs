//! Titles: letters of black card, each on two threads that come down from above the picture.
use crate::cut::*;
use crate::light::Light;
use g_core::*;
use g_draw::{View, P};
use g_render::text::{self, Line, Voice, P2};

pub struct Words { text: String, home: (usize, [f64; 2]), line: Line, tris: Vec<Vec<[P2; 3]>>, /** the middle of each letter in ems, and its line */ at: Vec<(P2, usize)>, em: f64, mid: P2 }
/// Ems for each letter height
const SIZE: f64 = 1.16;
/// From one line to the next, in ems
const STEP: f64 = 1.12;

impl Words {
    pub fn new(shot: usize, title: &Title) -> Words {
        let line = text::line(&title.text, Voice::Heavy);
        let tris = line.letters.iter().map(|l| l.glyph.triangles()).collect();
        let l = &line.letters;
        // Break it into as few lines as can be read
        let gaps: Vec<usize> = (0..l.len()).filter(|i| l[*i].glyph.ch.is_whitespace()).collect();
        let half = |em: f64| em * SIZE * title.height / title.cam.aspect / 2.0;
        let split = |n: usize| -> Vec<usize> { (1..n).filter_map(|i| { let want = -line.width / 2.0 + line.width * i as f64 / n as f64; gaps.iter().copied().min_by(|a, b| (l[*a].mid() - want).abs().total_cmp(&(l[*b].mid() - want).abs())) }).collect() };
        let ends = |cuts: &[usize]| -> Vec<[f64; 2]> { let mut from = 0; cuts.iter().chain([&l.len()]).map(|to| { let r = l[from..(*to).max(from)].iter().filter(|p| !p.glyph.outline.is_empty()).fold([f64::MAX, f64::MIN], |q, p| [q[0].min(p.x), q[1].max(p.x + p.glyph.advance)]); from = *to; r }).collect() };
        let wide = |cuts: &[usize]| ends(cuts).iter().map(|r| r[1] - r[0]).fold(0.1, f64::max);
        let room = 0.62;
        let cuts = (1..=3).map(split).find(|c| half(wide(c)) < 0.75 * room).unwrap_or_else(|| split(3));
        let (rows, all) = (ends(&cuts), wide(&cuts));
        let em = SIZE * (room / half(all)).min(1.0);
        let at = l.iter().enumerate().map(|(i, p)| { let k = cuts.iter().filter(|c| i >= **c).count(); ([p.mid() - (rows[k][0] + rows[k][1]) / 2.0, (cuts.len() as f64 / 2.0 - k as f64) * STEP], k) }).collect();
        // All of it stays inside the picture
        let (w, h) = (half(all) * em / SIZE, (0.5 + STEP * cuts.len() as f64 / 2.0) * em * title.height);
        let keep = |m: f64, half: f64| if half > 0.94 { 0.0 } else { clamp(m, half - 0.94, 0.94 - half) - m };
        let mid = [keep(title.middle[0], w) * title.cam.aspect / title.height, keep(title.middle[1], h) / title.height];
        Words { text: title.text.clone(), home: (shot, title.middle), line, tris, at, em, mid }
    }
    pub fn fits(&self, shot: usize, title: &Title) -> bool { self.text == title.text && self.home == (shot, title.middle) }

    pub fn draw(&self, cuts: &mut Cuts, title: &Title, v: &View, light: &Light, t: f64) {
        let (k, em) = (v.k, self.em);
        for (i, (l, placed)) in title.letters.iter().zip(&self.line.letters).enumerate() {
            let (Some((seat, row)), tris) = (self.at.get(i), &self.tris[i]) else { continue };
            if l.alpha < 0.02 || tris.is_empty() { continue; }
            let far = 1.0 - l.alpha;
            let (x, y) = (self.mid[0] + seat[0] * em + 0.3 * l.dx, self.mid[1] + seat[1] * em + 0.3 * l.dy + 0.5 * far);
            // They hang, so they turn about a point above them
            let turn = 1.5f64.to_radians() * (t * 1.3 + i as f64 * 1.9).sin() * (1.0 + 1.5 * far) + 0.4 * l.rot;
            let (sn, cs) = turn.sin_cos();
            let (half, cap) = (placed.glyph.advance / 2.0, self.line.cap);
            let on = |p: P2| { let (a, b) = ((p[0] - half) * em, (p[1] - 1.6 * cap) * em); v.at(title.place(x + a * cs - b * sn, y + 1.1 * cap * em + a * sn + b * cs)) };
            // Far from the cloth a thing is pale and has no edge, so it is laid down many times, thinly
            let (n, spread) = if far > 0.01 { (9, 16.0 * far * k) } else { (1, 0.0) };
            let ink = mix3([1.0; 3], light.hide, l.alpha).map(|c| c.max(0.004).powf(1.0 / n as f64));
            let thread = Gel::plain([mix(1.0, 0.35, l.alpha); 3]);
            for side in [-0.27, 0.27] {
                let a = on([half + side * placed.glyph.advance.max(0.3), cap * 0.9]);
                let b = if *row == 0 { [a[0] + (a[1]) * sn, -10.0] } else { v.at(title.place(x + side * placed.glyph.advance.max(0.3) * em, y + (STEP - 0.05) * em)) };
                cuts.band(Way::Times, &thread, &[a, b], &[0.6 * k; 2], false);
            }
            for j in 0..n {
                let (a, r) = (j as f64 * 2.4, spread * (j as f64 / n as f64).sqrt());
                let c = |p: P2| { let q: P = on(p); let q = [q[0] + r * a.cos(), q[1] + r * a.sin()]; Corner { at: q, edge: 99.0, on: q } };
                for t in tris { cuts.tri(Way::Times, &Gel::plain(ink), t.map(c)); }
            }
        }
    }
}
