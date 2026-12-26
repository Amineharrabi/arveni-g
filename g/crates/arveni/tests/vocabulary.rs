//! Every word in vocabulary.json must do something. A word added there without support in the model fails here.
use arveni::words::words;

fn film(place: &str, make: &str, shot: &str) -> arveni::model::Film {
    let src = format!("film \"X\"\n{make}\nplace p {{\n{place}\n}}\nshot a for 3s {{\n{shot}\n}}");
    arveni::read(&src).unwrap_or_else(|p| panic!("{src}\n{}", p.iter().map(|p| format!("{p}\n")).collect::<String>()))
}
/// `kind: oak, age: 10`, taking the last option and the lowest number so that defaults can't hide a mistake
fn settings(w: &arveni::words::Word) -> String {
    let all: Vec<String> = w.args.0.iter().map(|(n, s)| format!("{n}: {}", if s.kind == "color" { "mint".into() } else if s.kind == "outline" { "\"0 1, 0.5 0\"".into() } else { s.options.last().cloned().unwrap_or_else(|| s.min.unwrap_or(0.0).to_string()) })).collect();
    if all.is_empty() { String::new() } else { format!("({})", all.join(", ")) }
}

#[test]
fn every_word_builds() {
    let w = words();
    for (n, k) in &w.sky.0 { film(&format!("sky: {n}{}\noak: tree", settings(k)), "", ""); }
    for (n, _) in &w.far.0 { film(&format!("far: {n}\noak: tree"), "", ""); }
    for (n, k) in &w.land.0 { film(&format!("land: {n}{}\noak: tree", settings(k)), "", ""); }
    for (n, k) in &w.land.0 { for of in k.args.get("of").map(|s| s.options.as_slice()).unwrap_or_default() { film(&format!("land: {n}(of: {of})\noak: tree"), "", ""); } }
    for (n, k) in &w.air.0 { film(&format!("air: {n}{}\noak: tree", if k.count.is_some() { "(0.4)" } else { "" }), "", ""); }
    for (n, k) in &w.wind.0 { if k.only.is_empty() { film(&format!("wind: {n}\noak: tree"), "", ""); } film("oak: tree", "", &format!("wind: {n}")); }
    for (n, k) in w.kinds.0.iter().chain(&w.library.0) { film(&format!("x: {n}{}", settings(k)), "", ""); }
    for (n, k) in &w.parts.0 {
        let args = settings(k).replace(')', ", color: teal)");
        let made = film("x: m", &format!("make m {{\n  body: blob\n  x: {n}{args} on body\n}}"), "");
        assert_eq!(made.makes[0].parts[1].color.as_ref().map(|c| c.name.as_str()), Some("teal"));
    }
    for (s, _) in &w.make.sides.0 { film("x: m", &format!("make m {{\n  body: blob\n  x: blob {s} body\n}}"), ""); }
    for m in &w.make.moves.options { film("x: m", &format!("make m {{\n  moves: {m}\n  body: blob\n}}"), ""); }
    for r in w.relations.names() { film(&format!("oak: tree\npip: octopus {r} oak"), "", ""); }
    for s in w.spots.names() { film(&format!("oak: tree on {s}"), "", ""); }
    for c in w.camera.names() {
        let line = match c { "over" => "over oak on pip, drifts toward oak".into(), "tiny" | "long" => format!("{c} on oak and pip, holds still"), _ => format!("{c} on oak and pip, drifts toward pip") };
        let made = film("sky: dusk\noak: tree\npip: octopus", "", &format!("camera: {line}")).shots.remove(0).camera;
        assert_eq!((made.still, made.past.is_some()), (matches!(c, "tiny" | "long"), c == "over"));
    }
    for (part, word) in &w.parts.0 {
        let Some(kind) = word.args.get("kind") else { continue };
        for k in &kind.options { let m = film("x: m", &format!("make m {{\n  body: blob\n  x: {part}(kind: {k}) on front of body\n}}"), "").makes.remove(0); assert!(serde_json::to_string(&m).unwrap().contains(&format!("\"kind\":\"{k}\"")) && !m.parts[1].chosen, "{part} {k}"); }
        if !kind.docs.0.is_empty() { assert_eq!(kind.docs.names(), kind.options, "{part}: every kind says what it means"); }
    }
    for c in w.colors.names() { let f = film(&format!("pip: octopus(skin: {c})"), "", ""); assert!(serde_json::to_string(&f).unwrap().contains(&format!("\"name\":\"{c}\""))); }
}

