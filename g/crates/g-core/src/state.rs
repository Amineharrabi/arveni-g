//! What exists at one moment. The world fills this in, looks draw it.
use crate::{eyes::{EyeState, MouthState}, math::*, score::Timeline, surface::*};
use arveni::model::{Amount, Cover, Film, Frame, LandForm, Moon, Species, Time};

/// How the performance should feel. Looks choose this; the world obeys.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub stiffness: f64, pub damping: f64, pub exaggerate: f64,
    /// Hold each pose for this many frames, as hand-made animation does
    pub hold: u32,
}
impl Default for Motion { fn default() -> Self { Motion { stiffness: 170.0, damping: 12.0, exaggerate: 1.0, hold: 1 } } }

/// Colors a character brings with it. Index 0 in `World::tints` is empty: the look decides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tint { pub skin: Option<V3>, pub felt: Option<V3>, pub band: Option<V3>, /** of anything built: wood, metal, cloth and so on */ pub paint: Option<V3>, /** the field of eyes and whatever is light in a face, and what is dark or drawn in it */ pub eye: Option<V3>, pub mark: Option<V3> }

#[derive(Clone, Debug)]
pub struct Cloud { pub az: f64, pub el: f64, pub w: f64, pub h: f64, pub seed: f64 }
#[derive(Clone, Debug)]
pub struct Star { pub az: f64, pub el: f64, pub size: f64, pub seed: f64 }
#[derive(Clone, Debug)]
pub struct Headland { pub dist: f64, pub index: usize, pub ridge: Vec<V3> }
/// The sea below the hill. Other grounds lie lower or higher: ask [`Stage::level`].
pub const SEA_LEVEL: f64 = -14.0;

/// Azimuth is measured from -z, positive to the right. Elevation is up from the horizon. Radians.
#[derive(Clone, Debug)]
pub struct SkyState {
    pub time: Time,
    /// Toward the sun, or the moon at night
    pub light: V3,
    /// Where form reads from. Cheated toward the viewer, as painters do.
    pub key: V3,
    pub moon: Moon,
    pub cloudiness: Amount,
    pub clouds: Vec<Cloud>,
    pub stars: Vec<Star>,
    /// The sun or moon stands behind whoever we look at: dark shapes with one hot edge, in front of the lightest part of the picture
    pub behind: bool,
}

/// How much of something `dist` meters away is hidden, 0 to 1. `amount` is the film's `place.fog`, `clear` is [`State::clear`].
/// It sets in softly, or thick fog would draw a circle around us on level ground. The same formula is in WGSL, in g-render's shade.rs.
pub fn fog(amount: f64, clear: f64, dist: f64) -> f64 {
    let deep = (dist - clear).max(0.0);
    if amount <= 0.0 { 0.0 } else { 1.0 - (-0.02 * (2.3 * amount).exp() * deep * deep / (deep + 0.4 * clear).max(1e-6)).exp() }
}

/// Small waves that wind left on sand and snow. Nothing stands higher or lower for them: looks only tilt the light, or draw or cut along them.
#[derive(Clone, Copy, Debug)]
pub struct Ripples { /** level, of length 1, from one crest to the next */ pub across: V3, /** meters from crest to crest */ pub long: f64, /** how far they tilt the ground at most, as a slope */ pub tilt: f64 }
impl Ripples {
    /// Where a point lies, in waves: crests are at whole numbers. A line along which this is constant is one ripple.
    /// On sand they wander a little and never meet, on snow, where they are longer, some join. The same formula is in WGSL, in g-render's shade.rs.
    pub fn phase(&self, x: f64, z: f64) -> f64 {
        (self.across[0] * x + self.across[2] * z) / self.long + 0.9 * (0.55 * x + 1.3 * z).sin() + 0.5 * (1.9 * x - 0.7 * z + 2.0).sin()
    }
    /// How strong they are for somebody that far away. Further off they are too fine to be drawn.
    pub fn strength(&self, dist: f64) -> f64 { 1.0 - smooth(4.0, 12.0, dist) }
}

/// Leaves of a tree in its rest pose
#[derive(Clone, Copy, Debug)]
pub struct Leaf { pub p: V3, pub n: V3, pub node: u32, pub lobe: u32, pub size: f64, pub seed: f64, /** 0 at the crown's edge, 1 deep inside */ pub depth: f64 }
/// One leafy mass of the crown
#[derive(Clone, Copy, Debug)]
pub struct Lobe { pub c: V3, pub r: f64, pub index: usize, pub node: u32 }

