use std::mem;

use compositor_protocol::layer::LayerRole;
use compositor_protocol::seat::CursorShape;
use compositor_seat::{PressedKey, WindowManagement};
use gfx::api::Rect;
use muffin_settings::{Action, Key, NamedKey, WorkspaceNumber};
use muffin_wm::controller::{self, Controller, Effect, NewWindow, Screen, Snapshot};
use muffin_wm::layout::{self, LayoutError, Point, WindowId};
use muffin_wm::workspace::DisplayId;

use crate::{Config, keys};

const DISPLAY: DisplayId = DisplayId(0);

// egui finds a double press in a window with the same time and the same distance. The user must
// not feel a difference between a title bar and the content of a window.
const MAX_DOUBLE_PRESS_INTERVAL: Duration = Duration::from_millis(300);
// A hand that is not calm moves the pointer a little during a press. This must not start a drag.
const MAX_STILL_PRESS_DISTANCE_UNSCALED_PX: f32 = 6.0;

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

impl TitleBarPress {
    fn is_still_at(self, point: Point, scale: f32) -> bool {
        self.point.distance_px(point) <= MAX_STILL_PRESS_DISTANCE_UNSCALED_PX * scale
    }

    fn is_double_press_after(self, earlier: Self, scale: f32) -> bool {
        self.window == earlier.window
            && self.time.duration_since(earlier.time) <= MAX_DOUBLE_PRESS_INTERVAL
            && earlier.is_still_at(self.point, scale)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutUse {
    WindowAction,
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
    /// This shape has priority over the shape that a client asks for.
    cursor: Option<CursorShape>,
    /// This is the pointer of the last [`WindowManager::track_pointer`] outside a drag. It
    /// is `None` after a drag, because the pointer moved.
    pointer: Option<(Point, PointerPlace)>,
    /// The user holds the left button after the press that started the drag of a gap.
    is_dragging: bool,
    effects: Vec<Effect>,
    used_shortcut: Option<ShortcutUse>,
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
            pointer: None,
            is_dragging: false,
            effects: Vec::new(),
            used_shortcut: None,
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

    pub fn take_effects(&mut self) -> Vec<Effect> {
        mem::take(&mut self.effects)
    }

    #[must_use]
    pub fn has_effects(&self) -> bool {
        !self.effects.is_empty()
    }

    #[must_use]
    pub fn cursor_override(&self) -> Option<CursorShape> {
        self.controller.cursor_override().map(protocol_shape)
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
        self.receive_effects(effects);
        Ok(tile.expect("the controller gives each new window a tile"))
    }

    pub fn close_window(&mut self, window: WindowId) -> Result<(), LayoutError> {
        let effects = self.controller.close_window(window)?;
        self.forget_press(window);
        self.receive_effects(effects);
        Ok(())
    }

    /// See [`Controller::focus_window`].
    pub fn focus_window(&mut self, window: WindowId) -> Result<(), LayoutError> {
        let effects = self.controller.focus_window(window)?;
        self.receive_effects(effects);
        Ok(())
    }

    pub fn go_to_workspace(&mut self, number: WorkspaceNumber) {
        let effects = self.controller.go_to_workspace(number);
        self.receive_effects(effects);
    }

    #[must_use]
    pub fn snapshot(&self) -> &Snapshot {
        self.controller.snapshot()
    }

    pub fn set_title(&mut self, window: WindowId, title: String) -> Result<(), LayoutError> {
        let effects = self.controller.set_title(window, title)?;
        self.receive_effects(effects);
        Ok(())
    }

    /// See [`Controller::set_full_screen`].
    pub fn set_full_screen(
        &mut self,
        window: WindowId,
        is_full_screen: bool,
    ) -> Result<(), LayoutError> {
        let effects = self.controller.set_full_screen(window, is_full_screen)?;
        self.receive_effects(effects);
        Ok(())
    }

    pub fn end_full_screen(&mut self) {
        let effects = self.controller.end_full_screen();
        self.receive_effects(effects);
    }

    pub fn set_work_area(&mut self, work_area: Rect) {
        let effects = self.controller.set_screen(Screen {
            work_area: wm_rect(work_area),
            ..self.controller.screen()
        });
        self.receive_effects(effects);
    }

    pub fn set_config(&mut self, config: Config) {
        let effects = self.controller.set_settings(config.window_settings());
        self.config = config;
        self.receive_effects(effects);
    }

    /// Takes the position of the pointer and what is below it. `has_moved` tells that this
    /// call comes from a movement of the pointer. Each other call comes after a change of
    /// the surfaces, a key, a button, or the wheel, and it gives the focus to no window.
    pub fn track_pointer(&mut self, (x, y): (u32, u32), place: PointerPlace, has_moved: bool) {
        let point = Point { x, y };
        if self.is_dragging {
            if has_moved {
                let effects = self.controller.move_pointer(point);
                self.add(effects);
            }
            return;
        }
        if self.pointer == Some((point, place)) {
            return;
        }
        self.pointer = Some((point, place));
        let effects = match place {
            // `move_pointer` would give the focus to the window.
            PointerPlace::Window
                if self.config.focus_mode() == FocusMode::Pointer && !has_moved =>
            {
                self.controller.leave_pointer()
            }
            PointerPlace::Window | PointerPlace::Desktop => self.controller.move_pointer(point),
            PointerPlace::Elsewhere => self.controller.leave_pointer(),
        };
        self.add(effects);
    }

    pub fn end_size_change(&mut self) {
        self.controller.end_size_change();
    }

    fn add(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Cursor(shape) => self.cursor_override = shape.map(protocol_shape),
                effect => {
                    if let Effect::Hide(window) = effect {
                        self.forget_press(window);
                    }
                    self.effects.push(effect);
                }
            }
        }
        self.effects.extend(effects);
    }
}

