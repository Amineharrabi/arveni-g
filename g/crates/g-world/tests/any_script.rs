//! Whatever the language allows has to play: nobody missing, floating, buried or standing in somebody else.
use arveni::model::{Act, Cover, Film, Kind, LandForm, Shape};
use g_core::*;
use g_world::{build, World};
use rayon::prelude::*;

fn scripts() -> Vec<(String, Film)> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let mut all = Vec::new();
    for dir in ["films", "language/tests/good", "g/crates/g-world/tests/films"] {
        let mut files: Vec<std::path::PathBuf> = if dir == "films" { ["the-hat", "the-gift", "early-bird", "the-long-way"].map(|f| format!("{root}/{dir}/{f}.arv").into()).to_vec() } else { std::fs::read_dir(format!("{root}/{dir}")).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "arv")).collect() };
        files.sort();
        for f in files { all.push((f.display().to_string(), arveni::read(&std::fs::read_to_string(&f).unwrap()).unwrap())); }
    }
    // Films by people who had only read the language guide. FILMS=some/folder plays others instead.
    let others = std::env::var("FILMS").unwrap_or(format!("{root}/films/first-authors"));
    let mut files: Vec<_> = std::fs::read_dir(others).into_iter().flatten().filter_map(|f| Some(f.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "arv")).collect();
    files.sort();
    for f in files { match arveni::read(&std::fs::read_to_string(&f).unwrap()) { Ok(film) => all.push((f.display().to_string(), film)), Err(e) => println!("{}: {e:?}", f.display()) } }
    all
}

/// Everything about a moment that a renderer could see, as one number
fn print_of(s: &State) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    let mut eat = |v: V3| for x in v { h = (h ^ x.to_bits()).wrapping_mul(0x100000001b3); };
    eat(s.cam.eye); eat(s.cam.f); eat([s.cam.fov, s.gust, s.shot as f64]);
    for a in &s.actors { eat(a.root); eat([a.lid, a.smile, a.up[0]]); for p in &a.patches { p.p.iter().chain(&p.n).for_each(|v| eat(*v)); } for d in &a.discs { eat(d.p); } }
    for x in &s.props { eat(x.p); eat(x.up); }
    for t in &s.trees { t.nodes.iter().chain(&t.leaves).for_each(|v| eat(*v)); }
    for l in &s.loose { eat(l.p); }
    if let Some(t) = &s.title { for l in &t.letters { eat([l.dx, l.dy, l.rot]); } }
    h
}

/// Half the width of what an actor is made of around its root, without arms and legs
fn girth(a: &Actor) -> f64 {
    let body = a.patches.iter().filter(|p| matches!(p.piece, Piece::Head | Piece::Made(_))).max_by_key(|p| p.p.len());
    let Some(body) = body else { return 0.0 };
    let span = |k: usize| { let v = body.p.iter().map(|p| p[k]); v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min) };
    0.5 * span(0).min(span(2))
}

