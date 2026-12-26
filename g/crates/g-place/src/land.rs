//! The ground, the far headlands, and points to plant things on.
use crate::sky;
use arveni::model::{Cover, Film, LandForm};
use g_core::*;

pub struct Land {
    /// Where the light, clouds and stars are. A star's `size` is relative: about 0.15 for the faint crowd,
    /// 1 for the brightest. Stars come brightest first, so a look may draw only the first few.
    /// A cloud's `w` and `h` are half its width and height in radians.
    pub sky: SkyState,
    pub headlands: Vec<Headland>,
    /// The ground as a surface. On dunes its columns follow the sharp edges, so these stay clean lines.
    pub hill: Patch,
    pub ground: Ground,
    /// On a flat page everything has a floor of its own: x and z of what stands there, and how high its floor is
    floors: Vec<V3>,
}

/// The shape of the ground. Bodies, cameras, roots and looks all ask the same one.
#[derive(Clone, Copy, Debug)]
pub struct Ground { form: LandForm, /** every film shifts the bumps of its ground */ shift: f64, /** how far feet sink in */ soft: f64 }

/// How far dunes are apart, how high they are, and the part of that way their steep side takes
const DUNE: [f64; 3] = [22.0, 2.4, 0.24];
/// The way from one edge to the next, in x and z
const ACROSS: [f64; 2] = [-0.94, 0.34];

/// How high the ground is where a film plays, for whoever has no [`Land`] yet
pub fn ground(film: &Film, x: f64, z: f64) -> f64 { Ground::of(film).height(x, z) }

impl Ground {
    pub fn of(film: &Film) -> Ground {
        let land = &film.place.land;
        Ground { form: land.form, shift: film.seed as f64 * 13.7, soft: if land.of == Cover::Snow && land.form != LandForm::Nothing { 0.04 } else { 0.0 } }
    }
    pub fn height(self, x: f64, z: f64) -> f64 {
        let s = self.shift;
        match self.form {
            LandForm::Hill => {
                let crest = 3.2 * (-(x - 1.0).powi(2) / 450.0 - (z + 1.0).powi(2) / 128.0).exp();
                let knoll = 1.1 * (-(x + 13.0).powi(2) / 13.0 - (z - 0.4).powi(2) / 26.0).exp();
                let cliff = (-z - 9.0).max(0.0);
                let side = ((x + 3.0).abs() - 27.0).max(0.0);
                crest + knoll + 0.2 * fbm(x * 0.17 + s, z * 0.17, 3.0) - cliff * cliff * 0.05 - side * side * 0.03
            }
            LandForm::Flat => 0.06 * fbm(x * 0.3 + s, z * 0.3, 3.0),
            // Far back it falls away, so what we see behind the last dune is far off
            LandForm::Dunes => soft_max(self.near(x, z), back(x, z).0) + 0.03 * fbm(x * 0.5 + s, z * 0.5, 3.0) - 0.05 * (-z - 16.0).max(0.0).powi(2),
            LandForm::Nothing => 0.0,
        }
    }
    /// Where the soles of feet and whatever lies there come to rest. Snow gives way a little.
    pub fn footing(self, x: f64, z: f64) -> f64 { self.height(x, z) - self.soft }
    /// Is there room for a foot this wide without touching the steep side of a dune, or the slope where the front ones run out?
    pub fn firm(self, x: f64, z: f64, r: f64) -> bool {
        if self.form != LandForm::Dunes { return true; }
        let (f, r) = (self.phase(x, z).rem_euclid(1.0), r + 0.15);
        f > DUNE[2] + r / DUNE[0] && f < 1.0 - r / DUNE[0] && back(x, z).1 > r && z - r > -8.5
    }

    /// Is this place on the dune in the middle of the stage? What stands beyond its edge is half hidden in a wide shot.
    pub fn open(self, x: f64, z: f64) -> bool { self.form != LandForm::Dunes || self.phase(x, z).floor() == 0.0 }

    /// The dunes we stand on. They run out before the one behind them begins.
    fn near(self, x: f64, z: f64) -> f64 { DUNE[1] * dune(self.phase(x, z).rem_euclid(1.0)) * smooth(-13.0, -7.0, z) }
    /// Where we are in their row: whole numbers are the valleys, and [`DUNE`]`[2]` after each comes an edge.
    /// Walking left it grows, so we climb a steep side first and then go down a long gentle one, which faces the light.
    fn phase(self, x: f64, z: f64) -> f64 {
        // The edges wander, but where people stand they are straight
        let wander = 0.3 * fbm(z * 0.045 + self.shift, x * 0.02, 5.0) * smooth(6.0, 22.0, (z - 1.4).abs());
        (ACROSS[0] * (x - 6.5) + ACROSS[1] * (z - 1.4)) / DUNE[0] + wander + DUNE[2]
    }
    fn normal(self, x: f64, z: f64) -> V3 {
        // Measured over a long way, the edge of a dune would look round
        let e = if self.form == LandForm::Dunes { 0.02 } else { 0.15 };
        norm([self.height(x - e, z) - self.height(x + e, z), 2.0 * e, self.height(x, z - e) - self.height(x, z + e)])
    }

