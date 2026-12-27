//! The parts of the notifications client without device code.
//!
//! - [`center`] holds all notifications and decides which of them are on the screen.
//! - [`card`] draws one notification.
//! - [`toast`] draws one notification on its own surface and counts its time.

pub mod card;
pub mod center;
#[cfg(test)]
mod testing;
pub mod toast;
