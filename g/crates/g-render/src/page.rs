//! Puts a look's picture onto a flat page.
//!
//! The look draws every moment twice, once over white and once over black. Where the two differ, the page shines through:
//! picture = black + (white - black) * page. So any look can stand on any color, on panels, fade in and out, and throw
//! shadows, and knows nothing about it. All a look has to do on a page is to draw its actors over [`Sheet::color`] as it is.
//! What color will really be there is in [`Sheet::real`]. It is the same both times, so a look may choose its inks by it.
//! Letters and lines never go through the look. They keep the size, the place and the color that the script gave them.
use crate::{gpu::*, look::Look};
use g_core::*;
use g_page::text;
use std::hash::{Hash, Hasher};
use wgpu::*;

const COMPOSE: &str = "
@group(0) @binding(0) var white: texture_2d<f32>;
@group(0) @binding(1) var black: texture_2d<f32>;
@group(0) @binding(2) var under: texture_2d<f32>;
@group(0) @binding(3) var over: texture_2d<f32>;
@fragment fn fs(i: Full) -> @location(0) vec4f {
  let p = vec2i(i.pos.xy);
  let w = textureLoad(white, p, 0).rgb; let b = textureLoad(black, p, 0).rgb; let u = textureLoad(under, p, 0); let o = textureLoad(over, p, 0);
  // Alpha of the lower layer says how much of the solid things is there
  let seen = mix(u.rgb, b + max(w - b, vec3f(0.0)) * u.rgb, u.a);
  return vec4f(seen * (1.0 - o.a) + o.rgb, 1.0);
}";

pub struct Paged<'a> {
    gpu: &'a Gpu, look: Box<dyn Look + 'a>, scale: f64,
    white: Tex, under: Tex, over: Tex, out: Tex, pipe: RenderPipeline, bind: Option<BindGroup>,
    /// What the two layers show already
    drawn: [u64; 2],
}

impl<'a> Paged<'a> {
    /// `size` is the film's own, which the picture may be a smaller version of
    pub fn new(gpu: &'a Gpu, look: Box<dyn Look + 'a>, size: [u32; 2]) -> Res<Self> {
        let into = TexOpts { usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, ..TexOpts::default() };
        let make = |o| gpu.texture(gpu.width, gpu.height, TextureFormat::Rgba8Unorm, o);
        let pipe = gpu.pipeline(Pipe { vs: "full", targets: &[(TextureFormat::Rgba8Unorm, None)], ..Pipe::new(&gpu.shader(&[FULLSCREEN, COMPOSE].concat())) });
        gpu.check()?;
        Ok(Paged { look, scale: gpu.height as f64 / size[1].max(1) as f64, white: make(into), under: make(into), over: make(into), out: make(TexOpts { copy: true, ..TexOpts::default() }), pipe, bind: None, drawn: [0; 2], gpu })
    }
    fn send(&self, to: &Tex, pixels: &[u8]) {
        let (w, h) = (self.gpu.width, self.gpu.height);
        self.gpu.queue.write_texture(to.texture.as_image_copy(), pixels, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    }
}

impl Look for Paged<'_> {
    fn draw(&mut self, state: &State, pose: u32) -> Res<()> {
        let Some(sheet) = &state.page else { return Err("this film has no page".into()) };
        let real = behind(sheet, state.focus);
        let on = |color: V3| State { page: Some(Sheet { color, real, ..Sheet::default() }), ..state.clone() };
        self.look.draw(&on([1.0; 3]), pose)?;
        let size = Extent3d { width: self.gpu.width, height: self.gpu.height, depth_or_array_layers: 1 };
        let mut enc = self.gpu.encoder();
        enc.copy_texture_to_texture(self.look.output().texture.as_image_copy(), self.white.texture.as_image_copy(), size);
        self.gpu.queue.submit([enc.finish()]);
        self.look.draw(&on([0.0; 3]), pose)?;

        let (w, h) = (self.gpu.width as usize, self.gpu.height as usize);
        let now = [mark(&sheet.under, Some(sheet)), mark(&sheet.over, None)];
        if now[0] != self.drawn[0] {
            let c = sheet.color.map(byte);
            let mut px = [c[0], c[1], c[2], 255].repeat(w * h);
            for i in &sheet.under { lay(i, &mut px, w, h, self.scale); }
            solid(sheet, &mut px, w, h, self.scale);
            self.send(&self.under, &px);
        }
        if now[1] != self.drawn[1] {
            let mut px = vec![0u8; w * h * 4];
            for i in &sheet.over { lay(i, &mut px, w, h, self.scale); }
            self.send(&self.over, &px);
        }
        self.drawn = now;
        let bind = self.bind.get_or_insert_with(|| self.gpu.bind(&self.pipe, 0, &[Bind::Tex(&self.white.view), Bind::Tex(&self.look.output().view), Bind::Tex(&self.under.view), Bind::Tex(&self.over.view)]));
        let mut enc = self.gpu.encoder();
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[crate::solid::cleared(&self.out.view, None, Color::BLACK)], ..Default::default() });
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &*bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.gpu.queue.submit([enc.finish()]);
        self.gpu.check()
    }
    fn output(&self) -> &Tex { &self.out }
}

