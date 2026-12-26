//! What must hold for every film, whatever its seed.
mod common;
use arveni::model::*;
use common::*;
use g_core::*;
use g_place::*;
use rayon::prelude::*;

fn windy(breeze: f64, shots: Vec<Shot>) -> Wind { Wind::new(&film(1, sky(Time::Day), breeze, vec![], shots)) }
fn gust(power: f64, dur: f64) -> Act { Act::Gust { power, dur } }
fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-9 }

#[test]
fn breeze_lasts_and_gusts_pass() {
    let w = windy(0.3, vec![shot(0.0, 10.0, vec![event(2.0, gust(0.9, 2.0)), event(7.0, Act::Breeze { power: 0.6 })]), shot(10.0, 10.0, vec![]), shot(20.0, 5.0, vec![event(0.0, Act::Breeze { power: 0.05 })])]);
    for (t, s) in [(1.9, 0.3), (3.0, 0.9), (5.5, 0.3), (9.0, 0.6), (19.9, 0.6), (20.0, 0.05), (25.0, 0.05)] { assert!(near(w.strength(t), s), "at {t}: {}", w.strength(t)); }
}
#[test]
fn calm_stops_a_gust() {
    // In the middle of a shot it dies down, on a cut it is simply over
    let w = windy(0.3, vec![shot(0.0, 6.0, vec![event(0.0, gust(0.8, 6.0)), event(3.0, Act::Breeze { power: 0.05 })]), shot(6.0, 4.0, vec![event(1.0, gust(1.0, 3.0))]), shot(10.0, 4.0, vec![event(0.0, Act::Breeze { power: 0.05 })])]);
    assert!(near(w.strength(0.0), 0.8) && near(w.strength(2.8), 0.8));
    assert!(w.strength(3.4) > 0.3 && near(w.strength(4.5), 0.05), "{} {}", w.strength(3.4), w.strength(4.5));
    assert!(near(w.strength(9.8), 1.0) && near(w.strength(10.0), 0.05));
    // A gust and a breeze asked for together both count
    let w = windy(0.3, vec![shot(0.0, 9.0, vec![event(2.0, gust(0.8, 2.0)), event(2.0, Act::Breeze { power: 0.1 })])]);
    assert!(near(w.strength(3.5), 0.8) && near(w.strength(6.0), 0.1));
}
#[test]
fn wind_is_smooth_even_late_in_a_long_film() {
    let w = windy(0.2, vec![shot(0.0, 600.0, vec![event(590.0, gust(1.0, 4.0))])]);
    let (p, dt) = ([3.0, 5.0, -2.0], 1.0 / 240.0);
    for i in 0..4000 {
        let t = 585.0 + i as f64 * dt;
        assert!((w.strength(t + dt) - w.strength(t)).abs() < 0.02, "strength jumps at {t}");
        assert!((w.at(p, t + dt) - w.at(p, t)).abs() < 0.04, "wind at a point jumps at {t}");
    }
    // The gust reaches the upwind side first
    let first = |x: f64| (0..4000).map(|i| 588.0 + i as f64 * dt).find(|&t| w.at([x, 0.5, 0.0], t) > 0.45).unwrap_or(1e9);
    assert!(first(12.0) + 0.4 < first(-12.0), "right {} left {}", first(12.0), first(-12.0));
}

