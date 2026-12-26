//! arveni, the language. Text in, a checked [`model::Film`] out.
//! This crate knows nothing about drawing.
//!
//! The way through: [`words`] holds the vocabulary, `lex` makes tokens, `parse` makes blocks and lines,
//! `check`, `build` and `shots` give them meaning, `story` follows the hats, and `report` collects what went wrong.
mod build;
mod check;
mod faces;
pub mod guide;
mod hints;
mod lex;
pub mod library;
pub mod model;
mod page;
mod parse;
mod report;
mod shots;
mod story;
pub mod words;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem { pub line: usize, pub message: String }
impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "line {}: {}", self.line, self.message) }
}

/// What the reader chose because the script leaves it open, for whoever wants to know
pub use faces::notes;

/// Read a script. Either the whole film is right, or every problem in it comes back, sorted by line.
pub fn read(source: &str) -> Result<model::Film, Vec<Problem>> {
    let report = report::Report::new(source);
    let tree = parse::parse(&report, lex::lex(&report));
    let film = check::check(&report, &tree);
    match (film, report.finish()) {
        (Some(film), problems) if problems.is_empty() => Ok(film),
        // Can't happen, but nobody should ever see a failure without a reason
        (_, problems) if problems.is_empty() => Err(vec![Problem { line: 1, message: "This script can't be read.".into() }]),
        (_, problems) => Err(problems),
    }
}
