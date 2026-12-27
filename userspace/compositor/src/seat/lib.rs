//! This crate is the seat of the compositor: the keyboard and the mouse of the
//! user. [`Seat`] holds the pointer and the focus, and it selects the surface
//! that gets each input event. `open_input` gives the events of the input
//! devices.
//!
//! [`Seat`] has no device code, so it builds and tests on the host. The part
//! that reads the devices exists only for muffin.

#[cfg(target_os = "muffin")]
mod devices;
mod routing;

#[cfg(target_os = "muffin")]
pub use devices::{InputForwarder, InputReader, open_input};
pub use routing::{PressedKey, Routing, Seat, Surfaces, WindowManagement};
