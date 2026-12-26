//! Flat pages. A script says where things are in words, and this turns the words into exact places.
//!  text   - letters as shapes
//!  layout - the grid, and where everything is on it
//!  play   - what is there when, and what changes meanwhile
pub mod layout;
mod play;
pub mod text;

pub use layout::{Layout, Region};
