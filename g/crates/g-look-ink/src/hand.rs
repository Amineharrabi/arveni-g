//! The hand that holds the brush: strokes wait here until all of them are known, and are painted from far to near.
use g_core::*;
use g_draw::*;

/// What the brush does. In the shader they are called `T_LINE` and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool { /** an outline */ Line, /** a whole limb in one go */ Limb, /** evenly full of ink */ Flat, /** paper that nothing may cover */ Blank, /** a blank that takes away strokes, but no wash of the sky */ Wipe, /** a blade or a needle */ Flick, /** pressed down once */ Dab, /** hardly any ink left */ Dry, /** a letter */ Letter, /** a print from stone */ Seal, /** the skin that closes over an eye: whatever wash lies there already */ Skin, /** a wide brush, nearly dry, over something rough */ Bark }
impl Tool { pub const ALL: [Tool; 12] = [Tool::Line, Tool::Limb, Tool::Flat, Tool::Blank, Tool::Wipe, Tool::Flick, Tool::Dab, Tool::Dry, Tool::Letter, Tool::Seal, Tool::Skin, Tool::Bark]; }

enum Shape { Line(Vec<Dot>, bool), Area(Vec<Vec<P>>) }
struct Mark { z: f64, shape: Shape, nib: Nib }

/// What strokes have in common
#[derive(Clone, Copy, Debug)]
pub struct Way { pub tool: Tool, /** 0 paper, 1 black */ pub ink: f64, pub red: bool, /** paper left around whatever stands in front, in pixels at 1080 lines */ pub gap: f64, pub who: u32, pub seed: f64,
    /// For limbs: which side of the brush holds more ink, -1 to 1. For letters: half their width in pixels.
    pub side: f64 }
impl Default for Way { fn default() -> Self { Way { tool: Tool::Line, ink: 0.9, red: false, gap: 6.0, who: 0, seed: 0.0, side: 0.0 } } }

pub struct Hand {
    pub view: View, pub k: f64,
    /// How far away whoever counts is, how thick the fog is, and up to where the air is clear
    pub focus: f64, pub fog: f64, pub clear: f64,
    marks: Vec<Mark>,
}
impl Hand {
    pub fn new(view: View, focus: f64, fog: f64, clear: f64) -> Hand { Hand { view, k: view.k, focus, fog, clear, marks: Vec::new() } }
    /// Depth is water: the further away, the thinner the ink. Fog is more water.
    pub fn thin(&self, z: f64) -> f64 { mix(0.95, 0.12, smooth(0.8 * self.focus, 5.0 * self.focus, z)) * (1.0 - g_core::fog(self.fog, self.clear, z)) }

    fn nib(&self, w: &Way) -> Nib { Nib { ink: [w.ink, w.red as u8 as f64, w.gap / 16.0], alpha: w.tool as u8 as f64 / 255.0, who: w.who, more: [w.seed, w.side], room: if w.tool == Tool::Line || w.tool == Tool::Dry { 1.6 } else { 1.0 } } }
    /// `z` decides what is painted first
    pub fn line(&mut self, z: f64, dots: Vec<Dot>, closed: bool, way: Way) {
        if way.ink > 0.004 && dots.iter().any(|d| d.wide > 0.05) { self.marks.push(Mark { z, shape: Shape::Line(dots, closed), nib: self.nib(&way) }); }
    }
    pub fn area(&mut self, z: f64, outlines: Vec<Vec<P>>, at: f64, way: Way) { self.marks.push(Mark { z, shape: Shape::Area(outlines), nib: Nib { room: at, ..self.nib(&way) } }); }
    /// Everything, onto a pen
    pub fn paint(mut self, pen: &mut Pen) {
        self.marks.sort_by(|a, b| b.z.total_cmp(&a.z));
        for m in &self.marks { match &m.shape { Shape::Line(d, closed) => pen.line(d, *closed, &m.nib), Shape::Area(o) => pen.fill(o, m.nib.room, &m.nib) } }
    }

    /// The middle of something long, as dots about five pixels apart: its place on the picture, half its width there, and how far along it is, 0 to 1
    pub fn along(&self, line: &[V3], rad: &[f64]) -> Vec<(Dot, f64)> {
        if line.len() < 2 || rad.len() < line.len() { return vec![]; }
        let points: Vec<[f64; 4]> = line.iter().zip(rad).map(|(p, r)| [p[0], p[1], p[2], *r]).collect();
        let at: Vec<P> = line.iter().map(|p| self.view.at(*p)).collect();
        let long: f64 = at.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).filter(|l| l.is_finite()).sum();
        let n = ((long / (5.0 * self.k)) as usize).clamp(4, 400);
        let mut walked = 0.0;
        let mut last: Option<V3> = None;
        (0..=n).filter_map(|i| {
            let v = i as f64 / n as f64;
            let [x, y, z, r] = spline(&points, v);
            if let Some(l) = last { walked += len(sub([x, y, z], l)); }
            last = Some([x, y, z]);
            let q = self.view.px([x, y, z]);
            (q[2] > NEAR && q[0].is_finite()).then(|| (Dot { at: [q[0], q[1]], z: q[2], wide: r.max(0.0) * self.view.unit(q[2]), load: 1.0, place: [0.0, walked] }, v))
        }).collect()
    }
}

/// A number from 0 to 1 that belongs to somebody's patch
pub fn seed(who: u32) -> f64 { hash((who & 0xffff) as i64, (who >> 16) as i64) }