/// What is wrong with a film, in words
fn faults(film: Film) -> Vec<String> {
    let w = build(film, Motion::default());
    let film = w.film().clone();
    let mut bad = Vec::new();
    let mut last: Option<State> = None;
    for (i, shot) in film.shots.iter().enumerate() {
        let n = (shot.dur * 4.0).ceil().max(3.0) as usize;
        for j in 0..=n {
            let t = shot.start + (shot.dur - 0.001) * j as f64 / n as f64;
            let s = w.at(t);
            let at = format!("{} {:.2}s", shot.name, t);
            if s.shot != i { bad.push(format!("{at}: shot {} instead", s.shot)); }
            if print_of(&s) != print_of(&w.at(t)) { bad.push(format!("{at}: not the same twice")); }
            check(&w, &s, &at, &mut bad);
            // Nothing stands on the steep side of a dune when the film opens. Walking over it is fine.
            if t == 0.0 {
                let ground = g_place::Ground::of(&film);
                let low = |p: V3| p[1] < w.height(p[0], p[2]) + 0.05;
                let there = s.actors.iter().map(|a| (a.name.as_str(), a.root)).chain(s.props.iter().map(|p| (p.name.as_str(), p.p))).filter(|t| low(t.1)).chain(w.trees().iter().map(|t| ("a tree", t.base)));
                for (name, p) in there { if !ground.firm(p[0], p[2], 0.0) { bad.push(format!("{at}: {name} stands on the steep side of a dune")); } }
            }
            // No branch grows through anybody when the film opens
            if i == 0 && j == 0 { for a in &s.actors {
                let inside = |p: &V3| (p[0] - a.root[0]).hypot(p[2] - a.root[2]) < 0.8 * girth(a) && (a.root[1] + 0.1..a.top[1]).contains(&p[1]);
                let n = s.trees.iter().flat_map(|t| &t.leaves).filter(|p| inside(p)).count();
                if n > 6 { bad.push(format!("{at}: {n} leaves grow through {}", a.name)); }
            } }
            // Nobody stands in anybody, and nobody walks through anybody either
            for a in 0..s.actors.len() { for b in 0..a {
                let (p, q) = (&s.actors[a], &s.actors[b]);
                let gap = ((p.root[0] - q.root[0]).powi(2) + (p.root[2] - q.root[2]).powi(2)).sqrt();
                let room = girth(p) + girth(q);
                if j == 0 && gap < 0.8 * room { bad.push(format!("{at}: {} stands in {}, {gap:.2} m apart", p.name, q.name)); }
                else if gap < 0.55 * room && (p.root[1] - q.root[1]).abs() < 0.4 { bad.push(format!("{at}: {} walks through {}, {gap:.2} m apart", p.name, q.name)); }
            } }
            if j == 0 {
                // Every shot goes on where the one before ended
                if let Some(l) = &last {
                    // A cut into a chase is the one exception: runner and hat come from a few steps back, as in "The Hat"
                    let chase = shot.events.iter().filter(|e| e.t < 0.05).find_map(|e| if let Act::Chase { target } = &e.act { Some((e.who.clone(), target.clone())) } else { None });
                    for (p, q) in s.actors.iter().zip(&l.actors) { let d = len(sub(p.root, q.root)); if d > 0.12 && chase.as_ref().is_none_or(|c| c.0 != p.name) { bad.push(format!("{at}: {} jumped {d:.2} m at the cut", p.name)); } }
                    for (p, q) in s.props.iter().zip(&l.props) {
                        if p.owner != q.owner { bad.push(format!("{at}: {} changed hands at the cut", p.name)); }
                        let d = len(sub(p.p, q.p));
                        // A worn hat goes with its head, and heads are cheated toward each new camera
                        if d > 0.6 && p.mode != PropMode::Worn && chase.as_ref().is_none_or(|c| c.1 != p.name) { bad.push(format!("{at}: {} jumped {d:.2} m at the cut", p.name)); }
                    }
                }
            }
            last = Some(s);
        }
    }
    if w.timeline().shots.len() != film.shots.len() { bad.push("the timeline misses a shot".into()); }
    // The music lands when the hat does
    for (asked, lands) in w.timeline().gifts { if !(0.5..4.0).contains(&(lands - asked)) { bad.push(format!("a gift of {asked:.2}s lands at {lands:.2}s")); } }
    let steps = w.timeline().steps;
    if steps.windows(2).any(|s| s[1].0 < s[0].0) { bad.push("footsteps out of order".into()); }
    bad
}