    fn surface(self) -> Patch {
        const DEEP: usize = 110;
        let (south, long) = (25.0, 52.0);
        let how = PatchSpec { outward: Some([0.0, -500.0, 0.0]), wrap: false };
        if self.form != LandForm::Dunes {
            return Patch::build(Mat::Grass, Piece::Hill, 190, DEEP, how, |u, v| { let (x, z) = (-48.0 + u * 94.0, south - v * long); [x, self.height(x, z), z] });
        }
        // Every column keeps its place on the dune from front to back, and every row its place before or behind the last one.
        // Each edge gets two, a few millimeters apart, that belong to one side of it: that is how sharp it is.
        let half = 0.004;
        let one: Vec<(f64, f64)> = (0..14).map(|i| (DUNE[2] * i as f64 / 14.0, 0.0)).chain([(DUNE[2] - half / DUNE[0], 1.0), (DUNE[2] + half / DUNE[0], -1.0)]).chain((1..36).map(|i| (mix(DUNE[2], 1.0, i as f64 / 36.0), 0.0))).collect();
        let columns: Vec<(f64, f64)> = (-2..=3).rev().flat_map(|k| one.iter().rev().map(move |(f, side)| (k as f64 + f, *side))).collect();
        let (edge, north) = (ridge(0.0), south - long);
        let rows: Vec<(f64, f64)> = (0..86).map(|i| (mix(south, edge, i as f64 / 86.0), 0.0)).chain([(edge + half, 1.0), (edge - half, -1.0)]).chain((1..=26).map(|i| (mix(edge, north, i as f64 / 26.0), 0.0))).collect();
        let (nu, nv) = (columns.len(), rows.len());
        let at = |i: usize, j: usize| {
            let ((phase, _), (row, _)) = (columns[i], rows[j]);
            let bend = if row > edge { smooth(9.0, edge, row) } else { smooth(north, edge, row) };
            let (mut x, mut z) = (6.5, row);
            // Neither depends much on the other, so this settles fast
            for _ in 0..20 { x += (phase - self.phase(x, z)) * DUNE[0] / ACROSS[0]; z = row + bend * (ridge(x) - edge); }
            [x, self.height(x, z), z]
        };
        let mut p = Patch::build(Mat::Grass, Piece::Hill, nu, nv, how, |u, v| at((u * (nu - 1) as f64).round() as usize, (v * (nv - 1) as f64).round() as usize));
        for (k, n) in p.n.iter_mut().enumerate() { let q = p.p[k]; *n = self.normal(q[0] + 0.05 * columns[k % nu].1, q[2] + 0.05 * rows[k / nu].1); }
        p
    }
}
/// The higher of two, with a hollow instead of a crease where they meet
fn soft_max(a: f64, b: f64) -> f64 { let h = (0.6 - (a - b).abs()).max(0.0); a.max(b) + h * h / 2.4 }
/// How high a dune is at a place between one valley and the next, 0 to 1
fn dune(f: f64) -> f64 { if f < DUNE[2] { (f / DUNE[2]).powf(1.4) } else { ((1.0 - f) / (1.0 - DUNE[2])).powf(1.5) } }
/// The edge of the dune behind the stage: its z at this x
fn ridge(x: f64) -> f64 { -15.0 - 0.2 * x + 1.1 * (0.21 * x + 0.8).sin() }
/// That dune. It turns its steep side to us and away from the light: a large dark shape with one clean line on top, higher on the left.
/// Returns its height, and how far in front of its foot we are.
fn back(x: f64, z: f64) -> (f64, f64) {
    let high = 2.3 + 1.7 * smooth(12.0, -16.0, x);
    // Meters in front of the edge, and how far down that side goes
    let (d, steep) = ((z - ridge(x)) * 0.97, 2.2 * high);
    let p = if d > 0.0 { (1.0 - d / steep).max(0.0).powf(1.4) } else { (1.0 + d / (3.2 * steep)).max(0.0).powf(1.5) };
    (high * p, d - steep)
}

