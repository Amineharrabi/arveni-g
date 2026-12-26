//! What is on the palette at each time of day. Grass and leaves are mixed by hand, because a single
//! green made darker and lighter never looks like paint.
use arveni::model::{Cover, Time};
use g_core::*;
use g_render::shade::{Palette, Ramp};

fn mixed(c: [&str; 5]) -> Ramp { c.map(hex) }

pub fn palette(stage: &dyn Stage) -> Palette {
    let mut p = Palette::here(stage);
    let (grass, leaf) = match stage.sky().time {
        Time::Dusk => {
            (p.shadow, p.light) = (hex("#2a2a5e"), hex("#ffd382"));
            p.set(Mat::Bark, "#7d4b3c").set(Mat::Headland, "#83709f");
            (["#1c3047", "#285350", "#4f7a42", "#8f9847", "#e2b763"], ["#1b2c45", "#27504c", "#4d7a3c", "#a59a3c", "#f6cc5c"])
        }
        Time::Dawn => (["#3a4470", "#47706f", "#749a5a", "#b3b867", "#f6d99a"], ["#33406b", "#3f6c68", "#6a9552", "#b2b65c", "#fbe294"]),
        Time::Day => (["#1f4a63", "#2c6e58", "#5f9a3e", "#a5bf49", "#eee07c"], ["#1c4360", "#26664f", "#4c8a39", "#8fb03f", "#e6dc6c"]),
        Time::Night => (["#0f1c45", "#153258", "#22535f", "#3f7a78", "#93bdb4"], ["#0e1a40", "#132e53", "#1f4f59", "#3a746c", "#8fbcac"]),
    };
    // Sand and snow keep the shared mix
    if stage.cover() == Cover::Grass { p.mixed.push((Mat::Grass, mixed(grass))); }
    p.mixed.push((Mat::Leaf, mixed(leaf)));
    p
}
