//! The workspaces of one display and the focused window of each workspace.
//!
//! A workspace exists while it has a window or while it is on the screen.
//!
//! ```
//! use muffin_settings::{TilingLayout, WorkspaceNumber};
//! use muffin_wm::layout::{Geometry, Rect, Spacing, WindowId};
//! use muffin_wm::workspace::{
//!     ApplicationId, DisplayId, NewWindow, OpenedBy, WindowDescription, Workspaces,
//! };
//!
//! let geometry = Geometry {
//!     work_area: Rect { x: 0, y: 28, width: 1280, height: 772 },
//!     spacing: Spacing { gap: 4, border: 2 },
//! };
//! let mut workspaces = Workspaces::new(DisplayId(0), TilingLayout::Dwindle, geometry);
//! workspaces.open_window(NewWindow {
//!     id: WindowId(1),
//!     description: WindowDescription {
//!         application: ApplicationId("terminal".to_owned()),
//!         title: "Terminal".to_owned(),
//!     },
//!     opened_by: OpenedBy::User,
//! })?;
//! let second = WorkspaceNumber::new(2).unwrap();
//! workspaces.move_focused_window(second);
//!
//! assert_eq!(workspaces.focused_window(), None);
//! workspaces.go_to(second);
//! assert_eq!(workspaces.focused_window(), Some(WindowId(1)));
//! # Ok::<(), muffin_wm::layout::LayoutError>(())
//! ```

mod snapshot;
#[cfg(test)]
mod tests;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;

use muffin_settings::{Direction, TilingLayout, WorkspaceNumber};
pub use snapshot::{FillPosition, FocusedWindow, Snapshot, WorkspaceCell};

