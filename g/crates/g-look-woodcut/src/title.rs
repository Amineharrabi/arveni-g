//! Lettering cut with the same knife: black where the sky is light, cut out of the black at night, and nowhere quite straight.
use crate::{inks::PAPER, marks::*};
use arveni::model::Time;
use g_core::*;
use g_draw::*;
use g_render::{clay::title::Spots, text::{self, Line, Voice, P2}};
use std::collections::HashMap;

#[derive(Default)]
pub struct Words { lines: HashMap<String, (Line, Vec<Vec<Vec<P2>>>)>, spots: Spots }

impl Words {
    pub fn cut(&mut self, pen: &mut Pen, stage: &dyn Stage, state: &State, view: &View) {
        let Some(t) = state.title.as_ref().filter(|_| state.page.is_none()) else { return };
        let (line, shapes) = self.lines.entry(t.text.clone()).or_insert_with(|| {
            let line = text::line(&t.text, Voice::Heavy);
            let shapes = line.letters.iter().map(|l| l.glyph.outline.iter().map(|o| dense(o).iter().map(|p| [p[0] - l.glyph.advance / 2.0, p[1] - line.cap / 2.0]).collect()).collect()).collect();
            (line, shapes)
        });
        let spot = self.spots.of(line, t, stage, state);
        let (em, stride) = (spot.em(), spot.stride());
        // Night leaves the block standing, and a plain place is as light as its color
        let light = stage.plain().map_or(stage.sky().time != Time::Night, |c| eyes::lightness(c) > 50.0);
        for (n, ((l, at), shape)) in t.letters.iter().zip(&spot.at).zip(shapes.iter()).enumerate() {
            if l.alpha < 0.02 { continue; }
            let c = spot.place(&state.cam, at[0] + l.dx * stride, at[1] + l.dy * stride);
            let grow = em * smooth(0.0, 0.8, l.alpha);
            let z = view.cam.depth(c);
            let chip = 0.9 * view.k / (view.unit(z) * em).max(1e-6);
            let (s, k) = l.rot.sin_cos();
            let line: Vec<Vec<P>> = shape.iter().enumerate().map(|(o, line)| line.iter().enumerate().map(|(i, p)| {
                // Chips along the edge belong to the letter, so they travel with it
                let j = |k| (hash(n as i64 * 97 + o as i64, i as i64 * 2 + k) - 0.5) * 2.0 * chip;
                let p = [p[0] + j(0), p[1] + j(1)];
                view.at(add(c, add(mul(t.cam.r, grow * (p[0] * k - p[1] * s)), mul(t.cam.u, grow * (p[0] * s + p[1] * k)))))
            }).collect()).collect();
            if line.iter().flatten().flatten().any(|x| !x.is_finite()) { continue; }
            // Ridges of the sky end before they reach a letter
            if light { for o in &line { pen.line(&o.iter().map(|p| Dot { z, ..Dot::new(*p, 13.0 * view.k * l.alpha) }).collect::<Vec<_>>(), true, &black(false, Mind::Depth)); } }
            pen.fill(&line, z, &nib(PAPER, light, Mind::Depth));
        }
    }
}

/// The same outline with a point at least every twelfth of an em, so that its edge can be uneven
fn dense(o: &[P2]) -> Vec<P2> {
    (0..o.len()).flat_map(|i| {
        let (a, b) = (o[i], o[(i + 1) % o.len()]);
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 0.08).ceil().max(1.0) as usize;
        (0..n).map(move |k| { let t = k as f64 / n as f64; [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] })
    }).collect()
}