/// The floor of whoever is nearest
fn floor(floors: &[V3], x: f64, z: f64) -> f64 { floors.iter().min_by(|a, b| (a[0] - x).hypot(a[2] - z).total_cmp(&(b[0] - x).hypot(b[2] - z))).map_or(0.0, |f| f[1]) }

impl Land {
    pub fn new(film: &Film) -> Land {
        let ground = Ground::of(film);
        let (form, shift) = (ground.form, ground.shift);
        if form == LandForm::Nothing { return Land::flat(film, vec![]); }
        // The far land stands at the foot of a hill, but on a plain it would tower over us. And thick fog hides it all.
        let (foot, low) = match form { LandForm::Hill => (SEA_LEVEL, 1.0), LandForm::Dunes => (-6.0, 0.55), _ => (0.0, 0.42) };
        let many = if film.place.fog > 0.4 { 0 } else { film.place.headlands as usize };
        // distance, from and to in radians, height
        let ranges = [(720.0, -1.75, -0.93, 58.0), (480.0, -0.47, 0.6, 44.0), (270.0, -0.06, 1.35, 34.0)];
        let headlands = ranges.iter().enumerate().take(many).map(|(index, &(dist, from, to, tall))| {
            let ridge = (0..=90).map(|i| {
                let u = i as f64 / 90.0;
                let az = mix(from, to, u);
                let env = smooth(0.0, 0.35, u) * smooth(0.0, 0.3, 1.0 - u);
                let y = foot + low * (tall * env * (0.72 + 0.34 * fbm(az * 5.0 + index as f64 * 9.0, shift, 0.0)));
                [az.sin() * dist, y, -az.cos() * dist]
            }).collect();
            Headland { dist, index, ridge }
        }).collect();
        Land { sky: sky::paint(film), headlands, hill: ground.surface(), ground, floors: vec![] }
    }
    /// Only what a flat page or an empty place needs: light from over the viewer's left shoulder, and something for shadows to fall on
    pub fn flat(film: &Film, floors: Vec<V3>) -> Land {
        let sky = SkyState { light: norm([-0.42, 0.74, 0.52]), key: norm([-0.5, 0.62, 0.6]), clouds: vec![], stars: vec![], behind: false, ..sky::paint(film) };
        let floors = if floors.is_empty() { vec![[0.0; 3]] } else { floors };
        let hill = Patch::build(Mat::Grass, Piece::Hill, 190, 110, PatchSpec { outward: Some([0.0, -500.0, 0.0]), wrap: false }, |u, v| {
            let (x, z) = (-40.0 + u * 80.0, 9.0 - v * 60.0);
            [x, floor(&floors, x, z), z]
        });
        Land { sky, headlands: vec![], hill, ground: Ground { form: LandForm::Nothing, shift: 0.0, soft: 0.0 }, floors }
    }

    pub fn height(&self, x: f64, z: f64) -> f64 { if self.floors.is_empty() { self.ground.height(x, z) } else { floor(&self.floors, x, z) } }
    /// See [`Ground::footing`]
    pub fn footing(&self, x: f64, z: f64) -> f64 { if self.floors.is_empty() { self.ground.footing(x, z) } else { floor(&self.floors, x, z) } }
    pub fn normal(&self, x: f64, z: f64) -> V3 { if self.floors.is_empty() { self.ground.normal(x, z) } else { [0.0, 1.0, 0.0] } }

    /// Ground points spread the way these cameras see them: dense nearby, sparse far off. See [`Stage::scatter`].
    pub fn scatter(&self, cams: &[Cam], n: usize, seed: i64, near: f64, far: f64) -> Vec<[f64; 5]> {
        let mut r = Rng::new(seed);
        let mut out = Vec::with_capacity(n);
        if cams.is_empty() || !self.floors.is_empty() { return out; }
        // A camera that sees almost no ground must not keep us here forever
        for _ in 0..n.saturating_mul(60) {
            if out.len() == n { break; }
            let c = &cams[((r.next() * cams.len() as f64) as usize).min(cams.len() - 1)];
            let d = near * (far / near).powf(r.next());
            let side = (r.next() * 2.0 - 1.0) * 1.2 * (c.fov * std::f64::consts::PI / 360.0).tan() * c.aspect * d;
            let f = norm([c.f[0], 0.0, c.f[2]]);
            let (x, z) = (c.eye[0] + f[0] * d + c.r[0] * side, c.eye[2] + f[2] * d + c.r[2] * side);
            if x.abs() < 46.0 && z > -20.0 && z < 24.0 { out.push([x, z, r.next(), r.next(), r.next()]); }
        }
        out
    }
}
