//! Contact sheets drawn in plain software, to judge acting and framing without a renderer.
//! cargo run --release -p g-world --example sheet -- FILM OUT_DIR [PREFIX] [shot[:from-to]] [cells] [width]
use g_core::*;
use g_world::*;
use rayon::prelude::*;

struct Raster { w: usize, h: usize, z: Vec<f32>, c: Vec<[f32; 3]> }
impl Raster {
    fn new(w: usize, h: usize) -> Self { Raster { w, h, z: vec![f32::MAX; w * h], c: vec![[0.0; 3]; w * h] } }
    /// Corners are x, y in pixels and depth. `shade` gets the weights of the three corners.
    fn tri(&mut self, p: [V3; 3], shade: impl Fn(f64, f64, f64) -> Option<V3>) {
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area.abs() < 1e-9 || !area.is_finite() { return; }
        let lo = |k: usize| p.iter().map(|q| q[k]).fold(f64::MAX, f64::min).max(0.0) as usize;
        let hi = |k: usize, n: usize| (p.iter().map(|q| q[k]).fold(f64::MIN, f64::max).ceil().max(0.0) as usize).min(n);
        for y in lo(1)..hi(1, self.h) { for x in lo(0)..hi(0, self.w) {
            let q = [x as f64 + 0.5, y as f64 + 0.5];
            let e = |a: V3, b: V3| ((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])) / area;
            let (a, b, c) = (e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1]));
            if a < 0.0 || b < 0.0 || c < 0.0 { continue; }
            let z = (a * p[0][2] + b * p[1][2] + c * p[2][2]) as f32;
            let i = y * self.w + x;
            if z >= self.z[i] { continue; }
            if let Some(v) = shade(a, b, c) { self.z[i] = z; self.c[i] = v.map(|x| x as f32); }
        } }
    }
}

struct View<'a> { r: Raster, cam: Cam, key: V3, shadow: Option<(&'a Raster, M4)> }
impl View<'_> {
    fn to(&self, p: V3) -> Option<V3> {
        let q = self.cam.project(p);
        if q[2] < 0.1 { return None; }
        Some([(q[0] * 0.5 + 0.5) * self.r.w as f64, (0.5 - q[1] * 0.5) * self.r.h as f64, q[2]])
    }
    fn lit(&self, p: V3, n: V3) -> f64 {
        let Some((s, m)) = self.shadow else { return 1.0 };
        if dot(n, self.key) <= 0.0 { return 0.0; }
        let q = sun(m, s, mad(p, n, 0.02));
        let (x, y) = (q[0] as isize, q[1] as isize);
        if x < 0 || y < 0 || x >= s.w as isize || y >= s.h as isize { return 1.0; }
        if q[2] > s.z[y as usize * s.w + x as usize] as f64 + 0.03 { 0.0 } else { 1.0 }
    }
    fn face(&mut self, p: [V3; 3], n: [V3; 3], color: V3, glow: f64) {
        let (Some(a), Some(b), Some(c)) = (self.to(p[0]), self.to(p[1]), self.to(p[2])) else { return };
        let me = &*self as *const Self;
        // the raster is written, everything `lit` reads stays the same
        let me = unsafe { &*me };
        self.r.tri([a, b, c], |x, y, z| {
            let mixv = |v: [V3; 3]| add(mul(v[0], x), add(mul(v[1], y), mul(v[2], z)));
            let (n, p) = (norm(mixv(n)), mixv(p));
            let form = dot(n, me.key).max(0.0) * me.lit(p, n);
            let light = add(mul([0.46, 0.5, 0.62], 0.75 + 0.25 * n[1]), mul([0.72, 0.66, 0.55], form));
            Some(std::array::from_fn(|k| mix(color[k] * light[k], color[k], glow)))
        });
    }
    fn patch(&mut self, p: &Patch, color: V3, glow: f64) {
        for j in 0..p.nv - 1 { for i in 0..p.nu - 1 {
            let a = j * p.nu + i;
            let (b, c, d) = (a + 1, a + p.nu, a + p.nu + 1);
            for t in [[a, b, d], [a, d, c]] { self.face(t.map(|k| p.p[k]), t.map(|k| p.n[k]), color, glow); }
        } }
    }
}
fn sun(m: M4, s: &Raster, p: V3) -> V3 {
    let g = |r: usize| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
    [(g(0) * 0.5 + 0.5) * s.w as f64, (0.5 - g(1) * 0.5) * s.h as f64, g(2) * 30.0]
}

