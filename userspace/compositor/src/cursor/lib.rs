//! This crate is the mouse cursor of the compositor. It holds the pointer
//! state and makes the picture of each cursor shape. It has no device code, so
//! it builds and tests on the host.

mod figure;
#[cfg(test)]
mod pictures;
pub mod pointer;
pub mod sprite;

use compositor_protocol::seat::CursorShape;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    /// The hotspot of the shape is at this pixel of the screen.
    pub position: (u32, u32),
    /// `None` hides the cursor.
    pub shape: Option<CursorShape>,
}
