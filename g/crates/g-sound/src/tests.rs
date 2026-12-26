//! Nobody can listen here, so everything is measured. The films are written by hand from their scripts.
use crate::{dsp::*, master::loudness, story::*, voice::*, *};
use arveni::model::Act;
use g_core::{math::*, Cue};
use std::path::PathBuf;

fn cue(t: f64, who: &str, act: Act) -> Cue { Cue { t, who: who.into(), act } }
fn at(target: &str) -> String { target.into() }
fn title(text: &str) -> Act { Act::Title { text: text.into(), by_word: false } }

/// films/the-hat.arv. Wind and steps come from the prototype.
fn the_hat() -> Timeline {
    let mut lines = include_str!("../tests/the-hat.txt").lines().filter(|l| !l.starts_with('#')).map(|l| l.split(' ').map(|x| x.parse().unwrap()).collect::<Vec<f64>>());
    let (wind, steps) = (lines.next().unwrap(), lines.next().unwrap());
    let (a, b) = (5.5, 10.5);
    Timeline {
        dur: 18.0, rate: 60.0, wind, shots: vec![(0.0, 5.5), (a, 5.0), (b, 7.5)],
        cues: vec![
            cue(0.0, "pip", Act::Doze), cue(0.8, "title", title("The Hat")), cue(4.2, "wind", Act::Gust { power: 0.7, dur: 1.3 }),
            cue(a, "pip", Act::Doze), cue(a + 1.0, "wind", Act::Gust { power: 1.0, dur: 2.6 }), cue(a + 1.7, "hat", Act::Lift), cue(a + 1.7, "hat", Act::Tumble),
            cue(a + 2.0, "pip", Act::Wake), cue(a + 2.0, "pip", Act::Startle), cue(a + 2.9, "pip", Act::Watch { target: at("hat") }),
            cue(b, "wind", Act::Gust { power: 0.8, dur: 7.5 }), cue(b, "hat", Act::Tumble), cue(b, "pip", Act::Chase { target: at("hat") }),
            cue(b + 4.2, "pip", Act::Leap), cue(b + 4.2, "pip", Act::Catch { target: at("hat") }), cue(b + 5.6, "pip", Act::Wear { target: at("hat") }),
        ],
        steps: steps.into_iter().map(|t| (t, at("pip"))).collect(), gifts: vec![],
    }
}
/// films/the-gift.arv, before the new world can say how it moves
fn the_gift() -> Timeline {
    let (dur, b, c, d) = (21.0, 5.0, 10.5, 17.0);
    let watch = |t: f64, who: &str, target: &str| cue(t, who, Act::Watch { target: at(target) });
    let wind = (0..=1260).map(|i| { let t = i as f64 / 60.0; 0.15f64.max(mix(0.15, 0.3, smooth(18.0, 18.55, t) * (1.0 - smooth(19.9, 20.9, t)))) }).collect();
    Timeline {
        dur, rate: 60.0, wind, shots: vec![(0.0, 5.0), (b, 5.5), (c, 6.5), (d, 4.0)],
        cues: vec![
            watch(0.0, "pip", "sky"), cue(0.8, "title", title("The Gift")),
            cue(b, "dot", Act::Glide { target: at("pip") }), watch(b + 1.6, "pip", "dot"), cue(b + 2.6, "pip", Act::Wave { target: at("dot") }), watch(b + 3.6, "dot", "pip"),
            watch(c, "dot", "hat"), watch(c, "pip", "dot"), cue(c + 1.6, "pip", Act::Give { target: at("hat"), to: at("dot") }), cue(c + 3.8, "dot", Act::Smile), cue(c + 4.2, "pip", Act::Smile),
            watch(d, "dot", "sky"), watch(d, "pip", "sky"), cue(d + 1.0, "wind", Act::Gust { power: 0.3, dur: 2.0 }),
        ],
        steps: vec![], gifts: vec![(c + 1.6, c + 3.8)],
    }
}
const NIGHT: Setting = Setting { time: Time::Night, sea: true, open: true };

