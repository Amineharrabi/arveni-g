//! A small made-up world, so drawing can be tested without the world engine.
#![allow(dead_code)]
use arveni::model::*;
use g_core::*;

pub struct Toy {
    pub film: Film, pub sky: SkyState, pub trees: Vec<Tree>, pub lands: Vec<Headland>, pub hill: Patch, pub tints: Vec<Tint>, pub cams: Vec<Vec<Cam>>, pub wind: V3,
}

pub fn height(x: f64, z: f64) -> f64 {
    let crest = 3.2 * (-(x - 1.0).powi(2) / 450.0 - (z + 1.0).powi(2) / 128.0).exp();
    let knoll = 1.1 * (-(x + 13.0).powi(2) / 13.0 - (z - 0.4).powi(2) / 26.0).exp();
    let (cliff, side) = ((-z - 9.0).max(0.0), ((x + 3.0).abs() - 27.0).max(0.0));
    crest + knoll + 0.2 * fbm(x * 0.17 + 150.7, z * 0.17, 3.0) - cliff * cliff * 0.05 - side * side * 0.03
}

/// A tree from a simple rule: every branch splits in two or three until it is thin
fn tree(species: Species, base: V3, seed: i64, tall: f64) -> Tree {
    let mut r = Rng::new(seed);
    let mut t = Tree { species, base, height: tall, trunk_h: tall * 0.25, trunk_r: tall * 0.04, spread: tall * 0.55, pos: vec![[0.0, -0.35, 0.0]], parent: vec![u32::MAX], radius: vec![tall * 0.04], load: vec![1.0], reach: vec![0.0], flex: vec![0.0], leaves: Vec::new(), lobes: Vec::new(), crown: add(base, [0.0, tall * 0.6, 0.0]) };
    let mut tips = vec![(0usize, [0.05, 1.0, 0.0], tall * 0.27, tall * 0.042, 0)];
    while let Some((from, dir, long, wide, deep)) = tips.pop() {
        let steps = (long / 0.25).ceil().max(2.0) as usize;
        let (mut at, mut d) = (from, dir);
        for k in 0..steps {
            d = norm(add(d, [(r.next() - 0.5) * 0.35, 0.05, (r.next() - 0.5) * 0.35]));
            t.pos.push(mad(t.pos[at], d, long / steps as f64));
            t.parent.push(at as u32);
            t.radius.push((wide * (1.0 - 0.3 * k as f64 / steps as f64)).max(0.011));
            t.reach.push(t.reach[at] + long / steps as f64);
            t.load.push(wide);
            t.flex.push(0.0);
            at = t.pos.len() - 1;
        }
        if deep < 5 { for k in 0..if deep < 2 { 3 } else { 2 } {
            let a = r.next() * 1.2 + k as f64 * 2.1 + deep as f64;
            let open = if species == Species::Pine { 0.9 } else { 0.75 };
            tips.push((at, norm(add(mul(d, 1.0 - 0.3 * open), [a.cos() * open, 0.12, a.sin() * open])), long * (0.62 + 0.14 * r.next()), wide * if k == 0 { 0.7 } else { 0.55 }, deep + 1));
        } } else {
            let c = t.pos[at];
            let index = t.lobes.len();
            t.lobes.push(Lobe { c: add(c, base), r: tall * 0.075, index, node: at as u32 });
            for _ in 0..26 {
                let o = norm([r.next() - 0.5, r.next() - 0.45, r.next() - 0.5]);
                let far = r.next().powf(0.5);
                let p = add(add(c, mul(o, tall * 0.075 * far)), base);
                let n = norm(add(add(o, mul(norm(sub(p, add(base, [0.0, tall * 0.55, 0.0]))), 0.9)), [(r.next() - 0.5) * 0.5, 0.15, (r.next() - 0.5) * 0.5]));
                t.leaves.push(Leaf { p, n, node: at as u32, lobe: index as u32, size: if species == Species::Birch { 0.1 } else { 0.13 } + r.next() * 0.08, seed: r.next(), depth: 1.0 - far });
            }
        }
    }
    for p in &mut t.pos { *p = add(*p, base); }
    let longest = t.reach.iter().copied().fold(0.0, f64::max);
    for i in 0..t.pos.len() { t.flex[i] = (t.reach[i] / longest).powf(1.7) * 0.75; }
    t
}

