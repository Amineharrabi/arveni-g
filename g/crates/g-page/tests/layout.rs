//! What a designer would measure on a page, on the numbers before any pixel is drawn
use g_core::*;
use g_page::{layout::What, Layout};

fn page(settings: &str, things: &str, shots: &str) -> Layout {
    let src = format!("film \"T\"\nmake m {{\n  cup: ball(size: 1, of: metal)\n}}\nplace p {{\n  page: page({settings})\n{things}\n}}\n{shots}");
    let film = arveni::read(&src).unwrap_or_else(|p| panic!("{src}\n{}", p.iter().map(|p| format!("{p}\n")).collect::<String>()));
    Layout::new(&film).unwrap()
}
const ONE: &str = "shot a for 3s { }";
fn close(a: f64, b: f64) { assert!((a - b).abs() < 1e-6, "{a} is not {b}"); }
fn baseline(l: &Layout, name: &str, row: usize) -> f64 { let What::Text { at, .. } = &l.item(name).unwrap().what else { panic!() }; at[row][1] }
/// Left, top, right and bottom of all ink that is on the page
fn ink(s: &Sheet) -> [f64; 4] {
    s.over.iter().fold([1e9, 1e9, -1e9, -1e9], |r, i| match &i.shape {
        Form::Letter { outline, x, y, size } => outline.iter().flatten().fold(r, |r, p| { let (x, y) = (x + p[0] * size, y - p[1] * size); [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)] }),
        Form::Box { at, .. } => [r[0].min(at[0]), r[1].min(at[1]), r[2].max(at[2]), r[3].max(at[3])],
    })
}

#[test]
fn ink_starts_and_ends_exactly_at_the_margins() {
    for (word, size) in [("Light", 112.0), ("folds", 40.0), ("Ju", 300.0), ("129", 64.0)] {
        let at = |side: &str| ink(&page("margin: 120", &format!("a: text(\"{word}\", size: {size}) at {side} margin"), ONE).at(1.0));
        close(at("left")[0], 120.0);
        close(at("right")[2], 1800.0);
        assert!((at("top")[1] - 120.0).abs() <= 0.5, "baselines stand on whole pixels");
    }
    let l = page("margin: 100", "a: text(\"xxx\") at bottom margin", ONE);
    close(baseline(&l, "a", 0), 980.0);
}

#[test]
fn the_middle_is_the_middle_of_the_ink() {
    // Room after the last letter doesn't count, or spaced words would lean to the left
    for spacing in [0, 4, 30] {
        let i = ink(&page("", &format!("a: text(\"halo\", size: 260, spacing: {spacing}) in middle"), ONE).at(1.0));
        close((i[0] + i[2]) / 2.0, 960.0);
    }
}

#[test]
fn columns_are_equal_and_a_gap_apart() {
    let l = page("margin: 120, columns: 6, gap: 40", "a: rule in column 1\nb: rule in column 2\nc: rule in columns 5 to 6\nd: rule in left half\ne: rule in right half\nf: rule at top margin", ONE);
    let r = |n: &str| l.item(n).unwrap().rect;
    let wide = (1920.0 - 240.0 - 5.0 * 40.0) / 6.0;
    close(r("a")[0], 120.0); close(r("a")[2] - r("a")[0], wide); close(r("b")[0] - r("a")[2], 40.0);
    close(r("c")[2], 1800.0); close(r("c")[2] - r("c")[0], 2.0 * wide + 40.0);
    // Half a page is three of six columns
    close(r("d")[2], 120.0 + 3.0 * wide + 80.0); close(r("e")[0] - r("d")[2], 40.0);
    close(r("f")[0], 120.0); close(r("f")[2], 1800.0);
}

#[test]
fn lines_and_distances_go_from_baseline_to_letter() {
    let l = page("", "a: text(\"Light that / folds away.\", size: 112, line: 1.05) at left margin\nb: text(\"Hxx\", size: 50) 48 under a\nc: text(\"x\", size: 20) at right margin, on baseline of a\nd: rule(thick: 2) 30 above a", ONE);
    assert!((baseline(&l, "a", 1) - baseline(&l, "a", 0) - 117.6).abs() <= 0.5);
    let i = l.item("b").unwrap().rect;
    assert!((i[1] - baseline(&l, "a", 1) - 48.0).abs() <= 0.5, "{}", i[1]);
    close(i[0], 120.0); // under something means in its columns
    close(baseline(&l, "c", 0), baseline(&l, "a", 0));
    assert!((l.item("a").unwrap().rect[1] - l.item("d").unwrap().rect[3] - 30.0).abs() <= 0.5);
}