fn save(name: &str, x: &[Vec<f32>; 2]) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../out/g").join(name);
    let data = x[0].len() as u32 * 4;
    let mut f = Vec::with_capacity(data as usize + 44);
    f.extend(b"RIFF"); f.extend((36 + data).to_le_bytes()); f.extend(b"WAVEfmt ");
    f.extend(16u32.to_le_bytes()); f.extend(1u16.to_le_bytes()); f.extend(2u16.to_le_bytes());
    f.extend(RATE.to_le_bytes()); f.extend((RATE * 4).to_le_bytes()); f.extend(4u16.to_le_bytes()); f.extend(16u16.to_le_bytes());
    f.extend(b"data"); f.extend(data.to_le_bytes());
    for (l, r) in x[0].iter().zip(&x[1]) { for s in [l, r] { f.extend(((s * 32767.0).round() as i16).to_le_bytes()); } }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, f).unwrap();
}

/// Places that would be heard as a click: a bend in the wave far sharper than everything around it
fn clicks(x: &[f32]) -> Vec<usize> {
    let bend: Vec<f64> = x.windows(3).map(|w| (w[2] as f64 - 2.0 * w[1] as f64 + w[0] as f64).abs()).collect();
    let mut found: Vec<usize> = Vec::new();
    let half = 96;
    let mut sum: f64 = bend.iter().take(half).sum();
    for i in 0..bend.len() {
        if i + half < bend.len() { sum += bend[i + half]; }
        if i > half { sum -= bend[i - half - 1]; }
        let around = (sum - bend[i]) / (2 * half) as f64;
        if bend[i] > 0.004 && bend[i] > around * 9.0 && found.last().is_none_or(|l| i - l > 480) { found.push(i); }
    }
    found
}
/// Everything that must hold for any film at all
fn sound_is_clean(name: &str, tl: &Timeline, x: &[Vec<f32>; 2]) {
    let n = (tl.dur * 48000.0).round() as usize;
    for ear in x {
        assert_eq!(ear.len(), n, "{name}: length");
        assert!(ear.iter().all(|s| s.is_finite() && s.abs() <= 0.8415), "{name}: too loud or not a number");
        let jump = ear.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.25, "{name}: a jump of {jump}");
        assert_eq!(clicks(ear), Vec::<usize>::new(), "{name}: clicks");
        if n > 0 {
            let offset = ear.iter().map(|s| *s as f64).sum::<f64>() / n as f64;
            assert!(offset.abs() < 5e-4 || n < 24000, "{name}: offset {offset}"); // shorter than one slow wave
            assert!(ear[0].abs() < 1e-4 && ear[n - 1].abs() < 1e-4, "{name}: starts or ends suddenly");
            let tail = ear[n - (n / 50).min(960)..].iter().fold(0f32, |m, s| m.max(s.abs()));
            assert!(tail < 0.01, "{name}: still at {tail} just before the end");
        }
    }
}

#[test]
fn both_films() {
    let start = std::time::Instant::now();
    let hat = compose(&the_hat(), 11);
    let took = start.elapsed().as_secs_f64();
    println!("the hat took {took:.2}s, {:.2} LUFS", loudness(&hat));
    assert!(cfg!(debug_assertions) || took < 2.0);
    sound_is_clean("the hat", &the_hat(), &hat);
    assert!((loudness(&hat) + 16.0).abs() < 0.5);
    save("g-sound-the-hat.wav", &hat);
    let gift = compose_in(&the_gift(), 23, NIGHT);
    println!("the gift {:.2} LUFS", loudness(&gift));
    sound_is_clean("the gift", &the_gift(), &gift);
    assert!(loudness(&gift) < loudness(&hat) - 2.0, "nights are quieter");
    save("g-sound-the-gift.wav", &gift);
}

#[test]
fn the_click_detector_works() {
    let mut x = compose(&the_hat(), 11)[0].clone();
    for s in &mut x[300_000..] { *s += 0.03; }
    assert_eq!(clicks(&x).len(), 1);
}

#[test]
fn same_film_same_sound() {
    let (a, b) = (compose(&the_hat(), 11), std::thread::spawn(|| compose(&the_hat(), 11)).join().unwrap());
    assert!(a == b);
    assert!(a != compose(&the_hat(), 12));
}

