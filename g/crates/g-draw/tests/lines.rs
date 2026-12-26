//! Lines of a surface, on the processor alone: a limb that waves and curls, a ball, a cup, and surfaces that make no sense.
use g_core::*;
use g_draw::*;

const W: f64 = 1920.0;
const H: f64 = 1080.0;
fn view() -> View { View::new(Cam::new([0.0, 1.0, 6.0], [0.0, 1.0, 0.0], 40.0, W / H), W, H) }

/// A tapering limb that hangs in the air and swings. `curl` rolls it up.
fn limb(t: f64, curl: f64) -> Patch {
    let (n, nu) = (40, 15);
    let (mut line, mut at, mut a) = (Vec::new(), [-1.2, 1.0, 0.0], 0.0);
    for i in 0..n {
        line.push(at);
        let s = i as f64 / (n - 1) as f64;
        a += 0.09 * (t * TAU + s * 5.0).sin() + curl * s * 0.11;
        let side = 0.35 * (t * TAU * 0.7 + 1.0).sin();
        at = add(at, mul(norm([a.cos(), a.sin(), side]), 0.065));
    }
    let rad: Vec<f64> = (0..n).map(|i| mix(0.16, 0.02, i as f64 / (n - 1) as f64)).collect();
    let (mut p, mut m) = (Vec::new(), Vec::new());
    for i in 0..n {
        let way = norm(sub(line[(i + 1).min(n - 1)], line[i.max(1) - 1]));
        let x = norm(cross(way, [0.0, 0.0, 1.0]));
        let y = cross(x, way);
        for k in 0..nu { let (s, c) = (k as f64 / (nu - 1) as f64 * TAU).sin_cos(); let d = add(mul(x, c), mul(y, s)); m.push(d); p.push(mad(line[i], d, rad[i])); }
    }
    Patch { mat: Mat::Skin, tint: 0, piece: Piece::Hill, nu, nv: n, p, n: m, spine: Some((line, rad)), glow: 0.0 }
}
fn lines(p: &Patch, kind: Kind) -> Vec<Chain> { trace(p, Who::Actor(0).code(3), None, &view(), &Ruler::of(p), None).into_iter().filter(|c| c.kind == kind).collect() }
fn gap(a: P, b: P) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }
fn off(c: &Chain, p: P) -> f64 {
    let n = c.spots.len();
    (0..n).map(|i| {
        let (a, b) = (c.spots[i].at, c.spots[(i + 1) % n].at);
        let k = clamp01(((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / gap(a, b).powi(2).max(1e-9));
        gap(p, [mix(a[0], b[0], k), mix(a[1], b[1], k)])
    }).fold(f64::MAX, f64::min)
}

#[test]
fn a_waving_limb_keeps_one_calm_line_around_it() {
    for curl in [0.0, 1.0, 2.2] {
        let (mut before, mut worst): (Option<(Patch, Chain)>, f64) = (None, 0.0);
        for frame in 0..96 {
            let p = limb(frame as f64 / 48.0, curl);
            let all = lines(&p, Kind::Contour);
            // Whatever else there is appears and goes as a crumb, where the limb passes over itself
            let main = all.iter().max_by(|a, b| a.long.total_cmp(&b.long)).expect("a limb has an outline").clone();
            assert!(main.closed, "curl {curl}, frame {frame}: the outline goes around the tip and the root");
            assert!(all.iter().map(|c| c.long).sum::<f64>() < 1.25 * main.long, "curl {curl}, frame {frame}: the outline fell apart");
            assert_eq!(main.id, all[0].id, "the longest line comes first and keeps its number");
            if let Some((q, old)) = &before {
                assert_eq!(old.id, main.id);
                // Every point went where the surface under it went, or slid a little along the roundness of the limb
                for s in &old.spots {
                    let (a, b) = (view().at(q.sample(s.uv[0], s.uv[1]).p), view().at(p.sample(s.uv[0], s.uv[1]).p));
                    worst = worst.max(off(&main, [s.at[0] + b[0] - a[0], s.at[1] + b[1] - a[1]]));
                }
            }
            before = Some((p, main));
        }
        println!("curl {curl}: no point left the surface's own way by more than {worst:.1} px in a frame");
        assert!(worst < 9.0, "curl {curl}: {worst}");
    }
}

#[test]
fn the_body_is_always_on_the_left() {
    for frame in 0..48 {
        let p = limb(frame as f64 / 48.0, 0.8);
        let v = view();
        for c in lines(&p, Kind::Contour) {
            for w in c.spots.windows(3) {
                let way = [w[2].at[0] - w[0].at[0], w[2].at[1] - w[0].at[1]];
                let out = { let (a, b) = (v.at(w[1].p), v.at(mad(w[1].p, w[1].n, 0.01))); [b[0] - a[0], b[1] - a[1]] };
                // Around the tip the surface has an edge and faces no one way
                if w[1].uv[1] < 0.02 || w[1].uv[1] > 0.96 || gap(w[0].at, w[2].at) < 2.0 { continue; }
                assert!(-way[1] * out[0] + way[0] * out[1] > -0.2 * gap(w[0].at, w[2].at) * out[0].hypot(out[1]), "frame {frame}: the line turned around at {:?}", w[1].at);
            }
        }
    }
}

#[test]
fn a_ball_is_drawn_as_the_circle_it_is() {
    let ball = |c: V3, nu, nv| Patch::build(Mat::Skin, Piece::Hill, nu, nv, PatchSpec { outward: Some(c), wrap: true }, |u, v| { let ((s, k), (sv, cv)) = ((u * TAU).sin_cos(), (v * TAU / 2.0).sin_cos()); mad(c, [s * sv, cv, k * sv], 0.5) });
    let v = view();
    for (nu, nv) in [(25, 13), (33, 21)] {
        let all = lines(&ball([0.0, 1.0, 0.0], nu, nv), Kind::Contour);
        assert_eq!((all.len(), all[0].closed), (1, true));
        // What the eye sees of a ball is a little less than half of it
        let r = 0.5 / (36.0f64 - 0.25).sqrt() * v.foc;
        for s in &all[0].spots { assert!((gap(s.at, [W / 2.0, H / 2.0]) - r).abs() < 0.012 * r, "{} instead of {r}", gap(s.at, [W / 2.0, H / 2.0])); }
        assert!((all[0].long - TAU * r).abs() < 0.02 * TAU * r);
        assert!(lines(&ball([0.0, 1.0, 0.0], nu, nv), Kind::Border).is_empty(), "a ball ends nowhere");
        assert!(all[0].spots.iter().all(|s| s.near == 80.0 && s.seen == 1.0));
    }
}

#[test]
fn a_cup_shows_its_rim_and_a_sheet_its_edge() {
    let cup = Patch::build(Mat::Plain, Piece::Hill, 25, 8, PatchSpec { outward: Some([0.0, 1.0, 0.0]), wrap: true }, |u, v| { let (s, c) = (u * TAU).sin_cos(); [0.4 * s, 0.6 + 0.8 * v, 0.4 * c] });
    let rims = lines(&cup, Kind::Border);
    assert_eq!(rims.iter().filter(|c| c.closed).count(), 2);
    assert!(rims[0].id != rims[1].id);
    // Its two sides end at the rims. They have different names although they are equally long.
    let sides = lines(&cup, Kind::Contour);
    assert_eq!((sides.len(), sides.iter().any(|c| c.closed)), (2, false));
    assert!(sides[0].id != sides[1].id);
    let sheet = Patch::build(Mat::Cloth, Piece::Hill, 6, 5, PatchSpec { outward: None, wrap: false }, |u, v| [u - 0.5, 1.0 + v * 0.5, 0.0]);
    let edge = lines(&sheet, Kind::Border);
    assert_eq!((edge.len(), edge[0].closed), (1, true));
    let k = view().foc / 6.0;
    assert!((edge[0].long - 3.0 * k).abs() < 0.05 * k, "{} instead of {}", edge[0].long, 3.0 * k);
}

#[test]
fn nothing_breaks_the_tracer() {
    let v = view();
    let good = limb(0.0, 1.0);
    let mut all = vec![good.clone()];
    for bad in [[f64::NAN; 3], [f64::INFINITY, 0.0, 0.0], [0.0, 1.0, 6.0], [0.0, 1.0, 9.0], [1e9, 1e9, 1e9]] { let mut p = good.clone(); for k in [0, 17, 300, 599] { p.p[k] = bad; } all.push(p); }
    all.push(Patch { p: vec![[0.0, 1.0, 0.0]; good.p.len()], ..good.clone() });
    all.push(Patch { p: vec![], n: vec![], ..good.clone() });
    all.push(Patch { nu: 1, nv: 1, ..good.clone() });
    all.push(Patch { spine: Some((vec![], vec![])), ..good.clone() });
    // Right through the lens
    all.push(Patch { p: good.p.iter().map(|p| add(*p, [0.0, 0.0, 6.0])).collect(), ..good.clone() });
    // Boxes with edges: as they are, tiny and huge, flat, with normals from nowhere, and right through the lens
    let block = |size: V3, at: V3| { let (h, r) = (mul(size, 0.5), 0.02); let turn = |k: usize| (k as f64 * TAU / 16.0 + TAU / 32.0).sin_cos();
        let q: Vec<(V3, V3)> = (0..8).flat_map(|j| (0..17).map(move |i| { let ((s, c), up) = (turn(i % 16 / 2 * 2 + i % 2), [-1.0, -1.0, -0.7, 0.0, 0.0, 0.7, 1.0, 1.0][j]); let out = if j == 0 || j == 7 { 0.0 } else { 1.0 }; (add(at, [s.signum() * h[0] * out, up * h[1], c.signum() * h[2] * out]), norm([s * r, up * r, c * r])) })).collect();
        Patch { mat: Mat::Plain, nu: 17, nv: 8, p: q.iter().map(|q| q.0).collect(), n: q.iter().map(|q| q.1).collect(), spine: None, ..good.clone() } };
    for (size, at) in [([0.7, 0.3, 0.5], [0.0, 1.0, 0.0]), ([1e-9; 3], [0.0, 1.0, 0.0]), ([1e4; 3], [0.0; 3]), ([1.0, 0.0, 1.0], [0.0, 1.0, 0.0]), ([1.0; 3], [0.0, 1.0, 6.0])] {
        let p = block(size, at);
        all.push(Patch { n: vec![[0.0; 3]; p.n.len()], ..p.clone() });
        all.push(Patch { n: vec![[f64::NAN; 3]; p.n.len()], ..p.clone() });
        all.push(p);
    }
    for p in all {
        for c in trace(&p, 1, None, &v, &Ruler::of(&p), None) {
            assert!(c.long.is_finite() && c.spots.len() > 1);
            for s in &c.spots { assert!(s.at.iter().chain(&s.uv).chain(&s.place).chain(&s.p).all(|x| x.is_finite()) && s.z > 0.0, "{s:?}"); }
            let _ = c.runs();
        }
    }
}

#[test]
fn a_ring_is_cut_where_it_is_hidden() {
    let p = limb(0.0, 0.0);
    let mut c = lines(&p, Kind::Contour).remove(0);
    let n = c.spots.len();
    for i in 40..60 { c.spots[i].seen = 0.0; }
    let runs = c.runs();
    assert_eq!((runs.len(), runs[0].closed, runs[0].spots.len()), (1, false, n - 20));
    assert_eq!(runs[0].spots[0].at, c.spots[60].at, "it starts behind the gap, not in the middle of what can be seen");
    for s in &mut c.spots { s.seen = 0.0; }
    assert!(c.runs().is_empty());
}

/// The outline of a set of points, counterclockwise
fn hull(mut p: Vec<P>) -> Vec<P> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let half = |p: &mut dyn Iterator<Item = P>| {
        let mut h: Vec<P> = Vec::new();
        for q in p { while h.len() > 1 && { let (a, b) = (h[h.len() - 2], h[h.len() - 1]); (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) <= 0.0 } { h.pop(); } h.push(q); }
        h.pop();
        h
    };
    let mut low = half(&mut p.iter().copied());
    low.extend(half(&mut p.iter().rev().copied()));
    low
}
#[test]
fn hard_parts_have_straight_edges_and_sharp_corners() {
    let script = "film \"A\" { seed: 5 }\nmake thing {\n  base: box(long: 0.7, tall: 0.3, wide: 0.5)\n  post: bar(long: 1.2, thick: 0.06) on top of base\n  cone: bar(long: 0.5, thick: 0.3, tip: 0.2) on top of post\n  plate: disc(size: 0.8, thick: 0.05) on top of cone\n  slab: box(long: 0.02, tall: 0.9, wide: 0.6) 1 behind base\n  knob: ball(size: 0.3) 1 in front of base\n}\nplace p {\n  land: hill\n  a: thing on crest\n}\nshot s for 2s {\n  camera: medium on a\n}";
    let world = g_world::build(arveni::read(script).unwrap_or_else(|p| panic!("{p:?}")), Motion::default());
    let state = world.at(0.5);
    let a = &state.actors[0];
    assert_eq!(a.patches.len(), 6);
    for turn in 0..24 {
        let (s, c) = (turn as f64 / 24.0 * TAU + 0.13).sin_cos();
        let v = View::new(Cam::new(add(a.middle, [4.0 * s, 0.3 + 0.1 * turn as f64, 4.0 * c]), a.middle, 40.0, W / H), W, H);
        for (n, p) in a.patches.iter().enumerate() {
            let all: Vec<Chain> = trace(p, 1, None, &v, &Ruler::of(p), None).into_iter().filter(|c| c.kind == Kind::Contour).collect();
            assert!(all.len() == 1 && all[0].closed, "part {n}, turn {turn}: {} lines", all.len());
            let edge = hull(p.p.iter().map(|q| v.at(*q)).collect());
            let round = |q: P| (0..edge.len()).map(|i| { let (a, b) = (edge[i], edge[(i + 1) % edge.len()]); let k = clamp01(((q[0] - a[0]) * (b[0] - a[0]) + (q[1] - a[1]) * (b[1] - a[1])) / gap(a, b).powi(2).max(1e-9)); gap(q, [mix(a[0], b[0], k), mix(a[1], b[1], k)]) }).fold(f64::MAX, f64::min);
            // The line is everywhere on the edge, and it leaves out no corner
            for d in all[0].spots.iter().map(|s| round(s.at)).chain(edge.iter().map(|q| off(&all[0], *q))) { assert!(d < 2.5, "part {n}, turn {turn}: {d:.1} px beside the edge"); }
        }
    }
}

#[test]
fn a_box_shows_the_edges_between_the_sides_that_can_be_seen() {
    let script = "film \"A\" { seed: 5 }\nmake thing {\n  base: box(long: 0.7, tall: 0.3, wide: 0.5)\n  ball: ball(size: 0.3) on top of base\n  post: bar(long: 1, thick: 0.1) on top of ball\n}\nplace p {\n  land: hill\n  a: thing on crest\n}\nshot s for 2s {\n  camera: medium on a\n}";
    let world = g_world::build(arveni::read(script).unwrap_or_else(|p| panic!("{p:?}")), Motion::default());
    let state = world.at(0.5);
    let p = &state.actors[0].patches;
    let mid = |p: &Patch| mul(p.p.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / p.p.len() as f64);
    let seen = |p: &Patch, from: V3| -> f64 {
        let v = View::new(Cam::new(add(mid(p), from), mid(p), 40.0, W / H), W, H);
        // Meters of crease, not pixels: the same from everywhere
        trace(p, 1, None, &v, &Ruler::of(p), None).iter().filter(|c| c.kind == Kind::Crease).map(|c| (0..c.spots.len() - 1 + c.closed as usize).map(|i| { let (a, b) = (&c.spots[i], &c.spots[(i + 1) % c.spots.len()]); if a.seen.min(b.seen) > 0.5 { len(sub(a.p, b.p)) } else { 0.0 } }).sum::<f64>()).sum()
    };
    // Three sides meet in one corner, two along one edge, and one side alone has none
    for (x, y, z) in [(2.0, 1.6, 2.0), (-2.0, 1.6, 2.0), (2.0, -1.6, -2.0), (-2.0, 1.6, -2.0)] {
        let corner = seen(&p[0], [x, y, z]);
        assert!((corner - 1.5).abs() < 0.12, "{corner:.2} m of edges instead of 0.3 + 0.7 + 0.5");
    }
    let side = seen(&p[0], [2.0, 0.0, 2.0]);
    assert!((side - 0.3).abs() < 0.05, "{side:.2} m of edges instead of 0.3");
    // What is round has no edges, and a rod only one, around the end that can be seen
    assert_eq!(seen(&p[1], [2.0, 1.6, 2.0]), 0.0);
    let end = seen(&p[2], [2.0, 1.6, 2.0]);
    assert!((0.1..0.33).contains(&end), "{end:.2} m around the end of a rod");
}

#[test]
fn where_a_limb_passes_through_the_ground_there_is_one_line() {
    // A limb that stands upright, with the ground somewhere along it
    let p = { let p = limb(0.1, 0.0); let turn = |q: &V3| [q[1] - 1.0, q[0] + 1.4, q[2]]; Patch { p: p.p.iter().map(turn).collect(), n: p.n.iter().map(|n| [n[1], n[0], n[2]]).collect(), spine: p.spine.map(|(l, r)| (l.iter().map(turn).collect(), r)), ..p } };
    let line = seams(&p, p.p.iter().map(|q| q[1] - 0.8).collect(), 1, None, &view(), &Ruler::of(&p), None);
    assert_eq!(line.len(), 1);
    assert!(line[0].closed && line[0].kind == Kind::Seam);
    assert!(line[0].spots.iter().all(|s| (s.p[1] - 0.8).abs() < 0.01), "{:?}", line[0].spots.iter().map(|s| s.p[1]).collect::<Vec<_>>());
    // Nothing touches, nothing makes sense: no line, and nothing breaks
    assert!(seams(&p, vec![1.0; p.p.len()], 1, None, &view(), &Ruler::of(&p), None).is_empty());
    assert!(seams(&p, vec![f64::NAN; p.p.len()], 1, None, &view(), &Ruler::of(&p), None).is_empty());
    assert!(seams(&p, vec![], 1, None, &view(), &Ruler::of(&p), None).is_empty());
}
