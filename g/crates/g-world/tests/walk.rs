//! An octopus that goes to somebody walks there on eight arms: no foot slides, and it arrives beside them.
use arveni::model::Act;
use g_core::*;
use g_world::{build, World};

const PLACE: &str = "film \"Walk\" { seed: 3 }\nmake snail {\n  size: 0.8\n  body: slug(long: 1.2, lift: 0.5)\n  eyes: stalks on front of body\n}\nplace hill {\n  land: hill(flowers: many)\n  oak: tree on crest\n  pip: octopus under oak\n  dot: snail far left of pip\n  tim: octopus(size: big, skin: teal) far right of pip\n  hat: bowler on pip\n}\n";
fn world(shots: &str) -> World {
    let film = arveni::read(&format!("{PLACE}{shots}")).unwrap_or_else(|e| panic!("{shots}\n{e:?}"));
    build(film, Motion::default())
}
fn who<'a>(s: &'a State, name: &str) -> &'a Actor { s.actors.iter().find(|a| a.name == name).unwrap() }
fn apart(a: V3, b: V3) -> f64 { (a[0] - b[0]).hypot(a[2] - b[2]) }
/// Where each arm touches the ground, or would
fn feet(a: &Actor) -> Vec<V3> { a.patches.iter().filter(|p| matches!(p.piece, Piece::Arm(_))).map(|p| p.spine.as_ref().unwrap().0[12]).collect() }

/// Largest speed of a foot on the ground, fewest feet on the ground, largest speed and jolt of the body
fn walk(w: &World, name: &str, from: f64, to: f64) -> (f64, usize, f64, f64) {
    const RATE: f64 = 120.0;
    let all: Vec<(V3, Vec<V3>)> = (0..((to - from) * RATE) as usize).map(|i| { let s = w.at(from + i as f64 / RATE); let a = who(&s, name); (a.root, feet(a)) }).collect();
    let up = |p: &V3| p[1] - w.height(p[0], p[2]);
    let low = all.iter().flat_map(|a| a.1.iter().map(up)).fold(f64::MAX, f64::min) + 0.012;
    let (mut slide, mut fewest) = (0.0f64, 8);
    for q in all.windows(2) {
        let down: Vec<usize> = (0..8).filter(|k| up(&q[0].1[*k]) < low && up(&q[1].1[*k]) < low).collect();
        fewest = fewest.min(down.len());
        for k in down { slide = slide.max(apart(q[0].1[k], q[1].1[k]) * RATE); }
    }
    let speeds: Vec<f64> = all.windows(2).map(|q| apart(q[0].0, q[1].0) * RATE).collect();
    (slide, fewest, speeds.iter().copied().fold(0.0, f64::max), speeds.windows(2).map(|v| (v[1] - v[0]).abs()).fold(0.0, f64::max))
}

#[test]
fn feet_stay_where_they_land() {
    for (shot, end) in [("shot a for 8s { at 0.5s pip: glides to dot }", 7.0), ("shot a for 8s { at 0.5s pip: glides to tim }", 7.0), ("shot a for 4s { at 0.5s pip: glides to dot }", 3.9), ("shot a for 8s { at 0.5s tim: glides to pip }", 7.0)] {
        let w = world(shot);
        let name = if shot.contains("tim: ") { "tim" } else { "pip" };
        let (slide, fewest, fast, jolt) = walk(&w, name, 0.4, end);
        println!("{shot}: feet slide {slide:.3} m/s, at least {fewest} on the ground, {fast:.2} m/s, jolt {jolt:.3}");
        // The last steps gather the feet, and may brush the ground as they come down
        assert!(slide < 0.35, "a foot slides at {slide:.2} m/s");
        assert!(fewest >= 2 && fast < 2.6 && jolt < 0.12);
    }
}

#[test]
fn it_arrives_beside_them_and_stands_still() {
    for (goal, near) in [("dot", 2.0), ("tim", 2.8), ("oak", 3.5)] {
        let w = world(&format!("shot a for 9s {{ at 0.5s pip: glides to {goal} }}\nshot b for 1s {{ }}"));
        let (s, later) = (w.at(8.0), w.at(8.9));
        let to = s.actors.iter().find(|a| a.name == goal).map_or_else(|| w.trees()[0].base, |a| a.root);
        let far = apart(who(&s, "pip").root, to);
        assert!((0.9..near).contains(&far), "{goal}: {far:.2} m away");
        for (p, q) in feet(who(&s, "pip")).iter().zip(feet(who(&later, "pip"))) { assert!(apart(*p, q) < 0.12, "{goal}: a foot is still busy"); }
    }
}

