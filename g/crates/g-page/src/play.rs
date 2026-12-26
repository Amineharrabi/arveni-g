//! What is on a page when, and what changes meanwhile
use crate::layout::{Item, Layout, Rect, What};
use crate::text;
use arveni::model::{Act, Align, By, Film, Page};
use g_core::*;

/// Something is there from one moment to another
#[derive(Clone, Copy, Debug)]
struct Span { from: f64, to: f64, by: Option<By>, /** it doesn't arrive, it was always there */ still: bool }
#[derive(Clone, Copy, Debug)]
struct Count { t: f64, dur: f64, from: f64 }
#[derive(Clone, Debug, Default)]
struct Part { spans: Vec<Span>, paints: Vec<(f64, f64, V3)>, counts: Vec<Count> }

pub struct Play { names: Vec<String>, parts: Vec<Part>, paper: V3, turns: Vec<(f64, f64, V3)> }

/// Seconds that something takes to go, and before what follows it arrives
const GO: f64 = 0.3;
const COME: f64 = 0.6;
/// From one thing to the next when several arrive together
const STEP: f64 = 0.09;
const DARK: V3 = [0.086, 0.09, 0.11];
const LIGHT: V3 = [0.965, 0.955, 0.93];

fn soft(u: f64) -> f64 { 1.0 - (1.0 - clamp(u, 0.0, 1.0)).powi(3) }
/// How light a color looks, 0 to 1
fn bright(c: V3) -> f64 { let l = |v: f64| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }; (0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])).cbrt() }
fn painted(mut c: V3, paints: &[(f64, f64, V3)], t: f64) -> V3 { for (at, dur, to) in paints { c = mix3(c, *to, smooth(*at, at + dur, t)); } c }

impl Play {
    pub fn new(film: &Film, page: &Page, items: &[Item]) -> Play {
        let mut parts: Vec<Part> = vec![Part::default(); items.len()];
        let mut turns = Vec::new();
        for (n, s) in film.shots.iter().enumerate() {
            let on = |i: &Item| s.shows.as_ref().is_none_or(|l| l.contains(&i.name));
            let said = |i: &Item| s.events.iter().find_map(|e| match e.act { Act::Appear { by } if e.who == i.name => Some((s.start + e.t, by)), _ => None });
            let gone = |i: &Item| s.events.iter().find(|e| e.who == i.name && e.act == Act::Leave).map(|e| s.start + e.t);
            // Whatever goes makes room first
            let going = n > 0 && items.iter().zip(&parts).any(|(i, p)| !on(i) && p.spans.last().is_some_and(|s| s.to == f64::MAX));
            let mut order = 0;
            // Who sets the time for something that isn't told when: the one in the same columns, or else whatever it hangs on
            let lead = |k: usize| {
                let told = |o: usize| said(&items[o]).is_some() || gone(&items[o]).is_some();
                if told(k) { return None; }
                let near = items.iter().enumerate().filter(|(o, i)| told(*o) && items[k].on.is_some() && i.room == items[k].room && !matches!(i.what, What::Body(_))).map(|(o, _)| o).last();
                let mut on = items[k].on;
                while let Some(o) = on { if told(o) { break; } on = items[o].on; }
                near.or(on)
            };
            for k in 0..items.len() {
                let i = &items[k];
                let there = parts[k].spans.last().is_some_and(|s| s.to == f64::MAX);
                if there && !on(i) { if let Some(l) = parts[k].spans.last_mut() { l.to = s.start; } }
                if on(i) && !there {
                    let span = match (said(i), lead(k).filter(|o| said(&items[*o]).is_some())) {
                        (Some((t, by)), _) => Span { from: t, to: f64::MAX, by, still: false },
                        // What hangs on something that comes later comes with it
                        (None, Some(o)) => Span { from: said(&items[o]).map_or(0.0, |a| a.0) + STEP, to: f64::MAX, by: None, still: false },
                        _ if n == 0 => Span { from: f64::MIN, to: f64::MAX, by: None, still: true },
                        _ => { order += 1; Span { from: s.start + if going { GO } else { 0.0 } + (order - 1) as f64 * STEP, to: f64::MAX, by: None, still: false } }
                    };
                    parts[k].spans.push(span);
                }
                let end = gone(i).or_else(|| lead(k).and_then(|o| gone(&items[o])));
                if let (Some(t), Some(l)) = (end, parts[k].spans.last_mut()) { if l.to == f64::MAX { l.to = t.max(l.from); } }
            }
            for e in &s.events {
                let k = items.iter().position(|i| i.name == e.who);
                match (&e.act, k) {
                    (Act::Count { from, dur }, Some(k)) => parts[k].counts.push(Count { t: s.start + e.t, dur: dur.unwrap_or(1.4), from: *from }),
                    (Act::Paint { color, dur }, Some(k)) => parts[k].paints.push((s.start + e.t, dur.unwrap_or(COME), color.rgb)),
                    (Act::Paint { color, dur }, None) if e.who == "page" => turns.push((s.start + e.t, dur.unwrap_or(COME), color.rgb)),
                    _ => {}
                }
            }
        }
        Play { names: items.iter().map(|i| i.name.clone()).collect(), parts, paper: page.color.rgb, turns }
    }

