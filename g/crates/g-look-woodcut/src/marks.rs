//! Lines and features: what is drawn over the cut forms. Every stroke goes over both plates.
use crate::{block::in_face, inks::*};
use g_core::{eyes::{lightness, marks, mouth_marks, Mark, Role}, *};
use g_draw::*;

/// What a stroke has to mind. It is the second number of its nib, the first says whether it leaves black (1) or takes it away (0).
#[derive(Clone, Copy, PartialEq)]
pub enum Mind { /** nothing */ Free = 0, /** whatever stands in front of it */ Depth = 1, /** what stands in front, but not bodies, because they come later. It is not cut where a shadow falls */ Ground = 2, /** it parts what lies on both sides of it, and is black or cut free as they need it */ Parts = 3, /** what stands in front, but not bodies, and it is cut in shadow too */ Land = 4 }
/// Added to the number above: the color blocks stay as they are
const ONLY_BLACK: f64 = 16.0;

/// `key`: for the black block, otherwise for the color blocks
pub fn strokes(key: bool) -> String { format!("const KEY = {key};\n{STROKES}") }
const STROKES: &str = "
@group(1) @binding(0) var around: texture_2d<f32>;
const FINE = 2.0;
fn blackAt(p: vec2f) -> f32 { return textureSampleLevel(around, soft, p * F.size.zw, 0.0).r; }
@fragment fn fs(s: Stroke) -> @location(0) vec4f {
  let mind = s.more.y % 16.0; var half = s.off.y; var k = s.more.x; let g = vec2f(dpdx(s.off.x), dpdy(s.off.x));
  if (!KEY && (s.more.y >= 16.0 || mind == 3.0)) { discard; }
  if (mind == 1.0 && clearView(s, 0.04 * s.at.z + 0.05) < 0.5) { discard; }
  if (mind == 2.0 || mind == 4.0) { let there = kindOf(whoAt(s.at.xy)); if (there <= LAND && clearView(s, 0.05 * s.at.z + 0.3) < 0.5) { discard; } if (there == GROUND && mind == 2.0) { half *= smoothstep(0.3, 0.7, placeAt(s.at.xy).w); } }
  if (mind == 3.0) {
    if (s.who == 0u && clearView(s, 0.04 * s.at.z + 0.3) < 0.5) { discard; }
    let right = g / max(length(g), 1e-5); let c = s.at.xy - right * s.off.x; let here = blackAt(c - right * 8.0 * F.px.x); let there = blackAt(c + right * 8.0 * F.px.x);
    // Black beside black is parted by a cleared line, light beside light by a black one. Where one of them is dark already nobody needs a line.
    let cut = smoothstep(0.55, 0.85, here) * smoothstep(0.55, 0.85, there); let line = (1.0 - smoothstep(0.25, 0.65, here)) * (1.0 - smoothstep(0.2, 0.6, there));
    k = f32(line > cut); half *= max(cut, line);
  } else if (F.page.w > 1.5 && F.real.w < 0.4) { k = 1.0 - k; }
  let c = clamp((half - length(vec2f(s.off.x, beyond(s)))) * FINE + 0.5, 0.0, 1.0) * smoothstep(0.1, 0.4, half);
  if (KEY) { return vec4f(k * c, 0.0, 0.0, c); }
  return vec4f(s.ink.rgb * c, c);
}";

