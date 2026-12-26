//! Which eyes and which mouth somebody has when the script doesn't say it. No two characters of a film get the same eyes,
//! and a character has the same ones in every film, whatever the seed. So the model always names a kind,
//! and the engine never knows that nobody chose it.
use crate::model::*;

/// What suits a head like this, the most fitting first. `Wedge` is on no list, because nobody should look grim by accident.
fn fits(make: &Make, part: &Part) -> &'static [EyeKind] {
    use EyeKind::*;
    let on = |p: &Part| p.on.as_ref().map(|o| o.0.clone()).or_else(|| p.spot.iter().find_map(|s| match s { Spot::Touch { of, .. } | Spot::Apart { of, .. } | Spot::In { of } => Some(of.part.clone()), _ => None }));
    let named = |name: Option<String>| name.and_then(|n| make.parts.iter().find(|p| p.name == n));
    let below = named(on(part));
    // A hard part takes its material from the one it is on, so look down until one has its own
    let (mut p, mut matter) = (below, None);
    for _ in 0..make.parts.len() { let Some(q) = p else { break }; matter = q.of; if matter.is_some() { break; } p = named(on(q)); }
    if make.built && !matches!(matter, Some(Matter::Skin | Matter::Cloth | Matter::Felt)) { return &[Hollow]; }
    // On stalks only eyes whose gaze reads by itself, because there is no head to turn
    if matches!(part.shape, Shape::Stalks { .. }) { return &[Level, Heavy, Slit, Almond]; }
    if below.is_some_and(|b| make.parts.first().is_some_and(|f| f.name == b.name)) && make.parts.iter().any(|p| matches!(p.shape, Shape::Arms { .. })) { return &[Level, Heavy, Tall]; }
    match below.map(|b| &b.shape) {
        Some(Shape::Spun { .. }) => &[Heavy, Almond, Tall, Line],
        Some(Shape::Slug { .. } | Shape::Limb { .. }) => &[Slit, Almond, Heavy],
        Some(Shape::Spiral { .. }) => &[Heavy, Bead, Level],
        _ => &[Tall, Heavy, Line, Bead],
    }
}
fn eyes(p: &Part) -> Option<EyeKind> { match p.shape { Shape::Eyes { kind, .. } | Shape::Stalks { kind, .. } => Some(kind), _ => None } }
/// `snail(shell: teal)` is a snail, and has the eyes of one
fn family(name: &str) -> &str { name.split('(').next().unwrap_or(name) }

/// Fill in what the script leaves open
pub fn choose(makes: &mut [Make]) {
    let mut given: Vec<(String, EyeKind)> = makes.iter().flat_map(|m| m.parts.iter().filter(|p| !p.chosen).filter_map(|p| Some((family(&m.name).to_string(), eyes(p)?)))).collect();
    for m in makes {
        let own = family(&m.name).to_string();
        for i in 0..m.parts.len() {
            if !m.parts[i].chosen || eyes(&m.parts[i]).is_none() { continue; }
            let kind = given.iter().find(|(f, _)| *f == own).map(|(_, k)| *k).unwrap_or_else(|| {
                let list = fits(m, &m.parts[i]);
                let start = own.bytes().map(|b| b as usize).sum::<usize>() % list.len();
                let from_there = (0..list.len()).map(|k| list[(start + k) % list.len()]);
                from_there.into_iter().find(|k| !given.iter().any(|(_, g)| g == k)).unwrap_or(list[start])
            });
            given.push((own.clone(), kind));
            if let Shape::Eyes { kind: k, .. } | Shape::Stalks { kind: k, .. } = &mut m.parts[i].shape { *k = kind; }
        }
        let goes = match m.parts.iter().find_map(eyes) {
            Some(EyeKind::Bead | EyeKind::Line) => MouthKind::Small,
            Some(EyeKind::Tall) => MouthKind::Grin,
            Some(EyeKind::Level | EyeKind::Heavy) => MouthKind::Long,
            _ => MouthKind::Line,
        };
        for p in m.parts.iter_mut().filter(|p| p.chosen) { if let Shape::Mouth { kind, .. } = &mut p.shape { *kind = goes; } }
    }
}

/// The word for a value of the model, as scripts write it
pub fn word<T: serde::Serialize>(v: &T) -> String { serde_json::to_value(v).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default() }

/// What the reader decided although the script could have. Nothing here is wrong.
pub fn notes(film: &Film) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in &film.makes { for p in m.parts.iter().filter(|p| p.chosen) {
        let Some(kind) = eyes(p) else { continue };
        let (who, kind) = (family(&m.name), word(&kind));
        let note = format!("{who} has {kind} eyes, because the script doesn't say which kind. To keep them whatever else changes, write: {}: {}(kind: {kind})", p.name, if matches!(p.shape, Shape::Stalks { .. }) { "stalks" } else { "eyes" });
        if !out.contains(&note) { out.push(note); }
    } }
    out
}
