//! The grid, and where everything is on it. Lengths are pixels of the film, y goes down.
use crate::{play::Play, text::{self, Glyph, Voice}};
use arveni::model::{Across, Act, Align, Down, Film, Font, Kind, Page, Thing, Weight};
use g_core::*;
use std::sync::Arc;

/// left, top, right, bottom
pub type Rect = [f64; 4];

/// Where a solid thing may be, and which edges of that it leans on
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region { pub at: Rect, /** -1 left or top, 0 middle, 1 right or bottom */ pub lean: [f64; 2] }

/// One line of a text, in ems from the left edge of its ink
#[derive(Clone, Debug)]
pub struct Row { pub letters: Vec<(Arc<Glyph>, f64)>, pub voices: Vec<Voice>, pub text: Vec<char>, pub width: f64, /** highest and lowest ink over the baseline */ pub high: f64, pub low: f64 }
/// A number inside a row that can count: which letters it takes, its value, and how it is written
#[derive(Clone, Debug)]
pub struct Number { pub row: usize, pub from: usize, pub to: usize, pub value: f64, pub decimals: usize, pub groups: bool }

#[derive(Clone, Debug)]
pub enum What {
    Text { rows: Vec<Row>, numbers: Vec<Number>, size: f64, /** of each row: left edge and baseline */ at: Vec<[f64; 2]> },
    Rule, Panel { round: f64 },
    Body(Region),
}
#[derive(Clone, Debug)]
pub struct Item {
    pub name: String, pub what: What, pub align: Align, pub color: Option<V3>,
    /// What it covers. A text reaches from its tallest letter to its last baseline.
    pub rect: Rect,
    /// From where to where it could be
    pub room: [f64; 2],
    /// Index of what it hangs on
    pub on: Option<usize>,
}

pub struct Layout { pub size: [f64; 2], pub page: Page, pub items: Vec<Item>, pub play: Play }

/// Words between two stars are heavier
fn heavier(w: Weight) -> Weight { if matches!(w, Weight::Bold | Weight::Black) { Weight::Black } else { Weight::Bold } }
/// Letters with their weights. A star without a partner is just a star.
fn runs(text: &str, font: Font, weight: Weight) -> Vec<(char, Voice)> {
    let pairs = text.matches('*').count() / 2 * 2;
    let (mut seen, mut out) = (0, Vec::new());
    for c in text.chars() {
        if c == '*' && seen < pairs { seen += 1; continue; }
        out.push((c, Voice::Page(font, if seen % 2 == 1 { heavier(weight) } else { weight })));
    }
    out
}

/// Every number in a line, such as 38, 1,200 or 4.5
fn numbers(row: usize, text: &[char]) -> Vec<Number> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < text.len() {
        if !text[i].is_ascii_digit() { i += 1; continue; }
        let from = i;
        while i < text.len() && (text[i].is_ascii_digit() || (matches!(text[i], '.' | ',') && text.get(i + 1).is_some_and(|c| c.is_ascii_digit()))) { i += 1; }
        let said: String = text[from..i].iter().collect();
        // "1,200" groups its digits, "4,5" is how much of Europe writes 4.5
        let groups = said.split(',').skip(1).all(|p| p.split('.').next().is_some_and(|p| p.len() == 3)) && said.contains(',');
        let plain = if groups { said.replace(',', "") } else { said.replace(',', ".") };
        let Ok(value) = plain.parse::<f64>() else { continue };
        out.push(Number { row, from, to: i, value, decimals: plain.split_once('.').map_or(0, |(_, d)| d.len()), groups });
    }
    out
}

fn row(text: Vec<(char, Voice)>, spacing: f64, counting: bool) -> Row {
    let cells: Vec<bool> = text.iter().map(|c| counting && c.0.is_ascii_digit()).collect();
    let line = text::set(&text, spacing, &|i| cells[i]);
    let ink: Vec<(f64, f64, f64, f64)> = line.letters.iter().filter(|l| !l.glyph.outline.is_empty()).map(|l| (l.x + l.glyph.min[0], l.x + l.glyph.max[0], l.glyph.min[1], l.glyph.max[1])).collect();
    // A line starts and ends where its ink does. The room a font leaves beside a letter would push every margin a little.
    let left = ink.iter().map(|i| i.0).reduce(f64::min).unwrap_or(0.0);
    let right = ink.iter().map(|i| i.1).reduce(f64::max).unwrap_or(line.width);
    Row {
        letters: line.letters.iter().map(|l| (l.glyph.clone(), l.x - left)).collect(), voices: text.iter().map(|c| c.1).collect(), text: text.iter().map(|c| c.0).collect(),
        width: right - left, high: ink.iter().map(|i| i.3).reduce(f64::max).unwrap_or(line.cap), low: ink.iter().map(|i| i.2).reduce(f64::min).unwrap_or(0.0),
    }
}

