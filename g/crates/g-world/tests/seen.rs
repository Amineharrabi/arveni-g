//! What a viewer has to be able to see: both who are named by a camera, a hat that flies, and air between two faces.
use arveni::model::{Act, Film};
use g_core::*;
use g_world::{build, World};
use rayon::prelude::*;

/// An owner to the right of a tree, so that the wind takes the hat past the crown
const WIND: &str = r#"
film "Wind" { seed: 5 }
place cliff {
  land: hill(grass: short)
  wind: breeze(0.3)
  elm:  tree(kind: oak, age: 40) on crest
  pip:  octopus(size: big) right of elm
  hat:  bowler on pip
}
shot day for 4.5s {
  camera: wide on elm
  at 2.6s wind: gust(0.9) for 1.8s
  at 3.2s hat:  lifts off, tumbles downwind
}
shot after for 6.5s {
  camera: side on pip
  wind:   gust(0.6) for 4s
  pip:    chases hat
  at 3s   pip: leaps, catches hat
}
"#;
/// Wide and long faces that go to somebody, and somebody who goes to them, with hats on
const FACES: &str = r#"
film "Faces" { seed: 77 }
make owl {
  moves: hops
  size:  0.9
  body:  blob(long: 0.75, tall: 1.0, wide: 0.8, color: plum)
  belly: blob(long: 0.4, tall: 0.6, wide: 0.55, color: cream) on front of body
  tufts: limb(long: 0.32, thick: 0.1, curl: 0.8, count: 2, color: mustard) on top of body
  eyes:  eyes(size: 0.2) on front of body
  feet:  limb(long: 0.18, thick: 0.08, count: 2, color: ink) under body
}
make fox {
  moves: hops
  body:  blob(long: 0.9, tall: 0.6, wide: 0.5, color: coral)
  head:  blob(long: 0.5, tall: 0.45, wide: 0.45, color: coral) on front of body
  snout: blob(long: 0.6, tall: 0.18, wide: 0.2, color: cream) on front of head
  eyes:  eyes(size: 0.13) on front of head
  legs:  limb(long: 0.35, thick: 0.1, count: 4) under body
}
place hill {
  land: hill
  oak:  tree(kind: oak, age: 80) on crest
  bo:   owl right of oak
  moss: octopus far left of bo
  fay:  fox far right of bo
  cap:  bowler on bo
  hat:  bowler on fay
}
shot a for 7s {
  camera: side on moss
  at 0.5s moss: glides to bo
}
shot b for 7s {
  camera: side on fay
  at 0.5s fay: glides to moss
}
shot c for 7s {
  camera: side on bo
  at 0.5s bo: glides to fay
}
"#;

fn read(name: &str, script: &str) -> Film { arveni::read(script).unwrap_or_else(|e| panic!("{name}\n{e:?}")) }
fn scripts() -> Vec<(String, Film)> {
    let mut files: Vec<_> = ["../../../films", "../../../films/first-authors", "../../../language/tests/good", "tests/films"].iter()
        .flat_map(|d| std::fs::read_dir(format!("{}/{d}", env!("CARGO_MANIFEST_DIR"))).unwrap()).map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "arv")).collect();
    files.sort();
    // films/ also holds drafts for a later language
    let mut all: Vec<(String, Film)> = files.iter().filter_map(|p| Some((p.file_name()?.to_string_lossy().to_string(), arveni::read(&std::fs::read_to_string(p).ok()?).ok()?))).collect();
    assert!(all.len() > 25, "only {} scripts were found", all.len());
    all.extend([("WIND".into(), read("WIND", WIND)), ("FACES".into(), read("FACES", FACES))]);
    all
}
/// Every fault of every script, and whether there is any
fn check(what: &(dyn Fn(&World) -> Vec<String> + Sync)) {
    let bad: Vec<String> = scripts().into_par_iter().flat_map(|(n, f)| { let w = build(f, Motion::default()); what(&w).into_iter().map(|b| format!("{n}: {b}")).collect::<Vec<_>>() }).collect();
    for b in &bad { println!("{b}"); }
    assert!(bad.is_empty(), "{} faults", bad.len());
}

#[test]
fn two_who_are_named_are_whole() {
    check(&|w| w.film().shots.iter().filter(|s| s.camera.on.len() > 1).filter_map(|shot| {
        let n = (shot.dur * 12.0) as usize;
        let mut worst = (0.0, 0.0);
        for i in 0..=n {
            let s = w.at(shot.start + (shot.dur - 1e-3) * i as f64 / n as f64);
            for (a, who) in s.actors.iter().enumerate().filter(|(_, a)| shot.camera.on.contains(&a.name)) {
                for p in who.patches.iter().filter(|p| !matches!(p.piece, Piece::Arm(_))).chain(s.props.iter().filter(|h| h.owner == Some(a)).flat_map(|h| &h.patches)) {
                    for q in &p.p { let c = s.cam.project(*q); let out = if c[2] > 0.0 { c[0].abs().max(c[1]).max(-c[1] - 0.05) } else { 9.0 }; if out > worst.0 { worst = (out, s.t); } }
                }
            }
        }
        (worst.0 > 0.98).then(|| format!("{} {:.1}s: somebody reaches {:.2} of the way to the edge", shot.name, worst.1, worst.0))
    }).collect());
}

