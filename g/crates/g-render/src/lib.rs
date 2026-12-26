//! Turns a [`g_core::State`] into pixels.
//!
//! [`gpu`] talks to the card and [`look`] says what a look is. The rest is shared by looks:
//! [`shade`] has light and color, [`solid`] has meshes, shadows and the plainly lit world, [`text`] has letters.
//! [`page`] puts what a look draws onto a flat page.
//! [`clay`] is the plainest look: that lit world, shown as it is.
pub mod clay;
pub mod gpu;
pub mod look;
pub mod page;
pub mod shade;
pub mod solid;
pub use g_page::text;
