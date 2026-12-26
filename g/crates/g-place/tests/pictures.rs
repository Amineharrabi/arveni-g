//! Rough pictures of what grows here, for people to look at.  cargo test -p g-place --test pictures -- --ignored
//! This is a plotter, not a look: dabs and lines, only good enough to judge a shape.
mod common;
use arveni::model::*;
use common::*;
use g_core::*;
use g_place::*;

struct Plot { w: usize, h: usize, c: Vec<V3>, z: Vec<f64> }
impl Plot {
    fn new(w: usize, h: usize, back: V3) -> Plot { Plot { w, h, c: vec![back; w * h], z: vec![1e9; w * h] } }
    fn dab(&mut self, x: f64, y: f64, z: f64, rx: f64, ry: f64, turn: f64, col: V3, alpha: f64) {
        let (s, c) = turn.sin_cos();
        let m = rx.max(ry) + 1.0;
        for j in (y - m).max(0.0) as usize..((y + m).max(0.0) as usize).min(self.h) { for i in (x - m).max(0.0) as usize..((x + m).max(0.0) as usize).min(self.w) {
            let (dx, dy) = (i as f64 + 0.5 - x, j as f64 + 0.5 - y);
            let d = ((dx * c + dy * s) / rx.max(0.4)).hypot((dy * c - dx * s) / ry.max(0.4));
            let k = j * self.w + i;
            if d < 1.0 && z < self.z[k] { self.c[k] = mix3(self.c[k], col, alpha); if alpha >= 1.0 { self.z[k] = z; } }
        } }
    }
    fn line(&mut self, a: V3, b: V3, ra: f64, rb: f64, col: V3) {
        let n = (((a[0] - b[0]).hypot(a[1] - b[1]) / (ra.min(rb) * 0.6).max(0.5)).ceil() as usize).clamp(1, 400);
        for i in 0..=n { let u = i as f64 / n as f64; let r = mix(ra, rb, u).max(0.45); self.dab(mix(a[0], b[0], u), mix(a[1], b[1], u), mix(a[2], b[2], u), r, r, 0.0, col, 1.0); }
    }
    fn paste(&mut self, p: &Plot, x: usize, y: usize) { for j in 0..p.h { for i in 0..p.w { self.c[(y + j) * self.w + x + i] = p.c[j * p.w + i]; } } }
    fn save(&self, name: &str) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/g");
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join(name)).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
        let bytes: Vec<u8> = self.c.iter().flat_map(|c| c.map(|v| (clamp01(v) * 255.0) as u8)).collect();
        e.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}
/// Screen position in pixels, depth, and pixels per meter there
fn on(cam: &Cam, p: V3, w: usize, h: usize) -> (V3, f64) {
    let q = cam.project(p);
    ([(q[0] * 0.5 + 0.5) * w as f64, (0.5 - q[1] * 0.5) * h as f64, q[2]], cam.s * h as f64 * 0.5 / q[2])
}
fn draw_tree(pl: &mut Plot, cam: &Cam, t: &Tree, nodes: &[V3], leaves: &[V3], key: V3, leafy: bool) {
    let (w, h) = (pl.w, pl.h);
    let bark = match t.species { Species::Birch => [0.93, 0.9, 0.85], _ => [0.42, 0.27, 0.22] };
    for i in 1..nodes.len() {
        let ((a, ka), (b, kb)) = (on(cam, nodes[t.parent[i] as usize], w, h), on(cam, nodes[i], w, h));
        if a[2] < 0.3 || b[2] < 0.3 { continue; }
        let thin = smooth(0.03, 0.012, t.radius[i]); // white bark only on real wood
        let col = mix3(bark, [0.3, 0.2, 0.2], thin);
        pl.line(a, b, t.radius[t.parent[i] as usize] * ka, t.radius[i] * kb, col);
        let lit = add(mul(cam.r, dot(key, cam.r)), mul(cam.u, dot(key, cam.u))); // a light edge
        let r = t.radius[i];
        if r > 0.03 { let (e, _) = on(cam, mad(nodes[i], lit, r * 0.6), w, h); pl.dab(e[0], e[1], e[2] - 0.2, r * kb * 0.35, r * kb * 0.6, 0.0, mix3(col, [1.0, 0.9, 0.7], 0.5), 1.0); }
    }
    if !leafy { return; }
    let (dark, light) = match t.species { Species::Oak => ([0.05, 0.22, 0.2], [0.62, 0.7, 0.2]), Species::Pine => ([0.04, 0.17, 0.2], [0.36, 0.56, 0.33]), Species::Birch => ([0.2, 0.36, 0.16], [0.86, 0.84, 0.36]) };
    for (l, &p) in t.leaves.iter().zip(leaves) {
        let (q, k) = on(cam, p, w, h);
        if q[2] < 0.3 { continue; }
        let s = clamp01(clamp01((dot(l.n, key) + 0.35) / 1.35) * (1.0 - 0.75 * l.depth));
        pl.dab(q[0], q[1], q[2], l.size * k, l.size * k * 0.45, l.seed * TAU, mix3(dark, light, s), 1.0);
    }
}
fn draw_ground(pl: &mut Plot, cam: &Cam, land: &Land) {
    let (w, h) = (pl.w, pl.h);
    for j in 0..220 { for i in 0..420 {
        let (x, z) = (-30.0 + i as f64 * 0.15, 18.0 - j as f64 * 0.15);
        let (q, k) = on(cam, [x, land.height(x, z), z], w, h);
        if q[2] > 0.5 { let s = clamp01(dot(land.normal(x, z), land.sky.key)); pl.dab(q[0], q[1], q[2], 0.14 * k, 0.09 * k, 0.0, mix3([0.1, 0.25, 0.2], [0.5, 0.62, 0.25], s), 1.0); }
    } }
}
const SKY: V3 = [0.96, 0.78, 0.62];
fn wide() -> Cam { Cam::new([6.6, 4.9, 19.4], [0.3, 6.5, -2.0], 40.0, 16.0 / 9.0) }