fn check(w: &World, s: &State, at: &str, bad: &mut Vec<String>) {
    let film = w.film();
    // Snow gives way a little under everything that rests on it
    let soft = if film.place.land.of == Cover::Snow && film.place.land.form != LandForm::Nothing { 0.04 } else { 0.0 };
    let ok = |v: &V3| v.iter().all(|x| x.is_finite() && x.abs() < 1e4);
    if !ok(&s.cam.eye) || !ok(&s.cam.f) || !(8.0..=90.0).contains(&s.cam.fov) { bad.push(format!("{at}: broken camera")); }
    if s.cam.eye[1] < w.height(s.cam.eye[0], s.cam.eye[2]) + 0.2 { bad.push(format!("{at}: the camera is in the ground")); }
    let made: Vec<_> = film.place.things.iter().filter(|t| matches!(&t.kind, Kind::Made { make } if film.place.page.is_some() || !film.make(make).is_some_and(|m| m.loose()))).collect();
    if made.len() != s.actors.len() { bad.push(format!("{at}: {} actors of {}", s.actors.len(), made.len())); }
    for a in &s.actors {
        for p in &a.patches {
            if !p.p.iter().all(ok) { bad.push(format!("{at}: {} has a broken {:?}", a.name, p.piece)); }
            if p.p.iter().all(ok) && !p.n.iter().all(|n| (len(*n) - 1.0).abs() < 1e-3) { bad.push(format!("{at}: {} has bad normals on {:?}", a.name, p.piece)); }
        }
        // Feet on the ground, unless it is jumping
        let floor = a.root[1] - w.height(a.root[0], a.root[2]);
        if floor < -0.01 - soft { bad.push(format!("{at}: {} is {floor:.2} m under the ground", a.name)); }
        let low = a.patches.iter().flat_map(|p| &p.p).map(|p| p[1] - w.height(p[0], p[2])).fold(f64::MAX, f64::min);
        // Grass is 0.17 m high, so a few centimeters are not floating
        let size = (a.top[1] - a.root[1]).max(1.0);
        if floor < 0.01 && !(-0.3 * size..0.1 * size).contains(&low) { bad.push(format!("{at}: the lowest point of {} is {low:.2} m from the ground", a.name)); }
        let Some(Kind::Made { make }) = film.place.things.iter().find(|t| t.name == a.name).map(|t| &t.kind) else { continue };
        let Some(m) = film.makes.iter().find(|m| m.name == *make) else { continue };
        let (mut eyes, mut mouths) = (0, 0);
        // Parts of a thing can be makes with parts of their own, so its pieces have other numbers
        if s.page.is_some() && a.patches.is_empty() { continue; } // not on the page right now
        if m.built { if a.patches.len() < m.parts.len() { bad.push(format!("{at}: {} has only {} pieces", a.name, a.patches.len())); } continue; }
        // On arms, the body itself is the head
        let armed = m.parts.iter().any(|p| matches!(p.shape, Shape::Arms { .. }));
        for (i, p) in m.parts.iter().enumerate() { match p.shape {
            Shape::Arms { count, .. } => for k in 0..count { if !a.patches.iter().any(|q| q.piece == Piece::Arm(k as u8)) { bad.push(format!("{at}: {} lost arm {k}", a.name)); } },
            Shape::Spots { .. } => if !a.patches.iter().any(|q| q.piece == Piece::Spot) { bad.push(format!("{at}: {} has no spots", a.name)); },
            _ if i == 0 && armed => if !a.patches.iter().any(|q| q.piece == Piece::Head) { bad.push(format!("{at}: {} has no head", a.name)); },
            Shape::Eyes { count, .. } | Shape::Stalks { count, .. } => eyes += count as usize,
            Shape::Mouth { .. } => mouths += 1,
            _ => if !a.patches.iter().any(|q| q.piece == Piece::Made(i as u8)) { bad.push(format!("{at}: {} lost its {}", a.name, p.name)); }
        } }
        if a.eyes.len() != eyes { bad.push(format!("{at}: {} has {} eyes instead of {eyes}", a.name, a.eyes.len())); }
        if a.mouths.len() != mouths { bad.push(format!("{at}: {} has {} mouths instead of {mouths}", a.name, a.mouths.len())); }
        for e in &a.eyes {
            let mats: Vec<Mat> = a.patches[e.patches.clone()].iter().map(|p| p.mat).collect();
            if mats != eyes::mats(e.kind).map(|m| m.1) { bad.push(format!("{at}: an eye of {} is made of {mats:?}", a.name)); }
            if !eyes::marks(e).iter().all(|m| m.line.iter().all(ok) && ok(&m.color)) { bad.push(format!("{at}: an eye of {} has broken marks", a.name)); }
        }
    }
    for h in &s.props {
        if !ok(&h.p) || !ok(&h.up) || !h.patches.iter().all(|p| p.p.iter().all(ok)) { bad.push(format!("{at}: {} is broken", h.name)); continue; }
        if h.p[1] < w.height(h.p[0], h.p[2]) - 0.03 - soft { bad.push(format!("{at}: {} is in the ground", h.name)); }
        if let (PropMode::Worn, Some(a)) = (h.mode, h.owner) {
            let Some(a) = s.actors.get(a) else { bad.push(format!("{at}: {} is worn by nobody", h.name)); continue };
            let d = len(sub(h.p, a.top));
            if d > 0.32 * (a.top[1] - a.root[1]).max(0.9) { bad.push(format!("{at}: {} is worn {d:.2} m away from the head of {}", h.name, a.name)); }
        }
    }
    if let Some(t) = &s.title { if t.letters.len() != t.text.chars().count() { bad.push(format!("{at}: letters missing")); } }
}

