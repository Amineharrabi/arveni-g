//! The tabletop under a lamp. Each sheet becomes a mask with a rough edge, a soft shadow made from that mask, and paper.
//! Many sheets are cut side by side on one large texture, so a picture of 200 sheets needs a few passes and not 800.
use crate::fibre;
use crate::stack::{P, Sheet, Stack, Vert};
use g_core::*;
use g_render::gpu::*;
use wgpu::*;

/// What the light does. Colors are sRGB.
#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    /// Where it hangs, in pictures from the top left, and what it multiplies colors by, close and far away
    pub at: [f64; 2], pub near: V3, pub far: V3,
    pub shadow: V3, /** what cut edges catch */ pub edge: V3,
    /// Toward it on the picture: what stands up is lit on this side, and its shadow falls to the other
    pub from: P,
    /// Color of an edge with the light right behind it
    pub hot: V3,
}

const FLOATS: usize = 28;
const COMMON: &str = "
struct Sheet { rect: vec4f, slot: vec4f, place: vec4f, drop: vec4f, more: vec4f, light: vec4f, back: vec4f };
struct Table { size: vec4f, atlas: vec4f, pose: vec4f, lamp: vec4f, near: vec4f, far: vec4f, shadow: vec4f, edge: vec4f, haze: vec4f, hot: vec4f };
@group(0) @binding(0) var<storage, read> sheets: array<Sheet>;
@group(0) @binding(1) var<uniform> T: Table;
struct F { @builtin(position) pos: vec4f, @location(0) p: vec2f, @location(1) @interpolate(flat) id: u32 };
fn corner(i: u32) -> vec2f { return vec2f(f32(i == 1u || i == 2u || i == 4u), f32(i == 2u || i == 4u || i == 5u)); }
// From the picture to the place where this sheet was cut. Never past its own rectangle: other sheets are next to it.
fn cutAt(p: vec2f, s: Sheet) -> vec2f { return (clamp(p, s.rect.xy + 1.0, s.rect.zw - 1.0) - s.rect.xy + s.slot.xy) * T.atlas.zw; }
";

const CUT: &str = "
struct V { @builtin(position) pos: vec4f, @location(0) ink: vec4f, @location(1) up: f32 };
@vertex fn vs(@location(0) p: vec2f, @location(1) ink: vec4f, @location(2) up: f32, @builtin(instance_index) id: u32) -> V {
  let s = sheets[id]; let q = (p - s.rect.xy + s.slot.xy) * T.atlas.zw;
  return V(vec4f(q.x * 2.0 - 1.0, 1.0 - q.y * 2.0, 0.0, 1.0), ink, up);
}
struct Out { @location(0) ink: vec4f, @location(1) up: f32 };
@fragment fn fs(v: V) -> Out { return Out(vec4f(v.ink.rgb, 1.0) * v.ink.a, v.up * v.ink.a); }";

const BLUR: &str = "
@group(0) @binding(2) var src: texture_2d<f32>; @group(0) @binding(3) var smp: sampler;
@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> F {
  let s = sheets[id]; let p = mix(s.rect.xy, s.rect.zw, corner(i)); let q = (p - s.rect.xy + s.slot.xy) * T.atlas.zw;
  return F(vec4f(q.x * 2.0 - 1.0, 1.0 - q.y * 2.0, 0.0, 1.0), p, id);
}
@fragment fn fs(i: F) -> @location(0) vec4f {
  let s = sheets[i.id]; var sum = 0.0; var total = 0.0;
  for (var k = -9; k <= 9; k++) { let x = f32(k) / 9.0 * 2.5; let g = exp(-x * x * 0.5);
    sum += g * textureSampleLevel(src, smp, cutAt(i.p + AXIS * x * s.drop.y, s), 0.0).FROM; total += g; }
  return vec4f(sum / total);
}";

