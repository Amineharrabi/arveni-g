//! Every script in the project, and two that ask for everything at once, drawn small.
use crate::LOOK;
use crate::body::jointed;
use crate::paints::Paints;
use crate::place::{shore, Scene};
use crate::stack::Stack;
use crate::title::{sights, Words};
use crate::view::{Plan, View};
use arveni::model::{Species, Time};
use g_core::*;
use g_render::gpu::Gpu;
use g_world::World;
use std::path::Path;

fn scripts() -> Vec<(String, World)> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = ["tests", "../../../language/tests/good", "../../../films", "../../../films/first-authors"].iter()
        .filter_map(|d| std::fs::read_dir(here.join(d)).ok()).flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "arv")).collect();
    files.sort();
    files.iter().filter_map(|p| {
        // Films in the works may not read yet. That is for their authors to see.
        let film = arveni::read(&std::fs::read_to_string(p).ok()?).ok()?;
        Some((p.file_stem()?.to_string_lossy().into_owned(), g_world::build(film, LOOK.motion)))
    }).collect()
}
/// Three moments of every shot, the last one just before the cut
fn moments(w: &World) -> Vec<f64> { w.film().shots.iter().flat_map(|s| [0.15, 0.6, 0.97].map(|k| s.start + s.dur * k)).collect() }

#[test]
fn a_plan_is_the_same_from_any_moment_and_leaves_no_bare_hill() {
    for (name, world) in scripts() {
        let (w, h) = if world.film().size[0] < world.film().size[1] { (540.0, 960.0) } else { (960.0, 540.0) };
        for s in &world.film().shots {
            let [a, b] = [0.1, 0.9].map(|k| Plan::new(&world, &world.at(s.start + s.dur * k), w, h));
            assert_eq!(format!("{:?}{:?}", a.rows, a.focus), format!("{:?}{:?}", b.rows, b.focus), "{name}: the strips depend on the moment drawn first");
            assert_eq!((&a.cast, &a.under, &a.rest), (&b.cast, &b.under, &b.rest), "{name}");
            assert!(a.rows.windows(2).all(|r| r[0].d > r[1].d) && a.rows.iter().all(|r| r.d.is_finite() && r.tall > 0.0 && r.wide > 0.0), "{name}: {:?}", a.rows);
            if world.film().place.page.is_some() { continue; }
            // Wherever the camera goes, the ground in the picture is cut into strips with grass on them
            for t in [0.0, 0.5, 0.99] {
                let v = View::new(world.at(s.start + s.dur * t).cam, w, h);
                let mut y: Vec<(f64, bool)> = a.rows.iter().filter(|r| r.d - a.along(v.cam.eye) > 0.5).map(|r| (v.at(a.ground(&world, r.d, a.beside(v.cam.eye)))[1], r.plain)).filter(|y| y.0.is_finite()).collect();
                let top = y.iter().map(|y| y.0).fold(h, f64::min);
                assert!(h - top < 0.2 * h || y.iter().any(|y| !y.1 && y.0 < h), "{name} at {:.2}: no grass on {:.0} lines of ground", s.start + s.dur * t, h - top);
                y.push((h, false));
                for p in y.windows(2) { assert!(p[1].0.min(h) - p[0].0.max(0.0) < 0.42 * h, "{name} at {:.2}: a bare strip from {:.0} to {:.0} of {h}", s.start + s.dur * t, p[0].0, p[1].0); }
            }
        }
    }
}

#[test]
fn every_script_draws_and_draws_the_same_again() {
    let (wide, tall) = match (Gpu::open(480, 270), Gpu::open(270, 480)) { (Ok(a), Ok(b)) => (a, b), (Err(e), _) | (_, Err(e)) => { eprintln!("nothing drawn: {e}"); return; } };
    for (name, world) in scripts() {
        let gpu = if world.film().size[0] < world.film().size[1] { &tall } else { &wide };
        let times = moments(&world);
        let draw = |order: Vec<usize>| {
            let mut look = LOOK.start(gpu, &world).unwrap();
            let mut out = vec![Vec::new(); times.len()];
            for i in order {
                look.draw(&world.at(times[i]), (times[i] * 8.0) as u32).unwrap_or_else(|e| panic!("{name} at {:.2}: {e}", times[i]));
                out[i] = gpu.read(look.output()).unwrap();
            }
            out
        };
        let (once, back) = (draw((0..times.len()).collect()), draw((0..times.len()).rev().collect()));
        for (i, (a, b)) in once.iter().zip(&back).enumerate() {
            assert!(a == b, "{name} at {:.2}: two drawings of one moment differ", times[i]);
            let mean = a.chunks(4).map(|p| p[1] as f64).sum::<f64>() / (a.len() / 4) as f64;
            let spread = a.chunks(4).map(|p| (p[1] as f64 - mean).powi(2)).sum::<f64>() / (a.len() / 4) as f64;
            let bare = world.film().place.page.is_some(); // a page may well be empty
            assert!(bare || spread.sqrt() > 8.0, "{name} at {:.2}: the picture is empty", times[i]);
        }
    }
}

