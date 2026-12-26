//! Draws small pictures of all kinds of scripts. Needs a graphics card.
use g_core::Stage;
use g_render::gpu::Gpu;

const LOOK: &g_render::look::LookInfo = &g_look_vector::LOOK;

/// The graphics card is shared with other people's work: one picture at a time
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Draw these moments in this order
fn draw(text: &str, size: [u32; 2], times: &[f64]) -> Vec<Vec<u8>> {
    let film = arveni::read(text).unwrap_or_else(|p| panic!("{}", p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n")));
    let fps = film.fps as f64;
    let world = g_world::build(film, LOOK.motion);
    let _turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let gpu = Gpu::open(size[0], size[1]).expect("a graphics card");
    let mut look = (LOOK.open)(&gpu, &world).expect("the look");
    times.iter().map(|t| { let pose = (t * fps).round() as u32; look.draw(&world.at(pose as f64 / fps), pose).expect("a picture"); gpu.read(look.output()).expect("pixels") }).collect()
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
    let there = draw(GIFT, [320, 180], &[3.0, 8.0, 12.0, 18.0]);
    let back = draw(GIFT, [320, 180], &[18.0, 8.0, 3.0]);
    assert!(there[0] == back[2] && there[1] == back[1] && there[3] == back[0]);
}

#[test]
fn any_number_of_threads_draws_the_same_film() {
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("a thread").install(|| draw(GIFT, [320, 180], &[9.0]));
    assert!(one == draw(GIFT, [320, 180], &[9.0]));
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
fn no_trees_no_creatures_no_title() {
    let (mean, spread) = light(&draw("film \"T\" { seed: 3 }\nplace p {\n h: bowler on crest\n}\nshot a for 1s {\n camera: close on h\n}\n", [160, 90], &[0.0, 0.5])[1]);
    assert!(mean > 25.0 && spread > 5.0);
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
