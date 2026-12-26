//! Things built from hard parts. Every part knows what carries it and how it may move on that,
//! so when one part moves, all that hang on it and all that it drives move too.
//! Nothing in here knows what any of it is for.
use crate::dye::{Colors, Dyed};
use crate::face::{Eyes, Head, Lips, Mood, FRONT};
use crate::flesh::{across, Flesh, Ground, Pin, Y};
use crate::solid::*;
use arveni::model::{Dir, End, Film, Hinge, Make, Matter, Shape, Spot};
use g_core::{eyes::{EYE, MOUTH}, *};

const X: V3 = [1.0, 0.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];
fn way(d: Dir) -> V3 { match d { Dir::Top => Y, Dir::Bottom => [0.0, -1.0, 0.0], Dir::Front => Z, Dir::Back => [0.0, 0.0, -1.0], Dir::Left => X, Dir::Right => [-1.0, 0.0, 0.0], Dir::Middle => [0.0; 3] } }
/// The turn that takes one axis of a part to where it should point
fn pointing(from: V3, to: V3) -> Frame {
    let c = dot(from, to);
    if c > 0.9999 { return Frame::HOME; }
    let axis = if c < -0.9999 { if from[1].abs() > 0.5 { X } else { Y } } else { norm(cross(from, to)) };
    Frame::HOME.turned([0.0; 3], axis, clamp(c, -1.0, 1.0).acos())
}

/// A spot that stays on a part
#[derive(Clone, Copy, Debug)]
struct Tip { on: usize, p: V3 }
#[derive(Clone, Copy, Debug)]
enum Hold { Body, On(usize), /** reaches from one to the other; rolled as this part is */ Span(Tip, Tip, Hold2) }
type Hold2 = (Option<usize>, V3);

#[derive(Clone, Debug)]
enum Geo {
    /// Only a place that other parts hang on
    Unit,
    Solid(Patch),
    /// Thickness at both ends, and its bow, for one that changes length
    Bar(f64, f64, f64),
    /// Spread over these lines
    Cloth { over: Vec<usize>, closed: bool },
    Flat { wide: f64, long: f64 },
    Belt { around: Vec<Tip>, r: Vec<f64>, n: (usize, V3), thick: f64, wide: f64 },
    /// Eyes or a mouth. They have no body, only a place on another part.
    Face(Wish),
}
/// What a script says about a face, `s` times as big, and what it is going to wear
#[derive(Clone, Debug)]
struct Wish { shape: Shape, s: f64, top: bool, eyes: Option<Dyed<EYE>>, mouth: Option<Dyed<MOUTH>> }
#[derive(Clone, Debug)]
enum Feature { Eyes(Eyes), Stalks(Eyes, f64, f64), Mouth(Lips) }
/// A face on a part, which goes wherever that part goes
struct Mask { on: usize, piece: u8, tint: u8, what: Feature, /** its middle, as the part has it, and how far the surface is around that */ rel: Frame, r: f64, skin: Vec<(V3, V3)> }

#[derive(Clone, Debug)]
struct Node {
    path: String, piece: u8,
    /// Which copy it is: of how many in a row, the place in that row, and in which row
    row: usize, rows: usize, set: usize, closed: bool,
    rest: Frame, hold: Hold, rel: Frame,
    joint: Option<Moving>,
    geo: Geo, mat: Matter, tint: u8,
    /// Where it is attached, as itself sees it, and the way out of what it is on
    foot: V3, out: V3,
    /// Its line from start to end, its axis, and how far it reaches around that axis
    line: Option<[V3; 2]>, axis: Option<V3>, round: f64,
}
#[derive(Clone, Copy, Debug)]
struct Moving { dof: usize, how: Hinge, axis: V3, pivot: V3, share: f64 }

/// One way in which it can move
#[derive(Clone, Debug)]
pub struct Dof {
    pub path: String, pub how: Hinge, pub from: f64, pub to: f64,
    /// For what turns: whose turning it shares, and how many times as fast
    pub lead: usize, pub ratio: f64,
    /// For what opens: who moves it, and how many times
    pub by: Option<(usize, f64)>,
    /// Turns it makes for every meter on the ground, if it stands on it
    pub rolls: Option<f64>,
}

pub struct Machine {
    nodes: Vec<Node>, pub dofs: Vec<Dof>,
    /// Its box at rest, and its middle
    lo: V3, hi: V3,
    /// Which parts shine, by path
    pub lights: Vec<String>,
    pub tint: u8, order: Vec<usize>, masks: Vec<Mask>,
}
/// Everything about it that changes: where it is, how far each joint has moved, how bright each light is
pub struct Motion3<'a> { pub root: Frame, pub turned: &'a [f64], pub glow: &'a [f64], pub t: f64, pub gust: f64 }

struct Maker<'a> { film: &'a Film, colors: &'a mut Colors, pieces: u8 }