#[test]
fn everyone_can_do_what_the_vocabulary_says() {
    let w = words();
    let line = |verb: &str| {
        let v = w.verbs.get(verb).unwrap_or_else(|| panic!("{verb} is missing from \"verbs\""));
        let target = match v.target.as_deref() { None => "", Some("loose") => " hat", _ => " other" };
        format!("{verb}{}{target}{}", v.word.as_ref().map(|w| format!(" {w}")).unwrap_or_default(), if v.to.is_some() { " to other" } else { "" })
    };
    // Whatever the verb needs, the hat is in the right hands first
    let before = |verb: &str| match verb { "chases" | "catches" | "tumbles" => "hat: lifts off", "wears" => "hat: lifts off\nat 0.5s x: catches hat", _ => "" };
    let place = |x: &str| format!("x: {x}\nother: octopus\nhat: bowler on {}", if x == "octopus" { "x" } else { "other" });
    for v in &w.loose.verbs { film(&place("octopus"), "", &format!("{}\nat 1s hat: {}", before(v), line(v))); }
    for v in &w.made.verbs {
        film(&place("octopus"), "", &format!("{}\nat 1s x: {}", before(v), line(v)));
        film(&place("m").replace("on other", if *v == "gives" { "on x" } else { "on other" }), "make m {\n  body: blob\n  legs: arms(count: 5) under body\n  eyes: eyes on front of body\n  mouth: mouth on front of body\n}", &format!("{}\nat 1s x: {}", before(v), line(v)));
    }
    for (_, v) in &w.verbs.0 { for also in &v.also { film("pip: octopus", "", &format!("pip: watches {also}")); } }
}

#[test]
fn every_way_to_build_works() {
    let w = words();
    let built = |line: &str, act: &str| film("x: m", &format!("make m {{\n  body: disc(facing: left)\n  arm: bar(long: 0.5) on top of body\n  {line}\n}}"), act).makes.remove(0);
    for (n, k) in &w.shapes.0 {
        let spot = match n.as_str() { "band" => "around body and arm", "sheet" => "across body and arm", _ => "on top of arm" };
        let size = if n == "sheet" { String::new() } else { settings(k) }; // one that is spread has no size
        assert!(built(&format!("x: {n}{size} {spot}"), "").built, "{n}");
    }
    for m in w.make.of.names() { assert!(built(&format!("x: ball(of: {m}) on arm"), "").parts[2].of.is_some()); }
    for f in &w.make.facing.options { assert!(built(&format!("x: bar(facing: {f}, lean: 10) on arm"), "").parts[2].facing.is_some()); }
    for t in w.make.touch.names() { built(&format!("x: ball {t} body"), ""); }
    for t in w.make.apart.names() { built(&format!("x: ball 0.5 {t} body"), ""); }
    for e in w.make.ends.names() { built(&format!("x: bar from {e} of arm to body"), ""); }
    for c in ["3 around", "3 along", "on both sides"] { built(&format!("x: ball on arm, {c}"), ""); }
    for (n, j) in &w.joints.0 {
        let line = if n == "drives" { "arm: turns, drives body 2 times\n  body: turns".to_string() } else { format!("arm: {n} on body{}", j.range.map_or(String::new(), |r| format!(" from {} to {}", r[0], r[1]))) };
        let m = built(&line, "");
        assert!(m.joints.len() + m.drives.len() > 0, "{n}");
    }
}

#[test]
fn built_things_do_what_the_vocabulary_says() {
    let w = words();
    for verb in &w.built.verbs {
        let v = w.verbs.get(verb).unwrap_or_else(|| panic!("{verb} is missing from \"verbs\""));
        let make = "make m {\n  body: disc(facing: left)\n  arm: bar(long: 0.5) on top of body\n  lamp: ball(of: light) on top of arm\n  eyes: eyes on front of body\n  mouth: mouth on front of body\n  body: turns\n  arm: hinges on body\n}";
        let act = |rest: &str| { let f = film("oak: tree\nx: m", make, &format!("x: flies\nat 1s x: {verb}{rest}")); assert_eq!(f.shots[0].events.len(), 2, "{verb}{rest}"); };
        match v.part.as_deref() { Some("turns") => { act(" body"); act(" body 2 times for 1s"); } Some("moves") => act(" arm for 1s"), Some(_) => act(" lamp"), None => act(if v.ways.iter().any(|w| w.is_empty()) || v.target.is_some() { " oak" } else { "" }) }
        for t in &v.toward { act(&format!(" {t}")); }
        for way in v.ways.iter().filter(|w| !w.is_empty()) { act(&format!(" {way} oak")); }
    }
}

