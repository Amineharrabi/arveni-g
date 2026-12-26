//! An oak. Buds compete for light inside the crown (space colonization), and branches
//! thicken by what they carry. At 60 years it matches the prototype number for number, until `root` in tree.rs readies its foot for a slope.
use crate::tree::{lobe_of, Wood, ROOT};
use arveni::model::Species;
use g_core::*;

const STEP: f64 = 0.27;
const KILL: f64 = 0.42;
struct Bud { p: V3, near: u32, d: f64, alive: bool }

pub fn grow(age: f64, mut r: Rng, base: V3) -> Tree {
    let mut r = move || r.next();
    let height = 3.4 + 6.4 * (1.0 - (-age / 55.0).exp()) * 1.35;
    // A young oak still reaches up more than out
    let (trunk_h, spread) = (height * 0.2, height * 0.6 * mix(0.7, 1.0, smooth(8.0, 55.0, age)));

    // The crown is a crowd of leafy masses with sky between them
    let count = 15;
    let lobes: Vec<Lobe> = (0..count).map(|i| {
        let (az, u) = (i as f64 * 2.39996 + 0.4, (i as f64 + 0.5) / count as f64);
        let el = clamp(u * 1.08 - 0.12, -0.1, 0.98).asin();
        let out = el.cos() * (0.86 + r() * 0.2);
        let c = [az.cos() * out * spread * 0.8, height * 0.47 + el.sin() * height * 0.37 + (r() - 0.5) * height * 0.05, az.sin() * out * spread * 0.62];
        Lobe { c, r: height * (0.155 + r() * 0.055) * (1.05 - 0.15 * u), index: i, node: 0 }
    }).collect();
    let mut buds = Vec::with_capacity(count * 250);
    for l in &lobes { for _ in 0..250 {
        let d = norm([r() - 0.5, r() - 0.5, r() - 0.5]);
        let q = r().powf(0.4) * l.r;
        buds.push(Bud { p: [l.c[0] + d[0] * q, l.c[1] + d[1] * q * 0.8, l.c[2] + d[2] * q], near: 0, d: 1e9, alive: true });
    } }

    let mut wood = Wood::default();
    let mut tip = wood.put([0.0, -0.35, 0.0], ROOT, 0.0);
    let mut y = 0.0;
    while y < trunk_h { tip = wood.put([0.16 * (y * 1.5).sin() + 0.05 * y, y, 0.1 * (y * 1.1 + 1.0).sin()], tip, 0.0); y += 0.22; }
    let mut fresh = 0;
    for _ in 0..170 {
        for b in buds.iter_mut().filter(|b| b.alive) { for (i, &q) in wood.pos.iter().enumerate().skip(fresh) {
            let d = len(sub(b.p, q));
            if d < b.d { b.d = d; b.near = i as u32; if d < KILL { b.alive = false; } }
        } }
        fresh = wood.pos.len();
        // Which way each node is pulled, in the order buds first ask
        let (mut slot, mut pull) = (vec![usize::MAX; fresh], Vec::<(u32, V3)>::new());
        for b in buds.iter().filter(|b| b.alive) {
            let s = &mut slot[b.near as usize];
            if *s == usize::MAX { *s = pull.len(); pull.push((b.near, [0.0; 3])); }
            let g = &mut pull[*s].1;
            *g = add(*g, norm(sub(b.p, wood.at(b.near))));
        }
        if pull.is_empty() { break; }
        for (i, g) in pull {
            let q = wood.at(i);
            let came = match wood.parent[i as usize] { ROOT => [0.0, 1.0, 0.0], from => norm(sub(q, wood.at(from))) };
            let gnarl = [noise(q[0] * 0.9, q[1] * 0.9, q[2] * 0.9), noise(q[0] * 0.9 + 40.0, q[1] * 0.9, q[2] * 0.9) * 0.6, noise(q[0] * 0.9, q[1] * 0.9 + 40.0, q[2] * 0.9)];
            wood.put(mad(q, norm(add(add(norm(g), mul(came, 0.55)), mul(gnarl, 0.55))), STEP), i, 0.0);
        }
        if wood.pos.len() > 9000 { break; }
    }

    let (n, load) = (wood.pos.len(), wood.load());
    let trunk_r = 0.13 + age.min(60.0) * 0.0052 + (age - 60.0).max(0.0) * 0.0034;
    let mut radius: Vec<f64> = load.iter().map(|l| (trunk_r * (l / load[0]).powf(0.46)).max(0.011)).collect();
    let mut heir = vec![0; n]; // the main limb keeps its girth through a fork
    for i in 1..n { let p = wood.parent[i] as usize; if heir[p] == 0 || load[i] > load[heir[p]] { heir[p] = i; } }
    for i in 1..n { let p = wood.parent[i] as usize; if heir[p] == i { radius[i] = radius[i].max(radius[p] * 0.9); } }
    // That rule alone leaves some limbs ending in stumps. At 60 the prototype hides them in leaves and we must match it.
    // At other ages, what's left of a limb limits its girth too.
    let mut left = vec![0.0_f64; n];
    for i in (1..n).rev() { let p = wood.parent[i] as usize; left[p] = left[p].max(left[i] + STEP); }
    let taper = smooth(0.0, 20.0, (age - 60.0).abs());
    for i in 1..n { radius[i] = radius[i].min(mix(radius[i], 0.012 + left[i] * 0.12, taper)); }
    bend(&mut wood, &radius, &heir, taper);
    let longest = wood.reach.iter().fold(0.0, |a: f64, b| a.max(*b));
    let flex = (0..n).map(|i| {
        let q = wood.reach[i] / longest;
        q.powf(1.7) * 0.75 + (1.0 - radius[i] / trunk_r).max(0.0).powi(6) * 0.12 * q
    }).collect();

    let heart = [0.0, height * 0.55, 0.0];
    let mut leaves = Vec::new();
    for i in 1..n {
        if load[i] > 2.5 || wood.reach[i] < trunk_h * 1.6 { continue; }
        let l = lobe_of(&lobes, wood.pos[i]);
        for _ in 0..9 {
            let d = norm([r() - 0.5, r() - 0.45, r() - 0.5]);
            let p = mad(wood.pos[i], d, 0.1 + r() * 0.34);
            let out = add(norm(sub(p, l.c)), mul(norm(sub(p, heart)), 0.55));
            let nrm = norm(add(out, [(r() - 0.5) * 0.5, 0.15 + (r() - 0.5) * 0.5, (r() - 0.5) * 0.5]));
            leaves.push(Leaf { p, n: nrm, node: i as u32, lobe: l.index as u32, size: 0.15 + r() * 0.1, seed: r(), depth: clamp01(1.0 - len(sub(p, l.c)) / (l.r * 1.25)) });
        }
    }
    if taper > 0.0 { for i in 1..n { if heir[i] == 0 { wood.part(i, 4.0 * taper); } } }
    Tree { species: Species::Oak, base, height, trunk_h, trunk_r, spread, pos: wood.pos, parent: wood.parent, radius, load, reach: wood.reach, flex, leaves, lobes, crown: heart }
}

