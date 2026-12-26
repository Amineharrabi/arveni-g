//! Eyes and mouths. Their marks are cut and not painted: a field is a hole with gel in it, what is dark is hide that was left standing.
use crate::{cut::*, light::{gray, Light}};
use arveni::model::EyeKind;
use g_core::{eyes::*, *};
use g_draw::{View, P};

/// The outline of a mark on the picture, if all of it is in front of the lens
fn outline(m: &Mark, v: &View) -> Option<Vec<P>> { let l: Vec<P> = m.line.iter().map(|p| v.at(*p)).collect(); l.iter().all(|p| p[0].is_finite()).then_some(l) }
fn middle(l: &[P]) -> P { let n = l.len().max(1) as f64; l.iter().fold([0.0; 2], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]) }
fn border(cuts: &mut Cuts, gel: &Gel, l: &[P], half: f64) { let mut l = l.to_vec(); l.push(l[0]); let w = vec![half; l.len()]; cuts.band(Way::Instead, gel, &l, &w, true); }

/// `skin` is the light through the hide around it
pub fn eye(cuts: &mut Cuts, e: &EyeState, v: &View, light: &Light, skin: V3, lift: f64) {
    let (k, size) = (v.k, e.r * v.unit(v.cam.depth(e.c)));
    if size < 0.6 * k { return; }
    let up = |c: V3| mix3(c, [1.0; 3], lift);
    let (hide, lamp) = (Gel::plain(up(light.hide)), Gel::plain([1.12; 3]));
    // Kinds without a field are cut into the hide itself. In pale hide nobody would see such a hole, so there the piece stays and is dyed black.
    let cut = matches!(e.kind, EyeKind::Bead | EyeKind::Line);
    let (figure, around) = if cut && gray(skin) < 0.6 { (lamp, hide) } else { (hide, lamp) };
    let gel = |c: V3| Gel::plain(mul(light.gel(c, 0.8), 1.12));
    let marks: Vec<(Mark, Vec<P>)> = marks(e).into_iter().filter_map(|m| { let l = outline(&m, v)?; Some((m, l)) }).collect();
    let line = clamp(0.07 * size, 1.1 * k, 2.6 * k);
    let field = marks.iter().filter(|m| m.0.role == Role::Field && !cut).max_by(|a, b| area(&a.1).total_cmp(&area(&b.1))).map(|m| m.1.clone());
    for (m, l) in &marks {
        match m.role {
            Role::Lid => {
                cuts.pairs(Way::Instead, &Gel::plain(up(skin)), l);
                if size > 7.0 * k { border(cuts, &Gel::plain(up(mix3(mul(skin, 0.4), light.hide, 0.72))), l, 0.5 * line); }
            }
            Role::Field if cut => cuts.pairs(Way::Instead, &around, l),
            Role::Field => {
                // Around the first hole a border of hide keeps gel and skin apart
                if m.slot == 1 && size > 5.0 * k { border(cuts, &hide, l, line); }
                cuts.pairs(Way::Instead, &gel(m.color), l);
            }
            Role::Dark => {
                cuts.pairs(Way::Instead, if cut { &figure } else { &hide }, l);
                // Hide can't float in a hole
                if let Some(f) = field.as_ref().filter(|_| size > 15.0 * k && m.slot == 3) {
                    let (c, o) = (middle(l), v.at(mad(e.c, e.y, -0.3 * e.r)));
                    let d = unit(minus(o, v.at(e.c)));
                    let far = (0..f.len()).filter_map(|i| { let (a, b) = (f[i], f[(i + 1) % f.len()]); let (q, w) = (minus(b, a), minus(a, c)); let z = d[0] * q[1] - d[1] * q[0]; if z.abs() < 1e-9 { return None; } let (t, u) = ((w[0] * q[1] - w[1] * q[0]) / z, (w[0] * d[1] - w[1] * d[0]) / z); (t > 0.0 && (0.0..=1.0).contains(&u)).then_some(t) }).fold(0.0, f64::max);
                    if far > 0.0 { cuts.band(Way::Instead, &hide, &[c, [c[0] + d[0] * far, c[1] + d[1] * far]], &[1.1 * k; 2], false); }
                }
            }
            Role::Line => cuts.pairs(Way::Instead, if cut { &figure } else { &hide }, l),
            Role::Light => cuts.pairs(Way::Instead, &Gel::plain(mix3(light.hide, mix3(m.color, [1.0; 3], 0.45), 0.25 + 0.75 * m.glow)), l),
            Role::Glint => cuts.pairs(Way::Instead, &lamp, l),
        }
    }
}
fn area(l: &[P]) -> f64 { (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); 0.5 * (a[0] * b[1] - a[1] * b[0]) }).sum::<f64>().abs() }

pub fn mouth(cuts: &mut Cuts, m: &MouthState, v: &View, light: &Light, skin: V3, lift: f64) {
    if m.r * v.unit(v.cam.depth(m.c)) < 0.6 * v.k || dot(m.out, sub(v.cam.eye, m.c)) < 0.0 { return; }
    let up = |c: V3| mix3(c, [1.0; 3], lift);
    let (hide, lamp) = (Gel::plain(up(light.hide)), Gel::plain([1.0; 3]));
    let pale = gray(skin) >= 0.6;
    for mark in mouth_marks(m) {
        let Some(l) = outline(&mark, v) else { continue };
        let gel = match mark.slot { 0 => if pale { hide } else { lamp }, 1 => hide, 2 => Gel::plain([0.93, 0.34, 0.27]), _ => lamp };
        cuts.pairs(Way::Instead, &gel, &l);
    }
}