/// The Gift's birch and other seeds and ages, side by side
#[test]
#[ignore = "writes pictures"]
fn many_trees() {
    let (w, h) = (300, 330);
    let mut sheet = Plot::new(w * 6, h * 3, SKY);
    let rows = [(Species::Oak, [(3, 10.0), (3, 35.0), (3, 100.0), (3, 200.0), (23, 60.0), (77, 90.0)]), (Species::Pine, [(3, 10.0), (3, 35.0), (3, 100.0), (3, 200.0), (23, 60.0), (77, 60.0)]),
        (Species::Birch, [(3, 10.0), (3, 40.0), (3, 100.0), (3, 200.0), (23, 40.0), (77, 60.0)])];
    for (j, (species, list)) in rows.into_iter().enumerate() { for (i, (seed, age)) in list.into_iter().enumerate() {
        let f = film(seed, sky(Time::Dusk), 0.3, vec![tree("t", species, age)], vec![shot(0.0, 5.0, vec![])]);
        let t = grow(&f, &f.place.things[0], [0.0; 3]);
        let mut pl = Plot::new(w, h, SKY);
        draw_tree(&mut pl, &Cam::new([1.0, 4.4, 21.0], [0.0, 6.0, 0.0], 38.0, w as f64 / h as f64), &t, &t.pos, &t.leaves.iter().map(|l| l.p).collect::<Vec<_>>(), Land::new(&f).sky.key, true);
        sheet.paste(&pl, i * w, j * h);
    } }
    sheet.save("g-place-many-trees.png");
}

/// Each species at 20, 60 and 150 years: with leaves, bare, and as leafy masses
#[test]
#[ignore = "writes pictures"]
fn trees() {
    let ages = [20.0, 60.0, 150.0];
    for (species, name) in [(Species::Oak, "oak"), (Species::Pine, "pine"), (Species::Birch, "birch")] {
        let (w, h) = (480, 480);
        let mut sheet = Plot::new(w * 3, h * 3, SKY);
        for (a, &age) in ages.iter().enumerate() {
            let f = film(11, sky(Time::Dusk), 0.3, vec![tree("t", species, age)], vec![shot(0.0, 5.0, vec![])]);
            let land = Land::new(&f);
            let t = grow(&f, &f.place.things[0], [0.0; 3]);
            let cam = Cam::new([1.0, 4.4, 21.0], [0.0, 5.8, 0.0], 36.0, 1.0);
            for part in 0..3 {
                let mut pl = Plot::new(w, h, SKY);
                for x in 0..w { let (q, _) = on(&cam, [0.0; 3], w, h); for y in q[1] as usize..h { pl.c[y * w + x] = [0.35, 0.45, 0.2]; } }
                draw_tree(&mut pl, &cam, &t, &t.pos, &t.leaves.iter().map(|l| l.p).collect::<Vec<_>>(), land.sky.key, part == 0);
                if part == 2 { for l in &t.lobes { let (q, k) = on(&cam, l.c, w, h); pl.dab(q[0], q[1], q[2] - 9.0, l.r * k, l.r * k * 0.9, 0.0, [0.1, 0.4, 0.35], 0.55); } }
                sheet.paste(&pl, a * w, part * h);
            }
            println!("{name} at {age}: {:.1} m tall, {:.1} m half width, trunk {:.2} m, {} nodes, {} leaves, {} lobes, most flex {:.2}", t.height,
                t.leaves.iter().map(|l| l.p[0].hypot(l.p[2])).fold(0.0, f64::max), t.trunk_r, t.pos.len(), t.leaves.len(), t.lobes.len(), t.flex.iter().fold(0.0, |a: f64, b| a.max(*b)));
        }
        sheet.save(&format!("g-place-{name}.png"));
    }
}

