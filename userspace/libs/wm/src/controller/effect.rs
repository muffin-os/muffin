use crate::layout::{Rect, Tile, WindowId};
use crate::workspace::Snapshot;

/// The effects of one input have the order of the variants. The compositor
/// applies all of them before it draws the next frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// The window stays until the compositor calls
    /// [`Controller::close_window`].
    ///
    /// [`Controller::close_window`]: super::Controller::close_window
    RequestClose(WindowId),
    /// A window that closed does not get this effect.
    Hide(WindowId),
    /// A hidden window also gets this effect, so that its application can draw
    /// the new size before the window appears.
    Place(Tile),
    /// A new window is hidden until this effect or [`Effect::FadeIn`].
    Show(WindowId),
    /// Shows a new window that an application opened by itself. If a different
    /// window hides the new window at first, it later gets [`Effect::Show`].
    FadeIn(WindowId),
    /// Tells which window covers the full screen. The compositor hides the menu
    /// bar while there is such a window.
    FullScreen(Option<WindowId>),
    /// With `None`, no window gets the keys.
    Focus(Option<WindowId>),
    /// With `None`, the element below the pointer selects the shape.
    Cursor(Option<CursorShape>),
    /// The place that the dragged window gets after the release. With `None`, a
    /// release does not move a window.
    DropOutline(Option<Rect>),
    Snapshot(Snapshot),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    ResizeHorizontal,
    ResizeVertical,
    Move,
    NotAllowed,
}