impl Maker<'_> {
    /// All parts of a make, the first one in the middle, `s` times as big
    fn put(&mut self, make: &Make, s: f64, deep: usize) -> (Vec<Node>, Vec<Dof>) {
        let (mut nodes, mut dofs): (Vec<Node>, Vec<Dof>) = (Vec::new(), Vec::new());
        if deep > 12 { return (nodes, dofs); }
        for part in &make.parts { self.part(make, part, s, deep, &mut nodes, &mut dofs); }
        for j in &make.joints { joint(j, s, &mut nodes, &mut dofs); }
        // How movement passes from one to the other. A name may mean a part's own joint or the joint right inside it.
        let find = |dofs: &[Dof], n: &str| dofs.iter().position(|d| d.path == *n);
        for d in &make.drives {
            let (Some(a), Some(b)) = (find(&dofs, &d.from), find(&dofs, &d.to)) else { continue };
            match (dofs[a].how, dofs[b].how) {
                (Hinge::Turns, Hinge::Turns) => {
                    // Everything that already turns with b now turns with a
                    let (old, lead, k) = (dofs[b].lead, dofs[a].lead, dofs[a].ratio * d.times / dofs[b].ratio);
                    if old != lead { for q in dofs.iter_mut().filter(|q| q.how == Hinge::Turns && q.lead == old) { q.ratio *= k; q.lead = lead; } }
                }
                _ => dofs[b].by = Some((a, d.times)),
            }
        }
        (nodes, dofs)
    }

    fn part(&mut self, make: &Make, part: &arveni::model::Part, s: f64, deep: usize, nodes: &mut Vec<Node>, dofs: &mut Vec<Dof>) {
        let piece = self.pieces;
        self.pieces = self.pieces.saturating_add(1);
        let refs: Vec<&End> = part.spot.iter().flat_map(|s| match s { Spot::Touch { of, .. } | Spot::Apart { of, .. } | Spot::In { of } => vec![of], Spot::Between { a, b } | Spot::Span { a, b } => vec![a, b], Spot::Around { of } | Spot::Across { of } => of.iter().collect() }).collect();
        let copies_of = |nodes: &[Node], path: &str| -> Vec<usize> { (0..nodes.len()).filter(|i| nodes[*i].path == path).collect() };
        let above = refs.first().map(|e| copies_of(nodes, &e.part)).unwrap_or_default();
        let like = above.first().map(|i| (nodes[*i].mat, nodes[*i].tint));
        let mat = part.of.or(like.map(|l| l.0)).unwrap_or(Matter::Plain);
        // Lids are of the same stuff as what they are on, so the color of a face is only that of its marks
        let face = matches!(part.shape, Shape::Eyes { .. } | Shape::Stalks { .. } | Shape::Mouth { .. });
        let tint = match (&part.color, like) { (Some(c), _) if !face => self.colors.paint(c), (_, Some((m, t))) => if face { self.colors.stuff(m, t) } else { t }, _ => 0 };

        // The shape by itself
        let (mut geo, mut line, mut axis, mut round, mut inside) = (Geo::Unit, None, None, 0.0, None);
        let mut length = 0.0;
        match &part.shape {
            Shape::Bar { long, thick, tip, bend } => { let l = long * s; length = l; geo = Geo::Bar(thick * s, thick * tip * s, *bend); line = Some([[0.0, -l / 2.0, 0.0], [0.0, l / 2.0, 0.0]]); axis = Some(Y); round = thick * s / 2.0; }
            Shape::Limb { long, thick, curl, .. } => { let l = long * s; length = l; geo = Geo::Bar(thick * s * 1.4, thick * s * 0.5, clamp(curl * 0.12, -0.4, 0.4)); line = Some([[0.0, -l / 2.0, 0.0], [0.0, l / 2.0, 0.0]]); axis = Some(Y); round = thick * s * 0.7; }
            Shape::Ring { size, thick } => { geo = Geo::Solid(ring(size * s, thick * s)); axis = Some(Y); round = size * s / 2.0; }
            Shape::Disc { size, thick } => { geo = Geo::Solid(disc(size * s, thick * s)); axis = Some(Y); round = size * s / 2.0; }
            Shape::Ball { size } => { geo = Geo::Solid(ball([size * s; 3])); round = size * s / 2.0; }
            Shape::Box { long, tall, wide, round } => geo = Geo::Solid(block([wide * s, tall * s, long * s], *round)),
            Shape::Blob { long, tall, wide } => geo = Geo::Solid(ball([wide * s, tall * s, long * s])),
            Shape::Slug { long, thick, lift } => geo = Geo::Solid(ball([thick * s * 1.2, (thick + 0.3 * lift) * s, long * s])),
            Shape::Spiral { size, turns } => geo = Geo::Solid(coil(size * s, *turns)),
            Shape::Sheet { long, wide } => { geo = Geo::Flat { wide: wide * s, long: long * s }; axis = Some(Y); }
            Shape::Band { thick, wide } => geo = Geo::Belt { around: vec![], r: vec![], n: (0, X), thick: thick * s, wide: wide * s },
            Shape::Spun { outline, curl } => { geo = Geo::Solid(spun(outline, *curl, s)); axis = Some(Y); round = outline.iter().map(|p| p[0]).fold(0.0, f64::max) * s; }
            Shape::Eyes { kind, .. } | Shape::Stalks { kind, .. } => geo = Geo::Face(Wish { shape: part.shape.clone(), s, top: on_top(part), eyes: Some(self.colors.eyes(*kind, tint, part.color.as_ref(), make)), mouth: None }),
            Shape::Mouth { .. } => geo = Geo::Face(Wish { shape: part.shape.clone(), s, top: on_top(part), eyes: None, mouth: Some(self.colors.mouth(tint, part.color.as_ref())) }),
            Shape::Arms { .. } | Shape::Spots { .. } => return,
            Shape::Made { make, size } => {
                let Some(m) = self.film.make(make) else { return };
                let (n, d) = self.put(m, s * size * m.size, deep + 1);
                if let Some(first) = n.first() { axis = first.axis.map(|a| first.rest.dir(a)); round = first.round; line = first.line.map(|l| l.map(|p| first.rest.at(p))); }
                inside = Some((n, d));
            }
        }
        let first = Node { path: part.name.clone(), piece, row: 0, rows: 1, set: 0, closed: false, rest: Frame::HOME, hold: Hold::Body, rel: Frame::HOME, joint: None, geo, mat, tint, foot: [0.0; 3], out: Y, line, axis, round };
        let spins = |path: &str| make.joints.iter().any(|j| j.how == Hinge::Turns && (j.part == path || path.starts_with(&format!("{}/", j.part))));
        // Joints of a make inside this one move once for all its copies
        let shift = dofs.len();
        if let Some((_, d)) = &inside { dofs.extend(d.iter().map(|d| Dof { path: format!("{}/{}", part.name, d.path), lead: d.lead + shift, by: d.by.map(|b| (b.0 + shift, b.1)), ..d.clone() })); }

        let add_node = |nodes: &mut Vec<Node>, n: Node| {
            let at = nodes.len();
            let tip = |t: Tip| Tip { on: t.on + at + 1, p: t.p };
            let rest = n.rest;
            nodes.push(n);
            if let Some((inner, _)) = &inside { for q in inner {
                let mut q = q.clone();
                q.path = format!("{}/{}", part.name, q.path);
                q.rest = rest.then(&q.rest);
                q.hold = match q.hold { Hold::Body => Hold::On(at), Hold::On(i) => Hold::On(i + at + 1), Hold::Span(a, b, r) => Hold::Span(tip(a), tip(b), (Some(r.0.map_or(at, |i| i + at + 1)), r.1)) };
                if let Some(j) = &mut q.joint { j.dof += shift; }
                match &mut q.geo { Geo::Cloth { over, .. } => for o in over { *o += at + 1; }, Geo::Belt { around, n, .. } => { for t in around { *t = tip(*t); } n.0 += at + 1; } _ => {} }
                nodes.push(q);
            } }
        };

        if nodes.is_empty() {
            let d = part.facing.map_or(if axis.is_some() && inside.is_none() { Y } else { Z }, way);
            let turn = turn(part, d, axis.is_some() && inside.is_none());
            return add_node(nodes, Node { rest: turn, ..first });
        }

        // Cloth and belts are there once for every row they belong to
        if let Some(Spot::Across { of }) = part.spot.first() {
            let sets: Vec<Vec<usize>> = if of.len() == 1 {
                let all = copies_of(nodes, &of[0].part);
                let mut names: Vec<usize> = all.iter().map(|i| nodes[*i].set).collect();
                names.dedup();
                names.iter().map(|k| all.iter().copied().filter(|i| nodes[*i].set == *k).collect()).collect()
            } else {
                let all: Vec<Vec<usize>> = of.iter().map(|e| copies_of(nodes, &e.part)).collect();
                (0..all.iter().map(|a| a.len()).max().unwrap_or(0)).map(|c| all.iter().filter(|a| !a.is_empty()).map(|a| a[c.min(a.len() - 1)]).collect()).collect()
            };
            for (k, over) in sets.into_iter().enumerate().filter(|(_, o)| !o.is_empty()) {
                let closed = of.len() == 1 && nodes[over[0]].closed && over.len() > 2;
                let mid = mul(over.iter().fold([0.0; 3], |a, i| add(a, nodes[*i].rest.p)), 1.0 / over.len() as f64);
                let hold = nodes[over[0]].hold;
                let hold = if let Hold::Span(..) = hold { Hold::Body } else { hold };
                add_node(nodes, Node { set: k, rest: Frame::HOME.moved(mid), hold, geo: Geo::Cloth { over, closed }, ..first.clone() });
            }
            return;
        }
        if let (Some(Spot::Around { of }), Geo::Belt { thick, wide, .. }) = (part.spot.first(), &first.geo) {
            let all: Vec<Vec<usize>> = of.iter().map(|e| copies_of(nodes, &e.part)).collect();
            for c in 0..all.iter().map(|a| a.len()).max().unwrap_or(0) {
                let on: Vec<(usize, &End)> = all.iter().zip(of).filter(|(a, _)| !a.is_empty()).map(|(a, e)| (a[c.min(a.len() - 1)], e)).collect();
                if on.is_empty() { return; }
                let n = on.iter().find_map(|(i, _)| nodes[*i].axis.map(|a| (*i, a))).unwrap_or((on[0].0, X));
                let around: Vec<Tip> = on.iter().map(|(i, e)| Tip { on: *i, p: nodes[*i].rest.local(point(nodes, *i, e.side)) }).collect();
                let world = nodes[n.0].rest.dir(n.1);
                let r = on.iter().map(|(i, e)| if e.side == Dir::Middle { if nodes[*i].round > 0.0 { nodes[*i].round } else { reach(nodes, *i, across(world)) } } else { 0.0 }).collect();
                let hold = still(nodes, on[0].0, &spins);
                add_node(nodes, Node { set: c, rest: Frame::HOME.moved(nodes[on[0].0].rest.p), hold, geo: Geo::Belt { around, r, n, thick: *thick, wide: *wide }, ..first.clone() });
            }
            return;
        }

        let Some(lead) = refs.first() else { return add_node(nodes, first) };
        // A pair of eyes counts itself
        let n = if face { 1 } else { part.copies.around.max(1) as usize * part.copies.along.max(1) as usize }.min(400);
        let touch = part.spot.iter().find_map(|s| if let Spot::Touch { side, both, .. } = s { Some((*side, *both)) } else { None });
        // Copies that fan out start in one place
        let stacked = make.joints.iter().any(|j| j.how == Hinge::Fans && j.part == part.name);
        let both = part.copies.both || touch.is_some_and(|t| t.1);
        let rests = |nodes: &[Node], path: &str, c: usize| -> Option<usize> { let all = copies_of(nodes, path); all.get(c.min(all.len().max(1) - 1)).copied() };
        for c in 0..above.len() {
            let on = above[c];
            // Its place, without copies of its own
            let place = |nodes: &[Node], along: f64| -> Option<(Node, Vec<Tip>)> {
                let mut me = first.clone();
                // Along the thing: how far every spot moves
                let shifted = |i: usize| -> V3 { if part.copies.along < 1 { return [0.0; 3]; } let l = long_side(nodes, i, touch.map(|t| way(t.0))); mul(sub(l[1], l[0]), along - 0.5) };
                if let Some(Spot::Span { a, b }) = part.spot.first() {
                    let (i, j) = (rests(nodes, &a.part, c)?, rests(nodes, &b.part, c)?);
                    let (mut p, mut q) = (add(point(nodes, i, a.side), shifted(i)), point(nodes, j, b.side));
                    if nodes[j].line.is_some() { q = add(q, shifted(j)); }
                    // To something around the same middle means to its edge
                    let edge = |i: usize, from: V3| -> V3 {
                        let n = nodes[i].axis.map_or(X, |a| nodes[i].rest.dir(a));
                        let d = norm(mad(Y, n, -dot(Y, n)));
                        let d = if len(d) < 0.5 || Y[1] * n[1].abs() > 0.95 { Z } else { d };
                        mad(from, d, if nodes[i].round > 0.0 { nodes[i].round - 0.3 * first.round } else { reach(nodes, i, d) })
                    };
                    if len(sub(p, q)) < 1e-3 * s { if nodes[i].round > nodes[j].round { p = edge(i, p); } else { q = edge(j, q); } }
                    let l = len(sub(q, p)).max(1e-6);
                    me.rest = pointing(Y, mul(sub(q, p), 1.0 / l)).moved(mul(add(p, q), 0.5));
                    me.line = Some([[0.0, -l / 2.0, 0.0], [0.0, l / 2.0, 0.0]]);
                    me.foot = [0.0, -l / 2.0, 0.0];
                    me.out = me.rest.y;
                    return Some((me, vec![Tip { on: i, p }, Tip { on: j, p: q }]));
                }
                let mut p = nodes[on].rest.p;
                let own = first.axis.is_some() && inside.is_none();
                // Which way it looks: as told, away from what it is on, or like that
                let d = part.facing.map(way).or(touch.filter(|_| own).map(|t| way(t.0))).unwrap_or_else(|| match (own, nodes[on].axis, &part.spot[0]) {
                    (true, Some(a), Spot::In { .. } | Spot::Apart { .. } | Spot::Between { .. }) => { let a = nodes[on].rest.dir(a); if a[0].abs() > 0.9 { mul(a, a[0].signum()) } else { a } }
                    (true, ..) => Y,
                    _ => Z,
                });
                // A hoop has nothing in its middle to hold it by. On the end of a post it stands on its rim.
                let rim = match (&part.shape, part.facing, &part.spot[0]) {
                    (Shape::Ring { size, thick }, None, Spot::Touch { side, of, .. }) => {
                        let (i, w) = (rests(nodes, &of.part, c)?, way(*side));
                        let post = nodes[i].line.is_some_and(|l| dot(norm(nodes[i].rest.dir(sub(l[1], l[0]))), w).abs() > 0.6);
                        (post && nodes[i].round < (size / 2.0 - thick) * s).then(|| if w[0].abs() > 0.5 { Z } else { let a = cross(X, w); mul(a, if a[1] + a[2] < 0.0 { -1.0 } else { 1.0 }) })
                    }
                    _ => None,
                };
                me.rest = turn(part, rim.unwrap_or(d), own);
                let bounds = |d: V3| -> f64 { match &inside {
                    Some((inner, _)) => inner.iter().enumerate().flat_map(|(i, _)| shell(inner, i)).map(|q| dot(me.rest.dir(q), d)).fold(0.0, f64::max),
                    None => shape_points(&first.geo, length).iter().map(|q| dot(me.rest.dir(*q), d)).fold(0.0, f64::max),
                } };
                for (k, spot) in part.spot.iter().enumerate() { match spot {
                    Spot::In { of } => { let i = rests(nodes, &of.part, c)?; p = add(point(nodes, i, of.side), shifted(i)); }
                    Spot::Between { a, b } => { let (i, j) = (rests(nodes, &a.part, c)?, rests(nodes, &b.part, c)?); p = mul(add(add(point(nodes, i, a.side), shifted(i)), add(point(nodes, j, b.side), shifted(j))), 0.5); }
                    Spot::Apart { by, side, of } => {
                        let i = rests(nodes, &of.part, c)?;
                        let (q, d) = (add(point(nodes, i, of.side), shifted(i)), way(*side));
                        if k == 0 { p = q; }
                        p = mad(p, d, dot(sub(q, p), d) + by * s);
                    }
                    Spot::Touch { side, of, .. } => {
                        let i = rests(nodes, &of.part, c)?;
                        let d = way(*side);
                        // On top of a post is at its end
                        let end = if of.side == Dir::Middle && nodes[i].line.is_some_and(|l| dot(norm(nodes[i].rest.dir(sub(l[1], l[0]))), d).abs() > 0.6) { *side } else { of.side };
                        let q = add(point(nodes, i, end), shifted(i));
                        if k == 0 { p = q; }
                        // Against its surface, just there
                        let from = mad(p, d, dot(sub(q, p), d));
                        let skin = surface(nodes, i, from, d);
                        let bar = matches!(first.geo, Geo::Bar(..)) && part.facing.is_none();
                        let (deep, foot) = if bar { (0.25 * first.round, mul(me.rest.y, -length / 2.0)) } else { (0.002 * s, mul(d, -bounds(mul(d, -1.0)))) };
                        let at = mad(skin, d, -deep);
                        p = if bar { sub(at, foot) } else { mad(p, d, dot(sub(at, p), d) - dot(foot, d)) };
                        if k == 0 { me.foot = me.rest.into_dir(foot); me.out = d; }
                    }
                    _ => {}
                } }
                me.rest.p = p;
                Some((me, vec![]))
            };
            for side in 0..=both as usize { for k in 0..n {
                let (rows, along) = if part.copies.along > 0 { (part.copies.along as usize, (k % part.copies.along as usize) as f64) } else { (1, 0.0) };
                let Some((mut me, tips)) = place(nodes, (along + 0.5) / rows as f64) else { return };
                let mut tips: Vec<Tip> = tips;
                if part.copies.around > 1 && !stacked {
                    let turn = (k / rows) as f64 / part.copies.around as f64 * TAU;
                    let (mid, a) = (nodes[on].rest.p, nodes[on].axis.map_or(Y, |a| nodes[on].rest.dir(a)));
                    me.rest = me.rest.turned(mid, a, turn);
                    me.out = rotate(me.out, a, turn);
                    for t in &mut tips { t.p = add(mid, rotate(sub(t.p, mid), a, turn)); }
                }
                if side == 1 {
                    let x = if touch.is_some_and(|t| t.1) { nodes[on].rest.p[0] } else { nodes[0].rest.p[0] };
                    me.rest = me.rest.mirrored(x);
                    me.out[0] *= -1.0;
                    for t in &mut tips { t.p[0] = 2.0 * x - t.p[0]; }
                }
                (me.row, me.rows, me.set) = (k, n, 2 * c + side);
                me.closed = part.copies.around > 2;
                me.hold = if let [a, b] = tips[..] {
                    let local = |t: Tip| Tip { on: t.on, p: nodes[t.on].rest.local(t.p) };
                    let roll = match still(nodes, a.on, &spins) { Hold::On(i) => Some(i), _ => None };
                    Hold::Span(local(a), local(b), (roll, roll.map_or(me.rest.x, |i| nodes[i].rest.into_dir(me.rest.x))))
                } else { match part.spot[0] {
                    // Beside something that spins, along its axle, it is on that axle and spins too
                    Spot::Apart { side, .. } if nodes[on].axis.is_some_and(|a| dot(nodes[on].rest.dir(a), way(side)).abs() > 0.9) => Hold::On(on),
                    Spot::Apart { .. } | Spot::Between { .. } => still(nodes, on, &spins), _ => Hold::On(on) } };
                add_node(nodes, me);
            } }
        }
        let _ = lead;
    }
}

