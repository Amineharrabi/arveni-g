//! What the lines mean: a syntax tree to a checked film.
//! Limits, options and defaults all come from the vocabulary, and the model's own types turn words into values,
//! so most new words need nothing here. What happens in the shots is in shots.rs.
use crate::build::phrase;
use crate::{faces, hints, library};
use crate::model::*;
use crate::parse::{Block, Item, Line, Tree, Value, What};
use crate::report::{clip, quote, Report, Span};
use crate::words::{color, color_near, list, near, whole, words, Dict, Setting, Word, Words};
use serde_json::{json, Map, Value as Json};
use std::cell::RefCell;

/// What a thing was built from
#[derive(Clone, Debug, PartialEq)]
pub enum From { Kind(&'static str), Make(String), /** misspelled beyond guessing, so don't judge what it does */ Unknown }
#[derive(Clone, Debug)]
pub struct Known { pub name: String, pub no: usize, pub from: From }

/// A make with settings that differ from its own: what it will be called, what it comes from, and what is different
struct Wanted { line: Line, name: String, from: String, values: Map<String, Json>, size: f64 }

pub struct Check<'a> {
    pub r: &'a Report<'a>,
    pub w: &'static Words,
    pub things: Vec<Known>,
    /// Something in the place couldn't be read, so an unknown name may be all right
    pub gaps: bool,
    pub makes: Vec<Make>,
    /// Makes with lines that couldn't be read. They may have parts we don't know.
    pub unsure: Vec<String>,
    /// The make blocks of this script with the settings they take, to read again for other ones. The library has the rest.
    recipes: Vec<(Word, Block)>, own: Vec<String>, wanted: RefCell<Vec<Wanted>>,
    /// The place is a flat page with so many columns, in a film of this size
    pub paged: bool, pub columns: Option<u32>, pub size: Option<[u32; 2]>,
}

/// Words people put before a name that arveni doesn't
pub const FILLERS: [&str; 17] = ["the", "a", "an", "at", "to", "toward", "towards", "after", "for", "from", "with", "of", "on", "his", "her", "its", "their"];
/// The spec calls `calm` a breeze of this strength
pub const CALM: f64 = 0.05;
/// The largest picture every graphics card can draw, and a smallest one that still shows something
const SIDE: [u32; 2] = [16, 8192];

pub fn check(r: &Report, tree: &Tree) -> Option<Film> {
    let mut c = Check::new(r, tree.lost);
    let film = c.only(tree, What::Film, "The script has no film block. Start with one, for example: film \"The Hat\"");
    let place = c.only(tree, What::Place, "The script has no place block, which says what exists. Add one, for example: place hill { oak: tree on crest }");
    c.gaps |= place.is_none();
    let (size, fps, seed) = c.film(film);
    c.size = Some(size);
    c.own = tree.blocks.iter().filter(|b| b.what == What::Make).map(|b| b.name.clone()).collect();
    for b in c.in_order(tree) { c.recipe(b); }
    let place = place.map(|b| c.place(b));
    let shots = c.shots(tree, place.as_ref());
    let dur = shots.iter().map(|s| s.dur).sum();
    // What came from the library and wasn't needed after all goes back
    let place = place?;
    let mut used: Vec<&str> = place.things.iter().filter_map(|t| if let Kind::Made { make } = &t.kind { Some(make.as_str()) } else { None }).chain(c.own.iter().map(|n| n.as_str())).collect();
    let mut i = 0;
    while let Some(name) = used.get(i).copied() {
        i += 1;
        for p in c.makes.iter().filter(|m| m.name == name).flat_map(|m| &m.parts) { if let Shape::Made { make, .. } = &p.shape { if !used.contains(&make.as_str()) { used.push(make); } } }
    }
    let mut makes: Vec<Make> = c.makes.iter().filter(|m| used.contains(&m.name.as_str())).cloned().collect();
    faces::choose(&mut makes);
    Some(Film { title: film?.name.clone(), size, fps, seed, dur, place, makes, shots })
}

/// Whole numbers stay whole, because the model counts some things
fn number(v: f64) -> Json { if v.fract() == 0.0 && v.abs() < 1e15 { json!(v as i64) } else { json!(v) } }
fn paint(name: &str) -> Option<Json> { let rgb = color(name)?; Some(json!({ "name": name, "rgb": rgb })) }
fn default(s: &Setting) -> Json { if s.kind == "outline" { return json!(outline(s.default.as_str().unwrap_or("")).unwrap_or_default()); } if s.kind == "color" { s.default.as_str().and_then(paint).unwrap_or_default() } else { s.default.as_f64().map_or_else(|| s.default.clone(), number) } }
fn defaults(w: &Word) -> Map<String, Json> { w.args.0.iter().map(|(n, s)| (n.clone(), default(s))).collect() }
/// `0 0.5, 0.2 0.44`: points from top to bottom, each with its distance from the middle and its height
fn outline(text: &str) -> Option<Vec<[f64; 2]>> {
    let all: Option<Vec<[f64; 2]>> = text.split(',').map(|p| { let v: Vec<f64> = p.split_whitespace().map(|n| n.parse().ok().filter(|n: &f64| n.abs() <= 30.0)).collect::<Option<_>>()?; <[f64; 2]>::try_from(v).ok().filter(|v| v[0] >= 0.0) }).collect();
    all.filter(|a| (2..=64).contains(&a.len()))
}
/// How a value would be written in a script
fn written(v: &Json) -> Value {
    match v { Json::Number(n) => Value::Num(n.as_f64().unwrap_or(0.0)), Json::String(s) => Value::Word(s.clone()), v => Value::Word(v["name"].as_str().unwrap_or("").into()) }
}
/// The block as it would be with these values in place of its settings
fn filled(b: &Block, values: &Map<String, Json>) -> Block {
    let mut b = b.clone();
    let parts: Vec<String> = b.lines.iter().map(|l| l.name.clone()).collect();
    for l in &mut b.lines {
        // `size: small 0.92, big 1.35`
        if let (true, Some(Json::String(want))) = (l.name == "size", values.get("size")) {
            if let Some(n) = l.clauses.iter().find(|c| c.len() == 2 && c[0].is(want)) { l.clauses = vec![vec![n[1].clone()]]; continue; }
        }
        for item in l.clauses.iter_mut().flatten() {
            for a in &mut item.args {
                let Value::Word(w) = &a.value else { continue };
                // "of: skin" stays what it is, even if the block calls one of its colors "skin"
                if let Some(v) = values.get(w).map(written).filter(|v| matches!(v, Value::Num(_)) || !matches!(a.key.as_deref(), Some("of" | "facing" | "suckers"))) { a.value = v; }
            }
            let Value::Word(w) = &item.value else { continue };
            if let Some(v) = values.get(w).map(written).filter(|v| matches!(v, Value::Num(_)) && !parts.contains(w)) { item.value = v; }
        }
    }
    b
}
/// Take out a kind that nobody named, and say whether there was one. faces.rs chooses it once everybody is known.
pub fn open(values: &mut Map<String, Json>) -> bool { let open = values.get("kind") == Some(&Json::Null); if open { values.remove("kind"); } open }
/// Let the model's own types read a value
pub fn model<T: serde::de::DeserializeOwned>(v: Json) -> Option<T> { serde_json::from_value(v).ok() }
fn capital(s: &str) -> String { s[..1].to_uppercase() + &s[1..] }
pub fn a(word: &str) -> String { format!("{} {word}", if word.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }) }
fn limits(s: &Setting) -> String {
    match (s.min, s.max) { (Some(a), Some(b)) => format!("between {a} and {b}"), (Some(a), None) => format!("at least {a}"), (None, Some(b)) => format!("at most {b}"), _ => "a number".into() }
}
pub fn end(items: &[Item], or: usize) -> usize { items.last().map_or(or, |i| i.span.to) }

