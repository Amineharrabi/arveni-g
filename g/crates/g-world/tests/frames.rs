//! The frames that are more than a distance: a tiny figure, a lens in the grass, one straight against the light, one past a back, and one that holds still.
use arveni::model::Frame;
use g_core::*;
use g_world::{build, World};

const DUSK: &str = r#"
make snail {
  moves: glides
  size:  0.75
  body:  slug(long: 1.2, thick: 0.2, lift: 0.5, color: mint)
  shell: spiral(size: 0.5, turns: 2.5, color: rose) on top of body
  eyes:  stalks(long: 0.3, eye: 0.1) on front of body
  mouth: mouth(wide: 0.16) on front of body
}
make bird {
  moves: hops
  size:  0.8
  body:  blob(long: 0.5, tall: 0.42, wide: 0.4, color: mustard)
  head:  blob(long: 0.34, tall: 0.34, wide: 0.34, color: mustard) on top of body
  beak:  limb(long: 0.16, thick: 0.05, color: coral) on front of head
  eyes:  eyes(size: 0.09) on front of head
  legs:  limb(long: 0.24, thick: 0.035, count: 2, color: coral) under body
}
place here {
  sky:   dusk(clouds: few)
  far:   sea, headlands(2)
  land:  hill(grass: long, flowers: some)
  oak:   tree(kind: oak, age: 70) on crest
  pip:   octopus(skin: coral) under oak
  hat:   bowler(felt: wine) on pip
  dot:   snail far left of pip
  kiki:  bird left of dot
}"#;
/// From very small to very big, and one that lies flat
const NIGHT: &str = r#"
make giant {
  body:  blob(long: 1.2, tall: 2.2, wide: 1.3, color: moss)
  legs:  limb(long: 0.7, thick: 0.3, count: 4) under body
  eyes:  eyes(kind: heavy) on front of body
  mouth: mouth(wide: 0.5) on front of body
}
make speck {
  size:  0.2
  body:  blob(long: 0.9, tall: 0.9, wide: 0.9, color: mustard)
  legs:  limb(long: 0.2, thick: 0.1, count: 4, color: ink) under body
  eyes:  eyes(kind: bead) on front of body
}
make flatling {
  body:  slug(long: 1.8, thick: 0.18, lift: 0, color: teal)
  eyes:  eyes(kind: line) on front of body
}
make reed {
  size:  1.4
  body:  blob(long: 0.4, tall: 0.5, wide: 0.4, color: wine)
  neck:  limb(long: 0.9, thick: 0.12, curl: 0.2, color: wine) on top of body
  head:  blob(long: 0.34, tall: 0.26, wide: 0.26, color: wine) on top of neck
  eyes:  eyes(kind: almond) on front of head
  legs:  limb(long: 0.7, thick: 0.07, count: 2, color: ink) under body
}
place here {
  sky:   night(moon: full, stars: many)
  land:  hill(grass: short)
  birch: tree(kind: birch, age: 40) on crest
  max:   giant right of birch
  mote:  speck left of birch
  tide:  octopus(skin: teal, size: small) left of mote
  flat:  flatling far left of tide
  reed:  reed right of max
}"#;

/// The same bodies, the smallest right beside the biggest, in grass that is higher than it, and something that is hardly higher than the ground
fn uneven() -> String {
    let (makes, _) = NIGHT.split_once("place here").unwrap();
    format!("{makes}make plate {{\n  base: disc(size: 0.8, thick: 0.05, of: stone)\n}}\nplace here {{\n  sky: dusk\n  land: hill(grass: long)\n  max: giant on crest\n  mote: speck left of max\n  tide: octopus(skin: teal) right of max\n  flat: plate far right of tide\n}}")
}

