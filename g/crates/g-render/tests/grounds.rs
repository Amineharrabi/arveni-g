//! The grounds as clay shows them: "nothing" is one color, level ground has bands, the light from behind leaves faces readable,
//! and what Rust says about fog, ripples, shores and dark bands is what the graphics card does.
//! One test at a time uses the card: run with --test-threads=1.
use g_core::*;
use g_render::{clay, gpu::*, shade::*, solid::*};
use g_world::{build, World};

const W: usize = 480;
const H: usize = 270;
fn world(land: &str, air: &str, camera: &str) -> World {
    let script = format!("film \"T\" {{ seed: 5 }}\nplace p {{\n{air}  land: {land}\n  pip: octopus\n  dot: octopus(size: small, skin: teal) left of pip\n}}\nshot a for 3s {{ camera: {camera} on pip }}\n");
    build(arveni::read(&script).unwrap_or_else(|e| panic!("{script}\n{e:?}")), Motion::default())
}
/// Lightness as an eye sees it, 0 to 1, of every pixel
fn draw(gpu: &Gpu, w: &World) -> (State, Vec<u8>, Vec<f64>) {
    let mut look = (clay::LOOK.open)(gpu, w).unwrap();
    let s = w.at(1.0);
    look.draw(&s, 0).unwrap();
    let px = gpu.read(look.output()).unwrap();
    let line = |x: u8| { let x = x as f64 / 255.0; if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } };
    let light = px.chunks(4).map(|p| {
        let c = [line(p[0]), line(p[1]), line(p[2])];
        let m = |a: V3| dot(a, c).cbrt();
        0.2104542553 * m([0.4122214708, 0.5363325363, 0.0514459929]) + 0.793617785 * m([0.2119034982, 0.6806995451, 0.1073969566]) - 0.0040720468 * m([0.0883024619, 0.2817188376, 0.6299787005])
    }).collect();
    (s, px, light)
}
fn part(mut v: Vec<f64>, k: f64) -> f64 { v.sort_by(f64::total_cmp); v[((v.len() - 1) as f64 * k) as usize] }

#[test]
fn nothing_is_one_color_but_for_the_shadows_close_to_bodies() {
    let gpu = Gpu::open(W as u32, H as u32).unwrap();
    for (land, color) in [("nothing", [243, 234, 216]), ("nothing(color: moss)", [91, 107, 53])] { for camera in ["wide", "medium", "close"] {
        let (s, px, _) = draw(&gpu, &world(land, "", camera));
        // What lies within .6 m of a body may be darker
        let near: Vec<(f64, f64, f64)> = s.actors.iter().flat_map(|a| a.patches.iter().flat_map(|p| p.p.iter().step_by(5))).map(|p| { let c = s.cam.project(*p); ((c[0] + 1.0) * W as f64 / 2.0, (1.0 - c[1]) * H as f64 / 2.0, 0.65 * s.cam.s * H as f64 / 2.0 / c[2] + 2.0) }).collect();
        let (mut free, mut dark) = (0, 0);
        for y in 0..H { for x in 0..W {
            let p = &px[(y * W + x) * 4..][..3];
            if near.iter().any(|n| (n.0 - x as f64).hypot(n.1 - y as f64) < n.2) { dark += (p != color && p.iter().zip(color).all(|(a, b)| *a <= b as u8)) as usize; continue; }
            free += 1;
            assert!(p == color, "{land}, {camera}: {p:?} at {x} {y}");
        } }
        assert!(free > W * H / 8, "{camera}: only {free} pixels to look at");
        assert!(dark > 100, "{camera}: no shadow under anybody");
    } }
}

const HOURS: [&str; 4] = ["dawn", "day", "dusk", "night"];
const SOILS: [&str; 8] = ["flat", "flat(of: sand)", "flat(of: snow)", "dunes", "dunes(of: snow)", "hill", "hill(of: sand)", "hill(of: snow)"];

