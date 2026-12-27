//! The state machine of the window management.
//!
//! The compositor gives the events of the windows and the input for the windows
//! and the workspaces to the [`Controller`]. The answer is a list of
//! [`Effect`]s, which contains only the changes.
//!
//! ```
//! use muffin_settings::{Action, TilingLayout};
//! use muffin_wm::controller::{Controller, Effect, NewWindow, WindowSettings};
//! use muffin_wm::layout::{Rect, WindowId};
//! use muffin_wm::workspace::{ApplicationId, DisplayId, OpenedBy};
//!
//! let work_area = Rect { x: 0, y: 28, width: 1280, height: 772 };
//! let settings = WindowSettings {
//!     tiling: TilingLayout::Dwindle,
//!     focus_mode: FocusMode::Press,
//!     spacing: Spacing { gap: 4, border: 2 },
//!     scale: 1.0,
//! };
//! let mut controller = Controller::new(DisplayId(0), work_area, settings);
//! let effects = controller.open_window(NewWindow {
//!     id: WindowId(1),
//!     description: WindowDescription {
//!         application: ApplicationId("terminal".to_owned()),
//!         title: "Terminal".to_owned(),
//!     },
//!     opened_by: OpenedBy::User,
//! })?;
//! assert!(effects.contains(&Effect::Show(WindowId(1))));
//!
//! let effects = controller.run_action(Action::CloseWindow);
//! assert_eq!(effects, Some(vec![Effect::RequestClose(WindowId(1))]));
//! # Ok::<(), muffin_wm::layout::LayoutError>(())
//! ```

mod effect;
#[cfg(test)]
mod tests;
mod view;

pub use effect::{CursorShape, Effect};
use muffin_settings::{Action, Direction, FocusMode, Key, NamedKey, TilingLayout, WorkspaceNumber};
use view::{PointerView, View};

pub use effect::{Effect, FocusedWindow, Snapshot};
use muffin_settings::{Action, Key, NamedKey, TilingLayout};
use view::{View, WindowView};

use crate::layout::{Direction, Geometry, Layout, LayoutError, Rect, WindowId};
use crate::workspace::{ApplicationId, DisplayId, OpenedBy, Workspaces};

/// The pixels that an arrow key moves an edge in the size change mode at a scale
/// of 100 %.
const SIZE_STEP: f32 = 16.0;

/// The areas of the display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    /// The full screen.
    pub bounds: Rect,
    /// The part for windows and gaps. It is `bounds` without the menu bar, also
    /// while a window in full screen hides the menu bar.
    pub work_area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowSettings {
    pub tiling: TilingLayout,
    pub focus_mode: FocusMode,
    pub spacing: Spacing,
    /// The global scale multiplies the distance that an arrow key moves an edge.
    /// It does not multiply `spacing`, which is in pixels of the screen.
    pub scale: f32,
}

impl WindowSettings {
    fn size_step_px(self) -> i32 {
        (SIZE_STEP_PX_AT_SCALE_1 * self.scale).round() as i32
    }

