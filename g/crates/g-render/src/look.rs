//! What a look is: a temperament for the motion, and a way to draw a moment.
//! Each look lives in its own crate, so anyone can write one without touching the engine.
use crate::gpu::{Gpu, Res, Tex};
use g_core::{Motion, Stage, State};

pub struct LookInfo {
    pub name: &'static str,
    /// One line for people and models choosing a look
    pub doc: &'static str,
    pub motion: Motion,
    pub open: for<'a> fn(&'a Gpu, &'a dyn Stage) -> Res<Box<dyn Look + 'a>>,
}

impl LookInfo {
    /// Get ready to draw this world, on a page if that is where it is
    pub fn start<'a>(&self, gpu: &'a Gpu, stage: &'a dyn Stage) -> Res<Box<dyn Look + 'a>> {
        let look = (self.open)(gpu, stage)?;
        Ok(if stage.film().place.page.is_some() { Box::new(crate::page::Paged::new(gpu, look, stage.film().size)?) } else { look })
    }
}

/// If [`State::page`] is set there is no landscape: draw only the actors and their shadows, over its color, and leave that color as it is.
/// Text on the page is not the look's business.
pub trait Look {
    /// Draw one moment. `pose` counts drawings, not frames, because a look may hold each pose for several frames.
    fn draw(&mut self, state: &State, pose: u32) -> Res<()>;
    /// The finished picture: Rgba8Unorm, the size of the Gpu, readable
    fn output(&self) -> &Tex;
}
