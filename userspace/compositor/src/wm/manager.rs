use std::mem;
use std::time::{Duration, Instant};

use compositor_protocol::layer::LayerRole;
use compositor_protocol::seat::CursorShape;
use compositor_seat::{FramePart, PressedKey, WindowManagement};
use gfx::api::Rect;
use muffin_settings::{Action, WorkspaceNumber};
use muffin_wm::controller::{self, Controller, Effect, Screen};
use muffin_wm::layout::{self, LayoutError, Point, WindowId};
use muffin_wm::workspace::{DisplayId, NewWindow, Snapshot};

use crate::{Config, keys};

const DISPLAY: DisplayId = DisplayId(0);

// egui finds a double press in a window with the same time and the same distance. The user must
// not feel a difference between a title bar and the content of a window.
const MAX_DOUBLE_PRESS_INTERVAL: Duration = Duration::from_millis(300);
// A hand that is not calm moves the pointer a little during a press. This must not start a drag.
const MAX_STILL_PRESS_DISTANCE_UNSCALED_PX: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPlace {
    WindowContent,
    Frame(WindowId, FramePart),
    Desktop,
    OtherSurface,
    /// A menu or a surface with the keyboard mode `Exclusive` is open. Outside a drag, the
    /// pointer then has no effect on the windows.
    BlockedByOverlay,
}

