//! What runs on the graphics card: one shader for every stroke, and a few for the whole picture.

/// The sky as it is painted. Only the lit part of a thin moon shows: the shared sky adds a breath of light to the dark part,
/// and seen through brush strokes that is a gray disc with an edge.
macro_rules! air { () => { "
fn air(d: vec3f) -> vec3f {
  let r = S.disc.w; if (S.map.z < 0.5 || S.map.z > 1.5 || sunAngle(d) > r * 1.15) { return skyColor(d); }
  let right = normalize(cross(S.sun.xyz, vec3f(0.0, 1.0, 0.0))); let up = cross(right, S.sun.xyz); let q = vec2f(dot(d, right), dot(d, up)) / sin(r);
  return mix(skyBase(d), skyColor(d), smoothstep(0.9, 0.96, length(q - vec2f(0.46, 0.2))) * smoothstep(1.02, 0.98, length(q)));
}
" } }
/// The sky under the strokes already has its clouds. Everything here gets blurred and painted over.
pub const BACKDROP: &str = concat!(air!(), "fn backdrop(d: vec3f) -> vec3f { if (d.y > 0.0) { return cloudy(air(d), d); } return below(d); }");

/// Goes after `SCENE` and `SKY`. `S.extra.x` says how many pixels stand for one of a picture 1080 high, `S.extra.y` is 1 where the ground is open: see `crate::ground`.
pub const PAINT: &str = concat!(air!(), "
@group(0) @binding(4) var brushes: texture_2d_array<f32>;
@group(0) @binding(5) var brushSampler: sampler;
@group(0) @binding(6) var solid: texture_depth_2d;
@group(0) @binding(7) var info: texture_2d<f32>;
@group(0) @binding(8) var whoIs: texture_2d<u32>;
@group(0) @binding(9) var broad: texture_2d_array<f32>;
@group(0) @binding(10) var world: texture_2d<f32>;
// What a stroke has to mind while it is laid: nothing, its own body, the wood, the hill, whoever stands in front of it, the land in front of the water, one side of a dune, nothing but its own color, or the area of an eye
const PLAIN = 0; const SKIN = 1; const FELT = 2; const WOOD = 3; const GROUND = 4; const BLADE = 5; const FAR = 6; const LEAF = 7; const OPEN = 8; const SHEET = 9; const FACE = 10;
struct P {
  @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat) color: vec3f, @location(2) @interpolate(flat) brush: i32,
  @location(3) @interpolate(flat) alpha: f32, @location(4) @interpolate(flat) grad: f32, @location(5) deep: f32, @location(6) @interpolate(flat) kind: i32,
  @location(7) @interpolate(flat) who: u32, /* how far it may reach over the edge, in pixels */ @location(8) @interpolate(flat) over: f32,
  /* for the ground: a point on the middle line of the stroke, its light and code, the air in front of it, and what makes its paint its own */
  @location(9) axis: vec2f, @location(10) @interpolate(flat) lit: vec3f, @location(11) @interpolate(flat) air: vec4f, @location(12) @interpolate(flat) own: vec4f,
  /* which paint of `crate::ground` */ @location(13) @interpolate(flat) paint: i32, /* how far it bends: a step across it in pixels, and the same in widths */ @location(14) @interpolate(flat) bend: vec3f,
};
fn inside(p: vec2f) -> vec2i { return vec2i(clamp(p, vec2f(0.0), S.size.xy - 1.0)); }
fn solidAt(p: vec2f) -> f32 { return linearDepth(textureLoad(solid, inside(p), 0)); }
fn madeOf(p: vec2f) -> i32 { return i32(textureLoad(info, inside(p), 0).r * 32.0 + 0.5) - 1; }
fn whoAt(p: vec2f) -> u32 { return textureLoad(whoIs, inside(p), 0).r; }

// a: place, code. b: direction, length. c: normal, width. e: seed, tone, alpha, brush + 16 * who.
@vertex fn vs(@builtin(vertex_index) v: u32, @location(0) a: vec4f, @location(1) b: vec4f, @location(2) c: vec4f, @location(3) e: vec4f) -> P {
  var o: P; o.pos = vec4f(2.0, 2.0, 2.0, 1.0);
  let sky = a.w > -2.5 && a.w < -0.5; let far = select(1.0, 1500.0, sky); let p = select(a.xyz, S.eye.xyz + a.xyz * far, sky);
  let c0 = S.vp * vec4f(p, 1.0);
  if (c0.w < 0.25) { return o; }
  let half_ = S.size.xy * 0.5; let s0 = c0.xy / c0.w * half_; let u = S.extra.x;
  let perMeter = S.sun.w * half_.y / c0.w * far;
  if (any(abs(s0) > half_ + b.w * perMeter * 0.6 + 8.0 * u)) { return o; }
  let mat = select(-1, matOf(max(a.w, 0.0)), a.w > -0.5); let view = normalize(S.eye.xyz - p); let n = c.xyz;
  let who = u32(e.w + 0.5) / 16u; let brush = u32(e.w + 0.5) % 16u;
  let body = mat >= M_SKIN && mat <= M_LINING || mat >= M_PLAIN; let facing = dot(n, view); var size = 1.0;
  let open = mat == M_GRASS && who > 0u;
  if ((body && mat != M_IRIS) || mat == M_BARK || (mat == M_GRASS && !open)) { if (facing < -0.12) { return o; } }
  if (body) { size = mix(0.45, 1.0, smoothstep(-0.12, 0.16, facing)); }
  // Its direction on the screen, and how much of its length we see
  let step_ = select(0.04, 1.0, c0.w > 60.0); let c1 = S.vp * vec4f(p + b.xyz * step_, 1.0);
  var d = c1.xy / c1.w * half_ - s0; let seen = length(d) / (perMeter / far * step_);
  if (length(d) < 0.0001) { d = vec2f(1.0, 0.0); }
  d = normalize(d); let across = vec2f(-d.y, d.x);
  // A stroke lies flat on what it paints, so on a side that turns away it gets thin
  var thin = 1.0;
  if (body || mat == M_BARK) { let c2 = S.vp * vec4f(p + cross(n, b.xyz) * step_, 1.0); thin = clamp(length(c2.xy / c2.w * half_ - s0) / (perMeter / far * step_), 0.34, 1.0); }
  // On open ground a stroke that runs away from us is short, or it would stand up like a stick. On a green hill grass covers it.
  let L = max(b.w * perMeter * clamp(seen, select(0.42, 0.3, open), 1.0) * size, 2.2 * u); let W = max(c.w * perMeter * size * thin, 1.5 * u);
  // Hidden strokes fade out as they go behind something, instead of blinking
  let at0 = vec2f(s0.x + half_.x, half_.y - s0.y); let lie = dot(b.xyz, S.forward.xyz) * b.w; let lean = dot(cross(n, b.xyz), S.forward.xyz) * c.w;
  var alpha = e.z;
  if (body && a.w < 1e6) {
    var free = 0.0; let slack = 0.012 + 0.2 * c.w + 0.06 * b.w;
    for (var k = 0; k < 5; k++) {
      let q = vec2f(f32(i32(k == 1) - i32(k == 2)), f32(i32(k == 3) - i32(k == 4))) * vec2f(0.3 * L, 0.3 * W);
      let s = d * q.x + across * q.y; let depth = c0.w + lie * q.x / L;
      free += select(0.0, 0.2, solidAt(at0 + vec2f(s.x, -s.y)) > depth - slack);
    }
    if (free < 0.3) { return o; }
    alpha *= smoothstep(0.2, 0.75, free);
  } else if (mat == M_BARK || mat == M_LEAF || mat == M_FLOWER) {
    if (madeOf(at0) == M_GRASS && solidAt(at0) < c0.w - 0.5) { return o; } // behind the hill
  } else if (mat == M_GRASS && !open && brush < 10u && solidAt(at0) < c0.w * 0.96 - 0.6 && madeOf(at0) == M_GRASS) { return o; } // ground beyond the crest
  // On open ground and over it a stroke is long enough to show the swing of the arm
  // On a face it follows the lids, and how far it bends is what its code has behind the point
  let face = who > 0u && (mat == M_EYE || mat == M_PUPIL || mat == M_GLINT || mat == M_LIGHT);
  let swing = select(select(0.0, (hash1(e.x * 83.0 + f32(brush)) - 0.5) * 0.14 * L, S.extra.y > 0.5 && brush < 10u && (sky || open)), (a.w - round(a.w)) * L, face);
  let q = vec2f(f32(v & 1u), f32(v >> 1u)); let room = 1.0 + abs(swing) / W;
  let at = s0 + d * (q.x - 0.5) * L + across * (q.y - 0.5) * W * room; o.bend = vec3f(across.x * swing, -across.y * swing, swing / W);
  o.pos = vec4f(at / half_, 0.5, 1.0); o.uv = vec2f(q.x, 0.5 + (q.y - 0.5) * room); o.alpha = alpha; o.brush = i32(brush); o.grad = 0.0; o.who = who;
  let blade = mat == M_GRASS && brush > 9u && !open; o.deep = c0.w + lie * (q.x - 0.5) * size;
  if (body && who > 0u) { o.kind = select(FELT, SKIN, mat == M_SKIN); o.deep -= 0.012 + 0.3 * c.w + 0.08 * b.w; }
  else if (mat == M_BARK) { o.kind = select(PLAIN, WOOD, who > 0u); }
  else if (open) { o.kind = select(OPEN, SHEET, S.page.w > 1.5); }
  else if (mat == M_GRASS && !blade) { o.kind = GROUND; }
  else if (blade) { o.kind = BLADE; }
  else if (body || mat == M_FLOWER || mat == M_LEAF) { o.kind = LEAF; }
  else if (mat == M_SEA || mat == M_HEADLAND || a.w < -2.5 || sky && S.extra.y > 0.5) { o.kind = FAR; } // sky between two strokes of a dune would be a hole in it
  // Each stroke crosses the outline by its own measure. On somebody small that is next to nothing.
  o.over = clamp(select(0.015, 0.009, o.kind == FELT) * perMeter, 0.6 * u, 7.0 * u) * (0.15 + 0.85 * hash1(e.x * 61.0 + 3.0));
  if (open) { o.over = clamp(0.06 * perMeter, 7.0 * u, 16.0 * u) * pow(hash1(e.x * 61.0 + e.w), 5.0); o.deep += lean * (q.y - 0.5) * room; }
  if (face) { o.kind = FACE; o.paint = mat; o.over = clamp(0.12 * W, 0.5 * u, 2.4 * u) * (0.3 + 0.7 * hash1(e.x * 61.0 + 3.0)); }
  if (blade) { o.over = (0.025 + 0.075 * hash1(e.x * 61.0 + 3.0)) * perMeter; }
  let mid = s0 + d * (q.x - 0.5) * L; o.axis = vec2f(mid.x + half_.x, half_.y - mid.y);

  var col: vec3f;
  if (a.w < -2.5) { // the valley: fields and woods, going soft
    let fold = fbm2(p.xz * vec2f(0.012, 0.026) + 5.0); col = haze(ramp(0.0, 0.24 + 0.34 * fold + e.y), p);
    if (S.place.x > 0.5) { col = plainAt(p, 0.1); }
  } else if (a.w < -1.5) { col = n; o.alpha *= 1.0 - skyFog(a.xyz); }
  else if (sky) { col = cloudy(air(a.xyz), a.xyz); }
  else if (mat == M_SEA) { col = select(seaColor(-view), S.glint.rgb, e.y > 0.5); }
  else if (mat == M_TITLE) { col = ramp(a.w, 0.62 + e.y); }
  else {
    // Grass takes the light of the ground it stands on, or long shadows would fray
    let code = select(a.w, 0.0, open); if (open) { o.paint = tintOf(a.w); }
    let root = select(p, p - b.xyz * b.w * 0.4, blade); let light = lightAt(root, n, code, select(1.6, 3.0, mat == M_LEAF)) + e.y + select(0.0, bands(root, n), mat == M_GRASS);
    col = haze(ramp(code, light), p);
    if (mat == M_LIGHT) { col = mix(ramp(code, 0.5) * 0.72, mix(ramp(code, 0.5), vec3f(1.0), 0.22), e.y); }
    if (o.kind == GROUND || o.kind == OPEN) { let v = haze(vec3f(0.0), p); let w = haze(vec3f(1.0), p); let k = 1.0 - (w.g - v.g); o.lit = vec3f(light, e.y, code); o.air = vec4f(v / max(k, 1e-4), k); }
  }
  if (o.kind == SHEET) { col = S.page.rgb; o.lit = vec3f(e.y); }
  if (brush > 9u && brush < 13u && !open) { o.grad = 1.0; }
  // No two strokes carry quite the same paint
  let h = vec3f(hash1(e.x * 17.0), hash1(e.x * 29.0 + 1.0), hash1(e.x * 43.0 + 2.0)) - 0.5;
  let loose = select(select(select(1.0, 0.6, body), select(0.45, 0.8, sky && S.extra.y > 0.5), sky || mat == M_SEA || mat == M_HEADLAND), 0.25, o.kind == SHEET);
  let bright = max(col.r, max(col.g, col.b));
  o.own = vec4f(vec3f(h.y * 0.075, h.z * 0.03, -h.y * 0.06) * loose * smoothstep(0.0, 0.55, bright), 1.0 + h.x * 0.17 * loose);
  o.color = col * o.own.w + o.own.rgb;
  return o;
}
// Is this pixel the piece the stroke belongs to? Drawn features count as part of whatever they are drawn on.
fn mine(p: vec2f, who: u32) -> bool { let w = whoAt(p); return w % 1024u == who % 1024u && (w == who || w < 1024u); }
// Is there any land in this pixel?
fn land(p: vec2f) -> bool { return whoAt(p) % 1024u == 0u && madeOf(p) == M_GRASS; }
// Is this pixel the side of the dune the stroke lies on? A stroke never reaches over an edge onto what is far behind it. Whoever stands there gets painted later.
fn ground(p: vec2f, who: u32, deep: f32) -> bool {
  let w = whoAt(p); if (w % 1024u > 0u) { return false; }
  let far = solidAt(p) / deep; return far > 0.76 && far < 1.3 && (w == who || w == 0u && madeOf(p) == M_GRASS);
}
// Paint of another hue that is as light as `c`. The last one is a warm dark that goes down first.
fn mixed(c: vec3f, paint: i32) -> vec3f {
  if (paint == 6) { return c; }
  if (paint == 5) { return c * select(select(vec3f(0.7, 0.8, 0.72), vec3f(0.8, 0.64, 0.8), S.place.y > 0.5), vec3f(0.93, 0.85, 0.94), S.place.y > 1.5); }
  let hues = array<vec3f, 5>(vec3f(0.0), vec3f(0.07, 0.008, -0.08), vec3f(-0.065, 0.004, 0.06), vec3f(0.06, -0.035, 0.03), vec3f(-0.055, 0.03, -0.01));
  return c + hues[clamp(paint, 0, 4)] * smoothstep(0.0, 0.5, dot(c, vec3f(0.3, 0.59, 0.11))) * select(0.6, 0.4, S.place.y > 1.5);
}
// Light comes in as many steps as there are pots of paint, and every stroke has its own idea of where one ends
fn cut(l: f32, by: f32) -> f32 { let x = l * 7.0 + by; return (floor(x) + smoothstep(0.36, 0.64, fract(x)) - by) / 7.0; }
fn woodAt(p: vec2f, deep: f32) -> bool {
  if ((madeOf(p) == M_GRASS || madeOf(p) < 0) && (S.place.x > 0.5 || S.place.y > 0.5)) { return false; } // no long grass here would cover paint that runs down over the ground
  return madeOf(p) == M_BARK || solidAt(p) < deep - 0.35;
}
struct Paint { @location(0) color: vec4f, @location(1) body: vec4f };
@fragment fn fs(i: P) -> Paint {
  let bow = 0.5 - (2.0 * i.uv.x - 1.0) * (2.0 * i.uv.x - 1.0); let uv = i.uv - vec2f(0.0, i.bend.z * bow); let axis = i.axis + i.bend.xy * bow;
  let thin = textureSample(brushes, brushSampler, uv, i.brush); let wide = textureSample(broad, brushSampler, uv, i.brush % 8);
  let t = select(thin, wide, (S.extra.y > 0.5 || i.kind == FACE) && i.brush < 10 && i.kind != WOOD && i.kind != LEAF); var a = t.r * i.alpha;
  let p = i.pos.xy; var color = i.color;
  if (i.kind == SKIN || i.kind == FELT) { // never across something in front, and never across a prop
    let m = madeOf(p); if (i.kind == SKIN && (m == M_FELT || m == M_BAND || m == M_LINING)) { discard; }
    a *= smoothstep(-0.02, 0.0, solidAt(p) - i.deep);
    // A stroke ends where its piece of the body ends, or heads would look like brooms. Onto a neighboring piece it may reach farther.
    if (!mine(p, i.who)) {
      let r = select(1.0, 2.6, whoAt(p) % 1024u == i.who % 1024u) * i.over; var n = 0.0;
      for (var k = 0; k < 8; k++) { let w = f32(k) * 0.7853982; n += f32(mine(p + vec2f(cos(w), sin(w)) * r, i.who)); }
      a *= smoothstep(0.0, 2.0, n);
    }
  } else if (i.kind == FACE) {
    if (whoAt(p) % 1024u != i.who % 1024u) { discard; }
    if (madeOf(p) != i.paint) { var n = 0.0; for (var k = 0; k < 8; k++) { let w = f32(k) * 0.7853982; n += f32(madeOf(p + vec2f(cos(w), sin(w)) * i.over) == i.paint); } a *= smoothstep(0.0, 2.0, n); }
  } else if (i.kind == WOOD && i.who == 2u) { // what lies under the bark never shows at the edge
    let r = 5.0 * S.extra.x; for (var k = 0; k < 8; k++) { let w = f32(k) * 0.7853982; if (!woodAt(p + vec2f(cos(w), sin(w)) * r, i.deep)) { discard; } }
  } else if (i.kind == WOOD) {
    if (!woodAt(p, i.deep)) { var n = 0.0; for (var k = 0; k < 8; k++) { let w = f32(k) * 0.7853982; n += f32(woodAt(p + vec2f(cos(w), sin(w)) * i.over, i.deep)); } a *= smoothstep(0.0, 2.0, n); }
  } else if (i.kind == BLADE || i.kind == LEAF) { // grass and leaves near a body are partly in front of it and partly behind
    let who = whoAt(p) % 1024u;
    if (who > 0u) {
      a *= smoothstep(-0.05, 0.01, solidAt(p) - i.deep);
      // Grass only climbs the lower rim of a body, each blade as high as it likes. A blade that would hide a thin arm from edge to edge stays behind it.
      if (i.kind == BLADE) { a *= 1.0 - 0.5 * (f32(whoAt(p + vec2f(0.0, i.over)) % 1024u == who) + f32(whoAt(p + vec2f(0.0, i.over * 1.35 + 1.0)) % 1024u == who)); a *= f32(whoAt(p - vec2f(0.0, i.over)) % 1024u == who); }
    }
    else if (madeOf(p) == M_GRASS) { a *= smoothstep(-0.5, -0.25, solidAt(p) - i.deep * 0.985); } // or behind the next rise
    if (i.kind == LEAF && who == 0u) { // a petal behind somebody ends softly, not along a row of pixels
      var n = 0.0; for (var k = 0; k < 8; k++) { let w = f32(k) * 0.7853982; let q = p + vec2f(cos(w), sin(w)) * 2.5 * S.extra.x; if (whoAt(q) % 1024u > 0u) { n += f32(solidAt(q) < i.deep); } }
      a *= 1.0 - smoothstep(0.0, 3.0, n);
    }
  } else if (i.kind == GROUND) {
    let m = madeOf(p); if (m < 0 || m == M_SEA || m == M_HEADLAND) { discard; }
    // Light changes along the stroke, so shadows keep their shape however broad the brush
    let l = select(i.lit.x, textureLoad(info, inside(i.axis), 0).g + i.lit.y, madeOf(i.axis) == M_GRASS);
    color = mix(ramp(i.lit.z, l), i.air.rgb, i.air.a) * i.own.w + i.own.rgb;
  } else if (i.kind == OPEN) {
    let u = S.extra.x; let edge = 5.0 * u;
    if (whoAt(p) % 1024u > 0u) { // whoever stands there gets painted later
    } else if (ground(p, i.who, i.deep)) { // what is only a sliver of land behind the next crest is left out, as anybody would
      if (!ground(p + vec2f(0.0, edge), i.who, i.deep) && !ground(p - vec2f(0.0, edge), i.who, i.deep)) { discard; }
    } else { // most strokes end at a crest, and here and there the hand goes past it
      let up = 1.5 * u + i.over * (0.3 + 1.2 * vnoise(vec2f(i.uv.x * 6.0 + i.own.a * 97.0, i.uv.y * 2.0)));
      if (!ground(p + vec2f(0.0, up + edge), i.who, i.deep) && !ground(p + vec2f(0.0, up), i.who, i.deep)) { discard; }
      if (!land(p)) { a *= 0.5 * (f32(land(p + vec2f(0.0, up))) + f32(land(p + vec2f(0.0, up - 1.0)))); }
    }
    // Light around the point and not at it, or the edge of a shadow that grazes the ground would cut every stroke into bars
    var l = 0.0; for (var k = 0; k < 4; k++) { let q = axis + (vec2f(f32(k & 1), f32(k >> 1u)) - 0.5) * vec2f(12.0, 26.0) * u; l += 0.25 * select(i.lit.x, textureLoad(info, inside(q), 0).g + i.lit.y, madeOf(q) == M_GRASS); }
    color = mix(mixed(ramp(i.lit.z, cut(l, i.own.a * 40.0)), i.paint), i.air.rgb, i.air.a) * i.own.w + i.own.rgb;
  } else if (i.kind == SHEET) { // the only light and dark here is the shadow close to whoever touches the ground
    color = (S.page.rgb * (1.0 + 0.025 * i.lit.x) + (mixed(S.page.rgb, i.paint) - S.page.rgb) * 0.22 + i.own.rgb) * (1.05 - 0.1 * t.g);
    if (i.paint == 6) {
      let q = select(p, axis, madeOf(axis) < 0); let seen = select(S.page.rgb, textureLoad(world, inside(q), 0).rgb, madeOf(q) < 0);
      let dark = 1.0 - dot(seen, vec3f(1.0)) / max(dot(S.page.rgb, vec3f(1.0)), 0.01); a *= smoothstep(0.05, 0.2, dark + 0.1 * i.lit.x);
      color = S.page.rgb * mix(vec3f(0.8, 0.74, 0.8), vec3f(0.5, 0.42, 0.55), smoothstep(0.12, 0.3, dark + 0.1 * i.lit.x)) + i.own.rgb;
    }
  } else if (i.kind == FAR && S.place.x != 1.0) { if (madeOf(p) == M_GRASS) { discard; } } // level ground goes over into the far land, so there it may lie under it
  if (a < 0.004) { discard; }
  var c = color * select(0.9 + 0.2 * t.g, 1.0, i.kind == SHEET); c *= mix(1.0, 0.74 + 0.5 * i.uv.x, i.grad);
  return Paint(vec4f(c * a, a), vec4f(t.g * a, 0.0, 0.0, a));
}");

/// Which body is where. A little closer than it is, so it always wins against its own depth.
pub const WHO: &str = "
@group(0) @binding(0) var<uniform> S: Scene;
struct V { @builtin(position) pos: vec4f, @location(0) @interpolate(flat) who: u32 };
@vertex fn vs(@location(0) p: vec4f) -> V { let d = S.eye.xyz - p.xyz; return V(S.vp * vec4f(p.xyz + d * (0.004 + 0.003 / length(d)), 1.0), u32(p.w + 0.5)); }
@fragment fn fs(i: V) -> @location(0) vec4u { return vec4u(i.who, 0u, 0u, 0u); }";

/// Goes after `FULLSCREEN` and the noise from `SCENE`
pub const WHOLE: &str = "
@group(0) @binding(0) var a: texture_2d<f32>;
@group(0) @binding(1) var b: texture_2d<f32>;
@group(0) @binding(2) var smooth_: sampler;
struct Info { size: vec2f, scale: f32, px: f32, anchor: vec2f, who: u32, page: u32, grade: vec4f };
@group(0) @binding(3) var<uniform> u: Info;
@group(0) @binding(4) var whoIs: texture_2d<u32>;
fn vn(p: vec2f) -> f32 { return vnoise(p + 512.0); }

// A loose wash of the scene goes down first, so gaps between strokes show color and not canvas
@fragment fn wash(i: Full) -> @location(0) vec4f {
  let w = vec2f(vn(i.pos.xy / (34.0 * u.scale)), vn(i.pos.xy / (34.0 * u.scale) + 9.0)) - 0.5; var c = vec3f(0.0);
  for (var k = 0; k < 12; k++) { let t = f32(k) * 2.4; let r = sqrt(f32(k) / 12.0) * 13.0 * u.scale; c += textureSampleLevel(a, smooth_, i.uv + (w * 22.0 * u.scale + vec2f(cos(t), sin(t)) * r) / u.size, 0.0).rgb; }
  return vec4f(c / 12.0 * vec3f(0.93, 0.9, 0.95), 1.0);
}
// A page is bare: only the shadow that lies on it is painted, and what stands on it may not smear into it
fn bare(at: vec2f) -> vec4f { let p = clamp(vec2i(at), vec2i(0), vec2i(u.size) - 1); return f32(textureLoad(b, p, 0).r < 0.01) * vec4f(textureLoad(a, p, 0).rgb, 1.0); }
@fragment fn washPage(i: Full) -> @location(0) vec4f {
  let w = (vec2f(vn(i.pos.xy / (34.0 * u.scale)), vn(i.pos.xy / (34.0 * u.scale) + 9.0)) - 0.5) * 9.0 * u.scale; var c = bare(i.pos.xy) * 0.5;
  for (var k = 0; k < 16; k++) { let t = f32(k) * 2.4; c += bare(i.pos.xy + w + vec2f(cos(t), sin(t)) * sqrt(f32(k) / 16.0) * 9.0 * u.scale); }
  if (c.a > 0.0) { return vec4f(c.rgb / c.a, 1.0); }
  return vec4f(textureLoad(a, vec2i(i.pos.xy), 0).rgb, 1.0);
}
// Places on a body are measured from its middle and in its own size, so rough edges move with it
fn onBody(p: vec2f) -> vec2f { return (p - u.anchor) / u.px; }
fn matAt(p: vec2i) -> i32 { return select(-1, i32(textureLoad(b, p, 0).r * 32.0 + 0.5) - 1, textureLoad(whoIs, p, 0).r % 1024u == u.who); }
// The same body and the same part of it
fn partAt(p: vec2f) -> u32 { return textureLoad(whoIs, clamp(vec2i(p), vec2i(0), vec2i(u.size) - 1), 0).r; }
// How rough an edge may be. Somebody far away is painted with a steadier hand, or nobody could tell who it is.
fn rough() -> f32 { return u.scale * clamp(u.px / (420.0 * u.scale), 0.3, 1.0); }
// A sucker counts only where it shows its face: slivers along the edge of an arm would be noise
fn faced(p: vec2f) -> bool {
  let r = clamp(0.007 * u.px, 2.4 * u.scale, 4.5 * u.scale); let m = M_SUCKER;
  return matAt(vec2i(p + vec2f(r, 0.0))) == m && matAt(vec2i(p - vec2f(r, 0.0))) == m && matAt(vec2i(p + vec2f(0.0, r))) == m && matAt(vec2i(p - vec2f(0.0, r))) == m;
}
// Eyes, mouth, spots and band are placed with a small brush, from the drawing underneath
fn drawn(p: vec2f) -> f32 {
  let m = matAt(vec2i(p));
  if (m == M_SUCKER) { return 0.8 * f32(faced(p)); }
  if (m == M_GLASS || m == M_LIGHT) { return 1.0; }
  // Hard things have clean edges. Thin ones are nothing but edge, wide ones are painted inside.
  if (m >= M_PLAIN) {
    let r = clamp(0.012 * u.px, 2.5 * u.scale, 7.0 * u.scale); let who = partAt(p);
    return 1.0 - f32(partAt(p + vec2f(r, 0.0)) == who && partAt(p - vec2f(r, 0.0)) == who && partAt(p + vec2f(0.0, r)) == who && partAt(p - vec2f(0.0, r)) == who);
  }
  return f32(m == M_EYE || m == M_IRIS || m == M_PUPIL || m == M_GLINT || m == M_LINE || m == M_BAND || m == M_LINING) + 0.62 * f32(m == M_SPOT) + 0.4 * f32(m == M_BLUSH);
}
struct Paint { @location(0) color: vec4f, @location(1) body: vec4f };
@fragment fn detail(i: Full) -> Paint {
  let at = onBody(i.pos.xy); let w = (vec2f(vn(at * 40.0), vn(at * 40.0 + 31.0)) - 0.5) * 3.4 * rough();
  let p = clamp(i.pos.xy + w, vec2f(4.0), u.size - 5.0); var m = 0.0; var c = vec3f(0.0);
  let press = 0.5 + 2.3 * vn(at * 13.0 + 7.0); // nobody presses a brush down evenly
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { 
    var q = p + vec2f(f32(x), f32(y)) * 0.8; var k = drawn(q);
    // Thin lines get a brush's width: the edge of a lid, a small smile
    if (k < 0.7) { for (var n = 0; n < 4; n++) { let o = q + vec2f(f32(i32(n == 0) - i32(n == 1)), f32(i32(n == 2) - i32(n == 3))) * press * rough(); if (matAt(vec2i(o)) == M_LINE) { q = o; k = 1.0; break; } } }
    m += k; c += k * textureLoad(a, vec2i(q), 0).rgb;
  } }
  if (m < 0.05) { discard; }
  let hair = vn(at * vec2f(34.0, 120.0) + w * 0.4); let al = m / 9.0;
  return Paint(vec4f(c / m * (0.96 + 0.08 * hair) * al, al), vec4f((0.35 + 0.4 * hair) * al, 0.0, 0.0, al));
}
// The color a body has under its features, and 1 where it is. Suckers are skin here, and what sticks out of the edge of an arm is nothing.
fn ground(q: vec2i) -> vec4f {
  let s = matAt(q); if (s != M_SUCKER) { return f32(s >= 0) * vec4f(textureLoad(a, q, 0).rgb, 1.0); }
  let r = clamp(0.02 * u.px, 3.0 * u.scale, 12.0 * u.scale); var n = 0.0; var c = vec4f(0.0);
  for (var k = 0; k < 8; k++) {
    let t = f32(k) * 0.7853982; let o = vec2i(vec2f(q) + vec2f(cos(t), sin(t)) * r); let e = matAt(o);
    n += f32(e >= 0); if (e == M_SKIN) { c += vec4f(textureLoad(a, o, 0).rgb, 1.0); }
  }
  if (n < 5.5) { return vec4f(0.0); }
  return select(vec4f(textureLoad(a, q, 0).rgb, 1.0), c / max(c.a, 1.0), c.a > 0.5);
}
// A body goes in as one solid shape before any strokes along its form
@fragment fn mass(i: Full) -> Paint {
  let at = onBody(i.pos.xy); let w = (vec2f(vn(at * 23.0), vn(at * 23.0 + 17.0)) - 0.5) * 6.5 * rough();
  let p = clamp(i.pos.xy + w, vec2f(2.0), u.size - 3.0); var m = 0.0; var c = vec3f(0.0);
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { let q = vec2i(p + vec2f(f32(x), f32(y)) * 1.1); let k = ground(q); m += k.a; c += k.rgb; } }
  if (m < 0.5) { discard; }
  let hair = vn(at * vec2f(150.0, 18.0)); let al = smoothstep(0.0, 0.6, m / 9.0);
  return Paint(vec4f(c / m * (0.92 + 0.12 * hair) * al, al), vec4f((0.3 + 0.4 * hair) * al, 0.0, 0.0, al));
}
@fragment fn finish(i: Full) -> @location(0) vec4f {
  let p = vec2i(i.pos.xy); let top = vec2i(u.size) - 1;
  let gx = textureLoad(b, min(p + vec2i(1, 0), top), 0).r - textureLoad(b, max(p - vec2i(1, 0), vec2i(0)), 0).r;
  let gy = textureLoad(b, min(p + vec2i(0, 1), top), 0).r - textureLoad(b, max(p - vec2i(0, 1), vec2i(0)), 0).r;
  var c = textureLoad(a, p, 0).rgb;
  // Thick paint catches the light from the upper left
  c *= 1.0 + clamp(gx * 0.75 + gy * 0.65, -0.5, 0.5) * 0.3;
  if (u.page > 0u) { // keeps its color, so no weave, no darker corners and no dither
    c = clamp(mix(vec3f(dot(c, vec3f(0.3, 0.59, 0.11))), c, u.grade.x), vec3f(0.0), vec3f(1.0));
    return vec4f(mix(c, c * c * (3.0 - 2.0 * c), u.grade.y), 1.0);
  }
  let q = i.pos.xy / u.scale; c *= 1.0 + (sin(q.x * 2.1) * sin(q.y * 2.1) * 0.5 + (vn(q * 0.7) - 0.5)) * 0.022;
  let v = i.uv - 0.5; c *= 1.0 - dot(v, v) * 0.34;
  c = mix(vec3f(dot(c, vec3f(0.3, 0.59, 0.11))), c, u.grade.x);
  c = max(c, vec3f(0.0)); c = mix(c, c * c * (3.0 - 2.0 * c), u.grade.y);
  let d = fract(52.9829189 * fract(dot(i.pos.xy, vec2f(0.06711056, 0.00583715)))) - 0.5;
  return vec4f(clamp(c + d / 255.0, vec3f(0.0), vec3f(1.0)), 1.0);
}";