const LAY: &str = "
@group(0) @binding(2) var mask: texture_2d<f32>; @group(0) @binding(3) var high: texture_2d<f32>; @group(0) @binding(4) var soft: texture_2d<f32>;
@group(0) @binding(5) var fibre: texture_2d<f32>; @group(0) @binding(6) var smp: sampler; @group(0) @binding(7) var tile: sampler;
@group(0) @binding(8) var under: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> F {
  let s = sheets[id]; let p = mix(max(s.rect.xy, vec2f(0.0)), min(s.rect.zw, T.size.xy), corner(i));
  return F(vec4f(p.x / T.size.x * 2.0 - 1.0, 1.0 - p.y / T.size.y * 2.0, 0.0, 1.0), p, id);
}
// Whole numbers in, 0..1 out. Done in integers, because float tricks can disagree between neighboring cells.
fn h2(p: vec2f) -> f32 { let q = bitcast<vec2u>(vec2i(round(p))); var h = q.x * 1597334677u + q.y * 3812015801u; h = (h ^ (h >> 15u)) * 2654435769u; h = (h ^ (h >> 13u)) * 1274126177u; return f32((h ^ (h >> 16u)) >> 8u) / 16777216.0; }
fn smoothNoise(p: vec2f) -> f32 { let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(h2(i), h2(i + vec2f(1, 0)), u.x), mix(h2(i + vec2f(0, 1)), h2(i + vec2f(1, 1)), u.x), u.y); }
// Straight between its corners, the way scissors move: snip, turn, snip
fn snip(p: vec2f) -> f32 { let i = floor(p); let f = fract(p);
  return mix(mix(h2(i), h2(i + vec2f(1, 0)), f.x), mix(h2(i + vec2f(0, 1)), h2(i + vec2f(1, 1)), f.x), f.y); }
