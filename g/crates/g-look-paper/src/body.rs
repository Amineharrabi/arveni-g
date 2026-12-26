//! Puppets: every limb, lid and prop is its own piece of paper. Form comes from tones cut along contours, not from gradients.
use crate::place::Scene;
use crate::stack::*;
use crate::view::View;
use arveni::model::{Film, Kind, Shape, Side};
use g_core::{eyes::{Mark, Role}, *};

/// A corner of a triangle on its way to the table: where it lands, whether it faces us, and how much light it gets
#[derive(Clone, Copy)]
struct Corner { p: P, facing: f64, light: f64 }
impl Corner { fn toward(self, o: Corner, t: f64) -> Corner { Corner { p: [mix(self.p[0], o.p[0], t), mix(self.p[1], o.p[1], t)], facing: mix(self.facing, o.facing, t), light: mix(self.light, o.light, t) } } }

/// Trim a shape exactly where `f` turns negative, so the cut line stays clean
fn trim(shape: &[Corner], f: impl Fn(&Corner) -> f64) -> Vec<Corner> {
    let mut out = Vec::with_capacity(shape.len() + 1);
    for i in 0..shape.len() {
        let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
        let (x, y) = (f(&a), f(&b));
        if x >= 0.0 { out.push(a); }
        if (x >= 0.0) != (y >= 0.0) { out.push(a.toward(b, x / (x - y))); }
    }
    out
}
fn lay(s: &mut Stack, shape: &[Corner]) { for i in 1..shape.len().saturating_sub(1) { s.tri(shape[0].p, shape[i].p, shape[i + 1].p); } }

/// Papers for one character
#[derive(Clone, Copy)]
struct Inks { skin: V3, dark: V3, light: V3, pale: V3 }

/// How one puppet is cut and laid down
struct Hand { cut: Cut, /** pixels per body size */ u: f64, near: f64 }

/// One eye, and what it stands on if that is not the head itself: a ball of skin, and which patch carries the ball
#[derive(Clone, Copy)]
struct EyeSet<'a> { state: &'a EyeState, cup: Option<&'a Patch>, stem: Option<usize> }

fn eyes_of(a: &Actor) -> Vec<EyeSet<'_>> {
    a.eyes.iter().map(|e| {
        let ball = e.patches.start.checked_sub(1).filter(|_| e.stalk);
        EyeSet { state: e, cup: ball.and_then(|i| a.patches.get(i)), stem: ball.and_then(|i| i.checked_sub(1)).filter(|i| a.patches[*i].spine.is_some() && a.patches[*i].piece == a.patches[i + 1].piece) }
    }).collect()
}

/// What a made body is stacked from. Sorted by depth.
enum Part<'a> { Mass(&'a Patch), Shell(&'a [Patch]), Limb(&'a Patch, /** pinned on top of the body */ bool), Stalk(&'a Patch), Eye(EyeSet<'a>, i64), Face, PropBack(&'a Prop), Prop(&'a Prop) }

