//! Where things land on the picture.
use g_core::*;

/// A place on the picture in pixels, from the top left
pub type P = [f64; 2];

/// A camera and the picture it takes, in pixels from the top left
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub cam: Cam, pub w: f64, pub h: f64, /** pixels here for one at 1080 lines */ pub k: f64,
    /// Pixels per meter, one meter away
    pub foc: f64,
    /// Heading, and half of what it sees to the sides, with some to spare
    pub yaw: f64, pub half: f64,
}
impl View {
    pub fn new(cam: Cam, w: f64, h: f64) -> View {
        View { cam, w, h, k: h / 1080.0, foc: cam.s * h / 2.0, yaw: cam.f[0].atan2(-cam.f[2]), half: (cam.aspect / cam.s).atan() + 0.09 }
    }
    /// Right, down and away. What is beside or behind the lens has no place.
    pub fn px(&self, p: V3) -> V3 {
        let q = self.cam.project(p);
        if q[2] < 0.05 { return [f64::NAN, f64::NAN, q[2]]; }
        [(q[0] + 1.0) * 0.5 * self.w, (1.0 - q[1]) * 0.5 * self.h, q[2]]
    }
    pub fn at(&self, p: V3) -> P { let q = self.px(p); [q[0], q[1]] }
    pub fn sky(&self, az: f64, el: f64) -> P { self.at(add(self.cam.eye, mul(g_render::shade::aim(az, el), 1500.0))) }
    /// Pixels per meter at a depth
    pub fn unit(&self, z: f64) -> f64 { self.foc / z.max(0.05) }
    /// A line across the sky or sea, always through the same points of the world
    pub fn sweep(&self, step: f64, el: impl Fn(f64) -> f64) -> Vec<P> {
        // The upper corners of a lens that looks up see further around than its middle
        let (tilt, wide) = (self.cam.f[1].abs().min(1.0), 1.0 / self.cam.s);
        let half = self.half.max((self.cam.aspect * wide).atan2((1.0 - tilt * tilt).sqrt() - tilt * wide) + 0.09);
        let from = ((self.yaw - half) / step).floor() as i64;
        let to = ((self.yaw + half) / step).ceil() as i64;
        (from..=to).map(|i| self.sky(i as f64 * step, el(i as f64 * step))).filter(|p| p[0].is_finite()).collect()
    }
    /// The pieces of a line that lie in front of the lens, cut exactly where they pass it
    pub fn line(&self, line: &[V3]) -> Vec<Vec<P>> {
        let mut out = vec![Vec::new()];
        for (i, p) in line.iter().enumerate() {
            let z = self.cam.depth(*p);
            if let Some(from) = i.checked_sub(1).map(|i| line[i]) {
                let was = self.cam.depth(from);
                if (was > NEAR) != (z > NEAR) { if let Some(l) = out.last_mut() { l.push(self.at(mix3(from, *p, (NEAR - was) / (z - was)))); } }
            }
            if z > NEAR { if let Some(l) = out.last_mut() { l.push(self.at(*p)); } } else if out.last().is_some_and(|l| !l.is_empty()) { out.push(Vec::new()); }
        }
        out.retain(|l| l.len() > 1);
        out
    }
    /// A closed outline without the part of it that lies behind the lens. Empty if that is all of it.
    pub fn outline(&self, line: &[V3]) -> Vec<P> {
        let mut out = Vec::with_capacity(line.len());
        for (i, p) in line.iter().enumerate() {
            let from = line[(i + line.len() - 1) % line.len()];
            let (was, z) = (self.cam.depth(from), self.cam.depth(*p));
            if (was > NEAR) != (z > NEAR) { out.push(self.at(mix3(from, *p, (NEAR - was) / (z - was)))); }
            if z > NEAR { out.push(self.at(*p)); }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view() -> View { View::new(Cam::new([0.0; 3], [0.0, 0.0, -1.0], 40.0, 16.0 / 9.0), 1920.0, 1080.0) }

    #[test]
    fn a_line_through_the_lens_is_cut_and_not_thrown_away() {
        let v = view();
        // Forward, back behind the lens, and forward again
        let l = v.line(&[[0.0, 0.0, -5.0], [0.0, 0.0, 5.0], [1.0, 0.0, -5.0]]);
        assert_eq!(l.iter().map(|l| l.len()).collect::<Vec<_>>(), [2, 2]);
        assert!(l.iter().flatten().flatten().all(|x| x.is_finite()));
        assert_eq!(v.line(&[[0.0, 0.0, 1.0], [1.0, 0.0, 2.0]]).len(), 0);
    }
    #[test]
    fn a_line_across_the_sky_never_ends_inside_the_picture() {
        for up in [0.0, 0.2, 0.4, 0.7] { for fov in [34.0, 50.0, 60.0, 70.0] { for el in [0.05, 0.2, 0.4, 0.6] {
            let v = View::new(Cam::new([0.0; 3], [0.3, up, -1.0], fov, 16.0 / 9.0), 960.0, 540.0);
            let line = v.sweep(0.012, |_| el);
            for p in [line[0], line[line.len() - 1]] { assert!(p[0] < 0.0 || p[0] > v.w || p[1] < 0.0 || p[1] > v.h, "a line {el} up ends at {p:.0?} for a lens of {fov} degrees that looks {up} up"); }
        } } }
    }
    #[test]
    fn an_outline_half_behind_the_lens_stays_closed() {
        let v = view();
        let o = v.outline(&[[-1.0, -1.0, -4.0], [1.0, -1.0, -4.0], [1.0, -1.0, 4.0], [-1.0, -1.0, 4.0]]);
        assert_eq!(o.len(), 4);
        assert!(o.iter().flatten().all(|x| x.is_finite()));
        assert!(v.outline(&[[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0]]).is_empty() && v.outline(&[]).is_empty());
    }
}
