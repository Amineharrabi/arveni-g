//! Characters to tokens. Slips that have one obvious meaning are reported and then read as meant,
//! so that one wrong character doesn't hide the rest of the script's problems.
use crate::report::{quote, Report, Span};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tok<'a> {
    Name(&'a str), Text(&'a str), Num(f64), Time(f64), Size([u32; 2]), Sym(char),
    /// The end of a line, and of the file
    Line, End,
    /// Already reported. Whoever meets it gives up quietly.
    Bad,
}
#[derive(Clone, Copy, Debug)]
pub struct Token<'a> { pub tok: Tok<'a>, pub line: usize, pub span: Span }

struct Lexer<'a, 'r> { r: &'r Report<'a>, src: &'a str, at: usize, line: usize, quiet: usize, semicolon: bool }

pub fn lex<'a>(r: &Report<'a>) -> Vec<Token<'a>> {
    let src = r.src;
    let mut l = Lexer { r, src, at: 0, line: 1, quiet: 0, semicolon: false };
    let mut out: Vec<Token> = Vec::new();
    while let Some(c) = l.next() {
        let from = l.at - c.len_utf8();
        let tok = match c {
            '\n' => Tok::Line,
            c if c.is_whitespace() || c == '\u{feff}' => continue,
            // Where a value is expected, "#f6f1e7" is a color. Anywhere else "#" starts a comment.
            '#' if color_code(l.rest()).is_some() && matches!(out.last(), Some(Token { tok: Tok::Sym(':' | '(' | ',') | Tok::Name("turns"), .. })) => { l.name_end(); Tok::Name(&src[from..l.at]) }
            '#' => { l.at += l.rest().len(); continue; }
            '"' => l.text(),
            c if c.is_alphabetic() || c == '_' => { l.name_end(); Tok::Name(&src[from..l.at]) }
            c if c.is_ascii_digit() || (matches!(c, '-' | '.') && l.peek().is_some_and(|n| n.is_ascii_digit())) => l.number(from),
            '{' | '}' | '(' | ')' | ':' | ',' => Tok::Sym(c),
            c => match l.stray(c, from) { Some(tok) => tok, None => continue },
        };
        out.push(Token { tok, line: l.line, span: Span { from, to: l.at } });
        if c == '\n' { l.line += 1; }
    }
    out.push(Token { tok: Tok::End, line: l.line, span: Span::at(src.len()) });
    out
}

/// The color code in `#ff8800`, which arveni would otherwise take for a comment
pub fn color_code(after_hash: &str) -> Option<u32> {
    let n = after_hash.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(after_hash.len());
    if after_hash[n..].starts_with(|c: char| c.is_alphanumeric()) { return None; }
    let code = u32::from_str_radix(&after_hash[..n], 16).ok()?;
    match n { 6 => Some(code), 3 => Some(((code >> 8) * 0x11_0000) | (((code >> 4) & 15) * 0x1100) | ((code & 15) * 0x11)), _ => None }
}

