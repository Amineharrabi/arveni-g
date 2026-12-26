//! What a script means once it has been read and checked.
//! Any engine that understands these types can render arveni.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Film {
    pub title: String,
    pub size: [u32; 2],
    pub fps: u32,
    pub seed: u32,
    /// Seconds, the sum of all shots
    pub dur: f64,
    pub place: Place,
    pub makes: Vec<Make>,
    pub shots: Vec<Shot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Time { Dawn, Day, Dusk, Night }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Amount { None, Few, Some, Many }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Moon { Crescent, Full }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sky {
    pub time: Time,
    /// Sun close to the horizon. Ignored at night.
    pub low: bool,
    pub moon: Moon,
    pub clouds: Amount,
    pub stars: Amount,
    /// The sun or the moon stands low behind whoever is in front of the camera
    #[serde(default, skip_serializing_if = "empty")] pub behind: bool,
}

/// The shape of the ground
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LandForm { #[default] Hill, Flat, Dunes, /** no ground, no sky, no horizon */ Nothing }
/// What lies on it
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cover { #[default] Grass, Sand, Snow }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Terrain {
    pub form: LandForm, pub of: Cover,
    /// Where there is nothing, everything has this color
    #[serde(default, skip_serializing_if = "empty")] pub color: Option<Color>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub sky: Sky,
    #[serde(default, skip_serializing_if = "empty")] pub land: Terrain,
    /// 0 is clear air, 1 the thickest fog
    #[serde(default, skip_serializing_if = "empty")] pub fog: f64,
    pub sea: bool,
    pub headlands: u32,
    pub long_grass: bool,
    pub flowers: Amount,
    /// Steady wind, 0 to 1
    pub breeze: f64,
    /// A flat page instead of a landscape
    #[serde(default, skip_serializing_if = "empty")] pub page: Option<Page>,
    pub things: Vec<Thing>,
}

/// Lengths on a page are pixels of the film. The columns are equally wide and reach from margin to margin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page { pub color: Color, pub margin: f64, pub columns: u32, pub gap: f64 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weight { Light, Regular, Medium, Bold, Black }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Font { Sans, Serif, Mono }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align { Left, Middle, Right }

/// Where something is on a page, from left to right. A gap of `None` is up to the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "at")]
pub enum Across { Left, Right, Middle, LeftHalf, RightHalf, Columns { from: u32, to: u32 }, MiddleOf { thing: String }, RightOf { thing: String, gap: Option<f64> }, LeftOf { thing: String, gap: Option<f64> } }
/// And from top to bottom. Text is measured from the top of its tallest letter in the first line to the baseline of the last.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "at")]
pub enum Down { Top, Bottom, Middle, TopHalf, BottomHalf, MiddleOf { thing: String }, Baseline { thing: String }, Under { thing: String, gap: Option<f64> }, Above { thing: String, gap: Option<f64> } }
impl Across { pub fn thing(&self) -> Option<&str> { match self { Across::MiddleOf { thing } | Across::RightOf { thing, .. } | Across::LeftOf { thing, .. } => Some(thing), _ => None } } }
impl Down { pub fn thing(&self) -> Option<&str> { match self { Down::MiddleOf { thing } | Down::Baseline { thing } | Down::Under { thing, .. } | Down::Above { thing, .. } => Some(thing), _ => None } } }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mark { pub across: Option<Across>, pub down: Option<Down> }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Species { Oak, Pine, Birch }

/// A named color, already resolved to sRGB 0..1
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Color { pub name: String, pub rgb: [f64; 3] }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum Kind {
    Tree { species: Species, age: f64 },
    /// From a `make` block, of the script or of the library. With settings that differ from its own, they are part of the name.
    Made { make: String },
    /// Only on a page. " / " starts a new line, and what is between two stars is heavier.
    Text { text: String, size: f64, weight: Weight, line: f64, spacing: f64, font: Font, align: Option<Align>, color: Option<Color> },
    Rule { thick: f64, color: Option<Color> },
    /// `wide` 0: as wide as its columns
    Panel { wide: f64, tall: f64, round: f64, color: Option<Color> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How { On, Under, Beside, LeftOf, RightOf, Behind, InFrontOf, FarLeftOf, FarRightOf }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    pub name: String,
    #[serde(flatten)]
    pub kind: Kind,
    /// Where it stands. The target is another thing or a spot such as "crest".
    pub at: Option<(How, String)>,
    /// Where it is on a page
    #[serde(default, skip_serializing_if = "empty")] pub mark: Mark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Moves { Glides, Hops, /** light enough for the wind */ Tumbles }

/// What a script doesn't use stays out of its model
fn empty<T: Default + PartialEq>(v: &T) -> bool { *v == T::default() }

/// A creature or a thing described in the script itself. Lengths are in meters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Make {
    pub name: String,
    pub moves: Moves,
    pub size: f64,
    pub parts: Vec<Part>,
    /// It has hard parts or joints, so it is put together like a machine and not grown like a body.
    /// Then `Part::spot`, `copies`, `facing` and `lean` say where its parts are, and `Part::on` is empty.
    #[serde(default, skip_serializing_if = "empty")] pub built: bool,
    #[serde(default, skip_serializing_if = "empty")] pub joints: Vec<Joint>,
    #[serde(default, skip_serializing_if = "empty")] pub drives: Vec<Drive>,
}

/// What a part is made of. Looks decide what that looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Matter { Plain, Wood, Metal, Cloth, Glass, Stone, Felt, Skin, Light }

/// A direction as the thing itself has it: front is where it goes, left is its own left
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir { Top, Bottom, Front, Back, Left, Right, Middle }

/// A spot on a part: `top of post`, or its middle. A part of a part is written `front/hub`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct End { pub part: String, pub side: Dir }

/// Where a part is. A part may have several, which together fix its place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "how")]
pub enum Spot {
    /// Attached to its surface. `both` puts a mirrored copy on the other side.
    Touch { side: Dir, of: End, both: bool },
    /// This far away, from middle to middle
    Apart { by: f64, side: Dir, of: End },
    /// In its middle
    In { of: End },
    Between { a: End, b: End },
    /// It reaches from one to the other, and still does when they move
    Span { a: End, b: End },
    /// A band around things, a sheet across them
    Around { of: Vec<End> },
    Across { of: Vec<End> },
}

/// How often a part is there: around the axis of what it is on, along its length, and mirrored
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Copies { pub around: u32, pub along: u32, pub both: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hinge { Turns, Hinges, Fans, Swivels, Slides }

/// How a part can move. `from` and `to` are degrees, or meters for one that slides.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub part: String,
    pub how: Hinge,
    /// What it moves on, and the edge it is hinged at. None: whatever it is attached to.
    pub on: Option<End>,
    /// Slides along this part, or in this direction
    pub along: Option<String>, pub toward: Option<Dir>,
    pub from: f64, pub to: f64,
}
/// When one moves, so does the other
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drive { pub from: String, pub to: String, pub times: f64 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side { Top, Front, Back, Under, Middle }

/// What eyes are like. This decides who somebody is more than anything else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EyeKind { #[default] Bead, Tall, Wedge, Slit, Level, Heavy, Line, Almond, Hollow }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouthKind { #[default] Line, Small, Long, Grin }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    #[serde(flatten)]
    pub shape: Shape,
    /// The part it grows from, and where on it. None for the first part.
    pub on: Option<(String, Side)>,
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "empty")] pub of: Option<Matter>,
    #[serde(default, skip_serializing_if = "empty")] pub spot: Vec<Spot>,
    #[serde(default, skip_serializing_if = "empty")] pub copies: Copies,
    /// Where it points. None: away from what it is attached to.
    #[serde(default, skip_serializing_if = "empty")] pub facing: Option<Dir>,
    #[serde(default, skip_serializing_if = "empty")] pub lean: f64,
    /// The script doesn't say which kind of eyes or mouth this is, so the reader chose one
    #[serde(default, skip_serializing_if = "empty")] pub chosen: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "shape")]
pub enum Shape {
    Slug { long: f64, thick: f64, lift: f64 },
    Blob { long: f64, tall: f64, wide: f64 },
    Spiral { size: f64, turns: f64 },
    Limb { long: f64, thick: f64, curl: f64, count: u32 },
    Stalks { #[serde(default)] kind: EyeKind, count: u32, long: f64, eye: f64 },
    /// `size` None: as large as the head allows. `tilt` in degrees, None: as this kind has it.
    Eyes { #[serde(default)] kind: EyeKind, count: u32, size: Option<f64>, apart: f64, tilt: Option<f64> },
    Mouth { #[serde(default)] kind: MouthKind, wide: f64 },
    /// Turned on a lathe. The outline goes from top to bottom: how far from the middle, and how high.
    Spun { outline: Vec<[f64; 2]>, curl: f64 },
    /// Around a round body, which stands on them
    Arms { count: u32, long: f64, thick: f64, suckers: Amount },
    Spots { count: u32, size: f64 },
    /// `long` counts only for a bar that doesn't reach from one part to another
    Bar { long: f64, thick: f64, tip: f64, bend: f64 },
    Ring { size: f64, thick: f64 },
    Disc { size: f64, thick: f64 },
    Ball { size: f64 },
    Box { long: f64, tall: f64, wide: f64, round: f64 },
    Sheet { long: f64, wide: f64 },
    Band { thick: f64, wide: f64 },
    /// Another make, this many times its size
    Made { make: String, size: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frame { Wide, Medium, Close, Side, /** a small figure in a big place */ Tiny, /** from the ground */ Low, /** in front of a huge sun */ Long, /** past `Camera::past` */ Over }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub frame: Frame,
    /// One or two things, for example a two-shot. A part of a thing is written `flyer/crank`.
    pub on: Vec<String>,
    pub drifts_toward: Option<String>,
    /// Whose back it looks past. Only with `Frame::Over`.
    #[serde(default, skip_serializing_if = "empty")] pub past: Option<String>,
    /// It doesn't move at all
    #[serde(default, skip_serializing_if = "empty")] pub still: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub name: String,
    pub start: f64,
    pub dur: f64,
    pub camera: Camera,
    /// What is on the page in this shot, in the order of the place. None in a landscape, where everything stays.
    #[serde(default, skip_serializing_if = "empty")] pub shows: Option<Vec<String>>,
    /// Sorted by time
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Seconds from the start of the shot
    pub t: f64,
    /// A thing's name, "wind" or "title"
    pub who: String,
    #[serde(flatten)]
    pub act: Act,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "do")]
pub enum Act {
    Doze, Wake, Startle, Smile, Leap, Lift, Tumble,
    Watch { target: String },
    Wave { target: String },
    Chase { target: String },
    Catch { target: String },
    Wear { target: String },
    Give { target: String, to: String },
    Glide { target: String },
    Roll { way: Way }, Fly { way: Way }, Face { way: Way }, Land, Stop,
    /// `times` None: until it is stopped. `dur` None: as long as it takes.
    Turn { part: String, times: Option<f64>, dur: Option<f64> },
    Open { part: String, dur: Option<f64> }, Close { part: String, dur: Option<f64> },
    Light { part: String, dur: Option<f64> }, Dim { part: String, dur: Option<f64> },
    Gust { power: f64, dur: f64 },
    Breeze { power: f64 },
    Title { text: String, by_word: bool },
    // On a page
    Appear { by: Option<By> }, Leave,
    /// `dur` None: as long as looks good
    Count { from: f64, dur: Option<f64> },
    Paint { color: Color, dur: Option<f64> },
}

/// What a text arrives in
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By { Letter, Word, Line }

/// Where something goes. Left and right are as the viewer sees them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "way")]
pub enum Way {
    /// On, the way it is going
    On,
    Left, Right, Away, Closer,
    To { target: String }, Around { target: String }, Over { target: String },
}

impl Make {
    /// The wind can take it, and whoever has a head can wear it
    pub fn loose(&self) -> bool { self.moves == Moves::Tumbles }
}

impl Film {
    pub fn thing(&self, name: &str) -> Option<&Thing> { self.place.things.iter().find(|t| t.name == name) }
    pub fn make(&self, name: &str) -> Option<&Make> { self.makes.iter().find(|m| m.name == name) }
}
