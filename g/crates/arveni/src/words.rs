//! The vocabulary, loaded from language/vocabulary.json. Adding a word there is usually all it takes:
//! the reader only needs new code when the word means something the model can't say yet.
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::Value as Json;
use std::sync::OnceLock;

/// A map that keeps the order it was written in, because messages list words in that order
#[derive(Clone, Debug)]
pub struct Dict<T>(pub Vec<(String, T)>);
impl<T> Default for Dict<T> { fn default() -> Self { Dict(Vec::new()) } }
impl<T> Dict<T> {
    pub fn get(&self, name: &str) -> Option<&T> { self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v) }
    pub fn has(&self, name: &str) -> bool { self.get(name).is_some() }
    pub fn names(&self) -> Vec<&str> { self.0.iter().map(|(n, _)| n.as_str()).collect() }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Dict<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct InOrder<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for InOrder<T> {
            type Value = Dict<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("an object") }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Dict<T>, A::Error> {
                let mut out = Vec::new();
                while let Some(entry) = map.next_entry()? { out.push(entry); }
                Ok(Dict(out))
            }
        }
        d.deserialize_map(InOrder(std::marker::PhantomData))
    }
}

/// One setting: what it takes, its limits and its default
#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct Setting {
    #[serde(rename = "type", default)] pub kind: String,
    #[serde(default)] pub options: Vec<String>,
    pub min: Option<f64>, pub max: Option<f64>,
    #[serde(default)] pub default: Json,
    #[serde(default)] pub doc: String,
    /// What each option means, where the word alone doesn't say it
    #[serde(default)] pub docs: Dict<String>,
}
impl Setting {
    /// What a setting takes, going by the value it has without a word about it. `names` are for sizes that have names.
    pub fn like(default: &str, names: Vec<String>, colors: &Dict<String>) -> Setting {
        if let Ok(n) = default.parse::<f64>() { return Setting { kind: "number".into(), default: Json::from(n), ..Setting::default() }; }
        let options = if colors.has(default) || default.starts_with('#') { vec![] } else { names };
        Setting { kind: if options.is_empty() { "color".into() } else { String::new() }, options, default: Json::from(default), ..Setting::default() }
    }
}

/// A word that may take settings in brackets, such as `night`, `tree` or `slug`
#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct Word {
    pub doc: String,
    #[serde(default)] pub args: Dict<Setting>,
    /// A plain number in brackets: `headlands(2)`
    pub count: Option<Setting>,
    /// The only block it works in
    #[serde(default)] pub only: String,
    #[serde(default)] pub verbs: Vec<String>,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Verb {
    /// Its name in the model
    #[serde(rename = "do")] pub act: String,
    pub doc: String,
    /// `at` in "waves at". Needed when a target follows, free to leave out otherwise.
    pub word: Option<String>,
    /// "any", "creature" or "loose": something light
    pub target: Option<String>,
    #[serde(default)] pub also: Vec<String>,
    /// Who receives it
    pub to: Option<String>,
    /// Words that may stand between it and a thing: `flies over sea`. An empty one means none is needed.
    #[serde(default)] pub ways: Vec<String>,
    /// Directions it takes instead of a thing
    #[serde(default)] pub toward: Vec<String>,
    /// It moves one part of the thing: "turns", "moves" or "light"
    pub part: Option<String>,
    /// `2 times`
    #[serde(default)] pub times: bool,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct MakeWords {
    pub moves: Setting, pub size: Setting, pub sides: Dict<String>, pub face: Vec<String>, pub color: Setting,
    pub of: Dict<Matter>, pub facing: Setting, pub lean: Setting,
    /// How a hard part is placed: against another one, this far from it, and the names of its ends
    pub touch: Dict<String>, pub apart: Dict<String>, pub ends: Dict<String>,
}
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Matter { pub doc: String, pub color: String }
/// `range` is what it does without `from A to B`
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Joint { pub doc: String, pub range: Option<[f64; 2]> }
/// Phrases that say where something is on a page, and what it can do there
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Spread { pub across: Dict<String>, pub down: Dict<String>, pub middle: String, pub verbs: Vec<String>, /** for things built in a make block */ pub bodies: Vec<String> }
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Built { pub doc: String, pub verbs: Vec<String> }
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Made { pub needs: Dict<Vec<String>>, pub verbs: Vec<String> }

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Words {
    pub version: String,
    pub film: Dict<Setting>,
    pub sky: Dict<Word>, pub far: Dict<Word>, pub land: Dict<Word>, pub air: Dict<Word>, pub wind: Dict<Word>,
    /// A flat page, what is on it, and where
    pub page: Dict<Word>, pub flat: Dict<Word>, pub spread: Spread,
    pub kinds: Dict<Word>, pub make: MakeWords, pub made: Made, pub built: Built, pub loose: Built, pub parts: Dict<Word>, pub shapes: Dict<Word>, pub joints: Dict<Joint>,
    pub verbs: Dict<Verb>, pub relations: Dict<String>, pub spots: Dict<String>, pub camera: Dict<String>,
    pub colors: Dict<String>, pub reserved: Vec<String>,
    /// What the library has, and the settings it takes
    #[serde(skip)] pub library: Dict<Word>,
}

