//! Where everybody stands. Relations are as the camera sees them: left is -x, toward the viewer is +z.
use crate::flesh::flat;
use arveni::model::{Film, How, Kind, Make};
use g_core::*;
use g_place::Ground;
use std::cell::Cell;

/// Room a thing needs: a floor radius for bodies and trunks, how wide a crown spreads above it, and how high it stands
#[derive(Clone, Copy, Debug)]
pub struct Size { pub r: f64, pub crown: f64, pub tall: f64 }
/// How far from its trunk a tree has foliage below some height: thing, height
pub type Skirt<'a> = &'a dyn Fn(usize, f64) -> f64;

const CREST_TREE: [f64; 2] = [2.6, -1.5];
const CREST: [f64; 2] = [1.1, 0.3];
/// Good places for trees nobody placed: the crest first, then a rhythm of left and right further back
const TREES: [[f64; 2]; 7] = [CREST_TREE, [-9.4, -4.6], [13.4, -5.2], [-18.0, -3.4], [22.0, -3.6], [5.0, -8.0], [-4.6, -8.2]];
/// The same for bodies: a loose arc in front of the crest
const BODIES: [[f64; 2]; 9] = [[0.7, 1.4], [3.7, 1.7], [-2.2, 1.9], [6.6, 1.2], [-5.0, 1.3], [-7.8, 2.1], [9.4, 1.8], [1.9, 3.9], [-0.9, 4.3]];
/// And for light things
const LIGHT: [[f64; 2]; 5] = [[-0.9, 2.4], [2.4, 2.6], [-3.2, 2.7], [4.6, 2.5], [0.6, 3.6]];

pub fn arrange(film: &Film, sizes: &[Size], skirt: Skirt, ground: Ground) -> Vec<V3> {
    let mut best: Option<(usize, Vec<V3>)> = None;
    // A wide cast may reach over the edge of a dune. Then all of it moves over together, so everybody keeps their relations.
    // Only a cast that is still too wide goes on to the next dune.
    let shifts = [0.0, -1.5, -3.0, -4.5, -6.0, 1.5];
    for (by, wide) in [false, true].into_iter().flat_map(|wide| shifts.map(|by| (by, wide))) {
        let firm = |x: f64, z: f64, r: f64| ground.firm(x, z, r) && (wide || ground.open(x, z));
        let cramped = Cell::new(0);
        let at = around(film, &Rules { sizes, skirt, firm: &firm, by, cramped: &cramped });
        let lost = cramped.get();
        if best.as_ref().is_none_or(|b| lost < b.0) { best = Some((lost, at)); }
        if lost == 0 { break; }
    }
    best.map_or(vec![], |b| b.1)
}

/// What decides where things may go. The whole cast stands `by` meters to the right of where it usually would.
/// `cramped` grows with everybody who found no good place because the ground refused one.
#[derive(Clone, Copy)]
struct Rules<'a> { sizes: &'a [Size], skirt: Skirt<'a>, /** can something this wide stand at x and z? */ firm: &'a dyn Fn(f64, f64, f64) -> bool, by: f64, cramped: &'a Cell<usize> }

fn around(film: &Film, rules: &Rules) -> Vec<V3> {
    let things = &film.place.things;
    let mut at: Vec<Option<V3>> = vec![None; things.len()];
    // Whoever has a relation goes first and pulls its target in; the rest fill the gaps
    for i in 0..things.len() { if things[i].at.is_some() { place(film, rules, &mut at, i, 0); } }
    for i in 0..things.len() { place(film, rules, &mut at, i, 0); }
    at.into_iter().map(|p| p.unwrap_or([0.0; 3])).collect()
}