fn wander(q: vec2f, s: Sheet) -> vec2f {
  let sd = s.place.z * 17.3; let k = T.size.w;
  var w = (vec2f(snip(q / (34.0 * k) + sd), snip(q / (34.0 * k) + sd + 91.7)) - 0.5) * 2.0 * s.drop.w;
  let beat = T.pose.x * 5.17 + sd;
  w += (vec2f(snip(q / (23.0 * k) + beat), snip(q / (23.0 * k) - beat)) - 0.5) * 2.0 * s.more.y;
  if (s.place.w > 0.0) {
    w += (vec2f(smoothNoise(q / (13.0 * k) + sd), smoothNoise(q / (13.0 * k) + sd + 47.0)) - 0.5) * 9.0 * k * s.place.w;
    w += (vec2f(smoothNoise(q / (4.0 * k) + sd), smoothNoise(q / (4.0 * k) + sd + 11.0)) - 0.5) * 4.5 * k * s.place.w;
  }
  return w;
}
@fragment fn fs(i: F) -> @location(0) vec4f {
  let s = sheets[i.id]; let k = T.size.w; let p = i.p; let LAMP = vec2f(T.near.w, T.far.w);
  // The grain turns and grows with the piece it belongs to
  let own = mat2x2f(s.slot.z, -s.slot.w, s.slot.w, s.slot.z); let q = own * (p - s.place.xy) / s.light.x;
  let at0 = p + transpose(own) * wander(q, s);
  let seen = textureSampleLevel(mask, smp, cutAt(at0, s), 0.0); let m = seen.a * (1.0 - s.more.x);
  // The shadow leans away from the lamp and softens with height
  let away = -LAMP * vec2f(1.0, 1.05) * s.drop.x;
  let sh = textureSampleLevel(soft, smp, cutAt(p + (at0 - p) * 0.6 - away, s), 0.0).r;
  let near = textureSampleLevel(mask, smp, cutAt(at0 + LAMP * 2.6 * k, s), 0.0).a * 0.3 * (1.0 - s.more.x) * (1.0 - s.light.y) * min(s.more.z, 1.0);
  let a = 1.0 - (1.0 - sh * s.drop.z) * (1.0 - near);
  let ink = T.shadow.rgb;
  // A lit opening spills light on what is around it
  let spill = T.edge.rgb * s.light.z * textureSampleLevel(soft, smp, cutAt(p, s), 0.0).r;
  if (m < 0.002) { return vec4f(ink * a + spill, a); }
  var c = seen.rgb / seen.a;

  // Pieces glued on this sheet: whoever stands higher toward the lamp throws a shadow here
  let up = textureSampleLevel(high, smp, cutAt(at0, s), 0.0).r / seen.a;
  if (s.more.w > 0.0) {
    var dark = 0.0; var catchLight = 0.0;
    for (var j = 1; j <= 6; j++) {
      let far = s.more.w * f32(j) / 6.0; let there = cutAt(at0 + LAMP * far, s);
      dark = max(dark, smoothstep(0.0, 2.2 * k, textureSampleLevel(high, smp, there, 0.0).r - up - far * 0.62) * (1.0 - 0.07 * f32(j)));
    }
    catchLight = smoothstep(0.7 * k, 2.4 * k, up - textureSampleLevel(high, smp, cutAt(at0 + LAMP * 1.35 * k, s), 0.0).r);
    c = mix(c, c * T.edge.rgb + T.edge.rgb * 0.26, catchLight * 0.55 * s.more.z * step(0.98, seen.a));
    c = mix(c, c * mix(vec3f(0.5), ink, 0.35), dark * 0.62);
  }

  // Paper: fibre, tooth, and a sheet that never lies quite flat
  let turn = s.place.z * 2.4; let r = mat2x2f(cos(turn), sin(turn), -sin(turn), cos(turn));
  let f = textureSampleLevel(fibre, tile, r * q / (1024.0 * k) + vec2f(h2(vec2f(s.place.z, 3.0)), h2(vec2f(s.place.z, 8.0))), s.light.w);
  let slope = transpose(own) * (transpose(r) * (f.gb - 0.5));
  let wave = smoothNoise(q / (190.0 * k) + s.place.z) - smoothNoise(q / (190.0 * k) + s.place.z + LAMP * 0.35);
  let tone = (h2(vec2f(s.place.z, 21.0)) - 0.5) * 0.05;
  let grain = (f.r - 0.5) * 0.2 - dot(slope, LAMP) * 0.46;
  let plain = c;
  let loose = 1.0 - s.back.w;
  c *= (1.0 + tone * loose) * (1.0 + grain * (0.55 + 0.45 * loose) + wave * 0.17 * loose);
  c = mix(c, select(c * 0.72, mix(c, vec3f(1.0, 0.96, 0.88), 0.5), f.a > 0.5), abs(f.a - 0.5) * (0.3 + 0.6 * dot(c, vec3f(0.3, 0.59, 0.11))));

  // Cut edge: the thickness of the sheet catches the lamp on one side
  // A torn sheet without relief may ask for a quiet edge
  let loud = 1.0 - select(0.0, clamp(up, 0.0, 1.0), s.place.w > 0.0 && s.more.w == 0.0);
  let lit = m * loud * (1.0 - textureSampleLevel(mask, smp, cutAt(at0 + LAMP * 1.35 * k, s), 0.0).a);
  let shade = m * (1.0 - textureSampleLevel(mask, smp, cutAt(at0 - LAMP * 1.5 * k, s), 0.0).a);
  c = mix(c, mix(c, T.edge.rgb, 0.4), lit * s.more.z); c *= 1.0 - shade * 0.2 * s.more.z;
  // Torn edge: the pale core shows where the colored face peeled back
  if (s.place.w > 0.0) {
    var inner = 1.0; let rr = (1.5 + 8.0 * smoothNoise(q / (17.0 * k) + s.place.z * 3.0) * smoothNoise(q / (5.0 * k) + 9.0)) * k * s.place.w;
    for (var j = 0; j < 10; j++) { let t = f32(j) * 0.6283; inner = min(inner, textureSampleLevel(mask, smp, cutAt(at0 + vec2f(cos(t), sin(t)) * rr, s), 0.0).a); }
    c = mix(mix(T.haze.rgb * (0.93 + (f.r - 0.5) * 0.5), c, 0.16 + 0.84 * T.haze.w), c, mix(1.0, inner, loud));
  }
  // Light through the paper: only the fibres still show
  c = mix(c, plain * (1.0 + (f.r - 0.5) * 0.22), s.light.y);
  // Tracing paper: what lies under it goes soft and pale. Only its own cut edge is sharp.
  if (s.back.z > 0.0) { c = mix(mix(textureSampleLevel(under, smp, i.pos.xy / T.size.xy, 0.0).rgb, c, s.back.z), T.edge.rgb, lit * 0.3 * s.more.z); }
  // Light from behind comes around the edge on its side, in one hot line with a weak glow along it
  if (s.back.y > 0.0) {
    let line = 1.0 - textureSampleLevel(mask, smp, cutAt(at0 + LAMP * s.back.x, s), 0.0).a;
    let glow = 1.0 - textureSampleLevel(mask, smp, cutAt(at0 + LAMP * s.back.x * 3.0, s), 0.0).a;
    let far = (p / T.size.xy - T.lamp.xy) * vec2f(1.78, 1.0);
    c = mix(c, T.hot.rgb, clamp(0.9 * line + 0.16 * glow, 0.0, 1.0) * s.back.y * mix(0.4, 1.0, exp(-dot(far, far) * 2.4)));
  }
  return vec4f(c * m + (ink * a + spill) * (1.0 - m), m + a * (1.0 - m));
}";