impl Words {
    /// Every word that may take settings
    fn all(&self) -> impl Iterator<Item = &(String, Word)> { [&self.sky, &self.far, &self.land, &self.air, &self.wind, &self.page, &self.flat, &self.kinds, &self.library, &self.parts, &self.shapes].into_iter().flat_map(|d| &d.0) }
    /// Does any word called this have such a setting?
    pub fn takes(&self, word: &str, setting: &str) -> bool { self.all().any(|(n, w)| n == word && w.args.has(setting)) }
    /// Does any word called this have settings at all?
    pub fn adjustable(&self, word: &str) -> bool { self.all().any(|(n, w)| n == word && (w.count.is_some() || !w.args.0.is_empty())) }
    /// Is this one of the words a setting can be set to?
    pub fn option(&self, word: &str) -> bool { self.all().any(|(_, w)| w.args.0.iter().any(|(_, s)| s.options.iter().any(|o| o == word))) }
}

/// The vocabulary this reader was built with
pub fn words() -> &'static Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    // The file is part of the build and a test reads it, so no script can make this fail
    WORDS.get_or_init(|| {
        let mut w: Words = serde_json::from_str(include_str!("../../../../language/vocabulary.json")).expect("vocabulary.json");
        w.library = Dict(crate::library::heads(&w.colors));
        w
    })
}

/// Settings that count things, so half of one makes no sense. The vocabulary file doesn't say this yet.
pub fn whole(name: &str) -> bool { ["fps", "seed", "headlands", "count", "columns"].contains(&name) }

/// Colors a script may ask for although arveni has no such word
const OTHER_COLORS: [(&str, u32); 24] = [
    ("blue", 0x3a78d0), ("navy", 0x1c2a5a), ("green", 0x4f8a3c), ("yellow", 0xf2cc30), ("gold", 0xe0a820), ("orange", 0xf08030), ("purple", 0x80408a), ("violet", 0x8a50a0),
    ("pink", 0xf0a0b0), ("magenta", 0xc0408a), ("brown", 0x7a5030), ("tan", 0xd2b48c), ("beige", 0xeadcc0), ("black", 0x202020), ("white", 0xffffff), ("gray", 0x9a9a9a),
    ("grey", 0x9a9a9a), ("silver", 0xc8c8c8), ("cyan", 0x60c0d0), ("turquoise", 0x40b0a0), ("lime", 0x90d060), ("olive", 0x707030), ("maroon", 0x702030), ("crimson", 0xc02038),
];
fn code(hex: &str) -> u32 { u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0) }
pub fn rgb(code: u32) -> [f64; 3] { [16, 8, 0].map(|s| ((code >> s) & 255) as f64 / 255.0) }
/// A color of the vocabulary, or a code such as #f6f1e7. sRGB 0 to 1
pub fn color(name: &str) -> Option<[f64; 3]> { words().colors.get(name).map(|c| rgb(code(c))).or_else(|| name.strip_prefix('#').and_then(crate::lex::color_code).map(rgb)) }
/// The color in the vocabulary that looks most like this one
pub fn color_like(wanted: u32) -> &'static str {
    let a = rgb(wanted);
    let far = |hex: &str| { let b = rgb(code(hex)); 2.0 * (a[0] - b[0]).powi(2) + 4.0 * (a[1] - b[1]).powi(2) + 3.0 * (a[2] - b[2]).powi(2) };
    words().colors.0.iter().min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b))).map_or("coral", |(n, _)| n)
}
/// The same for the name of a color arveni doesn't have, or a code such as "#ff8800"
pub fn color_near(name: &str) -> Option<&'static str> {
    let low = name.to_lowercase();
    let known = low.strip_prefix('#').and_then(crate::lex::color_code).or_else(|| OTHER_COLORS.iter().find(|(n, _)| low.split(['_', '-', ' ']).any(|w| w == *n)).map(|(_, c)| *c));
    known.map(color_like)
}

