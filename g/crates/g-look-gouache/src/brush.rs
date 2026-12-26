//! The brushes. Each is a small picture of one stroke: where paint sticks, and how thick it lies.
use g_core::*;
use g_render::gpu::*;
use rayon::prelude::*;
use wgpu::*;

pub const BRUSHES: usize = 16;
/// Broad brushes for open ground. They cover a large part of a picture, so one has to see their single hairs.
pub const BROAD: usize = 8;

/// `x` runs along the stroke from 0 to 1, `y` across it from -1 to 1. Returns coverage and thickness.
fn bristles(brush: usize, x: f64, y: f64) -> [f64; 2] {
    let (s, ay) = (brush as f64 * 13.1, y.abs());
    let hair = 0.5 + 0.5 * (noise(y * 11.0 + s, x * 1.3 + s, 0.0) * 0.65 + noise(y * 27.0 + s, x * 2.6, 0.0) * 0.45);
    let (a, h) = if brush < 10 { // flat bristle brush, runs dry toward the end
        let (from, to) = (0.05 + 0.05 * noise(y * 5.0, s, 0.0), 0.95 - 0.2 * noise(y * 7.0, s + 5.0, 0.0).abs());
        let a = smooth(from - 0.035, from + 0.025, x) * (1.0 - smooth(to - 0.09, to + 0.03, x)) * (1.0 - smooth(0.8, 0.98, ay + 0.1 * noise(x * 6.0, s, 0.0)));
        (a * smooth(-0.02, 0.2, hair + 0.42 - x * (0.35 + 0.05 * (brush % 5) as f64)), hair * 0.8 + 0.32 * smooth(0.55, 0.86, ay) + 0.25 * (1.0 - smooth(0.0, 0.14, x)))
    } else if brush < 13 { // rigger: one flick from thick to thin
        let w = 0.92 * (1.0 - x).powf(0.75) * smooth(-0.02, 0.1, x);
        (1.0 - smooth(w * 0.72, w + 0.04, ay), 0.4 + 0.5 * hair)
    } else { // filbert: a dab for leaves and petals
        let w = (1.0 - (x * 2.0 - 1.0).powi(2)).max(0.0).sqrt() * (0.98 - 0.35 * x) + 0.09 * noise(x * 7.0 + s, y * 3.0, 0.0);
        ((1.0 - smooth(w * 0.76, w + 0.05, ay)) * smooth(0.0, 0.05, x) * smooth(0.0, 0.22, hair + 0.3 - 0.25 * x), hair * 0.7 + 0.45 * smooth(w * 0.4, w * 0.8, ay))
    };
    [clamp01(a), clamp01(h)]
}

/// A flat brush as wide as a hand. Its hairs stick together in strands, each strand runs dry at its own place, and paint
/// is pushed out to both sides, where it stands up as a ridge.
fn strands(brush: usize, x: f64, y: f64) -> [f64; 2] {
    let (s, ay) = (brush as f64 * 17.3 + 5.0, y.abs());
    let bent = y + 0.03 * noise(x * 2.2, s, 1.0) + 0.012 * noise(x * 7.0, y * 3.0, s);
    let strand = 0.5 + 0.5 * noise(bent * 9.0, s, x * 0.5);
    let hair = 0.5 + 0.5 * (0.55 * noise(bent * 34.0, s, x * 1.1) + 0.45 * noise(bent * 90.0, s, x * 2.5));
    // Nobody sets a brush down squarely
    let slant = 0.05 * noise(s, 2.0, 3.0) * y + 0.04 * ay * ay;
    let from = 0.05 + slant + 0.022 * noise(bent * 7.0, s, 2.0) + 0.012 * noise(bent * 40.0, s, 3.0);
    let dry = 0.55 + 0.05 * (brush % 5) as f64 + 0.3 * (strand - 0.35);
    let to = 0.97 + slant - 0.09 * ay * ay - 0.13 * noise(bent * 6.0, s, 4.0).abs() - 0.07 * noise(bent * 30.0, s, 5.0).abs();
    let side = 0.93 + 0.035 * noise(x * 5.0, s, 6.0 * y.signum()) + 0.02 * noise(x * 31.0, s, 7.0 * y.signum());
    let a = smooth(from - 0.008, from + 0.008, x) * smooth(to + 0.008, to - 0.008, x) * smooth(side + 0.012, side - 0.022, ay)
        * smooth(-0.1, 0.06, hair + 0.62 - 1.7 * (x - dry).max(0.0) / (1.0 - dry).max(0.1));
    [clamp01(a), clamp01(0.18 + 0.34 * hair + 0.2 * strand + 0.5 * smooth(side - 0.13, side - 0.03, ay) * smooth(side + 0.02, side - 0.03, ay) + 0.4 * smooth(0.12, 0.05, x) * (1.0 - 0.5 * hair))]
}

pub fn make(gpu: &Gpu) -> TextureView { bake(gpu, BRUSHES, [256, 64], 7, bristles) }
pub fn broad(gpu: &Gpu) -> TextureView { bake(gpu, BROAD, [1024, 256], 9, strands) }

/// Draw all brushes of a kind, and each again at half the size, and so on
fn bake(gpu: &Gpu, brushes: usize, [wide, high]: [usize; 2], mips: u32, picture: fn(usize, f64, f64) -> [f64; 2]) -> TextureView {
    let tex = gpu.texture(wide as u32, high as u32, TextureFormat::Rg8Unorm, TexOpts { layers: brushes as u32, mips, ..Default::default() });
    let pictures: Vec<Vec<(usize, usize, Vec<u8>)>> = (0..brushes).into_par_iter().map(|b| {
        let (mut w, mut h) = (wide, high);
        let mut img: Vec<[f64; 2]> = (0..w * h).map(|i| picture(b, ((i % w) as f64 + 0.5) / w as f64, ((i / w) as f64 + 0.5) / h as f64 * 2.0 - 1.0)).collect();
        (0..mips).map(|_| {
            let bytes = img.iter().flatten().map(|v| (v * 255.0) as u8).collect();
            let done = (w, h, bytes);
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let at = |x: usize, y: usize| img[y.min(h - 1) * w + x.min(w - 1)];
            img = (0..nw * nh).map(|i| {
                let (x, y) = (i % nw * 2, i / nw * 2);
                let q = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                std::array::from_fn(|c| q.iter().map(|p| p[c]).sum::<f64>() / 4.0)
            }).collect();
            (w, h) = (nw, nh);
            done
        }).collect()
    }).collect();
    for (layer, mips) in pictures.iter().enumerate() { for (level, (w, h, bytes)) in mips.iter().enumerate() {
        gpu.queue.write_texture(TexelCopyTextureInfo { texture: &tex.texture, mip_level: level as u32, origin: Origin3d { x: 0, y: 0, z: layer as u32 }, aspect: TextureAspect::All },
            bytes, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(*w as u32 * 2), rows_per_image: None }, Extent3d { width: *w as u32, height: *h as u32, depth_or_array_layers: 1 });
    } }
    tex.texture.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..Default::default() })
}