#[test]
#[ignore = "open: the clay table is still too even, see language/NEXT.md"]
fn level_ground_has_two_bands_of_lightness() {
    let gpu = Gpu::open(W as u32, H as u32).unwrap();
    for land in &SOILS[..3] { for hour in HOURS { for behind in [false, true] {
        let air = format!("  sky: {hour}{}\n", if !behind { "" } else if hour == "night" { "(moon: behind)" } else { "(sun: behind)" });
        let (s, _, light) = draw(&gpu, &world(land, &air, "medium"));
        // Down the right edge of the picture, from just below the horizon to where shadows may lie
        let top = ((1.0 - s.cam.project(add(s.cam.eye, mul(norm([s.cam.f[0], 0.0, s.cam.f[2]]), 1000.0)))[1]) * H as f64 / 2.0) as usize;
        let rows: Vec<f64> = (top + 8..(top + 100).min(H)).map(|y| part(light[y * W + W * 92 / 100..(y + 1) * W].to_vec(), 0.5)).collect();
        let (low, high) = (part(rows.clone(), 0.08), part(rows, 0.92));
        assert!(high - low >= 0.12, "{land}, {hour}, behind {behind}: {low:.2} to {high:.2}");
    } } }
}

#[test]
#[ignore = "open: at night the clay table is lighter than its sky, see language/NEXT.md"]
fn with_the_light_behind_the_sky_is_lightest_and_eyes_can_be_read() {
    let gpu = Gpu::open(W as u32, H as u32).unwrap();
    for land in SOILS { for hour in HOURS { for fog in [0.0, 0.6] {
        let air = format!("  sky: {hour}({}: behind)\n  air: fog({fog})\n", if hour == "night" { "moon" } else { "sun" });
        let (s, _, light) = draw(&gpu, &world(land, &air, "medium"));
        let sky = part(light[..W * H / 6].to_vec(), 0.7);
        let ground = part((H * 3 / 4..H).flat_map(|y| light[y * W..y * W + W / 10].iter().chain(&light[y * W + W * 9 / 10..(y + 1) * W]).copied()).collect(), 0.9);
        assert!(sky > ground, "{land}, {hour}, fog {fog}: sky {sky:.2}, ground {ground:.2}");
        for e in &s.actors[0].eyes {
            let c = s.cam.project(e.c);
            let (x, y, r) = ((c[0] + 1.0) * W as f64 / 2.0, (1.0 - c[1]) * H as f64 / 2.0, e.r * s.cam.s * H as f64 / 2.0 / c[2]);
            let eye = (0..W * H).filter(|i| ((i % W) as f64 - x).hypot((i / W) as f64 - y) < 0.95 * r).map(|i| light[i]).collect();
            let white = part(eye, 0.85);
            assert!(white > 0.45, "{land}, {hour}, fog {fog}: the white of an eye is only {white:.2}");
        }
    } } }
}

#[test]
fn nobody_sees_where_the_ground_ends() {
    for land in &SOILS[..5] {
        let w = world(land, "", "wide");
        let p = &w.hill().p;
        let edge = |q: &&V3| q[0] < -45.9 || q[0] > 45.9 || q[2] < -26.4;
        assert!(p.iter().filter(edge).count() > 100);
        // In front it ends behind every camera
        assert!(p.iter().filter(edge).all(|q| dissolve(&w, *q) > 0.95), "{land}");
        assert!(p.iter().filter(|q| q[0].abs() < 30.0 && q[2] > -19.0).all(|q| dissolve(&w, *q) == 0.0), "{land}");
    }
    let hill = world("hill", "", "wide");
    assert!(hill.hill().p.iter().all(|q| dissolve(&hill, *q) == 0.0));
}

/// Run a piece of WGSL over a picture. It gets `u` and `v` from 0 to 1 and returns up to three numbers from 0 to 1.
fn run(gpu: &Gpu, w: &World, code: &str) -> Vec<V3> {
    let mut pass = WorldPass::new(gpu, w, Palette::here(w), PassOpts::default()).unwrap();
    let mut enc = gpu.encoder();
    pass.draw(&mut enc, &w.at(1.0), Show::default()).unwrap();
    let shader = gpu.shader(&format!("{SCENE}{SKY}{FULLSCREEN}\n@fragment fn fs(i: Full) -> @location(0) vec4f {{ let u = i.pos.x / {W}.0; let v = i.pos.y / {H}.0; {code} }}"));
    let pipe = gpu.pipeline(Pipe { vs: "full", targets: &[(wgpu::TextureFormat::Rgba8Unorm, None)], ..Pipe::new(&shader) });
    let bind = gpu.bind(&pipe, 0, &[Bind::Buffer(&pass.scene)]);
    let out = gpu.texture(W as u32, H as u32, wgpu::TextureFormat::Rgba8Unorm, TexOpts { copy: true, ..Default::default() });
    { let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[cleared(&out.view, None, wgpu::Color::BLACK)], ..Default::default() }); p.set_pipeline(&pipe); p.set_bind_group(0, &bind, &[]); p.draw(0..3, 0..1); }
    gpu.queue.submit([enc.finish()]);
    gpu.read(&out).unwrap().chunks(4).map(|p| [0, 1, 2].map(|k| p[k] as f64 / 255.0)).collect()
}