/// How a part is turned at rest. `round` parts point their own y there, others look there with their z.
fn turn(part: &arveni::model::Part, d: V3, round: bool) -> Frame {
    let f = pointing(if round { Y } else { Z }, d);
    let f = if part.facing.is_none() && !round { Frame::HOME } else { f };
    if part.lean == 0.0 { return f; }
    let own = if round { f.y } else { Y };
    let axis = if own[2].abs() > 0.95 { X } else { norm(cross(own, Z)) };
    f.turned([0.0; 3], axis, part.lean.to_radians())
}
/// What carries whatever is carried beside something: that thing, or, if it spins, what it spins on
fn still(nodes: &[Node], on: usize, spins: &dyn Fn(&str) -> bool) -> Hold {
    let (mut hold, mut at) = (Hold::On(on), Some(on));
    while let Some(i) = at {
        if spins(&nodes[i].path) { hold = nodes[i].hold; }
        at = match nodes[i].hold { Hold::On(j) => Some(j), _ => None };
    }
    if let Hold::Span(a, ..) = hold { Hold::On(a.on) } else { hold }
}

fn mat_of(m: Matter) -> Mat { match m { Matter::Plain => Mat::Plain, Matter::Wood => Mat::Wood, Matter::Metal => Mat::Metal, Matter::Cloth => Mat::Cloth, Matter::Glass => Mat::Glass, Matter::Stone => Mat::Stone, Matter::Felt => Mat::Felt, Matter::Skin => Mat::Skin, Matter::Light => Mat::Light } }
/// The points of a shape around its middle
fn shape_points(geo: &Geo, long: f64) -> Vec<V3> {
    match geo {
        Geo::Solid(p) => p.p.clone(),
        Geo::Bar(a, b, bend) => bar(long, *a, *b, *bend).p,
        Geo::Flat { wide, long } => vec![[wide / 2.0, 0.0, long / 2.0], [-wide / 2.0, 0.0, long / 2.0], [wide / 2.0, 0.0, -long / 2.0], [-wide / 2.0, 0.0, -long / 2.0]],
        Geo::Face(_) => vec![[0.0; 3]],
        _ => vec![],
    }
}
fn on_top(part: &arveni::model::Part) -> bool { part.spot.iter().any(|s| matches!(s, Spot::Touch { side: Dir::Top, .. })) }
fn long_of(n: &Node) -> f64 { n.line.map_or(0.0, |l| len(sub(l[1], l[0]))) }
/// The patches of a part at rest, with everything inside it
fn at_rest(nodes: &[Node], i: usize) -> Vec<Patch> {
    let inner = format!("{}/", nodes[i].path);
    let mut out = Vec::new();
    // Copies of the same part share their path, and what is in each comes right after it
    for (k, n) in nodes.iter().enumerate().skip(i) {
        if k > i && !n.path.starts_with(&inner) { break; }
        match &n.geo { Geo::Solid(p) => out.push(n.rest.patch(p)), Geo::Bar(a, b, bend) => out.push(n.rest.patch(&bar(long_of(n), *a, *b, *bend))), Geo::Flat { wide, long } => out.push(n.rest.patch(&sheet(*wide, *long))), _ => {} }
    }
    out
}
fn shell(nodes: &[Node], i: usize) -> Vec<V3> { match &nodes[i].geo { Geo::Unit => vec![], g => shape_points(g, long_of(&nodes[i])).iter().map(|p| nodes[i].rest.at(*p)).collect() } }
/// How far a part reaches from its middle in some direction
fn reach(nodes: &[Node], i: usize, d: V3) -> f64 { at_rest(nodes, i).iter().flat_map(|p| &p.p).map(|p| dot(sub(*p, nodes[i].rest.p), d)).fold(0.0, f64::max) }
/// `top of post`: the end of a bar that lies there, or the edge of anything else
fn point(nodes: &[Node], i: usize, side: Dir) -> V3 {
    let n = &nodes[i];
    if side == Dir::Middle { return n.rest.p; }
    let d = way(side);
    if let (Some(l), Geo::Bar(..)) = (n.line, &n.geo) {
        let [a, b] = l.map(|p| n.rest.at(p));
        if dot(sub(b, a), d).abs() > 0.05 * len(sub(b, a)) { return if dot(sub(b, a), d) > 0.0 { b } else { a }; }
    }
    mad(n.rest.p, d, reach(nodes, i, d))
}
/// Where a part's surface is, going from a spot in some direction
fn surface(nodes: &[Node], i: usize, from: V3, d: V3) -> V3 {
    let all = at_rest(nodes, i);
    // From behind it, so that a spot on the edge finds the surface too
    let start = mad(from, d, -0.0005);
    let hit = (0..all.len()).filter_map(|k| Pin::cast(&all, k, start, d).map(|p| p.at(&all).0)).max_by(|a, b| dot(*a, d).total_cmp(&dot(*b, d)));
    hit.unwrap_or_else(|| mad(from, d, (dot(nodes[i].rest.p, d) + reach(nodes, i, d) - dot(from, d)).max(0.0)))
}
/// The line along which copies stand: its own, or the longest side of its box that isn't the way out
fn long_side(nodes: &[Node], i: usize, out: Option<V3>) -> [V3; 2] {
    let n = &nodes[i];
    if let Some(l) = n.line { return l.map(|p| n.rest.at(p)); }
    let d = [Z, X, Y].into_iter().filter(|a| out.is_none_or(|o| dot(*a, o).abs() < 0.5)).max_by(|a, b| (reach(nodes, i, *a) + reach(nodes, i, mul(*a, -1.0))).total_cmp(&(reach(nodes, i, *b) + reach(nodes, i, mul(*b, -1.0))))).unwrap_or(Z);
    [mad(n.rest.p, d, -reach(nodes, i, mul(d, -1.0))), mad(n.rest.p, d, reach(nodes, i, d))]
}

