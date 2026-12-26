//! Pictures and sound to an mp4, with FFmpeg doing the work
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Receiver;

type Res<T> = Result<T, String>;

const GET_FFMPEG: &str = "G needs FFmpeg to write films, and there is none on the PATH. Get it with one of these, then open a new terminal:
  Windows   winget install Gyan.FFmpeg
  macOS     brew install ffmpeg
  Linux     sudo apt install ffmpeg
  or from   https://ffmpeg.org/download.html";

/// One kind of slash, so a path from a message works in any terminal
pub fn shown(path: &Path) -> String { let p = path.display().to_string(); if cfg!(windows) { p.replace('\\', "/") } else { p } }

/// Look through the PATH ourselves. One stray quote in it, which Windows installers do leave behind,
/// makes the system's own search blind to every folder after it.
fn program(name: &str) -> Option<PathBuf> { search(&std::env::var_os("PATH")?, &format!("{name}{}", std::env::consts::EXE_SUFFIX)) }
fn search(path: &std::ffi::OsStr, file: &str) -> Option<PathBuf> {
    let folders: Vec<PathBuf> = if cfg!(windows) { path.to_string_lossy().split(';').map(|p| p.replace('"', "").trim().into()).collect() } else { std::env::split_paths(path).collect() };
    folders.into_iter().filter(|f| !f.as_os_str().is_empty()).map(|f| f.join(file)).find(|f| f.is_file())
}

/// Better to find out before an hour of drawing than after
pub fn find_ffmpeg() -> Res<PathBuf> {
    let path = program("ffmpeg").ok_or(GET_FFMPEG)?;
    match Command::new(&path).arg("-version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(s) if s.success() => Ok(path),
        Ok(s) => Err(format!("The FFmpeg at {} doesn't work ({s}). Try running: ffmpeg -version", shown(&path))),
        Err(e) => Err(format!("Can't start the FFmpeg at {}: {e}", shown(&path))),
    }
}

/// A file that isn't finished. It goes away unless [`Unfinished::finish`] gives it its real name.
pub struct Unfinished(PathBuf);
impl Unfinished {
    /// `film.mp4` is `film.unfinished.mp4` until it is done
    pub fn beside(out: &Path, what: &str) -> Unfinished {
        let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
        Unfinished(out.with_file_name(format!("{}.{what}.{}", part(out.file_stem()), part(out.extension()))))
    }
    pub fn path(&self) -> &Path { &self.0 }
    pub fn finish(self, out: &Path) -> Res<()> {
        let done = std::fs::rename(&self.0, out).map_err(|e| format!("The film is finished, but it can't be put at {}: {e}. Is that file open somewhere? The film is waiting at {}", shown(out), shown(&self.0)));
        std::mem::forget(self); // it has its real name now, or the message says where it is
        done
    }
}
impl Drop for Unfinished { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

/// FFmpeg with its input open. It dies with us, so an error never leaves one behind.
struct Encoder { child: Child, input: Option<ChildStdin> }
impl Encoder {
    fn start(args: &[&str], out: &Path) -> Res<Encoder> {
        let mut child = Command::new(program("ffmpeg").ok_or(GET_FFMPEG)?).args(["-y", "-v", "error"]).args(args).arg(out).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().map_err(|e| format!("Can't start FFmpeg: {e}"))?;
        let input = child.stdin.take();
        Ok(Encoder { child, input })
    }
    /// False when FFmpeg stopped listening. [`Encoder::finish`] says why.
    fn write(&mut self, bytes: &[u8]) -> bool { self.input.as_mut().is_some_and(|i| i.write_all(bytes).is_ok()) }
    fn finish(mut self) -> Res<()> {
        self.input = None; // no more to come
        match self.child.wait() {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("FFmpeg gave up ({s}). If it said why, that is above.")),
            Err(e) => Err(format!("Lost track of FFmpeg: {e}")),
        }
    }
}
impl Drop for Encoder { fn drop(&mut self) { self.input = None; if !matches!(self.child.try_wait(), Ok(Some(_))) { let _ = self.child.kill(); let _ = self.child.wait(); } } }

/// A picture as RGBA bytes, and how many frames it stays
pub type Frames = (Vec<u8>, u32);

/// Encode pictures as they arrive. `total` is how many frames there must be: anything less isn't a film.
pub fn picture([w, h]: [u32; 2], fps: u32, total: u32, frames: Receiver<Frames>, out: &Path) -> Res<()> {
    let (size, fps) = (format!("{w}x{h}"), fps.to_string());
    let mut ffmpeg = Encoder::start(&[
        "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &fps, "-i", "-",
        "-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
        "-c:v", "libx264", "-preset", "slow", "-crf", "15",
        "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart",
    ], out)?;
    let mut seen = 0;
    for (pixels, times) in frames {
        for _ in 0..times { if !ffmpeg.write(&pixels) { return Err(ffmpeg.finish().err().unwrap_or("FFmpeg stopped taking pictures.".into())); } }
        seen += times;
    }
    if seen < total { return Err(format!("Only {seen} of {total} frames were drawn.")); }
    ffmpeg.finish()
}