/// Ink of the color blocks, what the black one does, and what it has to mind
pub fn nib(dye: [f64; 4], black: bool, mind: Mind) -> Nib { Nib { ink: [dye[0], dye[1], dye[2]], more: [black as u8 as f64, mind as u8 as f64], room: 1.0, ..Nib::default() } }
/// Only the black block, whatever color lies below
pub fn black(on: bool, mind: Mind) -> Nib { Nib { more: [on as u8 as f64, mind as u8 as f64 + ONLY_BLACK], room: 1.0, ..Nib::default() } }
/// A cut that begins and ends in a point. `fat` says where along it is widest.
pub fn wedge(pen: &mut Pen, a: P, b: P, bow: f64, wide: f64, fat: f64, z: f64, nib: &Nib) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let dots = [0.0, 0.05, 0.11, 0.18, 0.27, 0.38, 0.5, 0.62, 0.74, 0.85, 0.94, 1.0].map(|t: f64| {
        let w = if t < fat { smooth(0.0, 1.0, t / fat) } else { 1.0 - ((t - fat) / (1.0 - fat)).powf(1.4) };
        let side = bow * 4.0 * t * (1.0 - t);
        Dot { z, ..Dot::new([a[0] + dx * t - dy * side, a[1] + dy * t + dx * side], wide * w) }
    });
    pen.line(&dots, false, nib);
}

/// Everybody's outline, and thinner lines inside of it
pub fn contours(pen: &mut Pen, state: &State, chains: &[Chain], view: &View) {
    let k = view.k;
    // Somebody small in the picture gets thinner lines
    let tall = |who: u32| match Who::read(who).0 {
        Who::Actor(i) => state.actors.get(i).map_or(1.0, |a| 1.25 * a.scale * view.unit(view.cam.depth(a.middle)) / k),
        Who::Prop(i) => state.props.get(i).map_or(1.0, |h| 0.8 * h.scale * view.unit(view.cam.depth(h.p)) / k),
        _ => 300.0,
    };
    for c in chains {
        let part = match c.kind { Kind::Contour => 1.0, Kind::Border => 0.75, Kind::Seam => 0.8, Kind::Crease => 0.55, Kind::Spine => continue };
        let wide = part * clamp(0.02 * tall(c.who), 1.8, 4.6);
        for run in c.runs() {
            let dots: Vec<Dot> = run.spots.iter().map(|s| s.dot(wide * k * s.there(10.0, 34.0), 1.0)).collect();
            pen.line(&dots, run.closed, &Nib { who: c.who, ..black(true, Mind::Parts) });
        }
    }
}

/// Eyes and mouths, cut from their marks: light areas are paper, dark ones stay black, lids have the color of the skin
pub fn faces(pen: &mut Pen, state: &State, view: &View, dress: &Dress) {
    for (i, a) in state.actors.iter().enumerate() {
        let page = state.page.is_some();
        let mut feature = |marks: Vec<Mark>, first: usize, c: V3, r: f64| {
            let (z, middle) = (view.cam.depth(c) - 0.3 * r, view.at(c));
            let size = r * view.unit(z) / view.k;
            let rim = clamp(0.1 * size, 0.7, 3.4) * view.k;
            for (n, m) in marks.iter().enumerate() {
                let line = view.outline(&m.line);
                if line.len() < 3 { continue; }
                let light = lightness(m.color) > 45.0;
                let own = [m.color[0], m.color[1], m.color[2], 1.0];
                let skin = a.patches.get(first + m.slot).map_or(PAPER, |p| dress.of(true, i, p.mat, p.tint).dye);
                let (dye, is) = match m.role { _ if page => (own, m.role != Role::Lid && !light), Role::Lid => (skin, false), _ => (PAPER, !light) };
                // An eye is a hole in the black, so black goes around it. What is dark itself gets a cleared ring instead.
                let around = match m.role { Role::Field if n == 0 || m.slot < 2 => Some(true), Role::Lid => Some(true), Role::Dark if n == 0 => Some(false), _ => None };
                if let Some(on) = around {
                    // The edge of a lid runs across the eye. There it is as heavy as a lash, and thin where it meets the rim.
                    let far = |p: &P| (p[0] - middle[0]).hypot(p[1] - middle[1]);
                    let wide = line.iter().map(far).fold(1e-6, f64::max);
                    let dots: Vec<Dot> = line.iter().map(|p| Dot { z, ..Dot::new(*p, 2.0 * rim * if m.role == Role::Lid { 1.0 + 1.5 * (1.0 - smooth(0.35, 0.9, far(p) / wide)) } else { 1.0 }) }).collect();
                    pen.line(&dots, true, &black(on, Mind::Depth));
                }
                // Strokes that would be finer than a knife can leave them get a little more on both sides
                if matches!(m.role, Role::Line | Role::Dark) { let dots: Vec<Dot> = line.iter().map(|p| Dot { z, ..Dot::new(*p, 1.8 * view.k) }).collect(); pen.line(&dots, true, &nib(dye, is, Mind::Depth)); }
                pen.fill(&[line], z, &nib(dye, is, Mind::Depth));
            }
        };
        for e in &a.eyes { feature(marks(e), e.patches.start, e.c, e.r); }
        for m in &a.mouths { feature(mouth_marks(m), m.patches.start, m.c, m.r); }
    }
}

