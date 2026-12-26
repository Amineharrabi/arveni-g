//! The words after a command
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Args { film: Option<PathBuf>, pub look: Option<String>, pub at: Vec<f64>, /** 1 unless the author says otherwise */ pub scale: Option<f64>, pub out: Option<PathBuf>, pub silent: bool, command: String }

impl Args {
    /// `takes` are the options this command knows
    pub fn read(command: &str, words: &[String], takes: &[&str]) -> Result<Args, String> {
        let mut a = Args { film: None, look: None, at: vec![0.0], scale: None, out: None, silent: false, command: command.into() };
        let mut words = words.iter();
        while let Some(word) = words.next() {
            if !word.starts_with('-') {
                if ["looks", "words"].contains(&command) { return Err(format!("g {command} stands alone, but here is \"{word}\".")); }
                if let Some(first) = &a.film { return Err(format!("g {command} takes one film, but here are two: {} and {word}", first.display())); }
                a.film = Some(word.into());
                continue;
            }
            // "--look=clay" means the same as "--look clay"
            let (key, inline) = match word.split_once('=') { Some((k, v)) => (k, Some(v.to_string())), None => (word.as_str(), None) };
            if !takes.contains(&key) {
                let hint = arveni::words::near(key, takes).map(|k| format!(" Did you mean {k}?")).unwrap_or_default();
                return Err(format!("g {command} doesn't know {key}.{hint} {}", if takes.is_empty() { "It has no options.".into() } else { format!("It knows {}.", takes.join(", ")) }));
            }
            if key == "--silent" { a.silent = true; continue; }
            let value = inline.or_else(|| words.next().cloned()).ok_or_else(|| format!("{key} needs a value after it."))?;
            match key {
                "--look" => a.look = Some(value),
                "--out" => a.out = Some(value.into()),
                "--scale" => a.scale = Some(value.parse().ok().filter(|s| (0.05..=4.0).contains(s)).ok_or_else(|| format!("--scale is a number between 0.05 and 4, not \"{value}\". 0.5 is half size."))?),
                _ => a.at = value.split(',').map(|t| t.trim().trim_end_matches('s').parse().ok().filter(|t: &f64| t.is_finite() && *t >= 0.0)).collect::<Option<_>>().ok_or_else(|| format!("--at takes seconds separated by commas, such as --at 1.5,7, not \"{value}\"."))?,
            }
        }
        Ok(a)
    }
    pub fn film(&self) -> Result<&Path, String> { self.film.as_deref().ok_or_else(|| format!("Which film? For example: g {} films/the-hat.arv", self.command)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(words: &str) -> Result<Args, String> { Args::read("still", &words.split(' ').map(String::from).collect::<Vec<_>>(), &["--look", "--at", "--scale", "--out", "--silent"]) }

    #[test]
    fn options_come_in_any_order() {
        let a = read("--look clay a.arv --at 1.5,7s --scale=0.5").unwrap();
        assert_eq!((a.film().unwrap(), a.look.as_deref(), &a.at, a.scale, a.silent), (Path::new("a.arv"), Some("clay"), &vec![1.5, 7.0], Some(0.5), false));
        assert!(read("a.arv --silent").unwrap().silent);
    }
    #[test]
    fn mistakes_are_explained() {
        for (words, says) in [("a.arv --lok clay", "--look"), ("a.arv --at x", "--at 1.5,7"), ("a.arv --at -1", "seconds"), ("a.arv --scale 9", "between"), ("a.arv --scale nan", "between"), ("a.arv --look", "value"), ("a.arv b.arv", "one film")] {
            let e = read(words).unwrap_err();
            assert!(e.contains(says), "{words}: {e}");
        }
        assert!(read("--at 1").unwrap().film().unwrap_err().contains("Which film?"));
    }
}