#[test]
fn odd_films() {
    let still = |dur: f64, wind: f64| Timeline { dur, rate: 60.0, wind: vec![wind; (dur * 60.0) as usize + 1], shots: vec![(0.0, dur)], cues: vec![], steps: vec![], gifts: vec![] };
    let mut films = vec![
        ("nothing at all", Timeline::default()),
        ("no cues", still(6.0, 0.35)),
        ("half a second", still(0.5, 0.3)),
        ("one frame", still(1.0 / 24.0, 1.0)),
        ("an uneven length", still(7.123456, 0.0)),
        ("no wind data", Timeline { wind: vec![], rate: 0.0, ..still(4.0, 0.0) }),
        ("no shots", Timeline { shots: vec![], ..still(9.0, 0.2) }),
        ("broken numbers", Timeline {
            wind: vec![f64::NAN, 1.0, -3.0, f64::INFINITY], shots: vec![(f64::NAN, 2.0), (-1.0, 3.0), (0.0, 99.0)],
            cues: vec![cue(f64::NAN, "a", Act::Doze), cue(-1.0, "a", Act::Smile), cue(50.0, "a", Act::Leap), cue(3.99, "", Act::Startle)],
            steps: vec![(f64::NAN, at("a")), (99.0, at("a"))], ..still(4.0, 0.0)
        }),
    ];
    // A crowd that does everything at once, twice
    let who = |i: usize| format!("creature{i}");
    let acts = |i: usize| {
        let (hat, to) = (format!("hat{i}"), who(i + 1));
        vec![
            Act::Doze, Act::Wake, Act::Startle, Act::Smile, Act::Leap, Act::Lift, Act::Tumble, Act::Watch { target: hat.clone() }, Act::Wave { target: to.clone() },
            Act::Chase { target: hat.clone() }, Act::Catch { target: hat.clone() }, Act::Wear { target: hat.clone() }, Act::Give { target: hat, to: to.clone() }, Act::Glide { target: to },
            Act::Gust { power: 1.0, dur: 1.0 }, Act::Breeze { power: 0.9 }, title("Everyone, all together, now and for a very long time"), Act::Title { text: at("Everyone all together"), by_word: true },
        ]
    };
    let crowd: Vec<Cue> = [0.0, 5.0].iter().flat_map(|&t| (0..30).flat_map(move |i| acts(i).into_iter().map(move |a| cue(t, &who(i), a)))).collect();
    films.push(("a crowd", Timeline { cues: crowd, steps: (0..4000).map(|i| (i as f64 * 0.0025, who(i % 30))).collect(), ..still(10.0, 1.0) }));
    for (name, tl) in &films {
        for set in [Setting::default(), NIGHT, Setting { time: Time::Dawn, sea: false, open: true }] {
            let x = compose_in(tl, 7, set);
            sound_is_clean(name, tl, &x);
            println!("{name}, {:?}: {:.1} LUFS", set.time, loudness(&x));
        }
    }
}

#[test]
fn five_minutes() {
    let dur = 300.0;
    let wind = (0..=18000).map(|i| (0.3 + 0.35 * noise(i as f64 / 700.0, 0.5, 0.5)).max(0.05)).collect();
    let tl = Timeline { dur, rate: 60.0, wind, shots: (0..10).map(|i| (i as f64 * 30.0, 30.0)).collect(), cues: vec![cue(40.0, "fox", Act::Doze), cue(100.0, "fox", Act::Smile), cue(210.0, "moss", Act::Watch { target: at("sky") })], steps: vec![], gifts: vec![] };
    let start = std::time::Instant::now();
    let x = compose(&tl, 5);
    println!("five minutes took {:.1}s, {:.1} LUFS", start.elapsed().as_secs_f64(), loudness(&x));
    sound_is_clean("five minutes", &tl, &x);
    // There is music here and there, and there is room between
    let notes = read(&tl, 5, Setting::default()).notes;
    let mut starts: Vec<f64> = notes.iter().map(|n| n.at).collect();
    starts.push(dur);
    let longest = starts.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    println!("{} notes, longest rest {longest:.1}s", notes.len());
    assert!(notes.len() > 60 && notes.len() < 600 && (4.0..15.0).contains(&longest));
    if std::env::var("KEEP").is_ok() { save("g-sound-five-minutes.wav", &x); }
}

