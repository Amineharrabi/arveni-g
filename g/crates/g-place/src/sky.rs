//! Light, clouds and stars, composed for cameras that look toward -z.
use arveni::model::{Amount, Film, Frame, LandForm, Moon, Time};
use g_core::*;

/// The upper left of the picture belongs to the title: azimuth and elevation, from and to
pub const TITLE: ([f64; 2], [f64; 2]) = ([-0.90, -0.32], [0.19, 0.36]);

pub fn aim(az: f64, el: f64) -> V3 { [az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()] }
pub fn angles(d: V3) -> [f64; 2] { [d[0].atan2(-d[2]), clamp(d[1], -1.0, 1.0).asin()] }

pub fn paint(film: &Film) -> SkyState {
    let sky = &film.place.sky;
    // Light always comes from the left and from beyond, so shadows fall toward the viewer and forms get an edge.
    // A visible sun or moon hangs in the gap between the headlands, over open water and below the title.
    let (light, key) = match (sky.time, sky.low) {
        (Time::Dusk, true) => ([-0.62, 0.15, -0.77], [-0.8, 0.5, 0.33]),
        (Time::Dusk, false) => (aim(-1.0, 0.36), [-0.82, 0.58, 0.24]),
        (Time::Dawn, true) => (aim(-0.55, 0.062), [-0.84, 0.38, 0.32]),
        (Time::Dawn, false) => (aim(-0.98, 0.4), [-0.78, 0.6, 0.26]),
        (Time::Day, true) => (aim(-1.02, 0.26), [-0.87, 0.44, 0.2]),
        (Time::Day, false) => (aim(-1.12, 0.88), [-0.6, 0.76, 0.3]),
        (Time::Night, _) => match sky.moon {
            Moon::Full => (aim(-0.65, 0.142), [-0.72, 0.6, 0.35]),
            Moon::Crescent => (aim(-0.6, 0.13), [-0.8, 0.46, 0.28]),
        },
    };
    // Behind whoever we look at. Then form reads from above and beyond too, or nobody would be a dark shape.
    let (light, key) = if sky.behind { (aim(-0.16, 0.1), [-0.6, 0.7, -0.2]) } else { (norm(light), key) };
    // A very long lens looks almost level. On a hill it looks up a little, but over a plain the light must come down to meet it.
    let long = matches!(film.place.land.form, LandForm::Flat | LandForm::Dunes) && film.shots.iter().any(|s| s.camera.frame == Frame::Long);
    let light = if long { aim(angles(light)[0], 0.062) } else { light };
    let mut r = Rng::new(film.seed as i64 + 40);
    let clouds = clouds(sky.time, sky.clouds, angles(light), &mut r);
    let mut r = Rng::new(film.seed as i64 + 77);
    let stars = if sky.time == Time::Night { stars(sky.stars, angles(light), &mut r) } else { vec![] };
    SkyState { time: sky.time, light, key: norm(key), moon: sky.moon, cloudiness: sky.clouds, clouds, stars, behind: sky.behind }
}

/// Does a cloud touch the title's space or cover the sun or moon?
pub fn in_the_way(c: &Cloud, light: [f64; 2]) -> bool {
    let title = c.az + c.w > TITLE.0[0] && c.az - c.w < TITLE.0[1] && c.el + c.h > TITLE.1[0] && c.el - c.h < TITLE.1[1];
    title || ((c.az - light[0]) / (c.w + 0.05)).hypot((c.el - light[1]) / (c.h + 0.06)) < 1.0
}

fn clouds(time: Time, amount: Amount, light: [f64; 2], r: &mut Rng) -> Vec<Cloud> {
    // Groups, most important first: azimuth, elevation, half width, pieces
    let groups = [
        (0.17, 0.315, 0.19, 3), // the big one, upper right, across from the title
        (-1.09, 0.17, 0.16, 2), // reaches in from the left edge
        (-0.27, 0.085, 0.13, 1), // a low streak over the water
        (0.44, 0.13, 0.17, 2),
        (-0.16, 0.45, 0.2, 2), // high over the tree
        (-1.36, 0.4, 0.2, 2),
    ];
    let n = match amount { Amount::None => 0, Amount::Few | Amount::Some => 3, Amount::Many => groups.len() };
    // Midday clouds pile up. Those at the edges of the day are long and thin.
    let (long, tall) = match time { Time::Day => (0.8, 0.3), Time::Dawn => (1.1, 0.115), Time::Dusk => (1.0, 0.13), Time::Night => (1.05, 0.12) };
    let mut out = Vec::<Cloud>::new();
    for &(az, el, w, pieces) in &groups[..n] {
        let (az, el, w) = (az + (r.next() - 0.5) * 0.12, el + (r.next() - 0.5) * 0.04, w * long * (0.85 + 0.35 * r.next()));
        let side = if r.next() < 0.5 { -1.0 } else { 1.0 };
        for k in 0..pieces {
            // The first piece leads. The others are smaller and trail off to one side, a step higher or lower.
            let (size, dx, dy) = match k { 0 => (1.0, 0.0, 0.0), 1 => (0.58, side * 0.95, -1.5), _ => (0.4, -side * 1.0, 1.7) };
            let size = size * (0.85 + 0.3 * r.next());
            let h = w * tall * mix(1.0, size, 0.6) * (0.85 + 0.3 * r.next());
            let mut c = Cloud { az: az + dx * w * (0.9 + 0.3 * r.next()), el: (el + dy * w * tall).max(h + 0.03), w: w * size, h, seed: out.len() as f64 * 17.3 };
            // Slide away from the title and the light, or give up
            let away = if c.az < (TITLE.0[0] + TITLE.0[1]) / 2.0 { -0.03 } else { 0.03 };
            for _ in 0..14 { if in_the_way(&c, light) { c.az += away; c.w *= 0.97; } }
            if !in_the_way(&c, light) { out.push(c); }
        }
    }
    out
}

