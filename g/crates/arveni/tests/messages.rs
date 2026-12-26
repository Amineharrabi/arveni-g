//! The messages are what a model learns the language from, so they have to be right themselves.

/// Everything a broken line could be about. `{F}`, `{P}`, `{M}` and `{S}` are where it goes.
const STAGE: &str = r#"film "Stage" {
  {F}
}
make snail {
  body: slug
  eyes: eyes on front of body
  {M}
}
place hill {
  oak: tree on crest
  pip: octopus under oak
  dot: snail beside pip
  hat: bowler on pip
  {P}
}
shot a for 4s {
  {S}
}
"#;
/// What a message says to write. Several lines are shown as `one` and below it `the other`.
fn lines(right: &str) -> String {
    right.strip_prefix('`').and_then(|r| r.strip_suffix('`')).map_or(right.into(), |r| r.replace("` and below it `", "\n  "))
}
fn stage(spot: char, line: &str) -> String {
    "FMPS".chars().fold(STAGE.to_string(), |s, c| s.replace(&format!("{{{c}}}"), if c == spot { line } else { "" }))
}

#[test]
fn a_corrected_line_can_be_copied() {
    let broken = [
        ('F', "fps = 30"), ('F', "fps: 30fps"), ('F', "seed: 3.4"), ('F', "size: 1280X720"), ('F', "fsp: 30"), ('F', "- fps: 30"), ('F', "fps: 30 per second"),
        ('M', "tail: limb on top body"), ('M', "tail: limb(count 3) in back of body"), ('M', "tail: limb"), ('M', "tail: limb on back of"), ('M', "tail: limbs on body"),
        ('M', "tail: limb(0.5, count: 2) on body"), ('M', "at 1s tail: limb on body"), ('M', "size: \"0.5\""), ('M', "tail: limb on back of the body"),
        ('P', "sky: dusk, clouds: many"), ('P', "sky: dusk, clouds: many, sun: high"), ('P', "sky: dusk(many)"), ('P', "far: sea headlands(2)"), ('P', "land: hill(flowers: \"some\")"),
        ('P', "bob: octopus(big, teal) near the oak"), ('P', "bob: octopus { size: big, skin: teal } beside oak"), ('P', "bob: octopus {size: big}"), ('P', "bob: octopus left oak"),
        ('P', "bob: octopus to the left of oak"), ('P', "bob: octopus behind the oak"), ('P', "bob: octopus oak"), ('P', "bob: octopus, beside oak"), ('P', "bob: octopus(skin: blue)"),
        ('P', "bob: octopus(color: \"teal\")"), ('P', "bob: octopuss besides oack"), ('P', "bob: octopus(skin: teal"), ('P', "bob: octopus(skin: teal,)"), ('P', "bob: octopus(skin: teal size: big)"),
        ('P', "bob: octopus beside"), ('P', "bob: octopus beside oak and pip"), ('P', "bob: octopus(\n    size: big, # a note\n    skin: teal\n  ) beside oak"), ('P', "wind: calm(0.2)"), ('P', "elm: tree(age: 60s)"),
        ('P', "wind: brreze(.5)"), ('P', "dusk: dusk"), ('P', "at 2s bob: octopus"), ('P', "bob: octopus beside \u{201c}oak\u{201d}"),
        // Commas and missing line breaks between things that aren't one instruction
        ('F', "size: 1080x1080, seed: 3"), ('F', "size: 1080x1080 seed: 3"), ('F', "size: 1080x1080, seed: 3, fps: 30"), ('F', "size: 1080x1080, seeds: 3"),
        ('M', "tail: limb on back of body, count: 2"), ('M', "tail: limb on body, color: sand"), ('M', "tail: limb on back of body, size: 1.4"), ('M', "tail: limb on back of body, ear: limb on top of body"),
        ('P', "sky: dusk, clouds: many, wind: calm"), ('P', "elm: tree(age: 60), kind: pine"), ('P', "elm: tree(), kind: pine"), ('P', "elm: tree age: 60"), ('P', "bob: octopus beside oak, size: big, skin: teal"), ('P', "bob: octopus, size: big beside oak"),
        ('P', "elm: tree, bob: octopus beside elm"), ('P', "elm: tree, age: 60, bob: octopus beside elm, size: big"), ('P', "far: sea, headlands(2), sky: day"), ('P', "elm: tree, bob: octopus {size: big}"), ('P', "elm: tree, bob: octopus(\n    size: big # a note\n  ) beside oak"),
        ('S', "at 1s pip: smiles, dot: wakes"), ('S', "at 1 pip: smiles, dot: wakes"), ('S', "at 1s pip: smiles, wakes, at 2s dot: wakes, title: \"Hi, you: all\""), ('S', "at 1s pip: smiles, camera: close on pip"), ('S', "camera: close on pip, title: \"Hi\" arrives word by word"),
        ('S', "pip: smiles dot: wakes"), ('S', "pip: smiles at 2s dot: wakes"), ('S', "pip: smiles, dott: wakes"), ('S', "hat: lifts off, pip: chases hat, at 2s pip: catches hat"),
        ('S', "camera: on pip"), ('S', "camera: pip"), ('S', "camera: close pip"), ('S', "camera: close on the pip and the dot"), ('S', "camera: close on pip, dot"), ('S', "camera: closeup on pip"),
        ('S', "camera: wide on oak drifts to the pip"), ('S', "camera: wide on oak, drifting toward pip"), ('S', "camera: wide(oak)"), ('S', "camera: wide on oak, zoom in"), ('S', "camera: wide on oak and pip and dot"),
        ('S', "at 1s camera: close on pip"), ('S', "camera: drifts toward pip"), ('S', "camera: wide on oak, drifts towards pip"),
        ('S', "title: Hello there"), ('S', "title: 'Hello'"), ('S', "title: \"Hi\" arrives word by word"), ('S', "title: \"Hi\", in sky"), ('S', "title: \"Hi\" in the sky"), ('S', "title: \"Hi\", arrives by words"), ('S', "title: \"a \\\"b\\\" c\""),
        ('S', "wind: gust 0.5"), ('S', "wind: gust(0.5), for 2s"), ('S', "wind: gust(0.5) for 2"), ('S', "wind: gust(0.5) 2s"), ('S', "wind: gust for a while"), ('S', "wind: breeze(0.5) for 2s"), ('S', "wind: gust(50%)"),
        ('S', "at 1 pip: smiles"), ('S', "1s pip: smiles"), ('S', "pip at 1s: smiles"), ('S', "pip: smiles at 1s"), ('S', "at 1s, pip: smiles"), ('S', "at 1sec pip: smiles"), ('S', "at 500ms pip smiles"), ('S', "at .5s pip: smiles"),
        ('S', "pip: smiles and wakes"), ('S', "pip: smiling, waking"), ('S', "pip: smiles softly"), ('S', "pip: smiles,"), ('S', "pip: waves dot"), ('S', "pip: waves to the dot"), ('S', "pip: waves(dot)"), ('S', "pip: watches at dot"), ('S', "pip: watches the sky"),
        ('S', "pip: gives dot hat"), ('S', "pip: gives dot the hat"), ('S', "pip: gives hat dot"), ('S', "pip: gives the hat to the dot"), ('S', "pip: gives hat"), ('S', "dot: glides pip"), ('S', "dot: glides towards the pip"), ('S', "dot: glides(pip)"),
        ('S', "hat: tumbles"), ('S', "hat: tumbles off the hill"), ('S', "oak: sways"), ('S', "tree: sways"), ('S', "octopus: smiles"), ('S', "\"pip\": smiles"), ('S', "pip = smiles"), ('S', "dott: wakes"), ('S', "at -1s pip: wakes"),
    ];
    let mut wrong = String::new();
    for (spot, line) in broken {
        let src = stage(spot, line);
        let no = src.lines().position(|l| l.trim() == line.lines().next().unwrap()).unwrap() + 1;
        let problems = match arveni::read(&src) { Ok(_) => { wrong += &format!("{line}\n    was accepted\n"); continue } Err(p) => p };
        let all: String = problems.iter().map(|p| format!("    {p}\n")).collect();
        if problems.iter().any(|p| p.line != no) { wrong += &format!("{line}\n    has problems on other lines:\n{all}"); }
        match problems.iter().rev().find_map(|p| p.message.split_once(" Write: ")) {
            Some((_, right)) => if let Err(p) = arveni::read(&stage(spot, &lines(right))) { wrong += &format!("{line}\n{all}    but even then: {}\n", p[0]); },
            // Some messages name the right word instead
            None if problems.iter().all(|p| ["Did you mean", "The closest one"].iter().any(|s| p.message.contains(s))) => {}
            None => wrong += &format!("{line}\n{all}    shows no way out\n"),
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

#[test]
fn a_corrected_first_line_can_be_copied() {
    for (header, right) in [
        ("shot a for 4 {", "shot a for 4s {"), ("shot a 4s {", "shot a for 4s {"), ("shot \"The End\" for 4 seconds {", "shot the_end for 4s {"), ("shot the end for 4s {", "shot the_end for 4s {"),
        ("scene a for 4s {", "shot a for 4s {"), ("shto a for 4s {", "shot a for 4s {"), ("shot for 4s {", "shot opening for 4s {"), ("shot: a for 4s {", "shot a for 4s {"), ("shot a {", "shot a for 4s {"), ("shot a for 4s", "shot a for 4s {"), ("shot a for 4s long {", "shot a for 4s {"),
    ] {
        let src = |h: &str| format!("film \"X\"\nplace hill {{ oak: tree }}\n{h}\n  camera: wide on oak\n}}\n");
        let problems = arveni::read(&src(header)).expect_err(header);
        assert!(problems.iter().all(|p| p.line == 3 && p.message.ends_with(&format!(" Write: {right}"))), "{header}: {problems:?}");
        arveni::read(&src(right)).expect(right);
    }
    // Settings before the brace, or without one
    for header in ["film \"X\", size: 1080x1080, seed: 3", "film \"X\" (size: 1080x1080, seed: 3)", "film \"X\" size: 1080x1080 seed: 3", "film \"X\" size: 1080x1080 {\n  seed: 3\n}", "film \"X\" { size: 1080x1080, seed: 3 }"] {
        let src = |h: &str| format!("{h}\nplace hill {{ oak: tree }}\nshot a for 2s {{ }}");
        let problems = arveni::read(&src(header)).expect_err(header);
        let right = lines(problems[0].message.split_once(" Write: ").expect(header).1);
        let right = match header.split_once("{\n") { Some((_, rest)) => format!("{right}\n{rest}"), None if right.starts_with("film") => right, None => format!("film \"X\" {{\n{right}\n}}") };
        let film = arveni::read(&src(&right)).unwrap_or_else(|p| panic!("{header}: {problems:?}, but even then {p:?}"));
        assert!(problems.len() == 1 && film.size == [1080, 1080] && film.seed == 3, "{header}: {problems:?}");
    }
    for (header, right) in [("film The Hat", "film \"The Hat\""), ("film: \"The Hat\"", "film \"The Hat\""), ("film 'The Hat'", "film \"The Hat\"")] {
        let problems = arveni::read(&format!("{header}\nplace hill {{ oak: tree }}\nshot a for 2s {{ }}")).expect_err(header);
        assert!(problems.len() == 1 && problems[0].message.ends_with(right), "{header}: {problems:?}");
    }
}

/// One mistake must not make the reader complain about everything that depends on it
#[test]
fn one_mistake_is_one_problem() {
    let one = |spot, line: &str| {
        let p = arveni::read(&stage(spot, line)).expect_err(line);
        assert_eq!(p.len(), 1, "{line}: {p:?}");
    };
    one('S', "hat: flies away\n  at 1s pip: chases hat\n  at 2s pip: catches hat\n  at 3s pip: wears hat");
    one('S', "hat: liffts off\n  at 1s pip: chases hat\n  at 2s pip: catches hat\n  at 3s pip: wears hat");
    one('S', "hat: lifts off (now\n  at 1s pip: chases hat\n  at 2s pip: catches hat");
    one('P', "camera: wide on oak");
    one('P', "sky: day\n  sky: night");
    one('S', "camera: wide on oak\n  camera: close on oak");
    one('S', "wind: gust, calm");
    one('S', "bob: octopus beside oak");
    one('S', "nobody: hums a tune, sways");
    one('P', "elm: tree(age: 10-20)");
    one('P', "bob: octopus beside bob");
    one('S', "pip: watches pip");
    one('S', "at 4s pip: wakes");
    one('P', "bob: dragon beside oak\n  cap: bowler on bob\n  elm: tree beside bob");
    one('P', "bob octopus beside oak\n  cap: bowler on bob");
    one('P', "bob: octopus(skin: neon) beside oak\n  cap: bowler on bob");
    // However many things share a line
    one('F', "size: 1080x1080, seed: 3, fps: 30");
    one('M', "tail: limb on back of body, count: 2, color: sand");
    one('P', "elm: tree, age: 60, bob: octopus beside elm, size: big, wind: calm\n  cap: bowler on bob");
    one('S', "hat: lifts off, at 1s pip: chases hat, at 2s pip: catches hat, at 3s pip: wears hat");
    one('S', "at 3s hat: lifts off, pip: chases hat, title: \"Oh\"");
    let all = |src: &str, n| { let p = arveni::read(src).expect_err(src); assert_eq!(p.len(), n, "{src}: {p:?}"); };
    all("film \"X\"\nplace hill { sky: day }\nshot a for 2s { }", 1);
    all("film \"X\"\nplace hill { oak: tree }\nshot a for 0s { at 1s wind: gust }", 1);
    all("film \"X\" { fps: 23.976\n size: 4x4 }\nplace hill { oak: tree }\nshot a for 1s { }", 2);
    all("film \"X\"\nplace hill {\n  oak: tree }\n  pip: octopus\n}\nshot a for 2s { pip: wakes }", 1);
    all("film \"X\"\nplace hill {\n  pip: octopus\nshot a for 2s { pip: wakes }", 1);
    all("film \"X\"\nplace hill {\n  pip: octopus\n}\nshot a for 2s\n  pip: wakes\n}", 1);
    all("film \"X\"\nplace hill {\n  @\n}\nshot a for 2s { pip: wakes, watches dot }", 1);
    all("film \"X\"\nplane hill {\n  pip: octopus\n}\nshot a for 2s { pip: wakes }", 1);
    all("film \"X\"\nworld hill {\n  pip: octopus\n}\nshot a for 2s { pip: wakes }", 1);
}

#[test]
fn messages_stay_on_one_line_and_readable() {
    let long = "x".repeat(5000);
    let src = stage('S', &format!("{long}: {long}\n  pip: {long}\n  title: {long} {long}\n  pip: watches \u{7}\u{1b}[31mred"));
    for p in arveni::read(&src).expect_err("long") { assert!(!p.message.contains(|c: char| c.is_control()) && p.message.len() < 700, "{p}"); }
}

#[test]
fn files_from_any_editor_read_the_same() {
    let src = arveni::guide::EXAMPLES[0];
    let film = arveni::read(src).unwrap();
    for other in [src.replace('\n', "\r\n"), format!("\u{feff}{src}"), src.replace("  ", "\t"), src.trim_end().into(), src.replace("  ", "\u{a0}\u{a0}")] { assert_eq!(arveni::read(&other), Ok(film.clone())); }
}