fn dir(az: f64, el: f64) -> V3 { [az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()] }
/// The film's wide view of one sky: where light, clouds and stars are, and how light falls on a ball, a tree and the hill
fn draw_sky(f: &Film, w: usize, h: usize) -> Plot {
    let (land, wind, cam) = (Land::new(f), Wind::new(f), wide());
    let (low, high, cloud, disc) = match f.place.sky.time {
        Time::Dawn => ([0.98, 0.84, 0.72], [0.66, 0.72, 0.86], [1.0, 0.93, 0.88], [1.0, 0.97, 0.85]),
        Time::Day => ([0.8, 0.9, 0.96], [0.32, 0.58, 0.86], [1.0, 1.0, 1.0], [1.0, 1.0, 0.9]),
        Time::Dusk => ([0.99, 0.72, 0.42], [0.5, 0.32, 0.56], [0.86, 0.5, 0.56], [1.0, 0.95, 0.78]),
        Time::Night => ([0.2, 0.28, 0.46], [0.05, 0.07, 0.19], [0.3, 0.37, 0.54], [0.97, 0.96, 0.88]),
    };
    let mut pl = Plot::new(w, h, high);
    for y in 0..h { for x in 0..w {
        let d = norm(sub(cam.unproject((x as f64 + 0.5) / w as f64 * 2.0 - 1.0, 1.0 - (y as f64 + 0.5) / h as f64 * 2.0, 1.0), cam.eye));
        let c = mix3(low, high, smooth(-0.02, 0.45, d[1]));
        let glow = (-(1.0 - dot(d, land.sky.light)) * 14.0).exp();
        pl.c[y * w + x] = if d[1] < 0.0 { mul(c, 0.72) } else { mix3(c, disc, glow * 0.45) };
    } }
    let mut at = |az: f64, el: f64, rx: f64, ry: f64, z: f64, col: V3, a: f64| {
        let (q, _) = on(&cam, mad(cam.eye, dir(az, el), 1000.0), w, h);
        let k = cam.s * h as f64 * 0.5;
        if q[2] > 0.0 { pl.dab(q[0], q[1], z, rx * k, ry * k, 0.0, col, a); }
    };
    for s in &land.sky.stars { at(s.az, s.el, 0.0009 + 0.0034 * s.size, 0.0009 + 0.0034 * s.size, 9e4, [1.0, 0.98, 0.92], 0.35 + 0.65 * s.size); }
    let l = land.sky.light;
    let (az, el) = (l[0].atan2(-l[2]), l[1].asin());
    let r = if f.place.sky.time == Time::Night { 0.045 } else { 0.06 };
    at(az, el, r, r, 8e4, disc, 1.0);
    if f.place.sky.time == Time::Night && f.place.sky.moon == Moon::Crescent { at(az + 0.02, el + 0.012, r * 0.92, r * 0.92, 7e4, mix3(low, high, 0.3), 1.0); }
    for c in &land.sky.clouds { for (dx, dy, s) in [(0.0, 0.0, 1.0), (-0.3, 0.6, 0.55), (0.25, 0.8, 0.6), (0.55, 0.3, 0.45)] { at(c.az + dx * c.w, c.el + dy * c.h * 0.6, c.w * s, c.h * s, 6e4, cloud, 0.55); } }
    for hl in &land.headlands { for p in hl.ridge.windows(2) { for k in 0..12 {
        let y = |p: V3| mix(SEA_LEVEL, p[1], k as f64 / 11.0);
        let ((a, _), (b, _)) = (on(&cam, [p[0][0], y(p[0]), p[0][2]], w, h), on(&cam, [p[1][0], y(p[1]), p[1][2]], w, h));
        if a[2] > 1.0 && b[2] > 1.0 { pl.line(a, b, 1.5, 1.5, mix3(low, mul(high, 0.55), 0.35 + 0.25 * hl.index as f64)); }
    } } }
    draw_ground(&mut pl, &cam, &land);
    let base = [2.6, land.height(2.6, -1.5), -1.5];
    let t = grow(f, &f.place.things[0], base);
    let p = pose(&t, &wind, 1.0);
    draw_tree(&mut pl, &cam, &t, &p.nodes, &p.leaves, land.sky.key, true);
    // A ball where the hero sits: lit by the key, with an edge from the light behind it
    let (mid, rad) = ([0.7, land.height(0.7, 1.4) + 0.7, 1.4], 0.7);
    for i in 0..9000 {
        let (a, b) = (i as f64 * 2.39996, (1.0 - 2.0 * (i as f64 + 0.5) / 9000.0).acos());
        let n = [b.sin() * a.cos(), b.cos(), b.sin() * a.sin()];
        let v = norm(sub(cam.eye, mad(mid, n, rad)));
        let lit = clamp01((dot(n, land.sky.key) + 0.32) / 1.32);
        let rim = (1.0 - dot(n, v).max(0.0)).powi(3) * (dot(n, l) * 0.7 + 0.45).max(0.0);
        let (q, k) = on(&cam, mad(mid, n, rad), w, h);
        pl.dab(q[0], q[1], q[2], 0.03 * k, 0.03 * k, 0.0, add(mix3([0.3, 0.1, 0.2], [0.98, 0.5, 0.36], lit), [rim * 0.6, rim * 0.5, rim * 0.35]), 1.0);
    }
    // Which way its shadow falls
    for i in 1..60 { let s = i as f64 * 0.1; let (x, z) = (0.7 - l[0] / l[1].max(0.12) * s * 0.35, 1.4 - l[2] / l[1].max(0.12) * s * 0.35); let (q, k) = on(&cam, [x, land.height(x, z) + 0.02, z], w, h); if s * 0.35 < 1.4 { pl.dab(q[0], q[1], q[2] - 0.3, 0.3 * k, 0.12 * k, 0.0, [0.05, 0.1, 0.2], 0.25); } }
    // The title's space
    for x in 0..w { for y in 0..h { let (u, v) = (x as f64 / w as f64 * 2.0 - 1.0, 1.0 - y as f64 / h as f64 * 2.0); if (u + 0.5).abs() < 0.37 && (v - 0.52).abs() < 0.12 && ((u + 0.5).abs() > 0.366 || (v - 0.52).abs() > 0.115) { pl.c[y * w + x] = [1.0; 3]; } } }
    pl
}
#[test]
#[ignore = "writes pictures"]
fn skies() {
    let (w, h) = (640, 360);
    let mut sheet = Plot::new(w * 3, h * 4, SKY);
    let make = |time, low, moon, clouds, stars, species, seed| film(seed, Sky { time, low, moon, clouds, stars, behind: false }, 0.3, vec![tree("t", species, 45.0)], vec![shot(0.0, 5.0, vec![])]);
    use {Amount::*, Moon::*, Species::*, Time::*};
    let list = [
        make(Dawn, true, Full, Few, None, Birch, 5), make(Dawn, false, Full, Many, None, Oak, 6), make(Day, false, Full, Few, None, Oak, 7),
        make(Day, true, Full, Many, None, Pine, 8), make(Dusk, true, Full, Few, None, Oak, 11), make(Dusk, false, Full, Many, None, Birch, 12),
        make(Night, true, Full, Few, Many, Birch, 23), make(Night, true, Crescent, Few, Many, Pine, 4), make(Night, true, Full, Many, Few, Oak, 9),
        make(Night, true, Crescent, None, Few, Oak, 31), make(Night, true, Full, None, Many, Pine, 42), make(Day, false, Full, Many, None, Birch, 14),
    ];
    for (i, f) in list.iter().enumerate() { sheet.paste(&draw_sky(f, w, h), i % 3 * w, i / 3 * h); }
    sheet.save("g-place-skies.png");
}

