//! Rules for every kind of ground, and proof that the hill is still the hill.
mod common;
use arveni::model::*;
use common::*;
use g_core::*;
use g_place::*;

/// One number for a list of numbers. A single changed bit changes it.
fn print(all: impl Iterator<Item = f64>) -> u64 { all.fold(0xcbf2_9ce4_8422_2325, |h, x| (h ^ x.to_bits()).wrapping_mul(0x100_0000_01b3)) }

#[test]
fn the_hill_its_grid_and_its_scatter_are_the_same_to_the_last_bit() {
    let cams = [Cam::new([-1.0, 3.6, 13.0], [0.6, 3.4, 0.0], 40.0, 16.0 / 9.0), Cam::new([3.0, 4.4, 6.0], [1.4, 3.9, 0.6], 32.0, 16.0 / 9.0)];
    let all = [0, 11, 23, 999].map(|seed| {
        let land = Land::new(&film(seed, sky(Time::Dusk), 0.3, vec![], vec![]));
        assert_eq!((land.hill.nu, land.hill.nv), (190, 110));
        let grid = print(land.hill.p.iter().chain(&land.hill.n).flatten().copied());
        let between = print((0..400).flat_map(|i| { let (x, z) = (-40.0 + 0.21 * i as f64, 20.0 - 0.1 * i as f64); let n = land.normal(x, z); [land.height(x, z), n[0], n[1], n[2]] }));
        let far = print(land.headlands.iter().flat_map(|h| &h.ridge).flatten().copied());
        let points = print(land.scatter(&cams, 700, 61, 1.8, 40.0).into_iter().flatten());
        [grid, between, far, points]
    });
    // Taken before there was any other ground
    assert_eq!(all, [
        [0x913fefff947e52ac, 0x7c8745103c750361, 0xdf97bc573ad1bd61, 0xc7529c39ac68b037],
        [0xa9f8a9fda5d38db, 0x941eded01d678897, 0xf0494a1be9cdd671, 0xc7529c39ac68b037],
        [0x79d39c51f6c2459e, 0x362d14e479306be1, 0xb627dd80b0505796, 0xc7529c39ac68b037],
        [0xfa007b1922373366, 0x6bc52b1a4878adcf, 0x1dce46b0a595c4fd, 0xc7529c39ac68b037],
    ]);
}

fn on(form: LandForm, of: Cover, seed: u32) -> Film { let mut f = film(seed, sky(Time::Dusk), 0.3, vec![], vec![]); f.place.land = Terrain { form, of, ..Default::default() }; f }
const FORMS: [LandForm; 4] = [LandForm::Hill, LandForm::Flat, LandForm::Dunes, LandForm::Nothing];
/// Everywhere a body or a camera may ever be
fn spots() -> impl Iterator<Item = (f64, f64)> { (0..260).flat_map(|i| (0..130).map(move |j| (-26.0 + 0.2 * i as f64 + 0.013, 14.0 - 0.2 * j as f64 + 0.007))) }

#[test]
fn heights_never_jump_and_only_dunes_have_an_edge() {
    for form in FORMS { for seed in [0, 11, 23] {
        let g = Ground::of(&on(form, Cover::Sand, seed));
        let (mut step, mut bend) = (0.0f64, 0.0f64);
        for (x, z) in spots() { for (dx, dz) in [(1.0, 0.0), (0.0, 1.0)] {
            let at = |k: f64| g.height(x + dx * k, z + dz * k);
            step = step.max((at(0.01) - at(0.0)).abs() / 0.01);
            bend = bend.max((at(0.1) + at(-0.1) - 2.0 * at(0.0)).abs() / 0.1);
        } }
        println!("{form:?} {seed}: steepest {step:.2}, sharpest bend {bend:.2}");
        assert!(step < if form == LandForm::Dunes { 1.0 } else { 1.6 }, "{form:?} {seed}: a wall, {step:.2}");
        if form == LandForm::Dunes { assert!(bend > 0.5, "{seed}: a dune without an edge, {bend:.2}"); } else { assert!(bend < 0.3, "{form:?} {seed}: an edge, {bend:.2}"); }
    } }
}

