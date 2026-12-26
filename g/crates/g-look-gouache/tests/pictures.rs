//! Draws small pictures of all kinds of scripts. Needs a graphics card.
use g_core::Stage;
use g_render::gpu::Gpu;

const LOOK: &g_render::look::LookInfo = &g_look_gouache::LOOK;

fn film(text: &str) -> arveni::model::Film { arveni::read(text).unwrap_or_else(|p| panic!("{}", p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n"))) }
/// Draw these moments in this order
fn draw(text: &str, size: [u32; 2], times: &[f64]) -> Vec<Vec<u8>> {
    let film = film(text);
    let fps = film.fps as f64;
    let world = g_world::build(film, LOOK.motion);
    let gpu = Gpu::open(size[0], size[1]).expect("a graphics card");
    let mut painter = (LOOK.open)(&gpu, &world).expect("a painter");
    times.iter().map(|t| { let pose = (t * fps).round() as u32; painter.draw(&world.at(pose as f64 / fps), pose).expect("a picture"); gpu.read(painter.output()).expect("pixels") }).collect()
}
/// How bright a picture is on average, and how much that varies
fn light(px: &[u8]) -> (f64, f64) {
    let v: Vec<f64> = px.chunks(4).map(|p| (p[0] as f64 + p[1] as f64 + p[2] as f64) / 3.0).collect();
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    (mean, (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64).sqrt())
}
const GIFT: &str = include_str!("../../../../films/the-gift.arv");

#[test]
fn whatever_was_drawn_before_does_not_matter() {
    let there = draw(GIFT, [320, 180], &[3.0, 8.0, 12.0, 15.0]);
    let back = draw(GIFT, [320, 180], &[15.0, 8.0, 3.0]);
    assert!(there[0] == back[2] && there[1] == back[1] && there[3] == back[0]);
}

#[test]
fn every_time_of_day_and_tree_in_any_shape_of_picture() {
    let mut seen = Vec::new();
    for (sky, kind, size) in [("dawn", "birch", [240, 135]), ("day", "pine", [136, 240]), ("dusk(sun: high)", "oak", [320, 80]), ("night(moon: crescent, stars: none)", "pine", [160, 160])] {
        for far in ["", "far: sea, headlands(3)"] {
            let text = format!("film \"T\" {{ seed: 3 }}\nplace p {{\n sky: {sky}\n {far}\n land: hill(grass: short, flowers: none)\n t: tree(kind: {kind}, age: 200) on crest\n u: tree(kind: birch, age: 10) left of t\n}}\nshot a for 2s {{\n camera: wide on t\n at 0.1s title: \"Œuf & Zoë?\" in sky, arrives word by word\n}}\n");
            let (mean, spread) = light(&draw(&text, size, &[1.5])[0]);
            assert!(mean > 25.0 && mean < 235.0 && spread > 8.0, "{sky} {kind}: {mean:.0} {spread:.0}");
            seen.push(mean);
        }
    }
    assert!(seen[6] < seen[2] - 30.0, "night is darker than day");
}

#[test]
fn a_still_moment_does_not_flicker() {
    // Nothing but a breath of wind: neighbouring frames have to be nearly the same
    let text = "film \"T\" { seed: 3 }\nplace p {\n sky: dusk\n far: sea, headlands(2)\n wind: calm\n t: tree on crest\n o: octopus under t\n}\nshot a for 4s {\n camera: wide on t\n}\n";
    let px = draw(text, [480, 270], &[2.0, 2.0 + 1.0 / 24.0, 2.0 + 2.0 / 24.0, 2.0 + 3.0 / 24.0, 2.0 + 4.0 / 24.0, 2.0 + 5.0 / 24.0]);
    for w in px.windows(2) {
        let jump = w[0].iter().zip(&w[1]).filter(|(a, b)| a.abs_diff(**b) > 40).count() as f64 / w[0].len() as f64;
        assert!(jump < 0.004, "{:.2} % of the picture jumped", jump * 100.0);
    }
}

#[test]
fn a_leaf_in_the_air_is_a_stroke_and_leaves_no_mark_elsewhere() {
    // The low sun of dusk used to draw a dark streak in the grass for every leaf, meters away from it
    let text = "film \"T\" { seed: 3 }\nplace p {\n sky: dusk\n far: sea\n t: tree on crest\n o: octopus under t\n}\nshot a for 6s {\n camera: wide on t\n at 0.5s wind: gust(0.9) for 4s\n}\n";
    let (w, h) = (640, 360);
    let world = g_world::build(film(text), LOOK.motion);
    let gpu = Gpu::open(w, h).expect("a graphics card");
    let mut painter = (LOOK.open)(&gpu, &world).expect("a painter");
    let mut picture = |s: &g_core::State| { painter.draw(s, 0).expect("a picture"); gpu.read(painter.output()).expect("pixels") };
    let mut leaves = 0;
    for t in [2.0, 3.0, 4.0, 5.0] {
        let state = world.at(t);
        let bare = g_core::State { loose: vec![], ..state.clone() };
        let (with, without) = (picture(&state), picture(&bare));
        let near: Vec<[f64; 3]> = state.loose.iter().map(|f| { let q = state.cam.project(f.p); [(q[0] * 0.5 + 0.5) * w as f64, (0.5 - q[1] * 0.5) * h as f64, 1.5 * f.size * state.cam.s / q[2].max(0.1) * h as f64 / 2.0 + 6.0] }).collect();
        leaves += near.len();
        let far = with.chunks(4).zip(without.chunks(4)).enumerate().filter(|(i, (a, b))| {
            let (x, y) = ((*i as u32 % w) as f64, (*i as u32 / w) as f64);
            (0..3).any(|c| a[c].abs_diff(b[c]) > 24) && near.iter().all(|q| (q[0] - x).hypot(q[1] - y) > q[2])
        }).count();
        assert!(far < 4, "{far} pixels changed far from any of {} leaves at {t} s", near.len());
    }
    assert!(leaves > 20, "only {leaves} leaves flew");
}