#[test]
fn written_scripts_play() {
    let bad: Vec<String> = scripts().into_par_iter().flat_map(|(name, film)| faults(film).into_iter().map(move |b| format!("{}: {b}", name.rsplit(['/', '\\']).next().unwrap_or(""))).collect::<Vec<_>>()).collect();
    for b in bad.iter().take(60) { println!("{b}"); }
    assert!(bad.is_empty(), "{} faults", bad.len());
}

/// The largest turn of a body and the largest jolt of the camera from one frame to the next, inside shots
fn snaps(film: Film) -> [(f64, String); 2] {
    let w = build(film, Motion::default());
    let film = w.film().clone();
    let mut worst = [(0.0, String::new()), (0.0, String::new())];
    for shot in &film.shots {
        let n = (shot.dur * 24.0) as usize;
        let all: Vec<State> = (0..n).map(|i| w.at(shot.start + (i as f64 + 0.01) / 24.0)).collect();
        for (i, s) in all.iter().enumerate().skip(1) {
            for (a, b) in s.actors.iter().zip(&all[i - 1].actors) {
                let turn = clamp(dot(norm(a.fwd), norm(b.fwd)), -1.0, 1.0).acos();
                if turn > worst[0].0 { worst[0] = (turn, format!("{} {:.2}s: {} turns {turn:.2} in one frame", shot.name, s.t, a.name)); }
            }
            if i > 1 {
                let jolt = len(add(sub(s.cam.f, all[i - 1].cam.f), sub(all[i - 2].cam.f, all[i - 1].cam.f)));
                if jolt > worst[1].0 { worst[1] = (jolt, format!("{} {:.2}s: the camera jolts by {jolt:.3}", shot.name, s.t)); }
            }
        }
    }
    worst
}

#[test]
fn nobody_snaps() {
    let dice = (0..if std::env::var("MANY").is_ok() { 400 } else { 60 }).filter_map(|i| Some((format!("dice {i}"), arveni::read(&a_script(i)).ok()?)));
    let all: Vec<(String, Film)> = scripts().into_iter().chain(dice).collect();
    let mut found: Vec<(String, [(f64, String); 2])> = all.into_par_iter().map(|(n, f)| (n.rsplit(['/', '\\']).next().unwrap_or("").to_string(), snaps(f))).collect();
    for k in 0..2 {
        found.sort_by(|a, b| b.1[k].0.total_cmp(&a.1[k].0));
        for (n, w) in found.iter().take(8) { println!("{n}: {}", w[k].1); }
    }
    for (n, [turn, jolt]) in &found { assert!(turn.0 < 0.4 && jolt.0 < 0.02, "{n}: {}, {}", turn.1, jolt.1); }
}

