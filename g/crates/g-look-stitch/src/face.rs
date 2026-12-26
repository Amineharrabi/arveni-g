//! Eyes, mouths and markings: small areas of satin over the finished body. What each area is, the world says in [`g_core::eyes`].
use crate::{sew::*, thread::*, yarn::Yarn};
use g_core::{eyes::{Mark, Role}, *};
use g_draw::P;

fn center(p: &[P]) -> P { let n = p.len().max(1) as f64; p.iter().fold([0.0; 2], |s, q| [s[0] + q[0] / n, s[1] + q[1] / n]) }
fn turn(w: P, by: f64) -> P { let (s, c) = by.sin_cos(); [w[0] * c - w[1] * s, w[0] * s + w[1] * c] }
/// Which way a direction in the world runs on the picture
fn heading(hand: &Hand, c: V3, d: V3, r: f64) -> P {
    let (a, b) = (hand.view.at(mad(c, d, -0.3 * r)), hand.view.at(mad(c, d, 0.3 * r)));
    let l = far(a, b);
    if l.is_finite() && l > 0.02 { [(b[0] - a[0]) / l, (b[1] - a[1]) / l] } else { [1.0, 0.0] }
}

/// Fill a closed outline with satin that runs along `way`. Its rows are counted from its middle, so they go where it goes.
pub fn area(hand: &Hand, shape: &[P], way: P, wide: f64, ink: &dyn Fn(P, i64) -> V3, make: Make, seed: i64, open: &dyn Fn(P) -> bool, out: &mut Vec<Stitch>) {
    if shape.len() < 3 || !shape.iter().flatten().all(|x| x.is_finite()) { return; }
    satin(&[shape.to_vec()], way, center(shape), 0.76 * wide, |a, b, row| {
        let seed = seed.wrapping_mul(4099) + row;
        let l = far(a, b);
        if l < 0.7 * hand.k { return; }
        // Never through one hole twice: every second thread goes a little further
        let more = (0.25 + 0.4 * (row & 1) as f64) * hand.k / l;
        let whole = Stitch { arch: 0.5, make, ..Stitch::new(along(a, b, -more), along(a, b, 1.0 + more), wide, [0.0; 3]) };
        shorten(whole, 1.25 * LONG * hand.k, seed, |s, id| {
            let Some(s) = hand.clip(s, |p, _| open(p)) else { return };
            let ink = ink(s.at(0.5), id);
            // Small shapes tremble less, or they would lose their shape
            let calm = Hand { k: hand.k * clamp(l / (24.0 * hand.k), 0.25, 0.8), view: hand.view, seen: hand.seen, key: hand.key, pose: hand.pose, behind: hand.behind };
            out.push(Stitch { ink, ..calm.alive(s, id) });
        });
    });
}

/// How large an outline is: along `way`, and square to it
fn size(p: &[P], way: P) -> P {
    let (mut a, mut b) = ([f64::MAX, f64::MIN], [f64::MAX, f64::MIN]);
    for q in p { let (x, y) = (q[0] * way[0] + q[1] * way[1], q[1] * way[0] - q[0] * way[1]); a = [a[0].min(x), a[1].max(x)]; b = [b[0].min(y), b[1].max(y)]; }
    [a[1] - a[0], b[1] - b[0]]
}

