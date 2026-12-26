//! Collects problems together with the repairs that would make them go away.
//! A message can end with the corrected line. That line has every known repair in it, not only its own,
//! so a model can copy it and be done with the line. A repair that begins with a line break starts a new line.
use crate::Problem;
use std::cell::RefCell;

/// A stretch of the source, in bytes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span { pub from: usize, pub to: usize }
impl Span {
    /// Where something could be inserted
    pub fn at(at: usize) -> Span { Span { from: at, to: at } }
    fn clashes(self, o: Span) -> bool { if self == o { self.from != self.to } else { self.from < o.to && o.from < self.to } }
}

type Edit = (Span, String);
/// Nobody wants to read a longer line than this again
const LONGEST: usize = 300;
pub struct Report<'a> {
    pub src: &'a str,
    problems: RefCell<Vec<Problem>>,
    edits: RefCell<Vec<Edit>>,
    /// Which problems end with a corrected line, where that line is, and which edits must be in it
    lines: RefCell<Vec<(usize, Span, std::ops::Range<usize>)>>,
}

impl<'a> Report<'a> {
    pub fn new(src: &'a str) -> Self { Report { src, problems: Default::default(), edits: Default::default(), lines: Default::default() } }
    pub fn text(&self, s: Span) -> &'a str { self.src.get(s.from..s.to).unwrap_or("") }

    pub fn say(&self, no: usize, message: impl Into<String>) { self.problems.borrow_mut().push(Problem { line: no, message: message.into() }); }
    /// Remember a repair, for the messages that show their line
    pub fn edit(&self, cut: Span, with: impl Into<String>) { self.edits.borrow_mut().push((cut, with.into())); }
    /// Report a problem and show how `line` should read
    pub fn fix(&self, no: usize, line: Span, edits: &[(Span, &str)], message: impl Into<String>) {
        let mut all = self.edits.borrow_mut();
        let own = all.len()..all.len() + edits.len();
        all.extend(edits.iter().map(|(s, w)| (*s, w.to_string())));
        self.lines.borrow_mut().push((self.problems.borrow().len(), line, own));
        self.say(no, message);
    }

    pub fn finish(self) -> Vec<Problem> {
        let (mut problems, edits) = (self.problems.into_inner(), self.edits.into_inner());
        let mut order: Vec<usize> = (0..edits.len()).collect();
        order.sort_by_key(|n| edits[*n].0.from);
        for (i, line, own) in self.lines.into_inner() {
            if line.to - line.from > LONGEST { continue; }
            // Its own repairs first, then all others that don't get in their way
            let mut use_: Vec<&Edit> = edits[own.clone()].iter().collect();
            let start = order.partition_point(|n| edits[*n].0.from < line.from);
            for n in order[start..].iter().take_while(|n| edits[**n].0.from <= line.to) {
                let e = &edits[*n];
                if !own.contains(n) && e.0.to <= line.to && !use_.iter().any(|u| u.0.clashes(e.0) || *u == e) { use_.push(e); }
            }
            use_.sort_by_key(|e| (e.0.from, e.0.to)); // stable, so two insertions at one spot keep their order
            let (mut out, mut at) = (vec![String::new()], line.from);
            let mut put = |text: &str, fresh: bool| if fresh { out.push(text.into()) } else if let Some(last) = out.last_mut() { last.push_str(text) };
            for (cut, with) in use_ {
                put(self.src.get(at..cut.from).unwrap_or(""), false);
                match with.strip_prefix('\n') { Some(with) => put(with, true), None => put(with, false) }
                at = at.max(cut.to);
            }
            put(self.src.get(at..line.to).unwrap_or(""), false);
            let right = match &out[..] { [one] => tidy(one), all => all.iter().map(|l| format!("`{}`", tidy(l))).collect::<Vec<_>>().join(" and below it ") };
            problems[i].message += &format!(" Write: {}", clip(&right, LONGEST));
        }
        problems.sort_by_key(|p| p.line);
        problems.dedup();
        problems
    }
}

/// One line, single spaces, no comments
fn tidy(text: &str) -> String {
    let (mut out, mut quoted, mut comment) = (String::new(), false, false);
    for (i, c) in text.char_indices() {
        if c == '"' && !comment { quoted = !quoted; }
        if c == '#' && !quoted && !(crate::lex::color_code(&text[i + 1..]).is_some() && { let o = out.trim_end(); o.ends_with([':', '(', ',']) || o.ends_with("turns") }) { comment = true; }
        if c == '\n' { comment = false; }
        if comment || (!quoted && c.is_whitespace() && (out.is_empty() || out.ends_with([' ', '(']))) { continue; }
        if !quoted && matches!(c, ',' | ')' | ':') && out.ends_with(' ') { out.pop(); }
        out.push(if c.is_whitespace() { ' ' } else { c });
    }
    out.trim_end().into()
}

/// A word from the script, safe to quote inside a one line message
pub fn quote(text: &str) -> String { clip(text, 40) }
/// The same for longer stretches
pub fn clip(text: &str, most: usize) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(most + 1).collect();
    if clean.chars().count() > most { format!("{}...", clean.chars().take(most - 3).collect::<String>()) } else { clean }
}
