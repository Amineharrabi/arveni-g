//! Look at gouache without the g command.
//!   cargo run -p g-look-gouache --example look -- FILM OUT.png SCALE TIME,TIME,...     stills, one file per moment (OUT-TIME.png)
//!   cargo run -p g-look-gouache --example look -- FILM - SCALE FROM..TO                time per frame, no files
use g_core::Stage;
use g_render::gpu::Gpu;
use std::time::Instant;

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [film, out, scale, times] = &a[..] else { return Err("FILM OUT.png SCALE TIMES".into()) };
    let film = arveni::read(&std::fs::read_to_string(film).map_err(|e| e.to_string())?).map_err(|p| p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n"))?;
    let scale: f64 = scale.parse().map_err(|_| "scale")?;
    let [w, h] = film.size.map(|n| (n as f64 * scale / 2.0).round() as u32 * 2);
    let fps = film.fps as f64;
    let look = &g_look_gouache::LOOK;
    let world = g_world::build(film, look.motion);
    let gpu = Gpu::open(w, h)?;
    let mut painter = (look.open)(&gpu, &world)?;
    let num = |s: &str| s.parse::<f64>().map_err(|_| format!("{s} is not a time"));
    if let Some((from, to)) = times.split_once("..") {
        let (from, to) = ((num(from)? * fps) as u32, (num(to)? * fps) as u32);
        let mut spent = Vec::new();
        for f in from..to {
            let state = world.at(f as f64 / fps);
            let start = Instant::now();
            painter.draw(&state, f)?;
            let mid = start.elapsed();
            let px = gpu.read(painter.output())?;
            spent.push((mid.as_secs_f64() * 1000.0, start.elapsed().as_secs_f64() * 1000.0));
            if out != "-" { save(&format!("{}-{f:04}.png", out.trim_end_matches(".png")), w, h, &px)?; }
        }
        spent.sort_by(|a, b| a.1.total_cmp(&b.1));
        let m = spent[spent.len() / 2];
        println!("{} frames {w}x{h}: usual {:.1} ms on the processor, {:.1} ms with the card and reading back; worst {:.1} ms", spent.len(), m.0, m.1, spent[spent.len() - 1].1);
        return Ok(());
    }
    for t in times.split(',') {
        let pose = (num(t)? * fps).round() as u32;
        let start = Instant::now();
        painter.draw(&world.at(pose as f64 / fps), pose)?;
        let px = gpu.read(painter.output())?;
        let path = format!("{}-{:05.2}.png", out.trim_end_matches(".png"), num(t)?);
        save(&path, w, h, &px)?;
        println!("{path} {} ms", start.elapsed().as_millis());
    }
    Ok(())
}
fn save(path: &str, w: u32, h: u32, px: &[u8]) -> Result<(), String> {
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?), w, h);
    e.set_color(png::ColorType::Rgba);
    e.write_header().and_then(|mut f| { f.write_image_data(px)?; f.finish() }).map_err(|e| e.to_string())
}
