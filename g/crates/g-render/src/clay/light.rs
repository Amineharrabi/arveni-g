//! Light on the table: one lamp near what the shot is about, one farther away that reaches the board, and a bright room.
//! None of them is a point. Each is looked through from many places, and what they see is averaged, so a shadow
//! is sharp where something touches and gets softer the farther it falls.
use super::table::Table;
use g_core::*;

/// From how many places each lamp and the room look at the table. The same numbers are in the shader.
pub const NEARS: usize = 16;
pub const FARS: usize = 8;
pub const DOMES: usize = 16;
pub const VIEWS: usize = NEARS + FARS + DOMES;
/// Pixels along the side of one view: of the lamps, of the room, and of what lies over a place that is nothing
pub const SIDE: [u32; 4] = [1536, 1536, 1024, 512];

/// Points spread evenly over a disc
fn vogel(i: usize, n: usize) -> [f64; 2] {
    let (r, a) = (((i as f64 + 0.5) / n as f64).sqrt(), i as f64 * 2.399963);
    [r * a.cos(), r * a.sin()]
}

/// What a lamp sees that stands at `from` and looks at a ball around `at`. Nothing closer to it than a third of the way is in its light.
fn look(from: V3, at: V3, r: f64) -> M4 {
    let d = len(sub(at, from)).max(1e-3);
    let open = (r / (d * d - r * r).max(0.3 * r * r).sqrt()).min(1.6);
    let (near, far) = (0.3 * d, d + 1.5 * r + 4.0);
    let c = Cam::new(from, at, (2.0 * open.atan()).to_degrees(), 1.0);
    // The camera's own near and far are for landscapes
    let mut m = c.vp;
    for k in 0..4 { m[k * 4 + 2] = far / (far - near) * m[k * 4 + 3] - if k == 3 { far * near / (far - near) } else { 0.0 }; }
    m
}
/// Where near and far of [`look`] are, for the shader
pub fn planes(d: f64, r: f64) -> [f64; 2] { [0.3 * d, d + 1.5 * r + 4.0] }

/// Every view of a shot, in the order the shader has them
pub fn views(t: &Table) -> Vec<M4> {
    let mut out = Vec::with_capacity(VIEWS);
    for (from, at, r, wide, n) in [(t.lamp, t.middle, t.near, t.bulb, NEARS), (t.beam, t.back, t.far, 0.05 * len(sub(t.beam, t.back)), FARS)] {
        let f = norm(sub(at, from));
        let a = norm(cross(f, [0.0, 1.0, 0.0]));
        let b = cross(a, f);
        for i in 0..n { let [x, y] = vogel(i, n); out.push(look(add(from, add(mul(a, x * wide), mul(b, y * wide))), at, r)); }
    }
    for d in domes() { out.push(ortho(t.middle, mul(d, -1.0), t.near, 2.0 * t.near + 24.0)); }
    out
}
/// Where the room's light comes from: more from above, as if from a white ceiling
pub fn domes() -> [V3; DOMES] {
    std::array::from_fn(|i| { let [x, z] = vogel(i, DOMES); [0.985 * x, (1.0 - 0.97 * (x * x + z * z)).sqrt(), 0.985 * z] })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_lamp_sees_what_it_points_at() {
        let m = look([4.0, 9.0, 12.0], [0.0, 1.0, 0.0], 4.0);
        let see = |p: V3| { let q: Vec<f64> = (0..4).map(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]).collect(); [q[0] / q[3], q[1] / q[3], q[2] / q[3], q[3]] };
        let mid = see([0.0, 1.0, 0.0]);
        assert!(mid[0].abs() < 1e-9 && mid[1].abs() < 1e-9 && mid[2] > 0.0 && mid[2] < 1.0);
        let [near, far] = planes(len([4.0, 8.0, 12.0]), 4.0);
        assert!((near * far / (far - mid[2] * (far - near)) - mid[3]).abs() < 1e-6, "the shader can tell how far away things are");
        for d in [[3.8, 0.0, 0.0], [0.0, 3.8, 0.0], [0.0, 0.0, -3.8]] { let q = see(add([0.0, 1.0, 0.0], d)); assert!(q[0].abs() < 1.0 && q[1].abs() < 1.0 && q[2] > 0.0 && q[2] < 1.0, "{q:?}"); }
    }
    #[test]
    fn the_room_is_above_the_table() { for d in domes() { assert!(d[1] > 0.1 && (len(d) - 1.0).abs() < 0.03, "{d:?}"); } }
}
