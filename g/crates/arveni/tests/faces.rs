//! Whoever doesn't say what somebody's eyes are like still gets characters that don't look alike.
use arveni::model::{EyeKind, Film, MouthKind, Shape};

fn film(makes: &str, place: &str) -> Film {
    let src = format!("film \"X\"\n{makes}\nplace p {{\n{place}\n}}\nshot a for 3s {{ }}");
    arveni::read(&src).unwrap_or_else(|p| panic!("{src}\n{}", p.iter().map(|p| format!("{p}\n")).collect::<String>()))
}
fn eyes(f: &Film, who: &str) -> EyeKind {
    f.make(who).unwrap().parts.iter().find_map(|p| match p.shape { Shape::Eyes { kind, .. } | Shape::Stalks { kind, .. } => Some(kind), _ => None }).unwrap()
}
fn mouth(f: &Film, who: &str) -> MouthKind { f.make(who).unwrap().parts.iter().find_map(|p| match p.shape { Shape::Mouth { kind, .. } => Some(kind), _ => None }).unwrap() }
fn blob(name: &str, face: &str) -> String { format!("make {name} {{\n body: blob\n eyes: {face} on front of body\n mouth: mouth on front of body\n}}\n") }

#[test]
fn nobody_shares_their_eyes() {
    let all: Vec<String> = ["ada", "bo", "cy", "dee"].iter().map(|n| blob(n, "eyes")).collect();
    let f = film(&all.concat(), "a: ada\nb: bo\nc: cy\nd: dee");
    let mut seen: Vec<EyeKind> = ["ada", "bo", "cy", "dee"].iter().map(|n| eyes(&f, n)).collect();
    seen.dedup();
    for (i, k) in seen.iter().enumerate() { assert!(!seen[..i].contains(k), "{seen:?}"); assert!(![EyeKind::Wedge, EyeKind::Hollow].contains(k)); }
    assert_eq!(seen.len(), 4);
    assert_eq!(arveni::notes(&f).len(), 4);
}

#[test]
fn what_is_written_stays_and_comes_first() {
    let alone = eyes(&film(&blob("ada", "eyes"), "a: ada"), "ada");
    let word = serde_json::to_value(alone).unwrap().as_str().unwrap().to_string();
    // Somebody written later takes the very kind that ada would get
    let f = film(&(blob("ada", "eyes") + &blob("bo", &format!("eyes(kind: {word})"))), "a: ada\nb: bo");
    assert_eq!(eyes(&f, "bo"), alone);
    assert_ne!(eyes(&f, "ada"), alone);
    assert_eq!(arveni::notes(&f).len(), 1);
}

#[test]
fn a_character_keeps_its_face() {
    let make = "make snail(shell: plum) {\n body: slug\n shell: spiral(color: shell) on top of body\n eyes: stalks on front of body\n}\n";
    let (a, b) = (film(make, "a: snail"), film(make, "a: snail\nb: snail(shell: teal, size: 2)\npip: octopus"));
    assert_eq!(eyes(&a, "snail"), eyes(&b, "snail"));
    assert!(b.makes.iter().filter(|m| m.name.starts_with("snail")).count() == 2);
    for m in b.makes.iter().filter(|m| m.name.starts_with("snail")) { assert_eq!(eyes(&b, &m.name), eyes(&a, "snail")); }
    assert_eq!(arveni::notes(&b).len(), 1, "one snail, one note");
}

#[test]
fn hard_things_are_hollow_and_mouths_go_with_eyes() {
    let f = film("make golem {\n body: box(of: stone)\n head: ball on top of body\n eyes: eyes on front of head\n}\n", "g: golem");
    assert_eq!(eyes(&f, "golem"), EyeKind::Hollow);
    for (kind, goes) in [("bead", MouthKind::Small), ("tall", MouthKind::Grin), ("heavy", MouthKind::Long), ("almond", MouthKind::Line)] {
        assert_eq!(mouth(&film(&blob("ada", &format!("eyes(kind: {kind})")), "a: ada"), "ada"), goes);
    }
    let own = "make ada {\n body: blob\n eyes: eyes(kind: tall) on front of body\n mouth: mouth(kind: small) on front of body\n}\n";
    assert_eq!(mouth(&film(own, "a: ada"), "ada"), MouthKind::Small);
}