#[test]
fn nothing_moves_while_a_number_counts() {
    for (text, last) in [("410 g", 3), ("1,250 km", 5), ("4.5 kg", 3)] {
        let l = page("", &format!("a: text(\"{text}\", size: 90) at left margin"), "shot a for 4s {\n at 1s a: counts from 0 for 2s\n}");
        // The unit after the number, at any time
        let unit = |t: f64| -> Vec<f64> { l.at(t).over.iter().filter_map(|i| if let Form::Letter { x, .. } = i.shape { Some(x) } else { None }).collect::<Vec<_>>() };
        let end = unit(3.9);
        let far = |v: &Vec<f64>| v.iter().copied().fold(f64::MIN, f64::max);
        for k in 0..40 { close(far(&unit(k as f64 / 10.0)), far(&end)); }
        assert_eq!(end.len(), text.chars().filter(|c| *c != ' ').count(), "{last}");
        // It starts at nothing, and never gets wider than it ends
        assert!(unit(1.0).len() < end.len() || text.contains('.'));
        let left = ink(&l.at(3.9))[0];
        for k in 0..40 { assert!(ink(&l.at(k as f64 / 10.0))[0] >= left - 6.0); }
    }
}

#[test]
fn the_first_page_stands_and_later_things_come_and_go() {
    let l = page("", "a: text(\"one\") at left margin\nb: text(\"two\") at right margin\nc: text(\"under two\") under b\nm: m in left half", "shot x for 2s {\n shows: a\n}\nshot y for 3s {\n shows: b, c\n at 1s b: appears\n}\nshot z for 2s {\n shows: m\n}");
    let on = |t: f64| ink(&l.at(t));
    assert!(on(0.0)[0] < 960.0 && on(1.9)[2] < 960.0);
    assert!(on(2.4)[0] > 1e8, "the first text has gone, the second is not here yet");
    assert!(on(3.08)[0] > 1000.0);
    assert_eq!(l.at(3.05).over.len(), 3, "what is under something comes after it");
    assert_eq!(l.play.shown("m", 1.0), 0.0);
    assert_eq!(l.play.shown("m", 6.9), 1.0);
}

#[test]
fn text_can_be_read_on_any_page() {
    let l = page("color: snow", "a: text(\"one\")", "shot x for 2s { }\nshot y for 3s {\n page: turns #101010 for 0.5s\n}");
    let c = |t: f64| (l.at(t).over[0].color, l.at(t).color);
    assert!(c(1.0).0[0] < 0.2 && c(1.0).1[0] > 0.8);
    assert!(c(4.0).0[0] > 0.8 && c(4.0).1[0] < 0.1);
    assert!(l.complaints(&[]).is_empty());
}

#[test]
fn a_designer_finds_what_is_wrong() {
    let say = |things: &str, shots: &str| page("columns: 6", things, shots).complaints(&[("m".into(), [900.0, 100.0, 1500.0, 900.0])]);
    let one = |things: &str, word: &str| { let c = say(things, ONE); assert!(c.len() == 1 && c[0].1.contains(word), "{things}: {c:?}"); };
    one("a: text(\"Much too long for this\", size: 90) in column 1", "size of");
    one("a: text(\"One\", size: 90) at left margin\nb: text(\"Two\", size: 90) at left margin", "cover each other");
    one("a: text(\"One\", size: 90, color: snow) in middle", "nobody can see it");
    one("a: text(\"One\", size: 90) at bottom margin\nb: text(\"Two\", size: 90) 100 under a", "leaves the page");
    one("a: text(\"One\", size: 200) in middle\nm: m in right half", "cover each other");
    // Never at the same time is fine, and so is text on a panel
    assert!(say("a: text(\"One\", size: 90) at left margin\nb: text(\"Two\", size: 90) at left margin", "shot x for 2s {\n shows: a\n}\nshot y for 2s {\n shows: b\n}").is_empty());
    assert!(say("p: panel(tall: 300, color: ink) in columns 1 to 2\na: text(\"One\", size: 90, color: snow) in middle of p", ONE).is_empty());
}
