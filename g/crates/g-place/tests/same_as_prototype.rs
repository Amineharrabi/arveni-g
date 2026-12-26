//! For "The Hat", G must grow the same hill, wind and oak as the JavaScript prototype.
//! `prototype.json` is written by tools/place_reference.py.
mod common;
use g_core::*;
use g_place::*;
use serde_json::Value;

fn data() -> Value { serde_json::from_str(include_str!("prototype.json")).unwrap() }
fn n(v: &Value) -> f64 { v.as_f64().unwrap_or(-1.0) } // null never matches anything
fn row(v: &Value) -> Vec<f64> { v.as_array().unwrap().iter().map(n).collect() }
fn rows(v: &Value) -> Vec<Vec<f64>> { v.as_array().unwrap().iter().map(row).collect() }
fn close(what: &str, got: &[f64], want: &[f64], most: f64) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (g, w) in got.iter().zip(want) { assert!((g - w).abs() <= most, "{what}: got {got:?}, the prototype has {want:?}"); }
}
fn oak() -> Tree { let film = common::the_hat(); let d = data(); let b = row(&d["oak"]["base"]); grow(&film, &film.place.things[0], [b[0], b[1], b[2]]) }

#[test]
fn hill() {
    let (d, land) = (data(), Land::new(&common::the_hat()));
    for g in rows(&d["ground"]) {
        close("height", &[land.height(g[0], g[1])], &g[2..3], 1e-12);
        close("normal", &land.normal(g[0], g[1]), &g[3..], 1e-12);
    }
    for h in rows(&d["hill"]) { let i = h[0] as usize; close("hill point", &land.hill.p[i], &h[1..4], 1e-12); close("hill normal", &land.hill.n[i], &h[4..], 1e-12); }
    let want = d["headlands"].as_array().unwrap();
    assert_eq!(land.headlands.len(), want.len());
    for (h, w) in land.headlands.iter().zip(want) {
        assert_eq!(h.dist, n(&w["dist"]));
        for (a, b) in h.ridge.iter().zip(rows(&w["ridge"])) { close("ridge", a, &b, 1e-9); }
    }
    let cam = |e, t| Cam::new(e, t, 40.0, 16.0 / 9.0);
    let points = land.scatter(&[cam([6.6, 4.9, 19.4], [0.3, 6.5, -2.0]), cam([5.0, 4.5, 15.6], [0.1, 5.7, -1.6])], 200, 71, 6.0, 34.0);
    assert_eq!(points.len(), rows(&d["scatter"]).len());
    for (a, b) in points.iter().zip(rows(&d["scatter"])) { close("scattered point", a, &b, 1e-9); }
}
#[test]
fn low_sun_at_dusk() {
    let (d, land) = (data(), Land::new(&common::the_hat()));
    close("sun", &land.sky.light, &row(&d["sun"]), 1e-15);
    close("key", &land.sky.key, &row(&d["key"]), 1e-15);
}
#[test]
fn wind_over_time() {
    let (d, wind) = (data(), Wind::new(&common::the_hat()));
    for (i, s) in row(&d["strength"]).iter().enumerate() { close(&format!("strength at {}", i as f64 / 48.0), &[wind.strength(i as f64 / 48.0)], &[*s], 1e-12); }
    // The same waves cross the hill while the breeze is steady. Points far upwind feel the first gust early, so stop before that.
    for a in rows(&d["air"]).iter().filter(|a| a[3] < 2.6) { close("wind at a point", &[wind.at([a[0], a[1], a[2]], a[3])], &a[4..], 1e-9); }
}
#[test]
fn oak_wood_and_leaves() {
    let (d, t) = (data(), oak());
    let o = &d["oak"];
    assert_eq!((t.pos.len(), t.leaves.len()), (n(&o["nodes"]) as usize, n(&o["leafCount"]) as usize), "nodes and leaves");
    close("sizes", &[t.height, t.trunk_h, t.trunk_r, t.spread], &[n(&o["height"]), n(&o["trunkH"]), n(&o["trunkR"]), n(&o["spread"])], 1e-12);
    close("crown", &t.crown, &row(&o["crown"]), 1e-12);
    for w in rows(&o["wood"]) {
        let i = w[0] as usize;
        assert_eq!(if t.parent[i] == u32::MAX { -1.0 } else { t.parent[i] as f64 }, w[1], "parent of {i}");
        close("node", &t.pos[i], &w[2..5], 1e-9);
        close("radius, load, reach", &[t.radius[i], t.load[i], t.reach[i]], &w[5..], 1e-6);
    }
    for w in rows(&o["leaves"]) {
        let l = &t.leaves[w[0] as usize];
        close("leaf", &[&l.p[..], &l.n[..], &[l.node as f64, l.lobe as f64, l.size, l.seed, l.depth]].concat(), &w[1..], 1e-9);
    }
    assert_eq!(t.lobes.len(), rows(&o["lobes"]).len());
    for (l, w) in t.lobes.iter().zip(rows(&o["lobes"])) { close("lobe", &[&l.c[..], &[l.r, l.node as f64]].concat(), &w, 1e-9); }
}
#[test]
fn oak_in_the_breeze() {
    let (d, t, wind) = (data(), oak(), Wind::new(&common::the_hat()));
    for w in d["poses"].as_array().unwrap() {
        let at = n(&w["t"]);
        let p = pose(&t, &wind, at);
        for v in w["nodes"].as_array().unwrap() { close("bent node", &p.nodes[n(&v[0]) as usize], &row(&v[1]), 1e-6); }
        for v in w["leaves"].as_array().unwrap() { close("moved leaf", &p.leaves[n(&v[0]) as usize], &row(&v[1]), 1e-6); }
        for (i, v) in rows(&w["lobes"]).iter().enumerate() { close("lobe", &[&p.lobes[i].c[..], &[p.lobe_wind[i]]].concat(), v, 1e-6); }
    }
}
#[test]
fn flying_leaves() {
    let (d, t, film) = (data(), oak(), common::the_hat());
    let wind = Wind::new(&film);
    for w in d["loose"].as_array().unwrap() {
        let got = loose_leaves(&film, &wind, t.crown, n(&w["t"]));
        let want = rows(&w["leaves"]);
        assert_eq!(got.len(), want.len(), "leaves in the air at {}", w["t"]);
        for (l, v) in got.iter().zip(want) { close("flying leaf", &[&l.p[..], &[l.spin, l.tilt, l.size, l.fade, l.seed as f64]].concat(), &v, 1e-9); }
    }
}
