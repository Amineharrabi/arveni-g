//! Films for the tests, built by hand so they don't depend on the reader.
#![allow(dead_code)]
use arveni::model::*;

pub fn event(t: f64, act: Act) -> Event { Event { t, who: "wind".into(), act } }
pub fn shot(start: f64, dur: f64, events: Vec<Event>) -> Shot {
    Shot { name: "shot".into(), start, dur, camera: Camera { frame: Frame::Wide, on: vec![], drifts_toward: None, past: None, still: false }, events, shows: None }
}
pub fn tree(name: &str, species: Species, age: f64) -> Thing { Thing { name: name.into(), kind: Kind::Tree { species, age }, at: None, mark: Mark::default() } }
pub fn sky(time: Time) -> Sky { Sky { time, low: matches!(time, Time::Dawn | Time::Dusk), moon: Moon::Full, clouds: Amount::Few, stars: Amount::Many, behind: false } }
pub fn film(seed: u32, sky: Sky, breeze: f64, things: Vec<Thing>, shots: Vec<Shot>) -> Film {
    let place = Place { name: "hill".into(), sky, sea: true, headlands: 3, land: Terrain::default(), fog: 0.0, long_grass: true, flowers: Amount::Some, breeze, things, page: None };
    Film { title: "Test".into(), size: [1920, 1080], fps: 24, seed, dur: shots.iter().map(|s| s.dur).sum(), place, makes: vec![], shots }
}
/// films/the-hat.arv, as far as the place is concerned
pub fn the_hat() -> Film {
    film(11, sky(Time::Dusk), 0.35, vec![tree("oak", Species::Oak, 60.0)], vec![
        shot(0.0, 5.5, vec![event(4.2, Act::Gust { power: 0.7, dur: 1.6 })]),
        shot(5.5, 5.0, vec![event(1.0, Act::Gust { power: 1.0, dur: 2.6 })]),
        shot(10.5, 7.5, vec![event(0.0, Act::Gust { power: 0.8, dur: 7.5 })]),
    ])
}
/// The films that ship with arveni, through the real reader
pub fn read(name: &str) -> Film {
    let path = format!("{}/../../../films/{name}.arv", env!("CARGO_MANIFEST_DIR"));
    arveni::read(&std::fs::read_to_string(path).unwrap()).unwrap()
}