#[test]
fn everything_goes_on_a_page() {
    let w = words();
    let page = |things: &str, act: &str| film(&format!("page: page\na: text(\"1 a\") in left half\n{things}"), "make m {\n  body: disc(facing: left)\n  arm: bar(long: 0.5) on top of body\n  lamp: ball(of: light) on top of arm\n  body: turns\n  arm: hinges on body\n}", act);
    for (n, k) in &w.page.0 { assert!(film(&format!("page: {n}{}\na: text(\"a\")", settings(k)), "", "").place.page.is_some()); }
    for (n, k) in &w.flat.0 {
        let args = settings(k);
        let args = if n == "text" { args.replacen('(', "(\"x / *y*\", ", 1) } else { args };
        page(&format!("x: {n}{args} in right half"), "");
    }
    for p in w.spread.across.names().into_iter().chain(w.spread.down.names()).chain([w.spread.middle.as_str()]) {
        let p = match p { "in column" => "in column 2", "in columns" => "in columns 1 to 2", p => p };
        let p = if p.ends_with(" of") || matches!(p, "under" | "above") { format!("{p} a") } else { p.to_string() };
        let mark = page(&format!("x: text(\"x\") {p}"), "").place.things.remove(1).mark;
        assert!(mark.across.is_some() || mark.down.is_some(), "{p}");
        if p.contains("right of") || p.contains("under") || p.contains("above") { page(&format!("x: text(\"x\") 40 {p}"), ""); }
    }
    for verb in &w.spread.verbs { page("", &format!("at 1s a: {verb}{}", match verb.as_str() { "counts" => " from 0 for 1s", "turns" => " teal for 1s", _ => "" })); }
    for verb in &w.spread.bodies {
        let v = w.verbs.get(verb).unwrap_or_else(|| panic!("{verb} is missing from \"verbs\""));
        let rest = match v.part.as_deref() { Some("turns") => " body", Some("moves") => " arm", Some(_) => " lamp", None => match verb.as_str() { "faces" => " left", _ => "" } };
        page("x: m in right half", &format!("at 1s x: {verb}{rest}"));
    }
}

#[test]
fn the_guide_is_complete_and_right() {
    for film in arveni::guide::EXAMPLES { let film = arveni::read(film).unwrap_or_else(|p| panic!("{p:?}")); assert!(arveni::notes(&film).is_empty(), "an example should choose its eyes"); }
    let (text, w) = (arveni::guide::reference(), words());
    let all = [w.film.names(), w.sky.names(), w.far.names(), w.land.names(), w.air.names(), w.wind.names(), w.kinds.names(), w.parts.names(), w.verbs.names(), w.relations.names(), w.spots.names(), w.camera.names(), w.colors.names(), w.shapes.names(), w.joints.names(), w.make.of.names(), w.make.touch.names(), w.make.apart.names(), w.make.ends.names()].concat();
    for word in all { assert!(text.contains(word), "{word} is missing"); }
}

#[test]
fn every_example_in_the_written_guide_reads() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../language/GUIDE.md")).unwrap().replace('\r', "");
    // Pieces of one film belong together: a lone make gets a place to stand in, a lone place the makes above it
    let (mut makes, mut read) = (String::new(), 0);
    for code in text.split("```").skip(1).step_by(2).map(|c| c.trim()) {
        let src = if code.starts_with("film") { code.to_string() } else if code.starts_with("make") {
            makes = code.to_string();
            format!("film \"X\"\n{code}\nplace p {{ x: {} }}\nshot a for 1s {{ }}", code.split_whitespace().nth(1).unwrap())
        } else { format!("film \"X\"\n{makes}\n{code}") };
        arveni::read(&src).unwrap_or_else(|p| panic!("{src}\n{}", p.iter().map(|p| format!("{p}\n")).collect::<String>()));
        read += 1;
    }
    assert!(read >= 4);
    for film in arveni::guide::EXAMPLES { assert!(text.contains(film.trim()), "the guide and g words should show the same films"); }
}
