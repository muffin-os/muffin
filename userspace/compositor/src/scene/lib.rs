//! This crate makes the picture that the compositor shows. `Scene` draws the surfaces of a
//! [`stack::SurfaceStack`] into one texture. `Screen` copies that texture to the display and draws
//! the cursor on top, so a movement of the cursor does not draw the surfaces again.

pub mod fade;
pub mod outline;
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