    pub fn paper(&self, t: f64) -> V3 { painted(self.paper, &self.turns, t) }
    fn color(&self, k: usize, own: Option<V3>, t: f64) -> V3 {
        let plain = own.unwrap_or_else(|| mix3(LIGHT, DARK, smooth(0.45, 0.65, bright(self.paper(t)))));
        painted(plain, &self.parts[k].paints, t)
    }
    /// The span that something is in, or has just left
    fn span(&self, k: usize, t: f64) -> Option<Span> { self.parts[k].spans.iter().rev().find(|s| t >= s.from && t < s.to.min(1e9) + GO).copied() }
    /// How much of it is left after it was told to go
    fn stays(s: Span, t: f64) -> f64 { if s.to < 1e9 { 1.0 - smooth(s.to, s.to + GO, t) } else { 1.0 } }
    /// How much of something solid is there
    pub fn shown(&self, name: &str, t: f64) -> f64 {
        let Some(k) = self.names.iter().position(|n| n == name) else { return 1.0 };
        self.span(k, t).map_or(0.0, |s| Self::stays(s, t) * if s.still { 1.0 } else { smooth(s.from, s.from + COME, t) })
    }
    /// A moment when both are there for good
    pub fn together(&self, a: &str, b: &str) -> Option<f64> {
        let of = |n: &str| self.names.iter().position(|x| x == n).map(|k| &self.parts[k].spans);
        of(a)?.iter().find_map(|p| of(b)?.iter().find_map(|q| { let (from, to) = (p.from.max(q.from).max(0.0), p.to.min(q.to)); (to - from > 0.05).then_some(from + 0.05) }))
    }
    /// A moment when it is there but has the color of the page
    pub fn unseen(&self, i: &Item) -> Option<f64> {
        let k = self.names.iter().position(|n| *n == i.name)?;
        self.parts[k].spans.iter().find_map(|s| {
            let from = s.from.max(0.0);
            let to = s.to.min(from + 60.0);
            (0..=20).map(|j| mix(from + COME, to - 0.05, j as f64 / 20.0)).filter(|t| *t > from && *t < to && !self.turns.iter().any(|(at, dur, _)| t > at && *t < at + dur)).find(|t| {
                let (c, p) = (self.color(k, i.color, *t), self.paper(*t));
                (bright(c) - bright(p)).abs() < 0.12 && c.iter().zip(p).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max) < 0.25
            })
        })
    }
}

