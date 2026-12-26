//! Runs language/tests by the rules in the spec, and makes sure no input can crash the reader.
use serde_json::Value;
use std::path::{Path, PathBuf};

fn root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..") }
fn scripts(folder: &str) -> Vec<(String, String)> {
    let mut out: Vec<_> = std::fs::read_dir(root().join(folder)).expect(folder).flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "arv"))
        .map(|p| (format!("{folder}/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read_to_string(&p).unwrap())).collect();
    out.sort();
    assert!(!out.is_empty(), "no scripts in {folder}");
    out
}
fn show(problems: &[arveni::Problem]) -> String { problems.iter().map(|p| format!("    {p}\n")).collect() }

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= 1e-9,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

#[test]
fn good_scripts_mean_what_they_should() {
    let mut wrong = String::new();
    for (name, src) in scripts("language/tests/good") {
        let film = match arveni::read(&src) { Ok(f) => serde_json::to_value(f).unwrap(), Err(p) => { wrong += &format!("{name} should read cleanly:\n{}", show(&p)); continue } };
        for line in src.lines().filter_map(|l| l.strip_prefix("#=")) {
            let (path, want) = line.trim().split_once(' ').unwrap_or_else(|| panic!("{name}: {line}"));
            let want: Value = serde_json::from_str(want).unwrap_or_else(|e| panic!("{name}: {line}: {e}"));
            let got = path.split('.').try_fold(&film, |v, key| key.parse::<usize>().ok().and_then(|i| v.get(i)).or_else(|| v.get(key)));
            if !got.is_some_and(|g| same(g, &want)) { wrong += &format!("{name}: {path} should be {want} but is {}\n", got.map_or("missing".into(), |g| g.to_string())); }
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

#[test]
fn bad_scripts_get_every_problem_reported() {
    let mut wrong = String::new();
    for (name, src) in scripts("language/tests/bad") {
        let Err(problems) = arveni::read(&src) else { wrong += &format!("{name} should not read\n"); continue };
        println!("{name}\n{}", show(&problems));
        let want: Vec<(usize, &str)> = src.lines().filter_map(|l| l.strip_prefix("#!")).map(|l| { let (n, text) = l.trim().split_once(": ").expect(l); (n.parse().expect(l), text) }).collect();
        assert!(!want.is_empty(), "{name} says nothing about its problems");
        for (n, text) in &want {
            if !problems.iter().any(|p| p.line == *n && p.message.to_lowercase().contains(&text.to_lowercase())) { wrong += &format!("{name}: no message for line {n} says \"{text}\"\n"); }
        }
        if problems.len() != want.len() { wrong += &format!("{name}: {} problems instead of {}\n", problems.len(), want.len()); }
        if problems.windows(2).any(|p| p[0].line > p[1].line) { wrong += &format!("{name}: problems are out of order\n"); }
        if !wrong.is_empty() && !wrong.ends_with("\n\n") { wrong += &format!("  it said:\n{}\n", show(&problems)); }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

#[test]
fn the_films_read_cleanly() {
    for name in ["the-hat", "the-gift"] {
        let src = std::fs::read_to_string(root().join(format!("films/{name}.arv"))).unwrap();
        if let Err(p) = arveni::read(&src) { panic!("{name}:\n{}", show(&p)); }
    }
}