impl Layout {
    /// `None` if the film is not on a page
    pub fn new(film: &Film) -> Option<Layout> {
        let page = film.place.page.clone()?;
        let size = film.size.map(|s| s as f64);
        let mut items: Vec<Item> = Vec::new();
        for t in &film.place.things { let item = place(film, &page, size, t, &items); items.push(item); }
        let play = Play::new(film, &page, &items);
        Some(Layout { size, page, items, play })
    }
    pub fn item(&self, name: &str) -> Option<&Item> { self.items.iter().find(|i| i.name == name) }
    /// Where a solid thing may be
    pub fn region(&self, name: &str) -> Option<Region> { self.items.iter().find_map(|i| match i.what { What::Body(r) if i.name == name => Some(r), _ => None }) }

    /// What a designer would send back, with the name of whom it is about. `bodies` says how much room the solid things really take.
    pub fn complaints(&self, bodies: &[(String, Rect)]) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let [w, h] = self.size;
        // With everything that hangs below the last baseline
        let cover = |i: &Item| match &i.what {
            What::Text { rows, size, .. } => { let r = i.rect; [r[0], r[1], r[2], r[3] - rows.last().map_or(0.0, |l| l.low.min(0.0)) * size] }
            _ => bodies.iter().find(|b| b.0 == i.name).map_or(i.rect, |b| b.1),
        };
        for i in &self.items {
            let r = cover(i);
            if let What::Text { rows, .. } = &i.what {
                let wide = rows.iter().map(|r| r.width).fold(0.0, f64::max) * self.size_of(i);
                let room = i.room[1] - i.room[0];
                let missing: String = rows.iter().flat_map(|l| l.text.iter().zip(&l.voices)).filter(|(c, v)| !c.is_whitespace() && !text::set(&[(**c, **v)], 0.0, &|_| false).missing.is_empty()).map(|(c, _)| *c).collect();
                if !missing.is_empty() { out.push((i.name.clone(), format!("No font on this computer has \"{missing}\".")));  }
                if wide > room + 1.0 { out.push((i.name.clone(), format!("\"{}\" is {wide:.0} pixels wide, but there is room for {room:.0}. A size of {:.0} fits. So does a wider place, such as in columns 1 to 2, or a second line: \" / \".", self.said(i), (self.size_of(i) * room / wide).floor()))); continue; }
            }
            if r[0] < -0.5 || r[1] < -0.5 || r[2] > w + 0.5 || r[3] > h + 0.5 { out.push((i.name.clone(), format!("{} leaves the page: it goes from {:.0}, {:.0} to {:.0}, {:.0}, and the page is {w:.0}x{h:.0}.", i.name, r[0], r[1], r[2], r[3]))); }
        }
        for (k, b) in self.items.iter().enumerate() { for a in &self.items[..k] {
            if matches!(a.what, What::Panel { .. }) || matches!(b.what, What::Panel { .. }) { continue; }
            let (p, q) = (cover(a), cover(b));
            let over = [p[2].min(q[2]) - p[0].max(q[0]), p[3].min(q[3]) - p[1].max(q[1])];
            if over[0] <= 1.0 || over[1] <= 1.0 { continue; }
            let Some(t) = self.play.together(&a.name, &b.name) else { continue };
            out.push((b.name.clone(), format!("{} and {} cover each other by {:.0}x{:.0} pixels at {t:.1}s. Put one of them somewhere else, such as in other columns or 40 under {}, or show them in different shots.", a.name, b.name, over[0], over[1], a.name)));
        } }
        for i in &self.items {
            // On a panel, the panel is what a color has to stand out from
            let below = self.items.iter().find(|p| matches!(p.what, What::Panel { .. }) && p.rect[0] <= i.rect[0] + 1.0 && p.rect[1] <= i.rect[1] + 1.0 && p.rect[2] >= i.rect[2] - 1.0 && p.rect[3] >= i.rect[3] - 1.0);
            if matches!(i.what, What::Body(_) | What::Panel { .. }) || below.is_some() { continue; }
            if let Some(t) = self.play.unseen(i) { out.push((i.name.clone(), format!("{} has nearly the color of the page at {t:.1}s, so nobody can see it. Without a color it is always dark on light and light on dark.", i.name))); }
        }
        out
    }
    fn size_of(&self, i: &Item) -> f64 { if let What::Text { size, .. } = &i.what { *size } else { 0.0 } }
    fn said(&self, i: &Item) -> String { if let What::Text { rows, .. } = &i.what { rows.iter().max_by(|a, b| a.width.total_cmp(&b.width)).map_or(String::new(), |r| r.text.iter().collect()) } else { i.name.clone() } }
}