impl Scene<'_> {
    fn inks(&self, tint: u8) -> Inks {
        let c = self.stage.tints().get(tint as usize).and_then(|t| t.skin).unwrap_or(CORAL);
        let c = self.paints.moonlit(tint, c);
        let dark = mix3(c, [c[0] * 0.55, c[1] * 0.42, c[2] * 0.62], 0.36);
        let light = std::array::from_fn(|i| c[i] + (1.0 - c[i]) * [0.3, 0.2, 0.1][i]);
        let l = |c| self.paints.lit(c);
        Inks { skin: l(c), dark: l(dark), light: l(light), pale: l(mix3(c, hex("#fff0d8"), 0.72)) }
    }

    fn corners(&self, p: &Patch) -> Vec<Corner> {
        let cam = &self.view.cam;
        let (x, y, z) = if self.paints.behind { (-0.36, 0.84, 0.4) } else { (-0.62, 0.62, -0.48) };
        let lamp = norm(add(add(mul(cam.r, x), mul(cam.u, y)), mul(cam.f, z)));
        p.p.iter().zip(&p.n).map(|(&q, &n)| Corner { p: self.view.at(q), facing: dot(n, norm(sub(cam.eye, q))), light: dot(n, lamp) }).collect()
    }
    /// Cut a patch out flat, only where it turns toward us by more than `floor`. Below -1 that is all of it.
    fn skin(&self, s: &mut Stack, p: &Patch, floor: f64) {
        let c = self.corners(p);
        each(p, |t| { let t = t.map(|i| c[i]); if floor < -1.0 { lay(s, &t); } else { lay(s, &trim(&t, |q| q.facing - floor)); } });
    }
    /// All of it, with a darker piece where the light ends and a lighter one where it lands. Tones start at row `from`.
    fn form(&self, s: &mut Stack, p: &Patch, ink: Inks, from: usize) {
        let mut c = self.corners(p);
        soften(p, &mut c);
        let mut front = Vec::new();
        each(p, |t| {
            let (row, t) = (t[0] / p.nu, t.map(|i| c[i]));
            s.ink(ink.skin).up(0.0);
            lay(s, &t);
            if row >= from && t.iter().any(|q| q.facing > 0.0) { front.push(t); }
        });
        for (tone, up, lo, hi) in [(ink.dark, 0.0, -9.0, -0.12), (ink.light, 2.6, 0.8, 9.0)] {
            if len(sub(tone, ink.skin)) < 0.09 { continue; } // on white it would only be a crack
            s.ink(tone).up(up);
            for t in &front { lay(s, &trim(&trim(&trim(t, |q| q.facing), |q| q.light - lo), |q| hi - q.light)); }
        }
    }
    /// A shape given in the patch's own coordinates, trimmed where it goes around the side
    fn decal(&self, s: &mut Stack, p: &Patch, c: [f64; 2], shape: impl Fn(f64) -> [f64; 2], n: usize) {
        let cam = &self.view.cam;
        let at = |u: f64, v: f64| { let q = p.sample(u.rem_euclid(1.0), v); Corner { p: self.view.at(q.p), facing: dot(q.n, norm(sub(cam.eye, q.p))) - 0.03, light: 0.0 } };
        let mid = at(c[0], c[1]);
        // Two rings, because the skin bends under a large shape
        let ring = |i: usize, k: f64| { let o = shape((i % n) as f64 / n as f64); at(c[0] + o[0] * k, c[1] + o[1] * k) };
        for i in 0..n {
            let (a, b, x, y) = (ring(i, 0.5), ring(i + 1, 0.5), ring(i, 1.0), ring(i + 1, 1.0));
            for t in [[mid, a, b], [a, x, y], [a, y, b]] { lay(s, &trim(&t, |q| q.facing)); }
        }
    }

    /// Light from behind shows on one side of whoever stands in front of it, a little wider the larger they are. `size` in pixels.
    fn rim(&self, size: f64) -> f64 { clamp(0.013 * size, 2.0, 8.0) }
    fn hot(&self) -> f64 { if self.paints.behind { 1.0 } else { 0.0 } }

    pub fn creature(&self, st: &mut Stack, which: usize) {
        let (a, v) = (&self.state.actors[which], &self.view);
        let mid = v.px(a.middle);
        if !(mid[2] > 0.45) || a.patches.is_empty() { return; }
        let u = a.scale * v.unit(mid[2]);
        let near = clamp(u / st.k / 300.0, 0.22, 1.0);
        let start = st.sheets.len();
        let seed = 400 + which as i64 * 100;
        let h = |i: i64| hash(st.pose, seed + i) * 2.0 - 1.0;
        // The puppet shifts as one, its parts only slightly against each other
        (st.about, st.push) = ([mid[0], mid[1]], [h(1) * 0.7 * near, h(2) * 0.5 * near, h(3) * 0.004]);
        let zoom = clamp(self.plan.open.px(a.middle)[2].max(0.5) / mid[2], 0.4, 2.5);
        let cut = Cut { seed, warp: 1.3 * near, jitter: 0.35 * near, turn: 0.0025, boil: 0.45 * near, dark: 0.42, gap: 7.0 * near.max(0.5), pin: Some([mid[0], mid[1]]), spin: lean(&v.cam, a.up), zoom, relief: 6.0 * near.max(0.5), edge: if self.paints.lightbox { 2.0 } else { 1.0 }, rim: self.rim(u / st.k), hot: self.hot(), ..Cut::default() };
        let hand = Hand { cut, u, near };
        // Paper is light but not that light: a prop on a head hops only a little
        let props: Vec<Prop> = self.state.props.iter().enumerate().filter(|(_, h)| h.owner == Some(which) && h.mode != PropMode::Air).map(|(i, h)| {
            let mut h = h.clone();
            let hop = if h.mode == PropMode::Worn { self.plan.rest.get(&(i, which)).map_or(0.0, |r| (lift(&h, a) - r - 0.01).max(0.0) * 0.8 * h.scale) } else { 0.0 };
            if hop > 0.0 { let d = mul(a.up, -hop); h.p = add(h.p, d); for q in h.patches.iter_mut().flat_map(|p| &mut p.p) { *q = add(*q, d); } }
            h
        }).collect();
        let (worn, held): (Vec<&Prop>, Vec<&Prop>) = props.iter().partition(|h| h.mode == PropMode::Worn);
        let mut shine = vec![];
        match a.body {
            // With something growing on it, a body on arms is made of parts like any other
            Body::Armed if a.patches.iter().any(|p| matches!(p.piece, Piece::Made(_))) => { self.arms(st, which, &hand); self.made(st, which, &worn, &hand); }
            Body::Armed => { self.arms(st, which, &hand); self.armed(st, which, &worn, &hand); for h in &worn { self.prop(st, h, &hand); } }
            Body::Made => self.made(st, which, &worn, &hand),
            Body::Built => {
                shine = self.built(st, &a.patches, hand.u / a.scale, 0.2 * a.scale, &hand);
                let ink = self.inks(a.tint);
                for (i, e) in eyes_of(a).iter().enumerate() { self.eye(st, e, ink, &hand, hand.cut.seed + 60 + i as i64 * 10); }
                for h in &worn { self.prop(st, h, &hand); }
            }
        }
        for h in held { self.prop(st, h, &hand); }
        st.steady();
        st.lift(start, clamp(u / st.k * 0.07, 8.0, 30.0), 1.5 + clamp(u / st.k * 0.07, 8.0, 30.0) * 0.62, 0.36);
        // Light spreads behind whatever shines. It is no paper, so it has no part in the shadow of the rest.
        for (at, r, strength) in shine {
            let n = st.sheets.len();
            st.glow((1.4 * r / st.k.max(1e-6)).min(50.0), 0.5 * strength, seed + 90, |s| s.disc(at, 1.3 * r, 1.3 * r, 0.0, 30)); // a table is cut 130 pixels around a sheet
            if st.sheets.len() > n { st.sheets[start..].rotate_right(1); }
        }
        // At night a little of the lamp gathers around everybody, or a dark one would be lost before the trees
        if self.paints.lightbox {
            let n = st.sheets.len();
            st.glow(60.0, mix(0.16, 0.3, self.paints.alike(a.tint)), seed + 98, |s| s.disc([mid[0], mid[1]], 0.62 * u, 0.62 * u, 0.0, 30));
            if st.sheets.len() > n { st.sheets[start..].rotate_right(1); }
        }
    }

    // ------------------------------------------------------------ hard things
    /// Every part is a piece of paper of its own, and copies that lie next to each other share one.
    /// `unit` is a meter there in pixels, and `usual` how thick a part is that has no line of its own.
    /// Returns where something shines, how wide and how strong.
    fn built(&self, st: &mut Stack, patches: &[Patch], unit: f64, usual: f64, hand: &Hand) -> Vec<(P, f64, f64)> {
        let mut shine = vec![];
        let v = &self.view;
        let mut parts: Vec<(f64, usize)> = patches.iter().enumerate().filter(|(_, p)| matches!(p.piece, Piece::Made(_)) && p.p.iter().all(|&q| v.cam.depth(q) > 0.2)).map(|(i, p)| (p.p.iter().map(|&q| v.cam.depth(q)).sum::<f64>() / p.p.len() as f64, i)).collect();
        // A part that lies on another one is a hair nearer than its middle says
        parts.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        let mut at = 0;
        while at < parts.len() {
            let p = &patches[parts[at].1];
            let mut end = at + 1;
            while end < parts.len() && { let q = &patches[parts[end].1]; q.piece == p.piece && (q.mat, q.tint) == (p.mat, p.tint) } { end += 1; }
            let Piece::Made(k) = p.piece else { unreachable!() };
            let mut ink = self.inks(p.tint);
            if p.mat == Mat::Metal { ink.light = mix3(ink.light, self.paints.lit([1.0; 3]), 0.5); }
            if p.mat == Mat::Light {
                let on = mix3(self.stage.tints().get(p.tint as usize).and_then(|t| t.paint).unwrap_or([1.0, 0.8, 0.4]), [1.0, 0.97, 0.85], 0.35);
                let mix = |c| mix3(c, on, p.glow);
                ink = Inks { skin: mix(ink.skin), dark: mix(ink.dark), light: mix(ink.light), pale: mix(ink.pale) };
                if p.glow > 0.05 {
                    let mid = v.px(mul(p.p.iter().fold([0.0; 3], |m, q| add(m, *q)), 1.0 / p.p.len() as f64));
                    let r = p.p.iter().map(|&q| { let q = v.px(q); (q[0] - mid[0]).hypot(q[1] - mid[1]) }).fold(0.0, f64::max);
                    shine.push(([mid[0], mid[1]], r, p.glow));
                }
            }
            // Thin sticks lie almost flat, or their shadows would be larger than they are
            let size = p.spine.as_ref().map_or(usual, |(_, r)| 2.0 * r.iter().sum::<f64>() / r.len() as f64) * unit / st.k;
            let cut = Cut { seed: hand.cut.seed + 10 + k as i64, gap: clamp(0.35 * size, 1.2, 8.0 * hand.near.max(0.5)), warp: hand.cut.warp * smooth(1.0, 30.0, size), relief: clamp(0.2 * size, 0.5, 5.0), ..hand.cut };
            st.sheet(ink.skin, cut, |s| for (_, i) in &parts[at..end] {
                let p = &patches[*i];
                if p.mat == Mat::Cloth && p.spine.is_none() {
                    // Cloth has two sides, and both look the same
                    let facing = self.corners(p).iter().map(|c| c.facing).sum::<f64>();
                    if facing < 0.0 { self.form(s, &Patch { n: p.n.iter().map(|n| mul(*n, -1.0)).collect(), ..p.clone() }, ink, 0); continue; }
                }
                self.form(s, p, ink, 0);
            });
            at = end;
        }
        shine
    }

    // ---------------------------------------------------------- bodies on arms
    /// Every arm comes out from under the head, also one that reaches up: nothing ever lies across the face
    fn arms(&self, st: &mut Stack, which: usize, hand: &Hand) {
        let a = &self.state.actors[which];
        let v = &self.view;
        let o = hand.cut;
        let seed = o.seed;
        let body = v.cam.depth(a.middle);
        struct Arm<'a> { k: i64, p: &'a Patch, q: Vec<V3>, w: Vec<f64>, z: f64 }
        let mut arms: Vec<Arm> = a.patches.iter().filter_map(|p| {
            let (Piece::Arm(k), Some((line, rad))) = (p.piece, &p.spine) else { return None };
            let q: Vec<V3> = line.iter().map(|&x| v.px(x)).collect();
            let w = rad.iter().zip(&q).map(|(r, q)| r * 1.06 * v.unit(q[2])).collect();
            let inner = &line[line.len().min(4)..line.len().min(20).max(line.len().min(4))];
            let z = inner.iter().map(|&x| v.cam.depth(x)).sum::<f64>() / inner.len().max(1) as f64;
            Some(Arm { k: k as i64, p, q, w, z })
        }).collect();
        arms.sort_by(|x, y| y.z.total_cmp(&x.z));
        let arm = |st: &mut Stack, m: &Arm| {
            let ink = self.inks(m.p.tint);
            let c = mix3(ink.dark, ink.skin, clamp01(0.62 - (m.z - body) / (0.9 * a.scale)));
            // One that reaches up behind the head turns darker, or its elbow would look like a swollen cheek
            let high = m.p.spine.iter().flat_map(|(line, _)| line).map(|&q| dot(sub(q, a.middle), a.up)).fold(f64::MIN, f64::max) / a.scale;
            let c = mix3(if m.k % 2 == 1 { mix3(c, ink.light, 0.28) } else { c }, ink.dark, 0.62 * smooth(-0.1, 0.55, high));
            st.sheet(c, Cut { seed: seed + 10 + m.k, relief: 4.0 * hand.near, ..o }, |s| {
                strip(s, &m.q, &m.w, c, 0.86, self.paints.lamp.from);
                s.up(2.0 * hand.near);
                for d in a.discs.iter().filter(|d| d.piece == m.p.piece) {
                    let f = dot(d.n, norm(sub(v.cam.eye, d.p)));
                    let z = v.px(d.p);
                    let r = d.r * 1.12 * v.unit(z[2]);
                    if f < 0.12 || r < 0.8 * s.k { continue; }
                    let turn = (-dot(d.n, v.cam.u)).atan2(dot(d.n, v.cam.r)) + TAU / 4.0;
                    let flat = 0.45 + 0.55 * f;
                    s.ink(ink.pale).disc([z[0], z[1]], r, r * flat, turn, 12);
                    if r > 3.5 * s.k { s.ink(mix3(ink.pale, ink.dark, 0.3)).disc([z[0], z[1]], r * 0.42, r * 0.42 * flat, turn, 9); }
                }
            });
        };
        for m in &arms { arm(st, m); }
    }
    fn armed(&self, st: &mut Stack, which: usize, worn: &[&Prop], hand: &Hand) {
        let a = &self.state.actors[which];
        let (v, ink) = (&self.view, self.inks(a.tint));
        let (o, u) = (hand.cut, hand.u);
        let seed = o.seed;
        let sets = eyes_of(a);
        let mut eyes: Vec<(usize, EyeSet)> = sets.iter().copied().enumerate().collect();
        let cue = self.plan.cue(which, self.state.t);
        if cue.is_some_and(|c| c.first) { eyes.reverse(); }
        let on = |i: usize| cue.is_none_or(|c| c.eyes.get(i).copied().unwrap_or(true));
        for (i, e) in eyes.iter().filter(|e| !on(e.0)) { self.eye(st, e, ink, hand, seed + 40 + *i as i64 * 10); }

        for h in worn { self.prop_back(st, h, hand); }
        let whole = if self.paints.usual { f64::MAX } else { st.h };
        // Mantle and chin are one piece with one smooth outline
        let of = |piece: Piece| a.patches.iter().filter(move |p| p.piece == piece);
        st.sheet(ink.skin, Cut { seed: seed + 1, gap: 11.0 * hand.near, warp: 2.2 * hand.near, ..o }, |s| {
            let low = mad(a.middle, a.up, -0.36 * a.scale);
            let jaw = v.px(low);
            // How wide it is down there
            let wide = of(Piece::Head).flat_map(|p| (0..p.nv).map(move |j| (p, j * p.nu))).min_by(|x, y| { let far = |(p, k): &(&Patch, usize)| dot(sub(p.p[*k], low), a.up).abs(); far(x).total_cmp(&far(y)) })
                .map_or(0.385, |(p, k)| { let (l, r) = (p.p[k + p.nu / 4], p.p[k + 3 * p.nu / 4]); 0.5 * len(sub(l, r)) / a.scale * 1.037 });
            let tilt = lean(&v.cam, a.up);
            let (sn, cs) = tilt.sin_cos();
            let mut rim: Vec<P> = (0..40).map(|i| { let (y, x) = (i as f64 / 40.0 * TAU).sin_cos(); let (x, y) = (x * wide * u, y * 0.52 * wide * u); [jaw[0] + x * cs - y * sn, jaw[1] + x * sn + y * cs] }).collect();
            for p in of(Piece::Head) { self.skin(s, p, -2.0); rim.extend(p.p.iter().map(|&q| v.at(q))); }
            let hull = Outline::around(&rim, whole);
            hull.fill(s);
            s.ink(ink.dark);
            let from = self.paints.lamp.from;
            hull.crescent(s, 0.17, 1.0, from);
            if !self.paints.behind { s.ink(ink.light).up(2.4 * hand.near); hull.gleam(s, from); }
            s.ink(ink.dark).up(2.2 * hand.near);
            for p in of(Piece::Spot) { s.ink(self.inks(p.tint).dark); self.skin(s, p, 0.1); }
            self.mouth(s, a, ink, hand.near);
        });
        for (i, e) in eyes.iter().filter(|e| on(e.0)) { self.eye(st, e, ink, hand, seed + 40 + *i as i64 * 10); }
    }
    /// A brass fastener holds a limb that is pinned on top of the body
    fn fastener(&self, st: &mut Stack, j: V3, r: f64, cut: Cut) {
        if !(r > 1.6 * st.k) { return; }
        st.sheet(self.paints.lit(hex("#b98432")), Cut { gap: 3.0, warp: 0.2, ..cut }, |s| {
            s.disc([j[0], j[1]], r, r, 0.0, 24);
            s.ink(self.paints.lit(hex("#f3d489"))).up(1.0).disc([j[0] - r * 0.28, j[1] - r * 0.3], r * 0.42, r * 0.42, 0.0, 14);
        });
    }

    // ------------------------------------------------------------------- eyes
    fn eye(&self, st: &mut Stack, set: &EyeSet, ink: Inks, hand: &Hand, seed: i64) {
        let (v, e) = (&self.view, set.state);
        let (o, near) = (hand.cut, hand.near);
        if !(v.px(e.c)[2] > 0.3) { return; }
        let away = dot(e.out, norm(sub(v.cam.eye, e.c)));
        if let Some(p) = set.cup { st.sheet(ink.skin, Cut { seed: seed + 7, gap: 5.0, ..o }, |s| self.skin(s, p, -2.0)); }
        if away < -0.2 { return; }
        let marks = g_core::eyes::marks(e);
        // What shines by itself has room behind it: the dark around it is a hole through the head, and the light is a sheet far below
        let hole = marks.iter().any(|m| m.glow > 0.0) && marks.first().is_some_and(|m| m.role == Role::Dark);
        let cut = Cut { seed, gap: 4.0 * near.max(0.5), warp: 0.6 * near, relief: 5.0 * near.max(0.5), hot: 0.35 * o.hot, ..o };
        if !hole { st.sheet(ink.skin, cut, |s| self.cutouts(s, &marks, ink, near, 0.0)); return; }
        let (dark, light): (Vec<&Mark>, Vec<&Mark>) = marks.iter().partition(|m| m.glow <= 0.0);
        st.sheet(ink.dark, Cut { gap: 0.0, dark: 0.0, edge: 0.0, hot: 0.0, relief: 11.0 * near.max(0.5), ..cut }, |s| self.cutouts(s, &dark.iter().filter(|m| m.role != Role::Lid).copied().cloned().collect::<Vec<_>>(), ink, near, -9.0 * near.max(0.5)));
        for m in light {
            let color = self.paints.mark(m);
            st.sheet(color, Cut { seed: seed + 1, gap: 0.0, dark: 0.0, blur: Some(11.0 * near.max(0.4)), edge: 0.0, hot: 0.0, through: m.glow, halo: 0.55 * m.glow, ..cut }, |s| self.cutouts(s, std::slice::from_ref(m), ink, near, 0.0));
        }
        let lids: Vec<Mark> = dark.iter().filter(|m| m.role == Role::Lid).copied().cloned().collect();
        if !lids.is_empty() { st.sheet(ink.skin, Cut { seed: seed + 2, gap: 3.0 * near, ..cut }, |s| self.cutouts(s, &lids, ink, near, 0.0)); }
    }
    /// Pieces of colored paper, one on the other. `low`: how high the first one lies
    fn cutouts(&self, s: &mut Stack, marks: &[Mark], ink: Inks, near: f64, low: f64) {
        for (i, m) in marks.iter().enumerate() {
            s.ink(if m.role == Role::Lid { ink.skin } else { self.paints.mark(m) }).up(low + 1.9 * near * i as f64);
            let p: Vec<P> = m.line.iter().map(|q| self.view.at(*q)).collect();
            for i in 0..p.len() / 2 - 1 { let k = p.len() - 1 - i; s.quad(p[i], p[i + 1], p[k - 1], p[k]); }
        }
    }
    fn mouth(&self, s: &mut Stack, a: &Actor, ink: Inks, near: f64) {
        for m in &a.mouths { self.cutouts(s, &g_core::eyes::mouth_marks(m), ink, near, 0.0); }
    }

    // ----------------------------------------------------------- made bodies
    fn made(&self, st: &mut Stack, which: usize, props: &[&Prop], hand: &Hand) {
        let (a, v, o) = (&self.state.actors[which], &self.view, hand.cut);
        let cue = self.plan.cue(which, self.state.t);
        let depth = |p: &Patch| { let n = (p.p.len() / 40).max(1); let q: Vec<f64> = p.p.iter().step_by(n).map(|&x| v.cam.depth(x)).collect(); q.iter().sum::<f64>() / q.len() as f64 };
        let sets = eyes_of(a);
        // What an eye stands on belongs to the eye
        let is_mass = |p: &Patch| matches!(p.piece, Piece::Made(_) | Piece::Head) && p.mat == Mat::Skin && p.spine.is_none() && !sets.iter().any(|s| s.cup.is_some_and(|c| std::ptr::eq(c, p)));
        // Faces live on the mass closest to the eyes, or to the mouth
        let look = sets.first().map(|e| e.stem.and_then(|i| a.patches[i].spine.as_ref()).map_or(e.state.c, |(line, _)| line[0])).or_else(|| a.mouths.first().map(|m| m.c)).unwrap_or(a.top);
        let far = |p: &Patch| p.p.iter().map(|q| len(sub(*q, look))).fold(f64::MAX, f64::min);
        let head = a.patches.iter().enumerate().filter(|(i, p)| is_mass(p) && !shell_at(&a.patches, *i)).min_by(|x, y| far(x.1).total_cmp(&far(y.1))).map(|x| x.1);
        // A face can also sit at the end of a neck
        let neck = (0..a.patches.len()).filter(|i| matches!(a.patches[*i].piece, Piece::Made(_)) && !sets.iter().any(|s| s.stem == Some(*i)))
            .filter_map(|i| a.patches[i].spine.as_ref().map(|(line, rad)| (line.iter().zip(rad).map(|(q, r)| len(sub(*q, look)) - r).fold(f64::MAX, f64::min), i)))
            .min_by(|x, y| x.0.total_cmp(&y.0)).filter(|(d, _)| sets.first().is_none_or(|e| e.stem.is_none()) && head.is_none_or(|h| far(h) > d.max(0.03 * a.scale))).map(|x| x.1);
        // The head end of a long body, not the middle of it
        let hz = v.cam.depth(look);
        let head_z = head.map_or(hz, |p| if p.nv > 45 { depth(p) } else { depth(p).min(hz + 0.4 * a.scale) });
        let mut parts: Vec<(f64, usize, Part)> = Vec::new();
        let masses: Vec<(f64, &Patch)> = a.patches.iter().enumerate().filter(|(i, p)| is_mass(p) && !shell_at(&a.patches, *i)).map(|(_, p)| (depth(p), p)).collect();
        // The mass a limb grows out of, and how much the skin faces up at that place
        let grows = |q: V3| masses.iter().map(|(z, p)| { let k = (0..p.p.len()).map(|i| (len(sub(p.p[i], q)), i)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0)); (k.0, *z, dot(p.n[k.1], a.up)) }).min_by(|a, b| a.0.total_cmp(&b.0));
        // A beak comes out between the eyes: over the farther one and from under the nearer one, or over both when it points at us
        let beak = |line: &[V3]| beaked(a, line) && dot(sub(line[line.len() - 1], line[0]), v.cam.f) < 0.3 * len(sub(line[line.len() - 1], line[0]));
        let mut i = 0;
        while i < a.patches.len() {
            let p = &a.patches[i];
            if shell_at(&a.patches, i) {
                // Its lower edge sits behind the back that carries it, unless the back is turned to us
                let back = cue.is_none_or(|c| c.shell);
                let z = match masses.first() { Some((z, m)) if m.nv > 45 => if back { z + 0.01 } else { z.min(depth(p)) - 0.01 }, Some(_) if back => masses.iter().map(|m| m.0).fold(depth(p), f64::max) + 0.01, _ => depth(p) - 0.12 * a.scale };
                parts.push((z, i, Part::Shell(&a.patches[i..i + 3])));
                i += 3;
                continue;
            }
            if let (Piece::Made(_), Some((line, _))) = (p.piece, &p.spine) {
                if let Some(e) = sets.iter().find(|s| s.stem == Some(i)) {
                    let z = v.cam.depth(e.state.c);
                    // Stalks come up from behind the head, so no seam shows. Under a prop they bend forward, in front of everything.
                    let order = 1e-3 * (z / head_z.max(0.1)).min(2.0);
                    parts.push((if props.is_empty() { head_z + 0.002 + order } else { -order }, i, Part::Stalk(p)));
                    if !props.is_empty() { parts.push((-order - 1e-7, i, Part::Eye(*e, i as i64))); }
                } else {
                    let half = &line[..line.len().div_ceil(2)];
                    let z = half.iter().map(|&x| v.cam.depth(x)).sum::<f64>() / half.len().max(1) as f64;
                    // Legs come out from under a body and ears from behind a head. Only wings and arms are pinned on, and only on our side.
                let z = match grows(line[1.min(line.len() - 1)]) { _ if beak(line) => head_z - if cue.is_some_and(|c| c.beak) { 0.0035 } else { 0.00295 }, Some((_, m, up)) if up < -0.25 || up > 0.55 => z.max(m + 0.02), _ => z };
                    parts.push((z, i, Part::Limb(p, !beak(line) && grows(line[0]).is_some_and(|m| z < m.1))));
                }
            } else if is_mass(p) {
                parts.push((depth(p), i, Part::Mass(p)));
            }
            i += 1;
        }
        let on_top = head_z;
        let head_z = neck.and_then(|n| parts.iter().find(|p| p.1 == n)).map_or(head_z, |p| p.0);
        for (k, e) in sets.iter().enumerate() {
            // One at the end of a stalk that faces us hangs in front of the head when it sleeps
            if e.stem.is_some() && !props.is_empty() { continue; }
            let on = cue.is_none_or(|c| c.eyes.get(k).copied().unwrap_or(true));
            let z = if (k == 0) == cue.is_some_and(|c| c.first) { 0.0 } else { 1e-4 };
            parts.push((if on { head_z - 0.003 + z } else { head_z + 0.002 + z }, e.state.patches.start, Part::Eye(*e, k as i64)));
        }
        parts.push((head_z - 1e-4, 0, Part::Face));
        // A prop goes on last, over ears and tufts
        let top = parts.iter().filter(|p| matches!(p.2, Part::Limb(..))).map(|p| p.0).fold(on_top.min(head_z), f64::min);
        for h in props {
            parts.push((top.min(v.cam.depth(h.p)) - 0.004, a.patches.len(), Part::Prop(h)));
            parts.push((head_z + 0.0015, a.patches.len() + 1, Part::PropBack(h)));
        }
        parts.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));

        let body = v.cam.depth(a.middle);
        let pattern = if self.paints.usual { None } else { Some(hash(a.name.bytes().fold(7, |h: i64, b| (h * 31 + b as i64) % 65521), 650)) };
        let bare = !parts.iter().any(|p| matches!(p.2, Part::Shell(_))) && masses.len() == 1;
        for (z, i, part) in &parts {
            let seed = o.seed + 10 + *i as i64;
            match part {
                Part::Mass(p) => {
                    let ink = self.inks(p.tint);
                    st.sheet(ink.skin, Cut { seed, gap: 9.0 * hand.near.max(0.5), warp: 1.8 * hand.near, ..o }, |s| {
                        self.form(s, p, ink, 0);
                        self.marks(s, p, ink, hand, bare, pattern);
                        // Spots lie on the mass they are closest to
                        for q in a.patches.iter().filter(|q| q.piece == Piece::Spot) {
                            let c = q.p[0];
                            let near = |m: &Patch| m.p.iter().map(|x| len(sub(*x, c))).fold(f64::MAX, f64::min);
                            if masses.iter().any(|m| !std::ptr::eq(m.1, *p) && near(m.1) < near(p)) { continue; }
                            s.ink(self.inks(q.tint).dark).up(1.2 * hand.near);
                            self.skin(s, q, 0.1);
                        }
                    });
                }
                Part::Shell(p) => self.shell(st, p, Cut { seed, gap: 9.0 * hand.near.max(0.5), ..o }, hand),
                Part::Limb(p, pinned) => { let ink = self.inks(p.tint); self.limb(st, p, mix3(ink.dark, ink.skin, clamp01(0.7 - (z - body) / (0.6 * a.scale))), Cut { seed, ..o }, !pinned);
                    // On our side of the body it is a puppet's leg or wing, so it gets a puppet's joint
                    if let (Some((line, rad)), true) = (&p.spine, pinned) {
                        if !jointed(self.stage.film(), &a.name, p.piece) { continue; }
                        let k = 1.min(line.len() - 1);
                        let j = v.px(line[k]);
                        self.fastener(st, j, (0.42 * rad[k]).min(0.035 * a.scale) * v.unit(j[2]) * smooth(0.1, 0.24, (body - j[2]) / a.scale), Cut { seed: seed + 50, ..o });
                    }
                }
                Part::Stalk(p) => {
                    let ink = self.inks(p.tint);
                    let front = !props.is_empty();
                    self.limb(st, p, ink.skin, Cut { seed, gap: if front { 2.5 } else { 5.0 } * hand.near.max(0.5), ..o }, front);
                }
                Part::Eye(e, k) => self.eye(st, e, self.inks(a.patches[e.state.patches.start + g_core::eyes::EYE - 1].tint), hand, o.seed + 60 + k * 10),
                Part::Face => {
                    let ink = self.inks(neck.map(|n| a.patches[n].tint).or(head.map(|h| h.tint)).unwrap_or(a.tint));
                    st.sheet(ink.skin, Cut { seed: o.seed + 3, gap: 2.0, warp: 0.5 * hand.near, ..o }, |s| self.mouth(s, a, ink, hand.near));
                }
                Part::PropBack(h) => self.prop_back(st, h, hand),
                Part::Prop(h) => self.prop(st, h, hand),
            }
        }
    }

    /// `slim`: the foot tapers off, so it can be glued on top of a head
    fn limb(&self, st: &mut Stack, p: &Patch, ink: V3, cut: Cut, slim: bool) {
        let Some((line, rad)) = &p.spine else { return };
        let q: Vec<V3> = line.iter().map(|&x| self.view.px(x)).collect();
        let mut w: Vec<f64> = rad.iter().zip(&q).map(|(r, q)| r * 1.04 * self.view.unit(q[2])).collect();
        if slim { let n = w.len(); let thin = w[n / 2]; for (i, w) in w.iter_mut().enumerate().take(n / 2) { *w = thin * (0.55 + 0.45 * i as f64 / (n / 2) as f64); } }
        st.sheet(ink, cut, |s| strip(s, &q, &w, ink, 0.84, self.paints.lamp.from));
    }

    /// Belly and back of a body. Which way is up is known from how the patch is laid out.
    /// `kind`, 0 to 1, chooses a pattern: if everybody had the same one, they would all be one family.
    fn marks(&self, s: &mut Stack, p: &Patch, ink: Inks, hand: &Hand, bare: bool, kind: Option<f64>) {
        let egg = |w: f64, h: f64| move |t: f64| { let (y, x) = (t * TAU).sin_cos(); [x * w, y * h] };
        // Pointed at both ends, like one snip on either side of a fold
        let leaf = |w: f64, h: f64| move |t: f64| { let (y, x) = (t * TAU).sin_cos(); [x * w, y * h * (1.0 - 0.7 * x * x)] };
        s.up(2.4 * hand.near);
        let (long, round) = (p.nu == 33 && p.nv > 30, p.nu == 41);
        if !long && !round { return; }
        // In one row each: around the back from side to side, all of it over the belly line
        let rows = |s: &mut Stack, at: &[f64], n: i64, (w, h): (f64, f64)| for (j, v) in at.iter().enumerate() { for i in 0..n {
            let u = ((i as f64 + 0.5 * (1 + j % 2) as f64) / n as f64 - 0.5) * 0.86;
            self.decal(s, p, [u, *v], leaf(w, h * (1.0 - 0.5 * (2.0 * u).powi(2))), 14);
        } };
        match kind {
            Some(k) if k < 0.2 => {} // Some are just one good piece of paper
            Some(k) if k < 0.4 => { // Bands across the back, cut to a point
                s.ink(ink.dark);
                let at: &[f64] = if long { &[0.1, 0.19, 0.28, 0.37, 0.46] } else { &[0.2, 0.32, 0.44] };
                for (i, v) in at.iter().enumerate() { let k = (v * TAU / 2.0).sin().sqrt(); self.decal(s, p, [0.0, *v], leaf(if i % 2 == 0 { 0.27 } else { 0.21 } * k, if long { 0.02 } else { 0.036 }), 28); }
            }
            Some(k) if k < 0.6 => { // Rows of snips
                s.ink(mix3(ink.skin, ink.dark, 0.75));
                if long { rows(s, &[0.12, 0.2, 0.28, 0.36, 0.44], 7, (0.034, 0.02)); } else { rows(s, &[0.2, 0.3, 0.4, 0.5], 8, (0.034, 0.028)); }
            }
            Some(k) if k < 0.8 => { // One blanket over the back
                s.ink(mix3(ink.skin, ink.dark, 0.62));
                self.decal(s, p, [0.0, if long { 0.28 } else { 0.27 }], egg(0.2, if long { 0.15 } else { 0.17 }), 36);
            }
            _ if long => {
                // A long body: a pale sole, and saddles down the back if nothing sits there
                s.ink(mix3(ink.skin, ink.pale, 0.55));
                let wide = |v: f64| 0.16 * (1.0 - ((v - 0.33) / 0.34).powi(2)).max(0.0).sqrt() - 0.004;
                let mut c = self.corners(p);
                for (i, c) in c.iter_mut().enumerate() { c.light = wide((i / p.nu) as f64 / (p.nv - 1) as f64) - ((i % p.nu) as f64 / (p.nu - 1) as f64 - 0.5).abs(); }
                each(p, |t| lay(s, &trim(&trim(&t.map(|i| c[i]), |q| q.light), |q| q.facing)));
                s.ink(ink.dark);
                if bare { for i in 0..3 { let v = 0.13 + i as f64 * 0.1; let k = (v * TAU / 2.0).sin().sqrt(); self.decal(s, p, [0.0, v], egg(0.095 * k, 0.032), 20); } }
            }
            _ => {
                // A round body: a bib low on the front, freckles on the back
                s.ink(mix3(ink.skin, ink.pale, 0.5));
                self.decal(s, p, [0.5, 0.74], egg(0.17, 0.2), 36);
                s.ink(ink.dark);
                for (i, (u, v)) in [(0.02, 0.24), (-0.07, 0.36), (0.1, 0.37), (0.0, 0.47), (-0.13, 0.5), (0.16, 0.52)].into_iter().enumerate() { let k = 1.0 - 0.09 * i as f64; self.decal(s, p, [u, v], egg(0.03 * k, 0.034 * k), 12); }
            }
        }
    }

    /// A coiled shell. Rings are laid from the far side to the near one, with growth bands in turns of two papers.
    fn shell(&self, st: &mut Stack, p: &[Patch], cut: Cut, hand: &Hand) {
        let (coil, ink) = (&p[0], self.inks(p[0].tint));
        let trim_ink = self.inks(p[1].tint);
        let c = self.corners(coil);
        let z: Vec<f64> = coil.p.iter().map(|&q| self.view.cam.depth(q)).collect();
        let rows = coil.nv - 1;
        let mut quads: Vec<(f64, usize, usize)> = (0..rows).flat_map(|j| (0..coil.nu - 1).map(move |i| (j, i))).map(|(j, i)| { let k = j * coil.nu + i; ((z[k] + z[k + coil.nu + 1]) / 2.0, j, i) }).filter(|&(_, j, i)| [0, 1, coil.nu, coil.nu + 1].iter().any(|o| c[j * coil.nu + i + o].facing > 0.0)).collect();
        quads.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        st.sheet(ink.dark, cut, |s| {
            // No holes, whatever happens above, and none in the middle either
            let ring = |j: usize| { let q = &c[j * coil.nu..(j + 1) * coil.nu - 1]; let n = q.len() as f64; q.iter().fold([0.0; 2], |a, q| [a[0] + q.p[0] / n, a[1] + q.p[1] / n]) };
            for j in rows.saturating_sub(26)..rows { s.tri(ring(0), ring(j), ring(j + 1)); }
            each(coil, |t| lay(s, &t.map(|i| c[i])));
            for &(_, j, i) in &quads {
                let k = j * coil.nu + i;
                // Bands follow the coil and get narrower toward its heart
                let turn = (1.0 - j as f64 / rows as f64).powf(0.7) * 15.0;
                let band = if turn.fract() < 0.34 { mix3(ink.skin, ink.dark, 0.55) } else { ink.skin };
                let high = 1.0 + 5.0 * j as f64 / rows as f64;
                for t in [[k, k + 1, k + coil.nu + 1], [k, k + coil.nu + 1, k + coil.nu]] {
                    let t = trim(&t.map(|i| c[i]), |q| q.facing);
                    s.ink(band).up(high * hand.near);
                    lay(s, &t);
                    s.ink(mul(band, 0.8));
                    lay(s, &trim(&t, |q| -0.05 - q.light));
                    s.ink(mix3(band, ink.pale, 0.42));
                    lay(s, &trim(&t, |q| q.light - 0.84));
                }
            }
            s.ink(mix3(trim_ink.dark, self.paints.lit(hex("#5b1f30")), 0.25));
            for q in &p[1..] { s.up(6.4 * hand.near); self.skin(s, q, 0.12); }
        });
    }

    // ------------------------------------------------------------------- props
    /// Something without a crown to look under is put together like anything built
    fn capped(h: &Prop) -> bool { h.patches.iter().any(|p| p.piece == Piece::Cap) }
    fn prop_look(&self, h: &Prop, hand: &Hand) -> (Inks, V3, V3, V3, Cut, bool) {
        let v = &self.view;
        let which = self.state.props.iter().position(|o| std::ptr::eq(o, h)).unwrap_or(0);
        let c = v.at(h.p);
        let tint = self.stage.tints().get(h.tint as usize);
        let felt0 = tint.and_then(|t| t.felt).unwrap_or_else(|| hex("#2c3660"));
        let band = self.paints.lit(tint.and_then(|t| t.band).unwrap_or_else(|| hex("#f0dcb4")));
        let felt = self.paints.lit(felt0);
        let brim = self.paints.lit(mix3(felt0, [0.45, 0.5, 0.75], 0.14));
        let shade = Inks { skin: felt, dark: mix3(felt, [0.05, 0.05, 0.14], 0.3), light: self.paints.lit(mix3(felt0, [0.75, 0.72, 0.85], 0.2)), pale: felt };
        // On a head the choice between top and lining is made once per shot, or a nod would flip the prop over
        let over = overlook(h, v);
        let above = if h.mode == PropMode::Air { over > UNDER } else if over > 0.0 { true } else if over < -0.45 { false } else { !self.plan.under.contains(&which) };
        (shade, band, brim, mix3(felt, [0.05, 0.05, 0.12], 0.5), Cut { pin: Some(c), spin: lean(&v.cam, h.up), ..hand.cut }, above)
    }
    /// From below, the far side of a worn prop and its lining are behind the head
    fn prop_back(&self, st: &mut Stack, h: &Prop, hand: &Hand) {
        let (_, _, brim, lining, o, above) = self.prop_look(h, hand);
        if above || !Self::capped(h) { return; }
        st.sheet(mul(brim, 0.86), Cut { seed: o.seed + 74, ..o }, |s| {
            for p in h.patches.iter().filter(|p| p.piece == Piece::Rim) { self.skin(s, p, -2.0); }
            s.ink(lining);
            for p in h.patches.iter().filter(|p| p.piece == Piece::Inside) { self.skin(s, p, -2.0); }
        });
    }
    /// A prop shows its top or its lining depending on how it tumbles
    fn prop(&self, st: &mut Stack, h: &Prop, hand: &Hand) {
        let z = self.view.px(h.p)[2];
        if !(z > 0.45) { return; }
        let rest = |st: &mut Stack| { self.built(st, &h.patches, self.view.unit(z), 0.15 * h.scale, &Hand { cut: Cut { seed: hand.cut.seed + 76, ..hand.cut }, ..*hand }); };
        if !Self::capped(h) { rest(st); return; }
        let (shade, band, brim_ink, lining, o, above) = self.prop_look(h, hand);
        let worn = h.mode == PropMode::Worn;
        let part = |piece: Piece| h.patches.iter().filter(move |p| p.piece == piece);
        let crown = |st: &mut Stack| st.sheet(shade.skin, Cut { seed: o.seed + 70, warp: 1.6 * hand.near, ..o }, |s| {
            for p in part(Piece::Cap) { self.form(s, p, shade, 2); }
            s.ink(band).up(2.6 * hand.near);
            for p in part(Piece::Wrap) { self.skin(s, p, 0.05); }
        });
        // Only the half of a ring on our side
        let front = |s: &mut Stack, p: &Patch| {
            let (mut c, middle) = (self.corners(p), self.view.cam.depth(h.p));
            for (c, q) in c.iter_mut().zip(&p.p) { c.light = middle - self.view.cam.depth(*q); }
            each(p, |t| lay(s, &trim(&t.map(|i| c[i]), |q| q.light)));
        };
        let brim = |st: &mut Stack| st.sheet(brim_ink, Cut { seed: o.seed + 72, ..o }, |s| {
            if above || !worn { for p in part(Piece::Rim) { self.skin(s, p, -2.0); } return; }
            s.ink(lining);
            for p in part(Piece::Inside) { front(s, p); }
            s.ink(brim_ink).up(1.5 * hand.near);
            for p in part(Piece::Rim) { front(s, p); }
        });
        if above { brim(st); crown(st); rest(st); return; }
        crown(st);
        rest(st);
        brim(st);
        if !worn { st.sheet(lining, Cut { seed: o.seed + 73, gap: 2.0, ..o }, |s| for p in part(Piece::Inside) { self.skin(s, p, -2.0); }); }
    }
    /// A prop on its own, in the air
    pub fn flying(&self, st: &mut Stack, which: usize) {
        let h = &self.state.props[which];
        let c = self.view.px(h.p);
        if !(c[2] > 0.45) { return; }
        let u = h.scale * self.view.unit(c[2]);
        let near = clamp(u / st.k / 300.0, 0.22, 1.0);
        let start = st.sheets.len();
        let cut = Cut { seed: 1400 + which as i64 * 100, warp: 1.3 * near, jitter: 0.5 * near, turn: 0.004, boil: 0.45 * near, dark: 0.42, gap: 7.0 * near.max(0.5), zoom: clamp(self.plan.open.px(h.p)[2].max(0.5) / c[2], 0.4, 2.5), relief: 6.0 * near.max(0.5), rim: self.rim(u / st.k), hot: self.hot(), ..Cut::default() };
        self.prop(st, h, &Hand { cut, u, near });
        st.lift(start, clamp(u / st.k * 0.09, 10.0, 34.0), 16.0, 0.32);
    }
}

