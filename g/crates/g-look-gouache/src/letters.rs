//! The title, painted stroke by stroke. A gust takes the strokes off again, one by one.
use crate::stroke::*;
use g_core::*;
use g_render::{clay::title::Spots, text};
use std::collections::HashMap;

/// A stroke inside a letter, in ems from the middle of the letter
struct Mark { x: f64, y: f64, dx: f64, dy: f64, seed: f64, long: f64, wide: f64 }
struct Words { line: text::Line, letters: Vec<Vec<Mark>> }
#[derive(Default)]
pub struct Letters { words: HashMap<String, Words>, spots: Spots }

/// Fill a letter with strokes that follow its outline and stay inside it: broad ones first, then a fine brush along the edge
fn fill(g: &text::Glyph, cap: f64, r: &mut Rng) -> Vec<Mark> {
    const EM: f64 = 220.0;
    let mask = g.mask(EM, 14);
    if mask.w == 0 { return Vec::new(); }
    let on = |x: f64, y: f64| { let (i, j) = (x as isize, y as isize); if i < 0 || j < 0 || i >= mask.w as isize || j >= mask.h as isize { 0.0 } else { mask.a[j as usize * mask.w + i as usize] as f64 / 255.0 } };
    // How much ink is around every fourth point: 1 deep inside, about a half on the outline
    let (gw, gh) = (mask.w / 4 + 1, mask.h / 4 + 1);
    let near: Vec<f64> = (0..gw * gh).map(|k| { let (x, y) = ((k % gw * 4) as f64, (k / gw * 4) as f64); let mut s = 0.0; for j in -3..=3 { for i in -3..=3 { s += on(x + i as f64 * 3.0, y + j as f64 * 3.0); } } s / 49.0 }).collect();
    let soft = |x: f64, y: f64| { let at = |i: usize, j: usize| near[j.min(gh - 1) * gw + i.min(gw - 1)]; let (x, y) = (x.max(0.0) / 4.0, y.max(0.0) / 4.0); let (i, j) = (x as usize, y as usize); mix(mix(at(i, j), at(i + 1, j), x.fract()), mix(at(i, j + 1), at(i + 1, j + 1), x.fract()), y.fract()) };
    let ink = mask.a.iter().map(|a| *a as f64 / 255.0).sum::<f64>() / EM / EM;
    let mut out = Vec::new();
    // Length, width, how many times over they cover the letter
    for (long, wide, times) in [(0.21, 0.062, 2.6), (0.13, 0.04, 2.2), (0.08, 0.026, 3.6), (0.055, 0.018, 5.0)] {
        let want = (ink / (long * wide) * times).ceil() as usize;
        let mut n = 0;
        for _ in 0..want * 60 {
            if n >= want { break; }
            let (x, y) = (r.next() * mask.w as f64, r.next() * mask.h as f64);
            if on(x, y) < 0.5 { continue; }
            let d = [soft(x + 6.0, y) - soft(x - 6.0, y), soft(x, y + 6.0) - soft(x, y - 6.0)];
            let k = d[0].hypot(d[1]);
            let turn = (r.next() - 0.5) * 0.25;
            // Along the outline. In the middle of a thin line that is wherever the ink goes farthest.
            let (dx, dy) = if k > 0.09 { (-d[1] / k, d[0] / k) } else {
                let run = |a: f64| { let (s, c) = a.sin_cos(); [-1.0, 1.0].iter().map(|side| (1..14).take_while(|i| on(x + c * side * *i as f64 * 3.0, y + s * side * *i as f64 * 3.0) > 0.5).count()).min().unwrap_or(0) };
                let best = (0..12).map(|i| (run(i as f64 / 12.0 * TAU / 2.0), i)).max_by_key(|(n, i)| (*n, (*i as i32 - 6).abs() * -1)).map_or(6, |(_, i)| i);
                let a = best as f64 / 12.0 * TAU / 2.0;
                (a.cos(), a.sin())
            };
            let (dx, dy) = (dx * turn.cos() - dy * turn.sin(), dx * turn.sin() + dy * turn.cos());
            let (long, wide) = (long * (0.75 + 0.5 * r.next()), wide * (0.8 + 0.4 * r.next()));
            // Both ends and both sides have to lie on the letter
            let (l, w) = (long * EM * 0.4, wide * EM * 0.2);
            let fits = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0), (0.0, 1.0), (0.0, -1.0)].iter().all(|(a, b)| on(x + dx * a * l - dy * b * w, y + dy * a * l + dx * b * w) > 0.5);
            if !fits { continue; }
            n += 1;
            out.push(Mark { x: mask.origin[0] + x / EM - g.advance / 2.0, y: mask.origin[1] - y / EM - cap / 2.0, dx, dy: -dy, seed: r.next(), long, wide });
        }
    }
    out
}

