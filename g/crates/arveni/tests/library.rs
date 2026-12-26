//! What comes with arveni is written in arveni, reads without a mistake, and can be replaced
use arveni::model::Kind;

#[test]
fn every_library_script_is_clean() {
    assert!(!arveni::library::sources().is_empty());
    for (name, word) in &arveni::words::words().library.0 {
        assert!(!word.doc.is_empty(), "{name} needs a comment above it that says what it is");
        // As a script of its own it gets every check a script gets
        for src in arveni::library::sources().iter().filter(|s| [" ", "("].iter().any(|end| s.contains(&format!("make {name}{end}")))) {
            let film = arveni::read(&format!("film \"X\"\n{src}\nplace p {{ x: {name} }}\nshot a for 1s {{ }}")).unwrap_or_else(|p| panic!("{name}: {}", p.iter().map(|p| format!("{p}\n")).collect::<String>()));
            let own = serde_json::to_value(&film.makes).unwrap();
            let film = arveni::read(&format!("film \"X\"\nplace p {{ x: {name} }}\nshot a for 1s {{ }}")).expect(name);
            assert_eq!(own, serde_json::to_value(&film.makes).unwrap(), "{name} is the same with and without the library");
        }
    }
}

#[test]
fn settings_make_things_of_their_own() {
    let film = arveni::read("film \"X\"\nmake lamp(glow: teal, long: 1) {\n  pole: bar(long: long)\n  bulb: ball(color: glow, of: light) on top of pole\n}\nplace p {\n  a: lamp\n  b: lamp(glow: red, long: 2, size: 1.5)\n  c: lamp(glow: red, long: 2, size: 1.5)\n}\nshot one for 1s { }").unwrap_or_else(|p| panic!("{p:?}"));
    let makes: Vec<&str> = film.makes.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(makes, ["lamp", "lamp(glow: red, long: 2, size: 1.5)"], "one of each");
    assert_eq!(film.makes[1].size, 1.5);
    assert_eq!(film.makes[1].parts[1].color.as_ref().unwrap().name, "red");
    let names: Vec<&str> = film.place.things.iter().map(|t| match &t.kind { Kind::Made { make } => make.as_str(), _ => "" }).collect();
    assert_eq!(names, [makes[0], makes[1], makes[1]]);
}
