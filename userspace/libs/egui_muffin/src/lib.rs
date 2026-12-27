//! This crate runs egui in a window of the Muffin OS compositor.
//!
//! - [`Window`] connects to the compositor, gets a window texture, shows
//!   frames with `Damage` and `Finish`, and receives the events of the
//!   compositor.
//! - [`InputMapper`] turns the seat events of the compositor into egui events.
//! - [`Painter`] draws the egui meshes with virgl.
//! - [`App`] runs the event loop of a window: it waits for an event or for the repaint
//!   time that egui asks for, then runs, draws and shows one frame.
//!
//! ```ignore
//! let mut app = egui_muffin::App::open(640, 480)?;
//! loop {
//!     app.next_frame(|ui| {
//!         ui.label("Hello");
//!     })?;
//! }
//! ```

#[cfg(target_os = "muffin")]
mod app;
mod input;
#[cfg(any(target_os = "muffin", test))]
mod mesh;
#[cfg(target_os = "muffin")]
mod painter;
#[cfg(target_os = "muffin")]
mod window;

#[cfg(target_os = "muffin")]
pub use app::{App, FrameTimes};
pub use input::{InputMapper, WindowRect};
#[cfg(target_os = "muffin")]
pub use painter::{MAX_TEXTURE_SIDE, Painter};
#[cfg(target_os = "muffin")]
pub use window::Window;

#[cfg(target_os = "muffin")]
pub(crate) fn gfx_error(e: gfx::error::GfxError) -> std::io::Error {
    std::io::Error::other(format!("gfx {e:?}"))
}
