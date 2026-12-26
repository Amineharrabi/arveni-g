//! A lamp behind a cloth, and between them figures cut from leather and card. No surface is ever lit: a thing is one color of light that it lets
//! through, and where things overlap there is less of it. What hangs further from the cloth is paler and softer. Bodies are flat pieces joined
//! with rivets, all that is drawn on them are holes, and the only gradient in the picture is that of the lamp.
use arveni::model::{Cover, Time};
use g_core::*;
use g_draw::*;
use g_render::{gpu::*, look::*, shade::{Palette, Ramps}};
use wgpu::*;

mod body;
mod cut;
mod face;
mod flat;
mod light;
mod place;
mod title;
mod tree;
use {body::*, cut::*, light::*, place::*, title::*, tree::*};

pub const LOOK: LookInfo = LookInfo {
    name: "shadow", doc: "Dyed puppets behind a glowing cloth. Best for hard things and silhouettes",
    motion: Motion { stiffness: 300.0, damping: 24.0, exaggerate: 1.25, hold: 2 },
    open: |gpu, stage| Ok(Box::new(Shadow::new(gpu, stage)?)),
};

/// Everything that hangs in front of the lamp, and the lamp itself. Its numbers come with the one triangle that covers the picture.
const CLOTH: &str = "
@group(1) @binding(0) var farMap: texture_2d<f32>;
@group(1) @binding(1) var backMap: texture_2d<f32>;
@group(1) @binding(2) var woodMap: texture_2d<f32>;
@group(1) @binding(3) var bodyMap: texture_2d<f32>;
@group(1) @binding(4) var frontMap: texture_2d<f32>;
struct All { @builtin(position) pos: vec4f, @location(0) @interpolate(flat) mid: vec4f, @location(1) @interpolate(flat) edge: vec4f, @location(2) @interpolate(flat) at: vec4f };
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) mid: vec4f, @location(1) edge: vec4f, @location(2) at: vec4f) -> All {
  return All(vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0), mid, edge, at);
}
// The softer, the further from the cloth. `r` in pixels at 1080 lines.
fn blur(map: texture_2d<f32>, p: vec2f, r: f32) -> vec4f {
  var sum = textureSampleLevel(map, soft, p * F.size.zw, 0.0); var all = 1.0;
  for (var i = 0; i < 18; i++) {
    let a = f32(i) * 2.399963; let q = sqrt((f32(i) + 0.7) / 18.0) * 2.1; let w = exp(-0.5 * q * q);
    sum += w * textureSampleLevel(map, soft, (p + vec2f(cos(a), sin(a)) * q * r * F.px.x) * F.size.zw, 0.0); all += w;
  }
  return sum / all;
}
@fragment fn fs(i: All) -> @location(0) vec4f {
  let p = i.pos.xy; let k = F.px.x; let q = p / k;
  let body = blur(bodyMap, p, 0.55 + i.at.w);
  // Far from the lamp the light is only a quarter of what it is in front of it
  let away = distance(p, i.at.xy) / length(max(i.at.xy, F.size.xy - i.at.xy));
  let s = smoothstep(0.06, 1.2, away);
  if (F.page.w > 1.5) {
    if (F.real.w < 0.35) { return vec4f(F.page.rgb * (1.0 - body.a) + (body.rgb - (1.0 - body.a)) * i.mid.rgb, 1.0); }
    let near = blur(bodyMap, p - vec2f(0.0, 7.0) * k, 6.0);
    return vec4f(F.page.rgb * body.rgb * mix(1.0, 1.0 - near.a, 0.22 * (1.0 - body.a)), 1.0);
  }
  // As if there were more and more of a dye: between two lights lies a strong color, not a gray one
  var cloth = (1.02 + 0.12 * exp(-away * away * 14.0)) * i.mid.rgb * pow(i.edge.rgb * i.edge.w / i.mid.rgb, vec3f(s));
  if (F.page.w > 0.5) { cloth = F.page.rgb * mix(1.06, 0.74, s); }
  // Threads, thick ones here and there, and where the lengths of cloth are sewn together
  let weave = vnoise(q * vec2f(0.21, 0.018)) + vnoise(q * vec2f(0.018, 0.21) + 40.0) - 1.0;
  let slub = smoothstep(0.78, 0.95, vnoise(q * vec2f(0.012, 0.16) + 90.0)) + smoothstep(0.8, 0.95, vnoise(q * vec2f(0.16, 0.012) + 170.0));
  cloth *= (1.0 + 0.035 * weave - 0.02 * slub + 0.03 * (fbm2(q * 0.0035) - 0.5)) * i.mid.w;
  let far = blur(farMap, p, 1.1).rgb; let back = blur(backMap, p, i.at.z); let wood = blur(woodMap, p, 0.8).rgb; let front = blur(frontMap, p, 1.4);
  // Strips hide what is behind them, but where a dark thing is there it shows through
  var t = far * (1.0 - back.a) + (back.rgb - (1.0 - back.a)) * mix(vec3f(1.0), far, 0.3);
  // A puppet hangs a finger off the cloth, so it has a second, soft shadow on the side away from the lamp
  let off = (p - i.at.xy) / length(F.size.xy) * 26.0;
  let ghost = blur(bodyMap, p - off, 8.0).a;
  // Whoever stands in front of the ground keeps most of the color
  t = pow(t, vec3f(1.0 - 0.8 * body.a));
  // The lamp is close behind them, so their dyes keep their hue even where the cloth has a strong one
  cloth = mix(cloth, vec3f(dot(cloth, vec3f(0.3, 0.59, 0.11))) * mix(vec3f(1.0), i.mid.rgb, 0.6) * 1.15, select(0.45, 0.6, F.page.w > 0.5) * body.a);
  // Wood behind a body or behind the nearest ground stays behind it, or nobody could sit under a tree
  t *= pow(wood, vec3f(1.0 - 0.9 * max(body.a, front.a))) * body.rgb * front.rgb * mix(1.0, 1.0 - ghost, 0.2 * (1.0 - body.a));
  return vec4f(cloth * t, 1.0);
}";
/// Light scatters a little in the cloth, and nothing that is even may show steps
const LAST: &str = "
@group(1) @binding(0) var sharp: texture_2d<f32>;
@group(1) @binding(1) var wide: texture_2d<f32>;
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let c = textureLoad(sharp, vec2i(i.pos.xy), 0).rgb;
  if (F.page.w > 1.5) { return vec4f(c, 1.0); }
  let g = textureSampleLevel(wide, soft, i.uv, 0.0).rgb;
  let p = vec2i(i.pos.xy); let grain = (cell(p) + cell(p + 977) - 1.0) / 255.0;
  return vec4f(c * 0.85 + g * 0.15 + grain, 1.0);
}";
const COPY: &str = "
@group(1) @binding(0) var was: texture_2d<f32>;
@fragment fn fs(i: Full) -> @location(0) vec4f { return min(textureSampleLevel(was, soft, i.uv, 0.0), vec4f(1.6)); }";
const LAMP: VertexBufferLayout<'static> = VertexBufferLayout { array_stride: 48, step_mode: VertexStepMode::Instance, attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4] };