/// Let stout limbs start along the wood they grow from and then bend away. Joints are one STEP apart, so a sharp turn
/// in wood thicker than that folds its bark, and the limb looks stuck on. What grows on a joint moves along with it.
fn bend(wood: &mut Wood, radius: &[f64], heir: &[usize], much: f64) {
    if much <= 0.0 { return; }
    let (old, n) = (wood.pos.clone(), wood.pos.len());
    let mut done = vec![false; n];
    for i in 2..n {
        if done[i] { continue; }
        let p = wood.parent[i] as usize;
        let shift = sub(wood.pos[p], old[p]);
        wood.pos[i] = add(old[i], shift);
        let (came, out) = (norm(sub(wood.pos[p], wood.pos[wood.parent[p] as usize])), norm(sub(old[i], old[p])));
        let fold = |a: V3, b: V3, i: usize| radius[i] / STEP * clamp(dot(a, b), -1.0, 1.0).acos().min(1.3).tan();
        let mut worst = fold(came, out, i);
        if worst <= 0.6 { continue; }
        // Bend slowly, over a length that suits the wood below, and end up where the limb was going anyway
        let (mut line, mut far, mut way) = (vec![i], vec![STEP], out);
        while far[far.len() - 1] < 3.4 * radius[p] {
            let (at, h) = (line[line.len() - 1], heir[line[line.len() - 1]]);
            if h == 0 { break; }
            let next = norm(sub(old[h], old[at]));
            worst = worst.max(fold(way, next, h)); // a sharp turn further on needs the whole bend
            way = next;
            line.push(h);
            far.push(far[far.len() - 1] + STEP);
        }
        let k = much * smooth(0.6, 1.1, worst);
        let (end, long) = (line[line.len() - 1], far[far.len() - 1]);
        let pull = len(sub(old[end], wood.pos[p])); // a limb that curls back must not make a loop
        let on = match heir[end] { 0 => out, h => norm(sub(old[h], old[end])) };
        for (&j, s) in line.iter().zip(far) {
            let u = s / long;
            let (a, b, c) = ((1.0 + 2.0 * u) * (1.0 - u).powi(2), u * (1.0 - u).powi(2) * pull, u * u * (1.0 - u) * pull);
            let q = mad(mad(mix3(old[end], wood.pos[p], a), came, b), on, -c);
            wood.pos[j] = mix3(mad(old[j], shift, 1.0 - u), q, k);
            done[j] = true;
        }
    }
}
