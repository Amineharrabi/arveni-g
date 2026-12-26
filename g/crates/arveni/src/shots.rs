//! What happens: cameras, titles, wind, and everything the things do.
use crate::check::{a, end, model, Check, From, Known, CALM, FILLERS};
use crate::model::*;
use crate::{hints, library};
use crate::parse::{Block, Item, Line, Tree, Value, What};
use crate::report::{quote, Span};
use crate::story::{self, Step};
use crate::words::{list, near, phrase, same_stem, Verb};
use serde_json::json;

const LETTERS: &str = "arrives letter by letter";
const WORDS: &str = "arrives word by word";

fn spells(items: &[Item], phrase: &str) -> bool { items.len() == phrase.split(' ').count() && phrase.split(' ').zip(items).all(|(w, i)| i.is(w)) }

impl Check<'_> {
    pub fn shots(&self, tree: &Tree, place: Option<&Place>) -> Vec<Shot> {
        let blocks: Vec<&Block> = tree.blocks.iter().filter(|b| b.what == What::Shot).collect();
        if blocks.is_empty() && !tree.lost { self.r.say(1, "The script has no shot, so nothing happens. Add one, for example: shot opening for 4s { camera: wide on oak }"); }
        let (mut shots, mut steps, mut start) = (Vec::new(), Vec::new(), 0.0);
        for b in blocks {
            self.taken(b.no, "a shot", &b.name);
            let mut shows = None;
            let mut camera = Camera { frame: Frame::Wide, on: self.things.first().filter(|_| !self.paged).map(|k| k.name.clone()).into_iter().collect(), drifts_toward: None, past: None, still: false };
            let (mut seen, mut here) = (Vec::new(), Vec::new());
            for line in &b.lines {
                let t = line.at.unwrap_or(0.0);
                if t < 0.0 { self.fix(line, &[(Span { from: line.span.from, to: line.head.from }, "")], format!("Times count from the start of the shot, so {t}s doesn't exist.")); }
                else if t >= b.dur { self.say(line, format!("This happens at {t}s, but shot {} is over after {}s. Move it earlier or make the shot longer.", quote(&b.name), b.dur)); }
                let event = |who: &str, act: Act| (line, Step::Do(Event { t, who: who.into(), act }));
                if self.paged && !line.broken { match line.name.as_str() {
                    "camera" => { self.say(line, "A page has no camera, it is seen as it is. To choose what is on it, write: shows: NAME, NAME"); continue; }
                    "title" => { self.say(line, format!("On a page, words are a text in the place block: NAME: text({}) in middle", line.clauses.first().and_then(|c| c.first()).map_or("\"...\"".into(), |i| i.value.to_string()))); continue; }
                    "wind" => { self.no_landscape(line); continue; }
                    "shows" => { if !self.twice(line, &mut seen) { shows = self.shows(line); } continue; }
                    "page" => { for c in &line.clauses { here.extend(self.page_act(line, "page", None, c, place).map(|act| event("page", act))); } continue; }
                    _ => {}
                } }
                match line.name.as_str() {
                    "shows" => self.say(line, "In a landscape everything is always there, and the camera chooses what is seen: camera: medium on NAME"),
                    "camera" => {
                        if line.at.is_some() { self.fix(line, &[(Span { from: line.span.from, to: line.head.from }, "")], "The camera line holds for the whole shot, so it has no time. To change the view, start a new shot."); }
                        if !self.twice(line, &mut seen) && !line.broken { if let Some(c) = self.camera(line, &camera, place) { camera = c; } }
                    }
                    "title" => if !line.broken { here.extend(self.title(line).map(|act| event("title", act))); },
                    "wind" => if !line.broken { here.extend(self.wind(line, b.dur - t).map(|act| event("wind", act))); },
                    "sky" | "far" | "land" | "air" => self.say(line, format!("\"{}:\" belongs in the place block. It stays the same for the whole film.", line.name)),
                    _ => self.acts(line, t, &mut here, place),
                }
            }
            here.sort_by(|a, b| a.1.t().total_cmp(&b.1.t()));
            let events = here.iter().filter_map(|(_, s)| match s { Step::Do(e) => Some(e.clone()), _ => None }).collect();
            shots.push(Shot { name: b.name.clone(), start, dur: b.dur, camera, shows, events });
            start += b.dur;
            steps.extend(here);
        }
        if let Some(place) = place { story::follow(self, place, &steps); }
        if let Some(place) = place.filter(|_| self.paged) { self.staging(place, &mut shots); }
        shots
    }

    /// `close on pip and dot, drifts toward oak`
    fn camera(&self, line: &Line, usual: &Camera, place: Option<&Place>) -> Option<Camera> {
        let frames = self.w.camera.names();
        let clause = line.clauses.first()?;
        let first = clause.first()?;
        let word = first.word().unwrap_or("");
        let use_ = format!("Use {}.", list(&frames, "or"));
        let named = |i: &Item| i.word().is_some_and(|w| self.known(w).is_some());
        let frame = if self.w.camera.has(word) { self.plain(line, first); word } else {
            if ["on", "drifts"].contains(&word) || named(first) {
                self.fix(line, &[(Span::at(first.span.from), match word { "on" => "wide ", "drifts" => "wide, ", _ => "wide on " })], format!("The camera needs a frame first. {use_}"));
                return None;
            }
            if let Some((right, _)) = hints::meant("camera", word) {
                self.fix(line, &[(first.span, right)], format!("There is no camera frame \"{}\". What comes closest is {right}: {}. {use_}", quote(word), self.w.camera.get(right).map_or("", |d| d.as_str())));
                return None;
            }
            self.say(line, format!("There is no camera frame {}.{} {use_}", if word.is_empty() { first.value.to_string() } else { format!("\"{}\"", quote(word)) }, self.did(word, first.head, &frames)));
            near(word, &frames).unwrap_or("wide")
        };
        let mut camera = Camera { frame: model(json!(frame)).unwrap_or(Frame::Wide), ..usual.clone() };
        let (mut rest, mut from) = (&clause[1..], first.span.to);
        if camera.frame == Frame::Over {
            let two = "\"over\" looks past the back of one to the face of another, so it needs both: over A on B";
            if rest.first().is_none_or(|i| i.is("on") || i.is("drifts") || i.is("holds")) { self.say(line, format!("{two}. {}", self.inventory(&self.names()))); return None; }
            let (name, used) = self.target(line, rest, "any", &[], "", "Past whom does the camera look?")?;
            (from, rest) = (end(&rest[..used], from), &rest[used..]);
            if let Some(and) = rest.first().filter(|i| i.is("and") || i.is("at") || i.is("to")) { self.fix(line, &[(and.span, "on")], format!("{two}.")); return None; }
            if rest.is_empty() { self.say(line, format!("{two}. {}", self.inventory(&self.names()))); return None; }
            camera.past = Some(name);
        }
        let mut looks = false;
        match rest.first() {
            Some(on) if on.is("on") => { rest = &rest[1..]; from = on.span.to; looks = true; }
            Some(on) if named(on) => { self.fix(line, &[(Span::at(on.span.from), "on ")], "The word \"on\" is missing."); looks = true; }
            _ => {}
        }
        if looks {
            camera.on.clear();
            loop {
                let part = self.part_seen(line, rest);
                let (name, used) = if let Some(p) = part { p? } else { self.target(line, rest, "any", &[], "", if camera.on.is_empty() { "What does the camera look at?" } else { "What else does the camera look at?" })? };
                if camera.on.contains(&name) { self.fix(line, &[(Span { from, to: end(&rest[..used], from) }, "")], format!("\"{}\" is named twice.", quote(&name))); }
                camera.on.push(name);
                from = end(&rest[..used], from);
                rest = &rest[used..];
                if !rest.first().is_some_and(|i| i.is("and")) { break; }
                if camera.on.len() == 2 { self.fix(line, &[(Span { from, to: end(rest, from) }, "")], "The camera can look at two things at most. For more, use wide."); rest = &[]; break; }
                from = rest[0].span.from.max(from);
                rest = &rest[1..];
            }
        }
        if rest.first().is_some_and(|i| i.is("drifts") || i.is("holds")) {
            self.fix(line, &[(Span::at(from), ",")], format!("A comma goes before \"{}\".", rest[0].word().unwrap_or("")));
            if rest[0].is("drifts") { self.drift(line, rest, &mut camera); } else { self.hold(line, rest, &mut camera); }
        } else { self.extra(line, rest, from, if looks { "" } else { " After the frame comes \"on\" and a thing." }); }
        for (i, clause) in line.clauses.iter().enumerate().skip(1) {
            if clause[0].is("drifts") && camera.drifts_toward.is_none() { self.drift(line, clause, &mut camera); }
            else if clause[0].word().is_some_and(|w| ["holds", "still", "static", "locked", "fixed", "stands", "stays"].contains(&w)) && !camera.still { self.hold(line, clause, &mut camera); }
            // "close on pip, dot"
            else if i == 1 && clause.len() == 1 && named(&clause[0]) && camera.on.len() == 1 && looks { self.fix(line, &[(Span { from: end(&line.clauses[0], 0), to: clause[0].span.from }, " and ")], "Two things are joined by \"and\"."); }
            else { self.extra(line, clause, end(&line.clauses[i - 1], line.span.from), " After the comma the camera can say: drifts toward THING, or: holds still."); }
        }
        if camera.past.is_some() {
            if camera.on.len() > 1 { self.say(line, "\"over\" looks past one to one other. For more, use medium or wide."); return None; }
            if camera.past == camera.on.first().cloned() { self.say(line, "Nobody can be seen past themselves. Name two different ones: over A on B."); return None; }
        }
        let calm = matches!(camera.frame, Frame::Tiny | Frame::Long);
        if let (true, Some(i)) = (calm || camera.still, line.clauses.iter().position(|c| c[0].is("drifts")).filter(|i| *i > 0)) {
            let cut = Span { from: end(&line.clauses[i - 1], line.span.from), to: end(&line.clauses[i], line.span.to) };
            self.fix(line, &[(cut, "")], if calm { format!("A \"{frame}\" picture never moves, so it can't drift.") } else { "It can hold still or drift, not both.".to_string() });
            camera.drifts_toward = None;
        }
        camera.still |= calm;
        if let (Frame::Long, Some(p)) = (camera.frame, place) {
            if p.land.form == LandForm::Nothing { self.say(line, "\"long\" puts somebody in front of the sun or the moon, and \"land: nothing\" has neither. Use close or medium, or a place with a sky."); }
            else if p.sky.time != Time::Night && !p.sky.low { self.say(line, "\"long\" puts somebody in front of the sun, which stands too high for that here. Write in the place: sky: day(sun: low), or take dawn, dusk or night."); }
        }
        Some(camera)
    }
    /// `holds still`
    fn hold(&self, line: &Line, clause: &[Item], camera: &mut Camera) {
        camera.still = true;
        if !(clause.len() == 2 && clause[0].is("holds") && clause[1].is("still")) { self.fix(line, &[(Span { from: clause[0].span.from, to: end(clause, 0) }, "holds still")], "A camera that doesn't move \"holds still\"."); }
    }
    /// `crank of flyer`: a part of something built, and how many items that took
    fn part_seen(&self, line: &Line, items: &[Item]) -> Option<Option<(String, usize)>> {
        let mut n = 1;
        while items.get(n).is_some_and(|i| i.is("of")) && items.get(n + 1).is_some_and(|i| i.word().is_some()) { n += 2; }
        let known = self.known(items.get(n - 1).filter(|_| n > 1)?.word()?)?;
        let From::Make(make) = &known.from else { self.say(line, format!("\"{}\" is {}, and only what is built in a make block has parts to look at.", quote(&known.name), Self::describe(&known.from))); return Some(None) };
        let (mut make, mut path) = (self.makes.iter().find(|m| m.name == *make)?, known.name.clone());
        for (k, i) in items[..n - 1].iter().step_by(2).rev().enumerate() {
            let word = i.word().unwrap_or("");
            let Some(part) = make.parts.iter().find(|p| p.name == word) else {
                let names: Vec<&str> = make.parts.iter().map(|p| p.name.as_str()).collect();
                self.say(line, format!("\"{}\" has no part \"{}\".{} It has {}.", quote(&make.name), quote(word), self.did(word, i.head, &names), list(&names, "and")));
                return Some(None);
            };
            path = format!("{path}/{word}");
            match &part.shape { Shape::Made { make: m, .. } => make = self.makes.iter().find(|o| o.name == *m)?, _ if 2 * (k + 1) < n - 1 => { self.say(line, format!("\"{}\" is a single part.", quote(word))); return Some(None); } _ => {} }
        }
        Some(Some((path, n)))
    }
    fn drift(&self, line: &Line, clause: &[Item], camera: &mut Camera) {
        let mut rest = &clause[1..];
        if rest.first().is_some_and(|i| i.is("toward")) { rest = &rest[1..]; } else {
            let fill = rest.iter().take_while(|i| i.word().is_some_and(|w| FILLERS.contains(&w) && self.known(w).is_none())).count();
            self.fix(line, &[(Span { from: clause[0].span.to, to: rest.get(fill).map_or(end(clause, 0), |i| i.span.from) }, " toward ")], "A drift goes \"toward\" a thing.");
            rest = &rest[fill..];
            if rest.is_empty() { return; }
        }
        if let Some((name, used)) = self.target(line, rest, "any", &[], "", "What does the camera drift toward?") {
            self.extra(line, &rest[used..], end(&rest[..used], 0), "");
            camera.drifts_toward = Some(name);
        }
    }

    /// `"The Hat" in sky, arrives word by word`
    fn title(&self, line: &Line) -> Option<Act> {
        let first = line.clauses.first()?;
        let item = first.first()?;
        let Value::Text(text) = &item.value else {
            let said = Span { from: item.span.from, to: line.span.to };
            self.fix(line, &[(said, &format!("\"{}\"", self.r.text(said)))], "A title goes in quotes.");
            return None;
        };
        if text.trim().is_empty() { self.say(line, "The title is empty. Put some words between the quotes."); }
        let ways = "A title arrives letter by letter or word by word.";
        let arrives = |clause: &[Item]| -> bool {
            if spells(clause, WORDS) { return true; }
            if !spells(clause, LETTERS) { self.fix(line, &[(Span { from: clause[0].span.from, to: end(clause, 0) }, if clause.iter().any(|i| i.is("word") || i.is("words")) { WORDS } else { LETTERS })], ways); }
            false
        };
        let mut rest = &first[1..];
        let mut by_word = false;
        if rest.len() >= 2 && spells(&rest[..2], "in sky") { rest = &rest[2..]; }
        if rest.first().is_some_and(|i| i.is("arrives")) {
            self.fix(line, &[(Span::at(end(&first[..first.len() - rest.len()], 0)), ",")], "A comma goes before \"arrives\".");
            by_word = arrives(rest);
        } else { self.extra(line, rest, end(&first[..first.len() - rest.len()], 0), " A title can only stand \"in sky\"."); }
        for (i, clause) in line.clauses.iter().enumerate().skip(1) {
            let from = end(&line.clauses[i - 1], 0);
            if i == 1 && clause[0].is("arrives") { by_word = arrives(clause); }
            else if i == 1 && spells(clause, "in sky") { self.fix(line, &[(Span { from, to: clause[0].span.from }, " ")], "No comma goes before \"in sky\"."); }
            else { self.extra(line, clause, from, &format!(" After the comma a title can only say how it arrives: {LETTERS}, or {WORDS}.")); }
        }
        Some(Act::Title { text: text.clone(), by_word })
    }

    /// `gust(0.7) for 1.6s`, `calm` or `breeze(0.4)`
    fn wind(&self, line: &Line, left: f64) -> Option<Act> {
        let clause = line.clauses.first()?;
        let item = clause.first()?;
        let (name, word) = self.pick(line, item, "wind", &self.w.wind, "shot")?;
        let (_, power) = self.settings(line, item, name, word, &[]);
        let (mut rest, mut from, mut used, mut dur) = (&clause[1..], item.span.to, 1, left);
        if let (true, Some(next)) = (rest.is_empty(), line.clauses.get(1).filter(|c| c[0].is("for"))) {
            self.fix(line, &[(Span { from, to: next[0].span.from }, " ")], "No comma goes before \"for\".");
            rest = next;
            used = 2;
        }
        if let (Some(Value::Num(n)), true) = (rest.first().map(|i| &i.value), item.args.is_empty()) {
            self.fix(line, &[(Span { from, to: rest[0].span.to }, &format!("({n})"))], "The strength goes in brackets.");
            from = rest[0].span.to;
            rest = &rest[1..];
        }
        let has_for = rest.first().is_some_and(|i| i.is("for"));
        let time = rest.get(has_for as usize).map(|i| (&i.value, i.span));
        let timed = has_for || matches!(time, Some((Value::Time(_), _)));
        if timed && name != "gust" {
            self.fix(line, &[(Span { from: item.span.from, to: end(rest, from) }, "gust(0.7) for 2s")], format!("\"{name}\" lasts until the end of the film, so it has no length. A burst of wind is a gust."));
            rest = &[];
        } else if timed {
            match time {
                Some((Value::Time(t) | Value::Num(t), span)) => {
                    if matches!(time, Some((Value::Num(_), _))) { self.fix(line, &[(span, &format!("{t}s"))], "A length needs its unit, s for seconds."); }
                    if !has_for { self.fix(line, &[(Span::at(span.from), "for ")], "The word \"for\" is missing."); }
                    if *t > 0.0 { dur = *t; } else { self.say(line, format!("A gust must last longer than {t}s.")); }
                    from = span.to;
                    rest = &rest[has_for as usize + 1..];
                }
                _ => { self.fix(line, &[(Span { from: rest[0].span.from, to: end(rest, from) }, "for 2s")], "How long is the gust?"); rest = &[]; }
            }
        }
        self.extra(line, rest, from, if name == "gust" { " A gust can only have a length, such as: for 2s." } else { "" });
        self.extra_clauses(line, used, " There is one wind at a time.");
        Some(match name { "gust" => Act::Gust { power, dur }, "calm" => Act::Breeze { power: CALM }, _ => Act::Breeze { power } })
    }

    // ---------------------------------------------------------------- things that act

    fn acts<'l>(&self, line: &'l Line, t: f64, here: &mut Vec<(&'l Line, Step)>, place: Option<&Place>) {
        let light = |name: &str| self.known(name).filter(|k| self.is_loose(&k.from)).map(|k| k.name.clone());
        // After a line we couldn't read, this light thing may be anywhere. If it names none, any may.
        let which = light(&line.name).or_else(|| line.clauses.iter().flatten().filter_map(|i| i.word()).find_map(light));
        let doubt = || (line, Step::Doubt { t, what: which.clone() });
        if line.name.is_empty() { here.push(doubt()); return; }
        // With gaps in the place, a name we don't know is given the benefit of the doubt
        let unknown = Known { name: line.name.clone(), no: line.no, from: From::Unknown };
        let who = self.known(&line.name).or_else(|| if self.gaps { Some(&unknown) } else { self.stranger(line) });
        let Some(who) = who.filter(|_| !line.broken) else { here.push(doubt()); return };
        for clause in &line.clauses {
            // "wakes and smiles" is two things to do
            for (i, and) in clause.iter().enumerate().filter(|(_, i)| i.is("and")) {
                self.fix(line, &[(Span { from: end(&clause[..i], and.span.from), to: and.span.to }, ",")], "Things that happen together are separated by commas, not by \"and\".");
            }
            for part in clause.split(|i| i.is("and")).filter(|p| !p.is_empty()) {
                let flat = self.paged && (self.is_flat(&who.from) || part[0].word().is_some_and(|w| ["appears", "leaves"].contains(&w)));
                if flat { here.extend(self.page_act(line, &who.name, Some(&who.from), part, place).map(|act| (line, Step::Do(Event { t, who: who.name.clone(), act })))); continue; }
                match self.act(line, who, part) {
                    Ok(act) => here.push((line, Step::Do(Event { t, who: who.name.clone(), act }))),
                    Err(true) => here.push(doubt()),
                    Err(false) => {}
                }
            }
        }
    }

    /// Nobody here has this name. Say so, and find out who was meant.
    fn stranger(&self, line: &Line) -> Option<&Known> {
        let names = self.names();
        if self.is_kind(line) && !line.broken {
            self.say(line, format!("A shot can't add things. Move this line to the place block: {}", quote(self.r.text(Span { from: line.head.from, to: line.span.to }))));
            return None;
        }
        if let Some(k) = self.things.iter().find(|k| match &k.from { From::Kind(n) => *n == line.name, From::Make(n) => *n == line.name, From::Unknown => false }) {
            // If it can't act at all, that is the better thing to say, and act() says it
            if !self.can(&k.from).0.is_empty() || k.from == From::Unknown { self.fix(line, &[(line.head, &k.name)], format!("\"{}\" is a kind of thing. The one in this place is called \"{}\".", quote(&line.name), quote(&k.name))); }
            return Some(k);
        }
        let all: Vec<&str> = names.iter().copied().chain(if self.paged { ["shows", "page"].as_slice() } else { ["camera", "title", "wind"].as_slice() }.iter().copied()).collect();
        self.say(line, format!("Nothing here is called \"{}\".{} {} A shot can also say {}.", quote(&line.name), self.did(&line.name, line.head, &all), self.inventory(&names), if self.paged { "shows and page" } else { "camera, title and wind" }));
        near(&line.name, &all).and_then(|n| self.known(n))
    }

    /// What this thing can do, and what it can't because a part is missing
    pub fn can(&self, from: &From) -> (Vec<&'static str>, Vec<&'static str>) {
        let w = self.w;
        match from {
            From::Kind(k) => (w.kinds.get(k).map(|k| k.verbs.iter().map(|v| v.as_str()).collect()).unwrap_or_default(), Vec::new()),
            From::Unknown => (w.verbs.names(), Vec::new()),
            From::Make(_) if self.is_loose(from) && !self.paged => (w.loose.verbs.iter().map(|v| v.as_str()).collect(), Vec::new()),
            From::Make(m) if self.makes.iter().any(|k| k.name == *m && k.built) => {
                let Some(make) = self.makes.iter().find(|k| k.name == *m) else { return Default::default() };
                let (moving, light) = (self.moving(make), !self.shining(make).is_empty());
                let has = |needs: &Vec<String>| make.parts.iter().any(|p| needs.iter().any(|n| n == shape(&p.shape)));
                let verbs = if self.paged { &w.spread.bodies } else { &w.built.verbs };
                verbs.iter().map(|v| v.as_str()).partition(|v| self.unsure.contains(m) || match w.verbs.get(v).and_then(|v| v.part.as_deref()) {
                    Some("light") => light, Some(k) => moving.iter().any(|(_, h)| (*h == Hinge::Turns) == (k == "turns")), None => w.made.needs.get(v).is_none_or(has),
                })
            }
            From::Make(m) => w.made.verbs.iter().map(|v| v.as_str()).partition(|v| {
                let has = |needs: &Vec<String>| self.makes.iter().filter(|k| k.name == *m).flat_map(|k| &k.parts).any(|p| needs.iter().any(|n| n == shape(&p.shape)));
                self.unsure.contains(m) || w.made.needs.get(v).is_none_or(has)
            }),
        }
    }

    /// One verb and its target. The error says whether something light could have moved.
    fn act(&self, line: &Line, who: &Known, items: &[Item]) -> Result<Act, bool> {
        let (w, me) = (self.w, quote(&who.name));
        let light = self.is_loose(&who.from);
        let first = items.first().ok_or(false)?;
        let word = first.word().unwrap_or("");
        let (can, lacks) = self.can(&who.from);
        if let (From::Kind(k), true) = (&who.from, can.is_empty()) {
            self.fix(line, &[(Span { from: line.head.from, to: line.span.to }, "wind: gust(0.7) for 2s")], format!("{me} is {} and only moves with the wind.", a(k)));
            return Err(false);
        }
        let is = match &who.from { From::Unknown => String::new(), f => format!(" {me} is {} and can: {}.", Self::describe(f), can.iter().filter_map(|v| Some(phrase(v, w.verbs.get(v)?))).collect::<Vec<_>>().join(", ")) };
        let verb_name = if w.verbs.has(word) { word } else {
            let shown = if word.is_empty() { first.value.to_string() } else { format!("\"{}\"", quote(word)) };
            // A verb whose description uses this very word is meant more than one that is only spelled like it: "walks" is not "wakes"
            let told: Vec<&str> = can.iter().copied().filter(|v| w.verbs.get(v).is_some_and(|v| mentions(&v.doc, word))).collect();
            let guess = near(word, &can).or_else(|| near(word, &w.verbs.names())).map(|g| if told.len() == 1 && !same_stem(g, word) { told[0] } else { g });
            if let Some(g) = guess { self.r.edit(first.head, g); }
            let hint = guess.map(|g| format!(" Did you mean \"{g}\"?")).unwrap_or_default();
            // Nothing is spelled like it, but the descriptions may know it: "grabs" is in the one for catches
            let means: Vec<String> = if guess.is_some() { Vec::new() } else { told.iter().map(|v| format!("\"{v}\"")).collect() };
            let means = if means.is_empty() { String::new() } else { format!(" Maybe {} is what you want.", list(&means, "or")) };
            self.say(line, format!("There is no verb {shown}.{hint}{means}{is}"));
            guess.ok_or(true)?
        };
        let verb = w.verbs.get(verb_name).ok_or(true)?;
        let moves_light = light || verb.target.as_deref() == Some("loose");
        if let (true, From::Make(make), Some(part)) = (lacks.contains(&verb_name), &who.from, &verb.part) {
            let how = match part.as_str() { "light" => "of light. Give a part of it: light, for example", "turns" => "that turns. Add a line", _ => "that is hinged or slides. Add a line" };
            let some = self.makes.iter().find(|m| m.name == *make).and_then(|m| m.parts.last()).map_or("lid", |p| p.name.as_str());
            self.say(line, format!("{me} can't do \"{verb_name}\", because {} has no part {how}: {}", quote(make), match part.as_str() { "light" => "ball(of: light)".into(), "turns" => format!("{some}: turns"), _ => format!("{some}: hinges from 0 to 90") }));
            return Err(false);
        }
        if let (true, From::Make(make)) = (lacks.contains(&verb_name), &who.from) {
            let needs = w.made.needs.get(verb_name).cloned().unwrap_or_default();
            let part = needs.first().map_or("eyes", |n| n.as_str());
            let body = self.makes.iter().find(|m| m.name == *make).and_then(|m| m.parts.first()).map_or("body", |p| p.name.as_str());
            let side = if w.make.face.iter().any(|f| f == part) { "on front of" } else { "under" };
            self.say(line, format!("{me} can't do \"{verb_name}\", because {0} has no {1}. Add a line to make {0}: {part}: {part} {side} {2}", quote(make), list(&needs, "or"), quote(body)));
            return Err(false);
        }
        if !can.contains(&verb_name) {
            if w.verbs.has(word) { self.say(line, format!("{me} can't do \"{verb_name}\".{is}")); }
            return Err(moves_light);
        }
        if !first.args.is_empty() {
            let inside: Vec<String> = first.args.iter().map(|a| a.value.to_string()).collect();
            let link = verb.word.as_ref().map(|w| format!(" {w}")).unwrap_or_default();
            self.fix(line, &[(Span { from: first.head.to, to: first.span.to }, &format!("{link} {}", inside.join(" ")))], "Verbs have no brackets.");
            return Err(moves_light);
        }
        if let (From::Make(make), true) = (&who.from, verb.part.is_some() || !verb.ways.is_empty() || w.built.verbs.iter().any(|v| v == verb_name) && !w.made.needs.has(verb_name)) { return self.mechanics(line, make, verb_name, items).ok_or(false); }
        self.finish(line, who, verb_name, verb, items).ok_or(moves_light)
    }

    /// The words after a verb: `at dot`, `hat to dot`, `off`
    fn finish(&self, line: &Line, who: &Known, name: &str, verb: &Verb, items: &[Item]) -> Option<Act> {
        let me = quote(&who.name);
        let is_name = |i: &Item| i.word().is_some_and(|w| self.known(w).is_some() || verb.also.iter().any(|a| a == w));
        let creature = |i: &Item| i.word().and_then(|w| self.known(w)).is_some_and(|k| self.is_creature(&k.from));
        let light = |i: &&Item| i.word().and_then(|w| self.known(w)).is_some_and(|k| self.is_loose(&k.from));
        let mut from = items[0].span.to;
        let mut rest = &items[1..];
        let mut act = json!({ "do": verb.act });
        let lead = format!("{name}{}", verb.word.as_ref().map(|w| format!(" {w}")).unwrap_or_default());
        if let Some(link) = &verb.word {
            // Everything between the verb and a name should be that one word: not "waves to the dot"
            let between = rest.iter().take_while(|i| !is_name(i) && i.word().is_some_and(|w| w == link || FILLERS.contains(&w))).count();
            let right = between == 1 && rest[0].is(link);
            if verb.target.is_none() { if rest.first().is_some_and(|i| i.is(link)) { self.plain(line, &rest[0]); from = rest[0].span.to; rest = &rest[1..]; } }
            else if right { from = rest[0].span.to; rest = &rest[1..]; }
            else if rest.get(between).is_some_and(|i| is_name(i) || (between > 0 && i.word().is_some())) {
                self.fix(line, &[(Span { from, to: rest[between].span.from }, &format!(" {link} "))], format!("It is \"{lead}\", and then the name."));
                rest = &rest[between..];
            }
        }
        if let Some(want) = &verb.target {
            // "gives dot hat" says it the wrong way around
            if let (Some(_), Some(to)) = (&verb.to, rest.first().filter(|i| creature(i))) {
                let what = rest.iter().find(light).map_or("it".into(), |i| i.value.to_string());
                self.fix(line, &[(Span { from: to.span.from, to: end(rest, from) }, &format!("{what} to {}", to.value))], "First comes what, then to whom.");
                return None;
            }
            let question = format!("{me} {lead} {}?", if want == "creature" { "whom" } else { "what" });
            let (target, used) = self.target(line, rest, want, &verb.also, &who.name, &question)?;
            if target == who.name { self.say(line, format!("{me} can't do that to itself. Name another thing after \"{lead}\".")); return None; }
            act["target"] = json!(target);
            from = end(&rest[..used], from);
            rest = &rest[used..];
        }
        if let Some(to) = &verb.to {
            let question = format!("{me} {name} it to whom?");
            if !rest.first().is_some_and(|i| i.is("to")) {
                let whom = rest.iter().find(|i| creature(i)).map(|i| i.value.to_string());
                let whom = whom.or_else(|| self.things.iter().find(|k| k.name != who.name && k.from != From::Unknown && self.fits(to, &k.from)).map(|k| quote(&k.name)));
                match whom { Some(whom) => self.fix(line, &[(Span { from, to: end(rest, from) }, &format!(" to {whom}"))], question), None => self.say(line, format!("{question} This place has nobody else. Add someone, for example: {}", library::example(false))) }
                return None;
            }
            let (receiver, used) = self.target(line, &rest[1..], to, &[], "", &question)?;
            act["to"] = json!(receiver);
            from = end(&rest[..used + 1], from);
            rest = &rest[used + 1..];
        }
        self.extra(line, rest, from, "");
        let built = model(act);
        if built.is_none() { self.say(line, format!("This version of the reader can't do \"{name}\" yet.")); }
        built
    }

    /// Does this thing fit what a verb wants?
    fn fits(&self, want: &str, from: &From) -> bool {
        *from == From::Unknown || match want { "loose" => self.is_loose(from), "creature" => self.is_creature(from), _ => true }
    }
    /// Read a name and check that it can be the target. Also says how many items that took. `question` is for when it is missing.
    fn target(&self, line: &Line, items: &[Item], want: &str, also: &[String], me: &str, question: &str) -> Option<(String, usize)> {
        let fits: Vec<&str> = self.things.iter().filter(|k| self.fits(want, &k.from) && k.name != me).map(|k| k.name.as_str()).chain(also.iter().map(|a| a.as_str())).collect();
        let choice = match (fits.is_empty(), want) {
            (true, "loose") => format!("This place has nothing light enough. Add a line to it, for example: {}", library::example(true)),
            (true, "creature") => format!("This place has nobody else. Add a line to it, for example: {}", library::example(false)),
            (true, _) => "This place has nothing else in it.".to_string(),
            (false, "loose") => format!("Only something light works here: {}.", list(&fits, "or")),
            (false, "creature") => format!("Only a creature works here: {}.", list(&fits, "or")),
            _ => format!("It can be {}.", list(&fits, "or")),
        };
        let special = |w: &str| also.iter().any(|a| a == w);
        let known = |i: &Item| i.word().is_some_and(|w| self.known(w).is_some() || special(w));
        let mut skip = items.iter().take_while(|i| !known(i) && i.word().is_some_and(|w| FILLERS.contains(&w))).count();
        if skip >= items.len() { skip = 0; }
        let Some(item) = items.get(skip) else { self.say(line, format!("{question} {choice}")); return None };
        if skip > 0 {
            let extra = Span { from: items[0].span.from, to: item.span.from };
            self.fix(line, &[(extra, "")], format!("\"{}\" doesn't belong here.", quote(self.r.text(extra).trim())));
        }
        let Some(word) = item.word() else {
            match &item.value { Value::Text(t) => self.fix(line, &[(item.span, t)], "Names have no quotes."), v => self.say(line, format!("{question} {v} isn't a name. {choice}")) }
            return None;
        };
        self.plain(line, item);
        if special(word) { return Some((word.into(), skip + 1)); }
        match self.known(word) {
            Some(k) if self.fits(want, &k.from) => Some((word.into(), skip + 1)),
            Some(k) => { self.say(line, format!("{question} {} is {}. {choice}", quote(word), Self::describe(&k.from))); None }
            None if self.gaps => Some((word.into(), skip + 1)),
            None => {
                let what = if self.w.reserved.iter().any(|r| r == word) { format!("\"{word}\" isn't a thing.") } else { format!("Nothing here is called \"{}\".{}", quote(word), self.did(word, item.head, &fits)) };
                self.say(line, format!("{what} {choice}"));
                near(word, &fits).map(|n| (n.into(), skip + 1))
            }
        }
    }
}

/// The word a shape has in the vocabulary
fn shape(s: &Shape) -> &'static str {
    match s { Shape::Slug { .. } => "slug", Shape::Blob { .. } => "blob", Shape::Spiral { .. } => "spiral", Shape::Limb { .. } => "limb", Shape::Stalks { .. } => "stalks", Shape::Eyes { .. } => "eyes", Shape::Mouth { .. } => "mouth", Shape::Arms { .. } => "arms", _ => "part" }
}
/// Is this word, in any form, in a description?
fn mentions(doc: &str, word: &str) -> bool {
    word.len() >= 4 && doc.split(|c: char| !c.is_alphabetic()).any(|d| d.len() >= 4 && same_stem(&d.to_lowercase(), &word.to_lowercase()))
}