pub fn film(time: Time) -> Film {
    let sky = Sky { time, low: time != Time::Day, moon: Moon::Full, clouds: Amount::Few, stars: Amount::Many, behind: false };
    let place = Place { name: "toy".into(), sky, sea: true, headlands: 3, land: Terrain::default(), fog: 0.0, long_grass: true, flowers: Amount::Some, breeze: 0.3, things: Vec::new(), page: None };
    let shot = |name: &str, start, frame| Shot { name: name.into(), start, dur: 4.0, camera: Camera { frame, on: vec!["pip".into()], drifts_toward: None, past: None, still: false }, events: Vec::new(), shows: None };
    Film { title: "Toy".into(), size: [1920, 1080], fps: 24, seed: 11, dur: 8.0, place, makes: Vec::new(), shots: vec![shot("wide", 0.0, Frame::Wide), shot("close", 4.0, Frame::Close)] }
}

impl Toy {
    pub fn new(time: Time) -> Toy { Toy::with(film(time), &[(Species::Oak, [2.6, -1.5], 8.6)]) }
    pub fn with(film: Film, trees: &[(Species, [f64; 2], f64)]) -> Toy {
        let time = film.place.sky.time;
        let aspect = film.size[0] as f64 / film.size[1] as f64;
        // The same light the place crate composes
        let aim = g_render::shade::aim;
        let (light, key) = match time {
            Time::Dusk => (norm([-0.62, 0.15, -0.77]), norm([-0.8, 0.5, 0.33])),
            Time::Dawn => (aim(-0.55, 0.062), norm([-0.84, 0.38, 0.32])),
            Time::Day => (aim(-1.12, 0.88), norm([-0.6, 0.76, 0.3])),
            Time::Night => (aim(-0.65, 0.142), norm([-0.72, 0.6, 0.35])),
        };
        let mut r = Rng::new(51);
        let tall = if time == Time::Day { 0.3 } else { 0.125 };
        let clouds = [(0.17, 0.315, 0.19), (0.36, 0.28, 0.1), (-1.09, 0.17, 0.16), (-0.27, 0.085, 0.13)].into_iter().take(if film.place.sky.clouds == Amount::None { 0 } else { 4 }).enumerate()
            .map(|(i, (az, el, w))| Cloud { az, el, w: w * (0.9 + 0.2 * r.next()), h: w * tall, seed: i as f64 * 17.3 }).collect();
        let stars = (0..if time == Time::Night { 480 } else { 0 }).map(|_| Star { az: (r.next() * 2.0 - 1.0) * 1.5, el: 0.02 + r.next() * 0.9, size: 0.12 + 0.88 * r.next().powi(5), seed: r.next() }).collect();
        let lands = [(720.0, -1.75, -0.93, 58.0), (480.0, -0.47, 0.6, 44.0), (270.0, -0.06, 1.35, 34.0)].into_iter().take(film.place.headlands as usize).enumerate().map(|(index, (dist, from, to, tall))| Headland { dist, index, ridge: (0..=90).map(|i| {
            let u = i as f64 / 90.0;
            let az: f64 = mix(from, to, u);
            let env = smooth(0.0, 0.35, u) * smooth(0.0, 0.3, 1.0 - u);
            [az.sin() * dist, SEA_LEVEL + tall * env * (0.72 + 0.34 * fbm(az * 5.0 + index as f64 * 9.0, 150.7, 0.0)), -az.cos() * dist]
        }).collect() }).collect();
        let hill = Patch::build(Mat::Grass, Piece::Hill, 190, 110, PatchSpec { outward: Some([0.0, -500.0, 0.0]), wrap: false }, |u, v| { let (x, z) = (-48.0 + u * 94.0, 25.0 - v * 52.0); [x, height(x, z), z] });
        let g = [0.7, height(0.7, 1.4), 1.4];
        let wide = |q: f64| Cam::new(mix3([6.6, 4.9, 19.4], [5.0, 4.5, 15.6], q), mix3([0.3, 6.5, -2.0], [0.1, 5.7, -1.6], q), 40.0, aspect);
        let close = |q: f64| Cam::new(add(g, [1.35, 1.02, mix(5.0, 4.55, q)]), add(g, [-0.42, 0.86, 0.0]), 32.0, aspect);
        let cams = vec![(0..24).map(|i| wide(i as f64 / 23.0)).collect(), (0..24).map(|i| close(i as f64 / 23.0)).collect()];
        let trees = trees.iter().enumerate().map(|(i, (s, [x, z], tall))| tree(*s, [*x, height(*x, *z), *z], 3 + i as i64, *tall)).collect();
        let tints = vec![Tint::default(), Tint { skin: Some(hex("#ee6a4d")), felt: None, band: None, ..Tint::default() }, Tint { skin: None, felt: Some(hex("#2c3660")), band: Some(hex("#f0dcb4")), ..Tint::default() }, Tint { skin: Some(hex("#2e8f8a")), felt: None, band: None, ..Tint::default() }];
        Toy { sky: SkyState { time, light, key, moon: film.place.sky.moon, cloudiness: film.place.sky.clouds, clouds, stars, behind: false }, film, trees, lands, hill, tints, cams, wind: norm([-0.94, 0.0, -0.34]) }
    }

