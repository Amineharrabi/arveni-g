//! Facts and a whole look on the graphics card, checked by reading them back.
use g_core::*;
use g_draw::*;
use g_render::{gpu::*, look::Look, page::Paged};
#[path = "../examples/sketch.rs"]
mod sketch;

const HILL: &str = "film \"A\" { seed: 5 }\nplace p {\n  sky: day(sun: high)\n  far: sea, headlands(2)\n  oak: tree far right of pip\n  pip: octopus on crest\n  hat: bowler on pip\n}\nshot a for 3s {\n  camera: medium on pip\n}";
const PLAIN: &str = "film \"B\" { seed: 5 }\nplace p {\n  land: nothing(color: rose)\n  pip: octopus\n}\nshot a for 3s {\n  camera: medium on pip\n}";
fn world(script: &str) -> g_world::World { g_world::build(arveni::read(script).unwrap_or_else(|p| panic!("{p:?}")), sketch::LOOK.motion) }
fn half(x: u16) -> f64 {
    let (s, e, m) = (if x >> 15 == 1 { -1.0 } else { 1.0 }, (x >> 10 & 31) as i32, (x & 1023) as f64);
    s * if e == 0 { m / 1024.0 * 2f64.powi(-14) } else { (1.0 + m / 1024.0) * 2f64.powi(e - 15) }
}
/// Every pixel of a texture of half floats
fn floats(gpu: &Gpu, t: &Tex) -> Vec<[f64; 4]> { read::<[u16; 4]>(gpu, t).unwrap().into_iter().map(|p| p.map(half)).collect() }

#[test]
fn facts_agree_with_the_world() {
    let world = world(HILL);
    let gpu = Gpu::open(960, 540).unwrap();
    let mut facts = Facts::new(&gpu, &world).unwrap();
    let state = world.at(1.0);
    facts.draw(&state, 0, &Show { discs: false, ..Show::default() }).unwrap();
    let (form, place, who) = (floats(&gpu, &facts.form), floats(&gpu, &facts.place), read::<[u32; 2]>(&gpu, &facts.who).unwrap());
    let view = facts.view;
    let map = facts.map().unwrap();
    let key = world.sky().key;
    let mut checked = 0;
    for (i, p) in state.actors[0].patches.iter().enumerate() { for k in (0..p.p.len()).step_by(7) {
        let q = view.px(p.p[k]);
        // Points in the open, well inside of their patch, that look at us
        if !(q[0] > 1.0 && q[0] < 958.0 && q[1] > 1.0 && q[1] < 538.0) || dot(p.n[k], norm(sub(state.cam.eye, p.p[k]))) < 0.5 { continue; }
        let at = q[1] as usize * 960 + q[0] as usize;
        if who[at][0] != Who::Actor(0).code(i) { continue; }
        assert_eq!(Who::read(who[at][0]), (Who::Actor(0), i));
        assert_eq!(who[at][1], p.mat as u32 + 32 * p.tint as u32);
        let n = [form[at][0], form[at][1], form[at][2]];
        assert!((len(n) - 1.0).abs() < 0.05 && dot(norm(n), p.n[k]) > 0.8, "patch {i}: {n:?} is not {:?}", p.n[k]);
        assert!((form[at][3] - dot(n, key)).abs() < 0.02);
        if let Some((code, far)) = map.at([q[0], q[1]]) { if code == who[at][0] { assert!((far - q[2]).abs() < 0.08 * state.actors[0].scale.max(1.0), "{far} is not {}", q[2]); } }
        checked += 1;
    } }
    assert!(checked > 60, "only {checked} points could be seen");
    // On the ground the place is the world's own, and the sky is nobody
    let ground: Vec<usize> = (0..who.len()).filter(|i| Who::read(who[*i][0]).0 == Who::Ground).step_by(977).collect();
    assert!(ground.len() > 20);
    for i in &ground {
        let p = view.px([place[*i][0], world.height(place[*i][0], place[*i][1]), place[*i][1]]);
        assert!((p[0] - (i % 960) as f64).abs() < 6.0 && (p[1] - (i / 960) as f64).abs() < 6.0, "{p:?} is not {i}");
    }
    assert!(who.iter().any(|w| w[0] == 0) && who.iter().any(|w| matches!(Who::read(w[0]).0, Who::Prop(0))));
    assert!(ground.iter().any(|i| place[*i][3] > 0.9), "somewhere the sun shines");
    assert!((0..who.len()).any(|i| Who::read(who[i][0]).0 == Who::Ground && place[i][3] < 0.1), "and somebody throws a shadow");
}