const PHOTO: &str = "
struct Table { size: vec4f, atlas: vec4f, pose: vec4f, lamp: vec4f, near: vec4f, far: vec4f, shadow: vec4f, edge: vec4f, haze: vec4f, hot: vec4f };
@group(0) @binding(0) var pile: texture_2d<f32>; @group(0) @binding(1) var<uniform> T: Table;
fn g(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(12.9898, 78.233))) * 43758.5453); }
@fragment fn fs(i: Full) -> @location(0) vec4f {
  var c = textureLoad(pile, vec2i(i.pos.xy), 0).rgb;
  if (T.pose.w > 0.5) { return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), 1.0); }
  let d = length((i.uv - T.lamp.xy) * vec2f(1.0, 0.82));
  c *= mix(T.far.rgb, T.near.rgb, smoothstep(1.02, 0.0, d));
  c += T.near.rgb * T.lamp.z * exp(-d * d * 7.0) * (1.0 - c);
  let v = (i.uv - 0.5) * vec2f(1.0, 0.95); c *= 1.0 - smoothstep(0.42, 0.78, length(v)) * T.lamp.w;
  c *= T.pose.y; c += (g(i.pos.xy + T.pose.x * 3.7) - 0.5) * 0.012;
  return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), 1.0);
}";

/// What lies under tracing paper, a quarter as large and blurred
const SOFTEN: &str = "
@group(0) @binding(0) var src: texture_2d<f32>; @group(0) @binding(1) var smp: sampler; @group(0) @binding(2) var<uniform> S: vec4f;
@fragment fn fs(i: Full) -> @location(0) vec4f {
  var sum = vec4f(0.0); var total = 0.0;
  for (var k = -6; k <= 6; k++) { let x = f32(k) / 2.4; let g = exp(-x * x * 0.5); sum += g * textureSampleLevel(src, smp, i.uv + AXIS * x * S.xy + S.zw * f32((k & 1) * 2 - 1), 0.0); total += g; }
  return sum / total;
}";
/// How soft, in pixels at 1080 lines
const SOFT: f64 = 5.5;

/// Sheets that fit on the cutting table together
struct Batch { from: usize, to: usize, /** it begins with tracing paper, which has to see what lies under it */ veil: bool }
/// Where a sheet is on the picture and on the cutting table, in even pixels
#[derive(Clone, Copy)]
struct Slot { rect: [f64; 4], at: [f64; 2] }

pub struct Table<'a> {
    gpu: &'a Gpu, pub stack: Stack, pub output: Tex,
    size: [u32; 2], margin: f64,
    ink_ms: Tex, up_ms: Tex, ink: Tex, up: Tex, blur_a: Tex, blur_b: Tex, pile: Tex, fibre: Tex,
    uniform: Buffer, stream: Stream,
    params: Option<(Buffer, [BindGroup; 4])>,
    under: [Tex; 2], soften: [(RenderPipeline, BindGroup); 2],
    cut: RenderPipeline, blur_x: RenderPipeline, blur_y: RenderPipeline, lay: RenderPipeline, photo: (RenderPipeline, BindGroup),
    linear: Sampler, tile: Sampler,
}

