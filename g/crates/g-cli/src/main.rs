//! The `g` command. Everything it prints is meant to be read by a model as well as a person:
//! results on stdout, problems on stderr, one per line, and an exit code that says which it was.
mod args;
mod encode;
mod film;

use args::Args;
use g_render::look::LookInfo;
use std::{path::Path, process::ExitCode};

/// Every look G can draw in. A new look needs its line here and its crate in Cargo.toml, nothing else.
const LOOKS: &[&LookInfo] = &[
    &g_render::clay::LOOK,
    &g_look_gouache::LOOK,
    &g_look_vector::LOOK,
    &g_look_paper::LOOK,
    &g_look_shadow::LOOK,
    &g_look_ink::LOOK,
    &g_look_chalk::LOOK,
    &g_look_woodcut::LOOK,
    &g_look_stitch::LOOK,
];

const HELP: &str = "\
G plays films written in arveni.

  g check FILM                               is the script right? If not, every problem with its line
  g still FILM --look NAME --at 1.5,7        pictures of single moments, in film seconds
  g render FILM --look NAME                  the whole film with sound, as mp4
  g still FILM --look all --at 7             every look side by side on one picture, or some: --look paper,clay
  g looks                                    the ways a film can be drawn
  g words                                    the language on one page

  --scale 0.5     smaller and quicker (still, render)
  --out PLACE     a folder for stills, a file for a film. Without it they go to out/g
  --silent        no soundtrack (render)";

fn main() -> ExitCode {
    // A script can't cause a panic. If one happens, the author should know not to look there.
    match std::panic::catch_unwind(|| run(std::env::args().skip(1).collect())) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(message)) => { eprintln!("{message}"); ExitCode::FAILURE }
        Err(_) => { eprintln!("This is a mistake inside G, not in the script. The message above says where."); ExitCode::from(2) }
    }
}

