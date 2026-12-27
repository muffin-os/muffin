use std::fmt;

use muffin_settings::WorkspaceNumber;

use super::WindowDescription;
use crate::layout::WindowId;

/// The data of the window management for the system clients, for example the menu
/// bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub(crate) workspaces: Vec<WorkspaceCell>,
    pub(crate) active_workspace: WorkspaceNumber,
    pub(crate) focused_window: Option<FocusedWindow>,
}

impl Snapshot {
    /// The workspaces that exist, in the order of their numbers.
    pub fn workspaces(&self) -> &[WorkspaceCell] {
        &self.workspaces
    }

    /// The workspace on the screen. [`Snapshot::workspaces`] contains it.
    pub fn active_workspace(&self) -> WorkspaceNumber {
        self.active_workspace
    }

    /// `None` if the active workspace has no window.
    pub fn focused_window(&self) -> Option<&FocusedWindow> {
        self.focused_window.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceCell {
    pub number: WorkspaceNumber,
    /// The windows have the order of [`Layout::windows`].
    ///
    /// [`Layout::windows`]: crate::layout::Layout::windows
    pub windows: Vec<WindowId>,
    /// `true` while a window of the workspace has a mark. A window has a mark
    /// after an application opened it by itself. The window loses the mark when
    /// its workspace appears on the screen, when it leaves the workspace, or when
    /// it later gets the focus while the workspace is on the screen.
    pub needs_attention: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusedWindow {
    pub window: WindowId,
    pub description: WindowDescription,
    /// `None` if the window does not fill the workspace.
    pub fill_position: Option<FillPosition>,
}

/// The place of the window that fills the workspace in the order of all windows
/// there. The [`Display`](fmt::Display) form is, for example, `1 of 3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FillPosition {
    index: usize,
    window_count: usize,
}

impl FillPosition {
    /// `None` if no window of `windows` fills the workspace.
    pub fn find<Window>(
        windows: &[Window],
        fills_workspace: impl Fn(&Window) -> bool,
    ) -> Option<FillPosition> {
        Some(FillPosition {
            index: windows.iter().position(fills_workspace)?,
            window_count: windows.len(),
        })
    }
}

impl fmt::Display for FillPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} of {}", self.index + 1, self.window_count)
    }
}
