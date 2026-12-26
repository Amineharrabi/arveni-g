//! Words people try that arveni says differently. Each one is a chance to teach the right one.

/// What was tried (several, separated by spaces), what to write, and settings to go with it
type Other = (&'static str, &'static str, &'static str);
const EYES: &[Other] = &[
    ("cat snake reptile lizard dragon fox vertical", "slit", ""), ("goat sheep toad frog octopus horizontal bar", "level", ""),
    ("sleepy tired bored droopy lazy half", "heavy", ""), ("robot camera lens glowing glow light ghost skull empty", "hollow", ""),
    ("dot dots button simple small tiny black", "bead", ""), ("round circle oval cartoon googly white big large wide normal default", "tall", ""),
    ("angry evil mad fierce grim sly", "wedge", ""), ("sad worried", "wedge", "tilt: -14"), ("spider", "bead", "count: 6"), ("cyclops single", "tall", "count: 1"),
    ("happy closed smiling gentle arc curve", "line", ""), ("human elegant pretty long pointed", "almond", ""),
];
const MOUTHS: &[Other] = &[("smile happy big open wide teeth", "grin", ""), ("dot tiny round o", "small", ""), ("flat straight stroke lips thin", "line", ""), ("frog toad", "long", "")];
const LANDS: &[Other] = &[
    ("desert dune", "dunes", ""), ("beach shore", "flat", "of: sand"), ("snow ice tundra", "flat", "of: snow"), ("field meadow plain plains level prairie ground grass", "flat", ""),
    ("mountain mountains hills crest", "hill", ""), ("empty void blank studio white none color black", "nothing", ""),
];
const AIRS: &[Other] = &[("mist haze misty foggy hazy smoke", "fog", ""), ("clean none", "clear", "")];
const FRAMES: &[Other] = &[
    ("extreme far distant", "tiny", ""), ("hero below upward worm", "low", ""), ("telephoto silhouette sun moon", "long", ""), ("behind shoulder past ots", "over", ""),
    ("closeup face", "close", ""), ("establishing full above top aerial pan", "wide", ""), ("tracking follow profile", "side", ""), ("mid two", "medium", ""),
];

/// The word arveni has for this one, with further settings if it takes some
pub fn meant(what: &str, word: &str) -> Option<(&'static str, &'static str)> {
    let table = match what { "eyes" | "stalks" => EYES, "mouth" => MOUTHS, "land" => LANDS, "air" => AIRS, "camera" => FRAMES, _ => return None };
    let low = word.to_lowercase();
    let first = low.split(['_', '-', ' ']).next().unwrap_or("");
    table.iter().find(|(words, ..)| words.split(' ').any(|w| w == first)).map(|(_, to, with)| (*to, *with))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::words;
    #[test]
    fn every_hint_leads_to_a_real_word() {
        let w = words();
        let options = |part: &str| w.parts.get(part).unwrap().args.get("kind").unwrap().options.clone();
        let names = |d: Vec<&str>| d.into_iter().map(String::from).collect::<Vec<_>>();
        for (table, known) in [(EYES, options("eyes")), (MOUTHS, options("mouth")), (LANDS, names(w.land.names())), (AIRS, names(w.air.names())), (FRAMES, names(w.camera.names()))] {
            for (tried, to, _) in table {
                assert!(known.iter().any(|k| k == to), "{to}");
                for t in tried.split(' ') { assert!(!known.iter().any(|k| k == t), "{t} is a real word"); }
            }
        }
    }
}