fn run(words: Vec<String>) -> Result<(), String> {
    let Some((command, rest)) = words.split_first() else { println!("{HELP}"); return Ok(()) };
    match command.as_str() {
        "check" => {
            let a = Args::read(command, rest, &[])?;
            let film = read(a.film()?)?;
            let faults = layout(&film, a.film()?);
            if !faults.is_empty() { return Err(faults.join("\n")); }
            let shots = film.shots.len();
            println!("{} reads fine: \"{}\", {shots} shot{}, {}s at {} fps, {}x{}", a.film()?.display(), film.title, if shots == 1 { "" } else { "s" }, (film.dur * 1000.0).round() / 1000.0, film.fps, film.size[0], film.size[1]);
            for n in arveni::notes(&film) { println!("  {n}"); }
        }
        "still" => {
            let a = Args::read(command, rest, &["--look", "--at", "--scale", "--out"])?;
            let (looks, film) = (looks(&a)?, read(a.film()?)?);
            for f in layout(&film, a.film()?) { eprintln!("{f}"); }
            let dir = a.out.as_deref().unwrap_or(Path::new("out/g/stills"));
            match looks[..] {
                [look] => film::still(film, look, &a.at, a.scale.unwrap_or(1.0), dir, &name(a.film()?, look.name))?,
                _ => film::side_by_side(film, &looks, &a.at, a.scale, dir, &name(a.film()?, a.look.as_deref().unwrap_or("all").replace([',', ' '], "+").trim_matches('+')))?,
            }
        }
        "render" => {
            let a = Args::read(command, rest, &["--look", "--scale", "--out", "--silent"])?;
            let (look, film) = (look(&a)?, read(a.film()?)?);
            for f in layout(&film, a.film()?) { eprintln!("{f}"); }
            let file = format!("{}.mp4", name(a.film()?, look.name));
            let out = match a.out { None => Path::new("out/g").join(file), Some(p) if p.is_dir() => p.join(file), Some(p) if p.extension().is_none() => p.with_extension("mp4"), Some(p) => p };
            film::render(film, look, a.scale.unwrap_or(1.0), &out, a.silent)?;
        }
        "looks" => { Args::read(command, rest, &[])?; for l in LOOKS { println!("{:<10} {}", l.name, l.doc); } }
        "words" => { Args::read(command, rest, &[])?; print!("{}", arveni::guide::reference()); }
        "help" | "-h" | "--help" => println!("{HELP}"),
        "version" | "-V" | "--version" => println!("g {}, arveni {}", env!("CARGO_PKG_VERSION"), arveni::words::words().version),
        other => {
            let known = ["check", "still", "render", "looks", "words"];
            let hint = arveni::words::near(other, &known).map(|k| format!(" Did you mean \"g {k}\"?")).unwrap_or_default();
            return Err(format!("There is no command \"{other}\".{hint} g can do: {}. Run g help for more.", known.join(", ")));
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<arveni::model::Film, String> {
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("There is no file {}.", path.display()),
        _ => format!("Can't read {}: {e}", path.display()),
    })?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{} isn't a UTF-8 text file. Save it as UTF-8 and try again.", path.display()))?;
    arveni::read(&text).map_err(|problems| problems.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n"))
}

/// What is wrong with a page although every line of it can be read: text that doesn't fit, or that covers something. By line.
fn layout(film: &arveni::model::Film, path: &Path) -> Vec<String> {
    if film.place.page.is_none() { return vec![]; }
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let place = text.lines().position(|l| l.trim_start().starts_with("place ")).unwrap_or(0);
    let line = |name: &str| text.lines().enumerate().skip(place).find(|(_, l)| l.trim_start().strip_prefix(name).is_some_and(|r| r.trim_start().starts_with(':'))).map_or(0, |(i, _)| i + 1);
    let mut faults: Vec<(usize, String)> = g_world::build(film.clone(), LOOKS[0].motion).complaints().into_iter().map(|(name, what)| (line(&name), what)).collect();
    faults.sort_by_key(|f| f.0);
    faults.into_iter().map(|(line, what)| format!("line {line}: {what}")).collect()
}

fn look(a: &Args) -> Result<&'static LookInfo, String> { find(a.look.as_deref()) }
/// `--look all`, or several names with commas between them
fn looks(a: &Args) -> Result<Vec<&'static LookInfo>, String> {
    match a.look.as_deref() {
        Some("all") => Ok(LOOKS.to_vec()),
        Some(list) if list.contains(',') => list.split(',').map(str::trim).filter(|n| !n.is_empty()).map(|n| find(Some(n))).collect::<Result<Vec<_>, _>>().and_then(|l| if l.is_empty() { find(None).map(|l| vec![l]) } else { Ok(l) }),
        one => find(one).map(|l| vec![l]),
    }
}
fn find(wanted: Option<&str>) -> Result<&'static LookInfo, String> {
    let names: Vec<&str> = LOOKS.iter().map(|l| l.name).collect();
    let all = arveni::words::list(&names, "or");
    let Some(wanted) = wanted else { return Err(format!("Choose a look: --look {all}")) };
    LOOKS.iter().copied().find(|l| l.name == wanted).ok_or_else(|| {
        let hint = arveni::words::near(wanted, &names).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default();
        format!("There is no look \"{wanted}\".{hint} Looks: {all}. g looks describes them.")
    })
}

/// `the-hat-gouache`, the name of everything made from this film in this look
fn name(film: &Path, look: &str) -> String { format!("{}-{look}", film.file_stem().map_or("film".into(), |s| s.to_string_lossy())) }

#[cfg(test)]
mod tests {
    use super::*;
    fn names(look: &str) -> Result<Vec<&'static str>, String> { looks(&Args::read("still", &["--look".into(), look.into()], &["--look"]).unwrap()).map(|l| l.iter().map(|l| l.name).collect()) }

    #[test]
    fn looks_can_be_asked_for_one_by_one_in_a_row_or_all_at_once() {
        assert_eq!(names("clay").unwrap(), ["clay"]);
        assert_eq!(names("paper, clay,").unwrap(), ["paper", "clay"]);
        assert_eq!(names("all").unwrap().len(), LOOKS.len());
        assert!(names("paper,cley").unwrap_err().contains("\"clay\"") && names(",").is_err() && looks(&Args::read("still", &[], &[]).unwrap()).is_err());
    }
}
