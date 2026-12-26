//! Faces in whole films: they stay made of the same things, they blink, and nobody smiles without a reason.
use g_world::{build, World};
use g_core::{eyes::*, *};

const KINDS: [&str; 9] = ["bead", "tall", "wedge", "slit", "level", "heavy", "line", "almond", "hollow"];

/// Everybody has another kind of eyes. One half has them on stalks.
fn everybody() -> World {
    let mut s = String::from("film \"Faces\" { seed: 5 }\n");
    for (i, k) in KINDS.iter().enumerate() {
        let eyes = if i % 2 == 0 { format!("eyes(kind: {k}, count: {})", 1 + i % 6) } else { format!("stalks(kind: {k})") };
        s += &format!("make m{i} {{\n  body: blob(long: 1, tall: 1)\n  eyes: {eyes} on front of body\n  mouth: mouth(kind: {}) on front of body\n}}\n", ["line", "small", "long", "grin"][i % 4]);
    }
    s += "make crate {\n  body: box(long: 0.6, tall: 0.6, wide: 0.6, of: wood)\n  eyes: eyes on front of body\n}\nplace here {\n  a0: m0 on crest\n";
    for i in 1..KINDS.len() { s += &format!("  a{i}: m{i} beside a{}\n", i - 1); }
    s += "  thing: crate far left of a0\n}\nshot all for 12s {\n";
    for (at, act) in [(3.0, "startled"), (5.0, "smiles"), (8.0, "dozes"), (11.0, "wakes")] { for i in 0..KINDS.len() { s += &format!("  at {at}s a{i}: {act}\n"); } }
    s += "}\n";
    build(arveni::read(&s).unwrap_or_else(|e| panic!("{e:?}\n{s}")), Motion::default())
}

#[test]
fn a_face_is_made_of_the_same_pieces_from_the_first_frame_to_the_last() {
    let w = everybody();
    let made = |s: &State| -> Vec<Vec<_>> { s.actors.iter().map(|a| a.patches.iter().map(|p| (p.piece, p.mat, p.tint, p.nu, p.nv)).collect()).collect() };
    let first = made(&w.at(0.0));
    for i in 0..120 {
        let s = w.at(i as f64 * 0.1);
        assert!(made(&s) == first, "at {:.1}", i as f64 * 0.1);
        for a in &s.actors {
            // Lids are made of what the head is made of
            for e in &a.eyes { assert!(e.patches.len() == EYE && a.patches[e.patches.clone()].iter().zip(mats(e.kind)).all(|(p, m)| p.mat == m.1 || m.0 == Role::Lid), "{}", a.name); }
            for m in &a.mouths { assert_eq!(m.patches.len(), MOUTH); }
        }
    }
}

#[test]
fn everybody_blinks_but_not_together() {
    let w = everybody();
    let frames: Vec<State> = (0..70).map(|i| w.at(i as f64 / 24.0)).collect();
    let shut = |a: usize| -> Vec<usize> { (0..frames.len()).filter(|i| frames[*i].actors[a].eyes[0].lid > 0.9).collect() };
    let all: Vec<Vec<usize>> = (0..frames[0].actors.len()).map(shut).collect();
    assert!(all.iter().filter(|f| !f.is_empty()).count() >= 6, "{all:?}");
    for f in &all { assert!(f.len() < 24, "somebody has their eyes shut for {} of 70 frames", f.len()); }
    assert!((0..frames.len()).all(|i| all.iter().filter(|f| f.contains(&i)).count() <= 4), "{all:?}");
}

#[test]
fn a_resting_mouth_does_not_smile() {
    let w = everybody();
    for a in w.at(1.0).actors { for m in &a.mouths { assert_eq!(m.smile, 0.0, "{}", a.name); } }
    for a in w.at(6.2).actors { for m in &a.mouths { assert!(m.smile > 0.8, "{} smiles {:.2}", a.name, m.smile); } }
    for a in w.at(10.5).actors { for m in &a.mouths { assert!(m.smile == 0.0 && m.sleep > 0.9, "{} smiles in its sleep", a.name); } }
}

#[test]
fn built_things_have_eyes_that_look_and_blink() {
    let w = everybody();
    let thing = |t: f64| w.at(t).actors.into_iter().find(|a| a.name == "thing").unwrap();
    assert_eq!(thing(0.0).eyes.len(), 2);
    assert!((0..200).any(|i| thing(i as f64 / 24.0).eyes[0].lid > 0.9));
}