/// How high a prop is over the head, in prop sizes
pub fn lift(h: &Prop, a: &Actor) -> f64 { dot(sub(h.p, a.top), a.up) / h.scale.max(1e-6) }
/// How far the lens looks down on a prop. A little from below still shows it from above, as people draw it.
pub fn overlook(h: &Prop, v: &View) -> f64 { dot(h.up, norm(sub(v.cam.eye, h.p))) }
pub const UNDER: f64 = -0.16;
/// How much farther away a shell is than its owner's face, in body sizes
fn shell_lag(a: &Actor, cam: &Cam) -> Option<f64> {
    let shell = (0..a.patches.len()).find(|&i| shell_at(&a.patches, i))?;
    let middle = |p: &Patch| { let n = (p.p.len() / 40).max(1); let q = p.p.iter().step_by(n); let c = q.len().max(1) as f64; q.map(|&x| cam.depth(x)).sum::<f64>() / c };
    let face = a.mouths.first().map(|m| m.c).or(a.eyes.first().map(|e| e.c)).map(|p| cam.depth(p))?;
    Some((middle(&a.patches[shell]) - face) / a.scale)
}

/// Arms, legs and wings hang on a joint. On a neck, which carries a part, or a snout, which is alone in front, the fastener
/// would look like one more eye.
/// The script decides, not the pose, so a fastener never comes or goes while a limb swings.
pub fn jointed(film: &Film, name: &str, piece: Piece) -> bool {
    let Some(Kind::Made { make }) = film.place.things.iter().find(|t| t.name == name).map(|t| &t.kind) else { return true };
    let (Some(make), Piece::Made(i)) = (film.make(make), piece) else { return true };
    let Some(limb) = make.parts.get(i as usize) else { return true };
    let snout = limb.on.as_ref().is_some_and(|on| on.1 == Side::Front) && !matches!(limb.shape, Shape::Limb { count: 2.., .. });
    !snout && !make.parts.iter().any(|p| p.on.as_ref().is_some_and(|on| on.0 == limb.name))
}