fn place(film: &Film, rules: &Rules, at: &mut Vec<Option<V3>>, i: usize, depth: usize) {
    let (things, Rules { sizes, skirt, firm, by, cramped }) = (&film.place.things, *rules);
    if at[i].is_some() { return; }
    let me = sizes[i];
    let tree = me.crown > 0.0;
    let prop = matches!(&things[i].kind, Kind::Made { make } if film.make(make).is_some_and(Make::loose));
    let target = things[i].at.as_ref().and_then(|(how, name)| things.iter().position(|t| t.name == *name).map(|j| (*how, j)));
    let mut tries: Vec<[f64; 2]> = Vec::new();
    match target {
        Some((how, j)) if j != i && depth <= things.len() => {
            place(film, rules, at, j, depth + 1);
            let base = at[j].unwrap_or([0.0; 3]);
            let to = sizes[j];
            if prop && how == How::On { at[i] = Some(base); return; } // worn, or hung in a tree
            let shade = if to.crown > 0.0 { to.crown } else { 0.0 };
            // Trees keep their crowns apart; bodies only need to be clear of the trunk, and out of its shade when beside it
            let side = if tree && shade > 0.0 { 0.62 * (me.crown + shade) } else { (to.r + me.r + if prop { 0.25 } else { 0.55 }).max(0.36 * shade + me.r) };
            let far = side + if tree { 4.0 } else { 4.6 };
            let near = to.r + me.r + if tree || shade > 0.0 { 1.3 } else { 0.7 };
            let under = [[-0.347, 0.529], [0.42, 0.5], [-0.02, 0.66], [-0.76, 0.36], [0.82, 0.3], [-0.5, 0.95], [0.4, 1.0]];
            let how = match how { How::On => if shade > 0.0 { How::Under } else { How::Beside }, How::Under if shade == 0.0 => How::InFrontOf, h => h };
            let right = if base[0] > 1.5 { -1.0 } else { 1.0 }; // "beside" goes where there is more room
            for k in 0..48 {
                let (g, z) = (1.0 + 0.16 * (k / 3) as f64, [0.0, 0.8, -0.6][k % 3]);
                let o = match how {
                    How::LeftOf => [-side * g, 0.12 + z],
                    How::RightOf => [side * g, 0.12 + z],
                    How::Beside => [side * g * right * if k % 2 == 0 { 1.0 } else { -1.0 }, 0.12 + z],
                    How::FarLeftOf => [-far - 0.5 * (k / 3) as f64, 0.2 + z],
                    How::FarRightOf => [far + 0.5 * (k / 3) as f64, 0.2 + z],
                    // never straight behind or in front, or one would hide the other
                    How::Behind => [(to.r + me.r * 0.7) * if k % 2 == 0 { -1.0 } else { 1.0 } * g, -near * g],
                    How::InFrontOf => [-(to.r + 0.2) * if k % 2 == 0 { 1.0 } else { -1.0 } * g, near * g],
                    _ => {
                        let u = under[k % under.len()];
                        let long = (u[0] * u[0] + u[1] * u[1] as f64).sqrt();
                        let m = (shade.min(7.0) * long).max(near) / long * (1.0 + 0.2 * (k / under.len()) as f64);
                        [u[0] * m, u[1] * m]
                    }
                };
                tries.push([base[0] + o[0], base[2] + o[1]]);
            }
        }
        _ => {
            let crest = things[i].at.is_some();
            let good: &[[f64; 2]] = if tree { &TREES } else if prop { &LIGHT } else { &BODIES };
            if crest { let [x, z] = if tree { CREST_TREE } else { CREST }; tries.push([x + by, z]); }
            for ring in 0..4 { for g in good { tries.push([g[0] * (1.0 + 0.12 * ring as f64) + by, g[1] + 0.7 * ring as f64 * if tree { -1.0 } else { 1.0 }]); } }
        }
    }
    let inside = |p: [f64; 2]| p[0] > -25.0 && p[0] < 24.0 && p[1] > -8.6 && p[1] < 9.0;
    let gap = |p: [f64; 2]| -> f64 {
        at.iter().enumerate().filter(|(j, q)| *j != i && q.is_some()).map(|(j, q)| {
            let (q, o) = (q.unwrap_or([0.0; 3]), sizes[j]);
            // Low branches must not grow through a face
            let need = match (tree, o.crown > 0.0) {
                (true, true) => 0.5 * (me.crown + o.crown),
                (true, false) => (me.r + o.r + 0.3).max(skirt(i, o.tall) + 0.8 * o.r),
                (false, true) => (me.r + o.r + 0.3).max(skirt(j, me.tall) + 0.8 * me.r),
                _ => me.r + o.r + 0.3,
            };
            len(flat(sub([p[0], 0.0, p[1]], q))) - need
        }).fold(9.0, f64::min)
    };
    let mut best = ([0.7, 1.4], f64::MIN);
    for &p in &tries {
        let g = gap(p) - if inside(p) { 0.0 } else { 20.0 } - if firm(p[0], p[1], me.r) { 0.0 } else { 12.0 };
        if g >= 0.0 { best = (p, g); break; }
        if g > best.1 { best = (p, g); }
    }
    // The ground refused places and nothing else fits. A relation may then bend a little, but nobody opens a film on a slope of loose sand.
    if best.1 < 0.0 && tries.iter().any(|p| !firm(p[0], p[1], me.r)) {
        let [x, z] = best.0;
        let near = (0..160).map(|k| { let ((s, c), far) = ((k as f64 * 2.4).sin_cos(), 0.8 * (k as f64).sqrt()); [x + far * c, z + far * s] }).filter(|p| firm(p[0], p[1], me.r) && inside(*p));
        match near.clone().find(|p| gap(*p) >= 0.0) {
            Some(p) => { cramped.set(cramped.get() + 1); best.0 = p; }
            None => { cramped.set(cramped.get() + 10); if let Some(p) = near.max_by(|a, b| gap(*a).total_cmp(&gap(*b))) { best.0 = p; } }
        }
    }
    at[i] = Some([best.0[0], 0.0, best.0[1]]);
}
