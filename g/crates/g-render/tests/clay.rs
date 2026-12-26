//! Draw a made-up world on the real graphics card, keep the pictures, and check what can be checked.
//! One test at a time uses the card: run with --test-threads=1.
mod stage;
use arveni::model::*;
use g_render::{clay, gpu::*, shade::*, solid::*};
use g_core::*;
use stage::Toy;
use std::time::Instant;

fn save(name: &str, w: u32, h: u32, px: &[u8]) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/g");
    std::fs::create_dir_all(dir).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(format!("{dir}/g-render-{name}.png")).unwrap()), w, h);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(px).unwrap();
}
fn size() -> (u32, u32) { if std::env::var("G_FULL").is_ok() { (1920, 1080) } else { (960, 540) } }

/// Average color of a rectangle given in parts of the picture
fn mean(px: &[u8], w: u32, h: u32, r: [f64; 4]) -> V3 {
    let (x0, x1, y0, y1) = ((r[0] * w as f64) as usize, (r[1] * w as f64) as usize, (r[2] * h as f64) as usize, (r[3] * h as f64) as usize);
    let mut s = [0.0; 3];
    for y in y0..y1 { for x in x0..x1 { for k in 0..3 { s[k] += px[(y * w as usize + x) * 4 + k] as f64 / 255.0; } } }
    s.map(|v| v / ((x1 - x0) * (y1 - y0)) as f64)
}

#[test]
fn every_time_of_day() {
    let (w, h) = size();
    let gpu = Gpu::open(w, h).unwrap();
    for (time, name) in [(Time::Dusk, "dusk"), (Time::Dawn, "dawn"), (Time::Day, "day"), (Time::Night, "night")] {
        let toy = Toy::new(time);
        let mut look = (clay::LOOK.open)(&gpu, &toy).unwrap();
        for (t, shot) in [(1.5, "wide"), (5.0, "close")] {
            look.draw(&toy.at(t), 0).unwrap();
            let px = gpu.read(look.output()).unwrap();
            save(&format!("{name}-{shot}"), w, h, &px);
            let all = mean(&px, w, h, [0.0, 1.0, 0.0, 1.0]);
            let light = all[0] * 0.3 + all[1] * 0.59 + all[2] * 0.11;
            assert!(light > if time == Time::Night { 0.16 } else { 0.35 } && light < 0.85, "{name} {shot}: brightness {light}");
            if time == Time::Night { assert!(all[2] > all[0] * 1.2, "night is blue: {all:?}"); }
            assert!(px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 == 0).count() < 50, "no black holes");
        }
    }
}

#[test]
fn same_moment_same_pixels() {
    let gpu = Gpu::open(480, 270).unwrap();
    let toy = Toy::new(Time::Dusk);
    let shoot = |times: &[f64]| { let mut look = (clay::LOOK.open)(&gpu, &toy).unwrap(); for &t in times { look.draw(&toy.at(t), 0).unwrap(); } gpu.read(look.output()).unwrap() };
    // Whatever was drawn before must not matter
    assert!(shoot(&[1.0]) == shoot(&[5.0, 0.2, 1.0]));
}

#[test]
fn a_lost_card_is_an_error() {
    let gpu = Gpu::open(320, 180).unwrap();
    let toy = Toy::new(Time::Day);
    let mut look = (clay::LOOK.open)(&gpu, &toy).unwrap();
    look.draw(&toy.at(1.0), 0).unwrap();
    gpu.device.destroy();
    let result = look.draw(&toy.at(1.1), 0).and_then(|_| gpu.read(look.output()));
    println!("reported: {}", result.expect_err("a lost card must be an error"));
    // And still an error, not a crash, for whoever tries again
    for _ in 0..3 { assert!(look.draw(&toy.at(1.2), 0).and_then(|_| gpu.read(look.output())).is_err()); }
    // Nor does a look opened on it work
    assert!((clay::LOOK.open)(&gpu, &toy).and_then(|mut l| { l.draw(&toy.at(1.0), 0)?; gpu.read(l.output()) }).is_err());
}