impl<'a> Table<'a> {
    pub fn new(gpu: &'a Gpu) -> Res<Self> {
        let (w, h) = (gpu.width, gpu.height);
        let k = h as f64 / 1080.0;
        // Shadows reach this far, and so does everything outside the frame that may throw one into it
        let margin = ((130.0 * k / 2.0).ceil() * 2.0).max(16.0);
        let edge = 2 * margin as u32;
        let room = gpu.device.limits().max_texture_dimension_2d;
        let size = [(w + edge).min(room), ((h + edge) * if w > 2600 { 5 } else { 8 } / 4).min(room)];
        if w + edge > room || h + edge > room { return Err(format!("{w}x{h} is too large for the paper look on this graphics card. Try a smaller --scale.")); }
        let plain = TexOpts::default();
        let tex = |format, samples| gpu.texture(size[0], size[1], format, TexOpts { samples, ..plain });
        let half = || gpu.texture(size[0].div_ceil(2), size[1].div_ceil(2), TextureFormat::R8Unorm, plain);
        const INK: TextureFormat = TextureFormat::Rgba8Unorm;
        const UP: TextureFormat = TextureFormat::R16Float;
        const PILE: TextureFormat = TextureFormat::Rgba16Float;
        let layout = VertexBufferLayout { array_stride: std::mem::size_of::<Vert>() as u64, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![0 => Float32x2, 1 => Unorm8x4, 2 => Float32] };
        let cut = gpu.pipeline(Pipe { samples: 4, targets: &[(INK, None), (UP, None)], buffers: &[layout], ..Pipe::new(&gpu.shader(&[COMMON, CUT].concat())) });
        let blur = |axis: &str, from: &str| gpu.pipeline(Pipe { targets: &[(TextureFormat::R8Unorm, None)], ..Pipe::new(&gpu.shader(&[COMMON, &BLUR.replace("AXIS", axis).replace("FROM", from)].concat())) });
        let (blur_x, blur_y) = (blur("vec2f(1.0, 0.0)", "a"), blur("vec2f(0.0, 1.0)", "r"));
        let lay = gpu.pipeline(Pipe { targets: &[(PILE, Some(OVER))], ..Pipe::new(&gpu.shader(&[COMMON, LAY].concat())) });
        let photo = gpu.pipeline(Pipe { vs: "full", targets: &[(TextureFormat::Rgba8Unorm, None)], ..Pipe::new(&gpu.shader(&[FULLSCREEN, PHOTO].concat())) });
        let (pile, uniform) = (gpu.texture(w, h, PILE, plain), gpu.uniform(40));
        let under = [(); 2].map(|_| gpu.texture(w.div_ceil(4), h.div_ceil(4), PILE, plain));
        let reach = gpu.uniform(4);
        gpu.write(&reach, &[(SOFT * k / w as f64) as f32, (SOFT * k / h as f64) as f32, 0.0, 1.0 / h as f32]);
        let linear = gpu.sampler(|_| {});
        gpu.check()?;
        let soften = [("vec2f(1.0, 0.0)", &pile), ("vec2f(0.0, 1.0)", &under[0])].map(|(axis, from)| {
            let pipe = gpu.pipeline(Pipe { vs: "full", targets: &[(PILE, None)], ..Pipe::new(&gpu.shader(&[FULLSCREEN, &SOFTEN.replace("AXIS", axis)].concat())) });
            let bind = gpu.bind(&pipe, 0, &[Bind::Tex(&from.view), Bind::Sampler(&linear), Bind::Buffer(&reach)]);
            (pipe, bind)
        });
        let bind = gpu.bind(&photo, 0, &[Bind::Tex(&pile.view), Bind::Buffer(&uniform)]);
        let table = Table {
            gpu, stack: Stack::new(w, h), output: gpu.texture(w, h, TextureFormat::Rgba8Unorm, TexOpts { copy: true, ..plain }), size, margin,
            ink_ms: tex(INK, 4), up_ms: tex(UP, 4), ink: tex(INK, 1), up: tex(UP, 1), blur_a: half(), blur_b: half(), pile, fibre: fibre::tile(gpu), uniform, stream: Stream::default(), params: None,
            cut, blur_x, blur_y, lay, photo: (photo, bind), under, soften, linear,
            tile: gpu.sampler(|d| { d.address_mode_u = AddressMode::Repeat; d.address_mode_v = AddressMode::Repeat; }),
        };
        gpu.check()?;
        Ok(table)
    }