/// A limb that comes out between the eyes and points ahead
fn beaked(a: &Actor, line: &[V3]) -> bool {
    let ([e, o, ..], Some(&tip)) = (&a.eyes[..], line.last()) else { return false };
    let (q, d) = (line[line.len() / 3], sub(tip, line[0]));
    let near = |e: &EyeState| len(sub(e.c, q)) < 3.2 * e.r;
    near(e) && near(o) && dot(norm(d), a.fwd) > 0.5
}
/// Above zero the first eye should lie on the second, because it is nearer
fn overlap(a: &Actor, cam: &Cam) -> f64 {
    let [e, o, ..] = &a.eyes[..] else { return 0.0 };
    let d = sub(o.c, e.c);
    1.6 * dot(d, cam.f) / len(d).max(1e-6)
}
/// Choices about a character that would flicker if every pose made them by itself
#[derive(Clone, Debug, PartialEq)]
pub struct Cue { /** depth of the strip it stands on */ pub stand: f64, /** eyes that lie on the head, not behind it */ pub eyes: Vec<bool>, /** the first eye overlaps the second */ pub first: bool, /** the shell is behind the body */ pub shell: bool, /** the beak lies on both eyes */ pub beak: bool }
/// What the choices are made from
pub struct Clue { pub stand: f64, pub eyes: Vec<f64>, pub first: f64, pub shell: f64, /** how much the beak points at us */ pub beak: f64 }
pub fn clue(a: &Actor, cam: &Cam, stand: f64) -> Clue {
    let beak = if a.body == Body::Made { a.patches.iter().filter_map(|p| p.spine.as_ref()).find(|(line, _)| beaked(a, line)).map_or(0.0, |(line, _)| -dot(norm(sub(line[line.len() - 1], line[0])), cam.f)) } else { 0.0 };
    Clue { stand, beak, eyes: a.eyes.iter().map(|e| dot(e.out, norm(sub(cam.eye, e.c)))).collect(), first: overlap(a, cam), shell: shell_lag(a, cam).unwrap_or(1.0) }
}
/// A choice only changes when there is a good reason to
pub fn cues(clues: &[Clue]) -> Vec<Cue> {
    let hold = |on: &mut Option<bool>, x: f64, lo: f64, hi: f64| { let now = if x > hi { true } else if x < lo { false } else { on.unwrap_or(x > (lo + hi) / 2.0) }; *on = Some(now); now };
    let n = clues.iter().map(|c| c.eyes.len()).max().unwrap_or(0);
    let (mut eyes, mut first, mut shell, mut beak) = (vec![None; n], None, None, None);
    clues.iter().enumerate().map(|(i, c)| {
        let around = &clues[i.saturating_sub(3)..(i + 4).min(clues.len())];
        Cue {
            stand: around.iter().map(|c| c.stand).fold(f64::MAX, f64::min),
            eyes: eyes.iter_mut().enumerate().map(|(k, on)| hold(on, c.eyes.get(k).copied().unwrap_or(1.0), -0.04, 0.24)).collect(),
            first: hold(&mut first, c.first, -0.2, 0.2),
            shell: hold(&mut shell, c.shell, -0.4, -0.15),
            beak: hold(&mut beak, c.beak, 0.5, 0.66),
        }
    }).collect()
}