fn paint(w: &World, mat: Mat, tint: u8) -> (V3, f64) {
    let t = &w.tints()[tint as usize];
    let skin = t.skin.unwrap_or(hex("#ee6a4d"));
    match mat {
        Mat::Grass => (hex("#6d9a45"), 0.0), Mat::Leaf => (hex("#4f8a3f"), 0.0), Mat::Bark => (hex("#7a5238"), 0.0),
        Mat::Skin => (skin, 0.0), Mat::Spot => (mul(skin, 0.68), 0.0), Mat::Blush => (mix3(skin, hex("#f2627a"), 0.6), 0.1), Mat::Sucker => (mix3(skin, [1.0; 3], 0.5), 0.0),
        Mat::Eye | Mat::Light => (t.eye.unwrap_or([0.97, 0.96, 0.92]), 0.2), Mat::Pupil => (t.mark.unwrap_or(hex("#1a1426")), 0.3), Mat::Glint => ([1.0; 3], 1.0), Mat::Line => (t.mark.unwrap_or(hex("#4a1626")), 0.3),
        Mat::Felt => (t.felt.unwrap_or(hex("#2c3660")), 0.0), Mat::Band => (t.band.unwrap_or(hex("#f0dcb4")), 0.0), Mat::Lining => (hex("#7a3b3b"), 0.0), _ => ([0.5; 3], 0.0),
    }
}