/// Turn one of the pass's float textures into bytes
fn look_at(gpu: &Gpu, t: &Tex, expr: &str) -> Vec<u8> {
    let shader = gpu.shader(&format!("{FULLSCREEN}\n@group(0) @binding(0) var t: texture_2d<f32>;\n@fragment fn fs(i: Full) -> @location(0) vec4f {{ let v = textureLoad(t, vec2i(i.pos.xy), 0); return vec4f({expr}); }}"));
    let pipe = gpu.pipeline(Pipe { vs: "full", targets: &[(wgpu::TextureFormat::Rgba8Unorm, None)], ..Pipe::new(&shader) });
    let (bind, out) = (gpu.bind(&pipe, 0, &[Bind::Tex(&t.view)]), gpu.texture(gpu.width, gpu.height, wgpu::TextureFormat::Rgba8Unorm, TexOpts { copy: true, ..Default::default() }));
    let mut enc = gpu.encoder();
    { let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[cleared(&out.view, None, wgpu::Color::BLACK)], ..Default::default() }); p.set_pipeline(&pipe); p.set_bind_group(0, &bind, &[]); p.draw(0..3, 0..1); }
    gpu.queue.submit([enc.finish()]);
    gpu.read(&out).unwrap()
}

#[test]
fn the_world_pass_says_what_is_where() {
    let gpu = Gpu::open(960, 540).unwrap();
    let toy = Toy::new(Time::Dusk);
    let mut pass = WorldPass::new(&gpu, &toy, Palette::of(Time::Dusk), PassOpts::default()).unwrap();
    let s = toy.at(5.0);
    let mut enc = gpu.encoder();
    pass.draw(&mut enc, &s, Show::default()).unwrap();
    gpu.queue.submit([enc.finish()]);
    save("world-pass", 960, 540, &look_at(&gpu, &pass.color, "v.rgb, 1.0"));
    let info = look_at(&gpu, pass.info.as_ref().unwrap(), "v.r * 32.0 / 255.0, v.g, v.b * 256.0 / 255.0, 1.0");
    let at = |p: V3| { let q = s.cam.project(p); let (x, y) = (((q[0] + 1.0) * 480.0) as usize, ((1.0 - q[1]) * 270.0) as usize); &info[(y * 960 + x) * 4..][..3] };
    let pip = &s.actors[0];
    let forehead = at(add(pip.top, add(mul(pip.up, -0.3 * pip.scale), mul(pip.fwd, 0.5 * pip.scale))));
    assert_eq!((forehead[0], forehead[2]), (Mat::Skin as u8 + 1, 1), "skin in pip's own color set");
    assert_eq!(at(pip.eyes[1].c)[0], Mat::Pupil as u8 + 1);
    let crown = at(mad(s.props[0].p, s.props[0].up, 0.15));
    assert_eq!((crown[0], crown[2]), (Mat::Felt as u8 + 1, 2));
    let corner = |x: usize, y: usize| info[(y * 960 + x) * 4];
    assert_eq!(corner(480, 5), 0, "sky");
    assert_eq!(corner(5, 535), Mat::Grass as u8 + 1);
    assert!(info.chunks(4).any(|p| p[0] == Mat::Sea as u8 + 1) && info.chunks(4).any(|p| p[0] == Mat::Headland as u8 + 1) && info.chunks(4).any(|p| p[0] == Mat::Bark as u8 + 1));
}

#[test]
fn the_light_holds_still_and_covers_what_is_seen() {
    for time in [Time::Dawn, Time::Day, Time::Dusk, Time::Night] {
        let toy = Toy::new(time);
        let rig = LightRig::new(toy.sky.light);
        for shot in 0..2 {
            let mut texel = None;
            for i in 0..12 {
                let s = toy.at(shot as f64 * 4.0 + i as f64 * 0.33);
                let l = rig.frame(&toy, &s);
                assert_eq!(*texel.get_or_insert(l.texel), l.texel, "{time:?}: the map must not change size within a shot");
                assert!(l.texel < 0.013, "{time:?} shot {shot}: {} m per pixel is too coarse", l.texel);
                let into = |p: V3| { let m = &l.m; [0, 1, 2].map(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]) };
                for a in &s.actors { for p in a.patches.iter().flat_map(|p| &p.p) {
                    let q = s.cam.project(*p);
                    if q[2] < 0.1 || q[0].abs() > 1.0 || q[1].abs() > 1.0 { continue; }
                    let q = into(*p);
                    assert!(q[0].abs() < 1.0 && q[1].abs() < 1.0 && q[2] > 0.0 && q[2] < 1.0, "{time:?}: someone in the picture is outside the light: {q:?}");
                } }
                // Whole pixels only: the world's origin must land on the same spot within a pixel every time
                let o = into([0.0; 3]);
                for k in 0..2 { let px = o[k] * SHADOW as f64 / 2.0; assert!((px - px.round()).abs() < 1e-4, "{px}"); }
            }
        }
    }
}

