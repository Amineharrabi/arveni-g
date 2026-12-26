//! Who gets which plate, dye, stick or thread, for looks that own only a handful of colors.
use g_core::*;
use g_render::shade::{Palette, Ramps};
use std::collections::BTreeMap;

/// Places in the look's own palette, by actor and by prop, in the order of State. They hold for the whole film.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Casting { pub actors: Vec<usize>, pub props: Vec<usize> }

/// Share out a palette. Everybody gets the color nearest to their own hue, and as long as there are enough, no two get the same.
/// Whoever the film looks at longest chooses first, and the props come after all actors. Places in `taken` are left out, for colors that ground or sky already have.
pub fn cast(stage: &dyn Stage, palette: &[V3], taken: &[usize]) -> Casting {
    let film = stage.film();
    let state = stage.at(0.0);
    let ramps = Ramps::new(stage, &Palette::of(arveni::model::Time::Day));
    let mut seen = vec![0.0; state.actors.len()];
    for s in &film.shots { if let Some(x) = seen.get_mut(stage.at(s.start + 0.5 * s.dur).focus) { *x += s.dur; } }
    let mut order: Vec<usize> = (0..seen.len()).collect();
    order.sort_by(|a, b| seen[*b].total_cmp(&seen[*a]));
    let own: Vec<V3> = order.iter().map(|i| portrait(&ramps, &state.actors[*i].patches)).chain(state.props.iter().map(|h| portrait(&ramps, &h.patches))).collect();
    let got = share(&own, palette, taken);
    let mut actors = vec![0; seen.len()];
    for (i, g) in order.iter().zip(&got) { actors[*i] = *g; }
    Casting { actors, props: got[seen.len()..].to_vec() }
}

/// The color somebody has most of, in daylight
pub fn portrait(ramps: &Ramps, patches: &[Patch]) -> V3 {
    let mut area: BTreeMap<(u8, u8), f64> = BTreeMap::new();
    for p in patches {
        let cell = |k: usize| len(cross(sub(p.p[k + 1], p.p[k]), sub(p.p[k + p.nu], p.p[k])));
        *area.entry((p.mat as u8, p.tint)).or_default() += (0..p.nv.saturating_sub(1)).flat_map(|j| (0..p.nu - 1).map(move |i| j * p.nu + i)).map(cell).sum::<f64>();
    }
    area.iter().max_by(|a, b| a.1.total_cmp(b.1)).map_or([0.5; 3], |((m, t), _)| ramps.of(Mat::ALL[*m as usize], *t)[2])
}

/// One color of the palette for each of `own`, the first one first
fn share(own: &[V3], palette: &[V3], taken: &[usize]) -> Vec<usize> {
    let mut free: Vec<usize> = (0..palette.len()).filter(|i| !taken.contains(i)).collect();
    if free.is_empty() { free = (0..palette.len().max(1)).collect(); }
    let cost = |who: usize, i: usize| palette.get(i).map_or(0.0, |c| apart(own[who], *c));
    let (mut out, mut left): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for who in 0..own.len() {
        // Only when all are given away does the round begin again
        if left.is_empty() { left = free.clone(); }
        let best = (0..left.len()).min_by(|a, b| cost(who, left[*a]).total_cmp(&cost(who, left[*b]))).unwrap_or(0);
        out.push(left.remove(best));
        // Those who chose before may trade, all but the first, if that makes both together happier
        if who >= free.len() { continue; }
        for _ in 0..who { for a in 1..who { if cost(a, out[who]) + cost(who, out[a]) < cost(a, out[a]) + cost(who, out[who]) - 1e-9 { out.swap(a, who); } } }
    }
    out
}

/// How different two colors look: mostly by hue and strength, less by lightness, since a look changes that anyway. Black against white is 0.35.
pub fn apart(a: V3, b: V3) -> f64 {
    // Oklab, in which equal steps look equal
    let lab = |c: V3| {
        let [r, g, b] = c.map(|x| { let x = clamp01(x); if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } });
        let [l, m, s] = [0.4122215 * r + 0.5363325 * g + 0.0514460 * b, 0.2119035 * r + 0.6806995 * g + 0.1073970 * b, 0.0883025 * r + 0.2817188 * g + 0.6299787 * b].map(f64::cbrt);
        [0.2104543 * l + 0.7936178 * m - 0.0040721 * s, 1.9779985 * l - 2.4285922 * m + 0.4505937 * s, 0.0259040 * l + 0.7827718 * m - 0.8086758 * s]
    };
    let (p, q) = (lab(a), lab(b));
    ((0.35 * (p[0] - q[0])).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    const INKS: [V3; 5] = [[0.80, 0.20, 0.13], [0.15, 0.35, 0.65], [0.25, 0.50, 0.28], [0.92, 0.70, 0.20], [0.12, 0.11, 0.13]];

    #[test]
    fn everybody_gets_their_own_hue_and_no_two_the_same() {
        let own = [[0.93, 0.42, 0.30], [0.55, 0.75, 0.95], [0.6, 0.8, 0.5], [0.2, 0.2, 0.22], [0.95, 0.85, 0.5]];
        assert_eq!(share(&own, &INKS, &[]), [0, 1, 2, 4, 3]);
        // Two of the same color: the first keeps it, the other takes something else
        let two = share(&[own[0], own[0]], &INKS, &[]);
        assert_eq!((two[0], two[1] != 0), (0, true));
    }
    #[test]
    fn a_small_palette_goes_around_again_and_an_empty_one_breaks_nothing() {
        let got = share(&[[0.9, 0.2, 0.1]; 7], &INKS, &[0]);
        assert!(!got.contains(&0));
        for i in 1..5 { assert!(got.iter().filter(|g| **g == i).count() <= 2); }
        assert_eq!(share(&[[0.5; 3]; 2], &[], &[]), [0, 0]);
        assert!(share(&[], &INKS, &[]).is_empty());
    }
    #[test]
    fn a_later_one_can_trade_with_an_earlier_one_but_never_with_the_first() {
        // The second is nearly gray and would take any, the third is blue
        let got = share(&[[0.8, 0.2, 0.1], [0.30, 0.36, 0.45], [0.1, 0.3, 0.7]], &INKS[..3], &[]);
        assert_eq!(got, [0, 2, 1]);
    }
}