/// How much of a hat the camera sees past leaves and wood, 0 to 1. `None` if it is out of the picture.
fn seen(w: &World, s: &State, h: &Prop) -> Option<f64> {
    let eye = s.cam.eye;
    let c = s.cam.project(h.p);
    if c[2] < 0.5 || c[0].abs() > 1.0 || c[1].abs() > 1.0 { return None; }
    let mid = mad(h.p, h.up, 0.1 * h.scale);
    let (long, way) = (len(sub(mid, eye)), norm(sub(mid, eye)));
    let things: Vec<(V3, f64)> = w.trees().iter().zip(&s.trees).flat_map(|(tree, now)| now.leaves.iter().copied().zip(tree.leaves.iter().map(|l| 0.6 * l.size)).chain(now.nodes.iter().copied().zip(tree.radius.iter().copied())))
        .filter(|(p, r)| { let d = sub(*p, eye); let k = dot(d, way); k > 0.3 && k < long && len(sub(d, mul(way, k))) < 2.0 * r + 0.4 }).collect();
    let free = (0..9).filter(|i| {
        let (y, x) = (*i as f64 / 8.0 * TAU).sin_cos();
        let mark = if *i == 0 { mid } else { add(mid, add(mul(s.cam.r, 0.24 * x * h.scale), mul(s.cam.u, 0.15 * y * h.scale))) };
        let way = norm(sub(mark, eye));
        things.iter().all(|(p, r)| { let d = sub(*p, eye); len(sub(d, mul(way, dot(d, way)))) > *r })
    }).count();
    Some(free as f64 / 9.0)
}

#[test]
fn a_hat_in_the_wind_can_be_seen() {
    check(&|w| {
        let first = w.at(0.0);
        (0..first.props.len()).filter_map(|h| {
            let (mut dark, mut worst, mut before) = (0, (0, 0.0), first.props[h].p);
            for i in 1..(w.film().dur * 12.0) as usize {
                let s = w.at(i as f64 / 12.0);
                let hat = &s.props[h];
                let flies = hat.mode == PropMode::Air && len(sub(hat.p, before)) > 0.01 && hat.p[1] - w.height(hat.p[0], hat.p[2]) > 0.5;
                before = hat.p;
                dark = if flies && seen(w, &s, hat).is_some_and(|v| v < 0.5) { dark + 1 } else { 0 };
                if dark > worst.0 { worst = (dark, s.t); }
            }
            (worst.0 > 3).then(|| format!("{:.1}s: {} was hidden for {:.1} s", worst.1, first.props[h].name, worst.0 as f64 / 12.0))
        }).collect()
    });
}

/// Everything solid about somebody: all but an octopus's arms, and the hat on their head
fn solid(s: &State, a: usize) -> Vec<V3> {
    let hats = s.props.iter().filter(|h| h.owner == Some(a) && h.mode == PropMode::Worn).flat_map(|h| &h.patches);
    s.actors[a].patches.iter().filter(|p| !matches!(p.piece, Piece::Arm(_))).chain(hats).flat_map(|p| &p.p).copied().step_by(3).collect()
}

#[test]
fn there_is_air_between_two_faces() {
    check(&|w| {
        let (film, first) = (w.film(), w.at(0.0));
        let find = |n: &str| first.actors.iter().position(|a| a.name == n);
        let mut bad = Vec::new();
        for shot in &film.shots { for e in &shot.events {
            let Act::Glide { target } = &e.act else { continue };
            let (Some(a), Some(b)) = (find(&e.who), find(target)) else { continue };
            // From the moment they have arrived until one of them moves on, in space and side by side in the picture
            let (mut t, mut still, mut least, mut side) = (shot.start + e.t + 0.3, 0, (f64::MAX, 0.0), f64::MAX);
            let mut last = w.at(t);
            while t < shot.start + shot.dur - 0.15 {
                t += 0.1;
                let s = w.at(t);
                let moved = [a, b].iter().any(|k| len(sub(s.actors[*k].root, last.actors[*k].root)) > 0.002);
                if moved && still > 3 { break; }
                still = if moved { 0 } else { still + 1 };
                if still > 3 {
                    let (p, q) = (solid(&s, a), solid(&s, b));
                    let air = p.iter().map(|x| q.iter().map(|y| len(sub(*x, *y))).fold(f64::MAX, f64::min)).fold(f64::MAX, f64::min);
                    if air < least.0 { least = (air, t); }
                    let span = |v: &[V3]| v.iter().map(|x| dot(sub(*x, s.actors[a].root), s.cam.r)).fold((f64::MAX, f64::MIN), |m, x| (m.0.min(x), m.1.max(x)));
                    let ((a0, a1), (b0, b1)) = (span(&p), span(&q));
                    side = side.min((a0 - b1).max(b0 - a1));
                }
                last = s;
            }
            if least.0 < 0.08 || side < 0.05 { bad.push(format!("{} {:.1}s: {} stands {:.2} m from {target}, {side:.2} m in the picture", shot.name, least.1, e.who, least.0)); }
        } }
        bad
    });
}