#[test]
fn any_moment_in_any_order() {
    for (name, film) in scripts() {
        let w = build(film, Motion::default());
        let end = w.film().shots.last().map_or(0.0, |s| s.start + s.dur);
        let times: Vec<f64> = (0..40).map(|i| i as f64 / 39.0 * (end - 0.01)).collect();
        let forward: Vec<u64> = times.iter().map(|t| print_of(&w.at(*t))).collect();
        let mut back: Vec<u64> = times.iter().rev().map(|t| print_of(&w.at(*t))).collect();
        back.reverse();
        let at_once: Vec<u64> = times.par_iter().map(|t| print_of(&w.at(*t))).collect();
        assert_eq!(forward, back, "{name}");
        assert_eq!(forward, at_once, "{name}");
        // and a world built again is the same world
        let again = build(w.film().clone(), Motion::default());
        assert_eq!(forward[17], print_of(&again.at(times[17])), "{name}");
    }
}

/// Dice that always roll the same
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 33) as usize) % n.max(1) }
    fn of<'a>(&mut self, v: &[&'a str]) -> &'a str { v[self.roll(v.len())] }
    fn num(&mut self, lo: f64, hi: f64) -> f64 { ((lo + (hi - lo) * self.roll(1000) as f64 / 999.0) * 100.0).round() / 100.0 }
}

