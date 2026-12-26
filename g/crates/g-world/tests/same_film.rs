//! "The Hat" has to play as it did in the prototype. `prototype.json` is written by tests/prototype.py.
use g_core::*;
use g_world::build;
use serde_json::Value;

fn film(name: &str) -> arveni::model::Film {
    let path = format!("{}/../../../films/{name}.arv", env!("CARGO_MANIFEST_DIR"));
    arveni::read(&std::fs::read_to_string(path).unwrap()).unwrap()
}
fn v3(v: &Value) -> V3 { std::array::from_fn(|i| v[i].as_f64().unwrap()) }

#[test]
fn the_hat_plays_like_the_prototype() {
    let data: Value = serde_json::from_str(include_str!("prototype.json")).unwrap();
    let w = build(film("the-hat"), Motion::default());
    for g in data["ground"].as_array().unwrap() { let g = v3(g); assert!((w.height(g[0], g[1]) - g[2]).abs() < 0.02, "the hill moved at {g:?}"); }
    let mut worst = [(0.0f64, 0.0f64); 6];
    let names = ["eye", "aim", "root", "head", "hat", "eyeball"];
    for r in data["rows"].as_array().unwrap() {
        let t = r["t"].as_f64().unwrap();
        let s = w.at(t);
        let a = &s.actors[0];
        // The aim point only matters as a direction, so compare it at the subject's distance
        let far = len(sub(a.root, s.cam.eye));
        let old = norm(sub(v3(&r["target"]), v3(&r["eye"])));
        let off = [
            len(sub(s.cam.eye, v3(&r["eye"]))), len(sub(s.cam.f, old)) * far, len(sub(a.root, v3(&r["root"]))),
            len(sub(a.middle, v3(&r["middle"]))), len(sub(s.props[0].p, v3(&r["hat"]))), len(sub(a.eyes[0].c, v3(&r["eyeL"]))),
        ];
        assert_eq!(s.cam.fov, r["fov"].as_f64().unwrap(), "lens at {t}");
        for (w, o) in worst.iter_mut().zip(off) { if o > w.0 { *w = (o, t); } }
        if std::env::var("SHOW").is_ok() { println!("{t:5.1} {}", names.iter().zip(off).map(|(n, o)| format!("{n} {o:.3}")).collect::<Vec<_>>().join("  ")); }
        assert!(off[0] < 0.06 && off[1] < 0.06 && off[2] < 0.05, "at {t}: camera {:.3} {:.3}, root {:.3}", off[0], off[1], off[2]);
    }
    for (n, (o, t)) in names.iter().zip(worst) { println!("{n:8} at most {o:.3} m away, at {t:.1}s"); }
    let steps: Vec<f64> = data["steps"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    let mine = w.timeline().steps;
    assert_eq!(mine.len(), steps.len(), "footsteps");
    for (a, b) in mine.iter().zip(&steps) { assert!((a.0 - b).abs() < 0.02, "a step at {} was at {b}", a.0); }
}