/// Everything that is decided once for a shot
struct Shot { plan: Plan, actors: Vec<Pattern>, props: Vec<Pattern>, crowns: Vec<Foliage> }

pub struct Shadow<'a> {
    facts: Facts<'a>, light: Light, ramps: Ramps, cast: Casting,
    far: Layer, back: Layer, wood: Layer, body: Layer, front: Layer,
    picture: Canvas, glow: Pair, soften: [Swap; 2], out: Canvas,
    cloth: Step, copy: Step, last: Step, lamp: Store,
    shot: Option<Shot>, words: Option<Words>,
}

impl<'a> Shadow<'a> {
    fn new(gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Self> {
        let facts = Facts::new(gpu, stage)?;
        let float = TextureFormat::Rgba16Float;
        let (picture, out, glow) = (Canvas::new(gpu, gpu.width, gpu.height, float, 1), Canvas::output(gpu), Pair::half(gpu, float));
        let [far, back, wood, body, front] = [0; 5].map(|_| Layer::new(&facts));
        let cloth = facts.step(Shape::Own(&[LAMP]), CLOTH, &picture, None, &[&far, &back, &wood, &body, &front].map(|s| &s.canvas.tex));
        let last = facts.step(Shape::Full, LAST, &out, None, &[&picture.tex, &glow.now().tex]);
        let light = Light::of(stage.sky().time, stage.cover() == Cover::Snow);
        Ok(Shadow {
            ramps: Ramps::new(stage, &Palette::of(Time::Day)), cast: cast(stage, &light.dyes, &[]), copy: facts.step(Shape::Full, COPY, glow.now(), None, &[&picture.tex]), soften: glow.blur(&facts, 20.0, "1.0"),
            lamp: Store::new(BufferUsages::VERTEX), shot: None, words: None, cloth, last, light, far, back, wood, body, front, picture, glow, out, facts,
        })
    }

    fn begin(&self, state: &State) -> Shot {
        let (stage, w, h) = (self.facts.stage, self.facts.gpu.width as f64, self.facts.gpu.height as f64);
        let first = stage.film().shots.get(state.shot).map_or_else(|| state.clone(), |s| stage.at(s.start));
        let view = View::new(first.cam, w, h);
        let zoom = |p: V3| { let z = view.cam.depth(p); if z > 0.3 { view.unit(z) / view.k } else { 100.0 } };
        let pattern = |patches: &[Patch], cast: usize, at: V3| Pattern { kinds: patches.iter().map(|p| Make::of(p, &view)).collect(), cast, own: portrait(&self.ramps, patches), zoom: zoom(at) };
        Shot {
            actors: first.actors.iter().enumerate().map(|(i, a)| pattern(&a.patches, self.cast.actors.get(i).copied().unwrap_or(0), a.middle)).collect(),
            props: first.props.iter().enumerate().map(|(i, h)| pattern(&h.patches, self.cast.props.get(i).copied().unwrap_or(0), h.p)).collect(),
            crowns: stage.trees().iter().map(|t| Foliage::new(t, &view)).collect(),
            plan: Plan::new(stage, state, w, h),
        }
    }
}

impl Look for Shadow<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        self.facts.aim(state, pose);
        let shot = match self.shot.take() { Some(s) if s.plan.shot == state.shot => s, _ => self.begin(state) };
        let (gpu, stage, view, k) = (self.facts.gpu, self.facts.stage, self.facts.view, self.facts.view.k);
        for s in [&mut self.far, &mut self.back, &mut self.wood, &mut self.body, &mut self.front] { s.cuts.clear(); }
        let scene = Scene { stage, light: &self.light, view, plan: &shot.plan, state };
        let (land, thick) = (state.page.is_none() && stage.plain().is_none(), stage.film().place.fog);
        if land {
            scene.sky(&mut self.far.cuts);
            scene.distance(&mut self.far.cuts);
            scene.ground(&mut self.back.cuts, false);
        }
        if state.page.is_none() { for (i, c) in shot.crowns.iter().enumerate() { scene.tree(if shot.plan.before[i] { &mut self.front.cuts } else { &mut self.wood.cuts }, i, c); } }
        if land { scene.ground(&mut self.front.cuts, true); }
        if let Some(t) = &state.title {
            if self.words.as_ref().is_none_or(|w| !w.fits(state.shot, t)) { self.words = Some(Words::new(state.shot, t)); }
            if let Some(w) = &self.words { w.draw(&mut self.wood.cuts, t, &view, &self.light, state.t); }
        }
        let pale = state.page.as_ref().is_some_and(|p| gray(p.real) < 0.35);
        let bench = Bench { view: &view, light: &self.light, ramps: &self.ramps, pale };
        // From the far bodies to the near ones. The further one is behind the one we look at, the paler it is, so two dark ones never become one.
        let focus = state.actors.get(state.focus).map_or(10.0, |a| view.cam.depth(a.middle));
        let lift = |p: V3, r: f64| { let z = view.cam.depth(p); (0.2 * smooth(0.6 * r, 3.0 * r, z - focus) + 0.75 * if land { fog(thick, state.clear, z) } else { 0.0 }).min(0.85) };
        let rod = |cuts: &mut Cuts, p: V3, l: f64| if state.page.is_none() {
            let a = view.px(p);
            if a[0].is_finite() && a[1] < view.h { let gel = Gel { soft: 2.0 * k, ..Gel::plain(mix3([0.66; 3], [1.0; 3], l)) }; cuts.band(Way::Times, &gel, &[[a[0], a[1]], [a[0] + 0.12 * (a[0] - 0.5 * view.w), view.h + 20.0]], &[3.4 * k; 2], false); }
        };
        let mut order: Vec<(f64, Result<usize, usize>)> = state.actors.iter().enumerate().map(|(i, a)| (view.cam.depth(a.middle), Ok(i))).collect();
        let on = |h: &Prop| h.owner.filter(|o| *o < state.actors.len() && h.mode != PropMode::Air);
        order.extend(state.props.iter().enumerate().filter(|(_, h)| on(h).is_none()).map(|(i, h)| (view.cam.depth(h.p) - 0.01, Err(i))));
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (z, who) in order {
            if z < 0.2 { continue; }
            match who {
                Ok(i) => {
                    let (a, Some(p)) = (&state.actors[i], shot.actors.get(i)) else { continue };
                    let worn: Vec<(&Prop, &Pattern)> = state.props.iter().enumerate().filter(|(_, h)| on(h) == Some(i)).filter_map(|(j, h)| Some((h, shot.props.get(j)?))).collect();
                    let l = lift(a.middle, a.scale);
                    rod(&mut self.wood.cuts, a.middle, l);
                    for t in &a.tips { let up = smooth(0.3, 0.6, (t[1] - a.root[1]) / a.scale.max(1e-3)); if up > 0.0 { rod(&mut self.wood.cuts, *t, 1.0 - (1.0 - l) * up); } }
                    bench.puppet(&mut self.body.cuts, Some((a, p)), &worn, l);
                }
                Err(i) => if let (h, Some(p)) = (&state.props[i], shot.props.get(i)) {
                    let l = lift(h.p, h.scale);
                    if h.mode == PropMode::Air { rod(&mut self.wood.cuts, h.p, l); }
                    bench.puppet(&mut self.body.cuts, None, &[(h, p)], l);
                },
            }
        }
        // A light among the puppets is a second lamp behind the cloth, a small one
        for p in state.actors.iter().map(|a| &a.patches).chain(state.props.iter().map(|h| &h.patches)).flatten().filter(|p| p.mat == Mat::Light && p.glow > 0.01 && !p.p.is_empty()) {
            let mid = mul(p.p.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / p.p.len() as f64);
            let (q, c) = (view.px(mid), self.ramps.of(p.mat, p.tint)[2]);
            let r = 110.0 * k + 3.0 * p.p.iter().map(|q| len(sub(*q, mid))).fold(0.0, f64::max) * view.unit(q[2]);
            if q[0].is_finite() && q[2] > 0.3 { self.wood.cuts.oval(Way::Times, &Gel { soft: r, ..Gel::plain(mix3([1.0; 3], mul(self.light.gel(c, 0.5), 1.5), p.glow)) }, [q[0], q[1]], r, r, 0.0); }
        }
        let ((at, _), l) = (scene.lamp(), &self.light);
        let f = |c: V3, w: f64| [c[0] as f32, c[1] as f32, c[2] as f32, w as f32];
        // In its corners the cloth has a quarter of the light
        let breath = 1.0 + 0.01 * (state.t * 2.0 * TAU).sin() * noise(state.t * 0.7, 3.0, 0.0);
        let mid = if pale { hex("#ffe9b8") } else { l.mid };
        let lamp = [f(mid, breath), f(l.edge, (l.low * gray(l.mid) / gray(l.edge)).min(1.0)), [at[0] as f32, at[1] as f32, (2.2 + 4.0 * thick) as f32, 0.12 + 0.1 * noise(state.t * 0.5, 9.0, 0.0) as f32]];
        let mut enc = gpu.encoder();
        for s in [&mut self.far, &mut self.back, &mut self.wood, &mut self.body, &mut self.front] { s.draw(gpu, &mut enc); }
        if let Some(b) = self.lamp.set(gpu, &lamp) {
            let mut pass = self.picture.begin(&mut enc, Some([0.0; 4]));
            self.cloth.on(&mut pass);
            pass.set_vertex_buffer(0, b.slice(..));
            pass.draw(0..3, 0..1);
        }
        self.copy.fill(&mut self.glow.now().begin(&mut enc, Some([0.0; 4])));
        for s in &self.soften { self.glow.run(&mut enc, s); }
        self.last.fill(&mut self.out.begin(&mut enc, Some([0.0; 4])));
        gpu.queue.submit([enc.finish()]);
        self.shot = Some(shot);
        gpu.check()
    }
    fn output(&self) -> &Tex { &self.out.tex }
}
