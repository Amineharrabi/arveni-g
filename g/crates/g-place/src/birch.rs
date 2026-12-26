//! A birch. A slim stem that leans and often forks, limbs that climb and then arch over,
//! and long thin twigs hanging from them. The crown is mostly air.
use crate::pine::aim;
use crate::tree::{lobe_of, settle, Wood, ROOT};
use arveni::model::Species;
use g_core::*;

struct Limb { nodes: Vec<u32>, thick: f64 }

pub fn grow(age: f64, mut r: Rng, base: V3) -> Tree {
    let mut r = move || r.next();
    let height = 1.2 + 10.2 * (1.0 - (-age / 26.0).exp());
    let trunk_r = 0.03 + 0.0024 * age - 0.0000053 * age * age;
    let old = smooth(30.0, 150.0, age);
    let spread = height * mix(0.21, 0.32, old);
    let trunk_h = height * mix(0.24, 0.32, smooth(10.0, 80.0, age));

    // The stem leans one way and slowly finds its way back up
    let mut wood = Wood::default();
    let (lean, side) = (height * (0.032 + 0.034 * r()) * if r() < 0.5 { -1.0 } else { 1.0 }, (r() - 0.5) * height * 0.05);
    let wob = r() * TAU;
    let forks = age > 18.0 && r() < 0.72;
    let fork = height * mix(0.2, 0.36, r());
    let apart = height * (0.1 + 0.05 * r()) * lean.signum();
    let stem = |y: f64, second: bool| {
        let u = y / height;
        let curve = 1.0 - (-2.4 * u).exp();
        let split = if forks { let v = ((y - fork) / (height - fork)).max(0.0); v.powf(0.8) * apart * if second { -1.25 } else { 0.55 } } else { 0.0 };
        [lean * curve + split + 0.045 * (y * 1.3 + wob).sin() * u.min(0.4) * 2.5, y, side * curve + split * 0.35 + 0.04 * (y * 1.1 + wob * 2.0).cos() * u.min(0.4) * 2.5]
    };
    let bend = |y: f64| 0.54 * (y / height).max(0.0).powf(1.8);
    let climb = |wood: &mut Wood, from: u32, y0: f64, top: f64, second: bool| {
        let n = ((top - y0) / 0.2).ceil().max(2.0) as usize;
        let mut line = vec![from];
        for i in 1..=n {
            let (a, b) = (mix(y0, top, (i - 1) as f64 / n as f64), mix(y0, top, i as f64 / n as f64));
            line.push(wood.put(stem(b, second), line[i - 1], bend(b) - bend(a)));
        }
        line
    };
    let root = wood.put([0.0, -0.35, 0.0], ROOT, 0.0);
    let foot = wood.put(stem(0.0, false), root, 0.0);
    let main = climb(&mut wood, foot, 0.0, height, false);
    let mut stems = vec![(main, 0.0, height)];
    if forks {
        let i = stems[0].0.iter().copied().min_by(|a, b| (wood.at(*a)[1] - fork).abs().total_cmp(&(wood.at(*b)[1] - fork).abs())).unwrap_or(foot);
        let (y0, top) = (wood.at(i)[1], height * (0.8 + 0.13 * r()));
        let line = climb(&mut wood, i, y0, top, true);
        stems.push((line, y0, top));
    }

    // Leaves grow on `twigs`
    let (mut limbs, mut twigs, mut masses) = (Vec::<Limb>::new(), Vec::<u32>::new(), Vec::<(V3, f64)>::new());
    // A twig that starts outward and soon just hangs
    let hang = |wood: &mut Wood, twigs: &mut Vec<u32>, from: u32, az: f64, long: f64, r: &mut dyn FnMut() -> f64| {
        let n = (long / 0.15).ceil().max(2.0) as usize;
        let (mut p, mut f, mut d) = (wood.at(from), from, aim(az, 0.05));
        let stiff = 0.7 + 0.2 * r();
        for _ in 0..n {
            d = norm([d[0] * stiff + (r() - 0.5) * 0.2, d[1] * stiff - 0.3, d[2] * stiff + (r() - 0.5) * 0.2]);
            p = mad(p, d, long / n as f64);
            f = wood.put(p, f, 0.055);
            twigs.push(f);
        }
    };
    for (which, (line, y0, top)) in stems.iter().enumerate() {
        let mut az = r() * TAU;
        let mut y = if which == 0 { trunk_h } else { trunk_h.max(y0 + height * 0.07) };
        while y < top * 0.965 {
            let u = (y - trunk_h) / (top - trunk_h);
            let k = ((y - y0) / (top - y0) * (line.len() - 1) as f64).round() as usize;
            let from = line[k.min(line.len() - 1)];
            // An egg-shaped crown, widest below the middle
            let wide = spread * (0.42 + 0.58 * smooth(0.0, 0.3, u)) * (1.0 - u.max(0.0)).powf(0.62) + 0.12;
            let long = wide * 1.28 * (0.72 + 0.5 * r()) * if which == 0 { 1.0 } else { 0.85 };
            az += 2.4 + (r() - 0.5) * 0.5;
            // On a forked tree limbs keep out of the other stem's way
            let turn = if forks { let out = if (which == 0) == (apart > 0.0) { 0.0 } else { TAU / 2.0 }; az + 0.45 * (out - az).sin() } else { az };
            let n = (long / 0.19).ceil().max(3.0) as usize;
            let (climbs, arch) = (mix(0.85, 1.2, u), mix(0.95, 0.8, u) + 0.55 * old);
            let (mut p, mut f, mut way) = (wood.at(from), from, turn);
            let mut nodes = vec![];
            for i in 1..=n {
                let s = i as f64 / n as f64;
                way += (r() - 0.5) * 0.24;
                let el = climbs - arch * s.powf(1.4) + (r() - 0.5) * 0.14;
                p = mad(p, aim(way, el), long / n as f64);
                f = wood.put(p, f, 0.017);
                nodes.push(f);
                if s < 0.28 { continue; }
                let drop = height * mix(0.055, 0.105, old) * (0.4 + 1.1 * r()) * (1.15 - 0.5 * u);
                if r() < 0.6 || i == n { hang(&mut wood, &mut twigs, f, way + (r() - 0.5) * 1.6, drop, &mut r); }
                if i % 2 == 0 && i < n {
                    let hand = if i % 4 == 0 { 1.0 } else { -1.0 };
                    let l = long * 0.42 * (1.1 - s) + 0.16;
                    let m = (l / 0.18).ceil() as usize;
                    let (mut q, mut g) = (p, f);
                    for j in 1..=m {
                        let v = j as f64 / m as f64;
                        q = mad(q, aim(way + hand * (0.85 - 0.3 * v), el + 0.12 - 0.75 * v), l / m as f64);
                        g = wood.put(q, g, 0.022);
                        if v > 0.45 { twigs.push(g); }
                        if j == m || r() < 0.45 { hang(&mut wood, &mut twigs, g, way + hand * 0.7 + (r() - 0.5), drop * (0.7 + 0.4 * r()), &mut r); }
                    }
                }
            }
            let drop = height * mix(0.05, 0.105, old);
            masses.push(([p[0] * 0.86 + wood.at(from)[0] * 0.14, p[1] - drop * 0.45, p[2] * 0.86 + wood.at(from)[2] * 0.14], long));
            limbs.push(Limb { nodes, thick: 0.009 + 0.0145 * long });
            y += mix(0.24, 0.34, old) * mix(1.1, 0.8, u) * (0.7 + 0.6 * r()) * if forks { 1.15 } else { 1.0 };
        }
        // The leader ends in a few fine shoots
        if let Some(&tip) = line.last() { for k in 0..4 { hang(&mut wood, &mut twigs, tip, k as f64 * 1.6 + r(), height * 0.05, &mut r); } }
    }

    // Girth
    let load = wood.load();
    let mut radius = vec![0.008; wood.pos.len()];
    for (which, (line, y0, top)) in stems.iter().enumerate() {
        for (k, &i) in line.iter().enumerate() {
            if which == 1 && k == 0 { continue; }
            let y = mix(*y0, *top, k as f64 / (line.len() - 1) as f64);
            let share = if forks && y > fork { mix(1.0, if which == 0 { 0.84 } else { 0.72 }, smooth(fork, fork + 0.5, y)) } else { 1.0 };
            radius[i as usize] = trunk_r * share * (1.0 - y / top).max(0.0).powf(0.85) + 0.012;
        }
    }
    radius[0] = trunk_r + 0.012;
    for l in &limbs {
        let first = load[l.nodes[0] as usize];
        for &i in &l.nodes { radius[i as usize] = (l.thick * (load[i as usize] / first).powf(0.5)).max(0.008); }
    }
    for i in 1..radius.len() { radius[i] = radius[i].min(radius[wood.parent[i] as usize]); }

    // Leafy masses hang at the ends of the longest limbs, with sky between them
    masses.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut lobes = Vec::<Lobe>::new();
    for (c, _) in &masses {
        let u = clamp01((c[1] - trunk_h) / (height - trunk_h));
        let rad = height * mix(0.088, 0.07, u);
        if lobes.len() < 20 && lobes.iter().all(|l| len(sub(l.c, *c)) > rad * 1.5) { lobes.push(Lobe { c: *c, r: rad, index: lobes.len(), node: 0 }); }
    }
    for (line, _, _) in &stems { if let Some(&i) = line.last() {
        lobes.push(Lobe { c: mad(wood.at(i), [0.0, 1.0, 0.0], -height * 0.05), r: height * 0.07, index: lobes.len(), node: 0 });
    } }

    let shoots: Vec<V3> = twigs.iter().map(|&i| wood.at(i)).collect();
    settle(&mut lobes, &shoots, 0.15);

    let mut leaves = Vec::new();
    for i in twigs {
        let q = wood.at(i);
        let l = lobe_of(&lobes, q);
        let axis = stem(clamp(q[1], 0.0, height), false);
        for _ in 0..3 {
            let p = add(q, [(r() - 0.5) * 0.2, (r() - 0.6) * 0.16, (r() - 0.5) * 0.2]);
            let out = norm([p[0] - axis[0], (p[1] - height * 0.62) * 0.5, p[2] - axis[2]]);
            let away = norm(sub(p, l.c));
            let n = norm([out[0] + away[0] * 0.5 + (r() - 0.5) * 0.8, out[1] + away[1] * 0.5 + 0.3 + (r() - 0.5) * 0.7, out[2] + away[2] * 0.5 + (r() - 0.5) * 0.8]);
            // How far in from the crown's skin
            let wide = spread * (1.0 - clamp01((q[1] - trunk_h) / (height - trunk_h))).powf(0.62) + 0.3;
            let depth = clamp01(0.9 - (q[0] - axis[0]).hypot(q[2] - axis[2]) / wide * 0.9);
            leaves.push(Leaf { p, n, node: i, lobe: l.index as u32, size: 0.085 + r() * 0.055, seed: r(), depth });
        }
    }
    Tree {
        species: Species::Birch, base, height, trunk_h, trunk_r, spread, pos: wood.pos, parent: wood.parent, radius, load, reach: wood.reach, flex: wood.flex, leaves, lobes,
        crown: stem(height * 0.6, false),
    }
}