fn stars(amount: Amount, moon: [f64; 2], r: &mut Rng) -> Vec<Star> {
    let (river, clusters, single, bright) = match amount {
        Amount::None => return vec![],
        Amount::Few => (0, 6, 100, 11),
        Amount::Some => (150, 7, 130, 13),
        Amount::Many => (420, 10, 260, 19),
    };
    let mut out = Vec::<Star>::new();
    let bell = |r: &mut Rng| r.next() + r.next() + r.next() - 1.5; // about -1 to 1, mostly near 0
    let faint = |r: &mut Rng| 0.12 + 0.4 * r.next().powi(4);
    let apart = |out: &[Star], az: f64, el: f64, gap: f64| out.iter().all(|s| (s.az - az).hypot(s.el - el) > gap);
    let put = |out: &mut Vec<Star>, az: f64, el: f64, size: f64, r: &mut Rng| {
        let title = az > TITLE.0[0] && az < TITLE.0[1] && el > TITLE.1[0] && el < TITLE.1[1];
        let glow = (az - moon[0]).hypot(el - moon[1]);
        // Letters need a calm sky behind them, and moonlight drowns its neighbors
        if !(0.015..0.95).contains(&el) || title && (size > 0.3 || r.next() < 0.35) || glow < 0.1 { return; }
        out.push(Star { az, el, size: size * mix(0.55, 1.0, smooth(0.1, 0.3, glow)), seed: r.next() });
    };

    // A few bright ones, well apart. Clusters gather around the first of them.
    let mut tries = 0;
    while out.len() < bright && tries < 900 {
        tries += 1;
        let (az, el) = (-1.3 + 1.9 * r.next(), 0.08 + 0.44 * r.next());
        if apart(&out, az, el, 0.13) { let size = 0.62 + 0.38 * r.next(); put(&mut out, az, el, size, r); }
    }
    let hearts: Vec<Star> = out.iter().take(clusters).cloned().collect();
    for h in &hearts {
        // Like a small constellation: a chain that wanders off, and dust around it
        let (mut az, mut el, mut way) = (h.az, h.el, r.next() * TAU);
        for _ in 0..3 + (r.next() * 3.0) as usize {
            way += (r.next() - 0.5) * 1.9;
            let step = 0.03 + 0.035 * r.next();
            az += way.cos() * step; el += way.sin() * step;
            let size = 0.32 + 0.3 * r.next();
            put(&mut out, az, el, size, r);
        }
        for _ in 0..7 + (r.next() * 8.0) as usize { let (a, e) = (h.az + bell(r) * 0.13, h.el + bell(r) * 0.1); let size = faint(r); put(&mut out, a, e, size, r); }
    }
    // The river of stars rises from the lower right, passes over the tree and leaves above the title.
    // The cameras see up to 0.42, so it has to stay low.
    for _ in 0..river {
        let u = r.next();
        let (az, el) = (mix(0.62, -1.15, u), 0.05 + 0.42 * u.powf(0.55));
        let knot = 0.55 + 0.45 * noise(u * 9.0, 3.0, 0.0); // thick here, thin there
        if r.next() > knot + 0.25 { continue; }
        let spread = 0.085 * (1.3 - knot * 0.6);
        let (a, e) = (az + bell(r) * spread, el + bell(r) * spread);
        let size = faint(r);
        put(&mut out, a, e, size, r);
    }
    let lone = if river == 0 { 1.5 } else { 1.1 }; // with few stars, each one counts for more
    for _ in 0..single {
        let (az, el) = (-1.5 + 2.4 * r.next(), 0.03 + 0.72 * r.next().powf(1.5));
        if apart(&out, az, el, 0.03) { let size = faint(r) * lone; put(&mut out, az, el, size, r); }
    }
    out.sort_by(|a, b| b.size.total_cmp(&a.size));
    out
}