#[test]
fn the_grid_of_a_dune_follows_its_edges_and_lies_on_the_ground() {
    for seed in [0, 5, 11, 23, 999] {
        let film = on(LandForm::Dunes, Cover::Sand, seed);
        let land = Land::new(&film);
        let hill = &land.hill;
        // In the middle of each cell the flat triangles and the true ground are close, even along the edges
        let (mut worst, mut far) = (0.0f64, [0.0; 2]);
        for j in 0..hill.nv - 1 { for i in 0..hill.nu - 1 {
            let q = [0, 1, hill.nu, hill.nu + 1].map(|k| hill.p[j * hill.nu + i + k]);
            let m = mix3(mix3(q[0], q[1], 0.5), mix3(q[2], q[3], 0.5), 0.5);
            if m[0].abs() > 24.0 || !(-22.0..14.0).contains(&m[2]) { continue; }
            let off = (m[1] - land.height(m[0], m[2])).abs();
            if off > worst { (worst, far) = (off, [m[0], m[2]]); }
        } }
        println!("{seed}: {worst:.3} m off at {far:.1?}");
        assert!(worst < 0.05, "{seed}: the grid is {worst:.3} m off the ground at {far:.1?}");
        assert!(hill.n.iter().all(|n| (len(*n) - 1.0).abs() < 1e-6 && n[1] > 0.0), "{seed}: a normal points down");
    }
}

#[test]
fn the_steep_side_of_a_dune_is_steep_and_firm_places_are_not() {
    let g = Ground::of(&on(LandForm::Dunes, Cover::Sand, 11));
    let slope = |x: f64, z: f64| (g.height(x + 0.05, z) - g.height(x - 0.05, z)).hypot(g.height(x, z + 0.05) - g.height(x, z - 0.05)) / 0.1;
    let (firm, rest): (Vec<_>, Vec<_>) = spots().partition(|(x, z)| g.firm(*x, *z, 0.5));
    let steepest = |v: &[(f64, f64)]| v.iter().map(|&(x, z)| (slope(x, z), x, z)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    println!("firm {:.2?} steep {:.2?}, {} of {} places", steepest(&firm), steepest(&rest), firm.len(), firm.len() + rest.len());
    assert!(steepest(&firm).0 < 0.32 && steepest(&rest).0 > 0.5);
    // The middle of the stage is firm ground, whatever the seed
    for seed in 0..60 { let g = Ground::of(&on(LandForm::Dunes, Cover::Sand, seed)); for x in 0..11 { for z in 0..8 { let (x, z) = (-5.5 + x as f64, -2.0 + z as f64 * 0.8); assert!(g.firm(x, z, 0.4), "{seed}: {x:.1} {z:.1}"); } } }
}

#[test]
fn feet_sink_into_snow_and_nowhere_else() {
    for form in FORMS { for of in [Cover::Grass, Cover::Sand, Cover::Snow] {
        let g = Ground::of(&on(form, of, 3));
        let deep = g.height(1.0, 1.4) - g.footing(1.0, 1.4);
        assert!((deep - if of == Cover::Snow && form != LandForm::Nothing { 0.04 } else { 0.0 }).abs() < 1e-12, "{form:?} {of:?}: {deep}");
    } }
}

#[test]
fn far_land_is_low_on_a_plain_and_gone_in_thick_fog_or_nothing() {
    let tall = |form, fog| { let mut f = on(form, Cover::Sand, 11); f.place.fog = fog; let l = Land::new(&f); (l.headlands.len(), l.headlands.iter().flat_map(|h| &h.ridge).map(|p| p[1]).fold(0.0, f64::max)) };
    let hill = tall(LandForm::Hill, 0.0);
    assert!(hill.0 == 3 && tall(LandForm::Flat, 0.0).0 == 3 && tall(LandForm::Flat, 0.0).1 < 0.6 * hill.1);
    for form in FORMS { assert_eq!(tall(form, 0.7).0, 0, "{form:?}"); }
    assert_eq!(tall(LandForm::Nothing, 0.0).0, 0);
}

#[test]
fn light_from_behind_is_low_and_opposite_and_a_long_shot_on_a_plain_lowers_it() {
    let height = |f: &Film| Land::new(f).sky.light[1].asin();
    for time in [Time::Dawn, Time::Day, Time::Dusk, Time::Night] { for form in FORMS[..3].iter().copied() {
        let mut f = on(form, Cover::Sand, 11);
        f.place.sky = sky(time);
        let usual = height(&f);
        f.place.sky.behind = true;
        let s = Land::new(&f).sky;
        assert!(s.behind && (s.light[1].asin() - 0.1).abs() < 1e-9 && s.light[2] < -0.9 && s.key[2] < 0.0, "{time:?} {form:?}: {:?} {:?}", s.light, s.key);
        // The camera of a long shot has to look up at the light, and from level ground it cannot get any lower
        let mut long = shot(0.0, 3.0, vec![]);
        long.camera.frame = Frame::Long;
        f.shots.push(long);
        for behind in [true, false] {
            f.place.sky.behind = behind;
            let now = height(&f);
            if form == LandForm::Hill { assert!((now - if behind { 0.1 } else { usual }).abs() < 1e-9, "{time:?} on a hill: {now}"); }
            else { assert!((now - 0.062).abs() < 1e-9, "{time:?} {form:?}: {now}"); }
        }
    } }
}