#[test]
fn what_stands_behind_something_has_no_lines() {
    let world = world(HILL);
    let gpu = Gpu::open(1280, 720).unwrap();
    let mut facts = Facts::new(&gpu, &world).unwrap();
    let state = world.at(1.0);
    let all = Show { discs: false, ..Show::default() };
    facts.draw(&state, 0, &all).unwrap();
    let lines = facts.chains(&state, &all).unwrap();
    let head = lines.iter().filter(|c| c.kind == Kind::Contour && Who::read(c.who).0 == Who::Actor(0)).max_by(|a, b| a.long.total_cmp(&b.long)).unwrap();
    let hat: Vec<P> = state.props[0].patches.iter().flat_map(|p| p.p.iter().map(|q| facts.view.at(*q))).collect();
    let low = hat.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
    // The top of the head is inside the hat
    let [seen, hidden] = [true, false].map(|below| { let v: Vec<f64> = head.spots.iter().filter(|s| if below { s.at[1] > low + 12.0 && s.at[1] < low + 60.0 } else { s.at[1] < low - 12.0 }).map(|s| s.seen).collect(); (v.len(), v.iter().sum::<f64>() / v.len().max(1) as f64) });
    assert!(seen.0 > 5 && seen.1 > 0.8, "{seen:?}");
    assert!(hidden.0 == 0 || hidden.1 < 0.1, "{hidden:?}");
    // The same moment gives the same lines, whatever was drawn in between
    facts.draw(&world.at(2.5), 1, &all).unwrap();
    facts.draw(&state, 0, &all).unwrap();
    let again = facts.chains(&state, &all).unwrap();
    assert_eq!(lines.iter().map(|c| (c.id, c.spots.len())).collect::<Vec<_>>(), again.iter().map(|c| (c.id, c.spots.len())).collect::<Vec<_>>());
    let mut ids: Vec<u64> = lines.iter().map(|c| c.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), lines.len(), "two lines share a number");
}

#[test]
fn a_plain_place_has_shadows_only_close_under_bodies() {
    let world = world(PLAIN);
    let gpu = Gpu::open(640, 360).unwrap();
    let mut facts = Facts::new(&gpu, &world).unwrap();
    let state = world.at(1.0);
    facts.draw(&state, 0, &Show::default()).unwrap();
    let (place, who) = (floats(&gpu, &facts.place), read::<[u32; 2]>(&gpu, &facts.who).unwrap());
    let root = state.actors[0].root;
    let dark: Vec<f64> = (0..who.len()).filter(|i| Who::read(who[*i][0]).0 == Who::Ground && place[*i][3] < 0.5).map(|i| (place[i][0] - root[0]).hypot(place[i][1] - root[2])).collect();
    assert!(dark.len() > 100, "{} dark pixels", dark.len());
    assert!(dark.iter().all(|d| *d < 4.0 * state.actors[0].scale), "a shadow {:.1} m away", dark.iter().fold(0.0, |a: f64, b| a.max(*b)));
    assert!(!who.iter().any(|w| matches!(Who::read(w[0]).0, Who::Land(_))));
}

#[test]
fn a_thin_thing_throws_an_unbroken_shadow_close_under_it() {
    // Somebody far away must not make it coarser
    let world = world("film \"C\" { seed: 5 }\nmake thing {\n  foot: ball(size: 0.1)\n  arm: bar(long: 1, thick: 0.016, lean: 80) on top of foot\n}\nplace p {\n  land: nothing(color: rose)\n  a: thing\n  b: octopus far left of a\n  c: octopus far left of b\n}\nshot s for 2s {\n  camera: medium on a\n}");
    let gpu = Gpu::open(960, 540).unwrap();
    let mut facts = Facts::new(&gpu, &world).unwrap();
    let state = world.at(1.0);
    facts.draw(&state, 0, &Show::default()).unwrap();
    let (place, who, sun) = (floats(&gpu, &facts.place), read::<[u32; 2]>(&gpu, &facts.who).unwrap(), world.shadows());
    let arm = &state.actors[0].patches[1];
    let end = |j: usize| mul((0..arm.nu - 1).fold([0.0; 3], |s, i| add(s, arm.p[j * arm.nu + i])), 1.0 / (arm.nu - 1) as f64);
    let (a, b) = (end(0), end(arm.nv - 1));
    let (mut dark, mut wrong) = (0, 0);
    for i in (0..who.len()).filter(|i| Who::read(who[*i][0]).0 == Who::Ground) {
        // Where the way to the sun passes the middle of the arm
        let q = [place[i][0], world.height(place[i][0], place[i][1]), place[i][1]];
        let (d, w) = (sub(b, a), sub(a, q));
        let (n, dd) = (cross(d, sun), dot(d, d));
        let k = (dot(w, sun) * dot(d, sun) - dot(w, d)) / (dd - dot(d, sun).powi(2));
        let reach = dot(add(w, mul(d, k)), sun);
        if !(0.2..0.95).contains(&k) || !(0.05..0.5).contains(&reach) { continue; }
        if dot(w, norm(n)).abs() < 0.003 { dark += 1; wrong += (place[i][3] > 0.5) as usize; }
    }
    assert!(dark > 200 && wrong * 50 < dark, "{wrong} of {dark} pixels in its shadow are lit");
}