/// All marks of one eye or one mouth. `r` is its radius in meters, `x` runs across it.
pub fn marks(hand: &Hand, marks: &[Mark], c: V3, x: V3, r: f64, yarn: &Yarn, skin: &[V3; 3], seed: i64, out: &mut Vec<Stitch>) {
    let k = hand.k;
    let z = hand.view.cam.depth(c);
    if z < 0.15 { return; }
    let (px, across) = (r * hand.view.unit(z), heading(hand, c, x, r));
    let open = |p: P| hand.seen.at(p).is_none_or(|s| s.far > z - 0.75 * r - 0.01);
    // The smaller it is, the finer the thread
    let fine = clamp(px / 7.5, 1.7 * k, 3.4 * k);
    for m in marks {
        let line = hand.view.outline(&m.line);
        if line.len() < 3 || !line.iter().flatten().all(|x| x.is_finite()) { continue; }
        let seed = seed * 11 + m.slot as i64;
        let [w, h] = size(&line, across);
        if w.max(h) < 1.2 * k { continue; }
        let color = yarn.face(m.color);
        match m.role {
            Role::Line => {
                // Points of its two sides lie opposite each other
                let n = m.line.len();
                let sides: Vec<(P, P)> = (0..n / 2).map(|i| (hand.view.at(m.line[i]), hand.view.at(m.line[n - 1 - i]))).filter(|s| s.0[0].is_finite() && s.1[0].is_finite()).collect();
                if sides.len() < 2 { continue; }
                let thick = sides.iter().map(|s| far(s.0, s.1)).fold(0.0, f64::max);
                // A broad one is filled, a narrow one is a row of back stitches
                if thick > 7.0 * k && thick * 5.0 > w { area(hand, &line, turn(across, 1.45), fine, &|_, _| color, Make::Floss, seed, &open, out); continue; }
                let path = Path::new(sides.iter().map(|s| along(s.0, s.1, 0.5)).collect());
                let wide = clamp(1.1 * thick, 1.9 * k, THICK * k);
                running(&path, clamp(path.long() / 4.0, 5.0 * k, 13.0 * k), 0.0, wide, color, seed, |s, id| if let Some(s) = hand.clip(s, |p, _| open(p)) { out.push(Stitch { twist: hash(id, 91), ..s }); });
            }
            Role::Field => area(hand, &line, turn(across, 0.14), fine, &|_, _| color, Make::Floss, seed, &open, out),
            Role::Dark => {
                let round = w.min(h) > 0.72 * w.max(h);
                if round && w.max(h) < 9.0 * k { let c = center(&line); if open(c) { out.push(Stitch { twist: hash(seed, 91), ..Stitch::knot(c, 0.5 * (w + h) + 0.8 * k, color) }); } }
                else { area(hand, &line, turn(across, 1.571 + 0.14), fine, &|_, _| color, Make::Floss, seed, &open, out); }
            }
            Role::Lid => area(hand, &line, turn(across, 1.45), clamp(px / 7.0, 1.8 * k, USUAL * k), &|p, id| { let c = center(&line); skin[if p[1] > c[1] + 0.2 * h * (hash(id, 3) + 0.5) { 0 } else { 1 }] }, Make::Floss, seed, &open, out),
            Role::Light | Role::Glint => {
                let make = if m.role == Role::Glint { Make::Floss } else { Make::Metal };
                if w.max(h) < 5.0 * k { let c = center(&line); let l = 0.5 * w.max(h).max(2.4 * k); if open(c) { out.push(Stitch::new([c[0] - across[0] * l, c[1] - across[1] * l], [c[0] + across[0] * l, c[1] + across[1] * l], clamp(h.min(w) * 1.2, 1.8 * k, 3.2 * k), color)); } }
                else { area(hand, &line, turn(across, 0.5), fine.min(2.8 * k), &|_, _| color, make, seed, &open, out); }
            }
        }
    }
}

/// A round marking on the skin: satin that lies across the threads below it
pub fn marking(hand: &Hand, p: &Patch, ink: V3, seed: i64, out: &mut Vec<Stitch>) {
    let (first, last) = (&p.p[..p.nu], &p.p[(p.nv - 1) * p.nu..]);
    let (c, n) = (first[0], p.n[0]);
    let z = hand.view.cam.depth(c);
    if z < 0.15 || dot(n, sub(hand.view.cam.eye, c)) <= 0.0 { return; }
    let line = hand.view.outline(&last[..p.nu - 1]);
    if line.len() < 3 { return; }
    let r = last.iter().map(|q| len(sub(*q, c))).fold(0.0, f64::max);
    let px = r * hand.view.unit(z);
    if px < 1.2 * hand.k { return; }
    let open = |q: P| hand.seen.at(q).is_none_or(|s| s.far > z - 0.6 * r - 0.01);
    area(hand, &line, turn([1.0, 0.0], 0.5 + 0.5 * hash(seed, 3)), clamp(px / 5.0, 2.0 * hand.k, USUAL * hand.k), &|_, _| ink, Make::Floss, seed, &open, out);
}
/// A marking that is a disc around its first row
pub fn is_marking(p: &Patch) -> bool { matches!(p.mat, Mat::Spot | Mat::Blush) && p.nu > 4 && p.nv > 1 && len(sub(p.p[0], p.p[p.nu / 2])) < 1e-6 }
