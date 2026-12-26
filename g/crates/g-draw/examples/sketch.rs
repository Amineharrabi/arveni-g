//! The smallest look that uses everything: a sheet of paper, a wash under brush lines. It is not one of G's looks, it only shows how one is put together.
//! cargo run --release -p g-draw --example sketch -- FILM.arv SECONDS OUT.png [SCALE]
use g_core::*;
use g_draw::*;
use g_render::{gpu::*, look::*};

pub const LOOK: LookInfo = LookInfo { name: "sketch", doc: "an example, brush lines over a wash", motion: Motion { hold: 2, ..g_render::clay::LOOK.motion }, open: |gpu, stage| Ok(Box::new(Sketch::new(gpu, stage)?)) };

const PAINTS: [V3; 5] = [[0.80, 0.26, 0.18], [0.20, 0.42, 0.62], [0.36, 0.52, 0.30], [0.86, 0.62, 0.20], [0.45, 0.30, 0.50]];
/// Flat color where somebody is, more of it in shadow. Alpha says how much paint there is.
const WASH: &str = "
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = i.uv * F.size.xy; let who = whoAt(p); let dark = 1.0 - 0.6 * smoothstep(-0.2, 0.5, formAt(p).w);
  if (kindOf(who) >= ACTOR) { let c = paints(who); return vec4f(c, 1.0) * mix(0.35, 0.9, dark); }
  if (kindOf(who) == TREE) { return vec4f(0.36, 0.45, 0.30, 1.0) * 0.4 * dark; }
  return vec4f(0.30, 0.33, 0.42, 1.0) * 0.35 * f32(kindOf(who) != NOBODY && placeAt(p).w < 0.5);
}";
const PAPER: &str = "
@group(1) @binding(0) var wash: texture_2d<f32>;
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = i.pos.xy / F.px.x; let grain = fibers(p);
  let w = textureSampleLevel(wash, soft, i.uv, 0.0) * smoothstep(-0.3, 0.5, grain + 0.3 * fbm2(p * 0.02));
  let page = select(vec3f(0.95, 0.925, 0.87) * (0.97 + 0.05 * grain), F.page.rgb, F.page.w > 1.5);
  return vec4f(page * (1.0 - w.a) + w.rgb, 1.0);
}";
/// Lines of a body know themselves what can be seen of them. The ground's are hidden by whatever stands in front, and by whoever stands right on them.
const INK: &str = "
@fragment fn fs(s: Stroke) -> @location(0) vec4f {
  if (s.who == 0u && clearView(s, select(-0.3, 0.1 + 0.03 * s.at.z, kindOf(whoAt(s.at.xy)) == GROUND)) < 0.5) { discard; }
  return s.ink * dry(s, 7.0);
}";

pub struct Sketch<'a> { facts: Facts<'a>, out: Canvas, wash: Pair, paint: Step, soften: [Swap; 2], paper: Step, ink: Step, pen: Pen, strips: Option<(usize, Strips)> }

impl<'a> Sketch<'a> {
    pub fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Sketch<'a>> {
        let facts = Facts::new(gpu, stage)?;
        let (out, wash) = (Canvas::output(gpu), Pair::half(gpu, wgpu::TextureFormat::Rgba16Float));
        // Who has which paint never changes, so it can be written into the shader
        let cast = cast(stage, &PAINTS, &[]);
        let list = |of: &[usize]| of.iter().map(|i| PAINTS[*i]).chain([[0.5; 3]]).map(|c| format!("vec3f({:?}, {:?}, {:?})", c[0], c[1], c[2])).collect::<Vec<_>>().join(", ");
        let paints = format!("fn paints(who: vec2u) -> vec3f {{ var a = array({}); var h = array({}); if (kindOf(who) == ACTOR) {{ return a[indexOf(who)]; }} return h[indexOf(who)]; }}", list(&cast.actors), list(&cast.props));
        Ok(Sketch {
            paint: facts.step(Shape::Full, &(paints + WASH), wash.now(), None, &[]), soften: wash.blur(&facts, 7.0, "0.4 + fbm2(p * 0.03)"),
            paper: facts.step(Shape::Full, PAPER, &out, None, &[&wash.now().tex]), ink: facts.step(Shape::Pen, INK, &out, Some(OVER), &[]),
            pen: Pen::default(), strips: None, facts, out, wash,
        })
    }
}

