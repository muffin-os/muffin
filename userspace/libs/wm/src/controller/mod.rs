//! The state machine of the window management.
//!
//! The compositor gives the events of the windows and the input for the windows
//! and the workspaces to the [`Controller`]. The answer is a list of
//! [`Effect`]s, which contains only the changes.
//!
//! ```
//! use muffin_settings::{Action, FocusMode, TilingLayout};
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

use crate::layout::{DirectionExt, Geometry, LayoutError, Point, Rect, Spacing, SplitId, WindowId};
use crate::workspace::{DisplayId, NewWindow, OpenedBy, Snapshot, Workspaces};

const SIZE_STEP_PX_AT_SCALE_1: f32 = 16.0;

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
    DragGap {
        split: SplitId,
        offset_of_press_in_gap: i32,
    },
    DragWindow {
        dragged: WindowId,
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
    /// The size change mode takes each key. An arrow key moves an edge of the
    /// focused window, and `Enter` or `Esc` ends the mode. Outside the mode, the
    /// result is `None`, and the key is for the focused window.
    pub fn press_key(&mut self, key: Option<Key>) -> Option<Vec<Effect>> {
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

    /// Does nothing outside the size change mode.
    pub fn end_size_change(&mut self) {
        if let Mode::ChangeSize { .. } = self.mode {
            self.mode = Mode::Idle;
        }
    }

    /// Takes a movement of the pointer above a window, a gap, or an empty
    /// workspace. During a drag, it takes each movement.
    ///
    /// The gap in a drag moves with the pointer. Outside a drag, the window below
    /// the pointer gets the focus if the setting is [`FocusMode::Pointer`].
    pub fn move_pointer(&mut self, point: Point) -> Vec<Effect> {
        self.pointer = Some(point);
        let has_changed_layout_or_focus = match self.mode {
            Mode::DragGap {
                split,
                offset_of_press_in_gap,
            } => self.move_gap(split, offset_of_press_in_gap, point),
            Mode::DragWindow { .. } => false,
            Mode::Idle | Mode::ChangeSize { .. } => self.focus_below_pointer(point),
        };
        if has_changed_layout_or_focus {
            self.update()
        } else {
            self.update_pointer()
        }
    }

    /// Tells the controller that the pointer is above an element that is not for
    /// the window management, for example the menu bar.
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

    /// Starts the drag of the split that [`Layout::split_at`] finds at `point`.
    /// The result is `None` and nothing changes if no split is there.
    ///
    /// [`Layout::split_at`]: crate::layout::Layout::split_at
    pub fn press_gap(&mut self, point: Point) -> Option<Vec<Effect>> {
        let layout = self.workspaces.tiled_layout()?;
        let split = layout.split_at(point)?;
        let offset_of_press_in_gap = layout
            .signed_offset_from_gap(split, point)
            .expect("the split is in the layout");
        self.mode = Mode::DragGap {
            split,
            offset_of_press_in_gap,
        };
        self.pointer = Some(point);
        Some(self.update_pointer())
    }

    /// Starts the drag of `window` at `point` and gives it the focus, as
    /// [`Controller::focus_window`] does.
    pub fn drag_window(
        &mut self,
        window: WindowId,
        point: Point,
    ) -> Result<Vec<Effect>, LayoutError> {
        self.workspaces.focus_window(window)?;
        self.mode = Mode::DragWindow { dragged: window };
        self.pointer = Some(point);
        Ok(self.update())
    }

    /// Gives the focus to `window` as [`Controller::focus_window`] does, and then
    /// acts as [`Workspaces::toggle_fill`].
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

    /// Ends a drag. A dragged window goes to the place of the most recent
    /// [`Effect::DropOutline`].
    pub fn release_pointer(&mut self) -> Vec<Effect> {
        match self.mode {
            Mode::Idle | Mode::ChangeSize { .. } => Vec::new(),
            Mode::DragGap { .. } => {
                self.mode = Mode::Idle;
                self.update_pointer()
            }
            Mode::DragWindow { dragged } => {
                self.mode = Mode::Idle;
                if let Some(point) = self.pointer {
                    self.workspaces
                        .drop_window(dragged, point)
                        .expect("the dragged window is on the active workspace");
                }
                self.update()
            }
        }
    }

    fn move_gap(&mut self, split: SplitId, offset_of_press_in_gap: i32, point: Point) -> bool {
        let offset_of_point = self
            .workspaces
            .tiled_layout()
            .and_then(|layout| layout.signed_offset_from_gap(split, point));
        let moved = offset_of_point.and_then(|offset_of_point| {
            let delta = offset_of_point.saturating_sub(offset_of_press_in_gap);
            self.workspaces.move_split(split, delta)
        });
        moved.expect("the drag ends when its gap goes away") != 0
    }

    fn focus_below_pointer(&mut self, point: Point) -> bool {
        if self.settings.focus_mode == FocusMode::Pointer
            && let Some(layout) = self.workspaces.tiled_layout()
            && let Some(window) = layout.window_at(point)
            && self.workspaces.focused_window() != Some(window)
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
            Mode::DragGap { split, .. } => layout.is_some_and(|layout| layout.gap(split).is_some()),
            Mode::DragWindow { dragged } => self.workspaces.is_on_active_workspace(dragged),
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

    fn update_pointer(&mut self) -> Vec<Effect> {
        let next = self.pointer_view();
        self.shown.replace_pointer(next)
    }

    /// The state that the screen must have now.
    fn view(&self) -> View {
        View {
            windows: self.window_views(),
            focused: self.workspaces.active().focused_window(),
            pointer: self.pointer_view(),
            snapshot: self.current_snapshot(),
        }
    }

    fn pointer_view(&self) -> PointerView {
        let layout_and_point = self.tiled_layout().zip(self.pointer);
        let split = match self.mode {
            Mode::DragWindow { window } => {
                let drop_outline =
                    layout_and_point.and_then(|(layout, point)| layout.drop_outline(window, point));
                let cursor = match drop_outline {
                    Some(_) => CursorShape::Move,
                    None => CursorShape::NotAllowed,
                };
                return PointerView {
                    cursor: Some(cursor),
                    drop_outline,
                };
            }
            Mode::DragGap { split, .. } => Some(split),
            Mode::Idle | Mode::ChangeSize { .. } => {
                layout_and_point.and_then(|(layout, point)| layout.split_at(point))
            }
        };
        PointerView {
            cursor: split.map(|split| match split.axis() {
                Axis::Horizontal => CursorShape::ResizeHorizontal,
                Axis::Vertical => CursorShape::ResizeVertical,
            }),
            drop_outline: None,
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