/// Give all copies of a part their joint, and hang them on what they move on
fn joint(j: &arveni::model::Joint, s: f64, nodes: &mut [Node], dofs: &mut Vec<Dof>) {
    let mine: Vec<usize> = (0..nodes.len()).filter(|i| nodes[*i].path == j.part).collect();
    let dof = dofs.len();
    let k = if j.how == Hinge::Slides { s } else { 1.0 };
    dofs.push(Dof { path: j.part.clone(), how: j.how, from: j.from * k, to: j.to * k, lead: dof, ratio: 1.0, by: None, rolls: None });
    for (c, i) in mine.into_iter().enumerate() {
        let on = j.on.as_ref().and_then(|e| { let all: Vec<usize> = (0..nodes.len()).filter(|k| nodes[*k].path == e.part).collect(); all.get(c.min(all.len().max(1) - 1)).copied() });
        // Something it was attached to with both ends lets go when it gets a joint
        if let Hold::Span(a, ..) = nodes[i].hold { nodes[i].hold = Hold::On(a.on); }
        let before = nodes[i].hold;
        if let Some(on) = on {
            // What it moves on may itself have been placed by it. Then that one stays where it is, and this one moves.
            let mut at = on;
            for _ in 0..64 {
                let next = match nodes[at].hold { Hold::On(k) => Some(k), Hold::Span(a, b, _) => if a.on == i || b.on == i { Some(i) } else { Some(a.on) }, Hold::Body => None };
                match next { Some(k) if k == i => { nodes[at].hold = before; break; } Some(k) => at = k, None => break }
            }
            nodes[i].hold = Hold::On(on);
        }
        let n = &nodes[i];
        // For a joint at an edge: that edge of the part itself, where it touches
        let (foot, out) = (n.rest.at(n.foot), n.out);
        let edge = j.on.as_ref().filter(|e| e.side != Dir::Middle && matches!(j.how, Hinge::Hinges | Hinge::Fans)).map(|e| way(e.side)).filter(|d| dot(*d, out).abs() < 0.7);
        let line = n.line.map(|l| norm(n.rest.dir(sub(l[1], l[0]))));
        let own = |v: V3| n.rest.into_dir(v);
        // Turning never depends on which way a part was built: forward, up or front is the positive side
        let straight = |v: V3| { let m = if v[0].abs() > 0.5 { v[0] } else if v[1].abs() > 0.5 { v[1] } else { v[2] }; mul(v, if m < 0.0 { -1.0 } else { 1.0 }) };
        let mirror = if dot(cross(n.rest.x, n.rest.y), n.rest.z) < 0.0 { -1.0 } else { 1.0 };
        // Cards spread in the plane of what they are on: first away from the middle, or up, or to the front
        let flat_on = j.on.as_ref().and(match n.hold { Hold::On(k) => nodes[k].axis.map(|a| (k, nodes[k].rest.dir(a))), _ => None });
        let fan = line.zip(flat_on).filter(|(l, (_, a))| j.how == Hinge::Fans && dot(*l, *a).abs() < 0.5).map(|(l, (k, a))| {
            let (go, out) = (cross(a, l), sub(nodes[k].rest.p, nodes[0].rest.p));
            let side = [out[0] * go[0], go[1], go[2]].into_iter().chain([go[0]]).find(|v| v.abs() > 0.02).unwrap_or(1.0);
            mul(a, side.signum())
        });
        let hinge = |d: V3, toward: V3| { let a = cross(d, toward); if len(a) < 0.1 { X } else { norm(a) } };
        let (axis, pivot) = match j.how {
            Hinge::Turns => (own(straight(n.axis.map_or(Y, |a| n.rest.dir(a)))), [0.0; 3]),
            Hinge::Swivels => (own(mul(Y, mirror)), n.foot),
            Hinge::Fans if fan.is_some() => (own(fan.unwrap_or(Y)), n.foot),
            Hinge::Hinges | Hinge::Fans => match (edge, line) {
                (Some(e), _) => { let at = mad(foot, e, dot(sub(n.rest.p, foot), e) + reach(nodes, i, e)); (own(hinge(mul(e, -1.0), out)), n.rest.local(at)) }
                (None, line) => {
                    let d = line.or((out[1].abs() < 0.7).then_some(out)).unwrap_or_else(|| { let l = long_side(nodes, i, Some(out)); if len(sub(n.rest.p, foot)) > 0.3 * len(sub(l[1], l[0])) { norm(sub(n.rest.p, foot)) } else { let v = norm(sub(l[1], l[0])); mul(v, if v[2].abs() > 0.5 { v[2].signum() } else { v[0].signum() }) } });
                    let d = if line.is_some() && dot(d, sub(n.rest.p, foot)) < 0.0 { mul(d, -1.0) } else { d };
                    (own(hinge(d, if d[1].abs() < 0.7 { Y } else { Z })), n.foot)
                }
            },
            Hinge::Slides => {
                let d = j.toward.map(way).or_else(|| j.along.as_ref().and_then(|p| nodes.iter().position(|q| q.path == *p)).map(|k| { let l = long_side(nodes, k, None); norm(sub(l[1], l[0])) })).unwrap_or_else(|| line.or(n.axis.map(|a| n.rest.dir(a))).unwrap_or(Z));
                let d = if mirror < 0.0 && j.toward.is_some() { [-d[0], d[1], d[2]] } else { d };
                (own(d), [0.0; 3])
            }
        };
        // In a mirrored copy the same turn goes the other way around, which the copy's own axes would hide
        let axis = if matches!(j.how, Hinge::Hinges | Hinge::Fans) { mul(axis, mirror) } else if j.how == Hinge::Turns { mul(axis, mirror) } else { axis };
        let share = if j.how == Hinge::Fans && n.rows > 1 { n.row as f64 / (n.rows - 1) as f64 } else { 1.0 };
        nodes[i].joint = Some(Moving { dof, how: j.how, axis, pivot, share });
    }
}

