//! This crate draws the frame of a window: its border, its title bar, and the empty content
//! area that the user sees before the application is ready. It also draws the tooltip of the
//! close button.

#[cfg(target_os = "muffin")]
mod painter;
pub mod picture;
mod sizes;
mod tooltip;

#[cfg(target_os = "muffin")]
pub use painter::FramePainter;
pub use sizes::FrameSizes;
pub use tooltip::CloseTooltip;
