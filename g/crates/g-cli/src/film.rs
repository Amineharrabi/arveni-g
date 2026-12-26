//! From a checked film to pictures: build the world, let a look draw it, read it back.
use crate::encode::{self, shown, Unfinished};
use arveni::model::Film;
use g_core::{Form, Ink, Stage, State};
use g_render::{gpu::Gpu, look::LookInfo, page, text};
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::Path;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

/// A look may hold a pose for several frames, as hand-made animation does.
/// Every frame belongs to a pose and shows the moment that pose began.
#[derive(Clone, Copy)]
struct Clock { fps: f64, hold: u32, total: u32 }
impl Clock {
    fn new(film: &Film, look: &LookInfo) -> Clock { Clock { fps: film.fps as f64, hold: look.motion.hold.max(1), total: ((film.dur * film.fps as f64).round() as u32).max(1) } }
    fn poses(self) -> u32 { self.total.div_ceil(self.hold) }
    fn time(self, pose: u32) -> f64 { (pose * self.hold) as f64 / self.fps }
    /// How many frames show this pose. The last one may be cut short.
    fn frames(self, pose: u32) -> u32 { self.hold.min(self.total - pose * self.hold) }
    fn pose_at(self, t: f64) -> u32 { ((t * self.fps).round() as u32).min(self.total - 1) / self.hold }
}

/// Video needs even sides
fn size(film: &Film, scale: f64) -> Res<[u32; 2]> {
    let side = |n: u32| ((n as f64 * scale / 2.0).round() as u32 * 2).max(2);
    let s = film.size.map(side);
    if s.iter().any(|s| *s > 8192) { return Err(format!("{}x{} is more than a graphics card can draw. Each side can have 8192 pixels. Try a smaller --scale.", s[0], s[1])); }
    Ok(s)
}

fn folder(path: &Path) -> Res<()> { std::fs::create_dir_all(path).map_err(|e| format!("Can't make the folder {}: {e}", shown(path))) }
fn ms(since: Instant) -> u128 { since.elapsed().as_millis() }

pub fn still(film: Film, look: &LookInfo, times: &[f64], scale: f64, dir: &Path, name: &str) -> Res<()> {
    let (clock, [w, h], dur) = (Clock::new(&film, look), size(&film, scale)?, film.dur);
    if let Some(t) = times.iter().find(|t| **t > dur) { return Err(format!("There is nothing at {t}s. The film is {dur}s long.")); }
    folder(dir)?;
    let _turn = one_at_a_time()?;
    let start = Instant::now();
    let world = g_world::build(film, look.motion);
    println!("  world built in {}ms", ms(start));
    for n in world.notes() { println!("  {n}"); }
    let gpu = Gpu::open(w, h)?;
    let mut painter = look.start(&gpu, &world)?;
    gpu.check()?;
    for t in times {
        let (start, pose) = (Instant::now(), clock.pose_at(*t));
        painter.draw(&world.at(clock.time(pose)), pose)?;
        let pixels = gpu.read(painter.output())?;
        let path = dir.join(format!("{name}-{t:.2}.png"));
        encode::png(&path, [w, h], &pixels)?;
        println!("  {} drawn in {}ms", shown(&path), ms(start));
    }
    Ok(())
}