/// Every face, on the surface of the part that has it
fn masks(nodes: &[Node]) -> Vec<Mask> {
    let mut out: Vec<Mask> = Vec::new();
    for n in nodes {
        let (Geo::Face(w), Hold::On(on)) = (&n.geo, n.hold) else { continue };
        let own = nodes[on].rest;
        let patches = at_rest(nodes, on);
        // How far the part reaches from the place of the face, as the face sees it
        let half = patches.iter().flat_map(|p| &p.p).map(|p| n.rest.into_dir(sub(*p, own.p)).map(f64::abs)).fold([0.0; 3], |a: V3, b| std::array::from_fn(|k| a[k].max(b[k])));
        let r = (half[0] * half[1]).sqrt().min(1.3 * half[0].min(half[1])).max(0.05 * w.s);
        let hub = if w.top { mad(n.rest.p, n.rest.y, -half[1].min(r)) } else { mad(n.rest.p, n.rest.z, -half[2].min(r)) };
        let skin = (0..FRONT.len()).map(|k| {
            let d = n.rest.dir(FRONT.dir(k));
            let hit = (0..patches.len()).filter_map(|k| Some(Pin::cast(&patches, k, hub, d)?.at(&patches))).max_by(|a, b| dot(sub(a.0, hub), d).total_cmp(&dot(sub(b.0, hub), d)));
            let (p, q) = hit.unwrap_or((mad(hub, d, r), d));
            (own.local(p), own.into_dir(if dot(q, d) < 0.0 { mul(q, -1.0) } else { q }))
        }).collect();
        let what = match w.shape {
            Shape::Eyes { kind, count, size, apart, tilt } => { let Some(d) = w.eyes else { continue }; Feature::Eyes(Eyes::new(kind, count, size.map(|v| v * w.s), apart, tilt, w.top, r, d)) }
            Shape::Stalks { kind, count, long, eye } => { let Some(d) = w.eyes else { continue }; Feature::Stalks(Eyes::new(kind, count, Some(eye * w.s), 0.7, None, false, r, d), long * w.s, eye * w.s) }
            Shape::Mouth { kind, wide } => {
                let Some(d) = w.mouth else { continue };
                let eyes = out.iter().filter(|m| m.on == on).find_map(|m| if let Feature::Eyes(e) = &m.what { Some(e) } else { None });
                Feature::Mouth(Lips::new(kind, wide * w.s, r, eyes, d))
            }
            _ => continue,
        };
        out.push(Mask { on, piece: n.piece, tint: n.tint, what, rel: Frame { p: hub, ..n.rest }.seen_from(&own), r, skin });
    }
    out
}

