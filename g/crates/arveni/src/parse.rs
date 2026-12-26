//! Tokens to blocks and lines. This file knows the grammar and none of the vocabulary.
//! After a mistake it goes on at the next line, or as if the obvious thing had been written.
use crate::lex::{Tok, Token};
use crate::report::{quote, Report, Span};
use crate::words::{near, words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What { Film, Place, Make, Shot }
impl What {
    pub fn of(word: &str) -> Option<What> {
        Some(match word { "film" => What::Film, "place" => What::Place, "make" => What::Make, "shot" => What::Shot, _ => return None })
    }
    pub fn word(self) -> &'static str { match self { What::Film => "film", What::Place => "place", What::Make => "make", What::Shot => "shot" } }
    /// The first line of such a block, done right
    fn example(self) -> &'static str { match self { What::Film => r#"film "The Hat" {"#, What::Place => "place hill {", What::Make => "make snail {", What::Shot => "shot opening for 4s {" } }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value { Word(String), Text(String), Num(f64), Time(f64), Size([u32; 2]) }
impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Value::Word(w) => f.write_str(&quote(w)),
            Value::Text(t) => write!(f, "\"{}\"", quote(t)),
            Value::Num(n) => write!(f, "{n}"),
            Value::Time(t) => write!(f, "{t}s"),
            Value::Size([w, h]) => write!(f, "{w}x{h}"),
        }
    }
}

/// `key` and `head` are only the words themselves, `span` is everything
#[derive(Clone, Debug)]
pub struct Arg { pub key: Option<String>, pub head: Span, pub value: Value, pub at: Span }
#[derive(Clone, Debug)]
pub struct Item { pub value: Value, pub args: Vec<Arg>, pub head: Span, pub span: Span }
impl Item {
    pub fn word(&self) -> Option<&str> { match &self.value { Value::Word(w) => Some(w), _ => None } }
    pub fn is(&self, word: &str) -> bool { self.word() == Some(word) }
}

#[derive(Clone, Debug)]
pub struct Line { pub no: usize, pub span: Span, pub at: Option<f64>, pub name: String, pub head: Span, pub clauses: Vec<Vec<Item>>, /** Something in it was reported already */ pub broken: bool }
#[derive(Clone, Debug)]
pub struct Block {
    pub what: What,
    /// The film's title, or the block's name
    pub name: String,
    pub dur: f64, pub no: usize, pub lines: Vec<Line>,
    /// `make lamp(glow: gold)`: what can be different each time it is used
    pub args: Vec<Arg>, pub head: Span,
}
impl Block {
    /// How messages refer to it
    pub fn title(&self) -> String { if self.what == What::Film { "the film block".into() } else { format!("{} {}", self.what.word(), quote(&self.name)) } }
}
/// `lost` means some stretch of the script couldn't be understood, so something may only seem to be missing
#[derive(Clone, Debug, Default)]
pub struct Tree { pub blocks: Vec<Block>, pub lost: bool }

struct Parser<'a, 'r> {
    r: &'r Report<'a>, toks: Vec<Token<'a>>, i: usize,
    /// Up to which token `untangle` has looked, which settings without brackets it found there, and the time that goes on for the next line
    told: usize, loose: Vec<usize>, carry: Option<f64>,
}