impl<'a> Check<'a> {
    fn new(r: &'a Report<'a>, lost: bool) -> Self {
        Check { r, w: words(), things: Vec::new(), gaps: lost, makes: Vec::new(), unsure: Vec::new(), recipes: Vec::new(), own: Vec::new(), wanted: RefCell::default(), paged: false, columns: None, size: None }
    }
}
impl Check<'_> {
    pub fn say(&self, line: &Line, message: impl Into<String>) { self.r.say(line.no, message); }
    /// Report a problem and show the line without it
    pub fn fix(&self, line: &Line, edits: &[(Span, &str)], message: impl Into<String>) { self.r.fix(line.no, line.span, edits, message); }
    /// The hint for a word that looks like a real one. Corrected lines will have the real one.
    pub fn did(&self, word: &str, span: Span, options: &[&str]) -> String {
        match near(word, options) { Some(o) => { self.r.edit(span, o); format!(" Did you mean \"{}\"?", quote(o)) } None => String::new() }
    }

    fn only<'t>(&self, tree: &'t Tree, what: What, missing: &str) -> Option<&'t Block> {
        let mut found = tree.blocks.iter().filter(|b| b.what == what);
        let first = found.next();
        if first.is_none() && !tree.lost { self.r.say(1, missing); }
        for b in found { self.r.say(b.no, format!("A script has one {} block, and line {} already has it. Put everything into that one.", what.word(), first.map_or(1, |f| f.no))); }
        first
    }

    /// Words left over after everything a line can say. None of them may be ignored.
    pub fn extra(&self, line: &Line, items: &[Item], from: usize, hint: &str) {
        let (Some(first), Some(last)) = (items.first(), items.last()) else { return };
        let cut = Span { from, to: last.span.to };
        match (first.word(), items.get(1).map(|i| &i.value)) {
            (Some("at" | "after" | "in"), Some(Value::Time(t))) if line.at.is_none() => self.fix(line, &[(Span::at(line.span.from), &format!("at {t}s ")), (cut, "")], "The time comes first."),
            _ => self.fix(line, &[(cut, "")], format!("\"{}\" means nothing here, and no word is ever ignored.{hint}", quote(self.r.text(Span { from: first.span.from, to: cut.to })))),
        }
    }
    /// Report every clause after the first `n`
    pub fn extra_clauses(&self, line: &Line, n: usize, hint: &str) {
        for i in n..line.clauses.len() { self.extra(line, &line.clauses[i], end(&line.clauses[i - 1], line.span.from), hint); }
    }
    fn no_time(&self, line: &Line, block: &str) {
        if line.at.is_some() { self.fix(line, &[(Span { from: line.span.from, to: line.head.from }, "")], format!("Only lines in a shot have a time, and this one is in {block}.")); }
    }
    pub fn twice(&self, line: &Line, seen: &mut Vec<(String, usize)>) -> bool {
        if let Some((_, no)) = seen.iter().find(|(n, _)| *n == line.name) { self.say(line, format!("\"{}\" is already set on line {no}. Keep one of the two.", quote(&line.name))); return true; }
        seen.push((line.name.clone(), line.no));
        false
    }
    pub fn taken(&self, no: usize, what: &str, name: &str) {
        if self.w.reserved.iter().any(|r| r == name) { self.r.say(no, format!("The name \"{name}\" is taken, so {what} can't use it. Pick another one. Taken: {}.", self.w.reserved.join(", "))); }
    }

    // ---------------------------------------------------------------- settings

    /// Check one value against the vocabulary. `None` once the problem is reported.
    fn value(&self, line: &Line, owner: &str, key: &str, s: &Setting, v: &Value, at: Span) -> Option<Json> {
        let word = match v { Value::Word(w) | Value::Text(w) => w.as_str(), _ => "" };
        let shown = if word.is_empty() { v.to_string() } else { format!("\"{}\"", quote(word)) };
        let unquote = || if matches!(v, Value::Text(_)) { self.fix(line, &[(at, word)], "Only titles and texts have quotes."); };
        if !s.options.is_empty() {
            let options: Vec<&str> = s.options.iter().map(|o| o.as_str()).collect();
            if options.contains(&word) { unquote(); return Some(json!(word)); }
            if let Some((right, with)) = hints::meant(owner, word).filter(|_| key == "kind") {
                self.r.edit(at, if with.is_empty() { right.to_string() } else { format!("{right}, {with}") });
                let doc = s.docs.get(right).map(|d| format!(" {right}: {d}.")).unwrap_or_default();
                self.say(line, format!("{owner} {} no kind {shown}. What comes closest is {right}{}.{doc} \"{key}\" can be {}.", if owner == "mouth" { "has" } else { "have" }, if with.is_empty() { String::new() } else { format!(" with {with}") }, list(&options, "or")));
                return None;
            }
            if key == "of" { self.say(line, format!("{} made of {shown}.{} \"of\" can be {}.", if options.contains(&"snow") { "No ground is" } else { "Nothing is" }, self.did(word, at, &options), list(&options, "or"))); return None; }
            self.say(line, format!("{owner} has no {key} {shown}.{} \"{key}\" can be {}.", self.did(word, at, &options), list(&options, "or")));
            return None;
        }
        match (s.kind.as_str(), v) {
            ("outline", Value::Text(t)) if outline(t).is_some() => Some(json!(outline(t))),
            ("outline", _) => { self.say(line, format!("\"{key}\" goes from top to bottom, point by point. Each point is how far from the middle and how high, in meters, as in {key}: \"0 0.5, 0.2 0.44, 0.3 0.25, 0.22 0\"")); None }
            ("color", _) if color(word).is_some() => { unquote(); paint(word) }
            ("color", _) => {
                let names = self.w.colors.names();
                let hint = match (near(word, &names), color_near(word)) { (None, Some(c)) => { self.r.edit(at, c); format!(" The closest one here is {c}, or write a code such as #ff8800.") } _ => self.did(word, at, &names) };
                self.say(line, format!("There is no color {shown}.{hint} Colors: {}.", names.join(", ")));
                None
            }
            ("size", Value::Size(size)) => {
                if size.iter().all(|s| (SIDE[0]..=SIDE[1]).contains(s)) { return Some(json!(size)); }
                self.say(line, format!("The picture is {v}, but each side must be between {} and {} pixels.", SIDE[0], SIDE[1]));
                None
            }
            ("size", _) => { self.say(line, format!("The size needs a width and a height, not {v}. Write it like: {key}: 1920x1080")); None }
            (_, Value::Num(n)) => {
                if s.min.is_some_and(|m| *n < m) || s.max.is_some_and(|m| *n > m) { self.say(line, format!("\"{key}\" is {n}, but it must be {}.", limits(s))); return None; }
                if whole(key) && n.fract() != 0.0 { self.fix(line, &[(at, &n.round().to_string())], format!("\"{key}\" is {n}, but it must be a whole number.")); return None; }
                Some(number(*n))
            }
            (_, Value::Time(t)) => { self.fix(line, &[(at, &t.to_string())], format!("\"{key}\" is a plain number, not a time.")); None }
            _ if word.parse::<f64>().is_ok() => { self.fix(line, &[(at, word)], "Numbers have no quotes."); None }
            _ => { self.say(line, format!("\"{key}\" needs a number {}, not {v}.", limits(s))); None }
        }
    }

    /// Every setting of a word, with defaults where the script says nothing. The number is the plain one, as in `gust(0.8)`.
    pub fn settings(&self, line: &Line, item: &Item, name: &str, word: &Word, also: &[(&str, &Setting)]) -> (Map<String, Json>, f64) {
        let mut out = defaults(word);
        if word.count.is_none() && word.args.0.is_empty() && also.is_empty() { self.plain(line, item); return (out, 0.0); }
        let mut count = word.count.as_ref().and_then(|c| c.default.as_f64()).unwrap_or(0.0);
        let known: Vec<(&str, &Setting)> = word.args.0.iter().map(|(n, s)| (n.as_str(), s)).chain(also.iter().copied()).collect();
        let keys: Vec<&str> = known.iter().map(|(n, _)| *n).collect();
        let takes = match &word.count {
            Some(c) => format!("It takes one number {}: {name}({})", limits(c), c.default),
            None => format!("It takes {}.", list(&keys, "and")),
        };
        let mut seen: Vec<&str> = Vec::new();
        for arg in &item.args {
            let Some(key) = &arg.key else {
                if let Some(c) = &word.count {
                    if seen.contains(&"") { self.say(line, format!("\"{name}\" takes one number, not {}.", item.args.len())); break; }
                    seen.push("");
                    if let Some(v) = self.value(line, name, name, c, &arg.value, arg.at).and_then(|v| v.as_f64()) { count = v; }
                    continue;
                }
                // Which setting would take this value?
                let fits = known.iter().find(|(k, s)| !seen.contains(k) && match &arg.value {
                    Value::Word(w) => s.options.iter().any(|o| o == w) || (s.kind == "color" && self.w.colors.has(w)),
                    Value::Num(_) => s.kind == "number",
                    _ => false,
                });
                match fits {
                    Some((k, _)) => { seen.push(k); self.fix(line, &[(arg.head, &format!("{k}: "))], format!("Say which setting {} is.", arg.value)); }
                    None => self.say(line, format!("\"{name}\" doesn't take {}. {takes}", arg.value)),
                }
                continue;
            };
            let found = known.iter().find(|(n, _)| n == key).or_else(|| {
                // "color: teal" means the only color it has
                let guess = near(key, &keys).or_else(|| {
                    let mut colors = known.iter().filter(|(_, s)| s.kind == "color").map(|(n, _)| *n);
                    let only = colors.next().filter(|_| colors.next().is_none());
                    only.filter(|_| ["color", "colour", "tint", "paint"].contains(&key.as_str()))
                }).or_else(|| keys.iter().copied().find(|k| *k == "kind" && ["type", "style", "shape", "look", "pupil", "pupils"].contains(&key.as_str())));
                if let Some(g) = guess { self.r.edit(Span { to: arg.head.from + key.len(), ..arg.head }, g); }
                // It could take more: whoever wrote the block decides
                let more = if guess.is_none() && self.recipes.iter().any(|(_, b)| b.name == name) { format!(" It can have more: write them in the first line of its block, as in make {name}(color: coral) {{, and then color: color in a part.") } else { String::new() };
                self.say(line, format!("\"{name}\" has no setting \"{}\".{} {takes}{more}", quote(key), guess.map(|g| format!(" Did you mean \"{g}\"?")).unwrap_or_default()));
                known.iter().find(|(n, _)| Some(*n) == guess)
            });
            let Some((k, s)) = found else { continue };
            if seen.contains(k) { self.say(line, format!("\"{k}\" is given twice in {name}(...). Keep one of the two.")); continue; }
            seen.push(k);
            if let Some(v) = self.value(line, name, k, s, &arg.value, arg.at) { out.insert(k.to_string(), v); }
        }
        (out, count)
    }
    /// Words that take no brackets, such as `crest`
    pub fn plain(&self, line: &Line, item: &Item) {
        if !item.args.is_empty() { self.fix(line, &[(Span { from: item.head.to, to: item.span.to }, "")], format!("\"{}\" takes no brackets.", quote(item.word().unwrap_or("")))); }
    }

    /// Find a word such as `dusk` in its list, or the one that was probably meant
    pub fn pick(&self, line: &Line, item: &Item, what: &str, dict: &'static Dict<Word>, block: &str) -> Option<(&'static str, &'static Word)> {
        let here: Vec<&'static str> = dict.0.iter().filter(|(_, w)| w.only.is_empty() || w.only == block).map(|(n, _)| n.as_str()).collect();
        let can = format!("\"{what}:\" can be {}.", list(&here, "or"));
        let word = match &item.value {
            Value::Word(w) => w,
            Value::Text(w) => { self.fix(line, &[(item.span, w)], "Only titles and texts have quotes."); w }
            v => { self.say(line, format!("\"{what}:\" can't be {v}. {can}")); return None; }
        };
        let entry = |name: &str| dict.0.iter().find(|(n, _)| n == name).map(|(n, w)| (n.as_str(), w));
        if let Some((name, found)) = entry(word) {
            if !here.contains(&name) { self.say(line, format!("\"{name}\" only works in a {}. Here {can}", found.only)); return None; }
            return Some((name, found));
        }
        if let Some((right, with)) = hints::meant(what, word) {
            let to = if with.is_empty() { right.to_string() } else { format!("{right}({with})") };
            self.fix(line, &[(if with.is_empty() { item.head } else { item.span }, &to)], format!("There is no {what} \"{}\". What comes closest is {to}. {can}", quote(word)));
            return entry(right);
        }
        self.say(line, format!("There is no {what} \"{}\".{} {can}", quote(word), self.did(word, item.head, &here)));
        near(word, &here).and_then(entry)
    }

    // ---------------------------------------------------------------- film

    fn film(&self, b: Option<&Block>) -> ([u32; 2], u32, u32) {
        let mut out: Map<String, Json> = self.w.film.0.iter().map(|(n, s)| (n.clone(), default(s))).collect();
        let (keys, mut seen) = (self.w.film.names(), Vec::new());
        for line in b.iter().flat_map(|b| &b.lines).filter(|l| !l.name.is_empty()) {
            self.no_time(line, "the film block");
            let key = if self.w.film.has(&line.name) { line.name.as_str() } else {
                let hint = match line.name.as_str() { "look" | "style" => " The look is chosen when you render: g render FILM --look NAME", "title" | "name" => " The title stands behind the word film: film \"The Hat\"", _ => "" };
                self.say(line, format!("The film has no setting \"{}\".{} It takes {}.{hint}", quote(&line.name), self.did(&line.name, line.head, &keys), list(&keys, "and")));
                match near(&line.name, &keys) { Some(k) => k, None => continue }
            };
            if self.twice(line, &mut seen) || line.broken { continue; }
            let (Some(setting), Some(item)) = (self.w.film.get(key), line.clauses.first().and_then(|c| c.first())) else { continue };
            self.plain(line, item);
            if let Some(v) = self.value(line, "the film", key, setting, &item.value, item.head) { out.insert(key.into(), v); }
            self.extra(line, &line.clauses[0][1..], item.span.to, "");
            self.extra_clauses(line, 1, "");
        }
        let get = |k: &str| out.get(k).cloned().unwrap_or_default();
        (model(get("size")).unwrap_or([1920, 1080]), model(get("fps")).unwrap_or(24), model(get("seed")).unwrap_or(1))
    }

    // ---------------------------------------------------------------- make

    /// A make block of this script, which may say what can be different about it: `make lamp(glow: gold)`
    fn recipe(&mut self, b: &Block) {
        let mut word = Word::default();
        for a in &b.args {
            let Some(key) = &a.key else { self.r.say(b.no, format!("A setting of a make has a name and a value, as in: make {}(color: coral)", quote(&b.name))); continue };
            let names: Vec<String> = b.lines.iter().filter(|l| l.name == "size" && key == "size").flat_map(|l| &l.clauses).filter(|c| c.len() == 2 && matches!(c[1].value, Value::Num(_))).filter_map(|c| c[0].word().map(String::from)).collect();
            let said = match &a.value { Value::Num(n) => n.to_string(), Value::Word(w) if color(w).is_some() || names.contains(w) => w.clone(), v => {
                let colors = self.w.colors.names();
                self.r.say(b.no, match v {
                    Value::Word(w) if key == "size" => format!("The size {w} needs a number in the block, as in: size: small 0.8, {w} 1.2"),
                    Value::Word(w) => format!("\"{key}\" is {w}, but a setting of a make is a color or a number.{} Colors: {}.", near(w, &colors).map(|c| format!(" Did you mean \"{c}\"?")).unwrap_or_default(), colors.join(", ")),
                    v => format!("\"{key}\" is {v}, but a setting of a make is a color or a number."),
                });
                // Something in its place, so that this mistake is one mistake
                if key == "size" { "1".into() } else { colors[0].to_string() }
            } };
            if word.args.has(key) { self.r.say(b.no, format!("\"{}\" is there twice. Keep one of the two.", quote(key))); continue; }
            word.args.0.push((key.clone(), Setting::like(&said, names, &self.w.colors)));
        }
        for name in b.lines.iter().filter_map(|l| l.clauses.first()?.first()?.word()) { self.load(name); }
        self.make(&filled(b, &defaults(&word)));
        self.recipes.push((word, b.clone()));
    }
    /// Get a make out of the library, unless the script has its own by that name
    fn load(&mut self, name: &str) {
        if self.own.iter().any(|n| n == name) || self.makes.iter().any(|m| m.name == name) { return; }
        let (Some(e), Some(word)) = (library::find(name), self.w.library.get(name)) else { return };
        for part in e.block.lines.iter().filter_map(|l| l.clauses.first()?.first()?.word()) { if part != name { self.load(part); } }
        let r = Report::new(e.src);
        let made = self.read_again(&r, &e.block, &defaults(word));
        self.makes.extend(made);
    }
    fn read_again(&self, r: &Report, b: &Block, values: &Map<String, Json>) -> Option<Make> {
        let mut c = Check::new(r, false);
        c.makes.clone_from(&self.makes);
        c.makes.retain(|m| m.name != b.name);
        c.make(&filled(b, values));
        c.makes.pop()
    }
    /// The makes that things in the place want with settings of their own
    fn variants(&mut self) {
        for q in self.wanted.take() {
            if self.makes.iter().any(|m| m.name == q.name) { continue; }
            let Some(plain) = self.makes.iter().find(|m| m.name == q.from).cloned() else { continue };
            let own = self.recipes.iter().find(|(_, b)| b.name == q.from).map(|(_, b)| (self.r.src, b));
            let Some((src, block)) = own.or_else(|| library::find(&q.from).map(|e| (e.src, &e.block))) else { continue };
            let sound = !self.unsure.contains(&q.from);
            let r = Report::new(src);
            let made = if q.values.is_empty() { plain.clone() } else { self.read_again(&r, block, &q.values).unwrap_or(plain) };
            if let (true, Some(p)) = (sound, r.finish().first()) { self.say(&q.line, format!("{} doesn't work like this. {}", quote(&q.name), p.message)); }
            self.makes.push(Make { size: made.size * q.size, name: q.name, ..made });
        }
    }

    fn make(&mut self, b: &Block) {
        self.taken(b.no, "a make block", &b.name);
        if self.w.kinds.has(&b.name) { self.r.say(b.no, format!("\"{}\" is already a kind of thing. Give this one another name.", b.name)); }
        if self.makes.iter().any(|m| m.name == b.name) { self.r.say(b.no, format!("There is already a make block called \"{}\". Give this one another name.", quote(&b.name))); }
        let words = &self.w.make;
        let built = self.is_built(b);
        let mut make = Make { name: b.name.clone(), moves: Moves::Glides, size: words.size.default.as_f64().unwrap_or(1.0), parts: Vec::new(), built, joints: Vec::new(), drives: Vec::new() };
        let (mut seen, mut all_read) = (Vec::new(), true);
        for line in &b.lines {
            if line.name.is_empty() { all_read = false; continue; }
            self.no_time(line, "a make block");
            if built && self.is_joint(line) { continue; }
            let twice = self.twice(line, &mut seen);
            let setting = match line.name.as_str() { "size" => Some(&words.size), "moves" => Some(&words.moves), _ => None };
            let Some(item) = line.clauses.first().and_then(|c| c.first()).filter(|_| !line.broken) else { all_read &= setting.is_some(); continue };
            if let Some(setting) = setting {
                self.plain(line, item);
                let v = self.value(line, &format!("make {}", quote(&b.name)), &line.name, setting, &item.value, item.head);
                if line.name == "size" { make.size = v.and_then(|v| v.as_f64()).unwrap_or(1.0); } else { make.moves = v.and_then(model).unwrap_or(Moves::Glides); }
                self.extra(line, &line.clauses[0][1..], item.span.to, "");
                self.extra_clauses(line, 1, "");
            } else {
                self.taken(line.no, "a part", &line.name);
                let part = if built { self.piece(line, item, &make.parts, &b.lines) } else { self.part(line, item, &make.parts, &b.lines) };
                match part { Some(p) if !twice => make.parts.push(p), Some(_) => {} None => all_read = false }
            }
        }
        if all_read && make.parts.is_empty() { self.r.say(b.no, format!("\"{}\" has no body. Add a part, for example: body: blob(color: sand)", quote(&b.name))); }
        if !all_read { self.unsure.push(b.name.clone()); }
        for line in b.lines.iter().filter(|l| built && !l.broken && self.is_joint(l)) { self.joint(line, &mut make, &b.lines); }
        self.drives(&make, &b.lines);
        self.makes.push(make);
    }

    /// `eyes: slit on front of head` names the kind and forgets what it is a kind of
    pub fn only_a_kind(&self, line: &Line, item: &Item) -> bool {
        let Some(written) = item.word().filter(|w| !self.w.parts.has(w)) else { return false };
        let says = |shape: &&str| self.w.parts.get(shape).and_then(|p| p.args.get("kind")).is_some_and(|k| k.options.iter().any(|o| o == written));
        let Some(shape) = [if line.name.contains("mouth") { "mouth" } else { "eyes" }, "eyes", "mouth"].into_iter().find(|s| says(s)) else { return false };
        self.fix(line, &[(item.head, &format!("{shape}(kind: {written})"))], format!("\"{written}\" is a kind of {shape}, so it goes in brackets."));
        true
    }

    /// `shell: spiral(turns: 3) on top of body`
    fn part(&self, line: &Line, item: &Item, above: &[Part], lines: &[Line]) -> Option<Part> {
        let w = self.w;
        let shapes = w.parts.names();
        let written = item.word().unwrap_or("");
        if self.only_a_kind(line, item) { return None; }
        let on_body = |s: &str| ["arms", "spots"].contains(&s);
        let shape = if w.parts.has(written) { written } else {
            self.say(line, format!("There is no part {}.{} Parts: {}.", if written.is_empty() { item.value.to_string() } else { format!("\"{}\"", quote(written)) }, self.did(written, item.head, &shapes), shapes.join(", ")));
            near(written, &shapes)?
        };
        let (mut values, _) = self.settings(line, item, shape, w.parts.get(shape)?, &[("color", &w.make.color)]);
        let paint = values.remove("color").and_then(model::<Color>);
        let chosen = open(&mut values);
        values.insert("shape".into(), json!(shape));
        let Some(built) = model::<Shape>(Json::Object(values)) else { self.say(line, format!("This version of the reader can't build a {shape} yet.")); return None };

        let rest = &line.clauses[0][1..];
        let is_face = |s: &str| w.make.face.iter().any(|f| f == s);
        let done = |on: Option<(String, Side)>, color| { self.extra_clauses(line, 1, ""); Some(Part { name: line.name.clone(), shape: built, on, color, of: None, spot: vec![], copies: Copies::default(), facing: None, lean: 0.0, chosen }) };
        let Some(body) = above.first() else {
            if is_face(shape) || on_body(shape) {
                let bodies: Vec<&str> = shapes.iter().copied().filter(|s| !is_face(s) && !on_body(s)).collect();
                self.say(line, format!("The first part is the body, and {shape} can't be one. Start with a body: {}, then put {} on it.", list(&bodies, "or"), quote(&line.name)));
                return None;
            }
            self.extra(line, rest, item.span.to, " The first part is the body, so it isn't on anything.");
            return done(None, paint.or_else(|| model(default(&w.make.color))));
        };
        if shape == "arms" {
            if !matches!(body.shape, Shape::Blob { .. } | Shape::Spun { .. }) { self.say(line, format!("Arms stand all around a round body, a blob or a spun one, and \"{}\" isn't round. Use limb for single arms and legs.", quote(&body.name))); }
            if let Some(first) = above.iter().find(|p| matches!(p.shape, Shape::Arms { .. })) { self.say(line, format!("\"{}\" are arms already. Change their count instead: arms(count: 6)", quote(&first.name))); }
        }
        let side = if is_face(shape) { "on front of" } else if shape == "arms" { "under" } else if shape == "spots" { "on" } else { "on top of" };
        let sides = || list(&w.make.sides.names().iter().map(|s| format!("{s} PART")).collect::<Vec<_>>(), "or");
        if rest.is_empty() {
            self.fix(line, &[(Span::at(item.span.to), &format!(" {side} {}", body.name))], format!("Where does \"{}\" grow? Every part after the body stands {}.", quote(&line.name), sides()));
            return done(None, paint);
        }
        let names: Vec<&str> = above.iter().map(|p| p.name.as_str()).collect();
        // "on top body" and "in front of body" have the right word in the wrong phrase
        let meant = || {
            let known = rest.iter().position(|i| i.word().is_some_and(|w| names.contains(&w))).filter(|n| *n > 0)?;
            let side = w.make.sides.names().into_iter().find(|s| s.split(' ').any(|x| x != "on" && x != "of" && rest[..known].iter().any(|i| i.is(x)))).unwrap_or(side);
            Some((known, side))
        };
        let found = phrase(rest, &w.make.sides).filter(|(_, n)| meant().is_none_or(|(known, _)| known == *n));
        let Some((side, n)) = found else {
            let known = meant();
            let (upto, side) = known.unwrap_or((rest.len(), side));
            let said = quote(self.r.text(Span { from: rest[0].span.from, to: end(&rest[..upto], 0) }));
            let to = if known.is_some() { rest[upto].span.from } else { end(rest, 0) };
            let with = if known.is_some() { format!("{side} ") } else { format!("{side} {}", body.name) };
            self.fix(line, &[(Span { from: rest[0].span.from, to }, &with)], format!("I don't know where \"{said}\" is. Use {}.", sides()));
            return done(None, paint);
        };
        let Some(target) = rest.get(n) else {
            self.fix(line, &[(Span::at(end(rest, 0)), &format!(" {}", body.name))], format!("\"{side}\" needs the name of a part after it. Parts above this one: {}.", list(&names, "and")));
            return done(None, paint);
        };
        let word = target.word().unwrap_or("");
        if !names.contains(&word) {
            let above = format!("Parts above it: {}.", list(&names, "and"));
            if word == line.name { self.say(line, format!("\"{word}\" can't grow from itself. {above}")); }
            else if lines.iter().any(|l| l.name == word) { self.say(line, format!("\"{}\" comes later. A part can only grow from a part written above it. {above}", quote(word))); }
            else { self.say(line, format!("There is no part called {}.{} {above}", if word.is_empty() { target.value.to_string() } else { format!("\"{}\"", quote(word)) }, self.did(word, target.head, &names))); }
            return done(None, paint);
        }
        self.plain(line, target);
        self.extra(line, &rest[n + 1..], target.span.to, "");
        if shape == "arms" && word != body.name { self.fix(line, &[(target.head, &body.name)], format!("Arms carry the whole body, so they are under \"{}\".", quote(&body.name))); }
        done(Some((word.into(), w.make.sides.get(side).and_then(|s| model(json!(s))).unwrap_or(Side::Middle))), paint)
    }

    // ---------------------------------------------------------------- place

    fn place(&mut self, b: &Block) -> Place {
        let w = self.w;
        self.taken(b.no, "a place", &b.name);
        let mut place = Place {
            name: b.name.clone(), sky: self.sky("day", w.sky.get("day").map(defaults).unwrap_or_default()),
            land: Terrain::default(), fog: 0.0, sea: false, headlands: 0, long_grass: true, flowers: Amount::None,
            breeze: w.wind.get("breeze").and_then(|b| b.count.as_ref()?.default.as_f64()).unwrap_or(0.3), page: None, things: Vec::new(),
        };
        self.paged = Self::is_paged(b);
        let library = w.library.names();
        for word in b.lines.iter().filter_map(|l| l.clauses.first()?.first()?.word()) { self.load(near(word, &library).filter(|_| !w.library.has(word)).unwrap_or(word)); }
        if self.paged { place.breeze = 0.0; }
        let (mut seen, mut lines) = (Vec::new(), Vec::new());
        for line in &b.lines {
            if line.name.is_empty() { self.gaps = true; continue; }
            self.no_time(line, "the place block");
            let dict = match line.name.as_str() { "sky" => &w.sky, "far" => &w.far, "land" => &w.land, "air" => &w.air, "wind" => &w.wind, "page" => &w.page, "camera" | "title" if !self.is_kind(line) => {
                self.say(line, format!("\"{}:\" belongs in a shot. A place only says what exists.", line.name));
                continue;
            } _ => {
                let from = self.kind_of(line);
                if let Some(other) = self.known(&line.name) {
                    self.say(line, format!("There is already a thing called \"{}\" on line {}. Give this one another name.", quote(&line.name), other.no));
                    continue;
                }
                self.taken(line.no, "a thing", &line.name);
                self.things.push(Known { name: line.name.clone(), no: line.no, from });
                lines.push(line);
                continue;
            } };
            if self.twice(line, &mut seen) || line.broken { continue; }
            if line.name == "page" {
                place.page = line.clauses.first().and_then(|c| c.first()).and_then(|i| self.page(line, i));
                self.columns = place.page.as_ref().map(|p| p.columns);
                self.extra(line, &line.clauses[0][1..], line.clauses[0][0].span.to, "");
                self.extra_clauses(line, 1, "");
                continue;
            }
            if self.paged { self.no_landscape(line); continue; }
            // Only `far` takes several, separated by commas
            let many = if line.name == "far" { line.clauses.len() } else { 1 };
            let mut far = Vec::new();
            for clause in line.clauses.iter().take(many) {
                let Some(item) = clause.first() else { continue };
                if let Some((name, word)) = self.pick(line, item, &line.name, dict, "place") {
                    let (values, count) = self.settings(line, item, name, word, &[]);
                    if far.contains(&name) { self.say(line, format!("\"{name}\" is there twice. Keep one of the two.")); }
                    far.push(name);
                    match (line.name.as_str(), name) {
                        ("sky", _) => place.sky = self.sky(name, values),
                        ("land", form) => self.land(line, item, form, &values, &mut place),
                        ("air", "clear") => place.fog = 0.0,
                        ("air", _) => place.fog = count,
                        ("wind", "calm") => place.breeze = CALM,
                        ("wind", _) => place.breeze = count,
                        (_, "sea") => place.sea = true,
                        (_, "headlands") => place.headlands = count as u32,
                        _ => self.say(line, format!("This version of the reader can't build \"{name}\" yet.")),
                    }
                }
                match clause.get(1) {
                    Some(next) if line.name == "far" && next.word().is_some_and(|n| dict.has(n)) => self.fix(line, &[(Span::at(item.span.to), ",")], "What is far away is separated by commas."),
                    _ => self.extra(line, &clause[1..], item.span.to, ""),
                }
            }
            self.extra_clauses(line, many, " Only \"far:\" takes a list.");
        }
        if place.land.form == LandForm::Nothing { for line in b.lines.iter().filter(|l| ["sky", "far", "air"].contains(&l.name.as_str())) {
            self.say(line, format!("\"land: nothing\" has no sky and nothing far away, so \"{}:\" means nothing here. Take the line out, or have the emptiest place under a sky: land: flat", line.name));
        } }
        for line in &lines { if let Some(t) = self.thing(line, &place.things) { place.things.push(t); } }
        self.variants();
        if lines.is_empty() && !self.gaps { self.r.say(b.no, format!("Nothing stands in {}, so the camera has nothing to look at. Add a thing, for example: {}", b.title(), if self.paged { "head: text(\"Hello\", size: 96) in middle" } else { "oak: tree on crest" })); }
        self.circles(&place);
        self.heads(&place);
        place
    }

    fn sky(&self, name: &str, values: Map<String, Json>) -> Sky {
        let get = |k: &str, or: &str| values.get(k).cloned().unwrap_or(json!(or));
        Sky {
            time: model(json!(name)).unwrap_or(Time::Day), low: get("sun", "high") != json!("high"), behind: get("sun", "") == json!("behind") || get("moon", "") == json!("behind"),
            moon: model(get("moon", "full")).unwrap_or(Moon::Full), clouds: model(get("clouds", "few")).unwrap_or(Amount::Few), stars: model(get("stars", "none")).unwrap_or(Amount::None),
        }
    }

    fn land(&self, line: &Line, item: &Item, form: &str, values: &Map<String, Json>, place: &mut Place) {
        let get = |k: &str| values.get(k).cloned();
        let of = get("of").and_then(model).unwrap_or_default();
        place.land = Terrain { form: model(json!(form)).unwrap_or_default(), of, color: get("color").and_then(model) };
        let grows = of == Cover::Grass && matches!(place.land.form, LandForm::Hill | LandForm::Flat);
        place.long_grass = grows && get("grass") != Some(json!("short"));
        place.flowers = get("flowers").and_then(model).filter(|_| grows).unwrap_or(Amount::None);
        for a in item.args.iter().filter(|_| !grows) { if let Some(k) = a.key.as_deref().filter(|k| ["grass", "flowers"].contains(k)) {
            self.say(line, format!("Nothing grows on {}, so \"{k}\" means nothing here. Take it out, or have {form}(of: grass).", faces::word(&of)));
        } }
    }

    pub fn is_kind(&self, line: &Line) -> bool { line.clauses.first().and_then(|c| c[0].word()).is_some_and(|k| self.w.kinds.has(k) || self.w.flat.has(k) || self.makes.iter().any(|m| m.name == k)) }
    /// Work out what a thing is built from, before anything refers to it
    fn kind_of(&self, line: &Line) -> From {
        let w = self.w;
        let Some(item) = line.clauses.first().and_then(|c| c.first()) else { return From::Unknown };
        let name = quote(&line.name);
        let word = match &item.value {
            Value::Word(s) => s,
            _ if line.broken => return From::Unknown,
            v => { self.say(line, format!("\"{name}:\" needs a kind of thing, not {v}. Write it like: {name}: tree(age: 60) on crest")); return From::Unknown; }
        };
        let find = |s: &str| w.kinds.0.iter().chain(&w.flat.0).find(|(n, _)| n == s).map(|(n, _)| From::Kind(n)).or_else(|| self.makes.iter().find(|m| m.name == s).map(|m| From::Make(m.name.clone())));
        if let Some(from) = find(word) { return from; }
        for (what, dict) in [("sky", &w.sky), ("far", &w.far), ("land", &w.land), ("air", &w.air), ("wind", &w.wind), ("page", &w.page)] {
            if dict.has(word) { self.fix(line, &[(line.head, what)], format!("\"{word}\" isn't a thing, it belongs after \"{what}:\".")); return From::Unknown; }
        }
        let mut kinds: Vec<&str> = if self.paged { w.flat.names() } else { w.kinds.names() };
        for k in w.library.names().into_iter().chain(self.makes.iter().map(|m| m.name.as_str())) { if !kinds.contains(&k) { kinds.push(k); } }
        self.say(line, format!("There is no kind of thing called \"{0}\".{1} Kinds: {2}. Anything else can be built from parts: make {0} {{ body: {3} }}", quote(word), self.did(word, item.head, &kinds), list(&kinds, "and"), if w.parts.has(word) { word } else { "blob" }));
        near(word, &kinds).and_then(find).unwrap_or(From::Unknown)
    }

    pub fn names(&self) -> Vec<&str> { self.things.iter().map(|k| k.name.as_str()).collect() }
    pub fn known(&self, name: &str) -> Option<&Known> { self.things.iter().find(|k| k.name == name) }
    /// Something the wind can take, and a head can wear
    pub fn is_loose(&self, from: &From) -> bool { matches!(from, From::Make(m) if self.makes.iter().any(|k| k.name == *m && k.loose())) }
    /// Anything alive
    pub fn is_creature(&self, from: &From) -> bool { matches!(from, From::Make(m) if !self.makes.iter().any(|k| k.name == *m && k.built)) }
    pub fn describe(from: &From) -> String { match from { From::Kind(k) => a(k), From::Make(m) => a(&quote(m)), From::Unknown => "a thing".into() } }
    /// `This place has oak and pip.`
    pub fn inventory(&self, names: &[&str]) -> String { if names.is_empty() { "This place has nothing in it.".into() } else { format!("This place has {}.", list(names, "and")) } }

    /// `oak: tree(age: 90) on crest`
    fn thing(&self, line: &Line, above: &[Thing]) -> Option<Thing> {
        let w = self.w;
        if line.broken { return None; }
        let clause = line.clauses.first()?;
        let item = clause.first()?;
        let kind = match &self.known(&line.name)?.from {
            From::Unknown => None,
            From::Make(make) => {
                let none = Word::default();
                let word = self.recipes.iter().find(|(_, b)| b.name == *make).map(|(w, _)| w).or(w.library.get(make)).unwrap_or(&none);
                // Everything comes in every size, unless it says itself which ones there are
                let size = Setting { kind: "number".into(), min: Some(0.05), max: Some(20.0), default: json!(1), ..Setting::default() };
                let also = [("size", &size)];
                let (mut values, _) = self.settings(line, item, make, word, if word.args.has("size") { &[] } else { &also });
                let size = if word.args.has("size") { 1.0 } else { values.remove("size").and_then(|v| v.as_f64()).unwrap_or(1.0) };
                let differ: Vec<&(String, Setting)> = word.args.0.iter().filter(|(k, s)| values.get(k) != Some(&default(s))).collect();
                let said: Vec<String> = differ.iter().map(|(k, _)| format!("{k}: {}", written(&values[k]))).chain((size != 1.0).then(|| format!("size: {size}"))).collect();
                if differ.is_empty() { values.clear(); }
                let name = if said.is_empty() { make.clone() } else { format!("{make}({})", said.join(", ")) };
                if !said.is_empty() { self.wanted.borrow_mut().push(Wanted { line: line.clone(), name: name.clone(), from: make.clone(), values, size }); }
                Some(Kind::Made { make: name })
            }
            From::Kind(k) if w.flat.has(k) => {
                if !self.paged { self.say(line, format!("{} needs a flat page, and this place is a landscape. Give the place a line: page: page(margin: 120). In a landscape, words are a title in a shot.", capital(&a(k)))); return None; }
                self.flat(line, item, k)
            }
            From::Kind(k) if self.paged => { self.say(line, format!("{} only stands in a landscape. On a page there can be {}, and things from make blocks.", capital(&a(k)), list(&w.flat.names(), "and"))); return None; }
            From::Kind(k) => {
                let (mut values, _) = self.settings(line, item, k, w.kinds.get(k)?, &[]);
                // It reads better in a script than it does in code
                if *k == "tree" { if let Some(v) = values.remove("kind") { values.insert("species".into(), v); } }
                values.insert("kind".into(), json!(k));
                let built = model(Json::Object(values));
                if built.is_none() { self.say(line, format!("This version of the reader can't build {} yet.", a(k))); }
                built
            }
        };
        if self.paged { return Some(Thing { name: line.name.clone(), kind: kind?, at: None, mark: self.mark(line, &clause[1..], item.span.to, above) }); }
        let at = self.relation(line, &clause[1..], item.span.to);
        self.extra_clauses(line, 1, " A thing has one kind and one spot.");
        Some(Thing { name: line.name.clone(), kind: kind?, at, mark: Mark::default() })
    }

    fn relation(&self, line: &Line, items: &[Item], from: usize) -> Option<(How, String)> {
        let w = self.w;
        let (first, last) = (items.first()?, items.last()?);
        let names = self.names();
        let all: Vec<&str> = names.iter().copied().chain(w.spots.names()).collect();
        let relations = w.relations.names();
        let other = names.iter().find(|n| **n != line.name).copied().unwrap_or("crest");
        let Some((how, n)) = phrase(items, &w.relations) else {
            // Everything before a known name was meant as the relation
            let end = items.iter().position(|i| i.word().is_some_and(|w| all.contains(&w))).unwrap_or(items.len());
            let said = items[..end].iter().filter_map(|i| i.word()).collect::<Vec<_>>().join(" ");
            let shares = |r: &&str| said.split(' ').any(|w| w.len() > 3 && r.split(' ').any(|x| x == w));
            let guess = near(&said, &relations).or_else(|| relations.iter().copied().find(shares));
            match items.get(end) {
                Some(_) if said.is_empty() => self.fix(line, &[(Span::at(first.span.from), "beside ")], format!("Where does \"{}\" stand? Put a relation before the name: {}.", quote(&line.name), list(&relations, "or"))),
                Some(target) => {
                    let hint = guess.map(|g| format!(" Did you mean \"{g}\"?")).unwrap_or_default();
                    self.fix(line, &[(Span { from: first.span.from, to: target.span.from }, &format!("{} ", guess.unwrap_or("beside")))], format!("\"{}\" isn't a relation.{hint} Relations: {}.", quote(&said), relations.join(", ")));
                }
                None => {
                    let text = quote(self.r.text(Span { from: first.span.from, to: last.span.to }));
                    self.fix(line, &[(Span { from, to: last.span.to }, "")], format!("\"{text}\" means nothing here, and no word is ever ignored. After its kind, a thing can only say where it stands, such as: beside {}.", quote(other)));
                }
            }
            return None;
        };
        let mut rest = &items[n..];
        let fill = rest.iter().take_while(|i| i.word().is_some_and(|w| FILLERS.contains(&w) && !all.contains(&w))).count();
        if fill > 0 && fill < rest.len() {
            self.fix(line, &[(Span { from: rest[0].span.from, to: rest[fill].span.from }, "")], format!("A name directly follows \"{how}\"."));
            rest = &rest[fill..];
        }
        let Some(target) = rest.first() else {
            self.fix(line, &[(Span::at(last.span.to), &format!(" {other}"))], format!("\"{how}\" needs a thing after it."));
            return None;
        };
        let word = target.word().unwrap_or("");
        if let Value::Text(t) = &target.value { self.fix(line, &[(target.span, t)], "Names have no quotes."); return None; }
        let Some(found) = all.iter().find(|n| **n == word) else {
            if !self.gaps { self.say(line, format!("Nothing here is called \"{}\".{} {}", quote(&target.value.to_string()), self.did(word, target.head, &all), self.inventory(&all))); }
            return None;
        };
        self.plain(line, target);
        self.extra(line, &rest[1..], target.span.to, " A thing has one spot.");
        Some((model(json!(how.replace(' ', "")))?, found.to_string()))
    }

    /// Things that stand next to each other in a ring stand nowhere
    fn circles(&self, place: &Place) {
        let things = &place.things;
        let next: Vec<Option<usize>> = things.iter().map(|t| { let (_, to) = t.at.as_ref()?; things.iter().position(|o| o.name == *to) }).collect();
        // Which walk first came by here
        let mut walk = vec![0; things.len()];
        for start in 0..things.len() {
            let mut at = Some(start);
            while let Some(i) = at.filter(|i| walk[*i] == 0) { walk[i] = start + 1; at = next[i]; }
            let Some(met) = at.filter(|i| walk[*i] == start + 1) else { continue };
            let mut ring = vec![met];
            while let Some(i) = next[ring[ring.len() - 1]].filter(|i| *i != met) { ring.push(i); }
            // Tell it from its first line
            let first = (0..ring.len()).min_by_key(|i| ring[*i]).unwrap_or(0);
            ring.rotate_left(first);
            let names: Vec<String> = ring.iter().chain(&ring[..1]).map(|i| quote(&things[*i].name)).collect();
            let no = self.known(&things[ring[0]].name).map_or(1, |k| k.no);
            if ring.len() == 1 { self.r.say(no, format!("{} is placed next to itself, which goes in a circle. Name another thing, or crest.", names[0])); }
            else { self.r.say(no, format!("These things are placed in a circle: {}. Take the relation away from one of them, or put it on crest.", clip(&names.join(" -> "), 200))); }
        }
    }

    /// One thing per head
    fn heads(&self, place: &Place) {
        let mut worn: Vec<(&str, &str)> = Vec::new();
        for t in &place.things {
            let (Some(hat), Some((How::On, head))) = (self.known(&t.name), &t.at) else { continue };
            if !self.is_loose(&hat.from) || !self.known(head).is_some_and(|k| self.is_creature(&k.from)) { continue; }
            match worn.iter().find(|(h, _)| h == head) {
                Some((_, first)) => self.r.say(hat.no, format!("{0} is already wearing {1}, and a head holds one thing. Put {2} somewhere else, for example: beside {0}", quote(head), quote(first), quote(&t.name))),
                None => worn.push((head, &t.name)),
            }
        }
    }
}