use crate::layout::{Direction, Geometry, Layout, LayoutError, LayoutKind, WindowId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DisplayId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ApplicationId(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowDescription {
    pub application: ApplicationId,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWindow {
    pub id: WindowId,
    pub description: WindowDescription,
    pub opened_by: OpenedBy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenedBy {
    User,
    Application,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlacedWindow {
    pub(crate) tile: Tile,
    pub(crate) is_visible: bool,
}

/// The windows of one workspace.
#[derive(Debug, Clone)]
pub struct Workspace {
    display: DisplayId,
    /// Only the focused window can fill the workspace. Thus a hidden window
    /// never gets the keys.
    layout: Layout,
    /// A window of `layout`. `None` only if `layout` has no window.
    focused: Option<WindowId>,
    /// The focused window covers the full screen. `false` if no window has the
    /// focus.
    is_full_screen: bool,
}

impl Focus {
    fn on(window: WindowId) -> Focus {
        Focus {
            window,
            fills_workspace: false,
            is_full_screen: false,
        }
    }

    pub(crate) fn window(self) -> WindowId {
        self.window
    }

    pub(crate) fn full_screen_window(self) -> Option<WindowId> {
        self.is_full_screen.then_some(self.window)
    }

    fn filled_window(self) -> Option<WindowId> {
        self.fills_workspace.then_some(self.window)
    }

    fn hides_other_windows(self) -> bool {
        self.fills_workspace || self.is_full_screen
    }

    fn hides(self, window: WindowId) -> bool {
        window != self.window && self.hides_other_windows()
    }

    fn bounds_of(self, tile: Tile, screen_bounds: Rect, fill_bounds: Rect) -> Rect {
        let is_focused = tile.window == self.window;
        if is_focused && self.is_full_screen {
            screen_bounds
        } else if is_focused && self.fills_workspace {
            fill_bounds
        } else {
            tile.bounds
        }
    }

    fn move_to(&mut self, window: WindowId) {
        if self.window != window {
            *self = Focus {
                fills_workspace: self.fills_workspace,
                ..Focus::on(window)
            };
        }
    }

    fn set_full_screen(&mut self, window: WindowId, is_full_screen: bool) {
        if self.window == window {
            self.is_full_screen = is_full_screen;
        }
    }

    fn toggle_fill(&mut self) {
        if self.is_full_screen {
            self.is_full_screen = false;
        } else {
            self.fills_workspace = !self.fills_workspace;
        }
    }
}

#[derive(Debug, Clone)]
struct Workspace {
    layout: Layout,
    focus: Focus,
    windows_with_attention: HashSet<WindowId>,
}

impl Workspace {
    fn new(tiling: TilingLayout, geometry: Geometry, first_window: WindowId) -> Workspace {
        Workspace {
            layout,
            focused: None,
            attention: HashSet::new(),
        }
    }

    /// The display on which the workspace started. The workspace stays on that
    /// display.
    pub fn display(&self) -> DisplayId {
        self.display
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// The window that has the focus while the workspace is on the screen.
    /// `None` only if the workspace has no window.
    pub fn focused_window(&self) -> Option<WindowId> {
        self.focused
    }

    fn has_windows(&self) -> bool {
        self.focused.is_some()
    }

    fn contains(&self, window: WindowId) -> bool {
        self.layout.windows().contains(&window)
    }

    fn cell(&self, number: WorkspaceNumber, is_active: bool) -> WorkspaceCell {
        WorkspaceCell {
            number,
            windows: self.layout.windows(),
            needs_attention: !self.windows_with_attention.is_empty(),
        }
    }

    fn focused_window(&self, descriptions: &HashMap<WindowId, WindowDescription>) -> FocusedWindow {
        let filled = self.focus.filled_window();
        FocusedWindow {
            window: self.focus.window,
            description: descriptions[&self.focus.window].clone(),
            fill_position: FillPosition::find(&self.layout.windows(), |&window| {
                filled == Some(window)
            }),
        }
    }

    fn placed_windows(
        &self,
        screen_bounds: Rect,
        is_active: bool,
    ) -> impl Iterator<Item = PlacedWindow> {
        let fill_bounds = self.layout.work_area_inside_edge_gap();
        self.layout
            .tiles()
            .into_iter()
            .map(move |tile| PlacedWindow {
                tile: Tile {
                    bounds: self.focus.bounds_of(tile, screen_bounds, fill_bounds),
                    ..tile
                },
                is_visible: is_active && !self.focus.hides(tile.window),
            })
    }

    fn tiled_layout(&self) -> Option<&Layout> {
        (!self.focus.hides_other_windows()).then_some(&self.layout)
    }

    fn tiled_layout_mut(&mut self) -> Option<&mut Layout> {
        (!self.focus.hides_other_windows()).then_some(&mut self.layout)
    }

    fn insert_and_focus(&mut self, window: WindowId) -> Result<(), LayoutError> {
        self.insert(window, self.focus.window)?;
        self.focus_window(window);
        Ok(())
    }

    fn window_of_same_application_or_largest(
        &self,
        is_same_application: impl Fn(&WindowId) -> bool,
    ) -> WindowId {
        self.layout
            .windows()
            .into_iter()
            .find(is_same_application)
            .unwrap_or_else(|| self.layout.largest_window())
    }

    fn insert(&mut self, window: WindowId, target: WindowId) -> Result<(), LayoutError> {
        self.layout.insert(window, target)?;
        self.focus.fills_workspace = false;
        Ok(())
    }

    fn remove(&mut self, window: WindowId, is_active: bool) -> Result<(), LayoutError> {
        let successor = self.layout.remove(window)?;
        self.windows_with_attention.remove(&window);
        if self.focus.window == window {
            self.focus = Focus::on(successor);
            // On a hidden workspace, the user does not see the window that gets the focus,
            // so its mark stays.
            if is_active {
                self.windows_with_attention.remove(&successor);
            }
        }
        self.focused = successor;
        Ok(successor)
    }

    /// Gives the focus to `window`, a window of this workspace. In the fill
    /// state, `window` then fills the workspace.
    fn focus(&mut self, window: WindowId) {
        if self.focused != Some(window) {
            self.is_full_screen = false;
        }
        self.windows_with_attention.remove(&window);
    }

    fn neighbor_of_focused(&self, direction: Direction) -> Option<WindowId> {
        let neighbor = match self.focus.filled_window() {
            Some(filled) => self.layout.neighbor_in_order(filled, direction),
            None => self.layout.neighbor(self.focus.window, direction),
        };
        neighbor.expect("the focused window is in the layout")
    }

    fn focus_neighbor(&mut self, direction: Direction) {
        if let Some(neighbor) = self.neighbor_of_focused(direction) {
            self.focus_window(neighbor);
        }
    }

    fn exchange_focused_with_neighbor(&mut self, direction: Direction) {
        if let Some(neighbor) = self.neighbor_of_focused(direction) {
            self.layout
                .exchange(self.focus.window, neighbor)
                .expect("the two windows are in the layout");
        }
    }

    fn move_edge_of_focused(&mut self, axis: Axis, delta: i32) {
        let focused = self.focus.window;
        if let Some(layout) = self.tiled_layout_mut() {
            layout
                .move_edge(focused, axis, delta)
                .expect("the focused window is in the layout");
        }
    }
}

/// All workspaces of one display.
///
/// A method that takes the id of an open window returns
/// [`LayoutError::UnknownWindow`] if no workspace has that window. A method that
/// acts on the focused window does nothing while the active workspace has no
/// window.
#[derive(Debug, Clone)]
pub struct Workspaces {
    display: DisplayId,
    tiling: TilingLayout,
    geometry: Geometry,
    active_number: WorkspaceNumber,
    previous_number: Option<WorkspaceNumber>,
    workspaces_with_windows: BTreeMap<WorkspaceNumber, Workspace>,
    descriptions: HashMap<WindowId, WindowDescription>,
}

impl Workspaces {
    const FIRST_NUMBER: WorkspaceNumber = WorkspaceNumber::new(1).unwrap();

    pub fn new(display: DisplayId, tiling: TilingLayout, geometry: Geometry) -> Workspaces {
        Workspaces {
            display,
            tiling,
            geometry,
            active_number: Self::FIRST_NUMBER,
            previous_number: None,
            workspaces_with_windows: BTreeMap::new(),
            descriptions: HashMap::new(),
        }
    }

    pub fn display(&self) -> DisplayId {
        self.display
    }

    pub fn set_geometry(&mut self, geometry: Geometry) {
        self.geometry = geometry;
        for workspace in self.workspaces_with_windows.values_mut() {
            workspace.layout.set_geometry(geometry);
        }
    }

    pub fn set_tiling(&mut self, tiling: TilingLayout) {
        self.tiling = tiling;
        for workspace in self.workspaces_with_windows.values_mut() {
            workspace.layout.set_tiling(tiling);
        }
    }

    pub fn active_number(&self) -> WorkspaceNumber {
        self.active_number
    }

    /// The application of `window`. `None` if no workspace has `window`.
    pub fn application(&self, window: WindowId) -> Option<&ApplicationId> {
        self.applications.get(&window)
    }

    pub(crate) fn focus(&self) -> Option<Focus> {
        Some(self.active()?.focus)
    }

    /// The layout of the active workspace. `None` if the user does not see its
    /// tiles, for example while a window is in full screen.
    pub fn tiled_layout(&self) -> Option<&Layout> {
        self.active()?.tiled_layout()
    }

    pub(crate) fn is_on_active_workspace(&self, window: WindowId) -> bool {
        self.active()
            .is_some_and(|workspace| workspace.layout.contains(window))
    }

    pub(crate) fn placed_windows(&self, screen_bounds: Rect) -> Vec<PlacedWindow> {
        self.workspaces_with_windows
            .iter()
            .flat_map(|(&number, workspace)| {
                workspace.placed_windows(screen_bounds, number == self.active_number)
            })
            .collect()
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            workspaces: self.cells(),
            active_workspace: self.active_number,
            focused_window: self
                .active()
                .map(|workspace| workspace.focused_window(&self.descriptions)),
        }
    }

    fn cells(&self) -> Vec<WorkspaceCell> {
        let mut cells: Vec<_> = self
            .workspaces_with_windows
            .iter()
            .map(|(&number, workspace)| workspace.cell(number))
            .collect();
        if let Err(index) = cells.binary_search_by_key(&self.active_number, |cell| cell.number) {
            let empty = WorkspaceCell {
                number: self.active_number,
                windows: Vec::new(),
                needs_attention: false,
            };
            cells.insert(index, empty);
        }
        cells
    }

    pub fn go_to(&mut self, number: WorkspaceNumber) {
        if number == self.active_number {
            return;
        }
        self.previous_number = Some(mem::replace(&mut self.active_number, number));
        if let Some(workspace) = self.active_mut() {
            workspace.windows_with_attention.clear();
        }
    }

    /// Shows the workspace that was on the screen before. A second call goes
    /// back again. Does nothing if only one workspace was on the screen.
    pub fn go_to_previous(&mut self) {
        if let Some(number) = self.previous_number {
            self.go_to(number);
        }
    }

    /// Puts a new window on the active workspace. [`Layout::insert`] gives its
    /// place.
    ///
    /// For a window that the user opens, the target is the focused window. The
    /// new window gets the focus.
    ///
    /// For a window that an application opens by itself, the target is the first
    /// window of the same application. If the workspace has no such window, the
    /// target is the largest window. The new window gets the focus only if the
    /// workspace has no other window.
    ///
    /// The result is [`LayoutError::DuplicateWindow`] if a workspace has the
    /// window already.
    pub fn open_window(&mut self, window: NewWindow) -> Result<(), LayoutError> {
        let NewWindow {
            id,
            description,
            opened_by,
        } = window;
        if self.descriptions.contains_key(&id) {
            return Err(LayoutError::DuplicateWindow(id));
        }
        match opened_by {
            OpenedBy::User => self.insert_and_focus(self.active_number, id)?,
            OpenedBy::Application => self.insert_with_attention(id, &description.application)?,
        }
        self.descriptions.insert(id, description);
        Ok(())
    }

    /// If the window had the focus of its workspace, the window that gets its
    /// place gets the focus.
    pub fn close_window(&mut self, window: WindowId) -> Result<(), LayoutError> {
        self.remove(window)?;
        self.descriptions.remove(&window);
        Ok(())
    }

    pub fn set_title(&mut self, window: WindowId, title: String) -> Result<(), LayoutError> {
        let description = self.descriptions.get_mut(&window);
        description.ok_or(LayoutError::UnknownWindow(window))?.title = title;
        Ok(())
    }

    /// If `window` is on a different workspace, that workspace appears on the
    /// screen.
    pub fn focus_window(&mut self, window: WindowId) -> Result<(), LayoutError> {
        let (number, workspace) = self.workspace_of(window)?;
        workspace.focus_window(window);
        self.go_to(number);
        Ok(())
    }

    /// Gives the focus to the neighbor of the focused window in `direction`,
    /// which [`Layout::neighbor`] selects. If the focused window fills the
    /// workspace, [`Layout::neighbor_in_order`] selects the neighbor, which then
    /// fills the workspace.
    pub fn focus_neighbor(&mut self, direction: Direction) {
        if let Some(workspace) = self.active_mut() {
            workspace.focus_neighbor(direction);
        }
    }

    /// Exchanges the positions of the focused window and the neighbor that
    /// [`Workspaces::focus_neighbor`] selects. The focus does not change.
    pub fn exchange_focused_with_neighbor(&mut self, direction: Direction) {
        if let Some(workspace) = self.active_mut() {
            workspace.exchange_focused_with_neighbor(direction);
        }
    }

    /// Moves the edge of the focused window that [`Layout::move_edge`] selects.
    /// Does nothing while one window hides the others.
    pub fn move_edge_of_focused(&mut self, axis: Axis, delta: i32) {
        if let Some(workspace) = self.active_mut() {
            workspace.move_edge_of_focused(axis, delta);
        }
    }

    /// [`Layout::move_split`] gives the rules. The result is `None` if
    /// [`Workspaces::tiled_layout`] does not have `split`.
    pub fn move_split(&mut self, split: SplitId, delta: i32) -> Option<i32> {
        self.active_mut()?
            .tiled_layout_mut()?
            .move_split(split, delta)
    }

    /// [`Layout::drop_window`] gives the rules. Does nothing while one window
    /// hides the others on the active workspace.
    pub fn drop_window(&mut self, dragged: WindowId, point: Point) -> Result<(), LayoutError> {
        if let Some(layout) = self.active_mut().and_then(Workspace::tiled_layout_mut) {
            layout.drop_window(dragged, point)?;
        }
        Ok(())
    }

    /// Starts or ends the full screen of `window`. A start does nothing if
    /// `window` is not the focused window of its workspace, because an
    /// application must not take the focus. The full screen also ends when a
    /// different window of the workspace gets the focus.
    pub fn set_full_screen(
        &mut self,
        window: WindowId,
        is_full_screen: bool,
    ) -> Result<(), LayoutError> {
        let workspace = self
            .workspaces_with_windows
            .values_mut()
            .find(|workspace| workspace.layout.contains(window))
            .ok_or(LayoutError::UnknownWindow(window))?;
        workspace.focus.set_full_screen(window, is_full_screen);
        Ok(())
    }

    /// Ends the full screen of the focused window. If that window is not in full
    /// screen, this method makes it fill the active workspace or ends that
    /// state.
    pub fn toggle_fill(&mut self) {
        if let Some(workspace) = self.active_mut() {
            workspace.focus.toggle_fill();
        }
    }

    /// Moves the focused window to the workspace `number` and gives it the focus
    /// of that workspace. [`Layout::insert`] gives its place, with the window
    /// that had the focus there as the target. The active workspace stays on the
    /// screen.
    pub fn move_focused_window(&mut self, number: WorkspaceNumber) {
        if number == self.active_number {
            return;
        }
        let Some(window) = self.focused_window() else {
            return;
        };
        self.remove(window)
            .expect("the focused window is on the active workspace");
        self.insert_and_focus(number, window)
            .expect("a window is on one workspace only");
    }

    fn insert_and_focus(
        &mut self,
        number: WorkspaceNumber,
        window: WindowId,
    ) -> Result<(), LayoutError> {
        match self.workspaces_with_windows.entry(number) {
            Entry::Occupied(mut entry) => entry.get_mut().insert_and_focus(window),
            Entry::Vacant(entry) => {
                entry.insert(Workspace::new(self.tiling, self.geometry, window));
                Ok(())
            }
        }
    }

    fn insert_with_attention(
        &mut self,
        window: WindowId,
        application: &ApplicationId,
    ) -> Result<(), LayoutError> {
        let workspace = match self.workspaces_with_windows.entry(self.active_number) {
            Entry::Occupied(entry) => {
                let workspace = entry.into_mut();
                let descriptions = &self.descriptions;
                let target = workspace.window_of_same_application_or_largest(|other| {
                    descriptions[other].application == *application
                });
                workspace.insert(window, target)?;
                workspace
            }
            Entry::Vacant(entry) => {
                entry.insert(Workspace::new(self.tiling, self.geometry, window))
            }
        };
        workspace.windows_with_attention.insert(window);
        Ok(())
    }

    fn remove(&mut self, window: WindowId) -> Result<(), LayoutError> {
        let active_number = self.active_number;
        let (number, workspace) = self.workspace_of(window)?;
        match workspace.remove(window, number == active_number) {
            Err(LayoutError::OnlyWindow(_)) => {
                self.workspaces_with_windows.remove(&number);
                Ok(())
            }
            result => result,
        }
    }

    fn insert_with_attention(
        &mut self,
        window: WindowId,
        application: &ApplicationId,
    ) -> Result<(), LayoutError> {
        match self.workspaces_with_windows.entry(self.active_number) {
            Entry::Occupied(mut entry) => {
                let descriptions = &self.descriptions;
                entry.get_mut().insert_with_attention(window, |other| {
                    descriptions[other].application == *application
                })
            }
            Entry::Vacant(entry) => {
                let workspace = entry.insert(Workspace::new(self.tiling, self.geometry, window));
                workspace.windows_with_attention.insert(window);
                Ok(())
            }
        }
    }

    fn remove(&mut self, number: WorkspaceNumber, window: WindowId) -> Result<(), LayoutError> {
        let is_active = number == self.active_number;
        let workspace = self
            .workspaces_with_windows
            .get_mut(&number)
            .ok_or(LayoutError::UnknownWindow(window))?;
        match workspace.remove(window, is_active) {
            Err(LayoutError::OnlyWindow(_)) => {
                self.workspaces_with_windows.remove(&number);
                Ok(())
            }
            result => result,
        }
    }

    fn workspace_of(
        &mut self,
        window: WindowId,
    ) -> Result<(WorkspaceNumber, &mut Workspace), LayoutError> {
        self.workspaces_with_windows
            .iter_mut()
            .find(|(_, workspace)| workspace.layout.contains(window))
            .map(|(&number, workspace)| (number, workspace))
            .ok_or(LayoutError::UnknownWindow(window))
    }

    /// Each workspace that exists, with its number. The active workspace comes
    /// first.
    fn numbered_workspaces(&self) -> impl Iterator<Item = (WorkspaceNumber, &Workspace)> {
        let hidden = self
            .hidden
            .iter()
            .map(|(&number, workspace)| (number, workspace));
        iter::once((self.active_number, &self.active)).chain(hidden)
    }
}
