//! What the sound step needs to know. All times are in film seconds.
use arveni::model::Act;

#[derive(Clone, Debug)]
pub struct Cue { pub t: f64, pub who: String, pub act: Act }

#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub dur: f64,
    /// Wind strength, sampled `rate` times per second
    pub rate: f64, pub wind: Vec<f64>,
    /// Start and length of each shot
    pub shots: Vec<(f64, f64)>,
    /// Everything the script asks for, in order
    pub cues: Vec<Cue>,
    /// Each time a foot lands, and the name of its owner
    pub steps: Vec<(f64, String)>,
    /// For each gift: when the script asks for it, and when it has arrived
    pub gifts: Vec<(f64, f64)>,
}