/// Trees leaning in a rising gust, and the gust crossing the hill from right to left
#[test]
#[ignore = "writes pictures"]
fn gust() {
    let (w, h) = (420, 380);
    let mut sheet = Plot::new(w * 4, h * 3 + 200, SKY);
    for (j, species) in [Species::Oak, Species::Pine, Species::Birch].into_iter().enumerate() {
        let f = film(23, sky(Time::Dusk), 0.15, vec![tree("t", species, 50.0)], vec![shot(0.0, 6.0, vec![event(2.0, Act::Gust { power: 1.0, dur: 2.0 })])]);
        let (t, wind, land) = (grow(&f, &f.place.things[0], [2.6, 0.0, -1.5]), Wind::new(&f), Land::new(&f));
        for (i, at) in [1.0, 2.1, 2.6, 3.4].into_iter().enumerate() {
            let p = pose(&t, &wind, at);
            let mut pl = Plot::new(w, h, SKY);
            draw_tree(&mut pl, &Cam::new([2.6, 4.4, 17.0], [2.6, 5.0, 0.0], 36.0, w as f64 / h as f64), &t, &p.nodes, &p.leaves, land.sky.key, true);
            sheet.paste(&pl, i * w, j * h);
        }
        if j == 0 { for x in 0..w * 4 { for y in 0..200 { // top to bottom is time, left to right is the hill
            let s = clamp01(wind.at([mix(-14.0, 18.0, x as f64 / (w * 4) as f64), 0.5, 2.0], 1.0 + y as f64 / 200.0 * 4.5));
            sheet.c[(h * 3 + y) * w * 4 + x] = [s, s * 0.85, 0.3 + s * 0.4];
        } } }
    }
    sheet.save("g-place-gust.png");
}