/// A film of these shots, four seconds each
fn play(place: &str, tall: bool, shots: &[&str]) -> World {
    let shots: String = shots.iter().enumerate().map(|(i, s)| format!("shot s{i} for 4s {{\n  camera: {s}\n}}\n")).collect();
    let script = format!("film \"Frames\" {{ seed: 7{} }}\n{place}\n{shots}", if tall { "\n  size: 1080x1920\n" } else { "" });
    build(arveni::read(&script).unwrap_or_else(|e| panic!("{script}\n{e:?}")), Motion::default())
}
/// Moments of a shot, from its first to its last
fn moments(w: &World, shot: usize) -> Vec<State> {
    let s = &w.film().shots[shot];
    (0..9).map(|i| w.at(s.start + (s.dur - 1e-3) * i as f64 / 8.0)).collect()
}
fn who<'a>(s: &'a State, name: &str) -> &'a Actor { s.actors.iter().find(|a| a.name == name).unwrap() }
/// Where somebody and whatever they wear reaches in the picture: left, right, bottom, top. Arms only if asked for.
fn reach(s: &State, name: &str, arms: bool) -> [f64; 4] {
    let a = s.actors.iter().position(|a| a.name == name).unwrap();
    let body = s.actors[a].patches.iter().filter(|p| arms || !matches!(p.piece, Piece::Arm(_)));
    let worn = s.props.iter().filter(|h| h.owner == Some(a) && h.mode == PropMode::Worn).flat_map(|h| &h.patches);
    body.chain(worn).flat_map(|p| &p.p).map(|p| s.cam.project(*p)).fold([9.0, -9.0, 9.0, -9.0], |m, q| [m[0].min(q[0]), m[1].max(q[0]), m[2].min(q[1]), m[3].max(q[1])])
}
fn top_of(s: &State, name: &str) -> f64 { let a = who(s, name); a.top[1] - a.root[1] }
fn disc(w: &World) -> f64 { match w.film().place.sky.time { arveni::model::Time::Dusk => 0.068, arveni::model::Time::Night => 0.05, t => panic!("{t:?}") } }

#[test]
fn a_tiny_figure_stands_under_a_lot_of_sky() {
    for (place, names) in [(DUSK, &["pip", "dot", "kiki"][..]), (NIGHT, &["max", "mote", "tide", "reed"][..])] { for tall in [false, true] {
        let w = play(place, tall, &names.iter().map(|n| format!("tiny on {n}")).collect::<Vec<_>>().iter().map(|s| s.as_str()).collect::<Vec<_>>());
        for (i, name) in names.iter().enumerate() { for s in moments(&w, i) {
            let ([_, _, _, top], feet) = (reach(&s, name, false), s.cam.project(who(&s, name).root));
            let high = 0.5 * (top - feet[1]);
            // The land ends before the lens is far enough away for the biggest
            assert!((0.035..if top_of(&s, name) > 1.8 { 0.12 } else { 0.07 }).contains(&high), "{name} takes {high:.3} of the height");
            assert!((-0.52..-0.4).contains(&feet[1]) && (0.2..0.5).contains(&feet[0].abs()), "{name} stands at {feet:.2?}");
            let light = s.cam.project(mad(s.cam.eye, w.sky().light, 1000.0));
            assert!(light[2] < 0.0 || (light[0] - feet[0]).abs() > 0.2, "{name} drowns in the light");
        } }
    } }
}

#[test]
fn a_low_lens_looks_up_from_mown_grass() {
    for (place, names) in [(DUSK, &["pip", "dot", "kiki"][..]), (NIGHT, &["max", "mote", "tide", "flat", "reed"][..])] {
        let w = play(place, false, &names.iter().map(|n| format!("low on {n}")).collect::<Vec<_>>().iter().map(|s| s.as_str()).collect::<Vec<_>>());
        for (i, name) in names.iter().enumerate() {
            for s in moments(&w, i) {
                let (eye, [left, right, low, top]) = (s.cam.eye, reach(&s, name, true));
                assert!((0.2..1.35).contains(&(eye[1] - w.height(eye[0], eye[2]))), "the lens for {name} is {:.2} m up", eye[1] - w.height(eye[0], eye[2]));
                assert!(low > -1.02 && low < -0.7 && top < 0.95 && left > -0.95 && right < 0.95, "{name} reaches {left:.2} {right:.2} {low:.2} {top:.2}");
                assert!(eye[1] < mix(who(&s, name).root[1], who(&s, name).top[1], 0.6).max(w.height(eye[0], eye[2]) + 0.25), "the lens looks down on {name}");
            }
            let near = w.scatter(i, 20000, 5, 0.1, 6.0).iter().flat_map(|p| w.cams(i).iter().map(|c| (p[0] - c.eye[0]).hypot(p[1] - c.eye[2])).collect::<Vec<_>>()).fold(9.0, f64::min);
            assert!(near >= 1.2, "something grows {near:.2} m from the lens for {name}");
        }
    }
}