#[test]
fn the_same_moment_gives_the_same_picture() {
    let world = world(HILL);
    let gpu = Gpu::open(640, 360).unwrap();
    let mut look = sketch::LOOK.start(&gpu, &world).unwrap();
    let mut shoot = |t: f64| { look.draw(&world.at(t), (t * 12.0) as u32).unwrap(); gpu.read(look.output()).unwrap() };
    let first = shoot(1.0);
    shoot(2.0);
    assert!(first == shoot(1.0), "a still is not the frame of its film");
    // Dark lines on light paper, and most of it is paper
    let dark = first.chunks_exact(4).filter(|p| p[0] < 90 && p[1] < 90 && p[2] < 90).count() as f64 / (640.0 * 360.0);
    assert!(dark > 0.004 && dark < 0.12, "{dark}");
}

#[test]
fn every_film_gives_lines_that_can_be_drawn() {
    let films = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../films");
    let mut files: Vec<_> = [films.clone(), films.join("first-authors")].iter().flat_map(|d| std::fs::read_dir(d).unwrap()).map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "arv")).collect();
    files.sort();
    assert!(files.len() > 5);
    let gpu = Gpu::open(320, 180).unwrap();
    for f in files {
        // Some first scripts are kept because they are wrong
        let Ok(film) = arveni::read(&std::fs::read_to_string(&f).unwrap()) else { continue };
        let world = g_world::build(film, sketch::LOOK.motion);
        let mut look = sketch::LOOK.start(&gpu, &world).unwrap();
        let mut facts = Facts::new(&gpu, &world).unwrap();
        for part in [0.02, 0.3, 0.55, 0.9] {
            let state = world.at(part * world.film().dur);
            look.draw(&state, 0).unwrap_or_else(|e| panic!("{f:?}: {e}"));
            let show = Show { crown: Crown::Lobes, limbs: 40, ..Show::default() };
            facts.draw(&state, 0, &show).unwrap();
            for c in facts.chains(&state, &show).unwrap() { for s in &c.spots {
                assert!(s.at.iter().chain(&s.p).chain(&s.n).chain(&[s.z, s.r, s.seen, s.near]).all(|x| x.is_finite()), "{f:?}: {s:?}");
                assert!((0.0..=1.0).contains(&s.seen));
            } }
        }
    }
}

/// Tells what it was given
struct Ear { said: std::rc::Rc<std::cell::RefCell<Vec<(V3, V3)>>>, out: Canvas }
impl Look for Ear {
    fn draw(&mut self, state: &State, _: u32) -> Res<()> { if let Some(p) = &state.page { self.said.borrow_mut().push((p.color, p.real)); } Ok(()) }
    fn output(&self) -> &Tex { &self.out.tex }
}
#[test]
fn a_page_tells_its_real_color_both_times() {
    let world = world(HILL);
    let gpu = Gpu::open(64, 36).unwrap();
    let said = std::rc::Rc::default();
    let mut page = Paged::new(&gpu, Box::new(Ear { said: std::rc::Rc::clone(&said), out: Canvas::output(&gpu) }), [1920, 1080]).unwrap();
    let real = [0.1, 0.2, 0.3];
    page.draw(&State { page: Some(Sheet { color: real, ..Sheet::default() }), ..world.at(0.5) }, 0).unwrap();
    assert_eq!(*said.borrow(), [([1.0; 3], real), ([0.0; 3], real)]);
}

#[test]
fn paint_gets_softer_and_stays_where_it_is() {
    let world = world(PLAIN);
    let gpu = Gpu::open(256, 256).unwrap();
    let mut facts = Facts::new(&gpu, &world).unwrap();
    facts.aim(&world.at(0.0), 0);
    let mut pair = Pair::new(&gpu, 256, 256, wgpu::TextureFormat::Rgba16Float);
    let dot = facts.step(Shape::Full, "@fragment fn fs(i: Full) -> @location(0) vec4f { return vec4f(f32(distance(i.pos.xy, vec2f(100.0, 140.0)) < 20.0)); }", pair.now(), None, &[]);
    let soft = pair.blur(&facts, 30.0, "1.0");
    let mut enc = gpu.encoder();
    dot.fill(&mut pair.now().begin(&mut enc, Some([0.0; 4])));
    gpu.queue.submit([enc.finish()]);
    let sum = |p: &Pair| floats(&gpu, &p.now().tex).iter().enumerate().fold([0.0; 4], |s, (i, v)| [s[0] + v[0], s[1] + v[0] * (i % 256) as f64, s[2] + v[0] * (i / 256) as f64, s[3].max(v[0])]);
    let before = sum(&pair);
    let mut enc = gpu.encoder();
    for s in &soft { pair.run(&mut enc, s); }
    gpu.queue.submit([enc.finish()]);
    gpu.check().unwrap();
    let after = sum(&pair);
    assert!((after[0] / before[0] - 1.0).abs() < 0.02, "nothing is lost");
    for k in [1, 2] { assert!((after[k] / after[0] - before[k] / before[0]).abs() < 0.5, "and it didn't move"); }
    assert_eq!(before[3], 1.0);
    // The radius is one at 1080 lines, so 7 pixels here: the middle of the dot stays full
    assert!(after[3] > 0.95);
}