impl<'a> Lexer<'a, '_> {
    fn next(&mut self) -> Option<char> { let c = self.peek()?; self.at += c.len_utf8(); Some(c) }
    fn peek(&self) -> Option<char> { self.src[self.at..].chars().next() }
    /// What is left of this line
    fn rest(&self) -> &'a str { let r = &self.src[self.at..]; &r[..r.find('\n').unwrap_or(r.len())] }
    fn name_end(&mut self) { while self.peek().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-') { self.next(); } }
    /// One strange character often comes with friends. The first one on a line is enough to report.
    fn say(&mut self, message: String) { if self.quiet != self.line { self.r.say(self.line, message); } }
    fn bad(&mut self, message: String) -> Tok<'a> { self.say(message); self.quiet = self.line; Tok::Bad }
    /// Report a slip, and show the line without it
    fn slip(&mut self, from: usize, right: &str, message: &str) {
        let cut = Span { from, to: self.at };
        if self.quiet == self.line { return self.r.edit(cut, right); }
        let start = self.src[..from].rfind('\n').map_or(0, |i| i + 1);
        let start = start + self.src[start..].len() - self.src[start..].trim_start_matches([' ', '\t', '\u{feff}']).len();
        self.r.fix(self.line, Span { from: start.min(from), to: self.at + self.rest().trim_end().len() }, &[(cut, right)], message);
    }

    fn text(&mut self) -> Tok<'a> {
        let (start, rest, mut from, mut escaped) = (self.at - 1, self.rest(), 0, false);
        while let Some(i) = rest[from..].find('"') {
            let end = from + i;
            if rest[..end].ends_with('\\') { escaped = true; from = end + 1; continue; }
            self.at += end + 1;
            if escaped {
                let right = format!("\"{}\"", rest[..end].replace("\\\"", "'"));
                self.slip(start, &right, "A text can't hold double quotes, not even as \\\". Use single ones inside it.");
            }
            return Tok::Text(&rest[..end]);
        }
        // Keep a brace at the very end: it more likely closes the block than belongs to the text
        let body = rest.trim_end();
        self.at += if body.ends_with('}') { body.len() - 1 } else { rest.len() };
        self.bad(format!("This text has no end. Close it with a second \" on the same line: \"{}\"", quote(body.trim_end_matches(['}', ' ', '{']))))
    }

    fn number(&mut self, from: usize) -> Tok<'a> {
        let digits = |l: &mut Self| while l.peek().is_some_and(|c| c.is_ascii_digit()) { l.next(); };
        let bare = self.src[from..].trim_start_matches('-').starts_with('.');
        if self.src[from..].starts_with("-.") { self.next(); }
        digits(self);
        if !bare && self.peek() == Some('.') && self.src[self.at + 1..].starts_with(|c: char| c.is_ascii_digit()) { self.next(); digits(self); }
        let (written, until) = (&self.src[from..self.at], self.at);
        let shown = quote(&if bare { written.replacen('.', "0.", 1) } else { written.to_string() });
        let value = match written.parse::<f64>() { Ok(v) if v.is_finite() => v, _ => return self.bad(format!("The number {shown} is too big.")) };
        if bare { self.slip(from, &shown, "Numbers start with a digit."); }
        let side = |s: &str| s.parse::<u64>().ok().map(|n| n.min(u32::MAX as u64) as u32);
        let size = |b: &str| Some([side(written)?, side(b)?]);
        match self.peek() {
            Some('%') => { self.next(); let v = value / 100.0; self.slip(from, &v.to_string(), "arveni has no percent, only numbers such as 0.5."); return Tok::Num(v); }
            Some(c @ ('×' | '*' | 'X')) => {
                let rest = &self.src[self.at + c.len_utf8()..];
                let n = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                if let Some([w, h]) = size(&rest[..n]) {
                    self.at += c.len_utf8() + n;
                    self.slip(from, &format!("{w}x{h}"), "A size has a small x between its sides.");
                    return Tok::Size([w, h]);
                }
            }
            _ => {}
        }
        if !self.peek().is_some_and(|c| c.is_alphabetic() || c == '_') { return Tok::Num(value); }
        self.name_end();
        let unit = &self.src[until..self.at];
        if unit == "s" { return Tok::Time(value); }
        if let Some(size) = unit.strip_prefix('x').and_then(size) { return Tok::Size(size); }
        let written = quote(&self.src[from..self.at]);
        match unit {
            "sec" | "secs" | "second" | "seconds" | "S" => { self.slip(from, &format!("{shown}s"), &format!("\"{written}\" isn't a time. Seconds are written with a plain s.")); Tok::Time(value) }
            "ms" => { let v = value / 1000.0; self.slip(from, &format!("{v}s"), "Times are in seconds."); Tok::Time(v) }
            "m" | "px" | "fps" | "deg" | "years" => { self.slip(from, &shown, &format!("Only times have a unit, so \"{written}\" is just {shown}.")); Tok::Num(value) }
            _ => self.bad(format!("\"{written}\" isn't a number. A number stands alone (24), a time ends in s (1.5s) and a size looks like 1920x1080. Names start with a letter.")),
        }
    }

    /// Characters arveni doesn't use, but models may borrow from other languages
    fn stray(&mut self, c: char, from: usize) -> Option<Tok<'a>> {
        let rest = self.rest();
        match c {
            '=' => {
                if rest.starts_with(['=', '>']) { self.next(); }
                self.slip(from, ":", "arveni uses \":\" and not \"=\".");
                Some(Tok::Sym(':'))
            }
            ';' => {
                if !self.semicolon { self.say("Lines end without \";\". Take out every \";\" and put each instruction on its own line.".into()); }
                self.semicolon = true;
                self.r.edit(Span { from, to: self.at }, "");
                Some(Tok::Line)
            }
            '/' if rest.starts_with(['/', '*']) => { self.say("A comment starts with \"#\" and runs to the end of the line.".into()); self.at += rest.len(); None }
            '\'' | '`' | '“' | '”' | '‘' | '’' | '«' | '„' => match rest.find(['\'', '`', '“', '”', '‘', '’', '»']) {
                Some(n) => {
                    self.at += n;
                    self.next();
                    let right = format!("\"{}\"", rest[..n].replace('"', "'"));
                    self.slip(from, &right, "Text goes in straight double quotes.");
                    Some(Tok::Text(&rest[..n]))
                }
                None => Some(self.bad(format!("I don't understand {c} here. Text goes in straight double quotes: \"like this\"."))),
            },
            '[' | ']' | '<' | '>' => Some(self.bad(format!("arveni has no \"{c}\". Settings go in round brackets, as in tree(age: 60), and blocks in {{ and }}."))),
            '-' | '–' | '—' | '•' | '*' => { self.slip(from, "", &format!("Take out the \"{c}\". A line has no bullet or dash.")); None }
            c => Some(self.bad(format!("I don't understand \"{}\" here. Outside of quotes arveni uses only words, numbers and {{ }} ( ) : , #", quote(&c.to_string())))),
        }
    }
}
