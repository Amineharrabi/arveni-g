//! No input can crash or stall the reader: it answers with a film or with at least one problem.
use std::{path::Path, sync::mpsc, time::Duration};

fn good() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files: Vec<_> = ["language/tests/good", "language/tests/bad", "films"].iter().flat_map(|d| std::fs::read_dir(root.join(d)).unwrap().flatten()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "arv")).collect();
    files.sort();
    files.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect()
}

fn look(src: &str) {
    if let Err(problems) = arveni::read(src) {
        assert!(!problems.is_empty(), "failed without a reason: {src:?}");
        assert!(problems.windows(2).all(|p| p[0].line <= p[1].line), "out of order: {src:?}");
        let lines = src.split('\n').count();
        for p in &problems { assert!((1..=lines).contains(&p.line) && !p.message.trim().is_empty() && !p.message.contains('\n'), "{p} in {src:?}"); }
    }
}
/// Run on a thread, so that a hang fails instead of hanging the test
fn within(seconds: u64, work: impl FnOnce() + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    let thread = std::thread::spawn(move || { work(); let _ = tx.send(()); });
    match rx.recv_timeout(Duration::from_secs(seconds)) {
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the reader hangs"),
        _ => if let Err(e) = thread.join() { std::panic::resume_unwind(e) },
    }
}

struct Dice(u64);
impl Dice { fn roll(&mut self, n: usize) -> usize { self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f); ((self.0 >> 33) as usize) % n.max(1) } }

/// Words, numbers, single signs and the space between them
fn pieces(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let class = |c: char| if c.is_alphanumeric() || c == '_' { 1 } else if c == ' ' { 2 } else { 0 };
    let mut last = 0;
    for c in src.chars() {
        let k = class(c);
        if k != 0 && k == last { if let Some(p) = out.last_mut() { p.push(c); } } else { out.push(c.to_string()); }
        last = k;
    }
    out
}

#[test]
fn broken_scripts_never_crash_it() {
    within(120, || {
        let (mut dice, files) = (Dice(1), good());
        let odd = ["{", "}", "(", ")", ":", ",", "\"", "#", "\n", "at", "and", "for", "on", "shot", "place", "make", "film", "-1", "1.5s", "0s", "1920x1080", "99999999999999999999", "é", "\u{feff}", "\0", "“", "=", ";", "-", "'", "\\\"", "%"];
        for src in &files {
            let toks = pieces(src);
            for _ in 0..400 {
                let mut t = toks.clone();
                for _ in 0..1 + dice.roll(4) {
                    let (i, j) = (dice.roll(t.len()), dice.roll(t.len()));
                    match dice.roll(6) { 0 => { t.remove(i); } 1 => { let x = t[i].clone(); t.insert(j, x); } 2 => t.swap(i, j), 3 => t.truncate(i.max(1)), 4 => t[i] = odd[dice.roll(odd.len())].into(), _ => t.insert(i, odd[dice.roll(odd.len())].into()) }
                    if t.is_empty() { break; }
                }
                look(&t.concat());
            }
            for _ in 0..200 {
                let mut b = src.clone().into_bytes();
                let (i, j) = (dice.roll(b.len()), dice.roll(b.len()));
                match dice.roll(5) { 0 => { b.remove(i); } 1 => { let x = b[i]; b.insert(j, x); } 2 => b.swap(i, j), 3 => b.truncate(i), _ => b[i] = dice.roll(256) as u8 }
                look(&String::from_utf8_lossy(&b));
            }
        }
    });
}

/// Every way a script can stop too early, and every single character missing
#[test]
fn a_script_cut_anywhere_never_crashes_it() {
    within(120, || for src in good() {
        for (i, c) in src.char_indices() { look(&src[..i]); look(&src[i..]); look(&format!("{}{}", &src[..i], &src[i + c.len_utf8()..])); }
    });
}

#[test]
fn enormous_scripts_stay_quick() {
    within(60, || {
        for piece in ["(", "{", "}", ")", ":", ",", "\"", "a", "a ", "a:", "a: b\n", "at ", "1", "1.", "-", "\n", "shot ", "shot a for 1s {", "place p {\n", "film ", "x(", "x: y(a: ", ";", "'", "and ", "é", "make m { a: blob }\n"] { look(&piece.repeat(20_000)); }
        // A long chain, a long ring, and thousands of mistakes that would each like to list every name
        let chain = |last: &str| format!("film \"X\"\nplace p {{\n{}  n1000: tree beside {last}\n}}\nshot a for 2s {{\n{}}}", (0..1000).map(|i| format!("  n{i}: tree beside n{}\n", i + 1)).collect::<String>(), "  nobody: wakes\n".repeat(1000));
        look(&chain("crest"));
        look(&chain("n0"));
    });
}