/// Check one seed under every kind of sky. Returns the fewest stars any wide shot shows, for few and for many.
fn composed(seed: u32) -> [usize; 2] {
    let mut fewest = [usize::MAX; 2];
    for time in [Time::Dawn, Time::Day, Time::Dusk, Time::Night] { for low in [true, false] { for moon in [Moon::Full, Moon::Crescent] { for much in [Amount::None, Amount::Few, Amount::Many] { for behind in [false, true] {
        if (time == Time::Night && low) || (time != Time::Night && moon == Moon::Crescent) { continue; } // these change nothing
        let s = Land::new(&film(seed, Sky { time, low, moon, clouds: much, stars: much, behind }, 0.3, vec![], vec![])).sky;
        let at = format!("seed {seed}, {time:?}, low {low}, {moon:?}, {much:?}, behind {behind}");
        assert!((len(s.light) - 1.0).abs() < 1e-9 && (len(s.key) - 1.0).abs() < 1e-9);
        // Beyond the scene, above the horizon, from the left: never behind the viewer
        assert!(s.light[2] < -0.2 && s.light[1] > 0.0 && s.light[0] < 0.0 && s.key[2] < 0.45, "{at}: light {:?} key {:?}", s.light, s.key);
        let (az, el) = (s.light[0].atan2(-s.light[2]), s.light[1].asin());
        match much { Amount::None => assert!(s.clouds.is_empty() && s.stars.is_empty(), "{at}"), Amount::Few => assert!((4..=6).contains(&s.clouds.len()), "{at}: {} clouds", s.clouds.len()), _ => assert!((8..=12).contains(&s.clouds.len()), "{at}: {} clouds", s.clouds.len()) }
        for c in &s.clouds {
            let title = c.az + c.w > -0.9 && c.az - c.w < -0.32 && c.el + c.h > 0.19 && c.el - c.h < 0.36;
            assert!(!title, "{at}: cloud behind the title {c:?}");
            assert!(((c.az - az) / c.w).hypot((c.el - el) / c.h) > 1.0, "{at}: cloud over the light {c:?}");
        }
        if time == Time::Night && much != Amount::None {
            let seen = s.stars.iter().filter(|s| s.az > -0.86 && s.az < 0.29 && s.el < 0.38).count();
            let k = (much == Amount::Many) as usize; fewest[k] = fewest[k].min(seen);
            assert!(seen >= if much == Amount::Few { 12 } else { 120 }, "{at}: only {seen} stars in the wide shot");
            assert!(s.stars.iter().all(|s| s.size > 0.0 && s.size <= 1.0) && s.stars.windows(2).all(|w| w[0].size >= w[1].size), "{at}");
            assert!(s.stars[0].size > 0.6 && s.stars.iter().all(|s| (s.az - az).hypot(s.el - el) > 0.09), "{at}");
        } else { assert!(s.stars.is_empty(), "{at}"); }
    } } } } }
    fewest
}
#[test]
fn skies_are_composed() {
    let fewest = (0..150).into_par_iter().map(composed).reduce(|| [usize::MAX; 2], |a, b| [a[0].min(b[0]), a[1].min(b[1])]);
    println!("the emptiest wide shots show {} stars for few and {} for many", fewest[0], fewest[1]);
}