/// `a, b and c`. Long lists end early, because nobody reads fifty names in a message.
pub fn list<S: AsRef<str>>(items: &[S], last: &str) -> String {
    let show = |i: &S| crate::report::quote(i.as_ref());
    let most = |items: &[S]| items.iter().map(show).collect::<Vec<_>>().join(", ");
    match items {
        [] => String::new(),
        [one] => show(one),
        _ if items.len() > 24 => format!("{} {last} {} more", most(&items[..20]), items.len() - 20),
        [start @ .., end] => format!("{} {last} {}", most(start), show(end)),
    }
}

const LONG: usize = 30;
/// How many slips of the finger lie between two words. Swapped neighbors count as one.
fn slips(a: &[char], b: &[char]) -> usize {
    let mut rows = [[0usize; LONG + 1]; 3];
    for (j, x) in rows[0].iter_mut().enumerate() { *x = j; }
    for i in 1..=a.len() {
        let (now, last, older) = (i % 3, (i + 2) % 3, (i + 1) % 3);
        rows[now][0] = i;
        for j in 1..=b.len() {
            let mut d = (rows[last][j] + 1).min(rows[now][j - 1] + 1).min(rows[last][j - 1] + (a[i - 1] != b[j - 1]) as usize);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] { d = d.min(rows[older][j - 2] + 1); }
            rows[now][j] = d;
        }
    }
    rows[a.len() % 3][b.len()]
}

/// "waving", "waved" and "waves" share a stem
fn stem(word: &str) -> &str {
    ["ing", "ed", "es", "s", "e"].iter().find_map(|end| word.strip_suffix(end).filter(|s| s.chars().count() >= 3)).unwrap_or(word)
}

pub fn same_stem(a: &str, b: &str) -> bool { stem(a) == stem(b) }

/// The option that was probably meant, if one is close
pub fn near<'a>(word: &str, options: &[&'a str]) -> Option<&'a str> {
    let low = word.to_lowercase();
    let chars: Vec<char> = low.chars().take(LONG + 1).collect();
    if chars.len() > LONG { return None; }
    let root = stem(&low);
    let far = |option: &&'a str| {
        let (mut other, mut n) = (['\0'; LONG], 0);
        for c in option.chars() { *other.get_mut(n)? = c; n += 1; }
        let (short, long) = (chars.len().min(n), chars.len().max(n));
        let most = ((long + 1) / 3).min(3);
        let d = if root == stem(option) { 0 } else if chars.len() >= 3 && option.starts_with(&low) { 1 } else if long - short > most { return None } else { slips(&chars, &other[..n]) };
        (d <= most && d < short).then_some(d)
    };
    options.iter().filter(|o| **o != word).filter_map(|o| Some((far(o)?, *o))).min_by_key(|(d, _)| *d).map(|(_, o)| o)
}

/// How a verb is written, for people who have never seen it: `gives HAT to CREATURE`
pub fn phrase(name: &str, verb: &Verb) -> String {
    let mut out = name.to_string();
    if let Some(word) = &verb.word { out += &format!(" {word}"); }
    match verb.target.as_deref() { None => {} Some("any") => out += " THING", Some(t) => out += &format!(" {}", t.to_uppercase()) }
    if let Some(to) = &verb.to { out += &format!(" to {}", to.to_uppercase()); }
    if verb.part.is_some() { out += " PART"; }
    if verb.times { out += " 2 times"; }
    if !verb.ways.is_empty() {
        let ways: Vec<String> = verb.toward.iter().cloned().chain(verb.ways.iter().map(|w| format!("{w} THING").trim().into())).collect();
        out += &format!(" {}", ways.join("|"));
    }
    out
}