/// The story decides the harmony: worry while the hat is gone, home when it is caught or given
#[test]
fn music_follows_the_story() {
    let chord = |s: &Score, t: f64| s.chords.iter().rev().find(|c| c.0 <= t).unwrap().1;
    let hat = read(&the_hat(), 11, Setting::default());
    assert_eq!(chord(&hat, 1.0), Chord::Home);
    assert!((72..=151).all(|i| !matches!(chord(&hat, i as f64 / 10.0), Chord::Home)), "no rest while it is lost");
    assert_eq!(chord(&hat, 15.2), Chord::Home);
    assert_eq!(chord(&hat, 17.9), Chord::Home);
    let gift = read(&the_gift(), 23, NIGHT);
    // The hat lands at 14.3s: the chord leans until then, and comes home with it
    assert_eq!((chord(&gift, 1.0), chord(&gift, 12.5), chord(&gift, 14.25), chord(&gift, 14.35), chord(&gift, 20.9)), (Chord::Low, Chord::Lean, Chord::Lean, Chord::Home, Chord::Home));
    // Without word from the world it still comes home, at the usual time
    let alone = read(&Timeline { gifts: vec![], ..the_gift() }, 23, NIGHT);
    assert_eq!((chord(&alone, 12.5), chord(&alone, 14.1)), (Chord::Lean, Chord::Home));
    // Nobody finds it: the film ends without coming home
    let mut sad = the_hat();
    sad.cues.retain(|c| c.t < 9.0);
    assert_ne!(chord(&read(&sad, 11, Setting::default()), 17.9), Chord::Home);
}

#[test]
fn every_character_has_a_color_of_its_own() {
    let (hat, gift) = (read(&the_hat(), 11, Setting::default()), read(&the_gift(), 23, NIGHT));
    let colors = |s: &Score| { let mut c: Vec<_> = s.notes.iter().map(|n| n.voice.color).filter(|c| *c != Color::Tine).collect(); c.dedup(); c.sort_by_key(|c| *c as u8); c.dedup(); c };
    assert_eq!(colors(&gift), vec![Color::Wood, Color::Reed]);
    assert_eq!(colors(&hat), vec![Color::Whistle, Color::Wood], "pip sounds the same in both films");
}

/// Every single thing that can happen can be heard, and none of them sounds like another
#[test]
fn every_act_is_heard() {
    let acts: Vec<(&str, Act)> = vec![
        ("doze", Act::Doze), ("wake", Act::Wake), ("startle", Act::Startle), ("smile", Act::Smile), ("leap", Act::Leap), ("lift", Act::Lift), ("tumble", Act::Tumble),
        ("watch", Act::Watch { target: at("dot") }), ("wave", Act::Wave { target: at("dot") }), ("chase", Act::Chase { target: at("hat") }), ("catch", Act::Catch { target: at("hat") }),
        ("wear", Act::Wear { target: at("hat") }), ("give", Act::Give { target: at("hat"), to: at("dot") }), ("glide", Act::Glide { target: at("dot") }), ("title", title("Hello")),
        ("title by word", Act::Title { text: at("Hello you there"), by_word: true }),
    ];
    let mut heard: Vec<(&str, String)> = Vec::new();
    for (name, act) in acts {
        let tl = Timeline { dur: 6.0, rate: 60.0, wind: vec![0.1; 361], shots: vec![(0.0, 6.0)], cues: vec![cue(1.0, "pip", act)], steps: vec![], gifts: vec![] };
        let s = read(&tl, 1, Setting::default());
        let shape = format!("{:?}{:?}", s.notes.iter().map(|n| (n.at, n.pitch)).collect::<Vec<_>>(), s.sounds.iter().map(|b| b.kind).collect::<Vec<_>>());
        assert!(!s.notes.is_empty(), "{name} is silent");
        assert!(heard.iter().all(|h| h.1 != shape), "{name} sounds like something else");
        heard.push((name, shape));
        sound_is_clean(name, &tl, &compose(&tl, 1));
    }
}

/// The same steps are softer on the way to a friend than behind a hat
#[test]
fn a_walk_is_softer_than_a_chase() {
    let loud = |act: Act| {
        let tl = Timeline { dur: 4.0, rate: 60.0, wind: vec![0.1; 241], shots: vec![(0.0, 4.0)], cues: vec![cue(0.5, "pip", act)], steps: (0..10).map(|i| (1.0 + i as f64 * 0.18, at("pip"))).collect(), gifts: vec![] };
        let steps: Vec<f64> = read(&tl, 1, Setting::default()).sounds.iter().filter(|s| s.kind == crate::body::Kind::Step).map(|s| s.gain).collect();
        assert_eq!(steps.len(), 10);
        steps.iter().sum::<f64>()
    };
    let (walk, chase) = (loud(Act::Glide { target: at("dot") }), loud(Act::Chase { target: at("hat") }));
    assert!((0.4..0.75).contains(&(walk / chase)), "{walk:.2} against {chase:.2}");
}

