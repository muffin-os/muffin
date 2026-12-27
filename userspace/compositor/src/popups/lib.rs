//! This crate holds the rules for the popups: where a popup is on the screen, which
//! popup has the keyboard, and which popups close together.

pub mod placement;
mod popups;

pub use popups::{InvalidParent, Popup, Popups};
