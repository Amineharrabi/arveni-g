//! Things that come with arveni. They are scripts like any other, in language/library, and this reader knows none of them by name.
use crate::parse::{parse, Block, What};
use crate::report::Report;
use crate::words::{Dict, Setting, Word};
use std::sync::OnceLock;

const SOURCES: &[&str] = include!(concat!(env!("OUT_DIR"), "/library.rs"));

/// One make block and the script it is in
pub struct Entry { pub src: &'static str, pub block: Block }
fn all() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| SOURCES.iter().flat_map(|src| {
        let r = Report::new(src);
        parse(&r, crate::lex::lex(&r)).blocks.into_iter().filter(|b| b.what == What::Make).map(|block| Entry { src, block }).collect::<Vec<_>>()
    }).collect())
}
pub fn find(name: &str) -> Option<&'static Entry> { all().iter().find(|e| e.block.name == name) }
/// A line for the place block, for messages: something light, or somebody
pub fn example(light: bool) -> String {
    let says = |e: &Entry, word: &str| e.block.lines.iter().any(|l| l.clauses.first().and_then(|c| c.first()).is_some_and(|i| i.is(word)));
    all().iter().find(|e| if light { says(e, "tumbles") } else { says(e, "arms") }).map_or(String::new(), |e| format!("{}: {}", if light { "it" } else { "dot" }, e.block.name))
}
/// The scripts themselves, for tests
pub fn sources() -> &'static [&'static str] { SOURCES }

/// The names, settings and descriptions, read before there is a vocabulary to read the rest with.
/// The description is the comment right above the block.
pub fn heads(colors: &Dict<String>) -> Vec<(String, Word)> {
    let mut out = Vec::new();
    for src in SOURCES {
        let lines: Vec<&str> = src.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let Some(head) = line.strip_prefix("make ") else { continue };
            let head = head.trim_end_matches(['{', ' ']);
            let (name, args) = head.split_once('(').unwrap_or((head, ""));
            let body: Vec<&str> = lines[i + 1..].iter().take_while(|l| !l.starts_with('}')).copied().collect();
            let args = args.trim_end_matches([')', ' ']).split(',').filter_map(|a| a.split_once(':')).map(|(k, v)| {
                let (k, v) = (k.trim(), v.trim());
                let sizes = body.iter().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix(':')).unwrap_or("");
                (k.to_string(), Setting::like(v, sizes.split(',').filter_map(|s| s.split_whitespace().next()).map(String::from).collect(), colors))
            }).collect();
            let doc = i.checked_sub(1).and_then(|i| lines[i].strip_prefix("# ")).unwrap_or("").to_string();
            out.push((name.trim().to_string(), Word { doc, args: Dict(args), ..Word::default() }));
        }
    }
    out
}
