//! A pine. Whorls of boughs around one straight stem, drooping under their own weight
//! and lifting again at the tips, shorter toward the top.
use crate::tree::{lobe_of, settle, Wood, ROOT};
use arveni::model::Species;
use g_core::*;

/// Direction from an azimuth around the stem and an angle above the ground
pub fn aim(az: f64, el: f64) -> V3 { [az.cos() * el.cos(), el.sin(), az.sin() * el.cos()] }

/// Boughs lie down on the ground rather than grow into it
const LOW: f64 = 0.14;
struct Bough { y: f64, long: f64, nodes: Vec<u32> }

pub fn grow(age: f64, mut r: Rng, base: V3) -> Tree {
    let mut r = move || r.next();
    let height = 0.6 + 12.4 * (1.0 - (-age / 42.0).exp());
    let trunk_r = 0.045 + 0.38 * (1.0 - (-age / 95.0).exp());
    let spread = height * (0.275 + 0.09 * (-age / 25.0).exp());
    let old = smooth(50.0, 190.0, age);
    // The lowest boughs die off as the crown shades them
    let trunk_h = height * (0.07 + 0.29 * (1.0 - (-age / 90.0).exp()));

    let mut wood = Wood::default();
    let (lean, sway, turn) = ((r() - 0.5) * 0.05, 0.05 + 0.05 * r(), r() * TAU);
    let stem = |y: f64| [lean * y + sway * (y * 0.7 + turn).sin() * smooth(0.0, 2.0, y), y, sway * (y * 0.6 + turn * 2.0).cos() * smooth(0.0, 2.0, y)];
    let mut trunk = vec![wood.put([0.0, -0.35, 0.0], ROOT, 0.0)];
    let steps = (height / 0.2).ceil() as usize;
    let bend = |y: f64| 0.5 * (y / height).max(0.0).powf(1.9);
    for i in 0..=steps {
        let y = height * i as f64 / steps as f64;
        let give = if i == 0 { 0.0 } else { bend(y) - bend(height * (i - 1) as f64 / steps as f64) };
        trunk.push(wood.put(stem(y), trunk[i], give));
    }
    let on_trunk = |y: f64| trunk[1 + ((y / height * steps as f64).round() as usize).min(steps)];

    // Whorls: one ring of boughs a year, closer together near the top
    let (mut boughs, mut twigs) = (Vec::<Bough>::new(), Vec::<(u32, f64, V3)>::new()); // twig: node, how far out it is, which way it points
    let (mut y, mut spin) = (trunk_h, r() * TAU);
    let gap = mix(1.35, 1.0, smooth(10.0, 60.0, age));
    while y < height * 0.955 {
        let u = (y - trunk_h) / (height - trunk_h);
        let shape = (1.0 - u).powf(0.92) * mix(0.86, 1.0, smooth(0.0, 0.14, u)) * mix(1.0, 1.18, old * smooth(0.45, 0.8, u)) + 0.045;
        let year = spread * shape * (0.88 + 0.24 * r());
        let ring = if u > 0.8 { 4 } else { 5 + (r() * 2.0) as usize };
        spin += 2.4;
        for k in 0..ring {
            let az = spin + (k as f64 + (r() - 0.5) * 0.5) / ring as f64 * TAU;
            if r() < 0.03 + 0.17 * old * (1.0 - u) { continue; } // storms take a few
            // The sea wind has pushed it a little to one side
            let long = year * (0.86 + 0.28 * r()) * (1.0 - 0.1 * az.cos());
            let at = y + (r() - 0.5) * height * 0.018;
            let mut b = Bough { y: at, long, nodes: vec![] };
            let (start, sag, lift) = (mix(-0.08, 0.72, u.powf(1.3)) - 0.12 * old, mix(0.62, 0.3, u) + 0.12 * r(), mix(0.62, 0.25, u));
            let n = ((long / 0.17).ceil() as usize).max(2);
            let (mut from, mut p, mut way) = (on_trunk(at), stem(at), az);
            for i in 1..=n {
                let s = i as f64 / n as f64;
                way += (r() - 0.5) * 0.12;
                let el = start - sag * smooth(0.0, 0.55, s) + lift * smooth(0.55, 1.0, s);
                p = mad(p, aim(way, el), long / n as f64);
                p[1] = p[1].max(LOW); // young ones sweep the grass
                from = wood.put(p, from, 0.2 * long.min(2.0) * (s * s - (s - 1.0 / n as f64).powi(2)));
                b.nodes.push(from);
                if s > 0.3 || long < 0.5 { twigs.push((from, s, aim(way, el))); }
                // Side shoots make each bough a flat fan, widest near the stem and narrow at the tip
                if s < 0.16 || i == n { continue; }
                for side in [-1.0, 1.0] {
                    let l = long * 0.46 * (1.0 - s).powf(0.75) * smooth(0.05, 0.4, s) * (0.75 + 0.5 * r()) + 0.07;
                    let m = (l / 0.15).ceil() as usize;
                    let (turn, dip) = (way + side * (0.95 - 0.25 * s), el - 0.12 - 0.25 * r());
                    let (mut q, mut f) = (p, from);
                    for j in 1..=m {
                        let v = j as f64 / m as f64;
                        let d = aim(turn - side * 0.35 * v, dip - 0.3 * v);
                        q = mad(q, d, l / m as f64);
                        q[1] = q[1].max(LOW);
                        f = wood.put(q, f, 0.012);
                        twigs.push((f, s + (1.0 - s) * 0.6 * v, d));
                    }
                }
            }
            boughs.push(b);
        }
        y += height * mix(0.074, 0.036, u) * gap * (0.85 + 0.3 * r());
    }
    // Broken stubs where boughs used to be, slim and pointed
    let mut stubs = Vec::new();
    if age > 35.0 { for k in 0..(2.0 + 5.0 * smooth(35.0, 150.0, age)) as usize {
        let (at, az) = (mix(trunk_h * 0.4, trunk_h * 0.97, r()), k as f64 * 2.4 + r());
        let (mut from, mut p, first) = (on_trunk(at), stem(at), wood.pos.len());
        for _ in 0..2 + (r() * 3.0) as usize {
            p = mad(p, aim(az, -0.15 - 0.2 * r()), 0.14);
            from = wood.put(p, from, 0.004);
            if from as usize == first { wood.part(first, 0.4); }
        }
        let end = wood.put(mad(p, aim(az, -0.1), 0.1), from, 0.0) as usize;
        wood.part(end, 4.0);
        stubs.push(first..end);
    } }

    // Girth: the stem tapers like a spar, boughs by what they carry
    let load = wood.load();
    let mut radius = vec![0.011; wood.pos.len()];
    for (k, &i) in trunk.iter().enumerate() { radius[i as usize] = trunk_r * (1.0 - (k.max(1) - 1) as f64 / steps as f64).powf(0.9) + 0.014; }
    for s in stubs { radius[s].fill(0.04); }
    for b in &boughs {
        let first = load[b.nodes[0] as usize];
        let thick = (0.016 + 0.017 * b.long).min(radius[on_trunk(b.y) as usize] * 0.6);
        for &i in &b.nodes { radius[i as usize] = (thick * (load[i as usize] / first).powf(0.55)).max(0.011); }
    }
    for i in 1..radius.len() { if load[i] > 0.0 { radius[i] = radius[i].min(radius[wood.parent[i] as usize]); } }

    // Leafy masses: pairs of whorls share a tier, and tiers get fewer and smaller upward
    let mut lobes = Vec::new();
    let tiers = (5.0 + 2.0 * smooth(10.0, 70.0, age)).round() as usize;
    let tall = (height - trunk_h) / tiers as f64;
    for k in 0..tiers {
        let u = (k as f64 + 0.3) / tiers as f64;
        let n = [5, 5, 5, 4, 4, 3, 1][(u * 7.0) as usize % 7];
        for j in 0..n {
            let az = (j as f64 + 0.5 * (k % 2) as f64) / n as f64 * TAU + 0.5;
            let out = if n == 1 { 0.0 } else { spread * (1.0 - u) * 0.62 };
            lobes.push(Lobe { c: add(stem(mix(trunk_h, height, u) - out * 0.2), mul(aim(az, 0.0), out)), r: tall * 0.6, index: lobes.len(), node: 0 });
        }
    }
    let shoots: Vec<V3> = twigs.iter().map(|t| wood.at(t.0)).collect();
    settle(&mut lobes, &shoots, 0.12);

    // Needles sit in tufts along every shoot: bright on top of a bough, dark beneath
    let mut leaves = Vec::new();
    for i in trunk.iter().rev().take((steps / 9).max(3)) { twigs.push((*i, 1.0, [0.0, 1.0, 0.0])); }
    for (i, out, d) in twigs {
        let q = wood.at(i);
        let lobe = lobe_of(&lobes, q).index as u32;
        let away = norm([q[0] - stem(q[1])[0], 0.0, q[2] - stem(q[1])[2]]);
        for k in 0..5 {
            let under = k == 4 || r() < 0.2;
            let jitter = [(r() - 0.5) * 0.24, (r() - 0.5) * 0.1 + if under { -0.09 } else { 0.03 }, (r() - 0.5) * 0.24];
            let up = if under { -0.25 } else { 0.8 };
            let n = norm([away[0] * 0.75 + (r() - 0.5) * 0.5, up + (r() - 0.5) * 0.4, away[2] * 0.75 + (r() - 0.5) * 0.5]);
            let depth = clamp01((1.0 - out) * 0.95 + if under { 0.32 } else { 0.0 });
            leaves.push(Leaf { p: add(mad(q, d, (r() - 0.3) * 0.12), jitter), n, node: i, lobe, size: 0.13 + r() * 0.08, seed: r(), depth });
        }
    }
    Tree {
        species: Species::Pine, base, height, trunk_h, trunk_r, spread, pos: wood.pos, parent: wood.parent, radius, load, reach: wood.reach, flex: wood.flex, leaves, lobes,
        crown: [0.0, mix(trunk_h, height, 0.42), 0.0],
    }
}