fn one(species: Species, age: f64, seed: u32) -> Tree { let f = film(seed, sky(Time::Dusk), 0.3, vec![tree("t", species, age)], vec![]); grow(&f, &f.place.things[0], [2.0, 3.0, -1.0]) }
#[test]
fn trees_are_sound() {
    for species in [Species::Oak, Species::Pine, Species::Birch] { for seed in [0, 11, 23, 999_999] {
        let mut last = (0.0, 0.0);
        for age in [10.0, 20.0, 40.0, 60.0, 61.0, 100.0, 150.0, 200.0] {
            let t = one(species, age, seed);
            let at = format!("{species:?}, seed {seed}, {age} years");
            assert!(t.height > last.0 && t.trunk_r > last.1, "{at}: trees only get bigger");
            last = (t.height, t.trunk_r);
            let n = t.pos.len();
            assert!(n > 100 && n < 10000 && t.leaves.len() > 400 && t.leaves.len() < 34000, "{at}: {n} nodes, {} leaves", t.leaves.len());
            assert!([t.parent.len(), t.radius.len(), t.load.len(), t.reach.len(), t.flex.len()] == [n; 5]);
            assert!(t.parent[0] == u32::MAX && t.pos[0][1] < 3.0 && t.flex[0] == 0.0, "{at}");
            for i in 1..n {
                let p = t.parent[i] as usize;
                assert!(p < i && t.radius[i] > 0.0 && t.radius[i] <= t.trunk_r + 0.02 && t.reach[i] > t.reach[p] && t.load[i] >= 1.0 && t.load[p] >= t.load[i], "{at}: node {i}");
                assert!((t.flex[i] - t.flex[p]).abs() < 0.12 && (0.0..1.6).contains(&t.flex[i]), "{at}: node {i} would tear off, flex {} after {}", t.flex[i], t.flex[p]);
                assert!(len(sub(t.pos[i], t.pos[p])) < 0.45, "{at}: node {i} is far from its parent");
            }
            assert!((2..=40).contains(&t.lobes.len()), "{at}: {} lobes", t.lobes.len());
            for (i, l) in t.lobes.iter().enumerate() { assert!(l.index == i && l.r > 0.1 && (l.node as usize) < n && len(sub(t.pos[l.node as usize], l.c)) < l.r * 1.6, "{at}: {l:?}"); }
            for l in &t.leaves {
                assert!((l.node as usize) < n && (l.lobe as usize) < t.lobes.len() && (0.0..=1.0).contains(&l.depth) && (len(l.n) - 1.0).abs() < 1e-6 && l.size > 0.05, "{at}: {l:?}");
                assert!(len(sub(l.p, t.pos[l.node as usize])) < 0.6 && l.p[1] > 2.9, "{at}: {l:?}");
            }
            let deep = t.leaves.iter().filter(|l| l.depth > 0.5).count() as f64 / t.leaves.len() as f64;
            assert!((0.03..0.75).contains(&deep), "{at}: {deep} of the leaves are deep inside");
        }
    } }
}
/// How much wider than the stem the looks draw its foot at most
fn flare(s: Species) -> f64 { match s { Species::Oak => 2.19, Species::Pine => 1.77, Species::Birch => 1.59 } }
#[test]
fn roots_go_into_the_ground_everywhere() {
    let ages = [10.0, 16.0, 25.0, 40.0, 60.0, 61.0, 80.0, 120.0, 160.0, 200.0];
    let jobs: Vec<_> = [Species::Oak, Species::Pine, Species::Birch].into_iter().flat_map(|s| ages.into_iter().flat_map(move |a| [0, 11, 41, 999, 123_456].map(|seed| (s, a, seed)))).collect();
    let least = jobs.par_iter().map(|&(species, age, seed)| {
        let f = film(seed, sky(Time::Dusk), 0.3, vec![tree("t", species, age)], vec![]);
        let lands = [LandForm::Hill, LandForm::Flat, LandForm::Dunes].map(|form| { let mut f = f.clone(); f.place.land.form = form; let land = Land::new(&f); (f, land) });
        let anywhere = grow(&f, &f.place.things[0], [0.0; 3]); // the world plants it later
        let mut least = f64::MAX;
        for (f, land) in &lands { for i in 0..=49 { for j in 0..=9 {
            let (x, z) = (-25.0 + i as f64, -9.0 + 2.0 * j as f64);
            if !land.ground.firm(x, z, 0.0) { continue; }
            let base = [x, land.height(x, z), z];
            let there = (i % 7 == 0 && j % 3 == 0).then(|| grow(f, &f.place.things[0], base)); // knows its place
            for (t, by) in [(Some(&anywhere), base), (there.as_ref(), [0.0; 3])] {
                let Some(t) = t else { continue };
                // The open end of the wood: a ring around node 0 that faces halfway between up and the way the stem goes
                let axis = norm(add([0.0, 1.0, 0.0], norm(sub(t.pos[1], t.pos[0]))));
                let a = norm(cross(axis, [0.0, 0.0, 1.0]));
                let b = cross(axis, a);
                for k in 0..16 {
                    let (s, c) = (k as f64 / 16.0 * TAU).sin_cos();
                    let p = add(add(t.pos[0], by), mul(add(mul(a, c), mul(b, s)), t.radius[0] * flare(species)));
                    least = least.min(land.height(p[0], p[2]) - p[1]);
                }
            }
        } } }
        assert!(least > 0.03, "{species:?}, seed {seed}, {age} years: its open end is {least:.2} m under the ground");
        // A foot this wide may not lean, or the roots on one side would stand in the air
        let up = norm(sub(anywhere.pos[2], anywhere.pos[1]))[1].acos();
        assert!(up.sin() * anywhere.radius[0] * flare(species) < 0.12, "{species:?}, seed {seed}, {age} years: leans {up:.2} where it meets the ground");
        least
    }).reduce(|| f64::MAX, f64::min);
    println!("the open end of every tree is at least {least:.2} m under the ground");
}
#[test]
fn wood_has_no_open_ends_and_no_kinks() {
    // An oak of about 60 years is the prototype's, which hides both in its leaves
    let mut worst = 0.0f64;
    for (species, age) in [10.0, 40.0, 80.0, 120.0, 200.0].into_iter().flat_map(|a| [Species::Oak, Species::Pine, Species::Birch].map(|s| (s, a))) { for seed in [0, 7, 11, 23, 41, 77] {
        let t = one(species, age, seed);
        let (n, at) = (t.pos.len(), format!("{species:?}, seed {seed}, {age} years"));
        let mut heir = vec![0; n];
        for i in 1..n { let p = t.parent[i] as usize; if heir[p] == 0 || t.load[i] > t.load[heir[p]] { heir[p] = i; } }
        // The looks swell a branch near the fork it grows from. That must be over before it ends.
        let (mut width, mut fork) = (t.radius.clone(), vec![(1e9, 0.0); n]);
        for i in 1..n {
            let p = t.parent[i] as usize;
            let step = t.reach[i] - t.reach[p];
            fork[i] = if heir[p] == i { (fork[p].0 + step, fork[p].1) } else { (step, width[p]) };
            let (d, thick): (f64, f64) = fork[i];
            if thick > 0.0 { width[i] += (thick * 0.88 - width[i]).max(0.0) * (-d / (thick * 1.25)).exp(); }
            assert!(heir[i] != 0 || width[i] < 0.025, "{at}: a branch ends in a pipe {:.2} m wide at {:.1?}", width[i], t.pos[i]);
            if p == 0 || t.radius[i] < 0.3 { continue; }
            // How many joints the bark on the inside of a bend folds back over. A sound limb bends over several joints.
            let turn = dot(norm(sub(t.pos[i], t.pos[p])), norm(sub(t.pos[p], t.pos[t.parent[p] as usize]))).clamp(-1.0, 1.0).acos();
            let fold = t.radius[i] * turn.min(1.4).tan() / 0.27;
            worst = worst.max(fold);
            assert!(fold < 2.1, "{at}: wood {:.2} m thick turns by {turn:.2} at {:.1?} and folds its bark over {fold:.1} joints", t.radius[i], sub(t.pos[p], t.base));
        }
    } }
    println!("the worst fold is {worst:.2}");
}
#[test]
fn no_two_trees_are_the_same() {
    for species in [Species::Oak, Species::Pine, Species::Birch] {
        let f = film(5, sky(Time::Day), 0.3, vec![tree("a", species, 50.0), tree("b", species, 50.0)], vec![]);
        let [a, b, again] = [0, 1, 0].map(|i| grow(&f, &f.place.things[i], [0.0; 3]));
        assert!(a.pos == again.pos && a.leaves.iter().zip(&again.leaves).all(|(a, b)| a.p == b.p && a.n == b.n));
        assert!(a.pos.iter().zip(&b.pos).skip(30).filter(|(a, b)| len(sub(**a, **b)) < 0.05).count() < a.pos.len() / 20, "{species:?} grew twice");
    }
}
#[test]
fn same_pose_on_any_number_of_threads_and_fast() {
    let f = the_hat();
    let wind = Wind::new(&f);
    for species in [Species::Oak, Species::Pine, Species::Birch] {
        let t = one(species, 60.0, 11);
        let on = |n: usize| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| pose(&t, &wind, 7.3));
        let (a, b) = (on(1), on(7));
        assert!(a.nodes == b.nodes && a.leaves == b.leaves && a.lobe_wind == b.lobe_wind);
        for threads in [1, rayon::current_num_threads()] {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            let mut ms: Vec<f64> = pool.install(|| (0..60).map(|i| { let s = std::time::Instant::now(); std::hint::black_box(pose(&t, &wind, i as f64 / 24.0 * 7.0)); s.elapsed().as_secs_f64() * 1e3 }).collect());
            ms.sort_by(f64::total_cmp);
            println!("{species:?}: {} nodes and {} leaves posed in {:.2} ms, slowest {:.2} ms, on {threads} threads", t.pos.len(), t.leaves.len(), ms[30], ms[59]);
        }
    }
}
#[test]
fn leaves_fly_only_when_it_gusts_and_only_from_trees() {
    let shots = || vec![shot(0.0, 9.0, vec![event(2.0, gust(0.9, 3.0))])];
    let count = |things: Vec<Thing>, t: f64| { let f = film(3, sky(Time::Day), 0.2, things, shots()); loose_leaves(&f, &Wind::new(&f), [0.0, 6.0, 0.0], t).len() };
    assert_eq!(count(vec![tree("t", Species::Birch, 40.0)], 1.5), 0);
    assert!(count(vec![tree("t", Species::Birch, 40.0)], 4.5) > 40);
    assert!((5..=22).contains(&count(vec![tree("t", Species::Pine, 40.0)], 4.5)));
    assert_eq!(count(vec![], 4.5), 0);
}
#[test]
fn odd_input_never_breaks_it() {
    let land = Land::new(&the_hat());
    assert!(land.scatter(&[], 50, 1, 1.0, 30.0).is_empty());
    let up = Cam::new([500.0, 1.0, 500.0], [500.0, 2.0, 490.0], 40.0, 1.0);
    assert!(land.scatter(&[up], 50, 1, 1.0, 30.0).is_empty()); // sees no ground at all
    let w = windy(0.3, vec![]);
    assert!(w.at([0.0; 3], -5.0).is_finite() && w.at([0.0; 3], 1e6).is_finite());
    let hat = Thing { name: "hat".into(), kind: Kind::Made { make: "x".into() }, at: None, mark: arveni::model::Mark::default() };
    assert!(!grow(&the_hat(), &hat, [0.0; 3]).pos.is_empty());
    for age in [-5.0, 0.0, 1e9] { assert!(one(Species::Birch, age, 1).height.is_finite()); }
}
#[test]
fn both_films_grow() {
    let (hat, by_hand) = (read("the-hat"), the_hat());
    let (a, b) = (Wind::new(&hat), Wind::new(&by_hand));
    for i in 0..1800 { assert_eq!(a.strength(i as f64 / 100.0), b.strength(i as f64 / 100.0)); }
    assert!(grow(&hat, &hat.place.things[0], [0.0; 3]).pos == grow(&by_hand, &by_hand.place.things[0], [0.0; 3]).pos);
    let gift = read("the-gift");
    let (land, wind) = (Land::new(&gift), Wind::new(&gift));
    let birch = grow(&gift, gift.thing("birch").unwrap(), [2.6, land.height(2.6, -1.5), -1.5]);
    assert!(birch.species == Species::Birch && !land.sky.stars.is_empty() && land.headlands.len() == 2);
    assert!(near(wind.strength(3.0), 0.15) && near(wind.strength(19.0), 0.3));
}