    /// An eight-armed somebody with a face, built from a handful of patches
    pub fn somebody(&self, name: &str, tint: u8, root: V3, yaw: f64, s: f64, t: f64) -> Actor {
        let (up, fwd) = ([0.0, 1.0, 0.0], [yaw.sin(), 0.0, yaw.cos()]);
        let side = cross(up, fwd);
        let neck = mad(root, up, 0.22 * s);
        let local = |x: f64, y: f64, z: f64| add(neck, add(add(mul(side, x * s), mul(up, y * s)), mul(fwd, z * s)));
        const PROFILE: [[f64; 2]; 8] = [[0.0, 1.03], [0.27, 0.99], [0.48, 0.85], [0.565, 0.63], [0.52, 0.4], [0.405, 0.2], [0.35, 0.05], [0.24, -0.08]];
        let skin = |az: f64, v: f64| { let [w, y] = spline(&PROFILE, v); local(az.sin() * w.max(0.0), y, az.cos() * w.max(0.0) * 0.96) };
        let middle = local(0.0, 0.45, 0.0);
        let (mut patches, mut discs, mut eyes, mut tips) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let shell = |mat, piece, nu, nv, outward, at: &dyn Fn(f64, f64) -> V3| Patch::build(mat, piece, nu, nv, PatchSpec { outward: Some(outward), wrap: false }, at).tinted(tint);
        patches.push(Patch::build(Mat::Skin, Piece::Head, 41, 26, PatchSpec { outward: Some(middle), wrap: true }, |u, v| skin(u * TAU, v)).tinted(tint));
        for (az, v, r) in [(2.2, 0.27, 0.2), (-1.35, 0.3, 0.16), (-0.95, 0.24, 0.1), (1.25, 0.25, 0.13), (0.3, 0.22, 0.09), (-1.8, 0.5, 0.13)] {
            patches.push(shell(Mat::Spot, Piece::Spot, 17, 4, middle, &|a, k| { let p = skin(az + (a * TAU).cos() * k * r, v + (a * TAU).sin() * k * r * 0.42); mad(p, norm(sub(p, middle)), 0.008 * s) }));
        }
        for q in [-1.0, 1.0] {
            let p = skin(q * 0.62, 0.56);
            let out = norm(add(norm(sub(p, middle)), mul(fwd, 0.3)));
            let mut e = EyeState::new(EyeKind::Bead, p, 0.17 * s, out, up, eyes::dyes(EyeKind::Bead, hex("#ee6a4d"), None, None, self.sky.time));
            (e.index, e.patches) = (eyes.len() as u8, patches.len()..patches.len() + eyes::EYE);
            patches.extend(eyes::patches(&e).into_iter().map(|p| p.tinted(tint)));
            eyes.push(e);
        }
        patches.push(shell(Mat::Line, Piece::Mouth, 19, 3, middle, &|u, v| { let k = u * 2.0 - 1.0; let th = 0.02 * (1.0 - k * k).max(0.0).sqrt() + 0.002; let p = skin(k * 0.17, 0.79 - 0.05 * k * k + mix(-th, th, v)); mad(p, norm(sub(p, middle)), 0.014 * s) }));
        for k in 0..8 {
            let az = (k as f64 + 0.5) / 8.0 * TAU + yaw;
            let o = [az.sin(), 0.0, az.cos()];
            let sway = 0.08 * (t * 1.3 + k as f64 * 1.9).sin();
            let spine: Vec<V3> = (0..=26).map(|i| {
                let q = i as f64 / 26.0;
                let flat = add(root, add(mul(o, (0.18 + 1.05 * q) * s), mul(cross(o, up), (sway + 0.12 * (q * 5.0 + k as f64).sin()) * q * s)));
                let lift = mix(0.32, 0.05, smooth(0.0, 0.45, q)) + 0.3 * smooth(0.72, 1.0, q) * (0.5 + 0.5 * (k as f64 * 2.3).sin());
                [flat[0], height(flat[0], flat[2]) + lift * s, flat[2]]
            }).collect();
            let rad = |q: f64| s * (0.128 * (1.0 - q).powf(0.8) + 0.014);
            let piece = Piece::Arm(k);
            let frame = |j: usize| { let t = norm(sub(spine[(j + 1).min(26)], spine[j.saturating_sub(1)])); let a = norm(cross(t, up)); (a, cross(a, t)) };
            let mut tube = Patch::build(Mat::Skin, piece, 13, 27, PatchSpec { outward: None, wrap: true }, |u, v| { let j = (v * 26.0).round() as usize; let (a, b) = frame(j); let (t, r) = (u * TAU, rad(v)); add(spine[j], add(mul(a, t.cos() * r), mul(b, t.sin() * r))) }).tinted(tint);
            for j in 0..27 { for i in 0..13 { tube.n[j * 13 + i] = norm(sub(tube.p[j * 13 + i], spine[j])); } }
            for j in 6..26 { let (a, b) = frame(j); let n = norm(add(mul(b, -1.0), mul(a, if j % 2 == 0 { 0.45 } else { -0.45 }))); let r = rad(j as f64 / 26.0); discs.push(Disc { p: mad(spine[j], n, r * 0.99), n, r: r * 0.44, mat: Mat::Sucker, tint, piece }); }
            tips.push(spine[26]);
            tube.spine = Some((spine.clone(), (0..27).map(|j| rad(j as f64 / 26.0)).collect()));
            patches.push(tube);
        }
        Actor { name: name.into(), body: Body::Armed, tint, patches, discs, eyes, mouths: Vec::new(), tips, root, middle, top: local(0.0, 1.03, 0.0), up, fwd, side, scale: s, lid: 0.0, smile: 0.4 }
    }
    pub fn bowler(&self, p: V3, up: V3, s: f64, owner: Option<usize>) -> Prop {
        let x = norm(cross(up, [0.0, 0.1, 1.0]));
        let z = cross(x, up);
        let at = |a: f64, w: f64, y: f64| add(p, add(add(mul(x, a.cos() * w * s), mul(z, a.sin() * w * s)), mul(up, y * s)));
        let spin = |mat, piece, rows: &[[f64; 2]], nv, outward| Patch::build(mat, piece, 33, nv, PatchSpec { outward: Some(outward), wrap: true }, |u, v| { let [w, y] = spline(rows, v); let a = u * TAU; at(a, w.max(0.0), y + if w > 0.24 { 0.055 * ((w - 0.24) / 0.13).powi(2) * (0.35 + a.cos().powi(2)) } else { 0.0 }) }).tinted(2);
        let inside = at(0.0, 0.0, 0.08);
        Prop { name: "hat".into(), tint: 2, p, up, scale: s, mode: if owner.is_some() { PropMode::Worn } else { PropMode::Air }, owner, patches: vec![
            spin(Mat::Lining, Piece::Inside, &[[0.0, -0.004], [0.12, -0.004], [0.225, -0.004]], 3, at(0.0, 0.0, 1.0)),
            spin(Mat::Felt, Piece::Rim, &[[0.22, 0.004], [0.3, -0.002], [0.375, 0.006]], 5, at(0.0, 0.0, -4.0)),
            spin(Mat::Felt, Piece::Cap, &[[0.0, 0.27], [0.12, 0.262], [0.2, 0.215], [0.232, 0.12], [0.232, 0.0]].map(|[y, w]: [f64; 2]| if y < 0.0 { [w, y] } else { [y, w] }), 12, inside),
            spin(Mat::Band, Piece::Wrap, &[[0.247, 0.085], [0.249, 0.045], [0.249, 0.008]], 3, inside),
        ] }
    }
}