fn shell_at(p: &[Patch], i: usize) -> bool { p[i].mat == Mat::Skin && p[i].spine.is_none() && p.get(i + 1).is_some_and(|q| q.mat == Mat::Spot && q.nu == 5 && q.piece == p[i].piece) && p.get(i + 2).is_some_and(|q| q.mat == Mat::Spot && q.nu == 5) }

/// Contours of a tone follow the form, not the triangles it is made of
fn soften(p: &Patch, c: &mut [Corner]) {
    let (nu, nv) = (p.nu, p.nv);
    if nu < 4 || c.len() < nu * nv { return; }
    let closed = len(sub(p.p[nu * (nv / 2)], p.p[nu * (nv / 2) + nu - 1])) < 1e-6;
    for _ in 0..if nv > 45 { 9 } else { 4 } {
        let old: Vec<f64> = c.iter().map(|q| q.light).collect();
        for j in 0..nv { for i in 0..nu {
            let (l, r) = if closed { (if i == 0 { nu - 2 } else { i - 1 }, if i + 1 == nu { 1 } else { i + 1 }) } else { (i.saturating_sub(1), (i + 1).min(nu - 1)) };
            let (a, b) = (j.saturating_sub(1), (j + 1).min(nv - 1));
            c[j * nu + i].light = 0.4 * old[j * nu + i] + 0.15 * (old[j * nu + l] + old[j * nu + r] + old[a * nu + i] + old[b * nu + i]);
        } }
    }
}