#[test]
fn against_the_light_there_is_light() {
    let shots = ["long on pip", "long on dot", "long on kiki", "long on pip\n  at 0.3s pip: watches dot\n  at 0.2s title: \"Hi\" in sky"];
    for (place, shots) in [(DUSK, &shots[..]), (NIGHT, &["long on max", "long on tide", "long on reed"][..])] {
        let w = play(place, false, shots);
        for i in 0..shots.len() {
            let shot = &w.film().shots[i];
            assert_eq!(shot.camera.frame, Frame::Long, "{:?}", w.notes());
            for s in moments(&w, i) {
                let (me, light) = (who(&s, &shot.camera.on[0]), w.sky().light);
                let lit = (0..10).filter(|k| dot(norm(sub(mix3(me.root, me.top, 0.45 + 0.05 * *k as f64), s.cam.eye)), light) > disc(&w).cos()).count();
                assert!(lit >= 5, "only {lit} tenths of the upper half of {} are in front of the disc", me.name);
                assert!(s.cam.fov < 21.0, "a lens of {:.0} degrees", s.cam.fov);
                let [left, right, _, top] = reach(&s, &me.name, false);
                assert!(left > -0.95 && right < 0.95 && top < 0.95, "{} reaches {left:.2} {right:.2} {top:.2}", me.name);
            }
        }
    }
}

#[test]
fn past_a_back_there_is_a_face() {
    for (place, tall, pairs) in [(DUSK, false, &[("pip", "dot"), ("dot", "pip"), ("kiki", "dot"), ("dot", "kiki")][..]), (DUSK, true, &[("pip", "dot"), ("dot", "pip")][..]), (NIGHT, false, &[("max", "tide"), ("tide", "max"), ("flat", "tide"), ("max", "reed")][..]), (&uneven(), false, &[("max", "mote"), ("mote", "max"), ("tide", "max")][..])] {
        let w = play(place, tall, &pairs.iter().map(|(a, b)| format!("over {a} on {b}")).collect::<Vec<_>>().iter().map(|s| s.as_str()).collect::<Vec<_>>());
        for (i, (back, face)) in pairs.iter().enumerate() {
            assert_eq!(w.film().shots[i].camera.frame, Frame::Over, "{back} {face} {:?}", w.notes());
            for s in moments(&w, i) {
                let (back, face, eye) = (who(&s, back), who(&s, face), s.cam.eye);
                let at = format!("over {} on {} at {:.1}", back.name, face.name, s.t);
                let [left, right, low, top] = reach(&s, &face.name, false);
                assert!(left > -0.96 && right < 0.96 && low > -1.0 && top < 0.96, "{at}: the face reaches {left:.2} {right:.2} {low:.2} {top:.2}");
                // Both of its eyes can be seen past the one in front
                let clear = face.eyes.iter().filter(|e| {
                    let (way, far) = (norm(sub(e.c, eye)), len(sub(e.c, eye)));
                    back.patches.iter().flat_map(|p| &p.p).all(|p| { let d = sub(*p, eye); let k = dot(d, way); k > far || k < 0.0 || len(sub(d, mul(way, k))) > 1.5 * e.r * k / far })
                }).count();
                assert_eq!(clear, face.eyes.len(), "{at}: the back is in front of the eyes");
                // The one in front is in the picture, nearer than the other, on the other side, and looks away from us
                let points: Vec<[f64; 3]> = back.patches.iter().filter(|p| !matches!(p.piece, Piece::Eye(_))).flat_map(|p| &p.p).map(|p| s.cam.project(*p)).collect();
                let inside = points.iter().filter(|q| q[0].abs() < 1.0 && q[1].abs() < 1.0).count();
                // Of somebody ten times as high as the other only a leg fits
                assert!(inside * 7 > points.len(), "{at}: only {inside} of {} points of the back are in the picture", points.len());
                assert!(len(sub(back.root, eye)) < len(sub(face.root, eye)), "{at}: the back is behind the face");
                let (a, b) = (s.cam.project(back.top)[0], s.cam.project(face.top)[0]);
                assert!((a - b).abs() > 0.2, "{at}: head {a:.2} is in front of head {b:.2}");
                for e in &back.eyes { assert!(dot(norm(e.out), norm(sub(eye, e.c))) < 0.6, "{at}: the back looks at us"); }
            }
        }
    }
}