pub fn parse<'a>(r: &Report<'a>, toks: Vec<Token<'a>>) -> Tree {
    let mut p = Parser { r, toks, i: 0, told: 0, loose: Vec::new(), carry: None };
    let mut tree = Tree::default();
    loop {
        p.blank();
        let no = p.no();
        match p.tok(0) {
            Tok::End => return tree,
            Tok::Sym('}') => { r.say(no, "This \"}\" closes nothing. Take it out."); p.i += 1; }
            Tok::Name(w) if What::of(w).is_some() => { let what = What::of(w).unwrap_or(What::Film); let b = p.block(what); tree.blocks.push(b); }
            _ if p.at_line() => match tree.blocks.pop() {
                // Most likely a "}" came too early. Read on as if it hadn't.
                Some(mut b) => {
                    r.say(no, format!("This line is outside every block, because {} above it is already closed. Move the \"}}\" below the last line of the block.", b.title()));
                    p.body(&mut b, false);
                    tree.blocks.push(b);
                }
                None => {
                    let line = quote(r.text(p.stretch(p.i)));
                    r.say(no, format!("\"{line}\" is outside every block. What exists goes inside place NAME {{ ... }}, what happens goes inside shot NAME for 4s {{ ... }}."));
                    p.skip_to_block();
                    tree.lost = true;
                }
            },
            Tok::Bad => { p.skip_to_block(); tree.lost = true; }
            Tok::Name(w) => {
                let guess = near(w, &["film", "place", "make", "shot"]);
                let hint = guess.map(|g| format!(" Did you mean \"{g}\"?")).unwrap_or_default();
                // "scene two for 4s" is a shot, whatever it calls itself
                let shape = match (p.tok(1), p.tok(2)) { (Tok::Name(_), Tok::Name("for")) => Some("shot"), (Tok::Text(_), _) => Some("film"), _ => None };
                let message = format!("A block can't start with \"{}\".{hint} It starts with film, place, make or shot.", quote(w));
                match guess.or(shape).and_then(What::of) {
                    Some(what) => { r.fix(no, p.header(p.i), &[(p.span(), what.word())], message); let b = p.block(what); tree.blocks.push(b); }
                    None => { r.say(no, message); p.skip_to_block(); tree.lost = true; }
                }
            }
            t => { r.say(no, format!("A block starts with film, place, make or shot, but here is {}.", show(t))); p.skip_to_block(); tree.lost = true; }
        }
    }
}

fn show(t: Tok) -> String {
    match t {
        Tok::Name(w) => format!("\"{}\"", quote(w)), Tok::Text(t) => format!("the text \"{}\"", quote(t)), Tok::Num(n) => format!("the number {n}"),
        Tok::Time(t) => format!("the time {t}s"), Tok::Size([w, h]) => format!("the size {w}x{h}"), Tok::Sym(c) => format!("\"{c}\""),
        Tok::Line => "the end of the line".into(), Tok::End => "the end of the script".into(), Tok::Bad => "something unreadable".into(),
    }
}

