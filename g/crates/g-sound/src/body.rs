//! Sounds bodies make: breath, feet, cloth. Shaped noise, never sharp.
use crate::dsp::*;
use g_core::math::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { In, Out, Gasp, Step, Land, Puff, Slide }

#[derive(Clone, Copy, Debug)]
pub struct Sound {
    pub at: f64, pub kind: Kind,
    /// Around 1. Small creatures are higher.
    pub size: f64,
    /// Seconds, for the sounds that last
    pub len: f64,
    pub gain: f64, pub pan: f64, pub room: f64,
}

pub fn render(s: &Sound, seed: i64, out: &mut Vec<f64>) {
    let (mut noise, z) = (Noise::new(seed), s.size);
    let mut run = |len: f64, f: &mut dyn FnMut(f64, &mut Noise) -> f64| {
        out.clear();
        out.extend((0..(len * SR) as usize).map(|i| f(i as f64 / SR, &mut noise)));
    };
    match s.kind {
        // A sleeper's air goes in rising and out falling, through a soft mouth
        Kind::In | Kind::Out => {
            let (inn, len) = (s.kind == Kind::In, s.len);
            let (mut a, mut b, mut lips) = (Filter::new(500.0, 1.4), Filter::new(1400.0, 2.0), Filter::new(1500.0 * z, 0.7));
            run(len, &mut |t, n| {
                let q = t / len;
                let f = z * if inn { mix(420.0, 980.0, q) } else { mix(820.0, 330.0, q) };
                a.tune(f, 1.4);
                b.tune(f * 2.7, 2.2);
                let x = n.pink();
                lips.low(a.band(x) + 0.35 * b.band(x)) * if inn { swell(t, len, len * 0.7, len * 0.28) } else { swell(t, len, len * 0.22, len * 0.75) }
            })
        }
        // A quick breath in with a little voice in it
        Kind::Gasp => {
            let (mut a, mut b, mut phase) = (Filter::new(700.0, 3.0), Filter::new(1800.0, 4.0), 0.0f64);
            run(0.3, &mut |t, n| {
                let q = smooth(0.0, 0.2, t);
                a.tune(z * mix(560.0, 980.0, q), 3.0);
                b.tune(z * mix(1500.0, 2500.0, q), 4.0);
                phase += TAU * z * mix(430.0, 760.0, q) / SR;
                let x = n.pink();
                (a.band(x) + 0.7 * b.band(x)) * swell(t, 0.3, 0.13, 0.13) + 0.11 * phase.sin() * swell(t, 0.24, 0.07, 0.12)
            })
        }
        // Weight on turf, and the grass around it
        Kind::Step | Kind::Land => {
            let heavy = s.kind == Kind::Land;
            let (tone, fade, len) = if heavy { (92.0, 24.0, 0.26) } else { (150.0 * z, 48.0, 0.13) };
            let (mut dull, mut grass, mut phase) = (Filter::new(if heavy { 500.0 } else { 900.0 }, 0.7), Filter::new(2600.0 * z, 0.9), 0.0f64);
            run(len, &mut |t, n| {
                phase += TAU * tone * (1.0 - 2.2 * t) / SR;
                let x = n.white();
                (phase.sin() * (-fade * t).exp() + 0.8 * dull.low(x) * (-fade * 1.3 * t).exp()) * swell(t, len, 0.006, 0.05)
                    + 0.05 * grass.band(x) * swell(t, len, 0.02, len * 0.7)
            })
        }
        // Air under a prop, or under someone who jumps
        Kind::Puff => {
            let (mut f, mut cloth, len) = (Filter::new(300.0, 1.1), [Filter::new(900.0, 0.7); 2], s.len);
            run(len, &mut |t, n| {
                let pitch = mix(240.0, 1100.0, smooth(0.0, 1.0, t / len));
                f.tune(pitch, 1.1);
                for c in &mut cloth { c.tune(pitch * 1.8, 0.7); }
                let x = f.band(n.pink());
                let x = cloth[0].low(x);
                cloth[1].low(x) * swell(t, len, len * 0.45, len * 0.5)
            })
        }
        // A soft foot drawn over grass, push by push
        Kind::Slide => {
            let (mut f, mut wet, len) = (Filter::new(500.0, 0.9), Filter::new(1300.0 * z, 0.6), s.len);
            run(len, &mut |t, n| {
                let push = 0.5 - 0.5 * (TAU * 1.25 * t).cos();
                f.tune(z * (420.0 + 380.0 * push), 0.9);
                wet.low(f.band(n.pink())) * (0.25 + 0.75 * push * push) * swell(t, len, len * 0.2, len * 0.3)
            })
        }
    }
}