/// Lay sound under a finished picture, without touching the picture
pub fn add_sound(picture: &Path, [left, right]: &[Vec<f32>; 2], seconds: f64, out: &Path) -> Res<()> {
    // Exactly as long as the picture, so neither one gets cut to fit the other
    let n = (seconds * g_sound::RATE as f64).round() as usize;
    let mut bytes = Vec::with_capacity(n * 8);
    for i in 0..n { for side in [left, right] { bytes.extend_from_slice(&side.get(i).copied().unwrap_or(0.0).to_le_bytes()); } }
    let rate = g_sound::RATE.to_string();
    let picture = picture.to_string_lossy();
    let mut ffmpeg = Encoder::start(&["-i", &picture, "-f", "f32le", "-ar", &rate, "-ac", "2", "-i", "-", "-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac", "-b:a", "224k", "-movflags", "+faststart"], out)?;
    ffmpeg.write(&bytes);
    ffmpeg.finish()
}

pub fn png(path: &Path, [w, h]: [u32; 2], rgba: &[u8]) -> Res<()> {
    let file = std::fs::File::create(path).map_err(|e| format!("Can't write {}: {e}", shown(path)))?;
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    png.set_color(png::ColorType::Rgb);
    let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
    png.write_header().and_then(|mut f| { f.write_image_data(&rgb)?; f.finish() }).map_err(|e| format!("Can't write {}: {e}", shown(path)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("g-cli-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn files(d: &Path) -> Vec<String> { let mut f: Vec<_> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); f.sort(); f }
    fn probe(path: &Path, what: &str) -> String {
        let out = Command::new(program("ffprobe").expect("these tests need FFmpeg and ffprobe")).args(["-v", "error", "-count_frames", "-show_entries", what, "-of", "default=nk=1:nw=1"]).arg(path).output().unwrap();
        String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>().join(" ")
    }
    /// A flat gray that gets lighter from frame to frame
    fn gray(size: [u32; 2], v: u8) -> Vec<u8> { [v, v, v, 255].repeat((size[0] * size[1]) as usize) }

    #[test]
    fn a_stray_quote_in_the_path_hides_nothing() {
        let d = dir("path");
        std::fs::write(d.join("tool.exe"), "").unwrap();
        let here = d.display().to_string();
        let sep = if cfg!(windows) { ";" } else { ":" };
        assert_eq!(search(["/nowhere", &here].join(sep).as_ref(), "tool.exe"), Some(d.join("tool.exe")));
        if cfg!(windows) { for path in [format!("C:\\gone\\bin\";{here}"), format!(";;\"{here}\"")] { assert_eq!(search(path.as_ref(), "tool.exe"), Some(d.join("tool.exe")), "{path}"); } }
        assert_eq!(search("/nowhere".as_ref(), "tool.exe"), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_film_has_every_frame_and_all_of_its_sound() {
        let (d, size) = (dir("whole"), [64, 36]);
        // Lengths that don't fall on whole seconds or sound packets
        for (fps, total) in [(24, 60), (30, 31), (12, 5)] {
            let out = d.join("film.mp4");
            let (picture_file, whole) = (Unfinished::beside(&out, "unfinished"), Unfinished::beside(&out, "unfinished-sound"));
            assert_eq!(picture_file.path().file_name().unwrap(), "film.unfinished.mp4");
            let (send, frames) = sync_channel(2);
            std::thread::scope(|s| {
                let e = s.spawn(|| picture(size, fps, total, frames, picture_file.path()));
                let mut left = total;
                while left > 0 { let n = left.min(2); send.send((gray(size, (40 + (total - left) * 3) as u8), n)).unwrap(); left -= n; }
                drop(send);
                e.join().unwrap().unwrap();
            });
            let seconds = total as f64 / fps as f64;
            let n = (seconds * 48000.0) as usize;
            let tone: Vec<f32> = (0..n).map(|i| (i as f32 * 0.05).sin() * 0.4).collect();
            add_sound(picture_file.path(), &[tone.clone(), tone], seconds, whole.path()).unwrap();
            whole.finish(&out).unwrap();
            drop(picture_file);
            assert_eq!(files(&d), ["film.mp4"], "nothing else stays behind");
            let video = probe(&out, "stream=nb_read_frames,codec_name,color_space");
            assert_eq!(video, format!("h264 bt709 {total} aac {}", video.split(' ').next_back().unwrap()));
            let length: f64 = probe(&out, "format=duration").parse().unwrap();
            assert!((length - seconds).abs() < 0.03, "{length} instead of {seconds}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_broken_render_leaves_nothing() {
        let d = dir("broken");
        let out = d.join("film.mp4");
        std::fs::write(&out, "an older film").unwrap();
        let file = Unfinished::beside(&out, "unfinished");
        let (send, frames) = sync_channel(4);
        send.send((gray([64, 36], 90), 3)).unwrap();
        drop(send); // the renderer died after three of ten frames
        let e = picture([64, 36], 24, 10, frames, file.path()).unwrap_err();
        assert!(e.contains("3 of 10"), "{e}");
        drop(file);
        assert_eq!(files(&d), ["film.mp4"]);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "an older film");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn stills_come_back_exactly() {
        let d = dir("png");
        let path = d.join("a.png");
        let rgba: Vec<u8> = (0..6 * 4 * 4).map(|i| (i * 7) as u8).collect();
        png(&path, [6, 4], &rgba).unwrap();
        let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap())).read_info().unwrap();
        let mut back = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut back).unwrap();
        assert_eq!(back, rgba.chunks(4).flat_map(|p| &p[..3]).copied().collect::<Vec<_>>());
        let _ = std::fs::remove_dir_all(d);
    }
}