/// One picture for every time, on which all these looks stand next to each other with their names below.
/// Each look moves its creatures in its own way, so each gets a world of its own. One that fails leaves its place empty.
pub fn side_by_side(film: Film, looks: &[&LookInfo], times: &[f64], scale: Option<f64>, dir: &Path, name: &str) -> Res<()> {
    if let Some(t) = times.iter().find(|t| **t > film.dur) { return Err(format!("There is nothing at {t}s. The film is {}s long.", film.dur)); }
    // As close to the shape of a screen as it gets
    let (n, aspect) = (looks.len(), film.size[0] as f64 / film.size[1].max(1) as f64);
    let columns = (1..=n).min_by(|a, b| { let off = |c: usize| (c as f64 * aspect / n.div_ceil(c) as f64 / 1.8).ln().abs(); off(*a).total_cmp(&off(*b)) }).unwrap_or(1);
    let [w, h] = size(&film, scale.unwrap_or(1.0 / columns as f64))?;
    let (gap, band) = ((h / 45).max(4) as usize, (h / 13).max(18) as usize);
    let (w, h) = (w as usize, h as usize);
    let (wide, high) = (gap + columns * (w + gap), n.div_ceil(columns) * (h + band));
    folder(dir)?;
    let _turn = one_at_a_time()?;
    let gpu = Gpu::open(w as u32, h as u32)?;
    let mut sheets = vec![[246u8, 244, 240, 255].repeat(wide * high); times.len()];
    let mut failed = Vec::new();
    for (i, look) in looks.iter().enumerate() {
        let start = Instant::now();
        let (x, y) = (gap + i % columns * (w + gap), i / columns * (h + band));
        let mut draw = || -> Res<()> {
            let (clock, world) = (Clock::new(&film, look), g_world::build(film.clone(), look.motion));
            if i == 0 { for n in world.notes() { println!("  {n}"); } }
            let mut painter = look.start(&gpu, &world)?;
            gpu.check()?;
            for (t, sheet) in times.iter().zip(&mut sheets) {
                let pose = clock.pose_at(*t);
                painter.draw(&world.at(clock.time(pose)), pose)?;
                let pixels = gpu.read(painter.output())?;
                for (row, line) in pixels.chunks_exact(w * 4).enumerate() { let at = ((y + band / 4 + row) * wide + x) * 4; sheet[at..at + w * 4].copy_from_slice(line); }
            }
            Ok(())
        };
        match draw() { Ok(()) => println!("  {} drawn in {}ms", look.name, ms(start)), Err(e) => failed.push(format!("{} could not be drawn: {e}", look.name)) }
        for sheet in &mut sheets {
            let (size, base) = (band as f64 * 0.42, (y + h + band) as f64 - band as f64 * 0.28);
            let line = text::line(look.name, text::Voice::Heavy);
            for l in &line.letters { page::lay(&Ink { shape: Form::Letter { outline: l.glyph.outline.clone(), x: x as f64 + (line.width / 2.0 + l.x) * size, y: base, size }, color: [0.16, 0.15, 0.14], alpha: 1.0 }, sheet, wide, high, 1.0); }
        }
    }
    for (t, sheet) in times.iter().zip(&sheets) {
        let path = dir.join(format!("{name}-{t:.2}.png"));
        encode::png(&path, [wide as u32, high as u32], sheet)?;
        println!("  {} has {n} looks", shown(&path));
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("\n")) }
}

pub fn render(film: Film, look: &LookInfo, scale: f64, out: &Path, silent: bool) -> Res<()> {
    let (clock, size, fps, seed) = (Clock::new(&film, look), size(&film, scale)?, film.fps, film.seed);
    encode::find_ffmpeg()?;
    if let Some(dir) = out.parent() { folder(dir)?; }
    let _turn = one_at_a_time()?;
    let start = Instant::now();
    let setting = g_sound::Setting::from(&film);
    let world = g_world::build(film, look.motion);
    println!("  world built in {}ms", ms(start));
    for n in world.notes() { println!("  {n}"); }

    let picture = Unfinished::beside(out, "unfinished");
    let sound = std::thread::scope(|s| {
        // The sound needs no graphics card, so it is composed while the pictures are drawn
        let sound = (!silent).then(|| s.spawn(|| g_sound::compose_in(&world.timeline(), seed, setting)));
        let (send, frames) = sync_channel(4);
        let encoder = s.spawn({ let path = picture.path(); move || encode::picture(size, fps, clock.total, frames, path) });
        let drawn = draw(&world, look, size, clock, send);
        let encoded = encoder.join().unwrap_or_else(|_| Err("Encoding broke off.".into()));
        // The sound thread is joined either way, but a broken picture is the better thing to report
        let sound = sound.map(|t| t.join().map_err(|_| "Composing the sound broke off."));
        drawn.and(encoded).map(|_| sound)
    })?;

    let seconds = clock.total as f64 / clock.fps;
    match sound {
        None => picture.finish(out)?,
        Some(sound) => {
            let whole = Unfinished::beside(out, "unfinished-sound");
            let mixed = sound.map_err(String::from).and_then(|sound| encode::add_sound(picture.path(), &sound, seconds, whole.path()));
            if let Err(e) = mixed {
                // Don't throw away a long render because of its sound
                let kept = out.with_extension("silent.mp4");
                picture.finish(&kept)?;
                return Err(format!("{e} The film without sound is at {}", shown(&kept)));
            }
            whole.finish(out)?;
        }
    }
    println!("{} done in {:.1}s", shown(out), start.elapsed().as_secs_f64());
    Ok(())
}