impl Stage for Toy {
    fn film(&self) -> &Film { &self.film }
    fn sky(&self) -> &SkyState { &self.sky }
    fn trees(&self) -> &[Tree] { &self.trees }
    fn headlands(&self) -> &[Headland] { &self.lands }
    fn hill(&self) -> &Patch { &self.hill }
    fn tints(&self) -> &[Tint] { &self.tints }
    fn height(&self, x: f64, z: f64) -> f64 { height(x, z) }
    fn ground_normal(&self, x: f64, z: f64) -> V3 { let e = 0.15; norm([height(x - e, z) - height(x + e, z), 2.0 * e, height(x, z - e) - height(x, z + e)]) }
    fn wind_dir(&self) -> V3 { self.wind }
    fn wind_at(&self, p: V3, t: f64) -> f64 { let along = p[0] * self.wind[0] + p[2] * self.wind[2]; 0.35 * (0.72 + 0.55 * noise(along * 0.16 - t * 1.3, p[1] * 0.12, p[2] * 0.1)) }
    fn cams(&self, shot: usize) -> &[Cam] { &self.cams[shot] }
    fn scatter(&self, shot: usize, n: usize, seed: i64, near: f64, far: f64) -> Vec<[f64; 5]> {
        let (cams, mut q, mut out) = (&self.cams[shot], Rng::new(seed), Vec::new());
        while out.len() < n {
            let c = &cams[(q.next() * cams.len() as f64) as usize];
            let d = near * (far / near).powf(q.next());
            let side = (q.next() * 2.0 - 1.0) * 1.2 / c.s * c.aspect * d;
            let f = norm([c.f[0], 0.0, c.f[2]]);
            let (x, z) = (c.eye[0] + f[0] * d + c.r[0] * side, c.eye[2] + f[2] * d + c.r[2] * side);
            if x.abs() < 46.0 && z > -20.0 && z < 24.0 { out.push([x, z, q.next(), q.next(), q.next()]); }
        }
        out
    }
    fn trample(&self, state: &State, x: f64, z: f64) -> f64 { state.actors.iter().map(|a| 1.0 - 0.72 * (-((x - a.root[0]).powi(2) + (z - a.root[2]).powi(2)) / 0.62).exp()).product() }
    fn at(&self, t: f64) -> State {
        let shot = if t < 4.0 { 0 } else { 1 };
        let cam = self.cams[shot][(((t % 4.0) / 4.0) * 23.0) as usize];
        let g = |x: f64, z: f64| [x, height(x, z), z];
        let pip = self.somebody("pip", 1, g(0.7, 1.4), 0.25, 0.92, t);
        let dot = self.somebody("dot", 3, g(-3.4, 2.6), 0.5, 0.75, t + 1.0);
        let hats = vec![self.bowler(mad(pip.top, [0.0, 1.0, 0.0], -0.08), norm([0.1, 1.0, -0.12]), 0.98, Some(0))];
        let trees = self.trees.iter().map(|tr| {
            let push = |p: V3, f: f64| { let w = self.wind_at(p, t); mad(p, self.wind, f * w * 1.1) };
            let nodes: Vec<V3> = tr.pos.iter().zip(&tr.flex).map(|(p, f)| push(*p, *f)).collect();
            TreePose { leaves: tr.leaves.iter().map(|l| add(l.p, sub(nodes[l.node as usize], tr.pos[l.node as usize]))).collect(), lobes: tr.lobes.iter().map(|l| Lobe { c: push(l.c, 0.7), ..*l }).collect(), lobe_wind: tr.lobes.iter().map(|l| self.wind_at(l.c, t)).collect(), nodes }
        }).collect();
        let loose = (0..14).map(|i| { let q = |k: i64| hash(i, k); LooseLeaf { p: [-7.0 + 9.0 * q(1), 4.0 + 5.0 * q(2), -3.0 + 6.0 * q(3)], spin: q(4) * 6.0 + t, tilt: q(5) * 6.0, size: 0.12 + 0.08 * q(6), fade: 1.0, seed: i } }).collect();
        let title = (shot == 0).then(|| Title { text: "The Toy".into(), letters: "The Toy".chars().enumerate().map(|(i, ch)| Letter { ch, alpha: smooth(0.0, 0.6, t + 0.6 - i as f64 * 0.08), dx: 0.0, dy: 0.04 * (t * 1.6 + i as f64).sin(), rot: 0.03 * (i as f64 * 1.7).sin() }).collect(), cam: self.cams[0][0], depth: 42.0, height: 0.2, middle: [-0.5, 0.52] });
        State { t, tau: t % 4.0, shot, frame: if shot == 0 { Frame::Wide } else { Frame::Close }, cam, actors: vec![pip, dot], props: hats, trees, loose, title, focus: 0, gust: 0.3, clear: 4.0, page: None }
    }
    fn timeline(&self) -> Timeline { Timeline::default() }
}
