//! What is put on the table before a shot and not touched again: the slab people stand on, and everything between it and the board.
//! Only the rolls of the sea are pushed on now and then.
use super::{clays::*, table::Table};
use crate::shade::aim;
use arveni::model::{LandForm, Moon, Time};
use g_core::*;

/// A grid of points as triangles. `at(u, v)` gives a point and what the shader should know about it: tone, and a place on the piece in meters.
/// The side away from `inside` is the outer one.
pub fn sheet(out: &mut Mesh, code: f32, [nu, nv]: [usize; 2], inside: V3, wrap: bool, at: impl Fn(f64, f64) -> (V3, V3)) {
    let all: Vec<V3> = (0..nu * nv).map(|k| at((k % nu) as f64 / (nu - 1) as f64, (k / nu) as f64 / (nv - 1) as f64).1).collect();
    let p = Patch::build(Mat::Plain, Piece::Hill, nu, nv, PatchSpec { outward: Some(inside), wrap }, |u, v| at(u, v).0);
    lay(out, &p, &all, code);
}
/// Triangles of a patch, with what the shader should know about each point
pub fn lay(out: &mut Mesh, p: &Patch, about: &[V3], code: f32) {
    for j in 0..p.nv - 1 { for i in 0..p.nu - 1 {
        let (a, c) = (j * p.nu + i, (j + 1) * p.nu + i);
        for k in [a, a + 1, c + 1, a, c + 1, c] { out.v(p.p[k], p.n[k], code, about[k]); }
    } }
}
pub fn code(own: u8, bit: Bit, seed: usize) -> f32 { bit as u8 as f32 + 32.0 * own as f32 + 8192.0 * (seed % 2000) as f32 }

/// The slab. Its second number says how many times farther a place would be on a real plain than it is on the table.
pub fn ground(stage: &dyn Stage, t: &Table, own: u8) -> Mesh {
    let (mut out, code) = (Mesh::default(), code(own, Bit::Ground, 0));
    let real = stage.film().place.page.is_some() || stage.plain().is_some();
    if real || stage.film().place.land.form != LandForm::Flat {
        let p = stage.hill();
        lay(&mut out, p, &vec![[0.0, 1.0, 0.0]; p.p.len()], code);
        return out;
    }
    // Rows get closer to each other where the lens is, and again where the table rises
    let (near, end) = (-3.0, 1.04 * t.deep);
    let place = |u: f64, v: f64| {
        let d = near + (end - near) * v.powf(1.35);
        let x = (2.0 * u - 1.0) * (t.wide * (0.25 + 0.75 * clamp01(d / t.deep)) + 4.0);
        add(t.eye, add(mul(t.ahead, d), mul(t.right, x)))
    };
    sheet(&mut out, code, [150, 130], [t.eye[0], -900.0, t.eye[2]], false, |u, v| {
        let p = place(u, v);
        let (y, far) = t.plain(stage, p[0], p[2]);
        ([p[0], y, p[2]], [0.0, far / (p[0] - t.eye[0]).hypot(p[2] - t.eye[2]).max(0.1), 0.0])
    });
    out
}

/// The board itself, all around, and closed far above
pub fn board(t: &Table, own: u8) -> Mesh {
    let mut out = Mesh::default();
    let b = &t.board;
    sheet(&mut out, code(own, Bit::Board, 0), [181, 40], [b.o[0], 900.0, b.o[2]], true, |u, v| {
        let (az, up) = (u * TAU, v * 40.0);
        // Rows up to where it leans over, then arcs of the ball
        let (y, k) = if v < 0.3 { (mix(-30.0, b.top, v / 0.3), 1.0) } else { let a = (up - 12.0) / 27.0 * 0.249 * TAU; (b.top + b.r * a.sin(), a.cos()) };
        let p = [b.o[0] + b.r * k * az.sin(), b.o[1] + y, b.o[2] - b.r * k * az.cos()];
        (p, [0.0, az * b.r, y])
    });
    out
}