#[test]
fn a_cut_does_not_stop_it() {
    // Too far for one shot: it goes on in the next, at the same speed
    let w = world("shot a for 2s { at 0.8s pip: glides to dot }\nshot b for 6s { camera: close on pip and dot }");
    let at = |t: f64| who(&w.at(t), "pip").root;
    let speed = |t: f64| apart(at(t), at(t + 0.02)) / 0.02;
    assert!(apart(at(1.999), at(2.001)) < 0.02, "it jumps at the cut");
    assert!(speed(1.95) > 0.5 && speed(2.0) > 0.5, "it stops at the cut: {:.2}, {:.2}", speed(1.95), speed(2.0));
    assert!(apart(at(7.5), who(&w.at(7.5), "dot").root) < 2.0, "it never arrives");
}

#[test]
fn a_hat_goes_with_it() {
    let w = world("shot a for 4s {\n  hat: lifts off, tumbles downwind\n  at 0.5s pip: chases hat\n  at 2s pip: leaps, catches hat\n}\nshot b for 7s { at 0.3s pip: glides to dot }\nshot c for 5s { pip: gives hat to dot }");
    for i in 0..110 {
        let s = w.at(4.0 + i as f64 * 0.1);
        if s.t > 11.2 { break; }
        let (h, a) = (&s.props[0], who(&s, "pip"));
        assert!(h.mode == PropMode::Held && apart(h.p, a.root) < 0.9, "{:.1}s: the hat is {:.2} m away", s.t, apart(h.p, a.root));
    }
    assert!(apart(who(&w.at(4.0), "pip").root, who(&w.at(10.9), "pip").root) > 1.5, "it stayed where it was");
    let end = w.at(15.9);
    assert!(end.props[0].owner == end.actors.iter().position(|a| a.name == "dot"));
}

#[test]
fn it_lands_and_stops_before_it_walks() {
    // The verbs come too quickly on purpose
    for shots in ["shot a for 9s {\n  hat: lifts off, tumbles downwind\n  at 0.5s pip: chases hat\n  at 2s pip: leaps, catches hat\n  at 2.3s pip: glides to dot\n}", "shot a for 9s {\n  hat: lifts off, tumbles downwind\n  at 0.5s pip: chases hat\n  at 2s pip: glides to tim\n}", "shot a for 9s {\n  pip: glides to dot\n  at 1.5s pip: glides to tim\n}", "shot a for 2.4s {\n  hat: lifts off\n  at 0.2s pip: chases hat\n  at 1.6s pip: leaps, catches hat\n  at 2s pip: glides to dot\n}\nshot b for 6s { }"] {
        let w = world(shots);
        let end = w.film().dur;
        let mut last = w.at(0.0);
        for i in 1..(end * 60.0) as usize {
            let s = w.at(i as f64 / 60.0);
            let (a, b) = (who(&last, "pip"), who(&s, "pip"));
            let (body, foot) = (len(sub(a.root, b.root)), feet(a).iter().zip(feet(b)).map(|(p, q)| len(sub(*p, q))).fold(0.0, f64::max));
            if s.shot == last.shot { assert!(body < 0.12 && foot < 0.4, "{:.2}s: the body moves {body:.2} m in one frame, a foot {foot:.2} m\n{shots}", s.t); }
            last = s;
        }
    }
}

#[test]
fn its_steps_are_heard() {
    let w = world("shot a for 8s { at 0.5s pip: glides to dot }");
    let steps = w.timeline().steps;
    let cue = w.timeline().cues.iter().find(|c| matches!(c.act, Act::Glide { .. })).unwrap().t;
    let gaps: Vec<f64> = steps.windows(2).map(|s| s[1].0 - s[0].0).collect();
    println!("{} steps from {:.2}s to {:.2}s", steps.len(), steps[0].0, steps[steps.len() - 1].0);
    assert!(steps.iter().all(|s| s.1 == "pip" && s.0 > cue) && steps.len() > 8);
    assert!(gaps.iter().all(|g| (0.05..0.7).contains(g)), "{gaps:?}");
}

#[test]
fn nobody_walks_in_their_sleep() {
    let w = world("shot a for 9s {\n  pip: dozes\n  at 1s pip: glides to dot\n  at 2s pip: dozes\n}");
    assert!(who(&w.at(0.8), "pip").lid > 0.9 && who(&w.at(3.0), "pip").lid < 0.5 && who(&w.at(8.8), "pip").lid > 0.9);
}