fn called_layer_role(action: Action) -> Option<LayerRole> {
    match action {
        Action::OpenLauncher => Some(LayerRole::Launcher),
        Action::ShowShortcutSheet => Some(LayerRole::ShortcutSheet),
        Action::FocusMenuBar => Some(LayerRole::Bar),
        Action::FocusNewestNotification => Some(LayerRole::Notification),
        _ => None,
    }
}

fn protocol_shape(shape: controller::CursorShape) -> CursorShape {
    match shape {
        controller::CursorShape::ResizeHorizontal => CursorShape::ResizeHorizontal,
        controller::CursorShape::ResizeVertical => CursorShape::ResizeVertical,
        controller::CursorShape::Move => CursorShape::Move,
        controller::CursorShape::NotAllowed => CursorShape::NotAllowed,
    }
}

impl<Id: Into<WindowId>> WindowManagement<Id> for WindowManager {
    fn press_with_super(&mut self, key: PressedKey) {
        let action =
            keys::super_shortcut(key).and_then(|shortcut| self.config.shortcuts().action(shortcut));
        let Some(action) = action else {
            return;
        };
        if let Some(role) = called_layer_role(action) {
            self.used_shortcut = Some(ShortcutUse::Role(role));
        } else if let Some(effects) = self.controller.run_action(action) {
            self.used_shortcut = Some(ShortcutUse::WindowAction);
            self.receive_effects(effects);
        }
    }

    fn try_use_key(&mut self, key: PressedKey) -> bool {
        let effects = self.controller.press_key(keys::shortcut_key(key));
        let is_used = effects.is_some();
        self.receive_effects(effects.unwrap_or_default());
        is_used
    }

    fn press_window(&mut self, window: Id) {
        self.focus_window(window.into())
            .expect("the user pressed an open window");
    }

    fn start_drag(&mut self, (x, y): (u32, u32)) -> bool {
        if !matches!(
            self.pointer,
            Some((_, PointerPlace::Window | PointerPlace::Desktop))
        ) {
            return false;
        }
        let effects = self.controller.press_gap(Point { x, y });
        self.is_dragging = effects.is_some();
        self.add(effects.unwrap_or_default());
        self.is_dragging
    }