fn place(film: &Film, page: &Page, [w, h]: [f64; 2], t: &Thing, above: &[Item]) -> Item {
    let (m, gap) = (page.margin, page.gap);
    let find = |n: &str| above.iter().position(|i| i.name == n);
    let column = (w - 2.0 * m - (page.columns - 1) as f64 * gap) / page.columns as f64;
    let left = |k: u32| m + (k - 1) as f64 * (column + gap);
    let own = match &t.kind { Kind::Text { size, .. } => Some(*size), _ => None };
    let space = |g: &Option<f64>| g.unwrap_or(own.map_or(gap, |s| 0.6 * s));
    let hangs = t.mark.down.as_ref().and_then(|d| d.thing()).or(t.mark.across.as_ref().and_then(|a| a.thing())).and_then(find);
    let flows = matches!(t.mark.down, Some(Down::Baseline { .. }));

    // From left to right: how much room there is, and which side of it to keep to
    let whole = [m, w - m];
    let (room, natural) = match &t.mark.across {
        Some(Across::Left) => (whole, Align::Left),
        Some(Across::Right) => (whole, Align::Right),
        Some(Across::Middle) => ([m, w - m], Align::Middle),
        Some(Across::LeftHalf) => ([m, (w - gap) / 2.0], Align::Left),
        Some(Across::RightHalf) => ([(w + gap) / 2.0, w - m], Align::Left),
        Some(Across::Columns { from, to }) => ([left(*from), left(*to) + column], Align::Left),
        Some(Across::MiddleOf { thing }) => find(thing).map_or((whole, Align::Middle), |i| ([above[i].rect[0], above[i].rect[2]], Align::Middle)),
        Some(Across::RightOf { thing, gap }) => find(thing).map_or((whole, Align::Left), |i| ([above[i].rect[2] + space(gap), w - m], Align::Left)),
        Some(Across::LeftOf { thing, gap }) => find(thing).map_or((whole, Align::Right), |i| ([m, above[i].rect[0] - space(gap)], Align::Right)),
        // Under something, it lines up with that. On its baseline, it goes on after it.
        None => match (hangs, &t.mark.down) {
            (Some(i), _) if flows => ([above[i].rect[2] + 0.35 * own.unwrap_or(gap), w - m], Align::Left),
            (Some(i), _) => (above[i].room, above[i].align),
            (None, None) => (whole, Align::Middle),
            (None, _) => (whole, Align::Left),
        },
    };
    let align = match &t.kind { Kind::Text { align: Some(a), .. } => *a, _ => natural };
    let along = |wide: f64| match align { Align::Left => room[0], Align::Right => room[1] - wide, Align::Middle => (room[0] + room[1] - wide) / 2.0 };
    // From top to bottom, for something this tall
    let down = |tall: f64| -> f64 {
        let (half, mid) = ((h - gap) / 2.0, |a: f64, b: f64| (a + b - tall) / 2.0);
        let of = |thing: &str| find(thing).map_or([m, m, w - m, h - m], |i| above[i].rect);
        match &t.mark.down {
            Some(Down::Top) => m, Some(Down::Bottom) => h - m - tall,
            Some(Down::TopHalf) => mid(m, half), Some(Down::BottomHalf) => mid(h - half, h - m),
            Some(Down::MiddleOf { thing }) => mid(of(thing)[1], of(thing)[3]),
            Some(Down::Under { thing, gap }) => of(thing)[3] + space(gap), Some(Down::Above { thing, gap }) => of(thing)[1] - space(gap) - tall,
            Some(Down::Middle | Down::Baseline { .. }) | None => mid(0.0, h),
        }
    };
    let paint = |c: &Option<arveni::model::Color>| c.as_ref().map(|c| c.rgb);
    let base = |what, rect, color| Item { name: t.name.clone(), what, align, color, rect, room, on: hangs };
    match &t.kind {
        Kind::Text { text, size, weight, line, spacing, font, color, .. } => {
            let counts = film.shots.iter().flat_map(|s| &s.events).any(|e| e.who == t.name && matches!(e.act, Act::Count { .. }));
            // Stars may reach over the end of a line, so weights are found first
            let all = runs(text, *font, *weight);
            let mut lines: Vec<Vec<(char, Voice)>> = vec![vec![]];
            let mut i = 0;
            while i < all.len() {
                if all.len() - i >= 3 && all[i].0 == ' ' && all[i + 1].0 == '/' && all[i + 2].0 == ' ' { lines.push(vec![]); i += 3; continue; }
                if let Some(l) = lines.last_mut() { l.push(all[i]); }
                i += 1;
            }
            let rows: Vec<Row> = lines.into_iter().map(|l| {
                let trim = |l: Vec<(char, Voice)>| { let a = l.iter().take_while(|c| c.0 == ' ').count(); let b = l.iter().rev().take_while(|c| c.0 == ' ').count(); l[a.min(l.len())..(l.len() - b).max(a.min(l.len()))].to_vec() };
                row(trim(l), spacing / 100.0, counts)
            }).collect();
            let numbers = if counts { rows.iter().enumerate().flat_map(|(i, r)| numbers(i, &r.text)).collect() } else { vec![] };
            let (high, steps) = (rows[0].high * size, (rows.len() - 1) as f64 * line * size);
            // Whole pixels, so that every letter stands on a clean edge
            let first = match &t.mark.down {
                Some(Down::Baseline { thing }) => find(thing).map_or(h / 2.0, |i| if let What::Text { at, .. } = &above[i].what { at[0][1] } else { above[i].rect[3] }),
                _ => (down(high + steps) + high).round(),
            };
            let at: Vec<[f64; 2]> = rows.iter().enumerate().map(|(i, r)| [along(r.width * size), (first + i as f64 * line * size).round()]).collect();
            let (x0, x1) = (at.iter().map(|a| a[0]).fold(f64::MAX, f64::min), at.iter().zip(&rows).map(|(a, r)| a[0] + r.width * size).fold(f64::MIN, f64::max));
            let rect = [x0, first - high, x1, at[at.len() - 1][1]];
            base(What::Text { rows, numbers, size: *size, at }, rect, paint(color))
        }
        Kind::Rule { thick, color } => { let y = down(*thick).round(); base(What::Rule, [room[0], y, room[1], y + thick], paint(color)) }
        Kind::Panel { wide, tall, round, color } => {
            let wide = if *wide > 0.0 { *wide } else { room[1] - room[0] };
            let (x, y) = (along(wide).round(), down(*tall).round());
            base(What::Panel { round: round.min(wide / 2.0).min(tall / 2.0) }, [x, y, x + wide, y + tall], paint(color))
        }
        _ => {
            // Something solid gets all the room there is, and is made to fit into it
            let of = |thing: &str| find(thing).map_or([m, m, w - m, h - m], |i| above[i].rect);
            let (y, lean) = match &t.mark.down {
                Some(Down::Top) => ([m, h - m], -1.0), Some(Down::Bottom) => ([m, h - m], 1.0),
                Some(Down::TopHalf) => ([m, (h - gap) / 2.0], 0.0), Some(Down::BottomHalf) => ([(h + gap) / 2.0, h - m], 0.0),
                Some(Down::MiddleOf { thing }) => { let r = of(thing); ([r[1] + gap, r[3] - gap], 0.0) }
                Some(Down::Under { thing, gap }) => ([of(thing)[3] + space(gap), h - m], 0.0), Some(Down::Above { thing, gap }) => ([m, of(thing)[1] - space(gap)], 0.0),
                _ => ([m, h - m], 0.0),
            };
            let side = match &t.mark.across { Some(Across::Left | Across::RightOf { .. }) => -1.0, Some(Across::Right | Across::LeftOf { .. }) => 1.0, _ => 0.0 };
            let inset = if matches!(t.mark.across, Some(Across::MiddleOf { .. })) { gap } else { 0.0 };
            let at = [room[0] + inset, y[0], (room[1] - inset).max(room[0] + inset + 1.0), y[1].max(y[0] + 1.0)];
            base(What::Body(Region { at, lean: [side, lean] }), at, None)
        }
    }
}
