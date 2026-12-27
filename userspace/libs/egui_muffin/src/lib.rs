//! This crate runs egui in a window of the Muffin OS compositor.
//!
//! - [`Surface`] gets a texture for each size of the surface, shows frames with
//!   `Damage` and `Finish`, and receives the events of the compositor.
//! - [`Window`] is a surface with a title and commands. [`WindowOptions`] has the data
//!   of a new window.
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
mod cursor;
#[cfg(target_os = "muffin")]
mod frame_loop;
mod input;
#[cfg(any(target_os = "muffin", test))]
mod mesh;
#[cfg(target_os = "muffin")]
mod painter;
#[cfg(target_os = "muffin")]
mod surface;
#[cfg(target_os = "muffin")]
mod window;

#[cfg(target_os = "muffin")]
pub use app::App;
pub use compositor_protocol::layer::{
    ActivateEvent, Anchor, Bounds, Edge, ExclusiveZone, KeyboardMode, Layer, LayerOptions,
    LayerRole, Placement, ScreenRect,
};
pub use compositor_protocol::popup::{PopupKind, Side};
pub use compositor_protocol::seat::InputSerial;
pub use compositor_protocol::shell::{
    FillPosition, FocusedWindow, ShellClient, ShellState, ShellWindow, Snapshot, WindowId,
    Workspace,
};
pub use compositor_protocol::window::{ScreenRect, WindowCommand};
pub use cursor::request_progress_cursor;
#[cfg(target_os = "muffin")]
pub use frame_loop::FrameTimes;
pub use input::{InputMapper, WindowRect};
#[cfg(target_os = "muffin")]
pub use painter::{MAX_TEXTURE_SIDE, Painter};
#[cfg(target_os = "muffin")]
pub use popup::{Popup, PopupOutput};
#[cfg(target_os = "muffin")]
pub use shell_view::ShellView;
#[cfg(target_os = "muffin")]
pub use surface::Surface;
#[cfg(target_os = "muffin")]
pub use window::{Window, WindowOptions, screen_size_px};

#[cfg(target_os = "muffin")]
pub(crate) fn gfx_error(e: gfx::error::GfxError) -> std::io::Error {
    std::io::Error::other(format!("gfx {e:?}"))
}
