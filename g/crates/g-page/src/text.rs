//! Letters as shapes. Fonts come from the system; what comes out is outlines, triangles or masks,
//! so a look can paint, extrude or cut lettering its own way.
//! Everything is measured in ems: x to the right, y up from the baseline.
use fontdb::{Database, ID};
use arveni::model::{Font, Weight};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use ttf_parser::{gpos::{PairAdjustment, PositioningSubtable}, Face, GlyphId, OutlineBuilder, Tag};

pub type P2 = [f64; 2];

/// The voices G letters in. Each is a wish list, because no font is on every computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Voice { /** bold book serif, such as Georgia */ Serif, /** black geometric or rounded sans */ Heavy, /** what a page asks for */ Page(Font, Weight) }
impl Voice {
    fn wishes(self) -> &'static [&'static str] {
        match self {
            Voice::Serif => &["Georgia", "Palatino Linotype", "Palatino", "Constantia", "Cambria", "Charter", "Noto Serif", "Source Serif 4", "Libre Baskerville",
                "DejaVu Serif", "Liberation Serif", "Times New Roman", "Times", "FreeSerif"],
            Voice::Heavy => &["Segoe UI", "Arial Black", "Arial", "Avenir Next", "Arial Rounded MT Bold", "Montserrat", "Poppins", "Nunito", "Inter", "Futura", "Noto Sans",
                "Open Sans", "Roboto", "Ubuntu", "Helvetica Neue", "Liberation Sans", "DejaVu Sans", "FreeSans"],
            Voice::Page(Font::Sans, _) => &["Inter", "Helvetica Neue", "Segoe UI", "Roboto", "Noto Sans", "Open Sans", "Source Sans 3", "Ubuntu", "Arial", "Liberation Sans", "DejaVu Sans", "FreeSans"],
            Voice::Page(Font::Serif, _) => &["Source Serif 4", "Charter", "Georgia", "Palatino Linotype", "Palatino", "Cambria", "Noto Serif", "DejaVu Serif", "Liberation Serif", "Times New Roman", "FreeSerif"],
            Voice::Page(Font::Mono, _) => &["JetBrains Mono", "Cascadia Mono", "SF Mono", "Menlo", "Consolas", "DejaVu Sans Mono", "Liberation Mono", "Courier New", "FreeMono"],
        }
    }
    /// The weight to look for, and how light a font may be in each round of looking
    fn weights(self) -> (u16, [u16; 3]) {
        match self {
            Voice::Serif => (700, [600, 400, 0]), Voice::Heavy => (900, [800, 600, 0]),
            Voice::Page(_, w) => (match w { Weight::Light => 300, Weight::Regular => 400, Weight::Medium => 500, Weight::Bold => 700, Weight::Black => 900 }, [0; 3]),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Glyph {
    pub ch: char,
    /// How far the pen moves on
    pub advance: f64,
    /// Closed outlines, measured from the pen. Holes run the other way: fill with the nonzero rule.
    pub outline: Arc<Vec<Vec<P2>>>,
    /// The box around the outline. Zero when there is nothing to draw.
    pub min: P2, pub max: P2,
}
/// A letter on its line. `x` is where its pen starts, measured from the middle of the line.
#[derive(Clone, Debug)]
pub struct Placed { pub glyph: Arc<Glyph>, pub x: f64 }
impl Placed { /** The middle of the letter's advance */ pub fn mid(&self) -> f64 { self.x + self.glyph.advance / 2.0 } }

#[derive(Clone, Debug)]
pub struct Line {
    /// One entry for every `char` of the text, spaces included, so it lines up with `Title::letters`
    pub letters: Vec<Placed>,
    pub width: f64,
    /// Height of capitals. Half of it is the visual middle of the line.
    pub cap: f64,
    /// Characters that no font on this computer has. They are drawn as a small lozenge.
    pub missing: Vec<char>,
}

fn fonts() -> &'static Database {
    static FONTS: OnceLock<Database> = OnceLock::new();
    FONTS.get_or_init(|| { let mut db = Database::new(); db.load_system_fonts(); db })
}
fn face<T>(id: ID, f: impl FnOnce(&Face) -> T) -> Option<T> {
    fonts().with_face_data(id, |data, index| Face::parse(data, index).ok().map(|face| f(&face))).flatten()
}

/// Every wished-for font this computer has, best first
fn chain(voice: Voice) -> &'static [ID] {
    // There are only so many voices, so what is found for each may stay for good
    static CHAINS: OnceLock<Mutex<HashMap<Voice, &'static [ID]>>> = OnceLock::new();
    let mut chains = CHAINS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    chains.entry(voice).or_insert_with(|| {
        let (want, rounds) = voice.weights();
        let of = |family: &str, least: u16| fonts().faces().filter(|f| f.style == fontdb::Style::Normal && f.weight.0 >= least && f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(family))).collect::<Vec<_>>();
        // On a page, light and bold words stand next to each other. They have to come from one family, so one that has both goes first.
        let whole = |family: &str| [300, 400, 700].iter().all(|w| of(family, 0).iter().any(|f| f.weight.0 == *w));
        let paged = matches!(voice, Voice::Page(..));
        let mut out = Vec::new();
        for (round, least) in rounds.into_iter().enumerate() { for family in voice.wishes() {
            if paged && round == 0 && !whole(family) { continue; }
            let best = of(family, least).into_iter().min_by_key(|f| ((f.stretch.to_number() as i32 - 5).abs(), (f.weight.0 as i32 - want as i32).abs(), f.post_script_name.clone()));
            if let Some(f) = best { if !out.contains(&f.id) { out.push(f.id); } }
        } }
        Box::leak(out.into_boxed_slice())
    })
}