/// The color of the page behind an actor: panels that reach under the middle of its part of the page count, letters and lines don't
fn behind(sheet: &Sheet, actor: usize) -> V3 {
    let Some(([x0, y0, x1, y1], _)) = sheet.shown.get(actor).or(sheet.shown.first()) else { return sheet.color };
    let (x, y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    sheet.under.iter().fold(sheet.color, |c, i| match i.shape { Form::Box { at, .. } if x >= at[0] && y >= at[1] && x < at[2] && y < at[3] => mix3(c, i.color, clamp01(i.alpha)), _ => c })
}

fn byte(v: f64) -> u8 { (clamp(v, 0.0, 1.0) * 255.0).round() as u8 }

/// Two layers with the same mark look the same
fn mark(ink: &[Ink], sheet: Option<&Sheet>) -> u64 {
    let mut m = std::collections::hash_map::DefaultHasher::new();
    let mut add = |v: &[f64]| for x in v { x.to_bits().hash(&mut m); };
    if let Some(s) = sheet { add(&s.color); for (r, a) in &s.shown { add(r); add(&[*a]); } }
    for i in ink {
        add(&i.color);
        add(&[i.alpha]);
        match &i.shape { Form::Letter { outline, x, y, size } => add(&[*x, *y, *size, std::sync::Arc::as_ptr(outline) as usize as f64]), Form::Box { at, round } => { add(at); add(&[*round]); } }
    }
    m.finish().max(1)
}

/// Alpha of the lower layer: how much is there of the solid thing that is nearest
fn solid(sheet: &Sheet, px: &mut [u8], w: usize, h: usize, k: f64) {
    if sheet.shown.iter().all(|s| s.1 >= 1.0) { return; }
    let one = sheet.shown.first().filter(|_| sheet.shown.len() == 1).map(|s| byte(s.1));
    for y in 0..h { for x in 0..w {
        px[(y * w + x) * 4 + 3] = one.unwrap_or_else(|| {
            let (u, v) = ((x as f64 + 0.5) / k, (y as f64 + 0.5) / k);
            let far = |r: &[f64; 4]| (r[0] - u).max(u - r[2]).max(0.0).hypot((r[1] - v).max(v - r[3]).max(0.0));
            byte(sheet.shown.iter().min_by(|a, b| far(&a.0).total_cmp(&far(&b.0))).map_or(1.0, |s| s.1))
        });
    } }
}

/// Lay one shape over a picture whose colors are already multiplied by its alpha. Every pixel gets exactly as much as the shape covers of it.
pub fn lay(ink: &Ink, px: &mut [u8], w: usize, h: usize, k: f64) {
    let color = ink.color.map(|c| clamp(c, 0.0, 1.0));
    let mut put = |x: usize, y: usize, cover: f64| {
        let a = clamp(cover * ink.alpha, 0.0, 1.0);
        if a <= 0.0 { return; }
        let at = (y * w + x) * 4;
        for c in 0..4 { let v = if c < 3 { color[c] } else { 1.0 }; px[at + c] = (v * a * 255.0 + px[at + c] as f64 * (1.0 - a)).round() as u8; }
    };
    match &ink.shape {
        Form::Box { at, round } => {
            let ([x0, y0, x1, y1], r) = (at.map(|v| v * k), round * k);
            let side = |a: f64, b: f64, i: usize| (b.min(i as f64 + 1.0) - a.max(i as f64)).clamp(0.0, 1.0);
            for y in y0.max(0.0) as usize..(y1.ceil().max(0.0) as usize).min(h) { for x in x0.max(0.0) as usize..(x1.ceil().max(0.0) as usize).min(w) {
                let mut cover = side(x0, x1, x) * side(y0, y1, y);
                let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                let (dx, dy) = ((x0 + r - cx).max(cx - x1 + r), (y0 + r - cy).max(cy - y1 + r));
                if r > 0.0 && dx > 0.0 && dy > 0.0 { cover = cover.min((r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)); }
                put(x, y, cover);
            } }
        }
        Form::Letter { outline, x, y, size } => {
            const SUB: usize = 16;
            let (size, ox, oy) = (size * k, x * k, y * k);
            let all = || outline.iter().flatten();
            let bound = |k: usize, pick: fn(f64, f64) -> f64| all().map(|p| p[k]).reduce(pick).unwrap_or(0.0);
            let (left, right) = (((ox + bound(0, f64::min) * size).floor().max(0.0) as usize).min(w), ((ox + bound(0, f64::max) * size).ceil().max(0.0) as usize).min(w));
            let (top, low) = (((oy - bound(1, f64::max) * size).floor().max(0.0) as usize).min(h), ((oy - bound(1, f64::min) * size).ceil().max(0.0) as usize).min(h));
            let (mut row, mut hits) = (vec![0.0f64; right.saturating_sub(left)], Vec::new());
            for j in top..low {
                row.fill(0.0);
                for s in 0..SUB {
                    let up = (oy - j as f64 - (s as f64 + 0.5) / SUB as f64) / size;
                    text::spans(outline, up, &mut hits, |a, b| {
                        let (a, b) = ((ox + a * size - left as f64).max(0.0), (ox + b * size - left as f64).min(row.len() as f64));
                        for i in a as usize..(b.ceil().max(0.0) as usize).min(row.len()) { row[i] += (b.min(i as f64 + 1.0) - a.max(i as f64)).max(0.0); }
                    });
                }
                for (i, c) in row.iter().enumerate() { put(left + i, j, c / SUB as f64); }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ink(shape: Form) -> Ink { Ink { shape, color: [1.0; 3], alpha: 1.0 } }

    #[test]
    fn a_look_learns_what_it_really_stands_on() {
        let panel = |at, color, alpha| Ink { shape: Form::Box { at, round: 0.0 }, color, alpha };
        let mut s = Sheet { color: [1.0; 3], under: vec![panel([100.0, 0.0, 200.0, 100.0], [0.0; 3], 1.0), panel([100.0, 0.0, 200.0, 100.0], [1.0, 0.0, 0.0], 0.5)], shown: vec![([110.0, 10.0, 190.0, 90.0], 1.0), ([0.0, 0.0, 90.0, 90.0], 1.0)], ..Sheet::default() };
        assert_eq!((behind(&s, 0), behind(&s, 1), behind(&s, 9)), ([0.5, 0.0, 0.0], [1.0; 3], [0.5, 0.0, 0.0]));
        s.shown.clear();
        assert_eq!(behind(&s, 0), [1.0; 3]);
    }

    #[test]
    fn a_box_covers_exactly_its_own_pixels() {
        let mut px = vec![0u8; 20 * 10 * 4];
        lay(&ink(Form::Box { at: [3.0, 2.0, 8.0, 4.5], round: 0.0 }), &mut px, 20, 10, 1.0);
        let at = |x: usize, y: usize| px[(y * 20 + x) * 4 + 3];
        assert_eq!((at(2, 2), at(3, 2), at(7, 3), at(8, 3), at(3, 1), at(5, 4), at(5, 5)), (0, 255, 255, 0, 0, 128, 0));
    }

    #[test]
    fn a_letter_starts_where_it_is_told_to() {
        // The ink of an H is two stems: its first full column of pixels must be the one that was asked for
        let l = text::line("H", text::Voice::Heavy);
        let g = &l.letters[0].glyph;
        for k in [1.0, 0.5] {
            let (w, h) = (200, 200);
            let mut px = vec![0u8; w * h * 4];
            lay(&ink(Form::Letter { outline: g.outline.clone(), x: 40.0 - g.min[0] * 100.0, y: 150.0, size: 100.0 }), &mut px, w, h, k);
            let row = (120.0 * k) as usize;
            let on: Vec<usize> = (0..w).filter(|x| px[(row * w + x) * 4 + 3] == 255).collect();
            assert_eq!(on[0], (40.0 * k) as usize);
            let foot = (0..h).rev().find(|y| px[(y * w + on[2]) * 4 + 3] > 0).unwrap();
            assert_eq!(foot, (150.0 * k) as usize - 1, "it stands on its baseline");
        }
    }
}
