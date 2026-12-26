//! Puts every script in language/library into the program. No name of any of them is written down in code.
use std::{env, fmt::Write, fs, path::Path};

fn main() {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("cargo sets it")).join("../../../language/library");
    println!("cargo:rerun-if-changed={}", folder.display());
    let mut files: Vec<_> = fs::read_dir(&folder).expect("language/library").flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "arv")).collect();
    files.sort();
    let mut out = String::from("&[\n");
    for f in files {
        println!("cargo:rerun-if-changed={}", f.display());
        let _ = writeln!(out, "    include_str!({:?}),", f.canonicalize().expect("it is there").display().to_string());
    }
    out.push(']');
    fs::write(Path::new(&env::var("OUT_DIR").expect("cargo sets it")).join("library.rs"), out).expect("a place to write");
}
