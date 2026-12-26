//! Draws small pictures of all kinds of scripts. Needs a graphics card.
use g_core::Stage;
use g_render::gpu::Gpu;

const LOOK: &g_render::look::LookInfo = &g_look_shadow::LOOK;

/// The graphics card is shared with other people's work: one picture at a time
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Draw these moments in this order
fn draw(text: &str, size: [u32; 2], times: &[f64]) -> Vec<Vec<u8>> {
    let film = arveni::read(text).unwrap_or_else(|p| panic!("{}\n{text}", p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n")));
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
/// How much of a picture is clearly different from another one
fn changed(a: &[u8], b: &[u8]) -> f64 { a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| (0..3).any(|i| p[i].abs_diff(q[i]) > 40)).count() as f64 / (a.len() / 4) as f64 }
const GIFT: &str = include_str!("../../../../films/the-gift.arv");
const CUB: &str = "make cub {\n body: blob(long: 0.8, tall: 0.7, wide: 0.7, color: coral)\n legs: limb(long: 0.3, thick: 0.12, count: 4) under body\n eyes: eyes(kind: tall) on front of body\n mouth: mouth(kind: grin) on front of body\n}\n";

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
fn every_ground_and_hour_with_every_camera() {
    let grounds = ["hill(of: grass)", "hill(of: snow)", "flat(of: grass)", "flat(of: sand)", "dunes(of: sand)", "dunes(of: snow)", "nothing(color: plum)"];
    let cameras = ["wide", "medium", "close", "low", "over b", "side", "tiny", "long"];
    let mut means = [0.0; 4];
    for (i, sky) in ["day(sun: low)", "dawn", "dusk(sun: behind)", "night"].into_iter().enumerate() {
        for (j, land) in grounds.into_iter().enumerate() {
            // Every camera sees every hour and every ground at least once
            let picked: Vec<&str> = (0..2).map(|n| cameras[(i * 3 + j + n * 4) % 8]).map(|c| if j == 6 && c == "long" { "close" } else { c }).collect();
            let (air, tree) = (if j % 3 == 1 { " air: fog(0.7)\n" } else { "" }, if j == 6 { "" } else { " t: tree(kind: oak) left of a\n" });
            let sky = if j == 6 { String::new() } else { format!(" sky: {sky}\n") };
            let shots: String = picked.iter().enumerate().map(|(n, c)| format!("shot s{n} for 1s {{\n camera: {c} on a\n}}\n")).collect();
            let text = format!("film \"T\" {{ seed: 3 }}\n{CUB}place p {{\n{sky} land: {land}\n{air} a: cub on crest\n b: cub right of a\n{tree}}}\n{shots}");
            for (px, camera) in draw(&text, [240, 135], &[0.5, 1.5]).iter().zip(&picked) {
                let (mean, spread) = light(px);
                assert!(mean > 18.0 && mean < 240.0 && spread > 6.0, "{sky}{land}, {camera}: {mean:.0} {spread:.0}");
                if j < 6 { means[i] += mean / 12.0; }
            }
        }
    }
    assert!(means[3] < means[0] - 15.0, "night is darker than day: {means:?}");
}

#[test]
fn a_title_in_any_shape_of_picture() {
    for (sky, kind, size) in [("dawn", "birch", [240, 135]), ("day", "pine", [136, 240]), ("night(moon: crescent)", "oak", [320, 80])] {
        let scene = |title: &str| format!("film \"T\" {{ seed: 3 }}\nplace p {{\n sky: {sky}\n far: sea, headlands(3)\n t: tree(kind: {kind}, age: 200) on crest\n}}\nshot a for 3s {{\n camera: wide on t\n{title}}}\n");
        let (with, without) = (draw(&scene(" at 0.1s title: \"Œuf & Zoë?\" in sky, arrives word by word\n"), size, &[2.5]), draw(&scene(""), size, &[2.5]));
        assert!(changed(&with[0], &without[0]) > 0.01, "{sky}: no title to be seen");
    }
}

#[test]
fn the_only_gradient_is_that_of_the_lamp() {
    for (sky, least) in [("day(clouds: none)", 0.35), ("dawn(clouds: none)", 0.28), ("dusk(clouds: none)", 0.16), ("night(stars: none, clouds: none)", 0.16)] {
        let px = &draw(&format!("film \"T\" {{ seed: 3 }}\nplace p {{\n sky: {sky}\n land: flat\n t: tree on crest\n}}\nshot a for 1s {{\n camera: wide on t\n}}\n"), [320, 180], &[0.5])[0];
        let patch = |x: usize| (0..8).flat_map(|b| (0..8).map(move |a| (b * 320 + x + a) * 4)).map(|i| px[i] as f64 + px[i + 1] as f64 + px[i + 2] as f64).sum::<f64>() / 64.0;
        // The upper corner that is further from the lamp, against the brightest place of the upper edge
        let (corner, most) = (patch(4).min(patch(308)), (0..39).map(|i| patch(i * 8)).fold(0.0, f64::max));
        assert!(corner < 0.8 * most && corner > least * most, "{sky}: {:.2}", corner / most);
    }
}

#[test]
fn on_a_page_there_are_bodies_and_the_color_of_the_page() {
    for (page, back) in [("#F6F1E7", [246, 241, 231]), ("#14171F", [20, 23, 31])] {
        let text = format!("film \"T\" {{ seed: 3 }}\n{CUB}make post {{\n foot: disc(size: 0.4, thick: 0.05, of: metal, color: #14171F)\n stem: bar(long: 0.8, thick: 0.06, of: wood) on top of foot\n}}\nplace p {{\n page: page(color: {page})\n a: cub in left half\n b: post in right half\n}}\nshot a for 1s {{\n shows: a, b\n}}\n");
        let px = &draw(&text, [320, 180], &[0.5])[0];
        let bare = |x: usize, y: usize| { let i = (y * 320 + x) * 4; (0..3).all(|c| px[i + c].abs_diff(back[c]) <= 1) };
        assert!([(1, 1), (318, 1), (1, 178), (318, 178), (160, 90)].iter().all(|(x, y)| bare(*x, *y)), "{page}");
        for half in [0, 160] {
            let far = (0..180).flat_map(|y| (half..half + 160).map(move |x| (y * 320 + x) * 4)).filter(|i| (0..3).any(|c| px[i + c].abs_diff(back[c]) > 60)).count();
            assert!(far > 250, "{page}: only {far} pixels of a body");
        }
    }
}

#[test]
fn every_eye_shows_every_act_in_a_face_of_sixty_pixels() {
    for kinds in [["bead", "tall", "wedge"], ["slit", "level", "heavy"], ["line", "almond", "hollow"]] {
        let make: String = kinds.iter().map(|k| format!("make {k}er {{\n body: blob(long: 0.8, tall: 0.8, wide: 0.8, color: teal)\n eyes: eyes(kind: {k}) on front of body\n}}\n")).collect();
        let place = format!(" b: {}er on crest\n a: {}er left of b\n c: {}er right of b\n", kinds[1], kinds[0], kinds[2]);
        let acts: String = [(1, "smiles"), (3, "startled"), (5, "dozes")].iter().flat_map(|(t, act)| ["a", "b", "c"].map(|n| format!(" at {t}s {n}: {act}\n"))).collect();
        let text = format!("film \"T\" {{ seed: 3 }}\n{make}place p {{\n land: nothing(color: cream)\n{place}}}\nshot s for 8s {{\n camera: medium on b, holds still\n{acts}}}\n");
        let px = draw(&text, [480, 270], &[0.5, 2.0, 3.3, 7.5]);
        for (i, a) in px.iter().enumerate() { for (j, b) in px.iter().enumerate().skip(i + 1) { assert!(changed(a, b) > 0.0012, "{kinds:?}: acts {i} and {j} look the same, {:.4}", changed(a, b)); } }
    }
}

#[test]
fn a_thin_bar_far_away_is_still_there() {
    let text = "film \"T\" { seed: 3 }\nmake post {\n stem: bar(long: 3, thick: 0.02, of: metal)\n}\nplace p {\n land: nothing(color: cream)\n a: post on crest\n}\nshot a for 1s {\n camera: tiny on a\n}\n";
    let px = &draw(text, [960, 540], &[0.5])[0];
    let rows = (0..540).filter(|y| (0..960).any(|x| { let i = (y * 960 + x) * 4; px[i] < 110 })).count();
    assert!(rows > 20, "{rows} rows of a bar");
}

#[test]
fn a_still_moment_does_not_flicker() {
    // Nothing but a breath of wind: neighbouring frames have to be nearly the same
    let text = "film \"T\" { seed: 3 }\nplace p {\n sky: dusk\n far: sea, headlands(2)\n wind: calm\n t: tree on crest\n o: octopus under t\n}\nshot a for 4s {\n camera: wide on t\n}\n";
    let times: Vec<f64> = (0..6).map(|i| 2.0 + i as f64 / 24.0).collect();
    for w in draw(text, [480, 270], &times).windows(2) {
        let jump = changed(&w[0], &w[1]);
        assert!(jump < 0.004, "{:.2} % of the picture jumped", jump * 100.0);
        assert!((light(&w[0]).0 - light(&w[1]).0).abs() < 2.0, "the lamp breathes, it does not blink");
    }
}

#[test]
#[ignore = "takes the whole card for a while. Run it alone, with --release -- --ignored --nocapture"]
fn how_long_a_drawing_takes_at_full_size() {
    for (name, text, times) in [("the-gift", GIFT, [2.5, 8.0, 14.0]), ("early-bird", include_str!("../../../../films/early-bird.arv"), [2.0, 6.0, 10.0]), ("the-flying-bicycle", include_str!("../../../../films/the-flying-bicycle.arv"), [2.0, 7.0, 14.0])] {
        let world = g_world::build(arveni::read(text).expect("a film"), LOOK.motion);
        let _turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let gpu = Gpu::open(1920, 1080).expect("a graphics card");
        let mut look = (LOOK.open)(&gpu, &world).expect("the look");
        for t in times {
            let state = world.at(t);
            let took: Vec<u128> = (0..4).map(|_| { let start = std::time::Instant::now(); look.draw(&state, (t * 24.0) as u32).expect("a picture"); gpu.read(look.output()).expect("pixels"); start.elapsed().as_millis() }).collect();
            println!("{name} {t}: {} ms for the first frame of a shot, then {:?}", took[0], &took[1..]);
        }
    }
}