/// How often the rolls of the sea are laid down differently before they are where they were
pub const TIDES: usize = 4;

/// Everything beyond the slab, for one position of the rolls: water or slopes, land on the horizon, sun or moon, stars and clouds
pub fn far(stage: &dyn Stage, t: &Table, own: u8, tide: usize) -> Mesh {
    let mut out = Mesh::default();
    let (film, sky) = (stage.film(), stage.sky());
    let place = &film.place;
    rows(&mut out, stage, t, own, tide);
    let toward = |n: V3, high: f64| mul(n, high);

    // Land: a slab with a rubbed edge, pressed on. Nearer land lies on top of the farther.
    for h in stage.headlands() { if h.ridge.len() > 1 {
        let thick = (0.1 + 0.07 * h.index as f64) * t.deep / 24.0;
        let wide = (h.ridge.len() - 1) * 2 + 1;
        let top = |u: f64| { let r = sub(spline(&h.ridge, u), [0.0, t.eye[1], 0.0]); let flat = r[0].hypot(r[2]); (r[0].atan2(-r[2]), (r[1] / flat).atan() + 0.0016 * noise(u * 60.0, h.index as f64, 3.0)) };
        const ROWS: [[f64; 2]; 8] = [[0.0, 0.0], [0.0, 0.5], [0.0011, 0.85], [0.0035, 1.0], [0.02, 1.0], [0.045, 1.0], [0.07, 1.0], [0.11, 1.0]];
        sheet(&mut out, code(own, if h.index % 2 == 1 { Bit::Coast } else { Bit::Land }, h.index * 7 + 3), [wide, ROWS.len()], t.on(0.5 * (top(0.0).0 + top(1.0).0), 0.0).0, false, |u, v| {
            let ([low, high], (az, el)) = (ROWS[(v * 7.0).round() as usize], top(u));
            let (p, n, d) = t.on(az, (el - low).max(-0.12));
            (add(p, toward(n, thick * high)), [0.0, az * d, (el - low) * d])
        });
    } }

    // Sun or moon: a slab pressed on the board, round for whoever looks from the lens
    let (az, el) = (sky.light[0].atan2(-sky.light[2]), clamp(sky.light[1], -1.0, 1.0).asin());
    let size: f64 = match sky.time { Time::Dusk => 0.068, Time::Dawn => 0.06, Time::Day => 0.055, Time::Night => 0.05 };
    let crescent = sky.time == Time::Night && sky.moon == Moon::Crescent;
    let up = [0.0, 1.0, 0.0];
    let d = aim(az, el);
    let (x, y) = { let x = norm(cross(d, up)); if len(x) < 0.5 { ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0]) } else { (x, cross(x, d)) } };
    // A point of the disc, from its middle in radii
    let disc = |q: [f64; 2], high: f64| { let r = size.tan(); let (p, n, far) = t.board.hit(t.eye, norm(add(d, add(mul(x, q[0] * r), mul(y, q[1] * r))))); (add(p, toward(n, high * far)), [0.0, q[0] * r * far, q[1] * r * far]) };
    if !place.sky.behind || place.fog < 0.95 {
        let wobble = |a: f64| 1.0 + 0.012 * (a * 3.0 + 1.0).sin() + 0.008 * (a * 7.0).sin();
        const RIM: [[f64; 2]; 9] = [[1.0, 0.0], [1.0, 0.0022], [0.985, 0.0036], [0.955, 0.0044], [0.88, 0.0048], [0.7, 0.0045], [0.45, 0.0043], [0.2, 0.0043], [0.0, 0.0043]];
        let edge = |a: f64, k: f64| -> [f64; 2] {
            let (s, c) = a.sin_cos();
            if !crescent { return [c * k * wobble(a), s * k * wobble(a)]; }
            // Its inner side is the edge of another round piece that was cut out
            let (outer, m) = ([c, s], [-0.42, -0.18]);
            let (px, py) = if (c - 0.46) * (c - 0.46) + (s - 0.2) * (s - 0.2) > 0.86 { (outer[0], outer[1]) } else { let l = (c - 0.46).hypot(s - 0.2).max(1e-6); (0.46 + (c - 0.46) / l * 0.93, 0.2 + (s - 0.2) / l * 0.93) };
            // The middle of such a shape is a curve and not a point
            let to = if px.hypot(py) > 0.99 { let k = [px * 0.78 + m[0] * 0.05, py * 0.78 + m[1] * 0.05]; k } else { [(px * 1.0 - 0.12 * (1.0 - py.abs())), py * 0.98] };
            [mix(to[0], px, k), mix(to[1], py, k)]
        };
        sheet(&mut out, code(own, Bit::Light, 5), [65, RIM.len()], mad(disc([0.0; 2], 0.0).0, d, 3.0), true, |u, v| { let [k, high] = RIM[(v * 8.0).round() as usize]; disc(edge(u * TAU, k), high) });
        if sky.time == Time::Night && !crescent {
            // Its dark seas are pressed on too, roughly where they are
            for (i, [cx, cy, r]) in [[-0.3, 0.36, 0.34], [0.22, 0.4, 0.2], [0.4, 0.14, 0.25], [-0.55, -0.02, 0.27], [-0.22, -0.3, 0.2], [0.62, -0.08, 0.13], [0.3, -0.12, 0.15]].into_iter().enumerate() {
                sheet(&mut out, code(own, Bit::Seas, 11 + i), [21, 4], mad(disc([cx, cy], 0.0).0, d, 3.0), true, |u, v| {
                    let ([k, high], a) = ([[1.0, 0.0040], [0.96, 0.0056], [0.6, 0.0059], [0.0, 0.0059]][(v * 3.0).round() as usize], u * TAU);
                    let k = k * r * (1.0 + 0.12 * (a * 2.0 + i as f64 * 2.0).sin() + 0.07 * (a * 5.0 + i as f64).sin());
                    disc([cx + a.cos() * k, cy + a.sin() * k], high)
                });
            }
        }
    }

    // Stars are pellets. A hand gets tired of them, so only the brighter ones are there.
    for (i, s) in sky.stars.iter().take(110).enumerate() {
        let (c, n, far) = t.on(s.az, s.el);
        let r = far * (0.0011 + 0.0019 * s.size.min(1.0));
        let (a, b) = { let a = norm(cross(n, up)); let a = if len(a) < 0.5 { [1.0, 0.0, 0.0] } else { a }; (a, cross(a, n)) };
        sheet(&mut out, code(own, Bit::Star, 40 + i), [9, 4], sub(c, n), true, |u, v| {
            let (w, high) = [(1.0, 0.0), (0.93, 0.3), (0.6, 0.5), (0.0, 0.52)][(v * 3.0).round() as usize];
            let (s, k) = (u * TAU).sin_cos();
            (add(c, add(mul(n, r * high), add(mul(a, k * w * r), mul(b, s * w * r)))), [0.0, k * w, s * w])
        });
    }

    // Clouds hang in front of the board, each on its own wires
    for (i, c) in sky.clouds.iter().enumerate() {
        let h = |k: usize| hash(i as i64 * 31 + k as i64, (c.seed * 7.0) as i64);
        let (at, n, far) = t.on(c.az, c.el);
        let off = (0.055 + 0.03 * h(9)) * t.deep;
        let (c0, far) = (mad(at, aim(c.az, c.el), -off), (far - off).max(1.0));
        let a = norm(cross(aim(c.az, 0.0), up));
        let (wide, tall) = (c.w * far, c.h * far);
        for j in 0..7 {
            let u = j as f64 / 3.0 - 1.0;
            let s = h(20 + j);
            let r = [(0.3 * wide).max(tall) * (0.85 + 0.35 * s), tall * (0.62 + 0.7 * s) * (1.25 - 0.62 * u * u), 0.0];
            let r = [r[0], r[1], 0.62 * r[0].min(1.6 * r[1]) + 0.35 * r[1]];
            let m = add(c0, add(mul(a, u * wide * 0.74), add([0.0, r[1] * 0.4 - tall * 0.45, 0.0], mul(n, (s - 0.5) * 0.5 * tall))));
            sheet(&mut out, code(own, Bit::Cloud, 160 + i * 9 + j), [21, 12], m, true, |u, v| {
                let ((s, k), (sv, cv)) = ((u * TAU).sin_cos(), (v * TAU / 2.0).sin_cos());
                let dent = 1.0 + 0.05 * noise(k * 1.7 + j as f64 * 3.0, cv * 1.7, s * 1.7 + i as f64 * 5.0);
                let up = if cv < 0.0 { 0.55 } else { 1.0 }; // they were pressed flat on the table before they were hung up
                (add(m, mul(add(mul(a, k * sv * r[0]), add([0.0, cv * r[1] * up, 0.0], mul(n, s * sv * r[2]))), dent)), [0.0, u * 6.0 * r[0].min(3.0 * r[1]), v * 3.0 * r[1]])
            });
        }
        for q in [-0.5, 0.42] {
            let (from, thick) = (add(c0, add(mul(a, (q + 0.1 * h(3)) * wide), [0.0, 0.2 * tall, 0.0])), 0.00042 * far);
            let to = add(from, [0.3 * q * wide, 30.0, 0.0]);
            sheet(&mut out, code(own, Bit::Wire, 0), [5, 2], mul(add(from, to), 0.5), true, |u, v| { let (s, k) = (u * TAU).sin_cos(); (add(mix3(from, to, v), add(mul(a, k * thick), mul(n, s * thick))), [0.0; 3]) });
        }
    }
    out
}