#[test]
fn a_camera_that_holds_still_does() {
    let walks = "\n  at 0.3s dot: glides to pip";
    let shots = [format!("medium on dot, holds still{walks}"), format!("close on dot, holds still{walks}"), "side on pip, holds still\n  at 0.2s pip: leaps".into(), "wide on oak, holds still".into(), format!("low on dot, holds still{walks}"), format!("over pip on dot, holds still{walks}"), format!("tiny on dot{walks}"), format!("long on dot{walks}")];
    for one in &shots {
        let w = play(DUSK, false, &[one]);
        let all = moments(&w, 0);
        let bits = |s: &State| [s.cam.eye, s.cam.target, s.cam.f, [s.cam.fov, 0.0, 0.0]].map(|v| v.map(f64::to_bits));
        assert!(all.iter().all(|s| bits(s) == bits(&all[0])), "{one}: it moved");
        assert!(all.iter().all(|s| s.actors.iter().all(|a| { let d = sub(a.root, s.cam.eye); d[0].hypot(d[2]) > a.scale })), "{one}: somebody walks into it");
        // Whoever walks is seen for a good part of the way
        if one.contains("dot") { let seen = all.iter().filter(|s| { let r = reach(s, "dot", false); r[0] > -1.0 && r[1] < 1.0 && r[3] < 1.0 }).count(); assert!(seen >= 4, "{one}: whole in only {seen} of {} pictures", all.len()); }
    }
}

/// How fast the lens turns and moves at most, in degrees and meters a second
fn haste(w: &World, shot: usize) -> (f64, f64) {
    let (all, dur) = (w.cams(shot), w.film().shots[shot].dur);
    let rate = (all.len() - 1) as f64 / dur;
    all.windows(2).fold((0.0, 0.0), |m, c| (m.0.max(dot(c[0].f, c[1].f).clamp(-1.0, 1.0).acos().to_degrees() * rate), m.1.max(len(sub(c[0].eye, c[1].eye)) * rate)))
}

#[test]
fn no_camera_races_around_two_who_pass_each_other() {
    for (shot, frame) in [("over dot on kiki", Frame::Medium), ("over kiki on dot", Frame::Medium), ("over dot on kiki, holds still", Frame::Medium), ("low on kiki", Frame::Low)] {
        let w = play(DUSK, false, &[&format!("{shot}\n  at 0.2s kiki: glides to pip")]);
        assert_eq!(w.film().shots[0].camera.frame, frame, "{shot} {:?}", w.notes());
        assert!(frame == Frame::Low || w.notes()[0].contains("pass each other"), "{:?}", w.notes());
        let (turns, runs) = haste(&w, 0);
        assert!(turns < 40.0 && runs < 5.0, "{shot}: {turns:.0} degrees and {runs:.1} m a second");
    }
}

