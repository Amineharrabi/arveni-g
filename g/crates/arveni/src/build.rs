//! Things put together from hard parts: where each part is, what it is made of, and how it moves.
//! Soft creatures, whose parts grow out of each other, are read in check.rs.
use crate::check::{a, end, model, open, Check, FILLERS};
use crate::model::*;
use crate::parse::{Block, Item, Line, Tree, Value, What};
use crate::report::{quote, Span};
use crate::words::{color, list, near, rgb, Dict, Setting, Word};
use serde_json::{json, Value as Json};

/// Parts that only grow on something alive
const SOFT: [&str; 2] = ["arms", "spots"];
/// What a line of a make says about one part
enum Says { Spot(Spot), Around(u32), Along(u32), Both }

/// The longest phrase of a list that these items start with, and how many items it takes
pub fn phrase<T>(items: &[Item], phrases: &'static Dict<T>) -> Option<(&'static str, usize)> {
    phrases.0.iter().filter_map(|(p, _)| {
        let n = p.split(' ').count();
        (items.len() >= n && p.split(' ').zip(items).all(|(w, i)| i.is(w) && i.args.is_empty())).then_some((p.as_str(), n))
    }).max_by_key(|(_, n)| *n)
}
fn num(i: Option<&Item>) -> Option<f64> { match i.map(|i| &i.value) { Some(Value::Num(n)) => Some(*n), _ => None } }
/// "hub of front" for `front/hub`
pub fn spoken(path: &str) -> String { path.rsplit('/').collect::<Vec<_>>().join(" of ") }

