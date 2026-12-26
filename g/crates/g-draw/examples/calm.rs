//! How calmly do lines move? Follows every chain of a film through 24 frames and prints how far its points jump beyond what the surface under them does,
//! whether they can be seen or not, and how many of them blink: gone in one frame and back in the next, or the other way around.
//! cargo run --release -p g-draw --example calm -- FILM.arv SECONDS [FOLDER]
use g_core::*;
use g_draw::*;
use g_render::gpu::*;
use std::collections::HashMap;

const LINES: &str = "@fragment fn fs(s: Stroke) -> @location(0) vec4f { return s.ink * cover(s); }";

/// How far a point is from a line, 999 if there is none
fn off(c: &Chain, p: P) -> f64 {
    c.spots.windows(2).map(|w| {
        let (d, e) = ([w[1].at[0] - w[0].at[0], w[1].at[1] - w[0].at[1]], [p[0] - w[0].at[0], p[1] - w[0].at[1]]);
        let k = clamp01((e[0] * d[0] + e[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9));
        (e[0] - k * d[0]).hypot(e[1] - k * d[1])
    }).fold(999.0, f64::min)
}

/// How visible a line of this patch is at a place on the surface
fn there(chains: &[Chain], like: &Chain, uv: [f64; 2]) -> Option<f64> {
    let far = |s: &Spot| (0..2).map(|k| { let d = (s.uv[k] - uv[k]).abs(); d.min(1.0 - d) }).fold(0.0, f64::max);
    chains.iter().filter(|c| c.who == like.who && c.kind == like.kind && (c.id == like.id || c.who >> 28 != 3)).flat_map(|c| &c.spots).map(|s| (far(s), s.there(14.0, 40.0))).filter(|x| x.0 < 0.06).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [film, from, ..] = &a[..] else { return Err("FILM SECONDS [FOLDER]".into()) };
    let text = std::fs::read_to_string(film).map_err(|e| e.to_string())?;
    let from: f64 = from.parse().map_err(|_| "seconds")?;
    let world = g_world::build(arveni::read(&text).map_err(|p| format!("{p:?}"))?, Motion { hold: 1, ..g_render::clay::LOOK.motion });
    let gpu = Gpu::open(1920, 1080)?;
    let mut facts = Facts::new(&gpu, &world)?;
    // Without the parts of eyes: those that blink are supposed to jump
    let show = Show { crown: Crown::Lobes, limbs: 12, discs: false, keep: &|_, p| !format!("{:?}", p.piece).starts_with("Eye"), ..Show::default() };
    let out = Canvas::output(&gpu);
    let (step, mut pen) = (facts.step(Shape::Pen, LINES, &out, Some(OVER), &[]), Pen::default());
    let (mut blinks, mut older, mut all): (Vec<((Who, usize), Kind, P, u32)>, Vec<Chain>, usize) = Default::default();
    let mut before: Option<(State, View, Vec<Chain>)> = None;
    let (mut jumps, mut count) = (Vec::new(), HashMap::new());
    for frame in 0..24 {
        let state = world.at(from + frame as f64 / 24.0);
        facts.draw(&state, frame, &show)?;
        let chains = facts.chains(&state, &show)?;
        for c in &chains { if c.spots.iter().any(|s| s.there(14.0, 40.0) > 0.5) { *count.entry((c.who, c.kind, c.id)).or_insert(0) += 1; } }
        if let Some((was, seen, old)) = &before {
            for c in old { for s in c.spots.iter().filter(|s| s.at[0] > 0.0 && s.at[1] > 0.0 && s.at[0] < 1920.0 && s.at[1] < 1080.0) {
                all += 1;
                let now = s.there(14.0, 40.0);
                if let (Some(a), Some(b)) = (there(&older, c, s.uv), there(&chains, c, s.uv)) { if now < 0.2 && a.min(b) > 0.6 || now > 0.6 && a.max(b) < 0.2 { blinks.push((Who::read(c.who), c.kind, s.at, frame - 1)); } }
            } }
            let now: HashMap<u64, &Chain> = chains.iter().map(|c| (c.id, c)).collect();
            for c in old {
                let (who, n) = Who::read(c.who);
                let patch = |s: &State| match who { Who::Actor(i) => s.actors.get(i).and_then(|a| a.patches.get(n)).cloned(), Who::Prop(i) => s.props.get(i).and_then(|a| a.patches.get(n)).cloned(), _ => None };
                let (Some(p), Some(q)) = (patch(was), patch(&state)) else { continue };
                for s in c.spots.iter().filter(|s| s.there(14.0, 40.0) > 0.5) {
                    // Where the same place on the surface went, and from there to the line as it is now
                    let moved = { let (a, b) = (seen.at(p.sample(s.uv[0], s.uv[1]).p), facts.view.at(q.sample(s.uv[0], s.uv[1]).p)); [s.at[0] + b[0] - a[0], s.at[1] + b[1] - a[1]] };
                    let far = now.get(&c.id).map_or(999.0, |n| off(n, moved));
                    let any = chains.iter().filter(|n| n.who == c.who && n.kind == c.kind).map(|n| off(n, moved)).fold(999.0, f64::min);
                    jumps.push((far, any, c.kind, c.who, frame, s.at));
                }
            }
        }
        if let Some(dir) = a.get(2) {
            pen.clear();
            for c in &chains {
                let ink = match c.kind { Kind::Contour => [0.05, 0.05, 0.1], Kind::Border => [0.8, 0.2, 0.1], Kind::Spine => [0.1, 0.5, 0.8], Kind::Crease => [0.1, 0.6, 0.3], Kind::Seam => [0.6, 0.3, 0.7] };
                for run in c.runs() { pen.line(&run.spots.iter().map(|s| s.dot(3.0 * s.there(14.0, 40.0), 1.0)).collect::<Vec<_>>(), run.closed, &Nib { ink, ..Nib::default() }); }
            }
            pen.send(&gpu);
            let mut enc = gpu.encoder();
            pen.draw(&mut out.begin(&mut enc, Some([0.93, 0.9, 0.84, 1.0])), &step);
            gpu.queue.submit([enc.finish()]);
            let file = std::fs::File::create(format!("{dir}/{frame:02}.png")).map_err(|e| e.to_string())?;
            let mut e = png::Encoder::new(file, 1920, 1080);
            e.set_color(png::ColorType::Rgba);
            e.write_header().and_then(|mut e| e.write_image_data(&gpu.read(&out.tex).unwrap_or_default())).map_err(|e| e.to_string())?;
        }
        if let Some((_, _, old)) = before.replace((state, facts.view, chains)) { older = old; }
    }
    for (name, pick) in [("same line", 0), ("any line of the patch", 1)] { for kind in [Kind::Contour, Kind::Border, Kind::Spine, Kind::Crease, Kind::Seam] {
        let mut v: Vec<f64> = jumps.iter().filter(|j| j.2 == kind).map(|j| if pick == 0 { j.0 } else { j.1 }).collect();
        v.sort_by(f64::total_cmp);
        let at = |q: f64| v.get((q * v.len() as f64) as usize).copied().unwrap_or(0.0);
        println!("{name}, {kind:?}: {} points, half within {:.2} px, 95% {:.2}, 99% {:.2}, 99.9% {:.2}; {} beyond 6 px", v.len(), at(0.5), at(0.95), at(0.99), at(0.999), v.iter().filter(|x| **x > 6.0).count());
    } }
    let mut worst: Vec<_> = jumps.iter().filter(|j| j.1 > 6.0).collect();
    worst.sort_by(|a, b| b.1.total_cmp(&a.1));
    for j in worst.iter().step_by((worst.len() / 14).max(1)) { println!("  frame {} at {:.0},{:.0}: {:?} of {:?} by {:.1} px", j.4, j.5[0], j.5[1], j.2, Who::read(j.3), j.1); }
    // The line is still there, but under another number
    let mut other: HashMap<_, usize> = HashMap::new();
    for j in jumps.iter().filter(|j| j.0 > 6.0 && j.1 < 1.0) { *other.entry((Who::read(j.3), j.2)).or_insert(0) += 1; }
    let mut other: Vec<_> = other.into_iter().collect();
    other.sort_by_key(|o| std::cmp::Reverse(o.1));
    println!("{} of {} points got another number: {:?}", other.iter().map(|o| o.1).sum::<usize>(), jumps.len(), &other[..other.len().min(6)]);
    let of = [Kind::Contour, Kind::Border, Kind::Spine, Kind::Crease, Kind::Seam].map(|k| format!("{k:?} {}", blinks.iter().filter(|b| b.1 == k).count())).join(", ");
    println!("{} of {all} points blink: {of}", blinks.len());
    for b in blinks.iter().step_by((blinks.len() / 12).max(1)) { println!("  frame {} at {:.0},{:.0}: {:?} of {:?}", b.3, b.2[0], b.2[1], b.1, b.0); }
    let short: Vec<_> = count.iter().filter(|c| *c.1 < 4).collect();
    println!("{} lines, {} of them for less than 4 frames", count.len(), short.len());
    Ok(())
}
