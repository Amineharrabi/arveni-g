//! Look at the tools themselves: every buffer of facts and all chains of one moment, as pictures.
//! cargo run --release -p g-draw --example see -- FILM.arv SECONDS FOLDER [SCALE] [lobes]
use g_core::*;
use g_draw::*;
use g_render::gpu::*;
use std::{fs::File, path::Path, time::Instant};

const SHOW: &str = "
const WHAT = 0;
fn hue(h: f32) -> vec3f { return clamp(abs(fract(h + vec3f(0.0, 0.667, 0.333)) * 6.0 - 3.0) - 1.0, vec3f(0.0), vec3f(1.0)); }
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = i.pos.xy; let form = formAt(p); let place = placeAt(p); let who = whoAt(p); var c = vec3f(0.08);
  if (kindOf(who) == NOBODY) { return vec4f(c, 1.0); }
  if (WHAT == 0) { c = form.xyz * 0.5 + 0.5; }
  if (WHAT == 1) { c = vec3f(form.w * 0.5 + 0.5); }
  if (WHAT == 2) { let q = fract(place.xy * 10.0); c = vec3f(step(0.9, q.x), step(0.9, q.y), 0.3); if (kindOf(who) <= LAND) { let g = fract(place.xy); c = vec3f(step(0.95, g.x), step(0.95, g.y), 0.2); } }
  if (WHAT == 3) { c = hue(place.z / 3.14159); }
  if (WHAT == 4) { c = vec3f(0.25 + 0.75 * place.w); }
  if (WHAT == 5) { c = hue(f32(who.x % 97u) * 0.137 + f32(indexOf(who)) * 0.31) * (0.45 + 0.1 * f32(kindOf(who) % 6u)); }
  if (WHAT == 6) { c = hue(f32(matOf(who)) * 0.173) * (0.5 + 0.5 * f32(tintOf(who) % 4u) / 3.0); }
  if (WHAT == 7) { c = vec3f(1.0 / (1.0 + farAt(p) * 0.15)); }
  return vec4f(c, 1.0);
}";
const LINES: &str = "@fragment fn fs(s: Stroke) -> @location(0) vec4f { return s.ink * cover(s); }";

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [film, at, dir, ..] = &a[..] else { return Err("FILM SECONDS FOLDER".into()) };
    let text = std::fs::read_to_string(film).map_err(|e| e.to_string())?;
    let film = arveni::read(&text).map_err(|p| format!("{p:?}"))?;
    let scale: f64 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0.5);
    let [w, h] = film.size.map(|s| (s as f64 * scale / 2.0) as u32 * 2);
    let world = g_world::build(film, Motion { hold: 1, ..g_render::clay::LOOK.motion });
    let gpu = Gpu::open(w, h)?;
    let mut facts = Facts::new(&gpu, &world)?;
    let out = Canvas::output(&gpu);
    let save = |name: &str| -> Res<()> {
        let mut e = png::Encoder::new(File::create(Path::new(dir).join(name)).map_err(|e| e.to_string())?, w, h);
        e.set_color(png::ColorType::Rgba);
        e.write_header().and_then(|mut e| e.write_image_data(&gpu.read(&out.tex).unwrap_or_default())).map_err(|e| e.to_string())
    };
    let show = Show { crown: if a.iter().any(|a| a == "lobes") { Crown::Lobes } else { Crown::Leaves }, limbs: 24, ..Show::default() };
    let state = world.at(at.parse().map_err(|_| "seconds")?);
    // The quickest of forty rounds: the card needs some to wake up, and others use this machine too
    let (mut best, mut n) = ([std::time::Duration::MAX; 3], 0);
    for _ in 0..40 {
        let start = Instant::now();
        facts.draw(&state, 0, &show)?;
        let drawn = start.elapsed();
        facts.map()?;
        let read = start.elapsed();
        n = facts.chains(&state, &show)?.len();
        for (b, t) in best.iter_mut().zip([drawn, read, start.elapsed()]) { *b = t.min(*b); }
    }
    println!("facts {:.1?}, with the map {:.1?}, with {n} chains {:.1?}", best[0], best[1], best[2]);
    for (k, name) in ["normal", "light", "place", "rows", "shadow", "who", "what", "far"].iter().enumerate() {
        let step = facts.step(Shape::Full, &SHOW.replace("WHAT = 0", &format!("WHAT = {k}")), &out, None, &[]);
        gpu.check()?;
        let mut enc = gpu.encoder();
        step.fill(&mut out.begin(&mut enc, Some([0.0; 4])));
        gpu.queue.submit([enc.finish()]);
        save(&format!("{k}-{name}.png"))?;
    }
    let (step, mut pen) = (facts.step(Shape::Pen, LINES, &out, Some(OVER), &[]), Pen::default());
    for c in facts.chains(&state, &show)? {
        let ink = match c.kind { Kind::Contour => [0.05, 0.05, 0.1], Kind::Border => [0.8, 0.2, 0.1], Kind::Spine => [0.1, 0.5, 0.8], Kind::Crease => [0.1, 0.6, 0.3], Kind::Seam => [0.6, 0.3, 0.7] };
        for run in c.runs() { pen.line(&run.spots.iter().map(|s| s.dot(3.0 * facts.view.k * s.there(14.0, 40.0), 1.0)).collect::<Vec<_>>(), run.closed, &Nib { ink, ..Nib::default() }); }
    }
    pen.send(&gpu);
    let mut enc = gpu.encoder();
    pen.draw(&mut out.begin(&mut enc, Some([0.93, 0.9, 0.84, 1.0])), &step);
    gpu.queue.submit([enc.finish()]);
    save("8-chains.png")?;
    gpu.check()
}