/// Crickets sing in the usual breeze, whatever it is, and fall silent in a gust
#[test]
fn crickets_hush() {
    for breeze in [0.05, 0.3] {
        let wind = (0..=1200).map(|i| if (480..720).contains(&i) { 0.9 } else { breeze }).collect();
        let tl = Timeline { dur: 20.0, rate: 60.0, wind, ..Default::default() };
        // How loud their voices are in a stretch of time, against the same stretch by day
        let sing = |from: f64, to: f64| {
            let power = |set: Setting| {
                let mut bus = Mix::new(samples(&tl));
                air::blow(&mut bus, &tl, &[], 3, set);
                let mut f = [Filter::new(4350.0, 9.0); 3];
                let cut = &bus.dry[0][(from * SR) as usize..(to * SR) as usize];
                cut.iter().map(|s| f.iter_mut().fold(*s as f64, |x, f| f.band(x)).powi(2)).sum::<f64>()
            };
            power(NIGHT) / power(Setting::default())
        };
        let (before, gust, after) = (sing(1.0, 8.0), sing(8.4, 12.0), sing(16.0, 20.0));
        println!("breeze {breeze}: crickets {before:.1} before, {gust:.2} in the gust, {after:.1} after");
        assert!(before > 3.0 && after > 2.0, "they should sing");
        assert!(gust < 1.0, "nobody sings in a gust");
    }
}

/// Loudness of each second, one row per kind of sound, before the last step
#[test]
#[ignore = "prints a table to balance by"]
fn balance() {
    for (name, tl, seed, set) in [("hat", the_hat(), 11, Setting::default()), ("gift", the_gift(), 23, NIGHT)] {
        let full = read(&tl, seed, set);
        let part = |which: usize| {
            let mut s = Score { root: full.root, notes: vec![], pads: vec![], sounds: vec![], hushes: full.hushes.clone(), chords: vec![] };
            let mut bus = Mix::new(samples(&tl));
            match which {
                0 => s.notes = full.notes.iter().filter(|n| n.voice.color == Color::Tine).copied().collect(),
                1 => s.notes = full.notes.iter().filter(|n| n.voice.color != Color::Tine).copied().collect(),
                2 => s.pads = full.pads.clone(),
                3 => s.sounds = full.sounds.clone(),
                4 => air::blow(&mut bus, &tl, &full.hushes, seed, set),
                _ => { play(&mut bus, &full, seed); bus.dry.iter_mut().for_each(|d| d.fill(0.0)); }
            }
            if which < 4 { play(&mut bus, &s, seed); bus.wet.iter_mut().for_each(|w| w.fill(0.0)); }
            room::echo(bus, set.night())
        };
        let names = ["tines", "voices", "pads", "bodies", "air", "echo"];
        let parts: Vec<_> = (0..6).map(part).collect();
        println!("{name}: seconds, then LUFS");
        for (n, p) in names.iter().zip(&parts) {
            print!("{n:>7}");
            for c in 0..samples(&tl) / RATE as usize {
                let cut = |e: usize| p[e][c * RATE as usize..(c + 1) * RATE as usize].to_vec();
                print!("{:6.0}", loudness(&[cut(0), cut(1)]).max(-99.0));
            }
            println!();
        }
        println!("chords {:?}", full.chords.iter().map(|c| format!("{:.2} {:?}", c.0, c.1)).collect::<Vec<_>>());
        for n in &full.notes { print!("{:.2}:{:?}{:+} ", n.at, n.voice.color, n.pitch); }
        println!();
    }
}

/// Every instrument should sound about as loud as the thumb piano when asked for the same
#[test]
#[ignore = "prints a table to balance by"]
fn instruments() {
    for color in [Color::Tine, Color::Whistle, Color::Harp, Color::Felt, Color::Glass, Color::Wood, Color::Reed] {
        let v = Voice { color, bright: 1.0, pan: 0.0 };
        let level = |s: i32, len: f64| {
            let mut out = Vec::new();
            render(&Note { at: 0.0, pitch: step(s), len, vel: 0.1, pan: 0.0, room: 0.0, voice: v }, 146.83, 1, &mut out);
            out.resize(24000, 0.0);
            let x: Vec<f32> = out[..24000].iter().map(|x| *x as f32).collect();
            loudness(&[x.clone(), x])
        };
        println!("{color:?}: long {:.1} {:.1} {:.1}  short {:.1} {:.1}", level(4, 1.2), level(8, 1.2), level(12, 1.2), level(8, 0.2), level(12, 0.2));
    }
}