/// The first font that can draw this character: the wish list, then anything installed, in an order that doesn't depend on the disk
fn font_for(voice: Voice, ch: char) -> Option<ID> {
    let has = |id: &ID| face(*id, |f| f.glyph_index(ch).is_some_and(|g| g.0 != 0)).unwrap_or(false);
    chain(voice).iter().copied().find(has).or_else(|| {
        let want = voice.weights().0 as i32;
        let mut all: Vec<_> = fonts().faces().map(|f| (f.style != fontdb::Style::Normal, (f.weight.0 as i32 - want).abs(), f.post_script_name.clone(), f.index, f.id)).collect();
        all.sort_by(|a, b| (a.0, a.1, &a.2, a.3).cmp(&(b.0, b.1, &b.2, b.3)));
        all.into_iter().map(|f| f.4).find(has)
    })
}

/// Set one line of text around its middle. Never fails: a character nobody has a font for becomes a lozenge and is listed in `missing`.
pub fn line(text: &str, voice: Voice) -> Line {
    let mut line = set(&text.chars().map(|c| (c, voice)).collect::<Vec<_>>(), 0.0, &|_| false);
    for l in &mut line.letters { l.x -= line.width / 2.0; }
    line
}

/// The name of the font a voice is drawn with here
pub fn font(voice: Voice) -> String { chain(voice).first().and_then(|id| fonts().face(*id)).map_or("no font".into(), |f| f.families.first().map_or(f.post_script_name.clone(), |n| n.0.clone())) }

/// Set letters from the pen at 0, each in its own voice, with `spacing` ems more between them. `cell` says which ones stand in the middle of
/// a space as wide as the widest digit, so that a number can change without anything moving.
pub fn set(text: &[(char, Voice)], spacing: f64, cell: &dyn Fn(usize) -> bool) -> Line {
    let voice = text.first().map_or(Voice::Heavy, |t| t.1);
    let (mut letters, mut missing, mut pen, mut last): (Vec<Placed>, Vec<char>, f64, Option<(ID, GlyphId)>) = (Vec::new(), Vec::new(), 0.0, None);
    for (i, &(ch, voice)) in text.iter().enumerate() {
        let blank = |advance| Glyph { ch, advance, outline: Default::default(), min: [0.0; 2], max: [0.0; 2] };
        let found = if ch.is_control() { None } else { font_for(voice, ch).and_then(|id| face(id, |f| {
            let g = f.glyph_index(ch)?;
            let em = f.units_per_em().max(1) as f64;
            let kern = last.filter(|l| l.0 == id).map_or(0.0, |l| kerning(f, l.1, g) / em);
            Some((id, g, kern, trace(f, g, ch, em)))
        }).flatten()) };
        let glyph = match found {
            Some((id, g, kern, glyph)) => { pen += kern; last = Some((id, g)); glyph }
            None => {
                last = None;
                if ch.is_control() { blank(0.0) } else if ch.is_whitespace() { blank(0.3) } else { if !missing.contains(&ch) { missing.push(ch); } lozenge(ch) }
            }
        };
        let advance = if cell(i) { digit(voice) } else { glyph.advance };
        letters.push(Placed { x: pen + (advance - glyph.advance) / 2.0, glyph: Arc::new(glyph) });
        pen += advance + if i + 1 < text.len() { spacing } else { 0.0 };
    }
    let cap = chain(voice).first().and_then(|id| face(*id, |f| f.capital_height().map(|h| h as f64 / f.units_per_em().max(1) as f64)).flatten()).filter(|c| *c > 0.2).unwrap_or(0.7);
    Line { letters, width: pen, cap, missing }
}