fn each(p: &Patch, mut f: impl FnMut([usize; 3])) {
    for j in 0..p.nv - 1 { for i in 0..p.nu - 1 { let a = j * p.nu + i; let c = a + p.nu; f([a, a + 1, c + 1]); f([a, c + 1, c]); } }
}

/// Skin of whoever has no color of its own
pub const CORAL: V3 = [238.0 / 255.0, 106.0 / 255.0, 77.0 / 255.0];

/// How far a direction leans to the right on the picture
fn lean(cam: &Cam, up: V3) -> f64 { let (x, y) = (dot(up, cam.r), dot(up, cam.u)); if x.hypot(y) < 0.2 { 0.0 } else { x.atan2(y) } }

/// A limb as a folded strip: the side away from the lamp is a tone darker
fn strip(s: &mut Stack, q: &[V3], w: &[f64], ink: V3, dark: f64, from: P) {
    let p: Vec<P> = q.iter().map(|z| [z[0], z[1]]).collect();
    s.ink(ink).up(0.0).ribbon(&p, w, true);
    let n = p.len();
    if n < 3 { return; }
    let edge = |i: usize| {
        let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(n - 1)]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        let o = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
        let turned = o[0] * from[0] + o[1] * from[1];
        let k = -turned.signum() * w[i];
        let deep = 1.0 - 0.62 * smooth(0.12, 0.95, turned.abs());
        ([p[i][0] + o[0] * k, p[i][1] + o[1] * k], [p[i][0] + o[0] * k * deep, p[i][1] + o[1] * k * deep], turned > 0.0)
    };
    s.ink(mul(ink, dark));
    for i in 0..n - 1 {
        let (a, b) = (edge(i), edge(i + 1));
        if a.2 == b.2 { s.quad(a.0, b.0, b.1, a.1); }
    }
}

