//! The same seed must grow the same world in G and in the JavaScript prototype.
//! `random.json` is written by tools/reference.py.
use g_core::math::*;
use serde_json::Value;

fn data() -> Value { serde_json::from_str(include_str!("random.json")).unwrap() }
fn n(v: &Value) -> f64 { v.as_f64().unwrap() }
fn rows(v: &Value) -> Vec<Vec<f64>> { v.as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(n).collect()).collect() }

#[test]
fn seeded_streams() {
    for s in data()["streams"].as_array().unwrap() {
        let seed = s["seed"].as_i64().unwrap();
        let mut r = Rng::new(seed);
        for (i, v) in s["values"].as_array().unwrap().iter().enumerate() { assert_eq!(r.next(), n(v), "seed {seed}, value {i}"); }
    }
}
#[test]
fn hashes() {
    for h in rows(&data()["hashes"]) { assert_eq!(hash(h[0] as i64, h[1] as i64), h[2], "hash({}, {})", h[0], h[1]); }
}
#[test]
fn smooth_noise() {
    for p in rows(&data()["noises"]) {
        assert_eq!(noise(p[0], p[1], p[2]), p[3], "noise at {:?}", &p[..3]);
        assert_eq!(fbm(p[0], p[1], p[2]), p[4], "fbm at {:?}", &p[..3]);
    }
}
#[test]
fn splines() {
    let d = data();
    let line: Vec<V3> = rows(&d["line"]).iter().map(|p| [p[0], p[1], p[2]]).collect();
    for s in rows(&d["splines"]) {
        let got = spline(&line, s[0]);
        for k in 0..3 { assert!((got[k] - s[k + 1]).abs() < 1e-12, "spline at {}: {got:?}", s[0]); }
    }
}