/// Whatever shines sends out rays: long and short ones in turn, black on a light ground and cut out of a black one
pub fn rays(pen: &mut Pen, state: &State, view: &View) {
    let all = state.actors.iter().map(|a| a.patches.iter().enumerate().filter(|(n, _)| !in_face(a, *n)).map(|(_, p)| p).collect::<Vec<_>>()).chain(state.props.iter().map(|h| h.patches.iter().collect()));
    for (i, patches) in all.enumerate() {
        for p in patches.into_iter().filter(|p| p.mat == Mat::Light && p.glow > 0.02 && !p.p.is_empty()) {
            let c = mul(p.p.iter().fold([0.0; 3], |c, q| add(c, *q)), 1.0 / p.p.len() as f64);
            let r = p.p.iter().map(|q| len(sub(*q, c))).fold(0.0, f64::max);
            let (z, at) = (view.cam.depth(c), view.at(c));
            let size = r * view.unit(z);
            if !at[0].is_finite() || size < 1.5 * view.k { continue; }
            let long = p.glow * clamp(1.1 * size, 12.0 * view.k, 90.0 * view.k);
            for k in 0..22 {
                let h = |j| hash(k + 100 * i as i64, j);
                let (s, co) = ((k as f64 + 0.35 * h(1)) / 22.0 * TAU).sin_cos();
                let from = size * 1.12 + 7.0 * view.k;
                let to = from + long * if k % 2 == 0 { 1.0 } else { 0.55 } * mix(0.8, 1.1, h(2));
                wedge(pen, [at[0] + from * co, at[1] + from * s], [at[0] + to * co, at[1] + to * s], 0.0, clamp(0.2 * size, 3.5 * view.k, 13.0 * view.k) * p.glow.min(1.0), 0.2, z, &black(true, Mind::Parts));
            }
        }
    }
}

/// Leaves in the air: one color, and black around it
pub fn loose(pen: &mut Pen, state: &State, view: &View) {
    if state.page.is_some() { return; }
    for f in &state.loose {
        let s = f.size * f.fade;
        let a = norm([f.spin.cos(), f.spin.sin(), 0.3]);
        let b = norm(cross(a, [f.tilt.sin(), 0.2, f.tilt.cos()]));
        let at = |x: f64, y: f64| add(f.p, add(mul(a, x * s), mul(b, y * 0.5 * s)));
        let shape = |t: f64| (1.0 - t * t).max(0.0).powf(0.8) * (1.0 - 0.25 * t);
        let line: Vec<V3> = (0..10).map(|i| -1.0 + 0.2 * i as f64).map(|t| at(t, shape(t))).chain((0..10).map(|i| 1.0 - 0.2 * i as f64).map(|t| at(t, -shape(t)))).collect();
        let (z, line) = (view.cam.depth(f.p), view.outline(&line));
        if line.len() < 3 || s * view.unit(z) < 1.5 * view.k { continue; }
        let dots: Vec<Dot> = line.iter().map(|p| Dot { z, ..Dot::new(*p, 4.0 * view.k) }).collect();
        pen.line(&dots, true, &black(true, Mind::Depth));
        pen.fill(&[line], z, &nib([1.0, 0.0, 0.0, 1.0], false, Mind::Depth));
    }
}
