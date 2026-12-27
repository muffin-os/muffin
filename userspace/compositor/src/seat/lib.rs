//! This crate is the seat of the compositor: the keyboard and the mouse of the
//! user. [`Seat`] holds the pointer and the focus, and it selects the window
//! that gets each input event. It has no device code, so it builds and tests on
//! the host.

mod routing;

pub use routing::{Seat, Windows};
