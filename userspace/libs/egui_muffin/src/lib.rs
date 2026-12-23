//! This crate runs egui in a window of the Muffin OS compositor.
//!
//! - [`Window`] connects to the compositor, gets a window texture and shows
//!   frames with `Damage` and `Finish`.
//! - [`InputMapper`] turns libinput events into egui events. The compositor
//!   does not forward input, so the app reads `/dev/input` through
//!   [`InputSource`] and follows the compositor pointer model.
//! - [`Painter`] draws the egui meshes with virgl.
//! - [`App`] runs the event loop: it waits for input or for the repaint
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
mod source;
#[cfg(target_os = "muffin")]
mod window;

#[cfg(target_os = "muffin")]
pub use app::{App, FrameTimes};
pub use input::{InputMapper, WindowRect};
#[cfg(target_os = "muffin")]
pub use painter::{MAX_TEXTURE_SIDE, Painter};
#[cfg(target_os = "muffin")]
pub use source::InputSource;
#[cfg(target_os = "muffin")]
pub use window::Window;

#[cfg(target_os = "muffin")]
pub(crate) fn gfx_error(e: gfx::error::GfxError) -> std::io::Error {
    std::io::Error::other(format!("gfx {e:?}"))
}