impl<'a> Parser<'a, '_> {
    /// The token `n` steps ahead. The last one is always `End`, and nothing gets past it.
    fn tok(&self, n: usize) -> Tok<'a> { self.toks.get(self.i + n).map_or(Tok::End, |t| t.tok) }
    fn no(&self) -> usize { self.toks.get(self.i).or(self.toks.last()).map_or(1, |t| t.line) }
    fn span(&self) -> Span { self.toks.get(self.i).or(self.toks.last()).map_or(Span::at(0), |t| t.span) }
    /// Where the token before this one ended
    fn after(&self) -> usize { self.i.checked_sub(1).and_then(|i| self.toks.get(i)).map_or(0, |t| t.span.to) }
    fn eat(&mut self, c: char) -> bool { let yes = self.tok(0) == Tok::Sym(c); if yes { self.i += 1; } yes }
    fn blank(&mut self) { while self.tok(0) == Tok::Line { self.i += 1; } }
    fn ends(&self) -> bool { matches!(self.tok(0), Tok::Line | Tok::End | Tok::Sym('}')) }

    /// `shot b for 3s {` inside another block means that block was never closed
    fn at_block(&self) -> bool { matches!(self.tok(0), Tok::Name(w) if What::of(w).is_some()) && !matches!(self.tok(1), Tok::Sym(_) | Tok::Line | Tok::End) }
    /// `pip:` or `at 2s`
    fn at_line(&self) -> bool { matches!((self.tok(0), self.tok(1)), (Tok::Name(_), Tok::Sym(':')) | (Tok::Name("at"), Tok::Time(_) | Tok::Num(_))) }

    /// Everything from a token up to one that ends the line
    fn until(&self, first: usize, end: impl Fn(Tok) -> bool) -> Span {
        let toks = &self.toks[first.min(self.toks.len())..];
        let from = toks.first().map_or(0, |t| t.span.from);
        Span { from, to: toks.iter().take_while(|t| !end(t.tok)).last().map_or(from, |t| t.span.to) }
    }
    fn stretch(&self, first: usize) -> Span { self.until(first, |t| matches!(t, Tok::Line | Tok::End | Tok::Sym('}'))) }
    /// `shot a for 4s {`, with the brace if there is one
    fn header(&self, first: usize) -> Span {
        let mut s = self.until(first, |t| matches!(t, Tok::Line | Tok::End | Tok::Sym('{' | '}')));
        if let Some(brace) = self.toks.iter().skip(first).find(|t| t.span.from >= s.to && t.tok != Tok::Line).filter(|t| t.tok == Tok::Sym('{')) { s.to = brace.span.to; }
        s
    }

    fn skip_to_block(&mut self) {
        loop {
            self.i += 1;
            let fresh = matches!(self.toks.get(self.i - 1).map(|t| t.tok), Some(Tok::Line | Tok::Sym('}')));
            if self.tok(0) == Tok::End || (fresh && self.at_block()) { return; }
        }
    }
    /// Step over { ... }, but never into the next block
    fn skip_braces(&mut self) {
        let mut depth = 0;
        loop {
            match self.tok(0) {
                Tok::End => return,
                Tok::Line if matches!(self.tok(1), Tok::Name(w) if What::of(w).is_some()) => return,
                Tok::Sym('{') => depth += 1,
                Tok::Sym('}') => { depth -= 1; if depth <= 0 { self.i += 1; return; } }
                _ => {}
            }
            self.i += 1;
        }
    }
    fn give_up_line(&mut self) { while !self.ends() { if self.tok(0) == Tok::Sym('{') { self.skip_braces(); } else { self.i += 1; } } }

    // ---------------------------------------------------------------- the first line of a block

    fn block(&mut self, what: What) -> Block {
        let (r, first) = (self.r, self.i);
        let mut b = Block { what, name: String::new(), dur: 0.0, no: self.no(), lines: Vec::new(), args: Vec::new(), head: self.header(self.i) };
        self.i += 1;
        let line = self.header(first);
        if self.tok(0) == Tok::Sym(':') { r.fix(b.no, line, &[(self.span(), "")], format!("No \":\" goes after {}.", what.word())); self.i += 1; }
        let mut fine = if what == What::Film { self.film_head(&mut b, line) } else { self.name_head(&mut b, line) };
        if fine && what == What::Shot { fine = self.length(&mut b, line); }
        if fine && what == What::Make && self.eat('(') { match self.args(&b.name, line) { Some(args) => b.args = args, None => fine = false } }
        if !fine && b.dur == 0.0 { b.dur = f64::INFINITY; } // so nothing seems to happen after its end
        if !self.ends() && self.tok(0) != Tok::Sym('{') {
            let (from, start) = (self.after(), self.i);
            let odd = show(self.tok(0));
            while !self.ends() && self.tok(0) != Tok::Sym('{') { self.i += 1; }
            let first = start + matches!(self.peek(start), Tok::Sym(',' | '(')) as usize;
            if what == What::Film && self.opens(first) == Some(first) { self.head_settings(b.no, line, first); } else if fine { r.fix(b.no, line, &[(Span { from, to: self.after() }, "")], format!("Expected \"{{\" but found {odd}.")); }
            fine = false;
        }
        self.blank();
        if self.eat('{') { self.body(&mut b, true); }
        else if self.at_line() {
            if fine { r.fix(b.no, line, &[(Span::at(line.to), " {")], format!("The lines of {} go inside {{ and }}.", b.title())); }
            self.body(&mut b, true);
        } else if what != What::Film && fine { r.fix(b.no, line, &[(Span::at(line.to), " { ... }")], format!("{} has no block.", cap(&b.title()))); }
        b
    }

    /// `film "X", size: 1080x1080, seed: 3`: the settings belong inside the block, one below the other
    fn head_settings(&self, no: usize, line: Span, first: usize) {
        let mut edits = vec![(Span { from: self.before(first - matches!(self.peek(first - 1), Tok::Sym('(')) as usize), to: self.toks[first].span.from }, " {")];
        for i in first..self.i {
            let here = self.toks[i].span;
            if self.opens(i) == Some(i) { edits.push((if i == first { Span::at(here.from) } else { Span { from: self.before(i), to: here.from } }, "\n")); }
            if self.peek(i) == Tok::Sym(')') { edits.push((here, "")); }
        }
        // A brace that comes after them has moved up. Without one the block ends here.
        edits.push(if self.tok(0) == Tok::Sym('{') { (self.span(), "") } else { (Span::at(line.to), "\n}") });
        self.r.fix(no, line, &edits, "The film's settings go between { and }, each on its own line.");
    }
    fn film_head(&mut self, b: &mut Block, line: Span) -> bool {
        let r = self.r;
        match self.tok(0) {
            Tok::Text(t) => { b.name = t.into(); self.i += 1; true }
            Tok::Name(_) => {
                let title = self.until(self.i, |t| matches!(t, Tok::Line | Tok::End | Tok::Sym('{' | '}')));
                while !self.ends() && self.tok(0) != Tok::Sym('{') { self.i += 1; }
                b.name = r.text(title).into();
                r.fix(b.no, line, &[(title, &format!("\"{}\"", b.name))], "The film's title goes in quotes.");
                true
            }
            Tok::Bad => false,
            t => { r.say(b.no, format!("A film needs a title in quotes, but here is {}. Write it like: film \"The Hat\" {{", show(t))); false }
        }
    }
    fn name_head(&mut self, b: &mut Block, line: Span) -> bool {
        let (r, what, first) = (self.r, b.what.word(), self.span());
        let is_length = |t| matches!(t, Tok::Time(_) | Tok::Num(_));
        match self.tok(0) {
            Tok::Name("for") if b.what == What::Shot && is_length(self.tok(1)) => {
                r.fix(b.no, line, &[(Span::at(first.from), "opening ")], "A shot needs a name.");
                b.name = "opening".into();
                return true;
            }
            Tok::Name(n) => {
                b.name = n.into();
                self.i += 1;
                // "place hill by the sea {"
                let mut to = first.to;
                while matches!(self.tok(0), Tok::Name(w) if w != "for") { to = self.span().to; self.i += 1; }
                if to != first.to {
                    let all = Span { from: first.from, to };
                    b.name = slug(r.text(all));
                    r.fix(b.no, line, &[(all, &b.name)], "A name is one word.");
                }
            }
            Tok::Text(t) => { b.name = slug(t); self.i += 1; r.fix(b.no, line, &[(first, &b.name)], "Names have no quotes, only the film's title does."); }
            Tok::Bad => return false,
            t => { r.say(b.no, format!("A {what} needs a name, but here is {}. Write it like: {}", show(t), b.what.example())); return false; }
        }
        true
    }
    fn length(&mut self, b: &mut Block, line: Span) -> bool {
        let r = self.r;
        let has_for = self.tok(0) == Tok::Name("for");
        if has_for { self.i += 1; }
        match self.tok(0) {
            Tok::Time(t) | Tok::Num(t) => {
                b.dur = t;
                let unit = self.tok(0) == Tok::Time(t);
                if !unit { r.fix(b.no, line, &[(self.span(), &format!("{t}s"))], "A length needs its unit, s for seconds."); }
                if !has_for { r.fix(b.no, line, &[(Span::at(self.span().from), "for ")], "The word \"for\" is missing."); }
                if t <= 0.0 { r.fix(b.no, line, &[(self.span(), "4s")], format!("A shot must last longer than {t}s.")); b.dur = f64::INFINITY; }
                self.i += 1;
                // "for 4 seconds"
                if let (false, Tok::Name("s" | "sec" | "secs" | "second" | "seconds")) = (unit, self.tok(0)) { r.edit(Span { from: self.after(), to: self.span().to }, ""); self.i += 1; }
                true
            }
            Tok::Bad => false,
            _ => { r.fix(b.no, line, &[(Span::at(self.after()), if has_for { " 4s" } else { " for 4s" })], "How long is this shot?"); false }
        }
    }

    // ---------------------------------------------------------------- lines

    /// Lines up to the closing brace. `owns` is false when a "}" already came too early.
    fn body(&mut self, b: &mut Block, owns: bool) {
        loop {
            self.blank();
            match self.tok(0) {
                Tok::Sym('}') => { self.i += 1; return; }
                t if t == Tok::End || self.at_block() => {
                    let place = if t == Tok::End { "at the end of the script".into() } else { format!("before line {}", self.no()) };
                    if owns { self.r.say(b.no, format!("The \"{{\" of {} is never closed. Add a \"}}\" {place}.", b.title())); }
                    return;
                }
                _ => { let line = self.line(b.what); b.lines.push(line); }
            }
        }
    }

    fn line(&mut self, what: What) -> Line {
        let first = self.i;
        let mut l = Line { no: self.no(), span: self.stretch(first), at: self.carry.take(), name: String::new(), head: self.span(), clauses: Vec::new(), broken: false };
        if self.fill(what, &mut l).is_none() {
            l.broken = true;
            self.give_up_line();
            self.i = self.i.max(first + 1);
        }
        l.clauses.retain(|c| !c.is_empty());
        l.span.to = l.span.to.min(self.after());
        l
    }
    /// `None` after a mistake that spoils the rest of the line. It is reported by then.
    fn fill(&mut self, what: What, l: &mut Line) -> Option<()> {
        let (r, no, all) = (self.r, l.no, l.span);
        let bare = matches!((self.tok(0), self.tok(1)), (Tok::Time(_), Tok::Name(_)));
        if bare || (self.tok(0) == Tok::Name("at") && self.tok(1) != Tok::Sym(':')) {
            if bare { r.fix(no, all, &[(Span::at(all.from), "at ")], "A time starts with \"at\"."); } else { self.i += 1; }
            match self.tok(0) {
                Tok::Time(t) | Tok::Num(t) => {
                    l.at = Some(t);
                    if self.tok(0) == Tok::Num(t) { r.fix(no, all, &[(self.span(), &format!("{t}s"))], "A time needs its unit, s for seconds."); }
                    self.i += 1;
                    if matches!(self.tok(0), Tok::Sym(',' | ':')) { r.fix(no, all, &[(self.span(), "")], "Nothing goes between the time and the name."); self.i += 1; }
                }
                Tok::Bad => return None,
                t => { r.say(no, format!("After \"at\" comes a time, but here is {}. Write it like: at 1.5s pip: wakes", show(t))); return None; }
            }
        }
        l.head = self.span();
        match self.tok(0) {
            Tok::Name(n) => l.name = n.into(),
            Tok::Text(t) if self.tok(1) == Tok::Sym(':') => { l.name = t.into(); r.fix(no, all, &[(l.head, t)], "Names have no quotes."); }
            Tok::Bad => return None,
            t => { r.say(no, format!("A line starts with a name and a \":\", but here is {}. Write it like: pip: wakes", show(t))); return None; }
        }
        self.i += 1;
        if !self.eat(':') {
            let name = quote(&l.name);
            match (self.tok(0), self.tok(1), self.tok(2)) {
                (Tok::Bad, ..) => return None,
                (Tok::Name("at"), Tok::Time(t), next) if l.at.is_none() => {
                    l.at = Some(t);
                    let cut = Span { from: l.head.to, to: self.toks[self.i + 1].span.to };
                    r.fix(no, all, &[(Span::at(all.from), &format!("at {t}s ")), (cut, if next == Tok::Sym(':') { "" } else { ":" })], "The time comes first.");
                    self.i += 2;
                    self.eat(':');
                }
                (t, ..) if self.ends() => { r.say(no, format!("\"{name}\" stands alone. A line needs a \":\" and something after it, but here is {}.", show(t))); return None; }
                _ => r.fix(no, all, &[(Span::at(l.head.to), ":")], format!("There is no \":\" after \"{name}\".")),
            }
        }
        l.clauses.push(Vec::new());
        let start = self.i;
        while !self.ends() {
            let empty = l.clauses.last().is_none_or(|c| c.is_empty());
            match (self.tok(0), self.tok(1)) {
                (Tok::Sym(','), _) => {
                    let comma = self.span();
                    self.i += 1;
                    if empty { r.fix(no, all, &[(comma, "")], "There is nothing before this comma."); continue; }
                    l.clauses.push(Vec::new());
                    if self.ends() { r.fix(no, all, &[(comma, "")], "The line ends with a comma. Every instruction stays on one line."); }
                }
                (Tok::Sym('{'), _) => {
                    let open = self.span();
                    self.skip_braces();
                    let close = self.toks.get(self.i - 1).filter(|t| t.tok == Tok::Sym('}') && t.line == no).map(|t| t.span);
                    let message = "Settings go in round brackets, not in { }.";
                    match close {
                        Some(close) => r.fix(no, Span { from: all.from, to: self.stretch(self.i).to.max(close.to) }, &[(Span { from: self.toks_before(open), to: open.to }, "("), (Span { from: self.toks_before(close), to: close.to }, ")")], message),
                        None => r.say(no, format!("{message} Write it like: oak: tree(kind: oak, age: 60)")),
                    }
                    return None;
                }
                (Tok::Name(n), Tok::Sym(':')) if empty && l.clauses.len() == 1 => { r.say(no, format!("Each instruction needs its own line. Start a new line before \"{}:\".", quote(n))); return None; }
                (Tok::Name(n), _) if !(empty && l.clauses.len() == 1) && self.opens(self.i).is_some() => {
                    if self.i >= self.told { self.untangle(what, l, start); }
                    // The comma before it belongs to neither side
                    if empty { l.clauses.pop(); }
                    if self.loose.binary_search(&self.i).is_ok() { self.i += 3; l.broken = true; continue; }
                    l.span.to = l.span.to.min(self.before(self.i));
                    if self.tok(1) == Tok::Sym(':') && n != "camera" { self.carry = l.at; }
                    break;
                }
                (Tok::Bad, _) => return None,
                (Tok::Sym(c), _) => { r.say(no, format!("I don't understand the \"{c}\" in this line. Brackets follow a word directly, as in tree(age: 60).")); return None; }
                _ => { let item = self.item(all)?; if let Some(clause) = l.clauses.last_mut() { clause.push(item); } }
            }
        }
        if l.clauses.iter().all(|c| c.is_empty()) { r.say(no, format!("\"{}:\" needs something after it.", quote(&l.name))); return None; }
        Some(())
    }
    fn peek(&self, i: usize) -> Tok<'a> { self.toks.get(i).map_or(Tok::End, |t| t.tok) }
    /// `pip:` or `at 2s pip:` at this token. Tells which one the name is.
    fn opens(&self, i: usize) -> Option<usize> {
        let name = if matches!((self.peek(i), self.peek(i + 1)), (Tok::Name("at"), Tok::Time(_) | Tok::Num(_))) { i + 2 } else { i };
        matches!((self.peek(name), self.peek(name + 1)), (Tok::Name(_), Tok::Sym(':'))).then_some(name)
    }
    /// Where the item before this token ends, not counting a comma between them
    fn before(&self, i: usize) -> usize { self.toks[..i].iter().rev().find(|t| t.tok != Tok::Sym(',')).map_or(0, |t| t.span.to) }
    /// If brackets are open here and the next one closes them, where is it?
    fn closing(&self, i: usize) -> Option<usize> {
        self.toks[i..].iter().position(|t| matches!(t.tok, Tok::Sym('(' | ')' | '{' | '}'))).map(|n| i + n).filter(|i| self.toks[*i].tok == Tok::Sym(')'))
    }

    /// A second `name:` in one line is either a setting that lost its brackets or an instruction that needs its own line.
    /// Shows the whole line put right, and remembers which was which, so the rest is read as if it had been.
    fn untangle(&mut self, what: What, l: &Line, start: usize) {
        let (mut edits, mut loose, mut apart): (Vec<(Span, String)>, Vec<usize>, bool) = (Vec::new(), Vec::new(), false);
        let (mut depth, mut braces, mut time) = (0usize, 0usize, l.at);
        // The word that settings would belong to, its last token, and the settings found for it
        let mut base: Option<(&str, usize, Vec<&str>)> = None;
        let brackets = |base: &mut Option<(&str, usize, Vec<&str>)>, edits: &mut Vec<(Span, String)>| if let Some((_, last, found)) = base.take().filter(|b| !b.2.is_empty()) {
            let (end, found) = (self.toks[last].span, found.join(", "));
            edits.push(if self.peek(last) != Tok::Sym(')') { (Span::at(end.to), format!("({found})")) } else if self.peek(last - 1) == Tok::Sym('(') { (Span::at(end.from), found) } else { (Span::at(end.from), format!(", {found}")) });
        };
        let mut i = start;
        loop {
            let first = i == start || self.peek(i - 1) == Tok::Sym(',');
            match self.peek(i) {
                Tok::End => break,
                Tok::Line if i >= self.i && (depth == 0 || self.closing(i).is_none()) => break,
                Tok::Sym('}') if braces == 0 => break,
                Tok::Sym('}') => braces -= 1,
                Tok::Sym('{') => braces += 1,
                Tok::Sym('(') => depth += 1,
                Tok::Sym(')') => { depth = depth.saturating_sub(1); if let Some(b) = base.as_mut().filter(|b| depth == 0 && b.1 == usize::MAX) { b.1 = i; } }
                Tok::Name(n) if depth + braces == 0 => {
                    let gap = self.before(i);
                    match (i > start).then(|| self.opens(i)).flatten() {
                        Some(name) if name == i && base.as_ref().is_some_and(|b| b.1 != usize::MAX && setting(what, b.0, n, self.peek(i + 2))) => {
                            let to = self.toks[i + 2].span.to;
                            if let Some(b) = &mut base { b.2.push(self.r.text(Span { from: self.toks[i].span.from, to })); }
                            edits.push((Span { from: gap, to }, String::new()));
                            loose.push(i);
                            i += 2;
                        }
                        Some(name) => {
                            brackets(&mut base, &mut edits);
                            if let (true, Tok::Time(t) | Tok::Num(t)) = (name > i, self.peek(i + 1)) { time = Some(t); }
                            // What had one time together keeps it, except a camera, which has none
                            let same = time.filter(|_| name == i && n != "camera").map_or(String::new(), |t| format!("at {t}s "));
                            edits.push((Span { from: gap, to: self.toks[i].span.from }, format!("\n{same}")));
                            apart = true;
                            i = name + 1;
                            // The next word is the first one of a new instruction
                            if let Tok::Name(w) = self.peek(i + 1) { base = Some((w, i + 1, Vec::new())); i += 1; if self.peek(i + 1) == Tok::Sym('(') { if let Some(b) = &mut base { b.1 = usize::MAX; } } }
                        }
                        None if i == start || first && words().adjustable(n) => {
                            brackets(&mut base, &mut edits);
                            base = Some((n, if self.peek(i + 1) == Tok::Sym('(') { usize::MAX } else { i }, Vec::new()));
                        }
                        None => {}
                    }
                }
                _ => {}
            }
            i += 1;
        }
        brackets(&mut base, &mut edits);
        let alone = if what == What::Film { "Each setting needs its own line" } else { "Each instruction needs its own line" };
        let message = match (apart, loose.is_empty()) { (true, true) => format!("{alone}."), (true, false) => format!("{alone}, and settings go in brackets."), _ => "Settings go in brackets.".into() };
        let edits: Vec<(Span, &str)> = edits.iter().map(|(s, w)| (*s, w.as_str())).collect();
        self.r.fix(l.no, Span { from: l.span.from, to: self.toks[i - 1].span.to }, &edits, message);
        (self.told, self.loose) = (i, loose);
    }
    /// Where the token before the one at this place ends
    fn toks_before(&self, s: Span) -> usize { self.toks.iter().rev().find(|t| t.span.to <= s.from).map_or(s.from, |t| t.span.to) }

    // ---------------------------------------------------------------- words and their settings

    fn value(&mut self) -> Option<Value> {
        let v = match self.tok(0) { Tok::Name(w) => Value::Word(w.into()), Tok::Text(t) => Value::Text(t.into()), Tok::Num(n) => Value::Num(n), Tok::Time(t) => Value::Time(t), Tok::Size(s) => Value::Size(s), _ => return None };
        self.i += 1;
        Some(v)
    }
    fn item(&mut self, line: Span) -> Option<Item> {
        let head = self.span();
        let value = self.value()?;
        let mut args = Vec::new();
        if let Value::Word(word) = &value { if self.eat('(') { args = self.args(word, line)?; } }
        Some(Item { value, args, head, span: Span { from: head.from, to: self.after() } })
    }

    fn args(&mut self, word: &str, line: Span) -> Option<Vec<Arg>> {
        let (r, no, word) = (self.r, self.no(), quote(word));
        let (mut out, mut said, mut comma) = (Vec::new(), false, Span::at(0));
        loop {
            if self.tok(0) == Tok::Line {
                // Is there a ")" before anything else opens or closes?
                if let Some(close) = self.closing(self.i) {
                    if !said { r.fix(no, Span { from: line.from, to: self.stretch(close).to }, &[], "Everything between ( and ) goes on one line."); }
                    said = true;
                    self.blank();
                    continue;
                }
            }
            if self.tok(0) == Tok::Sym(')') {
                if comma.from != comma.to { r.fix(no, line, &[(comma, "")], "There is a comma too many before the \")\"."); }
                self.i += 1;
                return Some(out);
            }
            let mut head = self.span();
            let mut key = None;
            if let (Tok::Name(k), next) = (self.tok(0), self.tok(1)) {
                if next == Tok::Sym(':') { key = Some(k.to_string()); self.i += 2; }
                else if matches!(next, Tok::Name(_) | Tok::Num(_) | Tok::Text(_)) && matches!(self.tok(2), Tok::Sym(',' | ')')) {
                    r.fix(no, line, &[(Span::at(head.to), ":")], "A setting has a \":\" between its name and its value.");
                    key = Some(k.to_string());
                    self.i += 1;
                }
            }
            if key.is_none() { head = Span::at(head.from); }
            if self.ends() || self.tok(0) == Tok::Sym('{') {
                if self.after() <= line.to { r.fix(no, line, &[(Span::at(self.after()), ")")], format!("The \"(\" after \"{word}\" is never closed.")); } else { r.say(no, format!("The \"(\" after \"{word}\" is never closed. Add a \")\" after its last setting.")); }
                return None;
            }
            let at = self.span();
            match self.tok(0) {
                Tok::Bad => return None,
                Tok::Name(w) if self.tok(1) == Tok::Sym('(') => { r.say(no, format!("There are no brackets inside brackets, so \"{}(\" can't be a value.", quote(w))); return None; }
                t => match self.value() {
                    Some(value) => out.push(Arg { key, head, value, at }),
                    None => { r.say(no, format!("{} needs a value, but here is {}.", key.map_or("This setting".into(), |k| format!("\"{}\"", quote(&k))), show(t))); return None; }
                },
            }
            comma = Span::at(0);
            match self.tok(0) {
                Tok::Sym(',') => { comma = self.span(); self.i += 1; }
                Tok::Num(n) if n < 0.0 && self.after() == self.span().from => { r.say(no, "arveni has no ranges such as 1-5. Every setting takes a single value."); return None; }
                Tok::Name(_) | Tok::Num(_) | Tok::Text(_) | Tok::Time(_) | Tok::Size(_) => r.fix(no, line, &[(Span::at(self.after()), ",")], "Settings are separated by commas."),
                _ => {}
            }
        }
    }
}

/// Would `key: value` make sense in the brackets of this word? If not, it is an instruction of its own.
fn setting(what: What, word: &str, key: &str, value: Tok) -> bool {
    let w = words();
    let small = match value { Tok::Name(v) => w.colors.has(v) || w.option(v), Tok::Text(_) | Tok::Num(_) | Tok::Time(_) | Tok::Size(_) => true, _ => return false };
    let own: &[&str] = match what { What::Film => return false, What::Place => &["sky", "far", "land", "air", "wind", "page"], What::Make => &["moves", "size"], What::Shot => &["camera", "title", "wind"] };
    w.takes(word, key) || small && !own.contains(&key) && (what != What::Shot || w.adjustable(word))
}

fn cap(text: &str) -> String { let mut c = text.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }
/// A usable name out of any text
fn slug(text: &str) -> String {
    let s: String = text.trim().chars().map(|c| if c.is_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '_' }).collect();
    if s.starts_with(|c: char| c.is_alphabetic() || c == '_') { s } else { format!("_{s}") }
}
