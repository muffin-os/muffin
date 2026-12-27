//! This crate makes the picture that the compositor shows. [`stack`] holds the
//! surfaces in their fixed order. `Scene` draws them into one texture, and
//! `Screen` copies that texture to the display and draws the cursor on top.
//!
//! [`stack`] and [`fade`] have no device code, so they build and test on the
//! host. The types that draw exist only for muffin.

pub mod fade;
pub mod stack;

#[cfg(target_os = "muffin")]
mod canvas;
#[cfg(target_os = "muffin")]
mod scene;
#[cfg(target_os = "muffin")]
mod screen;

#[cfg(target_os = "muffin")]
pub use scene::Scene;
#[cfg(target_os = "muffin")]
pub use screen::{CursorLook, Screen};