#[test]
fn the_card_and_rust_agree_on_fog_ripples_shores_and_dark_bands() {
    let gpu = Gpu::open(W as u32, H as u32).unwrap();
    for land in ["dunes", "flat(of: snow)"] {
        let w = world(land, "  sky: dusk\n  far: sea\n", "wide");
        let got = run(&gpu, &w, "let p = vec3f(u * 60.0 - 30.0, 0.0, v * 40.0 - 25.0); return vec4f(fog(u, 5.0, v * 60.0), fract(ripplePhase(p)), -shore(u * 400.0 - 200.0) / 50.0, 1.0);");
        let r = w.ripples().unwrap();
        for y in (0..H).step_by(3) { for x in (0..W).step_by(3) {
            let (u, v) = ((x as f64 + 0.5) / W as f64, (y as f64 + 0.5) / H as f64);
            let [f, k, s] = got[y * W + x];
            assert!((f - fog(u, 5.0, v * 60.0)).abs() < 0.004, "fog({u:.2}) at {:.1} m: {f:.3}", v * 60.0);
            let off = (k - r.phase(u * 60.0 - 30.0, v * 40.0 - 25.0)).rem_euclid(1.0);
            assert!(off.min(1.0 - off) < 0.01, "ripples on {land}: {off:.3} apart");
            assert!((s + w.shore(u * 400.0 - 200.0).unwrap() / 50.0).abs() < 0.004, "the shore is {s:.3}");
        } }
        if land == "dunes" { continue; } // there it is the slope that is dark, not the place
        for (i, [dark, ..]) in run(&gpu, &w, "return vec4f(dark(vec3f(u * 60.0 - 30.0, 0.0, v * 220.0 - 210.0), vec3f(0.0, 1.0, 0.0)));").into_iter().enumerate() {
            let (x, z) = (((i % W) as f64 + 0.5) / W as f64 * 60.0 - 30.0, ((i / W) as f64 + 0.5) / H as f64 * 220.0 - 210.0);
            assert!((dark - w.dark(x, z)).abs() < 0.005, "the ground at {x:.1} {z:.1} is {dark:.2} dark, not {:.2}", w.dark(x, z));
        }
    }
}

#[test]
fn sand_and_snow_lie_against_trunks_and_grass_stands_there() {
    let around = |land: &str| {
        let script = format!("film \"T\" {{ seed: 5 }}\nplace p {{\n  land: {land}\n  oak: tree(age: 90) on crest\n  pip: octopus left of oak\n}}\nshot a for 3s {{ camera: wide on pip }}\n");
        let w = build(arveni::read(&script).unwrap_or_else(|e| panic!("{script}\n{e:?}")), Motion::default());
        let mut m = Mesh::default();
        drifts(&w, &mut m);
        let high = m.a.chunks_exact(STRIDE).map(|v| v[1] as f64 - w.height(v[0] as f64, v[2] as f64)).fold(0.0, f64::max);
        let t = &w.trees()[0];
        let least = (0..24).map(|i| { let (s, c) = (i as f64 / 24.0 * TAU).sin_cos(); w.grows(t.base[0] + 2.0 * t.trunk_r * c, t.base[2] + 2.0 * t.trunk_r * s) }).fold(1.0, f64::min);
        (high, least)
    };
    for land in ["flat(of: sand)", "dunes", "hill(of: snow)"] { let (high, grass) = around(land); assert!((0.08..0.35).contains(&high) && grass == 0.0, "{land}: {high:.2} {grass:.2}"); }
    for land in ["flat", "hill"] { let (high, grass) = around(land); assert!(high == 0.0 && grass >= 0.49, "{land}: {high:.2} {grass:.2}"); }
    assert_eq!(around("nothing"), (0.0, 0.0));
}