#[test]
fn every_trunk_ends_in_the_grass_in_front_of_it() {
    let mut seen = [0; 3];
    for (name, world) in scripts() {
        let (w, h) = if world.film().size[0] < world.film().size[1] { (540, 960) } else { (960, 540) };
        let paints = Paints::of(world.sky().time);
        for s in &world.film().shots {
            let plan = Plan::new(&world, &world.at(s.start), w as f64, h as f64);
            for k in [0.0, 0.5, 0.99] {
                let state = world.at(s.start + s.dur * k);
                let scene = Scene { stage: &world, paints: &paints, view: View::new(state.cam, w as f64, h as f64), plan: &plan, state: &state, shadows: &[] };
                for (i, tree) in world.trees().iter().enumerate() {
                    let foot = scene.view.px(tree.base);
                    let (unit, r) = (scene.view.unit(foot[2]), tree.trunk_r);
                    let (x, near) = (plan.beside(tree.base), plan.along(tree.base) - 1.4 * r);
                    // Only what stands well in front of the camera, with its foot in the picture and the hill not in the way
                    let on = foot[0] > 0.0 && foot[0] < w as f64 && foot[1] > 0.0 && foot[1] < h as f64 && near - plan.along(state.cam.eye) > 1.0;
                    if !on || plan.rows.first().is_none_or(|r| r.d < plan.along(tree.base)) { continue; }
                    let mut st = Stack::new(w, h);
                    scene.tree(&mut st, i);
                    let seed = i as i64 * 1000;
                    // A strip of hill may have the same seed, but it has no relief
                    let sheet = |n: i64| st.sheets.iter().position(|q| q.cut.seed == seed + n && !q.ghost && q.cut.relief == 6.0).map(|k| (k, &st.v[st.sheets[k].first as usize..][..st.sheets[k].count as usize]));
                    let place = format!("{name} at {:.2}, tree {i}", state.t);
                    let (Some((wood, trunk)), Some((grass, blades)), Some((_, more))) = (sheet(180), sheet(191), sheet(192)) else { panic!("{place}: no grass before the trunk") };
                    assert!(grass > wood, "{place}: the grass is behind the trunk");
                    // No wood comes out below the paper that hides its end, however the ground slopes, and blades reach up before it
                    let deep = trunk.iter().map(|p| { let side = (p.at[0] as f64 - foot[0]) / unit; p.at[1] as f64 - scene.view.at(plan.ground(&world, near, x + side))[1] }).fold(f64::MIN, f64::max);
                    assert!(deep < (0.07 + 0.1 * r) * unit + 2.0, "{place}: the trunk goes on {deep:.1} pixels below the grass, {unit:.0} to a meter");
                    let low = trunk.iter().filter(|p| (p.at[0] as f64 - foot[0]).abs() < r * unit).map(|p| p.at[1] as f64).fold(0.0, f64::max);
                    let tip = blades.iter().chain(more).filter(|p| (p.at[0] as f64 - foot[0]).abs() < r * unit).map(|p| p.at[1] as f64).fold(f64::MAX, f64::min);
                    assert!(tip < low - 0.04 * unit, "{place}: no blade covers the end of the trunk, {tip:.1} and {low:.1}");
                    seen[tree.species as usize] += 1;
                }
            }
        }
    }
    assert!(seen.iter().all(|n| *n > 0), "a kind of tree was never seen: {seen:?}");
}

#[test]
fn a_sheet_of_sky_never_ends_inside_the_picture() {
    for up in [0.0, 0.2, 0.4, 0.7] { for fov in [34.0, 50.0, 60.0, 70.0] {
        let v = View::new(Cam::new([0.0; 3], [0.3, up, -1.0], fov, 16.0 / 9.0), 960.0, 540.0);
        for el in [0.05, 0.2, 0.4, 0.6] {
            let line = v.sweep(0.012, |_| el);
            for p in [line[0], line[line.len() - 1]] { assert!(p[0] < 0.0 || p[0] > v.w || p[1] < 0.0 || p[1] > v.h, "a sheet {el} up ends at {p:.0?} for a lens of {fov} degrees that looks {up} up"); }
        }
    } }
}