#[test]
fn a_drift_does_not_lose_whom_it_is_about() {
    let shots = ["low on kiki, drifts toward pip", "low on dot, drifts toward oak", "over dot on kiki, drifts toward pip"];
    let w = play(DUSK, false, &shots);
    for (i, name) in ["kiki", "dot", "kiki"].iter().enumerate() { for s in moments(&w, i) {
        let [left, right, _, top] = reach(&s, name, false);
        assert!(left > -0.98 && right < 0.98 && top < 0.98, "{}: {name} reaches {left:.2} {right:.2} {top:.2}", shots[i]);
    } }
}

#[test]
fn somebody_smaller_than_the_grass_is_seen_from_afar() {
    let w = play(&uneven(), false, &["tiny on mote", "tiny on tide"]);
    let s = w.at(1.0);
    let (me, eye) = (who(&s, "mote"), s.cam.eye);
    let high = |k: f64| { let p = mix3(me.root, eye, k); 0.36 * w.trample(&s, p[0], p[2]) + w.height(p[0], p[2]) - mix(me.root[1] + 0.6 * (me.top[1] - me.root[1]), eye[1], k) };
    assert!((1..10).all(|i| high(0.04 * i as f64) < 0.0), "grass stands in front of it: {:.2?}", (1..10).map(|i| high(0.04 * i as f64)).collect::<Vec<_>>());
}

#[test]
fn a_frame_that_makes_no_sense_gives_way() {
    let w = play(NIGHT, false, &["over reed on flat", "long on mote", "low on flat"]);
    let frames: Vec<Frame> = w.film().shots.iter().map(|s| s.camera.frame).collect();
    assert_eq!(frames, [Frame::Medium, Frame::Medium, Frame::Low]);
    assert_eq!(w.film().shots[0].camera.on, ["flat", "reed"]);
    assert!(w.notes().len() == 2 && w.notes()[1].contains("moon"), "{:?}", w.notes());
    let w = play(&uneven(), false, &["long on flat", "tiny on flat", "over flat on tide"]);
    let frames: Vec<Frame> = w.film().shots.iter().map(|s| s.camera.frame).collect();
    assert_eq!(frames, [Frame::Medium, Frame::Medium, Frame::Low], "{:?}", w.notes());
    assert!(w.notes()[0].contains("lower than the grass") && w.notes()[2].contains("too small"), "{:?}", w.notes());
    let w = play(DUSK, false, &["over hat on pip"]);
    assert!(w.film().shots[0].camera.frame == Frame::Close && w.notes()[0].contains("hat and pip are in one place"), "{:?}", w.notes());
}

#[test]
fn titles_stay_in_the_sky() {
    for (place, tall) in [(DUSK, false), (DUSK, true), (NIGHT, false)] {
        let names = if place == DUSK { ["pip", "dot", "kiki"] } else { ["max", "tide", "reed"] };
        let shots: Vec<String> = ["tiny on A", "low on A", "long on A", "over A on B", "over B on A"].iter().flat_map(|f| names.iter().enumerate().map(move |(i, n)| format!("{}\n  at 0.2s title: \"The Gift\" in sky", f.replace('A', n).replace('B', names[(i + 1) % 3])))).collect();
        let w = play(place, tall, &shots.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        for (i, shot) in w.film().shots.iter().enumerate() {
            let s = w.at(shot.start + 0.6 * shot.dur);
            let t = s.title.as_ref().unwrap();
            for x in [-0.45, -0.15, 0.15, 0.45] {
                let p = t.place(x * 6.0, -0.4);
                let q = s.cam.project(p);
                assert!(q[0].abs() < 1.0 && q[1].abs() < 0.98, "{}: letters at {q:.2?}", shots[i]);
                assert!((1..60).all(|k| { let g = mix3(s.cam.eye, p, k as f64 / 60.0); w.height(g[0], g[2]) < g[1] }), "{}: the land is in front of the title", shots[i]);
                let way = norm(sub(p, s.cam.eye));
                assert!(s.cam.fov > 21.0 || dot(way, w.sky().light) < disc(&w).cos(), "{}: letters at {q:.2?} are on the disc", shots[i]);
            }
        }
    }
}
