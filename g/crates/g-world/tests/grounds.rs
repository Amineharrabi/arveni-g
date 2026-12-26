//! One story on every kind of ground: relations, walks, jumps, hats in the wind and cameras have to work on all of them.
use g_core::*;
use g_world::{build, World};
use rayon::prelude::*;

const LANDS: [&str; 10] = ["hill", "hill(of: sand)", "hill(of: snow)", "flat", "flat(of: sand)", "flat(of: snow)", "dunes", "dunes(of: snow)", "nothing", "nothing(color: moss)"];
/// Somebody far left walks past everybody to the far right, over the edge of a dune. A hat flies and is caught in a leap.
fn story(land: &str, seed: u32) -> World {
    let bare = land.starts_with("nothing");
    let last = if bare { "close" } else { "long" }; // there is no sun to stand in front of
    let air = if bare { "  wind: breeze(0.3)" } else { "  sky: dusk(sun: behind)\n  air: fog(0.4)\n  wind: breeze(0.3)" };
    let script = format!(r#"film "Story" {{ seed: {seed} }}
place p {{
{air}
  land: {land}
  oak:  tree(kind: birch, age: 30) on crest
  pip:  octopus left of oak
  dot:  octopus(size: small, skin: teal) far left of pip
  bo:   octopus(skin: plum) far right of oak
  hat:  bowler on pip
}}
shot a for 7s {{
  camera: wide on pip
  at 0.5s dot: glides to bo
  at 4s   bo:  leaps
}}
shot b for 2s {{ camera: medium on pip and dot }}
shot c for 5s {{
  camera: wide on oak
  at 0.3s wind: gust(0.9) for 1.8s
  at 0.8s hat:  lifts off, tumbles downwind
}}
shot d for 7s {{
  camera: side on pip
  wind:   gust(0.6) for 4s
  pip:    chases hat
  at 3s   pip: leaps, catches hat
}}
shot e for 2s {{ camera: close on bo }}
shot f for 2s {{ camera: tiny on pip }}
shot g for 2s {{ camera: over bo on dot }}
shot h for 2s {{ camera: low on pip }}
shot i for 2s {{ camera: {last} on dot }}
"#);
    build(arveni::read(&script).unwrap_or_else(|e| panic!("{land}\n{e:?}")), Motion::default())
}
/// What is wrong in any of the stories, moment by moment
fn check(step: f64, what: &(dyn Fn(&World, &State) -> Vec<String> + Sync)) {
    let all: Vec<(&str, u32)> = LANDS.iter().flat_map(|l| [5, 23].map(|s| (*l, s))).collect();
    let bad: Vec<String> = all.into_par_iter().flat_map(|(land, seed)| {
        let w = story(land, seed);
        (0..(w.film().dur / step) as usize).flat_map(|i| { let s = w.at(i as f64 * step); let name = &w.film().shots[s.shot].name; what(&w, &s).into_iter().map(|b| format!("{land} {seed}, {name} {:.2}s: {b}", s.t)).collect::<Vec<_>>() }).collect::<Vec<_>>()
    }).collect();
    for b in bad.iter().take(50) { println!("{b}"); }
    assert!(bad.is_empty(), "{} faults", bad.len());
}
fn soft(w: &World) -> f64 { use arveni::model::*; let l = &w.film().place.land; if l.of == Cover::Snow && l.form != LandForm::Nothing { 0.04 } else { 0.0 } }

#[test]
fn relations_hold_on_every_ground() {
    LANDS.iter().flat_map(|l| (0..5).map(move |seed| (*l, seed))).collect::<Vec<_>>().into_par_iter().for_each(|(land, seed)| {
        let w = story(land, seed);
        let (s, oak) = (w.at(0.0), w.trees()[0].base);
        let x = |n: &str| s.actors.iter().find(|a| a.name == n).unwrap().root[0];
        assert!(x("dot") < x("pip") - 1.5 && x("pip") < oak[0] && oak[0] < x("bo") - 1.0, "{land} {seed}: {:.1} {:.1} oak {:.1} {:.1}", x("dot"), x("pip"), oak[0], x("bo"));
        // "on crest" is the middle of the stage
        assert!(oak[0].abs() < 7.0 && oak[2].abs() < 4.0, "{land} {seed}: {oak:.1?}");
        assert!(s.props[0].mode == PropMode::Worn && len(sub(s.props[0].p, s.actors[0].top)) < 0.4, "{land} {seed}: the hat is somewhere else");
    });
}

#[test]
fn feet_and_hats_rest_on_every_ground() {
    check(0.125, &|w, s| {
        let mut bad = vec![];
        for a in &s.actors {
            let off = a.root[1] - w.height(a.root[0], a.root[2]) + soft(w);
            if off < -1e-6 { bad.push(format!("{} is {off:.3} m too low", a.name)); }
            // The ends of arms touch the ground they are above, on a slope too, unless all of it is in the air
            if off < 1e-6 {
                let low = a.patches.iter().filter(|p| matches!(p.piece, Piece::Arm(_))).flat_map(|p| &p.p).map(|p| p[1] - w.height(p[0], p[2])).fold(f64::MAX, f64::min);
                if !(-0.12 - soft(w)..0.06).contains(&low) { bad.push(format!("the lowest arm of {} is {low:.3} m from the ground", a.name)); }
            }
        }
        for h in &s.props { let off = h.p[1] - w.height(h.p[0], h.p[2]); if off < -0.03 - soft(w) { bad.push(format!("{} is {off:.3} m under the ground", h.name)); } }
        bad
    });
}

#[test]
fn nothing_opens_a_film_on_the_steep_side_of_a_dune() {
    check(1e3, &|w, s| {
        let g = g_place::Ground::of(w.film());
        let all = s.actors.iter().map(|a| (a.name.clone(), a.root, 0.4)).chain(w.trees().iter().map(|t| ("the tree".into(), t.base, t.trunk_r)));
        all.filter(|(_, p, r)| !g.firm(p[0], p[2], *r)).map(|(n, p, _)| format!("{n} stands at {p:.1?}")).collect()
    });
}

#[test]
fn every_camera_is_above_the_ground_and_sees_whom_it_is_for() {
    check(0.25, &|w, s| {
        let mut bad = vec![];
        let eye = s.cam.eye;
        let up = eye[1] - w.height(eye[0], eye[2]);
        if up < 0.2 { bad.push(format!("the camera is {up:.2} m above the ground")); }
        for a in s.actors.iter().filter(|a| w.film().shots[s.shot].camera.on.contains(&a.name)) {
            let face = mix3(a.middle, a.top, 0.3);
            let deep = (1..40).map(|i| mix3(eye, face, i as f64 / 40.0)).map(|p| p[1] - w.height(p[0], p[2])).fold(f64::MAX, f64::min);
            if deep < 0.0 { bad.push(format!("the ground is {:.2} m in front of the face of {}", -deep, a.name)); }
        }
        bad
    });
}

#[test]
fn the_air_is_clear_up_to_whom_a_shot_is_for() {
    check(0.5, &|w, s| {
        let on = &w.film().shots[s.shot].camera.on;
        let far = s.actors.iter().filter(|a| on.contains(&a.name)).map(|a| len(sub(a.middle, s.cam.eye))).fold(0.0, f64::max);
        if far > 0.0 && (s.clear - 0.8 * far).abs() > 1e-6 { return vec![format!("clear up to {:.2} m, but {far:.2} m away", s.clear)]; }
        vec![]
    });
}