fn a_script(seed: u64) -> String {
    let mut d = Dice(seed.wrapping_mul(0x9E3779B97F4A7C15) ^ 77);
    for _ in 0..5 { d.roll(2); }
    let mut o = format!("film \"Dice\" {{\n  seed: {}\n{}}}\n", d.roll(999), if d.roll(4) == 0 { "  size: 1080x1920\n" } else { "" });
    let colors = ["coral", "plum", "teal", "mustard", "ink", "moss", "wine", "cream", "sand", "mint", "snow"];
    let sides = ["on", "on top of", "on front of", "on back of", "under"];
    let outline = |d: &mut Dice| { let (mut y, n) = (d.num(0.1, 1.2), 2 + d.roll(6)); let first = if d.roll(2) == 0 { 0.0 } else { d.num(0.02, 0.5) }; (0..n).map(|i| { let p = format!("{} {}", if i == 0 { first } else { d.num(0.05, 0.6) }, (y * 100.0f64).round() / 100.0); y -= d.num(0.02, 0.3); p }).collect::<Vec<_>>().join(", ") };
    let mut makes: Vec<(String, bool, bool, bool)> = Vec::new();
    for m in 0..d.roll(3) {
        let (mut eyes, mut mouth) = (false, false);
        o += &format!("make kind{m} {{\n  moves: {}\n  size: {}\n", d.of(&["glides", "hops"]), d.num(0.3, 1.8));
        let mut names: Vec<String> = Vec::new();
        let mut arms = false;
        for p in 0..1 + d.roll(5) {
            let kind = d.roll(5);
            if p == 0 { arms = matches!(kind, 1 | 4) && d.roll(2) == 0; }
            let shape = match kind {
                4 => format!("spun(outline: \"{}\"", outline(&mut d)),
                0 => format!("slug(long: {}, thick: {}, lift: {}", d.num(0.4, 2.5), d.num(0.08, 0.5), d.num(0.0, 1.0)),
                1 => format!("blob(long: {}, tall: {}, wide: {}", d.num(0.2, 1.5), d.num(0.2, 1.5), d.num(0.2, 1.5)),
                2 => format!("spiral(size: {}, turns: {}", d.num(0.2, 1.2), d.num(0.5, 5.0)),
                _ => format!("limb(long: {}, thick: {}, curl: {}, count: {}", d.num(0.2, 1.5), d.num(0.03, 0.3), d.num(-3.0, 3.0), if p == 0 { 1 } else { 1 + d.roll(8) }),
            };
            let on = if p == 0 { String::new() } else { format!(" {} {}", d.of(&sides), names[d.roll(names.len())]) };
            o += &format!("  p{p}: {shape}, color: {}){on}\n", d.of(&colors));
            names.push(format!("p{p}"));
        }
        if arms { o += &format!("  all: arms(count: {}, long: {}, thick: {}, suckers: {}) under p0\n", 3 + d.roll(14), d.num(0.2, 3.0), d.num(0.03, 0.5), d.of(&["none", "some", "many"])); }
        if d.roll(3) == 0 { o += &format!("  dots: spots(count: {}, size: {}) on p0\n", 1 + d.roll(20), d.num(0.02, 0.1)); }
        let face = names[d.roll(2).min(names.len() - 1)].clone();
        if d.roll(4) > 0 {
            eyes = true;
            let (kind, count, side) = (d.of(&["bead", "tall", "wedge", "slit", "level", "heavy", "line", "almond", "hollow"]), 1 + d.roll(6), d.of(&["on front of", "on top of"]));
            o += &if d.roll(2) == 0 { format!("  look: eyes(kind: {kind}, count: {count}, size: {}, apart: {}, tilt: {}) {side} {face}\n", d.num(0.05, 0.3), d.num(0.2, 1.5), d.num(-20.0, 20.0)) } else { format!("  look: stalks(kind: {kind}, count: {count}, long: {}, eye: {}) on front of {face}\n", d.num(0.05, 0.8), d.num(0.04, 0.2)) };
        }
        if d.roll(3) > 0 { mouth = true; o += &format!("  lips: mouth(kind: {}, wide: {}) on front of {face}\n", d.of(&["line", "small", "long", "grin"]), d.num(0.05, 0.5)); }
        o += "}\n";
        makes.push((format!("kind{m}"), eyes, mouth, arms));
    }
    // Something light: with an opening for a head, or without
    o += &format!("make light {{\n  moves: tumbles\n  size: {}\n", d.num(0.4, 1.8));
    if d.roll(2) == 0 { let (r, h) = (d.num(0.1, 0.5), d.num(0.1, 0.6)); o += &format!("  cap: spun(outline: \"0 {h}, {} {}, {r} 0\", of: {})\n  rim: disc(size: {}, thick: 0.02) in bottom of cap\n", (r * 70.0).round() / 100.0, (h * 70.0).round() / 100.0, d.of(&["felt", "plain", "metal"]), (r * 300.0).round() / 100.0); }
    else { o += &format!("  a: box(long: {}, tall: {}, wide: {})\n  b: bar(long: {}, thick: 0.03) on top of a\n", d.num(0.05, 0.6), d.num(0.02, 0.6), d.num(0.05, 0.6), d.num(0.1, 1.0)); }
    o += "}\n";
    let relations = ["under", "beside", "left of", "right of", "behind", "in front of", "far left of", "far right of", "on"];
    let sky = d.of(&["dawn", "day", "dusk", "night"]);
    o += &format!("place spot {{\n  sky: {sky}\n  wind: breeze({})\n", d.num(0.0, 1.0));
    let mut named: Vec<String> = Vec::new();
    let place = |d: &mut Dice, named: &Vec<String>, how: &[&str]| if named.is_empty() || d.roll(4) == 0 { String::new() } else { format!(" {} {}", d.of(how), named[d.roll(named.len())]) };
    for k in 0..d.roll(4) { let at = if d.roll(3) == 0 { " on crest".into() } else { place(&mut d, &named, &relations[1..8]) }; o += &format!("  tree{k}: tree(kind: {}, age: {}){at}\n", d.of(&["oak", "pine", "birch"]), d.num(12.0, 120.0)); named.push(format!("tree{k}")); }
    let mut who: Vec<(String, bool, bool, bool)> = Vec::new(); // arms, eyes, mouth
    for k in 0..1 + d.roll(5) {
        let at = place(&mut d, &named, &relations);
        let m = d.roll(makes.len() + 1);
        if m == makes.len() { o += &format!("  a{k}: octopus(size: {}, skin: {}){at}\n", d.of(&["small", "big"]), d.of(&colors)); who.push((format!("a{k}"), true, true, true)); }
        else { o += &format!("  a{k}: {}{at}\n", makes[m].0); who.push((format!("a{k}"), makes[m].3, makes[m].1, makes[m].2)); }
        named.push(format!("a{k}"));
    }
    let hats = d.roll(4);
    for k in 0..hats { let at = place(&mut d, &named, &relations); if d.roll(2) == 0 { o += &format!("  h{k}: bowler(felt: {}){at}\n", d.of(&colors)); } else { o += &format!("  h{k}: light{at}\n"); } named.push(format!("h{k}")); }
    o += "}\n";
    // Frames have dice of their own, so that everything else stays as it was before there were more than four
    let mut lens = Dice(seed.wrapping_mul(0xD1B54A32D192ED03) ^ 5);
    for _ in 0..5 { lens.roll(2); }
    for s in 0..1 + d.roll(4) {
        let dur = d.num(1.0, 7.0);
        let (mut frame, on) = (d.of(&["wide", "medium", "close", "side"]).to_string(), named[d.roll(named.len())].clone());
        let and = (d.roll(3) == 0).then(|| named[d.roll(named.len())].clone());
        let to = (d.roll(3) == 0).then(|| named[d.roll(named.len())].clone());
        let still = lens.roll(4) == 0;
        if lens.roll(2) == 0 {
            frame = lens.of(&["tiny", "low", "long", "over"]).into();
            let back = &who[lens.roll(who.len())].0;
            if frame == "over" && *back != on { frame += &format!(" {back}"); } else if frame == "over" || frame == "long" && sky == "day" { frame = "low".into(); }
        }
        o += &format!("shot s{s} for {dur}s {{\n  camera: {frame} on {on}");
        if let Some(and) = and.filter(|_| !frame.starts_with("over")) { o += &format!(" and {and}"); }
        if still { o += ", holds still"; } else if let Some(to) = to.filter(|_| frame != "tiny" && frame != "long") { o += &format!(", drifts toward {to}"); }
        o += "\n";
        let mut times: Vec<f64> = (0..d.roll(6)).map(|_| d.num(0.0, dur - 0.1)).collect();
        times.sort_by(f64::total_cmp);
        for t in times {
            let (a, arms, eyes, mouth) = who[d.roll(who.len())].clone();
            let (b, other) = (who[d.roll(who.len())].0.clone(), named[d.roll(named.len())].clone());
            let hat = format!("h{}", d.roll(hats.max(1)));
            let act = match d.roll(15) {
                0 if hats > 0 => format!("{hat}: lifts off"),
                1 if hats > 0 => format!("{hat}: tumbles downwind"),
                2 => format!("wind: gust({}) for {}s", d.num(0.1, 1.0), d.num(0.3, 3.0)),
                3 => "title: \"Hello there\" in sky, arrives letter by letter".into(),
                4 if eyes => format!("{a}: dozes"), 5 if eyes => format!("{a}: wakes"),
                6 if mouth => format!("{a}: smiles"),
                7 if eyes => format!("{a}: watches {}", if d.roll(3) == 0 { "viewer".into() } else if d.roll(3) == 0 { "sky".into() } else { other }),
                8 if arms => format!("{a}: waves at {b}"), 9 if arms && eyes => format!("{a}: startled"), 10 if arms => format!("{a}: leaps"),
                11 if arms && hats > 0 => format!("{a}: chases {hat}\n  at {}s {a}: leaps, catches {hat}", ((t + 0.7) * 100.0).round() / 100.0),
                12 if hats > 0 => format!("{a}: wears {hat}"), 13 if arms && hats > 0 => format!("{a}: gives {hat} to {b}"),
                _ => format!("{a}: glides to {other}"),
            };
            o += &format!("  at {t}s {act}\n");
        }
        o += "}\n";
    }
    o
}