fn draw(w: &World, t: f64, width: usize) -> (usize, usize, Vec<u8>) {
    const SS: usize = 2;
    let film = w.film();
    let height = width * film.size[1] as usize / film.size[0] as usize;
    let s = w.at(t);
    let key = w.sky().key;
    let middle = s.actors.get(s.focus).map_or([0.7, 3.0, 1.4], |a| a.root);
    let m = ortho(middle, mul(key, -1.0), 7.0, 30.0);
    let mut map = Raster::new(1400, 1400);
    let mut cast = |p: &Patch| for j in 0..p.nv - 1 { for i in 0..p.nu - 1 {
        let a = j * p.nu + i;
        for f in [[a, a + 1, a + p.nu + 1], [a, a + p.nu + 1, a + p.nu]] { let q = f.map(|k| sun(m, &Raster { w: 1400, h: 1400, z: vec![], c: vec![] }, p.p[k])); map.tri(q, |_, _, _| Some([0.0; 3])); }
    } };
    for a in &s.actors { a.patches.iter().for_each(&mut cast); }
    for h in &s.props { h.patches.iter().for_each(&mut cast); }
    let mut v = View { r: Raster::new(width * SS, height * SS), cam: s.cam, key, shadow: Some((&map, m)) };
    use arveni::model::{Species, Time};
    let (up, low, sea, ground) = match w.sky().time {
        Time::Night => (hex("#1b2450"), hex("#4d6a9c"), hex("#2c4470"), hex("#3e6a58")), Time::Dusk => (hex("#a85a7c"), hex("#f6b46a"), hex("#7d6a92"), hex("#7c9a48")),
        Time::Dawn => (hex("#9db4d6"), hex("#f7cfb0"), hex("#8fa9bd"), hex("#7fa65a")), Time::Day => (hex("#5fa3dc"), hex("#cfe6f2"), hex("#4f8fb8"), hex("#77a84c")),
    };
    for y in 0..v.r.h { for x in 0..v.r.w {
        let d = norm(sub(s.cam.unproject((x as f64 + 0.5) / v.r.w as f64 * 2.0 - 1.0, 1.0 - (y as f64 + 0.5) / v.r.h as f64 * 2.0, 1.0), s.cam.eye));
        let mut c = if d[1] > 0.0 { mix3(low, up, (d[1] * 2.6).min(1.0)) } else { sea };
        if d[1] > 0.0 && dot(d, w.sky().light) > 0.9965 { c = [1.0, 0.97, 0.85]; }
        v.r.c[y * v.r.w + x] = c.map(|x| x as f32);
    } }
    for h in w.headlands() { for q in h.ridge.windows(2) {
        let (a, b) = (q[0], q[1]);
        let down = |p: V3| [p[0], -60.0, p[2]];
        let c = mix3(low, [0.35, 0.3, 0.5], 0.35 + 0.15 * h.index as f64);
        for f in [[a, b, down(b)], [a, down(b), down(a)]] { v.face(f, [[0.0, 1.0, 0.0]; 3], c, 1.0); }
    } }
    let mut hill = w.hill().clone();
    for (p, _) in hill.p.iter_mut().zip(0..) { p[1] += 0.0; }
    v.patch(&hill, ground, 0.0);
    // Short blades give the ground a scale and show who presses it down
    for q in w.scatter(s.shot, 5000, 5, 1.6, 30.0) {
        let k = w.trample(&s, q[0], q[1]) * 0.17;
        let p = [q[0], w.height(q[0], q[1]), q[1]];
        let tip = add(p, [w.wind_dir()[0] * k * (0.3 + s.gust), k, 0.0]);
        let side = mul(s.cam.r, 0.02);
        v.face([sub(p, side), add(p, side), tip], [[0.0, 1.0, 0.0]; 3], mul(ground, 0.8 + 0.5 * q[2]), 0.0);
    }
    for (tree, pose) in w.trees().iter().zip(&s.trees) {
        let bark = if tree.species == Species::Birch { hex("#d8d2c6") } else { hex("#7a5238") };
        for i in 1..pose.nodes.len() {
            let (a, b) = (pose.nodes[tree.parent[i] as usize], pose.nodes[i]);
            let to = norm(sub(s.cam.eye, a));
            let side = norm(cross(sub(b, a), to));
            let (p, q) = (mul(side, tree.radius[tree.parent[i] as usize]), mul(side, tree.radius[i]));
            for f in [[sub(a, p), add(a, p), add(b, q)], [sub(a, p), add(b, q), sub(b, q)]] { v.face(f, [norm(sub(to, side)), norm(add(to, side)), to], bark, 0.0); }
        }
        let leaf = match tree.species { Species::Birch => hex("#8cae5a"), Species::Pine => hex("#3b6b4c"), _ => hex("#4f8a3f") };
        for (l, p) in tree.leaves.iter().zip(&pose.leaves) {
            let a = norm(cross(l.n, [0.3, 1.0, 0.2]));
            let b = cross(a, l.n);
            let (a, b) = (mul(a, l.size * 0.8), mul(b, l.size * 0.8));
            v.face([sub(*p, a), add(*p, b), add(*p, a)], [l.n; 3], mul(leaf, 1.0 - 0.35 * l.depth), 0.0);
            v.face([sub(*p, a), sub(*p, b), add(*p, a)], [l.n; 3], mul(leaf, 1.0 - 0.35 * l.depth), 0.0);
        }
    }
    for a in &s.actors {
        for p in &a.patches { let (c, g) = paint(w, p.mat, p.tint); v.patch(p, c, g); }
        let mut discs = Mesh::default();
        for d in &a.discs { discs.disc(d); }
        for t in discs.a.chunks(STRIDE * 3) {
            let at = |i: usize| std::array::from_fn(|k| t[i * STRIDE + k] as f64);
            let n = |i: usize| std::array::from_fn(|k| t[i * STRIDE + 3 + k] as f64);
            v.face([at(0), at(1), at(2)], [n(0), n(1), n(2)], paint(w, Mat::Sucker, a.tint).0, 0.0);
        }
    }
    for h in &s.props { for p in &h.patches { let (c, g) = paint(w, p.mat, p.tint); v.patch(p, c, g); } }
    for l in &s.loose { let a = [l.spin.cos() * l.size, l.tilt.sin() * l.size, l.spin.sin() * l.size]; v.face([sub(l.p, a), add(l.p, [0.0, l.size, 0.0]), add(l.p, a)], [key; 3], hex("#7fae4a"), 0.3); }
    if let Some(title) = &s.title {
        let n = title.letters.len() as f64;
        for (i, l) in title.letters.iter().enumerate() {
            if l.alpha < 0.05 || l.ch == ' ' { continue; }
            let (x, y) = ((i as f64 - (n - 1.0) / 2.0) * 0.62 + l.dx, l.dy);
            let (sa, ca) = l.rot.sin_cos();
            let c = |a: f64, b: f64| title.place(x + a * ca - b * sa, y + a * sa + b * ca);
            let q = [c(-0.24, -0.35), c(0.24, -0.35), c(0.24, 0.35), c(-0.24, 0.35)];
            for f in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] { v.face(f, [key; 3], mul([1.0, 0.95, 0.85], l.alpha.max(0.4)), 1.0); }
        }
    }
    let mut out = vec![0u8; width * height * 3];
    for y in 0..height { for x in 0..width { for k in 0..3 {
        let mut sum = 0.0;
        for j in 0..SS { for i in 0..SS { sum += v.r.c[(y * SS + j) * v.r.w + x * SS + i][k]; } }
        out[(y * width + x) * 3 + k] = (sum / (SS * SS) as f32 * 255.0).clamp(0.0, 255.0) as u8;
    } } }
    write_time(&mut out, width, height, t);
    (width, height, out)
}