    /// Lay sheets out side by side, in order, starting a new batch whenever the cutting table is full
    fn arrange(&self) -> (Vec<Slot>, Vec<Batch>) {
        let (w, h, k, m) = (self.stack.w, self.stack.h, self.stack.k, self.margin);
        let (wide, tall) = (self.size[0] as f64, self.size[1] as f64);
        let mut slots = Vec::with_capacity(self.stack.sheets.len());
        let mut batches = vec![Batch { from: 0, to: 0, veil: false }];
        // Rows on the cutting table: top, height, and how much of each is used
        let (mut rows, mut free): (Vec<[f64; 3]>, f64) = (Vec::new(), 0.0);
        for (i, s) in self.stack.sheets.iter().enumerate() {
            if s.cut.veil > 0.0 { rows.clear(); free = 0.0; batches.push(Batch { from: i, to: i, veil: true }); }
            let r = ((s.cut.gap * 1.2 + sigma(s) * 2.6 + 14.0) * k).min(m);
            let b = s.bounds;
            let down = |x: f64| (x / 2.0).floor() * 2.0;
            let mut rect = [down((b[0] - r).max(-m)), down((b[1] - r).max(-m)), down((b[2] + r).min(w + m)), down((b[3] + r).min(h + m))];
            (rect[2], rect[3]) = (rect[2].max(rect[0] + 4.0), rect[3].max(rect[1] + 4.0));
            let (rw, rh) = (rect[2] - rect[0], rect[3] - rect[1]);
            let seat = |rows: &mut Vec<[f64; 3]>, free: &mut f64| -> Option<[f64; 2]> {
                let fits = rows.iter_mut().filter(|q| q[1] >= rh && q[2] + rw <= wide).min_by(|a, b| a[1].total_cmp(&b[1]));
                // A much taller row would waste the space, unless there is no room for a new one
                let new = *free + rh <= tall;
                match fits { Some(q) if q[1] < rh * 1.6 || !new => { q[2] += rw; Some([q[2] - rw, q[0]]) } _ if new => { rows.push([*free, rh, rw]); *free += rh; Some([0.0, *free - rh]) } _ => None }
            };
            let at = match seat(&mut rows, &mut free) { Some(at) => at, None => {
                rows.clear();
                free = 0.0;
                batches.push(Batch { from: i, to: i, veil: s.cut.veil > 0.0 });
                seat(&mut rows, &mut free).unwrap_or([0.0; 2])
            } };
            if let Some(b) = batches.last_mut() { b.to = i + 1; }
            slots.push(Slot { rect, at });
        }
        (slots, batches)
    }