/// The same script somewhere else, in other light and other air
fn elsewhere(script: &str, seed: u64) -> String {
    let mut d = Dice(seed.wrapping_mul(0x2545F4914F6CDD1D) ^ 5);
    for _ in 0..5 { d.roll(2); }
    let land = ["flat", "flat(of: sand)", "flat(of: snow)", "dunes", "dunes(of: snow)", "dunes", "hill(of: sand)", "hill(of: snow)", "nothing", "nothing(color: moss)"][seed as usize % 10];
    let at = script.find("  sky: ").unwrap();
    let end = at + script[at..].find('\n').unwrap() + 1;
    let hour = d.of(&["dawn", "day", "dusk", "night"]);
    let hour = if d.roll(2) == 0 { hour.to_string() } else { format!("{hour}({}: behind)", if hour == "night" { "moon" } else { "sun" }) };
    let sky = if land.starts_with("nothing") { String::new() } else { format!("  sky: {hour}\n  air: fog({})\n", d.num(0.0, 1.0)) };
    format!("{}{sky}  land: {land}\n{}", &script[..at], &script[end..])
}

#[test]
fn any_script_plays() { play(500, a_script); }

#[test]
fn any_script_plays_on_every_ground() { play(500, |seed| elsewhere(&a_script(seed), seed)); }