/// Draw every pose in order and hand the pictures to the encoder.
/// Three things overlap: moments are worked out ahead, the card draws one, FFmpeg packs the ones before.
fn draw(world: &dyn Stage, look: &LookInfo, [w, h]: [u32; 2], clock: Clock, send: SyncSender<encode::Frames>) -> Res<()> {
    let gpu = Gpu::open(w, h)?;
    println!("  drawing on {}", gpu.name);
    let mut painter = look.start(&gpu, world)?;
    gpu.check()?;
    let helpers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 4).clamp(1, 4)) as u32;
    std::thread::scope(|s| {
        // Helper n works out poses n, n + helpers, and so on. Taking turns keeps them in order.
        let ahead: Vec<Receiver<State>> = (0..helpers).map(|n| {
            let (tx, rx) = sync_channel(1);
            s.spawn(move || for pose in (n..clock.poses()).step_by(helpers as usize) { if tx.send(world.at(clock.time(pose))).is_err() { break; } });
            rx
        }).collect();
        let (start, mut told, mut done) = (Instant::now(), Instant::now(), 0);
        for pose in 0..clock.poses() {
            let state = ahead[(pose % helpers) as usize].recv().map_err(|_| "The world engine broke off.")?;
            painter.draw(&state, pose)?;
            let frames = clock.frames(pose);
            // When the encoder is gone it has a reason, and that is the one to report
            if send.send((gpu.read(painter.output())?, frames)).is_err() { return Ok(()); }
            done += frames;
            if told.elapsed() > Duration::from_secs(5) || done == clock.total {
                told = Instant::now();
                println!("  {done}/{} frames, {:.1} per second", clock.total, done as f64 / start.elapsed().as_secs_f64());
            }
        }
        Ok(())
    })
}

/// Hold a local port while drawing, so two films never fight over the graphics card. arveni.py holds the same one.
/// The system frees the port even if a render crashes, which a lock file would not survive.
fn one_at_a_time() -> Res<TcpListener> {
    let mut waiting = false;
    loop {
        match TcpListener::bind(("127.0.0.1", 47811)) {
            Ok(turn) => return Ok(turn),
            // Windows says "permission denied" when the other side asked for the port exclusively
            Err(e) if matches!(e.kind(), ErrorKind::AddrInUse | ErrorKind::PermissionDenied) => {
                if !waiting { println!("  waiting for another render to finish"); }
                waiting = true;
                std::thread::sleep(Duration::from_secs(1));
            }
            Err(e) => return Err(format!("Can't take the port 47811, which keeps renders from overlapping: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_and_poses_add_up() {
        for (hold, total) in [(1, 10), (2, 9), (3, 10), (4, 4), (5, 3)] {
            let c = Clock { fps: 24.0, hold, total };
            assert_eq!((0..c.poses()).map(|p| c.frames(p)).sum::<u32>(), total);
            for p in 0..c.poses() { assert_eq!(c.pose_at(c.time(p)), p); assert!(c.frames(p) > 0); }
            assert!(c.pose_at(1e9) < c.poses());
        }
        // Held in twos, frames 6 and 7 both show 0.25s
        let c = Clock { fps: 24.0, hold: 2, total: 24 };
        assert_eq!((c.pose_at(6.0 / 24.0), c.pose_at(7.0 / 24.0), c.time(3)), (3, 3, 0.25));
    }

    #[test]
    fn sizes_are_even_and_possible() {
        let film = arveni::read("film \"X\" { size: 1921x1081 }\nplace p { oak: tree }\nshot a for 1s { }").unwrap();
        assert_eq!((size(&film, 1.0).unwrap(), size(&film, 0.5).unwrap()), ([1922, 1082], [960, 540]));
        assert!(size(&film, 4.0).is_ok() && size(&Film { size: [8000, 100], ..film }, 2.0).unwrap_err().contains("--scale"));
    }
}
