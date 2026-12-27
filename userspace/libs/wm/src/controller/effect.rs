use crate::layout::{FillPosition, Tile, WindowId};
use crate::workspace::{ApplicationId, WorkspaceCell};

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
    /// Draws the outline of the place that the dragged window gets after the
    /// release. With `None`, no outline is on the screen.
    DropOutline(Option<Rect>),
    Snapshot(Snapshot),
}

/// The data of the window management that the menu bar shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// One cell for each workspace that exists, in the order of the numbers.
    pub workspaces: Vec<WorkspaceCell>,
    /// `None` if the workspace on the screen has no window.
    pub focused_window: Option<FocusedWindow>,
    /// `None` if no window fills the workspace on the screen.
    pub fill_position: Option<FillPosition>,
}

/// The window that has the focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusedWindow {
    pub window: WindowId,
    pub title: String,
    pub application: ApplicationId,
}