impl PointerPlace {
    fn is_for_windows(self) -> bool {
        match self {
            Self::WindowContent | Self::Frame(..) | Self::Desktop => true,
            Self::OtherSurface | Self::BlockedByOverlay => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecordedPointer {
    point: Point,
    place: PointerPlace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveCloseButton {
    pub window: WindowId,
    pub is_pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    TitleBar(TitleBarPress),
    CloseButton { window: WindowId },
}

impl Hold {
    fn window(self) -> WindowId {
        match self {
            Self::TitleBar(press) => press.window,
            Self::CloseButton { window } => window,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    // We ignore a report of the pointer that agrees with the record. When the record can be
    // wrong, we remove it, so that we obey the next report.
    pointer: Option<RecordedPointer>,
    hold: Option<Hold>,
    last_title_bar_press: Option<TitleBarPress>,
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
            hold: None,
            last_title_bar_press: None,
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

    /// While this is `true`, the window management needs each position of the pointer.
    #[must_use]
    pub fn holds_pointer(&self) -> bool {
        self.hold.is_some() || self.controller.is_dragging()
    }

    /// Returns the close button that shows the hover state or the pressed state.
    #[must_use]
    pub fn active_close_button(&self) -> Option<ActiveCloseButton> {
        let window = self.window_of_hovered_close_button()?;
        let is_pressed = match self.hold {
            None => false,
            Some(Hold::CloseButton { window: pressed }) if pressed == window => true,
            Some(_) => return None,
        };
        Some(ActiveCloseButton { window, is_pressed })
    }

    fn window_of_hovered_close_button(&self) -> Option<WindowId> {
        match self.pointer?.place {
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

    /// `has_moved` is `true` for a movement of the pointer. Each other call comes because the
    /// thing below the pointer can be a different one, and it gives the focus to no window.
    pub fn track_pointer(&mut self, position: (u32, u32), place: PointerPlace, has_moved: bool) {
        let pointer = RecordedPointer {
            point: wm_point(position),
            place,
        };
        if self.controller.is_dragging() {
            if has_moved {
                let effects = self.controller.move_pointer(pointer.point);
                self.receive_effects(effects);
            }
            return;
        }
        let is_blocked = place == PointerPlace::BlockedByOverlay;
        match self.hold {
            None => self.record_pointer(pointer, has_moved),
            Some(Hold::TitleBar(press)) => {
                if is_blocked {
                    self.end_title_bar_press(press);
                } else if has_moved && !press.is_still_at(pointer.point, self.config.scale()) {
                    self.hold = None;
                    self.pointer = None;
                    let effects = self.controller.drag_window(press.window, pointer.point);
                    self.receive_effects(effects.expect("the hold ends when the window closes"));
                }
            }
            Some(Hold::CloseButton { .. }) => {
                if is_blocked {
                    self.hold = None;
                    self.pointer = None;
                } else {
                    self.pointer = Some(pointer);
                }
            }
        }
    }

    fn record_pointer(&mut self, pointer: RecordedPointer, has_moved: bool) {
        if self.pointer == Some(pointer) {
            return;
        }
        self.pointer = Some(pointer);
        let RecordedPointer { point, place } = pointer;
        let effects = if !place.is_for_windows() {
            self.controller.leave_pointer()
        } else if has_moved || place == PointerPlace::Desktop {
            self.controller.move_pointer(point)
        } else {
            // `Controller::move_pointer` can give the focus to the window below the pointer.
            self.controller.rest_pointer(point)
        };
        self.receive_effects(effects);
    }

    fn press_title_bar(&mut self, press: TitleBarPress) {
        let is_double_press = self
            .last_title_bar_press
            .take()
            .is_some_and(|last| press.is_double_press_after(last, self.config.scale()));
        if is_double_press {
            let effects = self.controller.double_press_title_bar(press.window);
            self.receive_effects(effects.expect("the user pressed an open window"));
            self.pointer = None;
        } else {
            self.hold = Some(Hold::TitleBar(press));
        }
    }

    fn end_title_bar_press(&mut self, press: TitleBarPress) {
        self.hold = None;
        self.last_title_bar_press = Some(press);
        self.pointer = None;
    }

    fn forget_press(&mut self, window: WindowId) {
        self.hold.take_if(|hold| hold.window() == window);
        self.last_title_bar_press
            .take_if(|press| press.window == window);
        self.pointer.take_if(
            |pointer| matches!(pointer.place, PointerPlace::Frame(below, _) if below == window),
        );
    }

    pub fn end_size_change(&mut self) {
        self.controller.end_size_change();
    }

    fn receive_effects(&mut self, effects: Vec<Effect>) {
        for effect in &effects {
            if let Effect::Hide(window) = *effect {
                self.forget_press(window);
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

    fn press_left_button_on_frame(&mut self, window: Id, part: FramePart, position: (u32, u32)) {
        let window = window.into();
        match part {
            FramePart::TitleBar => self.press_title_bar(TitleBarPress {
                window,
                point: wm_point(position),
                time: Instant::now(),
            }),
            FramePart::CloseButton => self.hold = Some(Hold::CloseButton { window }),
            FramePart::Border | FramePart::EmptyContent => {}
        }
    }

    fn try_start_drag(&mut self, position: (u32, u32)) -> bool {
        if !self
            .pointer
            .is_some_and(|pointer| pointer.place.is_for_windows())
        {
            return false;
        }
        let Some(effects) = self.controller.press_gap(wm_point(position)) else {
            return false;
        };
        self.pointer = None;
        self.receive_effects(effects);
        true
    }

    fn release_left_button(&mut self) {
        match self.hold.take() {
            None => {
                let effects = self.controller.release_pointer();
                self.receive_effects(effects);
            }
            Some(Hold::TitleBar(press)) => self.end_title_bar_press(press),
            Some(Hold::CloseButton { window })
                if self.window_of_hovered_close_button() == Some(window) =>
            {
                self.effects.push(Effect::RequestClose(window));
            }
            Some(Hold::CloseButton { .. }) => {}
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
        outline: Option<Rect>,
    }

    impl Desk {
        fn with_windows(count: u64, config: Config) -> Self {
            let mut desk = Self {
                windows: WindowManager::new(SCREEN, SCREEN, config),
                places: BTreeMap::new(),
                focused: None,
                outline: None,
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
                    Effect::DropOutline(outline) => self.outline = outline.map(screen_rect),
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

        fn release(&mut self) {
            WindowManagement::<WindowId>::release_left_button(&mut self.windows);
        }

        fn press_title_bar(&mut self, window: u64, position: (u32, u32), time: Instant) {
            self.windows.press_title_bar(TitleBarPress {
                window: WindowId(window),
                point: wm_point(position),
                time,
            });
            self.apply_effects();
        }

        fn press_left_button_on_frame(
            &mut self,
            window: u64,
            part: FramePart,
            position: (u32, u32),
        ) {
            let window = WindowId(window);
            self.windows
                .press_left_button_on_frame(window, part, position);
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
    fn a_drag_that_ends_on_a_border_keeps_the_shape_of_the_gap_and_the_focus() {
        for settings in ["", "window.focus: pointer\n"] {
            let mut desk = Desk::with_windows(2, load("border", settings, ""));
            let border = PointerPlace::Frame(WindowId(1), FramePart::Border);
            desk.windows.track_pointer((637, 300), border, false);
            assert!(desk.try_start_drag((637, 300)));
            desk.move_pointer((537, 300), border);
            desk.release();
            desk.windows.track_pointer((537, 300), border, false);
            desk.apply_effects();
            assert_eq!(
                desk.windows.cursor_override(),
                Some(CursorShape::ResizeHorizontal)
            );
            assert_eq!(desk.focused, Some(2));
        }
    }

    const TITLE_BAR: PointerPlace = PointerPlace::Frame(WindowId(1), FramePart::TitleBar);

    #[test]
    fn a_drag_of_the_title_bar_starts_after_the_pointer_moved_and_moves_the_window() {
        let mut desk = Desk::with_windows(3, Config::default());
        desk.press_left_button_on_frame(1, FramePart::TitleBar, (100, 20));
        assert!(desk.windows.holds_pointer());
        assert_eq!(desk.windows.cursor_override(), None);
        desk.move_pointer((106, 20), TITLE_BAR);
        assert_eq!(
            desk.windows.cursor_override(),
            None,
            "the movement is too small for a drag"
        );
        desk.move_pointer((107, 20), TITLE_BAR);
        assert_eq!(
            desk.windows.cursor_override(),
            Some(CursorShape::NotAllowed),
            "the window cannot go to its own place"
        );
        assert_eq!(desk.outline, None);

        let window_3 = desk.places[&3];
        assert_eq!(window_3, rect(642, 402, 634, 394));
        desk.move_pointer((700, 600), PointerPlace::WindowContent);
        assert_eq!(desk.windows.cursor_override(), Some(CursorShape::Move));
        let outline = desk.outline.expect("the drag shows the new place");
        desk.release();
        desk.apply_effects();
        assert_eq!(desk.outline, None);
        assert_eq!(desk.places[&1], outline);
        assert_eq!(desk.focused, Some(1));
        assert!(!desk.windows.holds_pointer());
    }

    #[test]
    fn the_distance_that_starts_a_drag_obeys_the_scale() {
        let config = load("drag", "scale: 200\n", "");
        let mut desk = Desk::with_windows(2, config);
        desk.press_left_button_on_frame(1, FramePart::TitleBar, (100, 20));
        desk.move_pointer((112, 20), TITLE_BAR);
        assert_eq!(desk.windows.cursor_override(), None);
        desk.move_pointer((113, 20), TITLE_BAR);
        assert_eq!(
            desk.windows.cursor_override(),
            Some(CursorShape::NotAllowed)
        );
    }

    #[test]
    fn a_double_press_on_the_title_bar_fills_the_workspace_and_a_second_one_ends_it() {
        let mut desk = Desk::with_windows(2, Config::default());
        let place = desk.places[&1];
        let full = rect(4, 4, 1272, 792);
        let start = Instant::now();
        let after = |time_ms| start + Duration::from_millis(time_ms);
        let press = |desk: &mut Desk, position, time_ms| {
            desk.press_title_bar(1, position, after(time_ms));
            desk.release();
        };
        press(&mut desk, (100, 20), 0);
        assert_eq!(desk.places[&1], place);
        press(&mut desk, (104, 20), 300);
        assert_eq!(desk.places[&1], full);
        press(&mut desk, (104, 20), 400);
        assert_eq!(desk.places[&1], full, "the third press starts a new pair");
        press(&mut desk, (104, 20), 500);
        assert_eq!(desk.places[&1], place);

        press(&mut desk, (100, 20), 1000);
        press(&mut desk, (100, 20), 1301);
        assert_eq!(desk.places[&1], place, "the second press is too late");
        press(&mut desk, (107, 20), 1400);
        assert_eq!(desk.places[&1], place, "the second press is too far away");
        desk.press_title_bar(2, (107, 20), after(1500));
        assert_eq!(desk.places[&1], place, "the presses are on two windows");
        assert_eq!(desk.places[&2], rect(642, 4, 634, 792));
    }

    #[test]
    fn a_press_that_starts_a_drag_is_not_the_first_one_of_a_double_press() {
        let mut desk = Desk::with_windows(2, Config::default());
        let place = desk.places[&1];
        let start = Instant::now();
        desk.press_title_bar(1, (100, 20), start);
        desk.move_pointer((120, 20), TITLE_BAR);
        desk.move_pointer((100, 20), TITLE_BAR);
        desk.release();
        desk.press_title_bar(1, (100, 20), start + Duration::from_millis(200));
        assert_eq!(desk.places[&1], place);
    }

    #[test]
    fn a_release_on_the_pressed_close_button_asks_the_window_to_close() {
        let close = PointerPlace::Frame(WindowId(1), FramePart::CloseButton);
        let active = |is_pressed| {
            Some(ActiveCloseButton {
                window: WindowId(1),
                is_pressed,
            })
        };
        let request = [Effect::RequestClose(WindowId(1))];
        for (release_place, effects) in [(close, &request[..]), (TITLE_BAR, &[])] {
            let mut desk = Desk::with_windows(2, Config::default());
            desk.move_pointer((620, 20), close);
            assert_eq!(desk.windows.active_close_button(), active(false));
            desk.press_left_button_on_frame(1, FramePart::CloseButton, (620, 20));
            assert!(desk.windows.holds_pointer());
            assert_eq!(desk.windows.active_close_button(), active(true));

            desk.move_pointer((620, 1), PointerPlace::OtherSurface);
            assert_eq!(desk.windows.active_close_button(), None);
            desk.move_pointer((620, 20), close);
            assert_eq!(desk.windows.active_close_button(), active(true));

            desk.move_pointer((600, 20), release_place);
            desk.release();
            assert_eq!(desk.windows.take_effects(), effects);
        }
    }

    #[test]
    fn an_overlay_takes_the_press_from_the_frame() {
        let close = PointerPlace::Frame(WindowId(1), FramePart::CloseButton);
        for (part, place) in [
            (FramePart::CloseButton, close),
            (FramePart::TitleBar, TITLE_BAR),
        ] {
            let mut desk = Desk::with_windows(2, Config::default());
            desk.move_pointer((620, 20), place);
            desk.press_left_button_on_frame(1, part, (620, 20));
            desk.windows
                .track_pointer((620, 20), PointerPlace::BlockedByOverlay, false);
            assert!(!desk.windows.holds_pointer());
            assert_eq!(desk.windows.active_close_button(), None);
            desk.release();
            assert_eq!(desk.windows.take_effects(), []);
        }
    }

    #[test]
    fn the_press_on_a_frame_ends_when_its_window_leaves_the_screen() {
        let close = PointerPlace::Frame(WindowId(1), FramePart::CloseButton);
        let leave: [fn(&mut Desk); 2] = [
            |desk| desk.windows.close_window(WindowId(1)).unwrap(),
            |desk| {
                let number = WorkspaceNumber::new(2).unwrap();
                desk.windows.go_to_workspace(number);
            },
        ];
        for leave in leave {
            for (part, place) in [
                (FramePart::CloseButton, close),
                (FramePart::TitleBar, TITLE_BAR),
            ] {
                let mut desk = Desk::with_windows(2, Config::default());
                desk.move_pointer((620, 20), place);
                desk.press_left_button_on_frame(1, part, (620, 20));
                leave(&mut desk);
                desk.apply_effects();
                assert!(!desk.windows.holds_pointer());
                assert_eq!(desk.windows.active_close_button(), None);
                desk.release();
                assert_eq!(desk.windows.take_effects(), []);
            }
        }
    }

    #[test]
    fn the_hold_of_a_drag_ends_when_its_window_or_its_gap_goes_away() {
        type Change = fn(&mut WindowManager);
        let close: Change = |windows| windows.close_window(WindowId(1)).unwrap();
        let cover: Change = |windows| windows.set_full_screen(WindowId(1), true).unwrap();
        let leave: Change = |windows| windows.go_to_workspace(WorkspaceNumber::new(2).unwrap());
        let gap_of_2_and_3 = (900, 400);
        for (is_gap, change) in [
            (false, close),
            (false, leave),
            (true, close),
            (true, cover),
            (true, leave),
        ] {
            for setting in ["", "window.focus: pointer\n"] {
                let mut desk = Desk::with_windows(3, load("hold", setting, ""));
                desk.windows.focus_window(WindowId(1)).unwrap();
                if is_gap {
                    desk.move_pointer((640, 300), PointerPlace::Desktop);
                    assert!(desk.try_start_drag((640, 300)));
                } else {
                    desk.press_left_button_on_frame(1, FramePart::TitleBar, (100, 20));
                    desk.move_pointer(gap_of_2_and_3, PointerPlace::Desktop);
                }
                assert!(desk.windows.holds_pointer());
                assert!(desk.windows.cursor_override().is_some());

                change(&mut desk.windows);
                desk.apply_effects();
                assert!(!desk.windows.holds_pointer());
                assert_eq!(desk.windows.cursor_override(), None);
                assert_eq!(desk.outline, None);

                desk.release();
                assert_eq!(desk.windows.take_effects(), []);
            }
        }
    }

    #[test]
    fn the_hold_of_a_drag_stays_when_a_different_window_closes() {
        for is_gap in [false, true] {
            let mut desk = Desk::with_windows(3, Config::default());
            if is_gap {
                desk.move_pointer((640, 300), PointerPlace::Desktop);
                assert!(desk.try_start_drag((640, 300)));
            } else {
                desk.press_left_button_on_frame(1, FramePart::TitleBar, (100, 20));
                desk.move_pointer((900, 300), PointerPlace::WindowContent);
            }
            let shape = desk.windows.cursor_override();
            assert!(shape.is_some());
            desk.windows.close_window(WindowId(3)).unwrap();
            assert!(desk.windows.holds_pointer());
            assert_eq!(desk.windows.cursor_override(), shape);
        }
    }

    #[test]
    fn a_press_on_a_border_or_on_an_empty_content_holds_nothing() {
        for part in [FramePart::Border, FramePart::EmptyContent] {
            let mut desk = Desk::with_windows(2, Config::default());
            desk.press_left_button_on_frame(1, part, (300, 300));
            assert!(!desk.windows.holds_pointer());
        }
    }

    #[test]
    fn a_window_id_without_an_open_window_gives_an_error_and_no_effect() {
        let mut desk = Desk::with_windows(1, Config::default());
        let windows = &mut desk.windows;
        let absent = WindowId(2);
        let unknown = Err(LayoutError::UnknownWindow(absent));
        assert_eq!(windows.close_window(absent), unknown);
        assert_eq!(windows.focus_window(absent), unknown);
        assert_eq!(windows.set_title(absent, String::new()), unknown);
        assert_eq!(windows.set_full_screen(absent, true), unknown);

        let open_again = NewWindow {
            id: WindowId(1),
            description: WindowDescription {
                application: ApplicationId("1".to_owned()),
                title: String::new(),
            },
            opened_by: OpenedBy::User,
        };
        assert_eq!(
            windows.open_window(open_again),
            Err(LayoutError::DuplicateWindow(WindowId(1)))
        );
        assert!(!windows.has_effects());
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