fn play(usual: u64, script: impl Fn(u64) -> String + Sync) {
    let from: u64 = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let many: u64 = std::env::var("MANY").ok().and_then(|s| s.parse().ok()).unwrap_or(usual);
    let tried: Vec<(u64, Option<Vec<String>>)> = (from..from + many).into_par_iter().map(|seed| {
        let film = arveni::read(&script(seed)).ok();
        (seed, film.map(|f| std::panic::catch_unwind(|| faults(f)).unwrap_or_else(|_| vec!["it crashed".into()])))
    }).collect();
    let played = tried.iter().filter(|t| t.1.is_some()).count();
    if let Ok(seed) = std::env::var("PRINT") { println!("{}", script(seed.parse().unwrap())); }
    let bad: Vec<_> = tried.iter().filter_map(|(s, b)| b.as_ref().filter(|b| !b.is_empty()).map(|b| (s, b))).collect();
    println!("{played} of {many} scripts were valid, {} of them have faults", bad.len());
    for (seed, b) in bad.iter().take(12) { println!("  {seed}: {} faults, first: {}", b.len(), b[0]); }
    if std::env::var("ALL").is_ok() { for (seed, b) in &bad { for f in b.iter() { println!("ALL {seed} {f}"); } } }
    assert!(played as u64 > many / 8, "too few valid scripts to learn from");
    // Dice build creatures nobody would write. A few of them touch the ground badly, and once in
    // several hundred films two paths cross at the wrong moment, or a crowd leaves no room beside a pine. Nothing else may ever go wrong.
    let worse: Vec<_> = bad.iter().filter_map(|(s, b)| b.iter().find(|f| !f.contains("lowest point")).map(|f| format!("{s}: {f}"))).collect();
    for f in worse.iter().take(25) { println!("  WRONG {f}"); }
    let (crossed, wrong): (Vec<&String>, Vec<&String>) = worse.iter().partition(|f| f.contains("walks through") || f.contains("stands in") || f.contains("leaves grow through"));
    assert!(wrong.is_empty());
    assert!(crossed.len() * 150 <= played, "people walk into each other");
    assert!(bad.len() * 20 <= played, "too many badly placed creatures");
}

#[test]
fn verbs_and_forms_are_all_tried() {
    // The three films above are only worth something if nothing in the language is missing from them
    let (mut acts, mut shapes) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for (_, f) in scripts() {
        for s in &f.shots { for e in &s.events { acts.insert(format!("{:?}", e.act).split([' ', '{', '(']).next().unwrap_or("").to_string()); } }
        for m in &f.makes { for p in &m.parts { shapes.insert(format!("{:?}", p.shape).split([' ', '{', '(']).next().unwrap_or("").to_string()); } }
    }
    println!("{acts:?}\n{shapes:?}");
    for a in ["Doze", "Wake", "Startle", "Smile", "Watch", "Wave", "Chase", "Leap", "Catch", "Wear", "Give", "Lift", "Tumble", "Glide", "Gust", "Title"] { assert!(acts.contains(a), "no script uses {a}"); }
    for s in ["Slug", "Blob", "Spiral", "Limb", "Stalks", "Eyes", "Mouth", "Bar", "Ring", "Disc", "Ball", "Box", "Sheet", "Band", "Made"] { assert!(shapes.contains(s), "no script builds with {s}"); }
}
