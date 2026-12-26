//! G knows matter, joints, forces, light and type. Every object is a script, so no object has a name in here.
use std::path::Path;

/// What comes with arveni as a script, and a few things that films have asked for
const ALSO: [&str; 11] = ["hat", "tentacle", "bicycle", "snail", "bird", "car", "robot", "umbrella", "chair", "bottle", "phone"];

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for e in std::fs::read_dir(dir).expect("a folder with sources").flatten() {
        let p = e.path();
        if p.is_dir() { sources(&p, out); continue; }
        let name = p.to_string_lossy().replace('\\', "/");
        if p.extension().is_none_or(|x| x != "rs" && x != "wgsl") || name.ends_with("/tests.rs") { continue; }
        out.push((name, std::fs::read_to_string(&p).expect("source text")));
    }
}

#[test]
fn the_engine_contains_no_nouns() {
    let mut all = Vec::new();
    for e in std::fs::read_dir("..").expect("the crates").flatten() {
        if e.file_name().to_string_lossy().starts_with("g-") { sources(&e.path().join("src"), &mut all); }
    }
    assert!(all.len() > 40, "only {} files found", all.len());
    let nouns: Vec<String> = arveni::words::words().library.0.iter().map(|(n, _)| n.to_lowercase()).chain(ALSO.map(String::from)).collect();
    let mut bad = Vec::new();
    for (file, text) in &all {
        for (i, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("#[cfg(test)]") { break; }
            // The name of a file is not something G knows
            let line = line.to_lowercase().replace("the-hat", "");
            for w in line.split(|c: char| !c.is_ascii_alphabetic()) {
                let one = w.strip_suffix('s').unwrap_or(w);
                if nouns.iter().any(|n| n == w || n == one) { bad.push(format!("{file}:{}: {w}", i + 1)); }
            }
        }
    }
    assert!(bad.is_empty(), "G contains no nouns, but there are:\n{}", bad.join("\n"));
}
