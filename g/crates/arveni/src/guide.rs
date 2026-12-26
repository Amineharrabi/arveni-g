//! The whole language on one page, for a model that is about to write its first script.
//! Every word in it comes from the vocabulary; only the grammar around them is written here.
use crate::words::{phrase, words, Dict, Setting, Word};
use std::fmt::Write;

/// Complete films that use most of the language. They share neither ground nor hour nor frames, because whoever reads them
/// will write something like them. A test makes sure they read cleanly.
pub const EXAMPLES: [&str; 3] = [r#"film "The Loan" { seed: 7 }

make hermit {
  size:  0.9
  body:  spiral(size: 0.9, turns: 2, color: plum)
  eyes:  stalks(kind: slit, long: 0.24, color: mint) on front of body
  mouth: mouth(kind: small) on front of body
}
make keeper {
  body:  spun(outline: "0 1.1, 0.22 1.02, 0.3 0.8, 0.22 0.5, 0.36 0.16, 0.3 0", color: ink)
  arms:  arms(count: 6, long: 0.7, thick: 0.1) under body
  eyes:  eyes(kind: heavy) on front of body
  mouth: mouth on front of body
}

place nowhere {
  land:   nothing(color: mustard)
  wind:   calm
  keeper: keeper on crest
  hat:    bowler(felt: wine) on keeper
  hermit: hermit far left of keeper
}

shot ask for 5s {
  camera: over keeper on hermit
  hermit: glides to keeper
  at 0.5s keeper: watches hermit
  at 3s   hermit: watches hat
}

shot lend for 5s {
  camera: close on hermit and keeper
  at 0.5s keeper: gives hat to hermit
  at 3.5s hermit: smiles, watches viewer
}
"#, r#"film "Too Hot" { seed: 21 }

make strider {
  moves: hops
  size:  1.2
  body:  blob(long: 0.5, tall: 0.4, wide: 0.36, color: wine)
  neck:  limb(long: 0.6, thick: 0.1, curl: 0.4) on front of body
  eyes:  eyes(kind: almond, apart: 1.2) on front of neck
  legs:  limb(long: 0.9, thick: 0.06, count: 4) under body
  tail:  limb(long: 0.5, thick: 0.08, curl: 1.4, color: mustard) on back of body
}

place desert {
  sky:     dusk(sun: behind, clouds: none)
  land:    dunes
  wind:    breeze(0.4)
  strider: strider on crest
}

shot alone for 5s {
  camera: tiny on strider
  at 1s title: "Too Hot" in sky, arrives word by word
}

shot sun for 4s {
  camera:  long on strider
  strider: watches sky
  at 2s    strider: dozes
}
"#, r#"film "First Light" { seed: 3 }

make lantern {
  foot: disc(size: 0.7, thick: 0.08, of: stone)
  post: bar(long: 2.2, thick: 0.09, of: wood) on top of foot
  arm:  bar(long: 0.6, thick: 0.06, facing: front) on front of top of post
  lamp: ball(size: 0.34, of: light) under front of arm
}
make cub {
  body:  blob(long: 0.6, tall: 0.62, wide: 0.6, color: rose)
  legs:  limb(long: 0.2, thick: 0.12, count: 4) under body
  eyes:  eyes(kind: bead) on front of body
  mouth: mouth on front of body
}

place plain {
  sky:     day(clouds: none)
  land:    flat(of: snow)
  air:     fog(0.6)
  lantern: lantern on crest
  cub:     cub left of lantern
}

shot arrive for 5s {
  camera: wide on lantern
  cub:    glides to lantern
}

shot wonder for 4s {
  camera: low on cub, holds still
  cub:    watches lantern
  at 1.5s lantern: lights lamp
  at 2.2s cub: startled
}
"#];

fn takes(s: &Setting) -> String {
    let star = |o: &str| if s.default.as_str() == Some(o) { format!("{o}*") } else { o.to_string() };
    match s.kind.as_str() {
        _ if !s.options.is_empty() => s.options.iter().map(|o| star(o)).collect::<Vec<_>>().join("|"),
        "color" => s.default.as_str().map_or("COLOR".into(), |d| format!("COLOR [{d}*]")),
        "size" => format!("{}x{}*", s.default[0], s.default[1]),
        "outline" => format!("\"{}\"*", s.default.as_str().unwrap_or("")),
        _ if s.default.is_null() => format!("{} to {}", s.min.unwrap_or(0.0), s.max.unwrap_or(0.0)),
        _ if s.min.is_none() && s.max.is_none() => format!("NUMBER [{}*]", s.default),
        _ => format!("{} to {} [{}*]", s.min.unwrap_or(0.0), s.max.unwrap_or(0.0), s.default),
    }
}
fn call(name: &str, w: &Word) -> String {
    let args: Vec<String> = w.count.iter().map(takes).chain(w.args.0.iter().map(|(n, s)| format!("{n}: {}", takes(s)))).collect();
    if args.is_empty() { name.into() } else { format!("{name}({})", args.join(", ")) }
}
fn entries(out: &mut String, lead: &str, dict: &Dict<Word>) {
    for (n, w) in &dict.0 { let _ = writeln!(out, "  {lead}{:<w$}  {}{}", call(n, w), w.doc, if w.only.is_empty() { String::new() } else { format!(". Only in a {}", w.only) }, w = 34usize.saturating_sub(lead.len())); }
}

/// The vocabulary as a compact reference
pub fn reference() -> String {
    let (w, mut out) = (words(), String::new());
    let mut o = |s: String| { out.push_str(&s); out.push('\n'); };
    o(format!("arveni {}: every word there is. Any other word is an error. * marks the default, so it can be left out.\n", w.version));
    o("FILE  one film, one place, one or more shots, any number of makes. One instruction per line, # starts a comment.".into());
    o("  film \"Title\" { settings }        the block is optional\n  place NAME { what exists }\n  make NAME { parts }              invents a kind of creature, or builds a thing\n  shot NAME for 4s { what happens }   shots play in the order they are written".into());
    o(format!("  These names are taken: {}\n", w.reserved.join(" ")));
    o("FILM".into());
    for (n, s) in &w.film.0 { o(format!("  {:<34}  {}", format!("{n}: {}", takes(s)), s.doc)); }
    o("\nPLACE  every line but the first five adds a thing: NAME: KIND(settings) RELATION THING".into());
    let mut t = String::new();
    for (lead, dict) in [("sky: ", &w.sky), ("far: ", &w.far), ("land: ", &w.land), ("air: ", &w.air), ("wind: ", &w.wind), ("NAME: ", &w.kinds), ("NAME: ", &w.library)] { entries(&mut t, lead, dict); }
    o(t.trim_end().into());
    o("  far: takes several, as in far: sea, headlands(2)\n  Relations, all optional:".into());
    for (r, doc) in &w.relations.0 { o(format!("    {r:<16}{doc}")); }
    for (s, doc) in &w.spots.0 { o(format!("  Instead of a thing: {s}. {doc}")); }
    o(format!("  Colors: {}, or any code: #ff8800", w.colors.names().join(" ")));
    o("\nPAGE  a flat page instead of a landscape, for promos, titles and explainers. All lengths are pixels of the film. A place has either a page: line or sky, far, land, air and wind.".into());
    let detail = |w: &Word| -> String { w.args.0.iter().map(|(n, s)| format!("    {n}: {}{}\n", takes(s), if s.doc.is_empty() { String::new() } else { format!("   {}", s.doc) })).collect() };
    for (n, p) in &w.page.0 { o(format!("  page: {n}(settings)   {}\n{}", p.doc, detail(p).trim_end())); }
    for (n, f) in &w.flat.0 { o(format!("  NAME: {n}({})   {}\n{}", if n == "text" { "\"words\", settings" } else { "settings" }, f.doc, detail(f).trim_end())); }
    o("  Things from make blocks stand on a page too, as large as their place allows. They stay inside it whatever they do.".into());
    let s = &w.spread;
    o(format!("  Places, after the settings. One phrase says where from left to right, one where from top to bottom:"));
    o(format!("    from left to right:   {}, {}, {} NAME", s.middle, s.across.names().iter().filter(|k| !k.contains(" of") && !k.contains("column")).map(|k| k.to_string()).collect::<Vec<_>>().join(", "), "in column 2, in columns 1 to 3, 40 right of NAME, 40 left of"));
    o(format!("    from top to bottom:   {}, on baseline of NAME, 40 under NAME, 40 above NAME", s.down.names().iter().filter(|k| k.starts_with("at ") || k.starts_with("in ")).map(|k| k.to_string()).collect::<Vec<_>>().join(", ")));
    o("    in middle, or in middle of NAME, sets both. NAME is written above it. What is under something keeps to its columns.".into());
    o("    Distances count to the baseline of a text and to the top of its tallest letter, never to empty space.".into());
    o("  In shots: shows: NAME, NAME and NAME says what is on the page. Without it, everything is. What is new comes in by itself, what is not named goes.".into());
    o(format!("    text, rules and panels: {}. A thing from a make block: appears, leaves, {}", s.verbs.join(", "), s.bodies.join(", ")));
    o("    NAME: appears word by word, counts from 0 for 2s, turns teal for 1s    page: turns ink for 0.6s".into());
    o("  g check finds text that is wider than its place, things that cover each other, and colors nobody can see.".into());
    o("\nMAKE A CREATURE  the first part is the body, every later one stands on a part above it: NAME: PART(settings) on top of PART".into());
    o("  make NAME(skin: coral, size: small) { ... } has settings: a color, a number or a named size. In the block, color: skin takes the first, and size: small 0.9, big 1.4 gives the sizes.".into());
    o("  Then NAME(skin: teal, size: big) in the place is a different one. Without named sizes everything takes a number: NAME(size: 1.5). What comes with arveni is made of such blocks too, and yours can replace it.".into());
    o(format!("  moves: {}   size: {}   every part also takes color: COLOR, or has the color of the part it stands on", takes(&w.make.moves), takes(&w.make.size)));
    let mut t = String::new();
    entries(&mut t, "NAME: ", &w.parts);
    o(t.trim_end().into());
    for part in ["eyes", "mouth"] {
        let Some((kind, w)) = w.parts.get(part).and_then(|p| Some((p.args.get("kind")?, p))) else { continue };
        o(format!("  Kinds of {part}. {}:", kind.doc));
        for (k, doc) in &kind.docs.0 { o(format!("    {k:<10}{doc}")); }
        for (n, s) in w.args.0.iter().filter(|(n, s)| n != "kind" && !s.doc.is_empty()) { o(format!("    {n}: {}", s.doc)); }
    }
    o(format!("  Where: {}. The body can't be {}.", w.make.sides.names().join(", "), w.make.face.join(", ")));
    let m = &w.make;
    o("\nMAKE A THING  hard parts at exact places, with joints between them: NAME: PART(settings) PLACE, PLACE. Lengths are in meters. The front is where it goes.".into());
    let mut t = String::new();
    entries(&mut t, "NAME: ", &w.shapes);
    o(t.trim_end().into());
    o("  NAME: MAKE(size: 1)                 a whole other make as one part. Its parts are called rim of front".into());
    o("  Every part of a creature but arms and spots works too, so a thing can have a face. A part without a color or material has those of the first part it names.".into());
    o(format!("  of: {}   (each has its own color; color: changes it)", m.of.names().join("|")));
    o(format!("  facing: {}   {}\n  lean: {}   {}", takes(&m.facing), m.facing.doc, takes(&m.lean), m.lean.doc));
    o("  Places. The first part has none, it is the middle. Later parts name parts above them:".into());
    o(format!("    touching:         {} PART", m.touch.names().join(", ")));
    o(format!("    at a distance:    0.5 {} PART   (middle to middle)", m.apart.names().join(", 0.5 ")));
    o("    from one to another, for a bar: from PART to PART. From a hub to a ring around it means to its edge".into());
    o("    in middle of PART, or between PART and PART".into());
    o("    a band: around PART and PART. A sheet: across PART and PART, or across the copies of one part".into());
    o(format!("    PART can be a spot on it: {} of PART", m.ends.names().join(", ")));
    o("    a second place corrects the first along its own direction: on left of crank, 0.1 above crank".into());
    o("  Copies: , 12 around   (around the axis of what it is on)   , 5 along   , on both sides   (mirrored left and right)".into());
    o("  Joints, on lines of their own: NAME: JOINT on PART, drives PART 2 times. What stands on a part, or beside it on its axle, moves with it.".into());
    for (n, j) in &w.joints.0 { o(format!("    {n:<10}{}{}", j.doc, j.range.map_or(String::new(), |r| format!(" [from {} to {}*]", r[0], r[1])))); }
    o("\nSHOT  lines may start with a time inside the shot: at 1.5s NAME: verb, verb".into());
    for (c, doc) in &w.camera.0 { o(format!("  {:<34}  {doc}", if c == "over" { "camera: over THING on THING".into() } else { format!("camera: {c} on THING") })); }
    o("  THING can be a part: close on crank of flyer. Any of them can hold two, as in close on THING and THING, and either drift: , drifts toward THING, or not move at all: , holds still. One camera line per shot, without a time.".into());
    o("  title: \"text\" in sky, arrives letter by letter|word by word   (all but the text is optional)".into());
    o("  wind: gust(0.8) for 2s, or calm, or breeze(0.4), which lasts until the end of the film".into());
    for (n, v) in &w.verbs.0 { o(format!("  NAME: {:<28}  {}", phrase(n, v), v.doc)); }
    o("  Who can do what:".into());
    for (n, _) in w.kinds.0.iter() { o(format!("    {n}: nothing, it only moves with the wind")); }
    let needs: Vec<String> = w.made.needs.0.iter().map(|(v, n)| format!("{v} needs {}", n.join(" or "))).collect();
    o(format!("    built from hard parts: {}, if they have the joint, the light or the eyes for it", w.built.verbs.join(", ")));
    o(format!("    a creature: {} ({})", w.made.verbs.join(", "), needs.join(", ")));
    o(format!("    something light, with moves: tumbles: {}", w.loose.verbs.join(", ")));
    o("\nLIGHT THINGS  a hat, a letter, a balloon: any thing with moves: tumbles. On a creature it is worn, one per head. It has to lift before it tumbles, and be loose to be chased or caught.\n  Whoever caught it can wear it or give it. Whoever gets it wears it at once.".into());
    o("\nCHOOSE  the ground, then the hour, then the frames. No two shots in a row with the horizon at the same height. No two characters with the same kind of eyes.".into());
    o(format!("\nEXAMPLES  three films that have nothing in common, as yours should have nothing in common with them\n\n{}", EXAMPLES.join("\n")));
    out
}
