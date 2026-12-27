//! This crate draws the frame of a window: its border, its title bar, and the empty content
//! area that the user sees before the application is ready.
//!
//! - [`FrameSizes`] divides the tile of a window into its parts.
//! - [`picture`] draws a frame with the style and the icons of `muffin_ui`.
//! - `FramePainter` draws into the textures of the compositor.
//!
//! `FramePainter` exists only for muffin. The other parts have no device code, so they build
//! and test on the host.

#[cfg(target_os = "muffin")]
mod painter;
pub mod picture;
mod sizes;

#[cfg(target_os = "muffin")]
pub use painter::FramePainter;
pub use sizes::FrameSizes;