fn write_time(out: &mut [u8], w: usize, h: usize, t: f64) {
    const DIGITS: [u16; 11] = [0b111101101101111, 0b010110010010111, 0b111001111100111, 0b111001111001111, 0b101101111001001, 0b111100111001111, 0b111100111101111, 0b111001001001001, 0b111101111101111, 0b111101111001111, 0b000000000000010];
    for (i, c) in format!("{t:.2}").chars().enumerate() {
        let d = DIGITS[c.to_digit(10).map_or(10, |d| d as usize)];
        for y in 0..5 { for x in 0..3 { for j in 0..3 { for k in 0..3 {
            let on = d >> (14 - (y * 3 + x)) & 1 == 1;
            let p = (((h - 22 + y * 3 + j) * w) + 6 + i * 12 + x * 3 + k) * 3;
            if on && p + 2 < out.len() { out[p..p + 3].copy_from_slice(&[255, 255, 255]); }
        } } } }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let film = arveni::read(&std::fs::read_to_string(&a[0]).expect("a film")).unwrap_or_else(|e| { e.iter().for_each(|p| eprintln!("{p}")); std::process::exit(1) });
    let prefix = a.get(2).cloned().unwrap_or_else(|| "sheet".into());
    let cells: usize = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(9);
    let width: usize = a.get(5).and_then(|x| x.parse().ok()).unwrap_or(640);
    let start = std::time::Instant::now();
    let w = build(film, Motion::default());
    println!("built in {:?}", start.elapsed());
    let pick = a.get(3).filter(|s| *s != "all").cloned();
    for shot in &w.film().shots {
        let (mut from, mut to) = (0.0, shot.dur);
        if let Some(p) = &pick {
            let (name, range) = p.split_once(':').unwrap_or((p, ""));
            if name != shot.name { continue; }
            if let Some((x, y)) = range.split_once('-') { from = x.parse().unwrap_or(0.0); to = y.parse().unwrap_or(to); }
        }
        let pics: Vec<_> = (0..cells).into_par_iter().map(|i| draw(&w, shot.start + mix(from, to.min(shot.dur - 0.02), i as f64 / (cells - 1).max(1) as f64), width)).collect();
        let (pw, ph) = (pics[0].0, pics[0].1);
        let cols = if cells <= 2 { cells } else if cells <= 4 { 2 } else if pw > ph { 3 } else { 5 };
        let rows = cells.div_ceil(cols);
        let mut sheet = vec![20u8; pw * cols * ph * rows * 3];
        for (i, (_, _, p)) in pics.iter().enumerate() { for y in 0..ph {
            let o = (((i / cols) * ph + y) * pw * cols + (i % cols) * pw) * 3;
            sheet[o..o + pw * 3].copy_from_slice(&p[y * pw * 3..(y + 1) * pw * 3]);
        } }
        let name = format!("{}/{prefix}-{}.png", a[1], shot.name);
        let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&name).expect("a writable folder")), (pw * cols) as u32, (ph * rows) as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().and_then(|mut h| h.write_image_data(&sheet)).expect("a picture");
        println!("{name}  {:?}", start.elapsed());
    }
}
