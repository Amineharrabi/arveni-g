//! What every part of G agrees on.
pub mod eyes;
pub mod math;
pub mod score;
pub mod state;
pub mod surface;
pub use eyes::{EyeState, MouthState};
pub use math::*;
pub use score::*;
pub use state::*;
pub use surface::*;
