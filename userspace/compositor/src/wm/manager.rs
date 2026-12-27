use std::mem;

use compositor_seat::WindowManagement;
use gfx::api::Rect;
use muffin_settings::{Action, WorkspaceNumber};
use muffin_wm::controller::{self, Controller, Effect, Screen};
use muffin_wm::layout::{self, LayoutError, Point, WindowId};
use muffin_wm::workspace::{DisplayId, NewWindow, Snapshot};

use crate::Config;

const DISPLAY: DisplayId = DisplayId(0);

/// The size change mode uses each key, and only the arrow keys, `Enter`, and `Esc` have an
/// effect there. Thus this key stands for a key that has no name, for example `Shift`.
const KEY_WITHOUT_EFFECT: Key = Key::Named(NamedKey::Space);

/// Two presses on a title bar are a double press when the second one comes in this time
/// after the first one. egui, which finds a double press in a window, has the same time.
const MAX_DOUBLE_PRESS_TIME: Duration = Duration::from_millis(300);

/// The drag of a window starts when the pointer moved more than this distance after the
/// press, at a scale of 1. Thus a hand that is not calm does not start a drag.
/// The two presses of a double press have this distance at most. egui has the same distance.
const MAX_PRESS_DISTANCE_PX: f32 = 6.0;

/// This is what is below the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPlace {
    /// The pointer is on the content of a window.
    Window,
    Frame(WindowId, FramePart),
    /// The pointer is on a gap or on an empty workspace.
    Desktop,
    /// The pointer is not for the window management. For example, it is on the menu bar.
    Elsewhere,
    /// A menu or a surface with the keyboard mode `Exclusive` is open, for example the
    /// launcher. The pointer can also be on it. Outside a drag, the window management ignores
    /// the position of the pointer.
    BesideOverlay,
}

/// The close button of `window` is at the last recorded place of the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveCloseButton {
    pub window: WindowId,
    /// The left button went down on the close button and is still down.
    pub is_pressed: bool,
}

/// The left button is down, and the window management has the press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    /// The controller has the drag of a gap or of a window.
    Drag,
    /// The drag of `window` starts when the pointer is far from `start`.
    TitleBar {
        window: WindowId,
        start: Point,
    },
    CloseButton {
        window: WindowId,
    },
}

/// This press can be the first one of a double press.
#[derive(Debug, Clone, Copy)]
struct TitleBarPress {
    window: WindowId,
    point: Point,
    time: Instant,
}

/// This is what the user did with a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutUse {
    /// The window management did an action for the windows or the workspaces. The action can
    /// have no effect.
    Windows,
    /// The user calls the layer surface with this role.
    Role(LayerRole),
}

/// `WindowManager` gives the events of the windows and the inputs of the user to the
/// [`Controller`]. It keeps the effects until [`WindowManager::take_effects`].
///
/// A function that returns a [`LayoutError`] changes nothing.
pub struct WindowManager {
    config: Config,
    controller: Controller,
    screen: Screen,
    effects: Vec<Effect>,
}

impl WindowManager {
    #[must_use]
    pub fn new(screen_bounds: Rect, work_area: Rect, config: Config) -> Self {
        let screen = Screen {
            bounds: wm_rect(screen_bounds),
            work_area: wm_rect(work_area),
        };
        Self {
            controller: Controller::new(DISPLAY, screen, config.window_settings()),
            config,
            effects: Vec::new(),
        }
    }

    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    #[must_use]
    pub fn work_area(&self) -> Rect {
        screen_rect(self.controller.screen().work_area)
    }