#[test]
fn any_number_of_threads_builds_the_same_tree() {
    let toy = Toy::new(Time::Day);
    let (tree, s) = (&toy.trees[0], toy.at(2.0));
    let build = |threads| rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| {
        let wood = Wood::new(tree);
        let (mut bark, mut leaves) = (vec![0.0; wood.floats()], vec![0.0; foliage_floats(tree)]);
        wood.write(&s.trees[0].nodes, 4, &mut bark);
        foliage(tree, &s.trees[0], toy.wind, 4, &mut leaves);
        (bark, leaves)
    });
    let one = build(1);
    assert!(one == build(3) && one == build(16));
    assert!(one.0.iter().chain(&one.1).all(|x| x.is_finite()));
}

#[test]
fn odd_worlds_still_draw() {
    // No trees, no land, no sea, no clouds, nobody, a sun straight overhead, and a title nobody has a font for
    let gpu = Gpu::open(320, 180).unwrap();
    let mut film = stage::film(Time::Day);
    (film.place.sea, film.place.headlands, film.place.sky.clouds, film.place.flowers) = (false, 0, Amount::None, Amount::None);
    let mut toy = Toy::with(film, &[]);
    toy.sky.light = [0.0, 1.0, 0.0];
    let mut s = toy.at(1.0);
    (s.actors, s.props, s.loose) = (vec![], vec![], vec![]);
    if let Some(t) = &mut s.title { t.text = "\u{10ffff} \u{301}W\n".into(); t.letters = t.text.chars().map(|ch| Letter { ch, alpha: 1.0, dx: 0.0, dy: 0.0, rot: 0.0 }).collect(); }
    let mut look = (clay::LOOK.open)(&gpu, &toy).unwrap();
    look.draw(&s, 0).unwrap();
    let px = gpu.read(look.output()).unwrap();
    let all = mean(&px, 320, 180, [0.0, 1.0, 0.0, 1.0]);
    assert!(all.iter().all(|c| *c > 0.2), "{all:?}");
}

#[test]
fn a_heavy_world_does_not_fall_off_a_cliff() {
    // More than 32 MB of moving triangles used to cost 40 ms extra, only to hand them to the card
    let gpu = Gpu::open(320, 180).unwrap();
    let toy = Toy::new(Time::Day);
    let s = toy.at(2.0);
    let time = |triangles: usize| {
        let mut extra = Mesh::default();
        for i in 0..triangles { let x = (i % 300) as f64 * 0.01; extra.tri([x, 9.0, 0.0], [x + 0.01, 9.0, 0.0], [x, 9.01, 0.0], [0.0, 0.0, 1.0], Mesh::code(Mat::Grass, 0), [0.0; 3]); }
        let mut pass = WorldPass::new(&gpu, &toy, Palette::of(Time::Day), PassOpts::default()).unwrap();
        let mut ms: Vec<f64> = (0..9).map(|_| {
            let a = std::time::Instant::now();
            let mut enc = gpu.encoder();
            pass.draw(&mut enc, &s, Show { extra: Some((&extra, 0)), ..Default::default() }).unwrap();
            gpu.queue.submit([enc.finish()]);
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            a.elapsed().as_secs_f64() * 1e3
        }).collect();
        ms.sort_by(f64::total_cmp);
        println!("{:.0} MB: {:.1} ms", pass.mesh.a.len() as f64 * 4e-6, ms[4]);
        ms[4]
    };
    let (small, large) = (time(120_000), time(400_000));
    gpu.check().unwrap();
    assert!(large < small * 3.34 + 20.0, "{small} ms, then {large} ms for 3.3 times as much");
}