    fn end_drag(&mut self) {
        if mem::take(&mut self.is_dragging) {
            let effects = self.controller.release_pointer();
            self.add(effects);
            // The pointer moved during the drag.
            self.pointer = None;
        }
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use libinput::{KeyCode, Modifiers};
    use muffin_wm::workspace::{ApplicationId, OpenedBy, WindowDescription};

    use super::*;
    use crate::config::tests::load;

    const SCREEN: Rect = rect(0, 0, 1280, 800);

    const fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn character_key(character: char) -> PressedKey {
        PressedKey {
            code: KeyCode(0),
            unmodified_character: Some(character),
            modifiers: Modifiers::default(),
        }
    }

    fn named_key(code: KeyCode) -> PressedKey {
        PressedKey {
            code,
            unmodified_character: None,
            modifiers: Modifiers::default(),
        }
    }

    struct Desk {
        windows: WindowManager,
        places: BTreeMap<u64, Rect>,
        focused: Option<u64>,
    }

    impl Desk {
        fn with_windows(count: u64, config: Config) -> Self {
            let mut desk = Self {
                windows: WindowManager::new(SCREEN, SCREEN, config),
                places: BTreeMap::new(),
                focused: None,
            };
            for id in 1..=count {
                desk.open(id, OpenedBy::User);
            }
            desk
        }

        fn open(&mut self, id: u64, opened_by: OpenedBy) {
            let window = NewWindow {
                id: WindowId(id),
                description: WindowDescription {
                    application: ApplicationId(id.to_string()),
                    title: String::new(),
                },
                opened_by,
            };
            self.windows.open_window(window).unwrap();
            self.apply_effects();
        }

        fn apply_effects(&mut self) {
            for effect in self.windows.take_effects() {
                match effect {
                    Effect::Place(tile) => {
                        self.places.insert(tile.window.0, screen_rect(tile.bounds));
                    }
                    Effect::Focus(window) => self.focused = window.map(|window| window.0),
                    _ => {}
                }
            }
        }

        fn move_pointer(&mut self, position: (u32, u32), place: PointerPlace) {
            self.windows.track_pointer(position, place, true);
            self.apply_effects();
        }

        fn try_start_drag(&mut self, position: (u32, u32)) -> bool {
            WindowManagement::<WindowId>::try_start_drag(&mut self.windows, position)
        }

        fn end_drag(&mut self) {
            WindowManagement::<WindowId>::end_drag(&mut self.windows);
        }

        fn press_with_super(&mut self, key: PressedKey) {
            WindowManagement::<WindowId>::press_with_super(&mut self.windows, key);
            self.apply_effects();
        }

        fn try_use_key(&mut self, key: PressedKey) -> bool {
            let is_used = WindowManagement::<WindowId>::try_use_key(&mut self.windows, key);
            self.apply_effects();
            is_used
        }
    }

    #[test]
    fn a_press_on_the_gap_or_on_a_border_next_to_it_starts_a_drag() {
        for (x, is_drag) in [(635, false), (636, true), (643, true), (644, false)] {
            let mut desk = Desk::with_windows(2, Config::default());
            let place = if (638..642).contains(&x) {
                PointerPlace::Desktop
            } else {
                PointerPlace::WindowContent
            };
            desk.move_pointer((x, 300), place);
            let resize = is_drag.then_some(CursorShape::ResizeHorizontal);
            assert_eq!(desk.windows.cursor_override(), resize, "x = {x}");
            assert_eq!(desk.try_start_drag((x, 300)), is_drag, "x = {x}");
            assert_eq!(desk.windows.cursor_override(), resize, "x = {x}");
        }
    }

    #[test]
    fn a_drag_of_the_gap_changes_the_two_windows_at_each_motion() {
        let mut desk = Desk::with_windows(2, Config::default());
        desk.move_pointer((640, 300), PointerPlace::Desktop);
        assert!(desk.try_start_drag((640, 300)));
        for (x, width) in [(740, 734), (440, 434)] {
            desk.move_pointer((x, 20), PointerPlace::WindowContent);
            assert_eq!(desk.places[&1], rect(4, 4, width, 792));
            assert_eq!(desk.places[&2], rect(8 + width, 4, 1268 - width, 792));
        }
        desk.release();
        desk.move_pointer((900, 20), PointerPlace::WindowContent);
        assert_eq!(desk.places[&1], rect(4, 4, 434, 792));
        assert_eq!(desk.windows.cursor_override(), None);
    }

    #[test]
    fn the_cursor_shows_the_axis_of_the_gap() {
        let mut desk = Desk::with_windows(3, Config::default());
        desk.move_pointer((900, 400), PointerPlace::Desktop);
        assert_eq!(
            desk.windows.cursor_override(),
            Some(CursorShape::ResizeVertical)
        );
        desk.move_pointer((900, 400), PointerPlace::OtherSurface);
        assert_eq!(desk.windows.cursor_override(), None);
        assert!(!desk.try_start_drag((900, 400)));
    }

    #[test]
    fn the_cursor_changes_when_a_gap_opens_below_the_pointer() {
        let mut desk = Desk::with_windows(1, Config::default());
        desk.move_pointer((640, 300), PointerPlace::WindowContent);
        assert_eq!(desk.windows.cursor_override(), None);
        desk.open(2, OpenedBy::User);
        assert_eq!(
            desk.windows.cursor_override(),
            Some(CursorShape::ResizeHorizontal)
        );
    }

    #[test]
    fn only_a_movement_of_the_pointer_gives_the_focus_to_the_window_below_it() {
        let config = load("focus", "window.focus: pointer\n", "");
        let mut desk = Desk::with_windows(2, config);
        let window = PointerPlace::WindowContent;
        desk.windows.track_pointer((300, 300), window, false);
        desk.apply_effects();
        assert_eq!(desk.focused, Some(2));
        desk.move_pointer((301, 300), window);
        assert_eq!(desk.focused, Some(1));

        let mut desk = Desk::with_windows(2, Config::default());
        desk.move_pointer((301, 300), window);
        assert_eq!(desk.focused, Some(2));
    }

    #[test]
    fn the_functions_for_the_system_clients_change_the_focus_and_the_workspace() {
        let mut desk = Desk::with_windows(2, Config::default());
        desk.windows.focus_window(WindowId(1)).unwrap();
        desk.apply_effects();
        assert_eq!(desk.focused, Some(1));

        desk.windows
            .go_to_workspace(WorkspaceNumber::new(3).unwrap());
        desk.apply_effects();
        assert_eq!(desk.focused, None);
        let cells = desk.windows.snapshot().workspaces();
        let numbers: Vec<_> = cells.iter().map(|cell| cell.number.get()).collect();
        assert_eq!(numbers, [1, 3]);

        desk.windows.focus_window(WindowId(2)).unwrap();
        desk.apply_effects();
        assert_eq!(desk.focused, Some(2));
        assert_eq!(desk.windows.snapshot().active_workspace().get(), 1);
    }

    #[test]
    fn a_key_of_the_shortcut_table_does_its_action() {
        let mut desk = Desk::with_windows(2, Config::default());
        assert_eq!(desk.focused, Some(2));
        desk.press_with_super(named_key(KeyCode::LEFT));
        assert_eq!(desk.focused, Some(1));
        let used = desk.windows.take_used_shortcut();
        assert_eq!(used, Some(ShortcutUse::WindowAction));

        desk.press_with_super(character_key('z'));
        assert_eq!(desk.windows.take_used_shortcut(), None);
    }

    #[test]
    fn four_shortcuts_call_a_layer_surface() {
        let mut desk = Desk::with_windows(2, Config::default());
        for (key, role) in [
            (named_key(KeyCode::SPACE), LayerRole::Launcher),
            (character_key('/'), LayerRole::ShortcutSheet),
            (character_key('n'), LayerRole::Notification),
            (character_key('b'), LayerRole::Bar),
        ] {
            desk.press_with_super(key);
            let used = desk.windows.take_used_shortcut();
            assert_eq!(used, Some(ShortcutUse::Role(role)));
            assert_eq!(desk.windows.take_used_shortcut(), None);
        }
        assert_eq!(desk.focused, Some(2));
    }

    #[test]
    fn the_end_of_the_full_screen_gives_the_window_its_place_again() {
        let mut desk = Desk::with_windows(2, Config::default());
        let place = desk.places[&2];
        desk.windows.set_full_screen(WindowId(2), true).unwrap();
        desk.apply_effects();
        assert_eq!(desk.places[&2], SCREEN);
        desk.windows.end_full_screen();
        desk.apply_effects();
        assert_eq!(desk.places[&2], place);
    }

    #[test]
    fn a_changed_shortcut_replaces_the_default() {
        let mut desk = Desk::with_windows(2, Config::default());
        let config = load("shortcut", "shortcut.focus-window-left: Super+H\n", "");
        desk.windows.set_config(config);
        desk.press_with_super(named_key(KeyCode::LEFT));
        assert_eq!(desk.focused, Some(2));
        desk.press_with_super(character_key('h'));
        assert_eq!(desk.focused, Some(1));
    }

    #[test]
    fn the_size_change_mode_takes_each_key_until_enter_or_esc() {
        for end in [KeyCode::ENTER, KeyCode::ESC] {
            let mut desk = Desk::with_windows(2, Config::default());
            desk.press_with_super(named_key(KeyCode::LEFT));
            assert_eq!(desk.places[&1], rect(4, 4, 634, 792));
            assert!(!desk.try_use_key(named_key(KeyCode::RIGHT)));

            desk.press_with_super(character_key('r'));
            assert!(desk.try_use_key(named_key(KeyCode::RIGHT)));
            assert_eq!(desk.places[&1], rect(4, 4, 650, 792));
            assert_eq!(desk.places[&2], rect(658, 4, 618, 792));
            assert!(desk.try_use_key(character_key('a')));
            assert!(desk.try_use_key(named_key(KeyCode::LEFT_SHIFT)));

            assert!(desk.try_use_key(named_key(end)));
            assert!(!desk.try_use_key(named_key(KeyCode::RIGHT)));
        }
    }

    #[test]
    fn the_size_change_mode_ends_when_a_different_surface_gets_the_keyboard() {
        let mut desk = Desk::with_windows(2, Config::default());
        desk.press_with_super(character_key('r'));
        desk.windows.end_size_change();
        assert!(!desk.try_use_key(named_key(KeyCode::LEFT)));
        assert_eq!(desk.places[&2], rect(642, 4, 634, 792));
    }
}