/// The sky as a map by angle, with the frames the cameras show: wide in white, close and side in color
#[test]
#[ignore = "writes pictures"]
fn sky_maps() {
    let (w, h, per) = (1400, 440, 520.0); // pixels per radian
    let mut sheet = Plot::new(w, h * 4, SKY);
    let list = [(Moon::Full, Amount::Few, Amount::Many, 23), (Moon::Crescent, Amount::Few, Amount::Many, 4), (Moon::Crescent, Amount::Many, Amount::Few, 9), (Moon::Crescent, Amount::None, Amount::Some, 12)];
    for (i, (moon, clouds, stars, seed)) in list.into_iter().enumerate() {
        let f = film(seed, Sky { time: Time::Night, low: true, moon, clouds, stars, behind: false }, 0.3, vec![], vec![shot(0.0, 5.0, vec![])]);
        let s = Land::new(&f).sky;
        let mut pl = Plot::new(w, h, [0.05, 0.07, 0.19]);
        let at = |az: f64, el: f64| ((az + 1.62) * per, h as f64 - 20.0 - el * per);
        for s in &s.stars { let (x, y) = at(s.az, s.el); let r = 0.6 + 2.6 * s.size; pl.dab(x, y, 9.0, r, r, 0.0, [1.0, 0.98, 0.9], 0.35 + 0.65 * s.size); }
        for c in &s.clouds { let (x, y) = at(c.az, c.el); pl.dab(x, y, 8.0, c.w * per, c.h * per, 0.0, [0.35, 0.42, 0.6], 0.7); }
        let (x, y) = at(s.light[0].atan2(-s.light[2]), s.light[1].asin());
        pl.dab(x, y, 7.0, 0.045 * per, 0.045 * per, 0.0, [0.97, 0.96, 0.88], 1.0);
        for (cam, col) in [(wide(), [1.0, 1.0, 1.0]), (Cam::new([2.05, 4.2, 6.4], [0.28, 4.05, 1.4], 32.0, 16.0 / 9.0), [1.0, 0.6, 0.5]), (Cam::new([0.0, 4.3, 7.4], [-4.15, 4.5, 0.5], 36.0, 16.0 / 9.0), [0.5, 0.9, 0.7])] {
            for k in 0..800 { let u = (k % 200) as f64 / 100.0 - 1.0; let (a, b) = match k / 200 { 0 => (u, 1.0), 1 => (u, -1.0), 2 => (1.0, u), _ => (-1.0, u) };
                let d = norm(sub(cam.unproject(a, b, 1.0), cam.eye)); let (x, y) = at(d[0].atan2(-d[2]), d[1].asin()); pl.dab(x, y, 1.0, 0.9, 0.9, 0.0, col, 0.6); }
        }
        for k in 0..100 { let u = k as f64 / 100.0; for (a, b) in [(mix(-0.9, -0.32, u), 0.19), (mix(-0.9, -0.32, u), 0.36)] { let (x, y) = at(a, b); pl.dab(x, y, 1.0, 0.8, 0.8, 0.0, [1.0, 0.9, 0.3], 1.0); } }
        sheet.paste(&pl, 0, i * h);
        println!("{moon:?} moon, {stars:?} stars: {} stars, {} clouds", s.stars.len(), s.clouds.len());
    }
    sheet.save("g-place-sky-maps.png");
}

/// The opening shots of the two films
#[test]
#[ignore = "writes pictures"]
fn films() {
    let mut sheet = Plot::new(960, 1080, SKY);
    for (i, name) in ["the-hat", "the-gift"].into_iter().enumerate() { sheet.paste(&draw_sky(&read(name), 960, 540), 0, i * 540); }
    sheet.save("g-place-films.png");
}