/// A grown tree. Node 0 is under the ground; `parent[0]` is `u32::MAX`.
#[derive(Clone, Debug)]
pub struct Tree {
    pub species: Species,
    pub base: V3, pub height: f64, pub trunk_h: f64, pub trunk_r: f64, pub spread: f64,
    pub pos: Vec<V3>, pub parent: Vec<u32>, pub radius: Vec<f64>, pub load: Vec<f64>, pub reach: Vec<f64>, pub flex: Vec<f64>,
    pub leaves: Vec<Leaf>, pub lobes: Vec<Lobe>, pub crown: V3,
}
/// The same tree bent by the wind right now
#[derive(Clone, Debug)]
pub struct TreePose { pub nodes: Vec<V3>, pub leaves: Vec<V3>, pub lobes: Vec<Lobe>, /** wind pressure per lobe */ pub lobe_wind: Vec<f64> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body { /** stands on arms */ Armed, Made, /** put together from hard parts */ Built }

/// A living thing, posed
#[derive(Clone, Debug)]
pub struct Actor {
    pub name: String, pub body: Body, pub tint: u8,
    pub patches: Vec<Patch>, pub discs: Vec<Disc>, pub eyes: Vec<EyeState>, pub mouths: Vec<MouthState>,
    /// Ends of its limbs
    pub tips: Vec<V3>,
    /// On the ground under it, the middle of its body, and the top of its head
    pub root: V3, pub middle: V3, pub top: V3,
    /// Its own axes: up, forward, right
    pub up: V3, pub fwd: V3, pub side: V3,
    /// Roughly how big it is; 1 is a one meter creature
    pub scale: f64,
    /// 0 open, 1 closed, and how much it smiles
    pub lid: f64, pub smile: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropMode { Worn, Air, Held }
#[derive(Clone, Debug)]
pub struct Prop { pub name: String, pub tint: u8, pub patches: Vec<Patch>, pub p: V3, pub up: V3, pub scale: f64, pub mode: PropMode, /** index into `State::actors` */ pub owner: Option<usize> }

#[derive(Clone, Copy, Debug)]
pub struct LooseLeaf { pub p: V3, pub spin: f64, pub tilt: f64, pub size: f64, pub fade: f64, pub seed: i64 }

/// One letter: offsets are in letter heights
#[derive(Clone, Copy, Debug)]
pub struct Letter { pub ch: char, pub alpha: f64, pub dx: f64, pub dy: f64, pub rot: f64 }
#[derive(Clone, Debug)]
pub struct Title { pub text: String, pub letters: Vec<Letter>, /** the shot's opening camera */ pub cam: Cam, pub depth: f64, /** in half screens */ pub height: f64, pub middle: [f64; 2] }
impl Title {
    /// World position of a point given in letter heights from the title's center
    pub fn place(&self, x: f64, y: f64) -> V3 {
        self.cam.unproject(self.middle[0] + x * self.height / self.cam.aspect, self.middle[1] + y * self.height, self.depth)
    }
}

/// A flat shape in one color. Lengths are pixels of the film, y goes down.
#[derive(Clone, Debug)]
pub struct Ink { pub shape: Form, pub color: V3, pub alpha: f64 }
#[derive(Clone, Debug)]
pub enum Form {
    /// The outline is in ems with y up, and (x, y) is where its pen starts on the baseline
    Letter { outline: std::sync::Arc<Vec<Vec<[f64; 2]>>>, x: f64, y: f64, size: f64 },
    /// left, top, right, bottom
    Box { at: [f64; 4], round: f64 },
}
/// A flat page at one moment. A look only has to draw the actors, over nothing but `color`: letters and lines are put on top of its picture.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub color: V3,
    /// What a look draws over is not always what will be there: G asks it for every moment twice, over white and over black, and then lets the page shine through.
    /// This is the color that people will see behind the actor in focus. Choose inks by it, so that black ones don't vanish on a dark page, and never draw it.
    pub real: V3,
    /// Behind the actors, and in front of them
    pub under: Vec<Ink>, pub over: Vec<Ink>,
    /// How much of each actor is there, and the part of the page that is its own
    pub shown: Vec<([f64; 4], f64)>,
}

#[derive(Clone, Debug)]
pub struct State {
    pub t: f64,
    /// Seconds into the current shot
    pub tau: f64,
    pub shot: usize, pub frame: Frame,
    pub cam: Cam,
    pub actors: Vec<Actor>, pub props: Vec<Prop>, pub trees: Vec<TreePose>,
    pub loose: Vec<LooseLeaf>, pub title: Option<Title>,
    /// Index of the actor the camera cares about most
    pub focus: usize,
    /// Wind strength right now, 0 to 1
    pub gust: f64,
    /// Up to this many meters from the camera there is no fog, so whoever a shot is about is always clear. See [`fog`].
    pub clear: f64,
    /// Set if the film is on a flat page. Then there is no sky, no ground and no tree to draw.
    pub page: Option<Sheet>,
}

/// The parts of the world that looks may ask about at any time
pub trait Stage: Sync {
    fn film(&self) -> &Film;
    fn sky(&self) -> &SkyState;
    fn trees(&self) -> &[Tree];
    fn headlands(&self) -> &[Headland];
    fn hill(&self) -> &Patch;
    /// Color sets characters bring along. Entry 0 is empty.
    fn tints(&self) -> &[Tint];
    /// The one color of a place that is nothing else. Then there is no sky, no ground and nothing far away to draw,
    /// only the shadows close under bodies.
    fn plain(&self) -> Option<V3> { let l = &self.film().place.land; (l.form == LandForm::Nothing).then(|| l.color.as_ref().map_or([0.953, 0.918, 0.847], |c| c.rgb)) }
    /// What lies on the ground
    fn cover(&self) -> Cover { self.film().place.land.of }
    /// How high the plain is that reaches the horizon: the sea or the valley far below the hill, or the ground itself where it is level
    fn level(&self) -> f64 { match self.film().place.land.form { LandForm::Hill => SEA_LEVEL, LandForm::Dunes => -6.0, LandForm::Flat | LandForm::Nothing => 0.0 } }
    /// Water lies beyond this z, if there is any. Around a hill there is nothing but water.
    /// The same line is in WGSL, in g-render's shade.rs.
    fn shore(&self, x: f64) -> Option<f64> {
        let place = &self.film().place;
        place.sea.then(|| if place.land.form == LandForm::Hill { f64::INFINITY } else { -40.0 + 3.0 * (x * 0.045).sin() + 1.2 * (x * 0.13 + 2.0).sin() })
    }
    fn height(&self, x: f64, z: f64) -> f64;
    /// How high grass stands here, 0 to 1. Where it is 0 nothing grows, neither blades nor flowers.
    /// The hill is covered. On a plain grass grows lower, in patches: an even lawn from front to back would be one flat color.
    fn grows(&self, x: f64, z: f64) -> f64 {
        let place = &self.film().place;
        match place.land.form {
            _ if place.land.of != Cover::Grass || place.page.is_some() => 0.0,
            LandForm::Hill => 1.0,
            // It always stands around trunks, where nobody walks
            LandForm::Flat => self.trees().iter().map(|t| 0.5 * smooth(1.0 + 4.0 * t.trunk_r, 0.3 + 2.0 * t.trunk_r, (x - t.base[0]).hypot(z - t.base[2])))
                .fold(0.5 * smooth(0.02, 0.2, fbm(x * 0.3 + self.film().seed as f64 * 13.7, z * 0.3, 8.0)), f64::max),
            LandForm::Dunes | LandForm::Nothing => 0.0,
        }
    }
    /// Where the ground is dark by itself, 0 to 1. A plain has no slopes to turn away from the light, so dark and light ground take
    /// turns on it, or it would be one flat color. On dunes the steep sides are dark, wherever the light comes from.
    /// The same formula is in WGSL, in g-render's shade.rs.
    fn dark(&self, x: f64, z: f64) -> f64 {
        match self.film().place.land.form {
            LandForm::Dunes => smooth(0.97, 0.85, self.ground_normal(x, z)[1]),
            LandForm::Flat => {
                let z = z + 1.9 * (x * 0.11 + 1.0).sin() + 0.8 * (x * 0.29 + 4.0).sin();
                smooth(-6.5, -8.0, z) - smooth(-25.0, -30.0, z) + smooth(-58.0, -70.0, z) - smooth(-130.0, -190.0, z)
            }
            LandForm::Hill | LandForm::Nothing => 0.0,
        }
    }
    /// The waves in sand or snow, if there are any. Their crests run the way the edges of dunes do.
    fn ripples(&self) -> Option<Ripples> {
        let land = &self.film().place.land;
        let soft = match land.of { _ if land.form == LandForm::Nothing => return None, Cover::Grass => return None, Cover::Sand => 0.0, Cover::Snow => 1.0 };
        Some(Ripples { across: norm([0.94, 0.0, -0.34]), long: mix(0.16, 0.42, soft), tilt: mix(0.18, 0.1, soft) })
    }
    /// Toward the light, as far as shadows go. On level ground a low sun would throw them out of the picture, so there
    /// it stands high enough for shadows ten times as long as what throws them, and four times if they fall toward us.
    fn shadows(&self) -> V3 {
        let (sky, form) = (self.sky(), self.film().place.land.form);
        let l = sky.light;
        let longest: f64 = if sky.behind { 4.0 } else if form == LandForm::Hill { return l } else { 10.0 };
        let (now, least) = (clamp(l[1], -1.0, 1.0).asin(), (1.0 / longest).atan());
        if now >= least { return l; }
        let way = norm([l[0], 0.0, l[2]]);
        add(mul(way, least.cos()), [0.0, least.sin(), 0.0])
    }
    fn ground_normal(&self, x: f64, z: f64) -> V3;
    fn wind_dir(&self) -> V3;
    fn wind_at(&self, p: V3, t: f64) -> f64;
    /// Cameras along a shot, so looks can put detail where it will be seen
    fn cams(&self, shot: usize) -> &[Cam];
    /// Ground points spread the way those cameras see them. Each entry is x, z and three random numbers.
    fn scatter(&self, shot: usize, n: usize, seed: i64, near: f64, far: f64) -> Vec<[f64; 5]>;
    /// Grass lies down where bodies are: 1 standing, near 0 flattened
    fn trample(&self, state: &State, x: f64, z: f64) -> f64;
    fn at(&self, t: f64) -> State;
    fn timeline(&self) -> Timeline;
}
