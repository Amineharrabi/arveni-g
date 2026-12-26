//! How long the world takes per picture. Run with: cargo test --release -p g-world --test speed -- --nocapture
use g_core::*;
use std::time::Instant;

#[test]
fn a_moment_is_quick() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    for name in ["films/the-hat", "films/the-gift", "g/crates/g-world/tests/films/zoo", "g/crates/g-world/tests/films/friends", "g/crates/g-world/tests/films/gale"] {
        let film = arveni::read(&std::fs::read_to_string(format!("{root}/{name}.arv")).unwrap()).unwrap();
        let clock = Instant::now();
        let w = g_world::build(film, Motion::default());
        let built = clock.elapsed().as_secs_f64() * 1e3;
        let end = w.film().shots.last().map_or(0.0, |s| s.start + s.dur);
        // The best of three tries each, because other programs are running too
        let mut took: Vec<f64> = (0..100).map(|i| (0..3).map(|_| {
            let clock = Instant::now();
            std::hint::black_box(w.at(i as f64 / 100.0 * end));
            clock.elapsed().as_secs_f64() * 1e3
        }).fold(f64::MAX, f64::min)).collect();
        took.sort_by(f64::total_cmp);
        println!("{name}: built in {built:.0} ms; a moment takes {:.2} ms, at worst {:.2} ms", took[50], took[99]);
        if !cfg!(debug_assertions) { assert!(took[50] < 10.0, "{name} is slow"); }
    }
}