#[test]
fn shader_noise_has_no_seams() {
    // Walk over cell borders in tiny steps, near the middle and far out: neighbors must nearly agree
    let gpu = Gpu::open(512, 512).unwrap();
    let out = gpu.texture(512, 512, wgpu::TextureFormat::Rgba8Unorm, TexOpts { copy: true, ..Default::default() });
    let shader = gpu.shader(&[SCENE, FULLSCREEN, "
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let corner = (floor(i.pos.xy / 32.0) - 8.0) * 13.0; let p = corner + (fract(i.pos.xy / 32.0) - 0.5) * 0.02;
  return vec4f(vnoise(p), fbm2(p), hash2(floor(i.pos.xy)), 1.0);
}"].concat());
    let pipe = gpu.pipeline(Pipe { vs: "full", targets: &[(wgpu::TextureFormat::Rgba8Unorm, None)], ..Pipe::new(&shader) });
    let mut enc = gpu.encoder();
    { let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[cleared(&out.view, None, wgpu::Color::BLACK)], ..Default::default() }); p.set_pipeline(&pipe); p.draw(0..3, 0..1); }
    gpu.queue.submit([enc.finish()]);
    gpu.check().unwrap();
    let px = gpu.read(&out).unwrap();
    let at = |x: usize, y: usize, c: usize| px[(y * 512 + x) * 4 + c] as i32;
    let (mut spread, mut sum) = ([255, 0], 0);
    for by in 0..16 { for bx in 0..16 { for c in 0..2 {
        let (mut lo, mut hi) = (255, 0);
        for y in 0..32 { for x in 0..32 { let v = at(bx * 32 + x, by * 32 + y, c); (lo, hi) = (lo.min(v), hi.max(v)); } }
        assert!(hi - lo <= 12, "a jump of {} at corner {bx} {by}", hi - lo);
        spread = [spread[0].min(lo), spread[1].max(hi)];
    } } }
    for y in 0..512 { for x in 0..512 { sum += at(x, y, 2); } }
    assert!(spread[1] - spread[0] > 200, "the noise must still vary: {spread:?}");
    assert!((sum / (512 * 512) - 127).abs() < 3, "and be even: {}", sum / (512 * 512));
}

#[test]
fn a_mistake_in_a_looks_shader_is_an_error() {
    let gpu = Gpu::open(64, 36).unwrap();
    let toy = Toy::new(Time::Day);
    let broken = PassOpts { touch: "fn touch(p: vec3f, n: vec3f, at: vec2f, code: f32) -> vec3f { return thumb(n); }", ..Default::default() };
    let message = WorldPass::new(&gpu, &toy, Palette::of(Time::Day), broken).err().expect("a broken shader must not pass");
    assert!(message.contains("thumb"), "{message}");
}

#[test]
fn speed() {
    let gpu = Gpu::open(1920, 1080).unwrap();
    let toy = Toy::new(Time::Dusk);
    let state = toy.at(1.5);
    let start = Instant::now();
    let mut look = (clay::LOOK.open)(&gpu, &toy).unwrap();
    look.draw(&state, 0).unwrap();
    gpu.read(look.output()).unwrap();
    println!("{}: first frame, with set up: {:.0} ms", gpu.name, start.elapsed().as_secs_f64() * 1e3);
    let states: Vec<State> = (0..20).map(|i| toy.at(1.5 + i as f64 / 24.0)).collect();
    let (mut cpu, mut all) = (Vec::new(), Vec::new());
    for s in &states {
        let start = Instant::now();
        look.draw(s, 0).unwrap();
        cpu.push(start.elapsed().as_secs_f64() * 1e3);
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        all.push(start.elapsed().as_secs_f64() * 1e3);
    }
    for v in [&mut cpu, &mut all] { v.sort_by(f64::total_cmp); }
    println!("1920x1080: {:.1} ms to prepare, {:.1} ms until drawn (median of 20), best {:.1}", cpu[10], all[10], all[0]);
}
