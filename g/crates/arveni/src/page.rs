//! Flat pages: a grid instead of a landscape, text and lines at exact places, and what is shown when.
use crate::build::phrase;
use crate::check::{end, model, Check, From};
use crate::model::*;
use crate::parse::{Block, Item, Line, Value};
use crate::report::{quote, Span};
use crate::words::{color, list};
use serde_json::{json, Value as Json};

/// Which of the two questions a phrase answers: where from left to right, or where from top to bottom
enum Half { Across(Across), Down(Down), /** of the page or of something, for whichever question is still open */ Middle(Option<String>) }

impl Check<'_> {
    pub fn is_flat(&self, from: &From) -> bool { matches!(from, From::Kind(k) if self.w.flat.has(k)) }

    /// `page(color: #f6f1e7, margin: 120, columns: 6, gap: 40)`
    pub fn page(&self, line: &Line, item: &Item) -> Option<Page> {
        let (name, word) = self.pick(line, item, "page", &self.w.page, "place")?;
        let (values, _) = self.settings(line, item, name, word, &[]);
        let page: Page = model(Json::Object(values))?;
        if let Some([w, h]) = self.size {
            let left = w as f64 - 2.0 * page.margin - (page.columns - 1) as f64 * page.gap;
            if left < page.columns as f64 || h as f64 <= 2.0 * page.margin { self.say(line, format!("Nothing is left of a page of {w}x{h} pixels with a margin of {}, {} columns and a gap of {}. Make one of them smaller.", page.margin, page.columns, page.gap)); return None; }
        }
        Some(page)
    }

    /// `text("38 h", size: 96)`, a rule or a panel
    pub fn flat(&self, line: &Line, item: &Item, kind: &'static str) -> Option<Kind> {
        let mut item = item.clone();
        let words = (kind == "text").then(|| item.args.iter().position(|a| a.key.as_deref().is_none_or(|k| k == "text") && matches!(a.value, Value::Text(_))).map(|i| item.args.remove(i))).flatten();
        let (mut values, _) = self.settings(line, &item, kind, self.w.flat.get(kind)?, &[]);
        if kind == "text" {
            let Some(Value::Text(text)) = words.map(|w| w.value) else { self.say(line, format!("What does \"{}\" say? The words come first, in quotes: text(\"Hello\", size: 48)", quote(&line.name))); return None };
            if text.split(" / ").any(|l| l.trim().is_empty()) { self.say(line, "This text has an empty line. Put some words in it."); return None; }
            values.insert("text".into(), json!(text));
        }
        values.insert("kind".into(), json!(kind));
        let built = model(Json::Object(values));
        if built.is_none() { self.say(line, format!("This version of the reader can't build a {kind} yet.")); }
        built
    }

    fn places(&self) -> String {
        let w = &self.w.spread;
        let show = |p: &str| match p { "in column" => "in column 2".into(), "in columns" => "in columns 1 to 3".into(), "on baseline of" => format!("{p} NAME"), "under" | "above" | "right of" | "left of" => format!("40 {p} NAME"), _ => p.to_string() };
        let all: Vec<String> = w.across.names().into_iter().chain(w.down.names()).chain([w.middle.as_str()]).map(show).collect();
        format!("Places on a page: {}.", all.join(", "))
    }

    /// `at left margin, 40 under head`. `above` is what was written before it, and all it may refer to.
    pub fn mark(&self, line: &Line, first: &[Item], from: usize, above: &[Thing]) -> Mark {
        let mut mark = Mark::default();
        let mut middle: Option<Option<String>> = None;
        let mut from = from;
        for items in std::iter::once(first).chain(line.clauses[1..].iter().map(|c| &c[..])) {
            let mut rest = items;
            while !rest.is_empty() {
                let Some((half, used)) = self.half(line, rest, above) else { return mark };
                let (twice, which) = match &half {
                    Half::Across(_) => (mark.across.is_some(), " from left to right"), Half::Down(_) => (mark.down.is_some(), " from top to bottom"),
                    Half::Middle(_) => (middle.is_some() || (mark.across.is_some() && mark.down.is_some()), ""),
                };
                if twice {
                    self.fix(line, &[(Span { from, to: end(&rest[..used], from) }, "")], format!("\"{}\" already has its place{which}.", quote(&line.name)));
                    return mark;
                }
                match half { Half::Across(a) => mark.across = Some(a), Half::Down(d) => mark.down = Some(d), Half::Middle(of) => middle = Some(of) }
                from = end(&rest[..used], from);
                rest = &rest[used..];
            }
        }
        if let Some(of) = middle {
            mark.across = mark.across.or(Some(of.clone().map_or(Across::Middle, |thing| Across::MiddleOf { thing })));
            mark.down = mark.down.or(Some(of.map_or(Down::Middle, |thing| Down::MiddleOf { thing })));
        }
        mark
    }

    /// One phrase, and how many items it took
    fn half(&self, line: &Line, items: &[Item], above: &[Thing]) -> Option<(Half, usize)> {
        let w = &self.w.spread;
        let gap = match &items[0].value { Value::Num(n) => Some(*n), _ => None };
        let skip = gap.is_some() as usize;
        let rest = &items[skip..];
        let across = phrase(rest, &w.across);
        let down = phrase(rest, &w.down);
        let middle = w.middle.split(' ').zip(rest).filter(|(m, i)| i.is(m)).count() == 2;
        let (words, n) = match (across, down) { (Some(a), _) => a, (_, Some(d)) => d, _ if middle => (w.middle.as_str(), 2), _ => {
            let said = quote(self.r.text(Span { from: items[0].span.from, to: end(items, 0) }));
            let hint = if ["on", "beside", "behind", "crest"].iter().any(|h| rest.iter().any(|i| i.is(h))) { " Those are places in a landscape." } else { "" };
            self.say(line, format!("I don't know where \"{said}\" is.{hint} {}", self.places()));
            return None;
        } };
        let named = ["on baseline of", "under", "above", "right of", "left of"].contains(&words);
        if gap.is_some() && (!named || words == "on baseline of") {
            self.fix(line, &[(Span { from: items[0].span.from, to: rest[0].span.from }, "")], format!("A distance goes with a name, as in 40 under NAME. \"{words}\" has none."));
            return None;
        }
        let mut used = skip + n;
        let mut thing = String::new();
        if named || (middle && rest.get(2).is_some_and(|i| i.is("of"))) {
            if !named { used += 1; }
            let names: Vec<&str> = above.iter().map(|t| t.name.as_str()).collect();
            let have = if names.is_empty() { "Nothing is above it yet.".into() } else { format!("Above it: {}.", list(&names, "and")) };
            let Some(item) = items.get(used) else { self.say(line, format!("\"{words}\" needs the name of something after it. {have}")); return None };
            let word = item.word().unwrap_or("");
            let Some(found) = above.iter().find(|t| t.name == word) else {
                if self.known(word).is_some() && word != line.name { self.say(line, format!("\"{}\" has to be written above this line, so that its place is known.", quote(word))); }
                else if !self.gaps { self.say(line, format!("Nothing here is called \"{}\".{} {have}", quote(&item.value.to_string()), self.did(word, item.head, &names))); }
                return None;
            };
            if words == "on baseline of" && !matches!(found.kind, Kind::Text { .. }) { self.say(line, format!("Only a text has a baseline, and \"{}\" is none.", quote(word))); return None; }
            thing = found.name.clone();
            used += 1;
        }
        let number = |i: usize| items.get(i).and_then(|i| match i.value { Value::Num(n) if n.fract() == 0.0 && n >= 1.0 => Some(n as u32), _ => None });
        let (from, to) = if ["in column", "in columns"].contains(&words) {
            let Some(from) = number(used) else { self.say(line, "Which column? Write it like: in column 2, or in columns 1 to 3."); return None };
            used += 1;
            let mut to = from;
            if items.get(used).is_some_and(|i| i.is("to") || i.is("and")) { let Some(n) = number(used + 1) else { self.say(line, "Up to which column? Write it like: in columns 1 to 3."); return None }; to = n; used += 2; }
            let (from, to) = (from.min(to), from.max(to));
            if let Some(all) = self.columns.filter(|all| to > *all) { self.say(line, format!("There is no column {to}. The page has {all}: page(columns: {to}) makes room for it.")); return None; }
            (from, to)
        } else { (0, 0) };
        let half = match w.across.get(words).or(w.down.get(words)).map(|s| s.as_str()) {
            Some("left") => Half::Across(Across::Left), Some("right") => Half::Across(Across::Right), Some("lefthalf") => Half::Across(Across::LeftHalf), Some("righthalf") => Half::Across(Across::RightHalf),
            Some("column" | "columns") => Half::Across(Across::Columns { from, to }),
            Some("rightof") => Half::Across(Across::RightOf { thing, gap }), Some("leftof") => Half::Across(Across::LeftOf { thing, gap }),
            Some("top") => Half::Down(Down::Top), Some("bottom") => Half::Down(Down::Bottom), Some("tophalf") => Half::Down(Down::TopHalf), Some("bottomhalf") => Half::Down(Down::BottomHalf),
            Some("baseline") => Half::Down(Down::Baseline { thing }), Some("under") => Half::Down(Down::Under { thing, gap }), Some("above") => Half::Down(Down::Above { thing, gap }),
            _ => Half::Middle(Some(thing).filter(|t| !t.is_empty())),
        };
        Some((half, used))
    }

    // ---------------------------------------------------------------- in a shot

    /// `shows: lamp, hours and grams`
    pub fn shows(&self, line: &Line) -> Option<Vec<String>> {
        if line.at.is_some() { self.fix(line, &[(Span { from: line.span.from, to: line.head.from }, "")], "The shows line holds for the whole shot, so it has no time. For something that comes later, write: at 1s NAME: appears"); }
        if line.clauses.len() == 1 && line.clauses[0].len() == 1 && line.clauses[0][0].is("nothing") { return Some(Vec::new()); }
        let mut out: Vec<String> = Vec::new();
        for item in line.clauses.iter().flatten().filter(|i| !i.is("and")) {
            let word = item.word().unwrap_or("");
            match self.known(word) {
                Some(k) => { if !out.contains(&k.name) { out.push(k.name.clone()); } }
                None if self.gaps => {}
                None => { let names = self.names(); self.say(line, format!("Nothing here is called \"{}\".{} {}", quote(&item.value.to_string()), self.did(word, item.head, &names), self.inventory(&names))); }
            }
        }
        Some(out)
    }

    /// What something flat, the page itself, or a thing on a page does. `None` once a problem is reported.
    pub fn page_act(&self, line: &Line, who: &str, from: Option<&From>, items: &[Item], place: Option<&Place>) -> Option<Act> {
        let first = items.first()?;
        let word = first.word().unwrap_or("");
        let me = quote(who);
        let can: Vec<&str> = match from { None => vec!["turns"], Some(From::Kind("text")) => self.w.spread.verbs.iter().map(|v| v.as_str()).collect(), _ => self.w.spread.verbs.iter().map(|v| v.as_str()).filter(|v| *v != "counts").collect() };
        let ways = can.iter().map(|v| match *v { "turns" => "turns COLOR", "counts" => "counts from 0", v => v }).collect::<Vec<_>>();
        if !can.contains(&word) {
            self.say(line, format!("{me} can't do \"{}\".{} It is {} and can: {}.", quote(&first.value.to_string()), self.did(word, first.head, &can), from.map_or("the page".into(), Self::describe), ways.join(", ")));
            return None;
        }
        self.plain(line, first);
        let (mut rest, mut at) = (&items[1..], first.span.to);
        let act = match word {
            "appears" => {
                let ways = [(By::Letter, "letter by letter"), (By::Word, "word by word"), (By::Line, "line by line")];
                let by = ways.iter().find(|(_, p)| p.split(' ').count() == rest.len() && p.split(' ').zip(rest).all(|(w, i)| i.is(w)));
                if let Some((_, p)) = by {
                    if !matches!(from, Some(From::Kind("text"))) { self.fix(line, &[(Span { from: at, to: end(rest, at) }, "")], format!("Only a text appears {p}.")); return None; }
                    rest = &[];
                }
                Act::Appear { by: by.map(|b| b.0) }
            }
            "leaves" => Act::Leave,
            "counts" => {
                let mut start = 0.0;
                if rest.first().is_some_and(|i| i.is("from")) {
                    let Some(Value::Num(n)) = rest.get(1).map(|i| &i.value) else { self.say(line, "It counts from where? Write it like: counts from 0 for 2s"); return None };
                    start = *n;
                    at = rest[1].span.to;
                    rest = &rest[2..];
                }
                if let Some(Kind::Text { text, .. }) = place.and_then(|p| p.things.iter().find(|t| t.name == who)).map(|t| &t.kind) {
                    if !text.contains(|c: char| c.is_ascii_digit()) { self.say(line, format!("\"{}\" has no number that could count.", quote(text))); return None; }
                }
                Act::Count { from: start, dur: self.lasts(line, &mut rest, &mut at)? }
            }
            _ => {
                let Some(name) = rest.first().and_then(|i| i.word()) else { self.say(line, format!("Which color does {me} turn? Write it like: {me}: turns ink")); return None };
                let names = self.w.colors.names();
                let Some(rgb) = color(name) else { self.say(line, format!("There is no color \"{}\".{} Colors: {}, or a code such as #ff8800.", quote(name), self.did(name, rest[0].head, &names), names.join(", "))); return None };
                at = rest[0].span.to;
                rest = &rest[1..];
                Act::Paint { color: Color { name: name.into(), rgb }, dur: self.lasts(line, &mut rest, &mut at)? }
            }
        };
        self.extra(line, rest, at, "");
        Some(act)
    }
    /// `for 2s`, if it is there
    fn lasts(&self, line: &Line, rest: &mut &[Item], at: &mut usize) -> Option<Option<f64>> {
        if !rest.first().is_some_and(|i| i.is("for")) { return Some(None); }
        let Some(Value::Time(t)) = rest.get(1).map(|i| &i.value).filter(|v| matches!(v, Value::Time(t) if *t > 0.0)) else {
            self.fix(line, &[(Span { from: rest[0].span.from, to: end(rest, *at) }, "for 2s")], "How long does it take? In seconds.");
            return None;
        };
        *at = rest[1].span.to;
        *rest = &rest[2..];
        Some(Some(*t))
    }

    /// Work out what is on the page in every shot. A shot without a list goes on with what the one before it had.
    pub fn staging(&self, place: &Place, shots: &mut [Shot]) {
        let things = &place.things;
        let appears = |s: &Shot, n: &str| s.events.iter().any(|e| e.who == n && matches!(e.act, Act::Appear { .. }));
        let listed: Vec<Option<Vec<String>>> = shots.iter().map(|s| s.shows.clone()).collect();
        let named = |n: &str| listed.iter().flatten().any(|l| l.iter().any(|x| x == n)) || shots.iter().any(|s| appears(s, n));
        let explicit: Vec<bool> = things.iter().map(|t| named(&t.name)).collect();
        // A caption under a number comes and goes with it, unless some shot says otherwise
        let with: Vec<Option<usize>> = things.iter().zip(&explicit).map(|(t, e)| {
            if *e { return None; }
            let to = match (&t.mark.down, &t.mark.across) { (Some(Down::Baseline { .. }), Some(a)) => a.thing(), (Some(d), a) => d.thing().or_else(|| a.as_ref().and_then(|a| a.thing())), (None, a) => a.as_ref().and_then(|a| a.thing()) }?;
            things.iter().position(|o| o.name == to)
        }).collect();
        let mut before: Vec<bool> = vec![false; things.len()];
        for (i, list) in listed.iter().enumerate() {
            let shot = &mut shots[i];
            let mut on: Vec<bool> = things.iter().enumerate().map(|(k, t)| match list {
                Some(l) => l.contains(&t.name),
                // Before anything is said, everything is there that isn't introduced later
                None if i == 0 => !explicit[k],
                None => before[k],
            } || appears(shot, &t.name)).collect();
            for k in 0..things.len() { if let Some(to) = with[k] { on[k] = on[to]; } }
            shot.shows = Some(things.iter().zip(&on).filter(|(_, on)| **on).map(|(t, _)| t.name.clone()).collect());
            before = on.iter().zip(things).map(|(on, t)| *on && !shot.events.iter().any(|e| e.who == t.name && e.act == Act::Leave)).collect();
        }
    }

    /// Lines that only a landscape has
    pub fn no_landscape(&self, line: &Line) {
        self.say(line, format!("A page has no {0}, so \"{0}:\" means nothing here. Take the line out, or the page line.", line.name));
    }
    pub fn is_paged(b: &Block) -> bool { b.lines.iter().any(|l| l.name == "page") }
}