/// How wide the widest digit of a voice is
pub fn digit(voice: Voice) -> f64 { ('0'..='9').filter_map(|c| font_for(voice, c).and_then(|id| face(id, |f| Some(f.glyph_hor_advance(f.glyph_index(c)?)? as f64 / f.units_per_em().max(1) as f64)).flatten())).fold(0.0, f64::max) }

fn lozenge(ch: char) -> Glyph {
    let (w, h, y) = (0.17, 0.24, 0.35);
    Glyph { ch, advance: 0.5, outline: Arc::new(vec![vec![[0.25 - w, y], [0.25, y - h], [0.25 + w, y], [0.25, y + h]]]), min: [0.25 - w, y - h], max: [0.25 + w, y + h] }
}

/// Space between two letters in font units: the modern table first, then the old one
fn kerning(f: &Face, a: GlyphId, b: GlyphId) -> f64 {
    if let Some(gpos) = f.tables().gpos {
        let kern = Tag::from_bytes(b"kern");
        for lookup in gpos.features.into_iter().filter(|x| x.tag == kern).flat_map(|x| x.lookup_indices).filter_map(|i| gpos.lookups.get(i)) {
            for sub in lookup.subtables.into_iter::<PositioningSubtable>() {
                let PositioningSubtable::Pair(pair) = sub else { continue };
                let Some(at) = pair.coverage().get(a) else { continue };
                let value = match pair {
                    PairAdjustment::Format1 { sets, .. } => sets.get(at).and_then(|s| s.get(b)),
                    PairAdjustment::Format2 { classes, matrix, .. } => matrix.get((classes.0.get(a), classes.1.get(b))),
                };
                if let Some((first, _)) = value { return first.x_advance as f64; }
            }
        }
    }
    let old = f.tables().kern.and_then(|k| k.subtables.into_iter().filter(|s| s.horizontal && !s.variable).find_map(|s| s.glyphs_kerning(a, b)));
    old.unwrap_or(0) as f64
}

fn trace(f: &Face, g: GlyphId, ch: char, em: f64) -> Glyph {
    let mut pen = Pen { em, out: Vec::new(), at: [0.0; 2] };
    f.outline_glyph(g, &mut pen);
    let mut outline = pen.out;
    for c in &mut outline {
        c.dedup_by(|a, b| near(*a, *b));
        while c.len() > 1 && near(c[0], c[c.len() - 1]) { c.pop(); }
    }
    outline.retain(|c| c.len() > 2);
    let all = || outline.iter().flatten();
    let bound = |k: usize, pick: fn(f64, f64) -> f64| all().map(|p| p[k]).reduce(pick).unwrap_or(0.0);
    let (min, max) = ([bound(0, f64::min), bound(1, f64::min)], [bound(0, f64::max), bound(1, f64::max)]);
    Glyph { ch, advance: f.glyph_hor_advance(g).unwrap_or(0) as f64 / em, outline: Arc::new(outline), min, max }
}
fn near(a: P2, b: P2) -> bool { (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-6 }

/// Turns curves into short straight pieces, finer than a pixel at any title size
struct Pen { em: f64, out: Vec<Vec<P2>>, at: P2 }
impl Pen {
    fn p(&self, x: f32, y: f32) -> P2 { [x as f64 / self.em, y as f64 / self.em] }
    fn add(&mut self, p: P2) { self.at = p; if let Some(c) = self.out.last_mut() { c.push(p); } }
    fn curve(&mut self, bend: f64, at: impl Fn(f64) -> P2) {
        let n = (bend / 0.0016).sqrt().ceil().clamp(1.0, 32.0) as usize;
        for i in 1..=n { self.add(at(i as f64 / n as f64)); }
    }
}
/// How far the middle point pulls the curve away from a straight line
fn bend(a: P2, b: P2, c: P2) -> f64 { (a[0] - 2.0 * b[0] + c[0]).hypot(a[1] - 2.0 * b[1] + c[1]) }
impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.out.push(Vec::new()); let p = self.p(x, y); self.add(p); }
    fn line_to(&mut self, x: f32, y: f32) { let p = self.p(x, y); self.add(p); }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, self.p(x1, y1), self.p(x, y));
        self.curve(bend(a, b, c), |t| { let s = 1.0 - t; std::array::from_fn(|k| a[k] * s * s + 2.0 * b[k] * s * t + c[k] * t * t) });
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        self.curve(3.0 * bend(a, b, c).max(bend(b, c, d)), |t| { let s = 1.0 - t; std::array::from_fn(|k| a[k] * s * s * s + 3.0 * b[k] * s * s * t + 3.0 * c[k] * s * t * t + d[k] * t * t * t) });
    }
    fn close(&mut self) {}
}