impl Check<'_> {
    /// Make blocks in an order in which each one comes after those it is made of
    pub fn in_order<'t>(&self, tree: &'t Tree) -> Vec<&'t Block> {
        let all: Vec<&Block> = tree.blocks.iter().filter(|b| b.what == What::Make).collect();
        let uses = |b: &Block, name: &str| b.lines.iter().any(|l| l.clauses.first().and_then(|c| c.first()).is_some_and(|i| i.is(name)));
        let (mut out, mut left): (Vec<&Block>, Vec<&Block>) = (Vec::new(), all.clone());
        while !left.is_empty() {
            let ready = left.iter().position(|b| !left.iter().any(|o| uses(b, &o.name)));
            if ready.is_none() {
                let ring: Vec<String> = left.iter().filter(|b| left.iter().any(|o| uses(o, &b.name))).map(|b| quote(&b.name)).collect();
                self.r.say(left[0].no, format!("{} can't be made of {}, because that goes in a circle.", quote(&left[0].name), if ring.len() < 2 { "itself".into() } else { list(&ring, "and") }));
            }
            out.push(left.remove(ready.unwrap_or(0)));
        }
        out
    }
    /// Does this block put hard parts together, or does it grow a creature?
    pub fn is_built(&self, b: &Block) -> bool {
        let w = self.w;
        b.lines.iter().any(|l| l.clauses.first().is_some_and(|c| c.first().and_then(|i| i.word()).is_some_and(|word| {
            w.shapes.has(word) || w.joints.has(word) || self.makes.iter().any(|m| m.name == word && m.name != b.name) || c[0].args.iter().any(|a| a.key.as_deref().is_some_and(|k| ["of", "facing", "lean"].contains(&k))) || l.name == "moves" && word == "tumbles"
        }) || c.iter().skip(1).any(|i| matches!(i.value, Value::Num(_)))))
    }
    pub fn is_joint(&self, line: &Line) -> bool { line.clauses.first().and_then(|c| c.first()).and_then(|i| i.word()).is_some_and(|w| self.w.joints.has(w)) }

    /// `spokes: bar(thick: 0.01, of: wood) from hub to rim, 12 around`
    pub fn piece(&self, line: &Line, item: &Item, above: &[Part], lines: &[Line]) -> Option<Part> {
        let w = self.w;
        let mut shapes: Vec<&str> = w.shapes.names().into_iter().chain(w.parts.names().into_iter().filter(|p| !SOFT.contains(p))).collect();
        shapes.extend(self.makes.iter().map(|m| m.name.as_str()));
        let written = item.word().unwrap_or("");
        let shape = if shapes.contains(&written) { written } else {
            if self.only_a_kind(line, item) { return None; }
            if SOFT.contains(&written) { self.say(line, format!("{written} need a soft body, and this make has hard parts. Leave them out.")); return None; }
            self.say(line, format!("There is no part {}.{} Parts: {}.", if written.is_empty() { item.value.to_string() } else { format!("\"{}\"", quote(written)) }, self.did(written, item.head, &shapes), shapes.join(", ")));
            near(written, &shapes)?
        };
        let number = |min: f64, max: f64, default: f64| Setting { kind: "number".into(), options: vec![], min: Some(min), max: Some(max), default: json!(default), ..Setting::default() };
        let of = Setting { kind: String::new(), options: w.make.of.names().into_iter().map(String::from).collect(), ..Setting::default() };
        let made = Word { doc: String::new(), args: Dict(vec![("size".into(), number(0.01, 100.0, 1.0))]), count: None, only: String::new(), verbs: vec![] };
        let nested = self.makes.iter().any(|m| m.name == shape);
        let known = if nested { &made } else { w.shapes.get(shape).or(w.parts.get(shape))? };
        let color_ = Setting { default: Json::Null, ..w.make.color.clone() };
        let mut also: Vec<(&str, &Setting)> = vec![("facing", &w.make.facing), ("lean", &w.make.lean)];
        if !nested { also.extend([("color", &color_), ("of", &of)]); }
        let (mut values, _) = self.settings(line, item, shape, known, &also);
        let paint = values.remove("color").and_then(model::<Color>);
        // Without either, a part takes both from the one it is on
        let matter = values.remove("of").and_then(model::<Matter>).or(if above.is_empty() && !nested { Some(Matter::Plain) } else { None });
        let paint = paint.or_else(|| self.natural(matter?));
        let lean = values.remove("lean").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let facing = values.remove("facing").and_then(|v| v.as_str().map(|s| match s { "up" => Dir::Top, "down" => Dir::Bottom, "front" => Dir::Front, "back" => Dir::Back, "left" => Dir::Left, _ => Dir::Right }));
        let count = values.get("count").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
        values.insert("shape".into(), json!(if nested { "made" } else { shape }));
        if nested { values.insert("make".into(), json!(shape)); }
        let chosen = open(&mut values);
        let Some(built) = model::<Shape>(Json::Object(values)) else { self.say(line, format!("This version of the reader can't build a {shape} yet.")); return None };
        let mut part = Part { name: line.name.clone(), shape: built, on: None, color: paint, of: matter, spot: vec![], copies: Copies::default(), facing, lean, chosen };

        let rest = &line.clauses[0][1..];
        let face = w.make.face.iter().any(|f| f == shape);
        let Some(first) = above.first() else {
            if face || shape == "band" { self.say(line, format!("The first part can't be {}. Start with something it can be on.", a(shape))); return None; }
            self.extra(line, rest, item.span.to, " The first part is where the others start from, so it isn't on anything.");
            self.extra_clauses(line, 1, " The first part is where the others start from.");
            return Some(part);
        };
        // The nearest part above is the best guess when a script doesn't say
        let last = above.last().unwrap_or(first);
        if rest.is_empty() && line.clauses.len() < 2 {
            let with = match shape { "band" => format!(" around {} and {}", quote(&first.name), quote(&last.name)), _ if face => format!(" on front of {}", quote(&first.name)), _ => format!(" on top of {}", quote(&last.name)) };
            self.fix(line, &[(Span::at(item.span.to), &with)], format!("Where is \"{}\"? Say what it is on, how far it is from something, or what it reaches from and to.", quote(&line.name)));
            return Some(part);
        }
        let mut from = item.span.to;
        for (i, clause) in line.clauses.iter().enumerate() {
            let items = if i == 0 { rest } else { &clause[..] };
            if items.is_empty() { continue; }
            match self.spot(line, items, from, shape, above, lines) {
                Some(Says::Spot(s)) => {
                    let whole = |s: &Spot| matches!(s, Spot::Span { .. } | Spot::Around { .. } | Spot::Across { .. } | Spot::Between { .. } | Spot::In { .. });
                    if part.spot.iter().any(whole) || whole(&s) && !part.spot.is_empty() { self.extra(line, items, from, " One of these is enough to say where it is."); } else { part.spot.push(s); }
                }
                Some(Says::Around(n)) => part.copies.around = n,
                Some(Says::Along(n)) => part.copies.along = n,
                Some(Says::Both) => part.copies.both = true,
                None => {}
            }
            from = end(items, from);
        }
        if count > 1 && part.copies == Copies::default() { part.copies.around = count; }
        if part.spot.iter().any(|s| matches!(s, Spot::Span { .. } | Spot::Across { .. })) {
            if let Some(long) = item.args.iter().find(|a| matches!(a.key.as_deref(), Some("long" | "facing" | "lean")) || a.key.as_deref() == Some("wide") && shape == "sheet") {
                self.say(line, format!("\"{}\" says nothing here, because \"{}\" reaches from one part to another. Take it out.", long.key.as_deref().unwrap_or(""), quote(&line.name)));
            }
        } else if shape == "band" && !part.spot.is_empty() && !matches!(part.spot[0], Spot::Around { .. }) {
            self.say(line, format!("A band goes around things. Write it like: {}: band around {} and {}", quote(&line.name), quote(&first.name), quote(&last.name)));
        }
        if face && !matches!(part.spot.first(), Some(Spot::Touch { .. })) && !part.spot.is_empty() { self.say(line, format!("{} on a surface. Write it like: {}: {shape} on front of {}", match shape { "eyes" => "Eyes belong", "stalks" => "Stalks belong", _ => "A mouth belongs" }, quote(&line.name), quote(&first.name))); }
        Some(part)
    }

    /// One clause: a place, or how many there are
    fn spot(&self, line: &Line, items: &[Item], from: usize, shape: &str, above: &[Part], lines: &[Line]) -> Option<Says> {
        let w = self.w;
        let first = items.first()?;
        let all = Span { from: first.span.from, to: end(items, from) };
        let target = |rest: &[Item], after: usize, what: &str| self.end_of(line, rest, after, above, lines, what);
        let extra = |rest: &[Item], used: usize, before: usize| self.extra(line, &rest[used..], end(&rest[..used], before), " Several places are separated by commas.");
        if let Some(n) = num(Some(first)) {
            let rest = &items[1..];
            if let Some(word) = rest.first().filter(|i| i.is("around") || i.is("along") || i.is("times")) {
                let around = !word.is("along");
                if word.is("times") { self.fix(line, &[(word.span, "around")], "Copies stand around it, or along it."); }
                if n.fract() != 0.0 || !(1.0..=200.0).contains(&n) { self.say(line, format!("There can be 1 to 200 copies, not {n}.")); return None; }
                self.extra(line, &rest[1..], word.span.to, " Copies go around or along what it is on, so no name follows.");
                return Some(if around { Says::Around(n as u32) } else { Says::Along(n as u32) });
            }
            if let Some((said, used)) = phrase(rest, &w.make.apart) {
                let (of, more) = target(&rest[used..], end(&rest[..used], first.span.to), said)?;
                extra(rest, used + more, first.span.to);
                return Some(Says::Spot(Spot::Apart { by: n, side: model(json!(w.make.apart.get(said)?))?, of }));
            }
            if let Some((said, used)) = phrase(rest, &w.make.touch) {
                // "0.5 on top of" is not touching
                let side = w.make.touch.get(said)?;
                let apart = w.make.apart.0.iter().find(|(_, s)| s == side).map_or("left of", |(n, _)| n.as_str());
                self.fix(line, &[(Span { from: rest[0].span.from, to: end(&rest[..used], 0) }, apart)], format!("With a distance it is \"{n} {apart}\", counted from middle to middle. \"{said}\" touches."));
                return None;
            }
            self.say(line, format!("After the {n} comes a direction: {}. For copies: {n} around, or {n} along.", list(&w.make.apart.names(), "or")));
            return None;
        }
        if items.len() == 3 && items[0].is("on") && items[1].is("both") && items[2].is("sides") { return Some(Says::Both); }
        if first.is("between") {
            let (a, n) = target(&items[1..], first.span.to, "between")?;
            let and = items.get(1 + n).filter(|i| i.is("and"));
            if and.is_none() { self.say(line, "\"between\" needs two parts: between A and B."); return None; }
            let (b, m) = target(&items[n + 2..], end(&items[..n + 2], 0), "and")?;
            extra(items, n + m + 2, first.span.to);
            return Some(Says::Spot(Spot::Between { a, b }));
        }
        if first.is("from") {
            let (a, n) = target(&items[1..], first.span.to, "from")?;
            if !items.get(1 + n).is_some_and(|i| i.is("to")) { self.say(line, format!("\"from {}\" needs an end: from A to B.", spoken(&a.part))); return None; }
            let (b, m) = target(&items[n + 2..], end(&items[..n + 2], 0), "to")?;
            extra(items, n + m + 2, first.span.to);
            if !matches!(shape, "bar" | "limb") { self.say(line, format!("Only a bar reaches from one part to another, and this is {}.", a_or(shape))); return None; }
            if a == b { self.say(line, "It begins and ends at the same spot."); return None; }
            return Some(Says::Spot(Spot::Span { a, b }));
        }
        if first.is("around") || first.is("across") {
            let word = first.word().unwrap_or("");
            if (word == "around") != (shape == "band") || word == "across" && shape != "sheet" {
                self.fix(line, &[(first.span, "on")], format!("Only {} goes \"{word}\" something.", if word == "around" { "a band" } else { "a sheet" }));
                return None;
            }
            let (mut of, mut at) = (Vec::new(), 1);
            loop {
                let (e, n) = target(&items[at..], end(&items[..at], 0), if of.is_empty() { word } else { "and" })?;
                of.push(e);
                at += n;
                if !items.get(at).is_some_and(|i| i.is("and")) { break; }
                at += 1;
            }
            extra(items, at, first.span.to);
            return Some(Says::Spot(if word == "around" { Spot::Around { of } } else { Spot::Across { of } }));
        }
        if first.is("in") {
            let used = if items.len() > 2 && items[1].is("middle") && items[2].is("of") { 3 } else { 1 };
            let (of, n) = target(&items[used..], end(&items[..used], 0), "in middle of")?;
            if used == 1 { self.fix(line, &[(first.span, "in middle of")], "It is \"in middle of\"."); }
            extra(items, used + n, first.span.to);
            return Some(Says::Spot(Spot::In { of }));
        }
        if let Some((said, used)) = phrase(items, &w.make.touch) {
            let side = w.make.touch.get(said)?;
            let (of, n) = target(&items[used..], end(&items[..used], 0), said)?;
            extra(items, used + n, first.span.to);
            return Some(Says::Spot(Spot::Touch { side: if side == "both" { Dir::Left } else { model(json!(side))? }, of, both: side == "both" }));
        }
        if let Some((said, used)) = phrase(items, &w.make.apart) {
            let side = w.make.apart.get(said)?;
            let touch = w.make.touch.0.iter().find(|(_, s)| s == side).map_or("on", |(n, _)| n.as_str());
            self.fix(line, &[(Span { from: all.from, to: end(&items[..used], 0) }, touch)], format!("\"{said}\" needs a distance in meters, as in 0.5 {said} {}. To touch it, it is \"{touch}\".", quote(&above[0].name)));
            return None;
        }
        // Everything up to a known name was meant as the place
        let known = items.iter().position(|i| i.word().is_some_and(|w| above.iter().any(|p| p.name == w)));
        let said = quote(self.r.text(Span { to: known.filter(|k| *k > 0).map_or(all.to, |k| end(&items[..k], 0)), ..all }));
        let ways = format!("Touching: {}. With a distance: 0.5 {}. Or: in middle of, between A and B, from A to B, and for copies: 12 around, 5 along, on both sides.", w.make.touch.names().join(", "), w.make.apart.names().join(", 0.5 "));
        match known {
            Some(0) => self.fix(line, &[(Span::at(first.span.from), "on ")], format!("Where is it, seen from \"{}\"? {ways}", quote(first.word().unwrap_or("")))),
            Some(k) => self.fix(line, &[(Span { from: all.from, to: end(&items[..k], 0) }, "on top of")], format!("I don't know where \"{said}\" is. {ways}")),
            None => self.say(line, format!("I don't know where \"{said}\" is. {ways}")),
        }
        None
    }

    /// `post`, `top of post`, `hub of front` or `top of hub of front`. Also says how many items that took.
    fn end_of(&self, line: &Line, items: &[Item], from: usize, above: &[Part], lines: &[Line], what: &str) -> Option<(End, usize)> {
        let names: Vec<&str> = above.iter().map(|p| p.name.as_str()).collect();
        let fill = items.iter().take_while(|i| i.word().is_some_and(|w| FILLERS.contains(&w) && !names.contains(&w))).count();
        if fill > 0 && fill < items.len() { self.fix(line, &[(Span { from: items[0].span.from, to: items[fill].span.from }, "")], format!("A name directly follows \"{what}\".")); }
        let items_ = &items[if fill < items.len() { fill } else { 0 }..];
        let mut words: Vec<&Item> = Vec::new();
        let mut used = 0;
        while let Some(i) = items_.get(used).filter(|i| i.word().is_some()) {
            words.push(i);
            used += 1;
            if items_.get(used).is_some_and(|o| o.is("of")) { used += 1; } else { break; }
        }
        let Some(base) = words.last() else {
            self.fix(line, &[(Span::at(from), &format!(" {}", quote(names.last().unwrap_or(&"body"))))], format!("\"{what}\" needs the name of a part after it. Parts above this one: {}.", list(&names, "and")));
            return None;
        };
        let word = base.word().unwrap_or("");
        let Some(mut part) = above.iter().find(|p| p.name == word) else {
            let parts = format!("Parts above it: {}.", list(&names, "and"));
            if word == line.name { self.say(line, format!("\"{word}\" can't be placed by itself. {parts}")); }
            else if lines.iter().any(|l| l.name == word && !self.is_joint(l)) { self.say(line, format!("\"{}\" comes later. A part can only refer to parts written above it. {parts}", quote(word))); }
            else { self.say(line, format!("There is no part called \"{}\".{} {parts}", quote(word), self.did(word, base.head, &names))); }
            return None;
        };
        self.plain(line, base);
        let (mut path, mut side) = (word.to_string(), Dir::Middle);
        for i in words.iter().rev().skip(1) {
            let word = i.word().unwrap_or("");
            self.plain(line, i);
            let inside = match &part.shape { Shape::Made { make, .. } => self.makes.iter().find(|m| m.name == *make), _ => None };
            if let Some(p) = inside.and_then(|m| m.parts.iter().find(|p| p.name == word)) { part = p; path = format!("{path}/{word}"); continue; }
            if let (Some(s), true) = (self.w.make.ends.get(word), side == Dir::Middle && std::ptr::eq(*i, words[0])) { side = model(json!(s))?; continue; }
            let options: Vec<&str> = inside.iter().flat_map(|m| m.parts.iter().map(|p| p.name.as_str())).chain(self.w.make.ends.names()).collect();
            self.say(line, format!("\"{}\" has no \"{}\".{} It has {}.", quote(&spoken(&path)), quote(word), self.did(word, i.head, &options), list(&options, "and")));
            return None;
        }
        Some((End { part: path, side }, used + if fill < items.len() { fill } else { 0 }))
    }

    /// `crank: turns on frame, drives back 2.5 times`
    pub fn joint(&self, line: &Line, make: &mut Make, lines: &[Line]) {
        let w = self.w;
        if !make.parts.iter().any(|p| p.name == line.name) {
            let names: Vec<&str> = make.parts.iter().map(|p| p.name.as_str()).collect();
            self.say(line, format!("There is no part called \"{}\" that could move.{} Parts: {}.", quote(&line.name), self.did(&line.name, line.head, &names), list(&names, "and")));
            return;
        }
        let mut from = line.head.to;
        for clause in &line.clauses {
            let (first, before) = (&clause[0], from);
            from = end(clause, from);
            let word = first.word().unwrap_or("");
            let Some(joint) = w.joints.get(word) else {
                self.say(line, format!("\"{}\" isn't a joint.{} A part can: {}.", quote(&first.value.to_string()), self.did(word, first.head, &w.joints.names()), list(&w.joints.names(), "or")));
                continue;
            };
            self.plain(line, first);
            let mut rest = &clause[1..];
            let mut at = first.span.to;
            if word == "drives" {
                let Some((of, used)) = self.end_of(line, rest, at, &make.parts, lines, "drives") else { continue };
                at = end(&rest[..used], at);
                rest = &rest[used..];
                let times = num(rest.first()).unwrap_or(1.0);
                if num(rest.first()).is_some() {
                    if !rest.get(1).is_some_and(|i| i.is("times")) { self.fix(line, &[(Span::at(rest[0].span.to), " times")], "The word \"times\" is missing."); }
                    let used = 1 + rest.get(1).is_some_and(|i| i.is("times")) as usize;
                    at = end(&rest[..used], at);
                    rest = &rest[used..];
                }
                self.extra(line, rest, at, " It is: drives PART 2.5 times.");
                if times == 0.0 { self.say(line, "0 times is no movement at all."); continue; }
                make.drives.push(Drive { from: line.name.clone(), to: of.part, times });
                continue;
            }
            let how: Hinge = match model(json!(word)) { Some(h) => h, None => continue };
            if make.joints.iter().any(|j| j.part == line.name) { self.fix(line, &[(Span { from: before, to: from }, "")], format!("\"{}\" has a joint already, and a part has one. For a second one put a part between them.", quote(&line.name))); continue; }
            let range = joint.range.unwrap_or([0.0, 0.0]);
            let mut j = Joint { part: line.name.clone(), how, on: None, along: None, toward: None, from: range[0], to: range[1] };
            if how == Hinge::Slides {
                let toward = rest.first().and_then(|i| i.word()).and_then(|w| Some(match w { "up" => Dir::Top, "down" => Dir::Bottom, "front" => Dir::Front, "back" => Dir::Back, "left" => Dir::Left, "right" => Dir::Right, _ => return None }));
                if toward.is_some() { j.toward = toward; at = rest[0].span.to; rest = &rest[1..]; }
                else if rest.first().is_some_and(|i| i.is("along")) {
                    let Some((of, used)) = self.end_of(line, &rest[1..], rest[0].span.to, &make.parts, lines, "along") else { continue };
                    at = end(&rest[..used + 1], at);
                    rest = &rest[used + 1..];
                    j.along = Some(of.part);
                }
            }
            if rest.first().is_some_and(|i| i.is("on")) {
                let Some((of, used)) = self.end_of(line, &rest[1..], rest[0].span.to, &make.parts, lines, "on") else { continue };
                if of.part == line.name { self.say(line, format!("\"{}\" can't move on itself.", quote(&line.name))); continue; }
                at = end(&rest[..used + 1], at);
                rest = &rest[used + 1..];
                j.on = Some(of);
            }
            if rest.first().is_some_and(|i| i.is("from")) {
                match (num(rest.get(1)), rest.get(2).is_some_and(|i| i.is("to")), num(rest.get(3))) {
                    (Some(a), true, Some(b)) => {
                        let most = if how == Hinge::Slides { 50.0 } else { 720.0 };
                        if how == Hinge::Turns { self.fix(line, &[(Span { from: at, to: rest[3].span.to }, "")], "What turns goes all the way around, so it has no range. With a range it is hinges or swivels."); }
                        else if a == b { self.say(line, format!("From {a} to {b} is no way at all.")); }
                        else if a.abs() > most || b.abs() > most { self.say(line, format!("That is too far. It can go from -{most} to {most}.")); }
                        else { (j.from, j.to) = (a, b); }
                        at = rest[3].span.to;
                        rest = &rest[4..];
                    }
                    _ => { self.fix(line, &[(Span { from: rest[0].span.from, to: end(rest, at) }, &format!("from {} to {}", range[0], range[1]))], if how == Hinge::Slides { "How far? In meters." } else { "How far? In degrees." }); continue; }
                }
            }
            self.extra(line, rest, at, &format!(" It is: {}.", joint.doc));
            make.joints.push(j);
        }
    }

    /// Everything that moves or drives needs a joint to do it with
    pub fn drives(&self, make: &Make, lines: &[Line]) {
        for d in &make.drives {
            let line = lines.iter().find(|l| l.name == d.from && self.is_joint(l));
            let Some(line) = line else { continue };
            for path in [&d.from, &d.to] {
                if self.has_joint(make, path) || self.unsure.contains(&make.name) { continue; }
                self.say(line, format!("\"{0}\" has no joint, so it can't {1}. Add a line, for example: {0}: turns", quote(path), if path == &d.from { "drive anything" } else { "be driven" }));
            }
            if d.from == d.to { self.say(line, format!("\"{}\" can't drive itself.", quote(&d.from))); }
        }
    }
    fn has_joint(&self, make: &Make, path: &str) -> bool { self.moving(make).iter().any(|(p, _)| p == path) }
    /// Every joint of a make and of the makes in it, and how it moves
    pub fn moving(&self, make: &Make) -> Vec<(String, Hinge)> {
        let mut out: Vec<(String, Hinge)> = make.joints.iter().map(|j| (j.part.clone(), j.how)).collect();
        for p in &make.parts { if let Shape::Made { make, .. } = &p.shape { if let Some(m) = self.makes.iter().find(|m| m.name == *make) { out.extend(self.moving(m).into_iter().map(|(n, h)| (format!("{}/{n}", p.name), h))); } } }
        out
    }
    /// Every part made of light
    pub fn shining(&self, make: &Make) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in &make.parts {
            if p.of == Some(Matter::Light) { out.push(p.name.clone()); }
            if let Shape::Made { make, .. } = &p.shape { if let Some(m) = self.makes.iter().find(|m| m.name == *make) { out.extend(self.shining(m).into_iter().map(|n| format!("{}/{n}", p.name))); } }
        }
        out
    }
    /// The natural color of a material
    pub fn natural(&self, of: Matter) -> Option<Color> {
        let name = serde_json::to_value(of).ok()?.as_str()?.to_string();
        let code = &self.w.make.of.get(&name)?.color;
        Some(Color { rgb: color(code).unwrap_or(rgb(0x808080)), name })
    }

    /// A part named in a shot, as in `opens lid`. `all` are those that could be meant.
    fn part_of(&self, line: &Line, items: &[Item], from: usize, all: &[String], verb: &str, make: &Make) -> Option<(String, usize)> {
        let ways: Vec<String> = all.iter().map(|p| spoken(p)).collect();
        if items.first().is_none_or(|i| i.word().is_none() || i.is("for")) {
            if let [only] = all { return Some((only.clone(), 0)); }
            self.say(line, format!("What does it {verb}? It can be {}.", list(&ways, "or")));
            return None;
        }
        let (e, used) = self.end_of(line, items, from, &make.parts, &[], verb)?;
        if all.contains(&e.part) { return Some((e.part, used)); }
        // "turns front" when only its axle turns
        let inside: Vec<&String> = all.iter().filter(|p| p.starts_with(&format!("{}/", e.part))).collect();
        if let [only] = inside[..] { return Some((only.clone(), used)); }
        self.say(line, format!("\"{}\" can't do that. It can be {}.", quote(&spoken(&e.part)), list(&ways, "or")));
        None
    }

    /// `rolls to oak`, `flies over sea`, `turns crank 2 times for 3s`, `opens lid`
    pub fn mechanics(&self, line: &Line, make: &str, name: &str, items: &[Item]) -> Option<Act> {
        let verb = self.w.verbs.get(name)?;
        let make = self.makes.iter().find(|m| m.name == make)?;
        let (mut rest, mut from) = (&items[1..], items[0].span.to);
        let mut act = json!({ "do": verb.act });
        if let Some(kind) = &verb.part {
            let all: Vec<String> = match kind.as_str() {
                "light" => self.shining(make),
                k => self.moving(make).into_iter().filter(|(_, h)| (*h == Hinge::Turns) == (k == "turns")).map(|(n, _)| n).collect(),
            };
            let (part, used) = self.part_of(line, rest, from, &all, name.trim_end_matches('s'), make)?;
            act["part"] = json!(part);
            from = end(&rest[..used], from);
            rest = &rest[used..];
            if verb.times {
                if let Some(n) = num(rest.first()) {
                    let times = rest.get(1).is_some_and(|i| i.is("times") || i.is("time"));
                    if !times { self.fix(line, &[(Span::at(rest[0].span.to), " times")], "The word \"times\" is missing."); }
                    act["times"] = json!(n);
                    from = end(&rest[..1 + times as usize], from);
                    rest = &rest[1 + times as usize..];
                }
            }
            if rest.first().is_some_and(|i| i.is("for")) {
                match rest.get(1).map(|i| &i.value) {
                    Some(Value::Time(t)) if *t > 0.0 => act["dur"] = json!(t),
                    _ => { self.fix(line, &[(Span { from: rest[0].span.from, to: end(rest, from) }, "for 2s")], "How long does it take? In seconds."); return None; }
                }
                from = rest[1].span.to;
                rest = &rest[2..];
            }
        } else if !verb.ways.is_empty() {
            let word = rest.first().and_then(|i| i.word()).unwrap_or("");
            let thing = |i: &Item| i.word().is_some_and(|w| self.known(w).is_some() || w == "sea");
            let ways: Vec<String> = verb.toward.iter().cloned().chain(verb.ways.iter().map(|w| format!("{w} THING").trim().into())).collect();
            let needs = verb.ways.iter().any(|w| w.is_empty());
            if rest.is_empty() && !needs { act["way"] = json!({ "way": "on" }); }
            else if verb.toward.iter().any(|t| t == word) && self.known(word).is_none() { act["way"] = json!({ "way": word }); from = rest[0].span.to; rest = &rest[1..]; }
            else {
                let link = verb.ways.iter().find(|w| !w.is_empty() && *w == word);
                let used = link.is_some() as usize;
                let fits = |w: &&str| self.known(w).is_some();
                let Some(item) = rest.get(used).filter(|i| link.is_some() || needs || thing(i)) else {
                    self.say(line, format!("{} {name} where? It can be: {}.", quote(&line.name), ways.iter().map(|w| format!("{name} {w}")).collect::<Vec<_>>().join(", ")));
                    return None;
                };
                let link = match link { Some(l) => l.as_str(), None if needs => "to", None => { self.fix(line, &[(Span::at(item.span.from), &format!("{} ", verb.ways[0]))], format!("It is \"{name} {} {}\".", verb.ways[0], quote(item.word().unwrap_or("")))); "to" } };
                let to = item.word().unwrap_or("");
                if to != "sea" && !self.gaps && !fits(&to) {
                    let names = self.names();
                    self.say(line, format!("Nothing here is called \"{}\".{} {}", quote(&item.value.to_string()), self.did(to, item.head, &names), self.inventory(&names)));
                    return None;
                }
                if to == line.name { self.say(line, format!("{} can't do that to itself.", quote(to))); return None; }
                act["way"] = json!({ "way": link, "target": to });
                from = item.span.to;
                rest = &rest[used + 1..];
            }
        }
        self.extra(line, rest, from, "");
        let built = model(act);
        if built.is_none() { self.say(line, format!("This version of the reader can't do \"{name}\" yet.")); }
        built
    }
}

fn a_or(shape: &str) -> String { if ["eyes", "stalks"].contains(&shape) { shape.into() } else { a(shape) } }