    /// `page` is the color of a flat page, which nothing may change but the shadows on it
    pub fn shoot(&mut self, lamp: &Lamp, torn: (V3, f64), glow: f64, dim: f64, page: Option<V3>) -> Res<()> {
        let gpu = self.gpu;
        let (slots, batches) = self.arrange();
        let st = &self.stack;
        let (w, h, k) = (st.w, st.h, st.k);
        let mut data: Vec<f32> = Vec::with_capacity(st.sheets.len().max(1) * FLOATS);
        for (s, slot) in st.sheets.iter().zip(&slots) {
            let c = &s.cut;
            let lod = -(k * c.zoom).log2();
            for x in [slot.rect[0], slot.rect[1], slot.rect[2], slot.rect[3], slot.at[0], slot.at[1], c.spin.cos(), c.spin.sin(),
                s.at[0], s.at[1], (c.seed % 97) as f64, c.torn, c.gap * k, sigma(s) * k, c.dark, c.warp * k,
                if s.ghost { 1.0 } else { 0.0 }, c.boil * k, c.edge, c.relief * k, c.zoom, c.through, c.halo, lod.max(0.0), c.rim * k, c.hot, c.veil, c.flat] { data.push(x as f32); }
        }
        if data.is_empty() { data.resize(FLOATS, 0.0); }
        let need = data.len() as u64 * 4;
        if self.params.as_ref().is_none_or(|p| p.0.size() < need) {
            let b = gpu.device.create_buffer(&BufferDescriptor { label: None, size: (need * 3 / 2).next_multiple_of(FLOATS as u64 * 4), usage: BufferUsages::STORAGE | BufferUsages::COPY_DST, mapped_at_creation: false });
            let (s, t, l) = (Bind::Buffer(&b), Bind::Buffer(&self.uniform), Bind::Sampler(&self.linear));
            let blur = |pipe: &RenderPipeline, from: &Tex| gpu.bind(pipe, 0, &[Bind::Buffer(&b), Bind::Buffer(&self.uniform), Bind::Tex(&from.view), Bind::Sampler(&self.linear)]);
            let binds = [blur(&self.blur_x, &self.ink), blur(&self.blur_y, &self.blur_a), gpu.bind(&self.cut, 0, &[Bind::Buffer(&b), Bind::Buffer(&self.uniform)]),
                gpu.bind(&self.lay, 0, &[s, t, Bind::Tex(&self.ink.view), Bind::Tex(&self.up.view), Bind::Tex(&self.blur_b.view), Bind::Tex(&self.fibre.view), l, Bind::Sampler(&self.tile), Bind::Tex(&self.under[1].view)])];
            self.params = Some((b, binds));
        }
        let Some((params, [x_bind, y_bind, cut_bind, lay_bind])) = &self.params else { return Err("The paper look lost its list of sheets.".into()) };
        gpu.write(params, &data);
        let (aw, ah) = (self.size[0] as f64, self.size[1] as f64);
        let four = |v: V3, x: f64| [v[0], v[1], v[2], x];
        let t: Vec<f32> = [[w, h, 0.0, k], [aw, ah, 1.0 / aw, 1.0 / ah], [(st.pose % 512) as f64, 1.0 + (hash(st.pose, 77) - 0.5) * 0.012, 0.0, page.is_some() as u8 as f64],
            [lamp.at[0], lamp.at[1], glow, dim], four(lamp.near, lamp.from[0]), four(lamp.far, lamp.from[1]), four(lamp.shadow, 0.0), four(lamp.edge, 0.0), four(torn.0, torn.1), four(lamp.hot, 0.0)].iter().flatten().map(|x| *x as f32).collect();
        gpu.write(&self.uniform, &t);
        let floats: &[f32] = bytemuck::cast_slice(&st.v);
        let verts = self.stream.set(gpu, floats);

        let mut enc = gpu.encoder();
        let bare = page.map_or(Color::BLACK, |c| Color { r: c[0], g: c[1], b: c[2], a: 1.0 });
        clear(&mut enc, &self.pile.view, LoadOp::Clear(bare));
        for b in batches.iter().filter(|b| b.to > b.from) {
            let ids = b.from as u32..b.to as u32;
            if let Some(verts) = &verts {
                let onto = [(&self.ink_ms, &self.ink), (&self.up_ms, &self.up)].map(|(ms, to)| Some(RenderPassColorAttachment { view: &ms.view, depth_slice: None, resolve_target: Some(&to.view), ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Discard } }));
                let mut p = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &onto, ..Default::default() });
                p.set_pipeline(&self.cut);
                p.set_bind_group(0, cut_bind, &[]);
                p.set_vertex_buffer(0, verts.slice(..));
                for i in b.from..b.to {
                    let (s, q) = (&st.sheets[i], &slots[i]);
                    p.set_scissor_rect(q.at[0] as u32, q.at[1] as u32, (q.rect[2] - q.rect[0]) as u32, (q.rect[3] - q.rect[1]) as u32);
                    p.draw(s.first..s.first + s.count, i as u32..i as u32 + 1);
                }
            }
            if b.veil { for ((pipe, bind), to) in self.soften.iter().zip(&self.under) {
                let mut p = clear(&mut enc, &to.view, LoadOp::Clear(Color::BLACK));
                p.set_pipeline(pipe);
                p.set_bind_group(0, bind, &[]);
                p.draw(0..3, 0..1);
            } }
            for (pipe, bind, to, load) in [(&self.blur_x, x_bind, &self.blur_a, LoadOp::Clear(Color::BLACK)), (&self.blur_y, y_bind, &self.blur_b, LoadOp::Clear(Color::BLACK)), (&self.lay, lay_bind, &self.pile, LoadOp::Load)] {
                let mut p = clear(&mut enc, &to.view, load);
                p.set_pipeline(pipe);
                p.set_bind_group(0, bind, &[]);
                p.draw(0..6, ids.clone());
            }
        }
        {
            let mut p = clear(&mut enc, &self.output.view, LoadOp::Clear(Color::BLACK));
            p.set_pipeline(&self.photo.0);
            p.set_bind_group(0, &self.photo.1, &[]);
            p.draw(0..3, 0..1);
        }
        gpu.queue.submit([enc.finish()]);
        gpu.check()
    }
}
fn sigma(s: &Sheet) -> f64 { s.cut.blur.unwrap_or(1.5 + s.cut.gap * 0.62) }
fn clear<'e>(enc: &'e mut CommandEncoder, view: &TextureView, load: LoadOp<Color>) -> RenderPass<'e> {
    let onto = RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations { load, store: StoreOp::Store } };
    enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[Some(onto)], ..Default::default() })
}