impl Layout {
    pub fn at(&self, t: f64) -> Sheet {
        let mut sheet = Sheet { color: self.play.paper(t), ..Sheet::default() };
        for (k, i) in self.items.iter().enumerate() {
            if let What::Body(r) = i.what { sheet.shown.push((r.at, self.play.shown(&i.name, t))); continue; }
            let Some(span) = self.play.span(k, t) else { continue };
            let (stays, color) = (Play::stays(span, t), self.play.color(k, i.color, t));
            // How far something has come that started `late` seconds after the rest
            let come = |late: f64| if span.still { 1.0 } else { soft((t - span.from - late) / COME) };
            match &i.what {
                What::Body(_) => {}
                What::Panel { round } => sheet.under.push(Ink { shape: Form::Box { at: i.rect, round: *round }, color, alpha: stays * come(0.0) }),
                What::Rule => {
                    let [x0, y0, x1, y1]: Rect = i.rect;
                    let wide = (x1 - x0) * come(0.0);
                    let from = match i.align { Align::Left => x0, Align::Right => x1 - wide, Align::Middle => (x0 + x1 - wide) / 2.0 };
                    if wide > 0.0 { sheet.over.push(Ink { shape: Form::Box { at: [from, y0, from + wide, y1], round: 0.0 }, color, alpha: stays }); }
                }
                What::Text { rows, size, at, .. } => {
                    let count = self.play.parts[k].counts.iter().rev().find(|c| t >= c.t).or(self.play.parts[k].counts.first());
                    let all: usize = rows.iter().map(|r| r.text.len()).sum();
                    let (mut nth, mut word) = (0, 0);
                    for (r, row) in rows.iter().enumerate() {
                        let mut letters: Vec<(std::sync::Arc<Vec<Vec<[f64; 2]>>>, f64)> = row.letters.iter().map(|(g, x)| (g.outline.clone(), *x)).collect();
                        if let Some(c) = count { self.count(i, r, c, t, &mut letters); }
                        for (j, (outline, x)) in letters.into_iter().enumerate() {
                            let space = row.text.get(j).is_some_and(|c| c.is_whitespace());
                            let late = match span.by {
                                None => r as f64 * STEP, Some(By::Line) => r as f64 * 0.28, Some(By::Word) => word as f64 * 0.16,
                                Some(By::Letter) => nth as f64 * (1.6 / all.max(1) as f64).min(0.045),
                            };
                            nth += 1;
                            if space || (j + 1 == row.text.len() && r + 1 < rows.len()) { word += 1; }
                            let (come, y) = (come(late), at[r][1]);
                            if outline.is_empty() || come <= 0.0 { continue; }
                            sheet.over.push(Ink { shape: Form::Letter { outline, x: at[r][0] + x * size, y: y + (1.0 - come) * (0.22 * size).min(22.0), size: *size }, color, alpha: stays * come });
                        }
                    }
                }
            }
        }
        sheet
    }

    /// Put what a number has reached into the places of its digits. It ends at its last digit, so nothing beside it moves.
    fn count(&self, i: &Item, r: usize, c: &Count, t: f64, letters: &mut Vec<(std::sync::Arc<Vec<Vec<[f64; 2]>>>, f64)>) {
        let What::Text { rows, numbers, .. } = &i.what else { return };
        let row = &rows[r];
        for n in numbers.iter().filter(|n| n.row == r) {
            let u = clamp((t - c.t) / c.dur, 0.0, 1.0);
            if u >= 1.0 { continue; }
            // Fast at first, then slower and slower, as every counter does
            let value = mix(c.from, n.value, 1.0 - (1.0 - u).powi(4));
            let mut said = format!("{:.*}", n.decimals, value);
            if n.groups {
                let (whole, rest) = said.split_once('.').map_or((said.clone(), String::new()), |(a, b)| (a.into(), format!(".{b}")));
                let digits: Vec<char> = whole.chars().collect();
                said = digits.iter().enumerate().flat_map(|(k, d)| { let left = digits.len() - k; [Some(*d), (left > 1 && left % 3 == 1 && d.is_ascii_digit()).then_some(',')] }).flatten().collect::<String>() + &rest;
            } else if row.text[n.from..n.to].contains(&',') { said = said.replace('.', ","); }
            let voice = row.voices[n.from];
            let said: Vec<(char, text::Voice)> = said.chars().map(|c| (c, voice)).collect();
            let set = text::set(&said, 0.0, &|k| said[k].0.is_ascii_digit());
            // The end of the last digit's space stays where it is
            let digit = text::digit(voice);
            let (g, x) = &row.letters[n.to - 1];
            let end = x + g.advance / 2.0 + digit / 2.0;
            for l in &mut letters[n.from..n.to] { l.0 = Default::default(); }
            for l in &set.letters { letters.push((l.glyph.outline.clone(), end - set.width + l.x)); }
        }
    }
}