impl Letters {
    pub fn lay(&mut self, stage: &dyn Stage, state: &State, pile: &mut Pile) {
        let Some(t) = &state.title else { return };
        let words = self.words.entry(t.text.clone()).or_insert_with(|| {
            let line = text::line(&t.text, text::Voice::Serif);
            let mut r = Rng::new(stage.film().seed as i64);
            let letters = line.letters.iter().map(|l| fill(&l.glyph, line.cap, &mut r)).collect();
            Words { line, letters }
        });
        let spot = self.spots.of(&words.line, t, stage, state);
        let (size, stride) = (spot.size, spot.stride());
        let unit = spot.em();
        let lee = stage.wind_dir()[0].signum();
        let (ink, under) = (Mesh::code(Mat::Title, 0), Mesh::code(Mat::Spot, 0));
        let front = mul(t.cam.f, -1.0);
        for ((l, at), marks) in t.letters.iter().zip(&spot.at).zip(&words.letters) {
            let (s, c) = l.rot.sin_cos();
            let away = (l.dx * lee).max(0.0);
            for q in marks {
                if l.alpha < q.seed * 0.92 + 0.04 { continue; } // painted on stroke by stroke
                // Letters keep their shape in the wind. Strokes let go one by one and tumble off as flecks. The fine ones are gone first.
                let fly = (away - 0.12 - 1.5 * q.seed).max(0.0);
                let left = 1.0 - if q.long < 0.1 { smooth(0.03, 0.35, fly) } else { smooth(0.5, 3.0, fly) };
                if left <= 0.02 { continue; }
                let (ts, tc) = (fly.min(0.8) * (q.seed * 13.7).fract().mul_add(5.0, -2.5)).sin_cos();
                let (dx, dy) = (q.dx * tc - q.dy * ts, q.dx * ts + q.dy * tc);
                let x = at[0] + (q.x * c - q.y * s) * size + (l.dx + lee * fly * 2.6) * stride;
                let y = at[1] + (q.x * s + q.y * c) * size + (l.dy + fly * 1.9 * ((q.seed * 7.3).fract() - 0.4)) * stride;
                let d = add(mul(t.cam.r, dx * c - dy * s), mul(t.cam.u, dx * s + dy * c));
                let (long, wide) = (q.long * unit * left, q.wide * unit * left * (1.0 + 0.5 * fly.min(1.0)));
                // In the air a flat stroke would look like a brick
                let brush = |s: Stroke| if fly > 0.1 { s.with(FILBERT, q.seed) } else { s };
                pile.put(AT_TITLE, brush(Stroke::new(spot.place(&state.cam, x + 0.045 * stride, y - 0.055 * stride), under, d, long, front, wide, q.seed)).tone(-0.35).alpha(0.6));
                pile.put(AT_TITLE - 1000.0, brush(Stroke::new(spot.place(&state.cam, x, y), ink, d, long, front, wide, q.seed)).tone(0.16 + (q.y - 0.05) * 0.3));
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    /// A picture with this title in its sky
    fn world(sky: &str, tree: &str, words: &str, more: &str) -> g_world::World {
        let film = arveni::read(&format!("film \"T\"\nplace hill {{\n  sky: {sky}\n  tree: {tree} on crest\n  otto: octopus left of tree\n}}\nshot a for 6s {{\n  camera: wide on tree, drifts toward otto\n  at 0.5s title: \"{words}\" in sky{more}\n}}\n")).unwrap_or_else(|e| panic!("{}", e[0]));
        g_world::build(film, crate::LOOK.motion)
    }
    /// The place of the title, and how large its letters would be on one line with nothing in the way
    fn spot(world: &g_world::World, voice: text::Voice) -> (text::Line, Spots, f64) {
        let state = world.at(3.0);
        let t = state.title.as_ref().expect("a title");
        let line = text::line(&t.text, voice);
        let one = 1.25 * line.fit(t, 1.25) * t.height;
        (line, Spots::default(), one)
    }
    /// Every line of the title in the picture, blank to blank: left, right, bottom, top
    fn lines(line: &text::Line, spot: &g_render::clay::title::Spot, cam: &Cam) -> Vec<[f64; 4]> {
        let ink: Vec<usize> = (0..line.letters.len()).filter(|i| !line.letters[*i].glyph.outline.is_empty()).collect();
        ink.chunk_by(|a, b| (spot.at[*a][1] - spot.at[*b][1]).abs() < 0.1 * spot.size).map(|row| {
            let (f, l) = (row[0], row[row.len() - 1]);
            let (half, high) = (|i: usize| line.letters[i].glyph.advance * spot.size / 2.0, 0.45 * spot.size);
            let (a, b) = (cam.project(spot.place(cam, spot.at[f][0] - half(f), spot.at[f][1] - high)), cam.project(spot.place(cam, spot.at[l][0] + half(l), spot.at[l][1] + high)));
            [a[0], b[0], a[1], b[1]]
        }).collect()
    }

    #[test]
    fn a_title_keeps_off_leaves_light_and_edges_as_long_as_it_stands() {
        for (sky, tree, words) in [
            ("day", "tree(kind: oak)", "The Visit"), ("day", "tree(kind: birch)", "A Very Long Way Home"), ("day", "tree(kind: pine)", "Hi"),
            ("dusk", "tree", "Finders Keepers"), ("dusk", "tree(age: 200)", "Until Morning"), ("night", "tree(kind: birch)", "The Gift"), ("dusk", "tree(kind: pine)", "Letters to Nobody at All"),
            ("dusk", "tree(age: 120)", "The Remarkable Adventures of a Very Small Octopus Who Lost a Hat and Found a Friend"),
        ] {
            let world = world(sky, tree, words, "");
            for voice in [text::Voice::Serif, text::Voice::Heavy] {
                let (line, mut spots, _) = spot(&world, voice);
                for k in 0..=10 {
                    let state = world.at(1.0 + 0.49 * k as f64);
                    let spot = spots.of(&line, state.title.as_ref().expect("a title"), &world, &state);
                    let light = state.cam.project(mad(state.cam.eye, world.sky().light, 1000.0));
                    let round = 0.065 * state.cam.s;
                    for [a, b, c, d] in lines(&line, spot, &state.cam) {
                        assert!(a > -1.0 && b < 1.0 && d < 1.0, "{words} leaves the picture at {:.1} s", state.t);
                        let hit = state.trees.iter().flat_map(|t| &t.leaves).map(|p| state.cam.project(*p)).filter(|q| q[0] > a && q[0] < b && q[1] > c && q[1] < d).count();
                        assert_eq!(hit, 0, "leaves over {words} at {:.1} s", state.t);
                        let gap = ((light[0] - light[0].clamp(a, b)) * state.cam.aspect).hypot(light[1] - light[1].clamp(c, d));
                        assert!(gap > round || light[2] < 0.0, "{words} is before the light at {:.1} s", state.t);
                        // A cloud is as pale as the letters, they would fade into it
                        let cloudy = world.sky().clouds.iter().flat_map(|c| (0..400).map(move |i| {
                            let (r, turn) = ((i as f64 / 400.0).sqrt(), i as f64 * 2.4);
                            let (az, el) = (c.az + c.w / c.el.cos().max(0.1) * r * turn.cos(), c.el + c.h * r * turn.sin());
                            [az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()]
                        })).map(|d| state.cam.project(mad(state.cam.eye, d, 1000.0))).filter(|q| q[2] > 0.0 && q[0] > a && q[0] < b && q[1] > c && q[1] < d).count();
                        assert_eq!(cloudy, 0, "{words} is before a cloud at {:.1} s", state.t);
                    }
                }
            }
        }
    }

    #[test]
    fn long_titles_are_broken_for_larger_letters_and_short_ones_stay_whole() {
        for (words, broken) in [("Nib's Birthday", true), ("Finders Keepers", true), ("Until Morning", true), ("The Long Way Home", true), ("The Hat", false), ("The Gift", false), ("Goodbye", false)] {
            let world = world("dusk", "tree", words, "");
            for voice in [text::Voice::Serif, text::Voice::Heavy] {
                let (line, mut spots, one) = spot(&world, voice);
                let state = world.at(3.0);
                let t = state.title.as_ref().expect("a title");
                let spot = spots.of(&line, t, &world, &state);
                let em = spot.size * t.height;
                assert_eq!(spot.lines > 1, broken, "{words} has {} lines, em {em:.3}, {one:.3} on one line", spot.lines);
                assert!(em > if broken { 1.3 * one } else { 0.8 * one }, "{words}: em {em:.3}, {one:.3} on one line");
                assert!(em > 0.15, "{words} is small: {em:.3}");
            }
        }
    }

    #[test]
    fn letters_arrive_in_reading_order() {
        for more in ["", ", arrives letter by letter", ", arrives word by word"] {
            let world = world("dusk", "tree", "Finders Keepers", more);
            let (line, mut spots, _) = spot(&world, text::Voice::Serif);
            let state = world.at(3.0);
            let spot = spots.of(&line, state.title.as_ref().expect("a title"), &world, &state);
            assert_eq!(spot.at.len(), line.letters.len());
            // Line under line, and from left to right in each
            for w in spot.at.windows(2) { assert!(w[1][1] < w[0][1] - 0.5 * spot.size || (w[1][1] == w[0][1] && w[1][0] > w[0][0])); }
            for k in 0..60 {
                let s = world.at(0.45 + k as f64 / 24.0);
                let letters = &s.title.as_ref().expect("a title").letters;
                assert!(letters.windows(2).all(|w| w[0].alpha >= w[1].alpha), "{more} at {:.2} s", s.t);
            }
        }
    }
}