/// Where a horizontal line enters and leaves a shape. `hits` is scratch space.
pub fn spans(outline: &[Vec<P2>], y: f64, hits: &mut Vec<(f64, i32)>, mut span: impl FnMut(f64, f64)) {
    hits.clear();
    for c in outline { for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        if (a[1] <= y) != (b[1] <= y) { hits.push((a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]), if b[1] > a[1] { 1 } else { -1 })); }
    } }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let (mut wind, mut from) = (0, 0.0);
    for &(x, d) in hits.iter() { if wind == 0 { from = x; } wind += d; if wind == 0 { span(from, x); } }
}

/// Fill outlines with triangles, holes included. Cuts the shape into level bands, which cannot fail the way ear clipping can.
pub fn triangles(outline: &[Vec<P2>]) -> Vec<[P2; 3]> {
    let mut ys: Vec<f64> = outline.iter().flatten().map(|p| p[1]).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    let (mut out, mut edges): (_, Vec<(f64, f64, i32)>) = (Vec::new(), Vec::new());
    for band in ys.windows(2) {
        let (y0, y1) = (band[0], band[1]);
        let y = (y0 + y1) / 2.0;
        edges.clear();
        for c in outline { for i in 0..c.len() {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            if (a[1] <= y) == (b[1] <= y) { continue; }
            let x = |y: f64| a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            edges.push((x(y0), x(y1), if b[1] > a[1] { 1 } else { -1 }));
        } }
        edges.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)).then(a.2.cmp(&b.2)));
        let (mut wind, mut from) = (0, (0.0, 0.0));
        for &(lo, hi, d) in &edges {
            if wind == 0 { from = (lo, hi); }
            wind += d;
            if wind != 0 { continue; }
            if lo - from.0 > 1e-9 { out.push([[from.0, y0], [lo, y0], [hi, y1]]); }
            if hi - from.1 > 1e-9 { out.push([[from.0, y0], [hi, y1], [from.1, y1]]); }
        }
    }
    out
}

/// Coverage of a filled letter, 0 to 255. Row 0 is the top.
#[derive(Clone, Debug)]
pub struct Mask {
    pub w: usize, pub h: usize, pub a: Vec<u8>,
    /// Pixels per em, and the position in ems of the picture's top left corner
    pub em: f64, pub origin: P2,
}
impl Mask {
    /// Smooth coverage 0..1 at a point in ems. Outside is empty.
    pub fn at(&self, x: f64, y: f64) -> f64 {
        let (px, py) = ((x - self.origin[0]) * self.em - 0.5, (self.origin[1] - y) * self.em - 0.5);
        let (i, j) = (px.floor(), py.floor());
        let (fx, fy) = (px - i, py - j);
        let get = |i: f64, j: f64| if i < 0.0 || j < 0.0 || i >= self.w as f64 || j >= self.h as f64 { 0.0 } else { self.a[j as usize * self.w + i as usize] as f64 / 255.0 };
        g_core::mix(g_core::mix(get(i, j), get(i + 1.0, j), fx), g_core::mix(get(i, j + 1.0), get(i + 1.0, j + 1.0), fx), fy)
    }
}
impl Glyph {
    /// The letter as a picture, `em` pixels to the em, with `pad` empty pixels around it
    pub fn mask(&self, em: f64, pad: usize) -> Mask {
        const SUB: usize = 8;
        if self.outline.is_empty() { return Mask { w: 0, h: 0, a: Vec::new(), em, origin: [0.0; 2] }; }
        let size = |k: usize| ((self.max[k] - self.min[k]) * em).ceil() as usize + 2 * pad + 1;
        let (w, h) = (size(0), size(1));
        let origin = [self.min[0] - pad as f64 / em, self.max[1] + pad as f64 / em];
        let (mut a, mut row, mut hits) = (vec![0u8; w * h], vec![0.0f64; w], Vec::new());
        for j in 0..h {
            row.fill(0.0);
            for s in 0..SUB {
                let y = origin[1] - (j as f64 + (s as f64 + 0.5) / SUB as f64) / em;
                spans(&self.outline, y, &mut hits, |x0, x1| {
                    let (x0, x1) = ((x0 - origin[0]) * em, (x1 - origin[0]) * em);
                    for i in x0.max(0.0) as usize..(x1.ceil().max(0.0) as usize).min(w) { row[i] += (x1.min(i as f64 + 1.0) - x0.max(i as f64)).max(0.0); }
                });
            }
            for i in 0..w { a[j * w + i] = (row[i] / SUB as f64 * 255.0).round().min(255.0) as u8; }
        }
        Mask { w, h, a, em, origin }
    }
    pub fn triangles(&self) -> Vec<[P2; 3]> { triangles(&self.outline) }
}

