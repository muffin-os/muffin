//! This crate holds the rules for the layer surfaces: where a surface is on the
//! screen, which surface hides a different one, and which surface a role activation
//! selects.

mod layers;
mod placement;

pub use layers::Layers;