/// A closed outline around a middle, smoothed, for shapes seen whole from inside
struct Outline { c: P, r: Vec<f64> }
impl Outline {
    /// Corners of one that is as large as this. In front of the lens 72 would show.
    fn corners(size: f64) -> usize { if size > 0.36 { 216 } else { 72 } }
    fn n(&self) -> usize { self.r.len() }
    /// `h`: of the picture, or infinite where nothing may change
    fn around(p: &[P], h: f64) -> Outline {
        let good = || p.iter().filter(|q| q[0].is_finite() && q[1].is_finite());
        let b = good().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let n = Self::corners((b[3] - b[1]) / h);
        let mut r = vec![0.0f64; n];
        for q in good() {
            let (x, y) = (q[0] - c[0], q[1] - c[1]);
            let at = y.atan2(x).rem_euclid(TAU) / TAU * n as f64;
            for i in [at.floor(), at.ceil()] { let i = i as usize % n; r[i] = r[i].max(x.hypot(y)); }
        }
        for _ in 0..if n > 72 { 130 } else { 6 } { r = (0..n).map(|i| { let (a, b) = (r[(i + n - 1) % n], r[(i + 1) % n]); let m = 0.25 * a + 0.5 * r[i] + 0.25 * b; if r[i] == 0.0 { a.max(b) } else { m } }).collect(); }
        Outline { c, r }
    }
    fn at(&self, i: usize, k: f64) -> P { let (y, x) = (i as f64 / self.n() as f64 * TAU).sin_cos(); let r = self.r[i % self.n()] * k; [self.c[0] + x * r, self.c[1] + y * r] }
    fn fill(&self, s: &mut Stack) { let p: Vec<P> = (0..self.n()).map(|i| self.at(i, 1.0)).collect(); for i in 0..p.len() { s.tri(self.c, p[i], p[(i + 1) % p.len()]); } }
    /// Away from the lamp the piece is backed by a darker sheet that peeks out
    fn crescent(&self, s: &mut Stack, deep: f64, k: f64, from: P) {
        let inner = |i: usize| { let (y, x) = (i as f64 / self.n() as f64 * TAU).sin_cos(); 1.0 - deep * smooth(0.05, 1.0, -(x * from[0] + y * from[1])) };
        for i in 0..self.n() { let (a, b) = (inner(i), inner(i + 1)); if a < 1.0 || b < 1.0 { s.quad(self.at(i, k), self.at(i + 1, k), self.at(i + 1, b), self.at(i, a)); } }
    }
    /// A sliver of lighter paper where the lamp lands
    fn gleam(&self, s: &mut Stack, from: P) {
        let on = |i: usize| { let (y, x) = (i as f64 / self.n() as f64 * TAU).sin_cos(); smooth(0.78, 0.99, x * from[0] + y * from[1]) };
        for i in 0..self.n() { let (a, b) = (on(i), on(i + 1)); if a > 0.0 || b > 0.0 { s.quad(self.at(i, 0.9), self.at(i + 1, 0.9), self.at(i + 1, 0.9 - 0.085 * b), self.at(i, 0.9 - 0.085 * a)); } }
    }
}