impl Line {
    /// How much to shrink a title so that it stays inside the picture when each em is `size` letter heights
    pub fn fit(&self, title: &g_core::Title, size: f64) -> f64 {
        let half = self.width * size * title.height / title.cam.aspect / 2.0;
        let room = (0.94 - title.middle[0].abs()).max(0.1);
        if half > room { room / half } else { 1.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn area(t: &[[P2; 3]]) -> f64 { t.iter().map(|[a, b, c]| ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0).sum() }

    #[test]
    fn letters_keep_their_place_and_their_holes() {
        for voice in [Voice::Serif, Voice::Heavy] {
            let l = line("The Hat o", voice);
            assert_eq!(l.letters.len(), 9);
            assert!(l.missing.is_empty(), "{:?}", l.missing);
            assert!(l.width > 3.0 && l.width < 7.0, "{}", l.width);
            assert!(l.letters.windows(2).all(|w| w[1].x > w[0].x), "the pen only moves right");
            assert!((l.letters[0].x + l.width / 2.0).abs() < 1e-9, "the line is centered");
            let o = &l.letters[8].glyph;
            assert_eq!(o.outline.len(), 2, "an o has a hole");
            // The mask and the triangles must agree about what is ink
            let mask = o.mask(200.0, 3);
            let ink = mask.a.iter().map(|&a| a as f64 / 255.0).sum::<f64>() / 200.0 / 200.0;
            assert!((ink - area(&o.triangles())).abs() < 0.002, "{ink} against {}", area(&o.triangles()));
            let (x, y) = ((o.min[0] + o.max[0]) / 2.0, (o.min[1] + o.max[1]) / 2.0);
            assert!(mask.at(x, y) < 0.01 && mask.at(o.min[0] + 0.03, y) > 0.9);
        }
    }

    #[test]
    fn kerning_pulls_letters_together() {
        // Many fonts leave this famous pair alone, but some font on the list should know it
        let pairs: Vec<f64> = [Voice::Serif, Voice::Heavy].into_iter().flat_map(chain).filter_map(|id| face(*id, |f| Some(kerning(f, f.glyph_index('A')?, f.glyph_index('V')?) / f.units_per_em() as f64)).flatten()).collect();
        println!("{pairs:?}");
        assert!(pairs.iter().all(|k| k.abs() < 0.3));
        assert!(pairs.len() < 4 || pairs.iter().any(|k| *k < -0.02), "{pairs:?}");
    }

    #[test]
    fn odd_characters_never_fail() {
        let l = line("a\u{10ffff}\u{e123}\n\u{3042}\u{1f419} é", Voice::Heavy);
        assert_eq!(l.letters.len(), 8);
        assert!(l.missing.contains(&'\u{10ffff}'), "{:?}", l.missing);
        assert!(!l.letters[1].glyph.outline.is_empty(), "a missing character still leaves a mark");
        assert!(!l.letters[7].glyph.outline.is_empty());
        assert!(l.letters.iter().all(|p| p.x.is_finite() && p.glyph.advance >= 0.0));
        assert_eq!(line("", Voice::Serif).width, 0.0);
    }

    #[test]
    fn same_text_same_shapes() {
        let (a, b) = (line("Moonlit 7", Voice::Serif), line("Moonlit 7", Voice::Serif));
        assert!(a.letters.iter().zip(&b.letters).all(|(p, q)| p.x == q.x && p.glyph.outline == q.glyph.outline));
    }
}
