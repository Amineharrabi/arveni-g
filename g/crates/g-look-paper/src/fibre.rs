//! A tile of construction paper: pressed fibres, tooth, and a few odd flecks.
use g_core::*;
use g_render::gpu::*;
use wgpu::*;

pub const TILE: usize = 1024;
/// Smaller copies, for pictures smaller than 1080 lines
const MIPS: u32 = 5;

struct Dice(i64);
impl Dice { fn roll(&mut self) -> f64 { self.0 += 1; hash(self.0 - 1, 501) } }

/// Short curved strands, black or white, laid over middle gray
fn strands(r: &mut Dice, count: usize, long: [f64; 2], thick: f64, alpha: f64) -> Vec<f32> {
    let mut out = vec![0.5f32; TILE * TILE];
    let mut spots: Vec<(usize, f32)> = Vec::new();
    for _ in 0..count {
        let (x, y, a, l) = (r.roll() * TILE as f64, r.roll() * TILE as f64, r.roll() * TAU, mix(long[0], long[1], r.roll()));
        let b = a + (r.roll() - 0.5) * 1.8;
        let half = thick * (0.5 + r.roll()) / 2.0;
        let (tone, strength) = (if r.roll() < 0.5 { 1.0 } else { 0.0f32 }, alpha * r.roll());
        let mid = [x + a.cos() * l * 0.5, y + a.sin() * l * 0.5];
        let end = [mid[0] + b.cos() * l * 0.5, mid[1] + b.sin() * l * 0.5];
        let at = |t: f64| { let s = 1.0 - t; [x * s * s + 2.0 * mid[0] * s * t + end[0] * t * t, y * s * s + 2.0 * mid[1] * s * t + end[1] * t * t] };
        // Best coverage of each pixel by any piece of the curve, then one coat of ink
        spots.clear();
        const PIECES: usize = 5;
        for i in 0..PIECES {
            let (p, q) = (at(i as f64 / PIECES as f64), at((i + 1) as f64 / PIECES as f64));
            let d = [q[0] - p[0], q[1] - p[1]];
            let ll = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
            let (x0, x1) = ((p[0].min(q[0]) - 1.5).floor() as i64, (p[0].max(q[0]) + 1.5).ceil() as i64);
            let (y0, y1) = ((p[1].min(q[1]) - 1.5).floor() as i64, (p[1].max(q[1]) + 1.5).ceil() as i64);
            for py in y0..=y1 { for px in x0..=x1 {
                let v = [px as f64 + 0.5 - p[0], py as f64 + 0.5 - p[1]];
                let t = clamp01((v[0] * d[0] + v[1] * d[1]) / ll);
                let c = clamp(half + 0.5 - (v[0] - d[0] * t).hypot(v[1] - d[1] * t), 0.0, (2.0 * half).min(1.0));
                if c <= 0.0 { continue; }
                let k = py.rem_euclid(TILE as i64) as usize * TILE + px.rem_euclid(TILE as i64) as usize;
                match spots.iter_mut().rev().take(48).find(|s| s.0 == k) { Some(s) => s.1 = s.1.max(c as f32), None => spots.push((k, c as f32)) }
            } }
        }
        for &(k, c) in &spots { out[k] += (tone - out[k]) * c * strength as f32; }
    }
    out
}

/// Red: how light. Green and blue: which way the surface leans. Alpha: flecks.
pub fn tile(gpu: &Gpu) -> Tex {
    let mut r = Dice(1);
    let base = strands(&mut r, 26000, [5.0, 34.0], 1.1, 0.3);
    let fleck = strands(&mut r, 900, [8.0, 30.0], 1.0, 0.85);
    let h: Vec<f32> = base.iter().map(|b| b + (r.roll() as f32 - 0.5) * 0.16).collect();
    let mut level: Vec<[f32; 4]> = (0..TILE * TILE).map(|i| {
        let (x, y) = (i % TILE, i / TILE);
        let g = |x: usize, y: usize| h[(y % TILE) * TILE + x % TILE];
        [h[i], 0.5 + (g(x + 1, y) - g(x + TILE - 1, y)) * 0.353, 0.5 + (g(x, y + 1) - g(x, y + TILE - 1)) * 0.353, fleck[i]]
    }).collect();
    let tex = gpu.texture(TILE as u32, TILE as u32, TextureFormat::Rgba8Unorm, TexOpts { mips: MIPS, ..Default::default() });
    let mut n = TILE;
    for mip in 0..MIPS {
        let bytes: Vec<u8> = level.iter().flatten().map(|x| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect();
        gpu.queue.write_texture(TexelCopyTextureInfo { texture: &tex.texture, mip_level: mip, origin: Origin3d::ZERO, aspect: TextureAspect::All }, &bytes,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n as u32 * 4), rows_per_image: None }, Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 });
        // Averaging washes the grain out, so each smaller copy gets some of its contrast back
        n /= 2;
        level = (0..n * n).map(|i| {
            let (x, y) = (i % n * 2, i / n * 2);
            let at = [y * n * 2 + x, y * n * 2 + x + 1, (y + 1) * n * 2 + x, (y + 1) * n * 2 + x + 1];
            std::array::from_fn(|c| (at.iter().map(|&k| level[k][c]).sum::<f32>() / 4.0 - 0.5) * 1.3 + 0.5)
        }).collect();
    }
    tex
}