    /// Returns the effects since the last call, in sequence.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        mem::take(&mut self.effects)
    }

    #[must_use]
    pub fn has_effects(&self) -> bool {
        !self.effects.is_empty()
    }

    /// Returns the shape that the cursor has in place of the shape that a client asks for.
    #[must_use]
    pub fn cursor(&self) -> Option<CursorShape> {
        self.cursor
    }

    /// Returns `true` while the window management has a press of the left button, for example
    /// on a gap or on a title bar. It then needs each position of the pointer.
    #[must_use]
    pub fn holds_pointer(&self) -> bool {
        self.hold.is_some()
    }

    /// Returns the close button at the last recorded place of the pointer, if it shows the
    /// hover state or the pressed state.
    #[must_use]
    pub fn active_close_button(&self) -> Option<ActiveCloseButton> {
        let window = self.window_of_close_button()?;
        match self.hold {
            None => Some(ActiveCloseButton {
                window,
                is_pressed: false,
            }),
            Some(Hold::CloseButton { window: pressed }) if pressed == window => {
                Some(ActiveCloseButton {
                    window,
                    is_pressed: true,
                })
            }
            Some(_) => None,
        }
    }

    /// Returns the window whose close button is at the last recorded place of the pointer.
    fn window_of_close_button(&self) -> Option<WindowId> {
        match self.pointer?.1 {
            PointerPlace::Frame(window, FramePart::CloseButton) => Some(window),
            _ => None,
        }
    }

    /// Returns the use of the last shortcut one time.
    pub fn take_used_shortcut(&mut self) -> Option<ShortcutUse> {
        self.used_shortcut.take()
    }

    /// Returns the tile of the new window.
    pub fn open_window(&mut self, window: NewWindow) -> Result<Rect, LayoutError> {
        let id = window.id;
        let effects = self.controller.open_window(window)?;
        let tile = effects.iter().find_map(|effect| match effect {
            Effect::Place(tile) if tile.window == id => Some(screen_rect(tile.bounds)),
            _ => None,
        });
        self.effects.extend(effects);
        place.expect("a new window gets a place")
    }

    pub fn close_window(&mut self, window: WindowId) -> Result<(), LayoutError> {
        let effects = self.controller.close_window(window)?;
        self.forget_press(window);
        self.add(effects.expect("the window is open"));
    }

    /// Gives the focus to `window` and shows its workspace.
    pub fn focus_window(&mut self, window: WindowId) {
        let effects = self.controller.focus_window(window);
        self.add(effects.expect("the window is open"));
    }

    pub fn go_to_workspace(&mut self, number: WorkspaceNumber) {
        let effects = self.controller.run_action(Action::GoToWorkspace(number));
        self.add(effects.expect("the action is for a workspace"));
    }

    /// Returns the data of the windows and the workspaces for the system clients.
    #[must_use]
    pub fn snapshot(&self) -> &Snapshot {
        self.controller.snapshot()
    }

    pub fn set_title(&mut self, window: WindowId, title: String) {
        let effects = self.controller.set_title(window, title);
        self.effects.extend(effects.expect("the window is open"));
    }

    pub fn set_work_area(&mut self, work_area: Rect) {
        self.screen.work_area = wm_rect(work_area);
        self.effects.extend(self.controller.set_screen(self.screen));
    }

    pub fn set_config(&mut self, config: Config) {
        let effects = self.controller.set_settings(config.window_settings());
        self.config = config;
        self.effects.extend(effects);
    }
}

impl<Id: Into<WindowId>> WindowManagement<Id> for WindowManager {
    fn press_window(&mut self, window: Id) {
        let effects = self.controller.focus_window(window.into());
        self.effects.extend(effects.expect("the window is open"));
    }
}

fn wm_point((x, y): (u32, u32)) -> Point {
    Point { x, y }
}

fn wm_rect(rect: Rect) -> layout::Rect {
    let Rect {
        x,
        y,
        width,
        height,
    } = rect;
    layout::Rect {
        x,
        y,
        width,
        height,
    }
}

#[must_use]
pub fn screen_rect(rect: layout::Rect) -> Rect {
    let layout::Rect {
        x,
        y,
        width,
        height,
    } = rect;
    Rect {
        x,
        y,
        width,
        height,
    }
}
