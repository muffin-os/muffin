// The host tests also build this crate, and only muffin has the input devices.
#[cfg(target_os = "muffin")]
mod devices;
mod routing;
mod waiting_keys;

#[cfg(target_os = "muffin")]
pub use devices::{InputForwarder, InputReader, open_input};
pub use routing::{
    Dismissed, FramePart, PointerTarget, PressedKey, Routing, Seat, Surfaces, WindowManagement,
};
pub use waiting_keys::{Awaited, WaitingKeys};