#[test]
fn far_land_never_thins_out_to_a_line() {
    let az = |p: V3| p[0].atan2(-p[2]);
    let mut old = 0.0f64;
    for (name, world) in scripts() { for (i, land) in world.headlands().iter().enumerate() {
        // How long the land goes on, in radians, while it stands so low above the sea that only its edge can be seen
        let thin = |line: &[V3]| line.windows(2).filter(|p| { let y = 0.5 * (p[0][1] + p[1][1]) - world.level(); y > 0.0 && y < 0.018 * land.dist }).map(|p| (az(p[1]) - az(p[0])).abs()).sum::<f64>();
        let now: Vec<V3> = shore(land, world.level()).iter().map(|p| p.0).collect();
        assert!(thin(&now) < 0.05, "{name}: headland {i} is a line for {:.3}", thin(&now));
        assert!(now.windows(2).all(|p| az(p[0]) <= az(p[1]) + 1e-9), "{name}: headland {i} turns back");
        old = old.max(thin(&land.ridge));
    } }
    assert!(old > 0.1, "the ridges as they grow never thin out, so this proves nothing: {old:.3}");
}

#[test]
fn a_fastener_holds_arms_and_never_a_neck() {
    let (_, world) = scripts().into_iter().find(|s| s.0 == "hush").expect("tests/hush.arv");
    let pinned = |i: u8| jointed(world.film(), "hal", Piece::Made(i));
    assert_eq!([1, 4, 5, 6].map(pinned), [false, false, true, true], "neck, beak, wings, legs");
}

#[test]
fn a_skin_in_the_color_of_a_pine_can_be_told_from_it() {
    let gray = |c: V3| dot(c, [0.3, 0.59, 0.11]);
    for time in [Time::Dawn, Time::Day, Time::Dusk, Time::Night] { for (name, _) in &arveni::words::words().colors.0 {
        let Some(skin) = arveni::words::color(name) else { continue };
        let mut paints = Paints::of(time);
        // The middle of the boughs, and how far a skin is from it in light
        let away = |p: &Paints| (gray(p.lit(p.moonlit(1, skin))) - gray(p.leaves(Species::Pine)[3])).abs();
        let was = away(&paints);
        paints.make_room(&[(1, skin)]);
        let (now, lost) = (away(&paints), paints.alike(1));
        assert!(now >= was - 1e-9, "{name} at {time:?}: {was:.3} became {now:.3}");
        assert!(now > 0.24 * lost, "{name} at {time:?} is {lost:.2} lost, and only {now:.3} away");
        if name == "teal" && time == Time::Night { assert!(lost > 0.9 && now > 1.7 * was, "teal at night: {was:.3} became {now:.3}"); }
    } }
}

#[test]
fn long_titles_break_into_lines_and_short_ones_stay() {
    let mut long = 0;
    for (name, world) in scripts() { for (i, s) in world.film().shots.iter().enumerate() {
        let Some((state, title)) = (0..60).map(|k| world.at(s.start + s.dur * k as f64 / 60.0)).find_map(|s| s.title.clone().map(|t| (s, t))) else { continue };
        let words = Words::new(&world, &state, &title);
        let set = &words.set;
        let line = g_render::text::line(&title.text, g_render::text::Voice::Heavy);
        let em = 1.16 * line.fit(&title, 1.16);
        let place = format!("{name}, shot {i}, {:?}", title.text);
        if line.width < 10.0 {
            assert!(set.em == em && set.mid == [0.0; 2] && set.depth == title.depth && set.at.iter().all(|p| p[1] == 0.0), "{place}: a short title was moved");
            continue;
        }
        let rows = { let mut y: Vec<i64> = set.at.iter().map(|p| (p[1] * 1000.0).round() as i64).collect(); y.sort(); y.dedup(); y.len() };
        // Where there is room beside the tree, the letters grow. Between three trees they only must not shrink.
        if title.text.len() > 60 { long += 1; assert!(rows > 1 && set.em > if name == "title" { 1.15 } else { 1.0 } * em, "{place}: {rows} lines, {:.3} instead of {:.3}", set.em * title.height, em * title.height); }
        // It stays in the picture, and it hides nothing but leaves
        let far = Title { depth: set.depth, ..title.clone() };
        for sight in sights(&world, &state, &title) {
            for (p, l) in set.at.iter().zip(&line.letters).filter(|q| !q.1.glyph.outline.is_empty()) {
                let half = l.glyph.advance / 2.0;
                for side in [-half, half] {
                    let q = sight.cam.project(far.place(set.mid[0] + (p[0] + side) * set.em, set.mid[1] + p[1] * set.em));
                    assert!(q[0].abs() < 1.0 && q[1].abs() < 1.0, "{place}: {:?} is outside at {:.2} {:.2}", l.glyph.ch, q[0], q[1]);
                    if set.depth < 40.0 { continue; }
                    assert!(q[1] > sight.floor, "{place}: a letter below the sky");
                    assert!(sight.things.iter().all(|[x, y, rx, ry]| ((q[0] * sight.cam.aspect - x) / rx).hypot((q[1] - y) / ry) > 0.97), "{place}: {:?} covers something", l.glyph.ch);
                }
            }
        }
    } }
    assert!(long > 0, "no long title was seen");
}