impl Look for Sketch<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        let (gpu, stage) = (self.facts.gpu, self.facts.stage);
        let show = Show { crown: Crown::Lobes, discs: false, limbs: 10, ..Show::default() };
        self.facts.draw(state, pose, &show)?;
        let lines = self.facts.chains(state, &show)?;
        let k = self.facts.view.k;
        self.pen.clear();
        // Strips of ground hold for a whole shot
        if self.strips.as_ref().is_none_or(|s| s.0 != state.shot) { self.strips = Some((state.shot, Strips::new(stage, state, gpu.width as f64, gpu.height as f64))); }
        for (i, row) in self.strips.iter().flat_map(|s| s.1.rows.iter().enumerate()) {
            let Some(edge) = self.strips.as_ref().and_then(|s| s.1.edge(stage, &self.facts.view, row)) else { continue };
            let dots: Vec<Dot> = edge.line.iter().zip(&edge.far).zip(&edge.side).map(|((p, z), x)| Dot { z: *z, load: 0.75, place: [*x, i as f64], ..Dot::new(*p, mix(1.5, 4.0, row.hue) * k) }).collect();
            self.pen.line(&dots, false, &Nib { ink: [0.36, 0.40, 0.33], alpha: 0.8, more: [i as f64, 0.0], ..Nib::default() });
        }
        for c in lines.iter().filter(|c| c.kind != Kind::Spine) {
            let (wide, dark) = if c.kind == Kind::Contour { (7.0, [0.13, 0.11, 0.14]) } else { (3.0, [0.25, 0.18, 0.18]) };
            for run in c.runs() {
                // The side away from the light gets the heavier line
                let dots: Vec<Dot> = run.spots.iter().map(|s| s.dot(wide * k * s.there(14.0, 40.0) * mix(1.0, 0.45, smooth(-0.6, 0.6, dot(s.n, stage.sky().key))), 0.8)).collect();
                self.pen.line(&dots, run.closed, &Nib { ink: dark, who: c.who, more: [(c.who % 97) as f64, 0.0], room: 2.0, ..Nib::default() });
            }
        }
        self.pen.send(gpu);
        let mut enc = gpu.encoder();
        self.paint.fill(&mut self.wash.now().begin(&mut enc, Some([0.0; 4])));
        for s in &self.soften { self.wash.run(&mut enc, s); }
        {
            let mut pass = self.out.begin(&mut enc, Some([0.0; 4]));
            self.paper.fill(&mut pass);
            self.pen.draw(&mut pass, &self.ink);
        }
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
    fn output(&self) -> &Tex { &self.out.tex }
}

#[allow(dead_code)] // the tests use this file too, and draw their own pictures
fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [film, at, out, ..] = &a[..] else { return Err("FILM SECONDS OUT.png [SCALE]".into()) };
    let film = arveni::read(&std::fs::read_to_string(film).map_err(|e| e.to_string())?).map_err(|p| format!("{p:?}"))?;
    let scale: f64 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let [w, h] = film.size.map(|s| (s as f64 * scale / 2.0) as u32 * 2);
    let world = g_world::build(film, LOOK.motion);
    let gpu = Gpu::open(w, h)?;
    let mut look = LOOK.start(&gpu, &world)?;
    let state = world.at(at.parse().map_err(|_| "seconds")?);
    // The card needs a while to wake up, so only later rounds say how quick it is
    let mut quick = f64::MAX;
    for _ in 0..40 { let start = std::time::Instant::now(); look.draw(&state, 0)?; let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely()); quick = quick.min(start.elapsed().as_secs_f64()); }
    println!("{:.1} ms for a picture of {w}x{h}", quick * 1000.0);
    let mut e = png::Encoder::new(std::fs::File::create(out).map_err(|e| e.to_string())?, w, h);
    e.set_color(png::ColorType::Rgba);
    let pixels = gpu.read(look.output())?;
    e.write_header().and_then(|mut e| e.write_image_data(&pixels)).map_err(|e| e.to_string())
}
