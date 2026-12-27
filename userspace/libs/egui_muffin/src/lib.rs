//! This crate runs egui in a window or in a layer surface of the Muffin OS
//! compositor, and in the popups on it.
//!
//! - [`Painter`] draws the egui meshes with virgl.
//! - [`App`] runs the event loop of a window: it waits for an event or for the repaint
//!   time that egui asks for, then runs, draws and shows one frame.
//! - [`LayerApp`] runs the same event loop for a layer surface, for example the menu bar.
//!   [`wait_for_layers`] is for a program with more than one layer surface.
//! - [`Popup`] shows a menu or a tooltip next to a part of a surface.
//! - [`ShellView`] shows the windows and the workspaces to the UI code of a layer surface,
//!   and [`ShellClient`] sends the commands for them.
//!
//! ```ignore
//! let mut app = egui_muffin::App::open()?;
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
#[cfg(target_os = "muffin")]
mod layer;
#[cfg(target_os = "muffin")]
mod layer_app;
#[cfg(any(target_os = "muffin", test))]
mod mesh;
#[cfg(target_os = "muffin")]
mod painter;
#[cfg(any(target_os = "muffin", test))]
mod pending;
#[cfg(target_os = "muffin")]
mod popup;
#[cfg(any(target_os = "muffin", test))]
mod shell_view;
#[cfg(target_os = "muffin")]
mod surface;
#[cfg(any(target_os = "muffin", test))]
mod textures;
#[cfg(any(target_os = "muffin", test))]
mod type_ahead;
#[cfg(target_os = "muffin")]
mod viewport;
#[cfg(target_os = "muffin")]
mod window;

#[cfg(target_os = "muffin")]
pub use app::App;
pub use compositor_protocol::layer::{
    ActivateEvent, Anchor, Bounds, Edge, ExclusiveZone, KeyboardMode, Layer, LayerOptions,
    LayerRole, NOTIFICATION_LIST_ACTION, Placement,
};
pub use compositor_protocol::popup::{PopupKind, Side};
pub use compositor_protocol::seat::InputSerial;
pub use compositor_protocol::shell::{
    FillPosition, FocusedWindow, NOTIFICATION_COUNT_KEY, ShellClient, ShellState, ShellWindow,
    Snapshot, WindowId, Workspace,
};
pub use compositor_protocol::window::{ScreenRect, WindowCommand};
pub use cursor::request_progress_cursor;
#[cfg(target_os = "muffin")]
pub use frame_loop::FrameTimes;
pub use input::{InputMapper, WindowRect};
#[cfg(target_os = "muffin")]
pub use layer_app::{LayerApp, wait_for_layers};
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