/// Water and slopes are rolls and slabs that lie on a slanted board behind the slab. They get thinner toward the horizon, so a few steps look like miles.
fn rows(out: &mut Mesh, stage: &dyn Stage, t: &Table, own: u8, tide: usize) {
    let (film, h) = (stage.film(), t.board.o[1]);
    let (land, sea) = (&film.place.land, film.place.sea);
    if land.form == LandForm::Nothing || film.place.page.is_some() || !sea && land.form == LandForm::Flat { return; }
    let plain = |deep: f64| (t.eye[1] - stage.level()).max(0.1) / deep;
    // How far down the water comes, as an angle
    let wet = if !sea { 0.0 } else if land.form == LandForm::Hill { 9.0 } else { plain((t.eye[2] + 40.0) / (-t.ahead[2]).max(0.3)).atan() };
    let low = if land.form == LandForm::Flat { wet + 0.03 } else { t.down };
    let (mut down, mut k, r) = (0.0f64, 0usize, t.board.r);
    let light = { let l = stage.sky().light; let (p, ..) = t.on(l[0].atan2(-l[2]), 0.0); dot(sub(p, t.eye), t.right) };
    // What they lie on shows wherever two of them don't meet
    let slant = |down: f64| { let q = down.tan(); let s = q * t.deep / (0.9 + q); (s, h - 0.9 * s) };
    for (from, to, bit) in [(0.0, wet.min(low), Bit::Deep), (wet, low, Bit::Slope)] { if to > from {
        sheet(out, code(own, bit, 9), [60, 9], [t.board.o[0], h - 90.0, t.board.o[2]], false, |u, v| {
            let (fi, (s, y)) = ((2.0 * u - 1.0) * t.wide / r, slant(mix(from, to, v)));
            let way = add(mul(t.ahead, fi.cos()), mul(t.right, fi.sin()));
            ([t.board.o[0] + way[0] * (r - s), y, t.board.o[2] + way[2] * (r - s)], [-0.12, fi * r, s])
        });
    } }
    while down < low && k < 60 {
        let water = down < wet;
        let size = if water { 0.0075 + 0.085 * down } else { 0.011 + 0.12 * (down - wet.min(down)).min(0.3) + 0.05 * down };
        let ((s, y), (s2, _)) = (slant(down + 0.5 * size), slant(down + 1.5 * size));
        let thick = (s2 - s).max(0.02) * 1.3454; // along the slant
        let half = 0.72 * thick;
        let (long, high) = if water { (0.9 + 9.0 * thick, 0.16) } else { (3.0 + 6.0 * thick, 0.55) };
        let seed = |j: i64| hash(k as i64, j + 500);
        // Pushed on by a quarter of a bump each time, every other roll the other way, so after four times it looks as it did
        let push = tide as f64 / TIDES as f64 * if k % 2 == 0 { 1.0 } else { -1.0 };
        let bump = |x: f64| { let q = x / long + seed(1) * 9.0; if water { 0.7 * (TAU * (q + push)).sin() + 0.4 * noise(q * 0.31, k as f64, 1.0) } else { 1.2 * noise(q * 0.8, k as f64, 1.0) + 0.5 * noise(q * 2.3, k as f64, 2.0) } };
        // Rolls end somewhere, and the next one begins
        let joint = |x: f64| { let every = 5.0 + 6.0 * seed(3); let q = ((x / every + seed(4)).fract() + 1.0).fract() * every; 1.0 - 0.45 * (-(q.min(every - q) / (0.35 * half + 0.02)).powi(2)).exp() };
        let bit = if water {
            let near = (0.55 - 0.02 * k as f64).max(0.25);
            if seed(5) < near * 0.45 && k > 0 { Bit::Foam } else if seed(6) < 0.4 { Bit::Deep } else { Bit::Sea }
        } else if k % 2 == 0 { Bit::Slope } else { Bit::Field };
        let ends = t.wide;
        // Foam only lies where the light would glitter
        let (from, to, bit) = if bit == Bit::Foam { let w = (0.05 + 0.5 * down) * t.deep * (0.8 + seed(7)); (light - w * (0.6 + seed(8)), light + w * (0.6 + seed(9)), bit) } else { (-ends, ends, bit) };
        let mut roll = |from: f64, to: f64, bit: Bit, lift: f64| {
            let n = (((to - from) / (0.35 * long).min(1.1 * half + 0.12).max(0.1)) as usize + 2).min(420);
            let end = |x: f64| if bit == Bit::Foam { (1.0 - ((x - from) / (to - from) * 2.0 - 1.0).powi(4)).max(0.0).sqrt() } else { 1.0 };
            let place = |x: f64, a: f64| {
                let (fi, w) = (x / r, half * end(x) * joint(x) * (1.0 + if water { 0.12 * bump(x + 3.0) } else { 0.0 }));
                let way = add(mul(t.ahead, fi.cos()), mul(t.right, fi.sin()));
                let (sa, ca) = a.sin_cos();
                let fat = if water { 1.0 } else { 0.55 };
                let out = r - (s + ca * w * fat + lift);
                let y = y + sa * w + high * half * bump(x) + lift;
                [t.board.o[0] + way[0] * out, y, t.board.o[2] + way[2] * out]
            };
            sheet(out, code(own, bit, k * 13 + 1), [n.max(2), 7], add(place(0.5 * (from + to), 1.0), [0.0, -0.8, 0.0]), false, |u, v| { let x = mix(from, to, u); let a = mix(2.5, -0.7, v); (place(x, a), [0.0, x + if water { push * long } else { 0.0 }, v * 2.4 * half]) });
        };
        if bit == Bit::Foam { roll(-ends, ends, if seed(6) < 0.4 { Bit::Deep } else { Bit::Sea }, 0.0); if to < ends && from > -ends { roll(from, to, Bit::Foam, 0.35 * half); } } else { roll(from, to, bit, 0.0); }
        down += size;
        k += 1;
    }
}