    fn geometry(self, work_area: Rect) -> Geometry {
        Geometry {
            work_area,
            spacing: self.spacing,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Mode {
    Idle,
    ChangeSize {
        focused: WindowId,
    },
}

/// Holds the windows of one display and decides what the screen shows.
///
/// A method that takes the id of an open window returns
/// [`LayoutError::UnknownWindow`] if the controller does not have that window.
#[derive(Debug, Clone)]
pub struct Controller {
    work_area: Rect,
    settings: WindowSettings,
    workspaces: Workspaces,
    mode: Mode,
    /// `None` while the pointer is above an element that is not a window or a
    /// gap.
    pointer: Option<Point>,
    shown: View,
}

impl Controller {
    pub fn new(display: DisplayId, screen: Screen, settings: WindowSettings) -> Controller {
        let geometry = settings.geometry(screen.work_area);
        let workspaces = Workspaces::new(display, settings.tiling, geometry);
        Controller {
            screen,
            settings,
            mode: Mode::Idle,
            pointer: None,
            shown: View::new(&workspaces, screen.bounds, PointerView::Plain),
            workspaces,
        }
    }

    /// The data of the most recent [`Effect::Snapshot`]. Before the first such
    /// effect, the data show workspace 1 without windows.
    pub fn snapshot(&self) -> &Snapshot {
        self.shown.snapshot()
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// With `None`, the element below the pointer selects the shape.
    pub fn cursor_override(&self) -> Option<CursorShape> {
        self.shown.cursor()
    }

    /// [`Workspaces::open_window`] gives the rules for the place and the focus of
    /// the window, and the error.
    pub fn open_window(&mut self, window: NewWindow) -> Result<Vec<Effect>, LayoutError> {
        let fading_in = (window.opened_by == OpenedBy::Application).then_some(window.id);
        self.workspaces.open_window(window)?;
        Ok(self.update_with_fade(fading_in))
    }

    /// Takes the event that a window closed. The effects do not contain this
    /// window.
    pub fn close_window(&mut self, window: WindowId) -> Result<Vec<Effect>, LayoutError> {
        self.workspaces.close_window(window)?;
        Ok(self.update())
    }

    pub fn set_title(
        &mut self,
        window: WindowId,
        title: String,
    ) -> Result<Vec<Effect>, LayoutError> {
        self.workspaces.set_title(window, title)?;
        Ok(self.update())
    }

    /// Changes the part of the screen for windows and gaps.
    pub fn set_work_area(&mut self, work_area: Rect) -> Vec<Effect> {
        self.work_area = work_area;
        self.workspaces
            .set_geometry(self.settings.geometry(work_area));
        self.update()
    }

    pub fn set_settings(&mut self, settings: WindowSettings) -> Vec<Effect> {
        self.settings = settings;
        self.workspaces
            .set_geometry(settings.geometry(self.screen.work_area));
        self.workspaces.set_tiling(settings.tiling);
        self.update()
    }

    /// [`Workspaces::focus_window`] gives the rules.
    pub fn focus_window(&mut self, window: WindowId) -> Result<Vec<Effect>, LayoutError> {
        self.workspaces.focus_window(window)?;
        Ok(self.update())
    }

    pub fn go_to_workspace(&mut self, number: WorkspaceNumber) -> Vec<Effect> {
        self.workspaces.go_to(number);
        self.update()
    }

    /// The result is `None` and nothing changes if `action` is not for a window
    /// or a workspace.
    pub fn run_action(&mut self, action: Action) -> Option<Vec<Effect>> {
        match action {
            Action::FocusWindow(direction) => self.workspaces.focus_neighbor(direction),
            Action::MoveWindow(direction) => {
                self.workspaces.exchange_focused_with_neighbor(direction);
            }
            Action::CloseWindow => {
                let focused = self.workspaces.focused_window();
                return Some(focused.map(Effect::RequestClose).into_iter().collect());
            }
            Action::FillWorkspace => self.workspaces.toggle_fill(),
            Action::ResizeWindow => self.start_size_change(),
            Action::GoToWorkspace(number) => self.workspaces.go_to(number),
            Action::MoveWindowToWorkspace(number) => self.workspaces.move_focused_window(number),
            Action::GoToPreviousWorkspace => self.workspaces.go_to_previous(),
            Action::OpenLauncher
            | Action::ShowShortcutSheet
            | Action::FocusMenuBar
            | Action::FocusNewestNotification
            | Action::SearchCommands
            | Action::OpenApplicationSettings
            | Action::QuitApplication
            | Action::FocusNextControl
            | Action::FocusPreviousControl
            | Action::ActivateControl
            | Action::ActivatePrimaryButton
            | Action::Cancel => return None,
        }
        Some(self.update())
    }

    /// Takes a key press that is not a system shortcut. `key` is `None` if the
    /// key has no [`Key`], for example `Shift`.
    ///
    /// In the size change mode, no key goes to a window. An arrow key moves an
    /// edge of the focused window, and `Enter` or `Esc` ends the mode. The mode
    /// also ends when a different window gets the focus or when one window hides
    /// the others.
    pub fn press_key(&mut self, key: Key) -> Option<Vec<Effect>> {
        let Mode::ChangeSize { .. } = self.mode else {
            return None;
        };
        let direction = match key {
            Some(Key::Named(NamedKey::Left)) => Direction::Left,
            Some(Key::Named(NamedKey::Right)) => Direction::Right,
            Some(Key::Named(NamedKey::Up)) => Direction::Up,
            Some(Key::Named(NamedKey::Down)) => Direction::Down,
            Some(Key::Named(NamedKey::Enter | NamedKey::Esc)) => {
                self.end_size_change();
                return Some(Vec::new());
            }
            _ => return Some(Vec::new()),
        };
        let step = self.settings.size_step_px();
        let delta = if direction.is_forward() { step } else { -step };
        self.workspaces
            .move_edge_of_focused(direction.axis(), delta);
        Some(self.update())
    }

    /// Takes a new position of the pointer above a window or a gap. During a
    /// drag, it takes each position.
    ///
    /// During the drag of a gap, the split moves with the pointer. During the
    /// drag of a window, the outline shows the place for the window. At other
    /// times, the window below the pointer gets the focus if the setting is
    /// [`FocusMode::Pointer`].
    pub fn move_pointer(&mut self, point: Point) -> Vec<Effect> {
        self.pointer = Some(point);
        let has_changed = match self.mode {
            Mode::DragGap { split, grab_offset } => self.move_gap(split, grab_offset, point),
            Mode::DragWindow { .. } => false,
            Mode::Idle | Mode::ChangeSize { .. } => self.focus_below_pointer(point),
        };
        if has_changed {
            self.update()
        } else {
            self.update_pointer()
        }
    }

    /// Tells that the pointer is now above an element that is not a window or
    /// a gap, for example the menu bar.
    pub fn leave_pointer(&mut self) -> Vec<Effect> {
        self.pointer = None;
        self.update_pointer()
    }

    /// Takes the position of the pointer after a change that is not a movement
    /// of the pointer, for example a new layout of the windows. The cursor and
    /// the drop outline obey the position. No window gets the focus, and a gap
    /// in a drag does not move.
    pub fn rest_pointer(&mut self, point: Point) -> Vec<Effect> {
        self.pointer = Some(point);
        self.update_pointer()
    }

    /// Takes a press of the primary button. If `point` is on a gap or on the
    /// border next to it, the drag of the gap starts. The result is `None` if
    /// the press is not for a gap. Then nothing changes.
    pub fn press_gap(&mut self, point: Point) -> Option<Vec<Effect>> {
        let layout = self.tiled_layout()?;
        let split = layout.split_at(point)?;
        let gap = layout.gap(split)?;
        self.mode = Mode::DragGap {
            split,
            grab_offset: signed_distance(gap.start(split.axis()), point.coordinate(split.axis())),
        };
        self.pointer = Some(point);
        Some(self.update_pointer())
    }

    /// Starts the drag of `window` by its title bar. `point` is the position of
    /// the pointer. The window gets the focus, as in
    /// [`Controller::focus_window`].
    pub fn drag_window(
        &mut self,
        window: WindowId,
        point: Point,
    ) -> Result<Vec<Effect>, LayoutError> {
        self.workspaces.focus_window(window)?;
        self.mode = Mode::DragWindow { window };
        self.pointer = Some(point);
        Ok(self.update())
    }

    /// Takes a double press on the title bar of `window`. The window gets the
    /// focus and fills the workspace. If it fills the workspace already, this
    /// state ends.
    pub fn double_press_title_bar(&mut self, window: WindowId) -> Result<Vec<Effect>, LayoutError> {
        self.workspaces.focus_window(window)?;
        self.workspaces.toggle_fill();
        Ok(self.update())
    }

    /// Tells if the user drags a gap or a window. The drag ends at
    /// [`Controller::release_pointer`]. It also ends before that in these cases:
    ///
    /// - The size change mode starts.
    /// - The dragged window closes, or it is not on the active workspace.
    /// - The dragged gap is no longer between the same two windows on the
    ///   active workspace, or one window hides the others there.
    pub fn is_dragging(&self) -> bool {
        matches!(self.mode, Mode::DragGap { .. } | Mode::DragWindow { .. })
    }

    /// Takes the release of the primary button, which ends a drag. A dragged
    /// window goes to the place that the outline shows.
    pub fn release_pointer(&mut self) -> Vec<Effect> {
        match self.mode {
            Mode::Idle | Mode::ChangeSize { .. } => Vec::new(),
            Mode::DragGap { .. } => {
                self.mode = Mode::Idle;
                self.update_pointer()
            }
            Mode::DragWindow { window } => {
                self.mode = Mode::Idle;
                if self.shown.pointer.drop_outline.is_some()
                    && let Some(point) = self.pointer
                {
                    self.workspaces.drop_window(window, point);
                }
                self.update()
            }
        }
    }

    /// Moves the gap of `split` to the pointer at `point`. Tells if the gap
    /// moved.
    fn move_gap(&mut self, split: Split, grab_offset: i32, point: Point) -> bool {
        let axis = split.axis();
        let layout = self.workspaces.active().layout();
        let gap = layout.gap(split).expect("the split of the drag exists");
        let distance = signed_distance(gap.start(axis), point.coordinate(axis));
        let delta = distance.saturating_sub(grab_offset);
        let moved = self.workspaces.move_split(split, delta);
        moved.is_some_and(|moved| moved != 0)
    }

    /// Gives the focus to the window at `point` if the settings ask for it.
    /// Tells if the focus changed.
    fn focus_below_pointer(&mut self, point: Point) -> bool {
        if self.settings.focus_mode == FocusMode::Pointer
            && let Some(layout) = self.tiled_layout()
            && let Some(window) = layout.window_at(point)
            && self.workspaces.active().focused_window() != Some(window)
        {
            self.workspaces
                .focus_window(window)
                .expect("the window is on the active workspace");
            return true;
        }
        false
    }

    fn start_size_change(&mut self) {
        if let Some(focused) = self.workspaces.focused_window() {
            self.interrupt_mode();
            self.mode = Mode::ChangeSize { focused };
        }
    }

    fn interrupt_mode(&mut self) {
        if self.is_dragging() {
            // The user still holds the button, and the next position of the pointer can come
            // much later. The cursor must not keep the shape of a gap until then.
            self.pointer = None;
        }
        self.mode = Mode::Idle;
    }

    fn can_continue_mode(&self) -> bool {
        let layout = self.workspaces.tiled_layout();
        match self.mode {
            Mode::Idle => true,
            Mode::ChangeSize { focused } => {
                layout.is_some() && self.workspaces.focused_window() == Some(focused)
            }
        }
    }

    fn update(&mut self) -> Vec<Effect> {
        self.update_with_fade(None)
    }

    fn update_with_fade(&mut self, fading_in: Option<WindowId>) -> Vec<Effect> {
        if !self.can_continue_mode() {
            self.interrupt_mode();
        }
        let next = View::new(&self.workspaces, self.screen.bounds, self.pointer_view());
        let effects = self.shown.effects_to(&next, fading_in);
        self.shown = next;
        effects
    }

    /// The state that the screen must have now.
    fn view(&self) -> View {
        View {
            windows: self.window_views(),
            focused: self.workspaces.active().focused_window(),
            snapshot: self.current_snapshot(),
        }
    }

    fn window_views(&self) -> Vec<WindowView> {
        let mut views = Vec::new();
        for (number, workspace) in self.workspaces.numbered_workspaces() {
            let is_active = number == self.workspaces.active_number();
            let layout = workspace.layout();
            let covering = layout.filled_window();
            views.extend(layout.all_tiles().into_iter().map(|tile| WindowView {
                tile,
                is_visible: is_active && covering.is_none_or(|covering| covering == tile.window),
            }));
        }
        views
    }

    fn current_snapshot(&self) -> Snapshot {
        let active = self.workspaces.active();
        let focused_window = active.focused_window().map(|window| {
            let application = self.workspaces.application(window);
            FocusedWindow {
                window,
                title: self.titles[&window].clone(),
                application: application.expect("the window is open").clone(),
            }
        });
        Snapshot {
            workspaces: self.workspaces.cells(),
            focused_window,
            fill_position: active.layout().fill_position(),
        }
    }
}