impl Machine {
    pub fn new(film: &Film, make: &Make, colors: &mut Colors) -> Machine {
        let mut maker = Maker { film, colors, pieces: 0 };
        let (mut nodes, mut dofs) = maker.put(make, make.size, 0);
        for i in 0..nodes.len() { nodes[i].rel = match nodes[i].hold { Hold::On(k) => nodes[i].rest.seen_from(&nodes[k].rest), _ => nodes[i].rest }; }
        // Carriers before what they carry
        let (mut order, mut done) = (Vec::with_capacity(nodes.len()), vec![false; nodes.len()]);
        fn visit(i: usize, nodes: &[Node], done: &mut [bool], order: &mut Vec<usize>) {
            if done[i] { return; }
            done[i] = true;
            match nodes[i].hold { Hold::On(k) => visit(k, nodes, done, order), Hold::Span(a, b, r) => { visit(a.on, nodes, done, order); visit(b.on, nodes, done, order); if let Some(k) = r.0 { visit(k, nodes, done, order); } } Hold::Body => {} }
            match &nodes[i].geo { Geo::Cloth { over, .. } => for k in over { visit(*k, nodes, done, order); }, Geo::Belt { around, .. } => for t in around { visit(t.on, nodes, done, order); }, _ => {} }
            order.push(i);
        }
        for i in 0..nodes.len() { visit(i, &nodes, &mut done, &mut order); }
        let lights = nodes.iter().filter(|n| n.mat == Matter::Light && !matches!(n.geo, Geo::Unit)).fold(Vec::new(), |mut a: Vec<String>, n| { if !a.contains(&n.path) { a.push(n.path.clone()); } a });
        let tint = nodes.iter().find(|n| !matches!(n.geo, Geo::Unit)).map_or(0, |n| n.tint);
        let mut m = Machine { nodes, dofs: vec![], lo: [0.0; 3], hi: [0.0; 3], lights, tint, order, masks: vec![] };
        m.masks = masks(&m.nodes);
        // How big it is, however its joints stand
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for open in [0.0, 1.0] {
            let turned: Vec<f64> = dofs.iter().map(|d| if d.how == Hinge::Turns { 0.0 } else { mix(d.from, d.to, open) }).collect();
            for p in m.pose(&Motion3 { root: Frame::HOME, turned: &turned, glow: &[], t: 0.0, gust: 0.0 }, &Mood::calm([0.0, 0.0, 40.0], Y)).patches.iter().flat_map(|p| &p.p) { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
        }
        (m.lo, m.hi) = (lo, hi);
        // Round parts that turn sideways and stand on the ground roll on it
        for (k, d) in dofs.iter_mut().enumerate() {
            if d.how != Hinge::Turns { continue; }
            let wheel = m.nodes.iter().find(|n| n.joint.is_some_and(|j| j.dof == k) && n.axis.is_some_and(|a| n.rest.dir(a)[0].abs() > 0.9) && n.rest.p[1] - n.round < lo[1] + 0.06 * (hi[1] - lo[1]));
            d.rolls = wheel.map(|n| 1.0 / (TAU * n.round.max(1e-3)));
        }
        m.dofs = dofs;
        m
    }

    /// Wide, tall and long, with every joint in reach
    pub fn size(&self) -> V3 { sub(self.hi, self.lo) }
    /// Its lowest point, and how far its front and back are from where it is carried
    pub fn low(&self) -> f64 { self.lo[1] }
    pub fn ends(&self) -> [f64; 2] { [self.lo[2], self.hi[2]] }

    /// Where every part is
    fn frames(&self, m: &Motion3) -> Vec<Frame> {
        let mut at = vec![m.root; self.nodes.len()];
        for &i in &self.order {
            let n = &self.nodes[i];
            let mut f = match n.hold {
                Hold::Body => m.root.then(&n.rel),
                Hold::On(k) => at[k].then(&n.rel),
                Hold::Span(a, b, (roll, x)) => {
                    let (p, q) = (at[a.on].at(a.p), at[b.on].at(b.p));
                    let y = norm(sub(q, p));
                    let x = roll.map_or(m.root, |k| at[k]).dir(x);
                    let x = norm(mad(x, y, -dot(x, y)));
                    let x = if len(x) < 0.5 { across(y) } else { x };
                    let hand = if dot(cross(n.rest.x, n.rest.y), n.rest.z) < 0.0 { -1.0 } else { 1.0 };
                    Frame { p: mul(add(p, q), 0.5), x, y, z: mul(cross(x, y), hand) }
                }
            };
            if let Some(j) = n.joint {
                let v = m.turned.get(j.dof).copied().unwrap_or(0.0) * j.share;
                f = match j.how {
                    Hinge::Slides => f.moved(f.dir(mul(j.axis, v))),
                    how => {
                        let by = if how == Hinge::Turns { v * TAU } else { v.to_radians() };
                        // Turned in its own terms, so that mirrored copies mirror the movement
                        let own = Frame::HOME.turned(j.pivot, j.axis, by);
                        f.then(&own)
                    }
                };
            }
            at[i] = f;
        }
        at
    }

    pub fn pose(&self, m: &Motion3, mood: &Mood) -> Flesh { let mut out = self.body(m); self.face(&mut out, m, mood); out }
    /// Eyes and mouths, once it is known what there is to look at
    pub fn face(&self, out: &mut Flesh, m: &Motion3, mood: &Mood) {
        if self.masks.is_empty() { return; }
        let at = self.frames(m);
        for mask in &self.masks {
            let part = at[mask.on];
            let f = part.then(&mask.rel);
            let skin = FRONT.kept(|k| { let (p, n) = mask.skin[k]; (part.at(p), part.dir(n)) });
            let head = Head { skin: &skin, r: mask.r, f: f.z, x: f.x, up: f.y, nods: false };
            let (piece, mut face) = (Piece::Made(mask.piece), Flesh::default());
            match &mask.what {
                Feature::Eyes(e) => e.wear(&head, mood, piece, mask.tint, &mut face),
                Feature::Mouth(l) => l.wear(&head, mood, &mut face),
                Feature::Stalks(e, long, r) => for (i, s) in e.seats.iter().enumerate() {
                    // Hard things don't bend, so these only stand up and apart
                    let (q, _) = skin(s.side * s.az.min(0.5), 0.7);
                    let up = norm(add(add(f.y, mul(f.z, 0.3)), mul(f.x, 0.25 * if s.az > 0.0 { s.side } else { 0.0 })));
                    let c = mad(q, up, *long);
                    let mut post = pointing(Y, up).moved(mad(q, up, 0.5 * long)).patch(&bar(*long, 0.7 * r, 0.6 * r, 0.0));
                    (post.mat, post.tint, post.piece) = (Mat::Skin, mask.tint, piece);
                    face.patches.push(post);
                    e.on_ball(i, c, *r, norm(add(f.z, mul(norm(sub(mood.view, c)), 0.4))), f.y, s.side, if i < 2 { mood.gaze } else { mood.late }, mood, piece, mask.tint, &mut face);
                },
            }
            for p in face.patches.iter_mut().filter(|p| p.mat == Mat::Skin) { p.mat = mat_of(self.nodes[mask.on].mat); }
            out.wear(face);
        }
    }
    pub fn body(&self, m: &Motion3) -> Flesh {
        let at = self.frames(m);
        let mut out = Flesh::default();
        let line = |i: usize| -> Vec<V3> {
            let n = &self.nodes[i];
            let [a, b] = match n.hold { Hold::Span(a, b, _) if n.joint.is_none() => [at[a.on].at(a.p), at[b.on].at(b.p)], _ => n.line.unwrap_or([[0.0, 0.0, -0.5 * long_of(n)], [0.0, 0.0, 0.5 * long_of(n)]]).map(|p| at[i].at(p)) };
            let bow = if let Geo::Bar(_, _, bend) = n.geo { bend } else { 0.0 };
            let l = len(sub(b, a));
            (0..=12).map(|k| { let v = k as f64 / 12.0; mad(mix3(a, b, v), at[i].z, bow * l * 4.0 * v * (1.0 - v)) }).collect()
        };
        for (i, n) in self.nodes.iter().enumerate() {
            let glow = if n.mat == Matter::Light { self.lights.iter().position(|l| *l == n.path).and_then(|k| m.glow.get(k)).copied().unwrap_or(0.0) } else { 0.0 };
            let mat = mat_of(n.mat);
            let ripple = |u: f64, v: f64| if n.mat != Matter::Cloth { 0.0 } else { (0.05 + 0.1 * m.gust) * (m.t * 7.0 + u * 5.0 + v * 9.0 + i as f64).sin() * u };
            let mut patch = match &n.geo {
                Geo::Unit => continue,
                Geo::Solid(p) => at[i].patch(p),
                Geo::Bar(a, b, bend) => {
                    let long = match n.hold { Hold::Span(a, b, _) if n.joint.is_none() => len(sub(at[a.on].at(a.p), at[b.on].at(b.p))), _ => long_of(n) };
                    at[i].patch(&bar(long, *a, *b, *bend))
                }
                Geo::Flat { wide, long } => {
                    let mut p = sheet(*wide, *long);
                    for (k, q) in p.p.iter_mut().enumerate() { q[1] += ripple((k % 13) as f64 / 12.0, (k / 13) as f64 / 12.0) * 0.3 * wide.min(*long); }
                    at[i].patch(&p)
                }
                Geo::Cloth { over, closed } => {
                    let lines: Vec<Vec<V3>> = over.iter().map(|k| line(*k)).collect();
                    if lines.len() < 2 { continue; }
                    spread(&lines, *closed, if n.mat == Matter::Cloth { 0.1 } else { 0.0 }, ripple)
                }
                Geo::Belt { around, r, n: (on, axis), thick, wide } => belt(&around.iter().zip(r).map(|(t, r)| (at[t.on].at(t.p), *r)).collect::<Vec<_>>(), norm(at[*on].dir(*axis)), *thick, *wide),
                Geo::Face(_) => continue,
            };
            (patch.mat, patch.tint, patch.piece, patch.glow) = (mat, n.tint, Piece::Made(n.piece), glow);
            out.patches.push(patch);
        }
        out
    }

    /// The number its patches have, and where it is at rest
    pub fn piece(&self, path: &str) -> Option<u8> { self.node(path).map(|i| self.nodes[i].piece) }
    pub fn place(&self, path: &str) -> V3 { self.node(path).map_or([0.0; 3], |i| self.nodes[i].rest.p) }
    pub fn node(&self, path: &str) -> Option<usize> { self.nodes.iter().position(|n| n.path == path) }
    /// Middle of one part right now, and how big it is
    pub fn part(&self, m: &Motion3, i: usize) -> V3 { self.frames(m)[i].p }
    pub fn part_size(&self, i: usize) -> f64 { at_rest(&self.nodes, i).iter().flat_map(|p| &p.p).map(|p| len(sub(*p, self.nodes[i].rest.p))).fold(0.0, f64::max) }

    /// How far every joint has moved, once the leaders are known. `lead` gives turns of a leader, `open` 0 to 1.
    pub fn joints(&self, lead: &dyn Fn(usize) -> f64, open: &dyn Fn(usize) -> f64) -> Vec<f64> {
        let turns = |k: usize| lead(self.dofs[k].lead) * self.dofs[k].ratio;
        fn amount(m: &Machine, k: usize, turns: &dyn Fn(usize) -> f64, open: &dyn Fn(usize) -> f64, deep: usize) -> f64 {
            match m.dofs[k].by {
                Some((by, times)) if deep < 8 => if m.dofs[by].how == Hinge::Turns { 0.5 - 0.5 * (turns(by) * times * TAU).cos() } else { let a = amount(m, by, turns, open, deep + 1) * times; if times < 0.0 { 1.0 + a } else { a } },
                _ => open(k),
            }
        }
        (0..self.dofs.len()).map(|k| {
            let d = &self.dofs[k];
            if d.how == Hinge::Turns { turns(k) + d.by.map_or(0.0, |(by, times)| amount(self, by, &turns, open, 0) * times) } else { mix(d.from, d.to, amount(self, k, &turns, open, 0)) }
        }).collect()
    }
    pub fn dof(&self, path: &str) -> Option<usize> { self.dofs.iter().position(|d| d.path == path) }
    /// Set down: how high it has to be carried, and how it tips, to stand on the ground it is on
    pub fn stand(&self, p: V3, yaw: f64, ground: Ground) -> (f64, f64) {
        let f = crate::flesh::axes(yaw).0;
        let (b, a) = (0.7 * self.lo[2], 0.7 * self.hi[2]);
        let g = |k: f64| ground(p[0] + f[0] * k, p[2] + f[2] * k);
        if a - b < 0.05 { return (g(0.0) - self.lo[1], 0.0); }
        let slope = (g(a) - g(b)) / (a - b);
        // Up to a slope that anything can stand on
        (mix(g(b), g(a), -b / (a - b)) - self.lo[1], clamp(slope, -0.8, 0.8).atan())
    }
}
